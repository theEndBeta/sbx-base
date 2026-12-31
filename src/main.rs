use std::path::PathBuf;
use std::process::Command;

use anyhow::Result;
use anyhow::anyhow;
use clap::{Args, Parser, Subcommand};
use demand::DemandOption;
use demand::Select;

use smolmachines::{ConnectOptions, Machine, Mount, NetworkBackend};

const DEFAULT_REPOSITORY: &str = "forge.larkspur.casa/theendbeta";

#[derive(Args, Debug)]
struct CreateArgs {
    name: String,
    data_root: PathBuf,
    #[arg(long, short, default_value_t = DEFAULT_REPOSITORY.into())]
    repo: String,
    #[arg(long, default_value_t = env!("CARGO_PKG_VERSION").into())]
    version: String,
    #[arg(long, short)]
    ssh_key_dir: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct CommonOpts {
    // Name of the machine to connect to
    #[arg(short, long)]
    name: Option<String>,
}

#[derive(Subcommand, Debug)]
enum VMCommands {
    Create(CreateArgs),
    #[command(alias("ls"))]
    List,
    Stop {
        #[command(flatten)]
        common: CommonOpts,
    },
    Start {
        #[command(flatten)]
        common: CommonOpts,
    },
    #[command(alias("rm"))]
    Remove {
        #[command(flatten)]
        common: CommonOpts,
    },
    Shell {
        #[command(flatten)]
        common: CommonOpts,

        // User to connect as (default root)
        #[arg(long, short, default_value("root"))]
        user: String,
    },
    Run {
        #[command(flatten)]
        common: CommonOpts,

        // User to connect as (default root)
        #[arg(long, short, default_value("root"))]
        user: String,

        // Commnd to run in the machine
        command: Option<String>,
    },
}

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    cmd: VMCommands,
}

fn main() {
    env_logger::init();

    if let Err(err) = run() {
        log::error!("{err}");
    }
}

fn run() -> Result<()> {
    let args = Cli::parse();

    let options = ConnectOptions::new();

    match args.cmd {
        VMCommands::List => {
            let list = Machine::list(&options, &[])?;
            println!("{:#?}", list);
            Ok(())
        }
        VMCommands::Create(create_args) => create(create_args),
        VMCommands::Stop { common } => {
            let machine = get_machine(common.name, options)?;
            if let Err(e) = machine.stop() {
                println!("{}", e);
            }
            Ok(())
        }
        VMCommands::Start { common } => {
            let machine = get_machine(common.name, options)?;
            if let Err(e) = machine.start() {
                println!("{}", e);
            }
            Ok(())
        }
        VMCommands::Remove { common } => {
            let machine = get_machine(common.name, options)?;
            if let Err(e) = machine.delete() {
                println!("{}", e);
            }
            Ok(())
        }
        VMCommands::Shell { common, user } => {
            let machine = get_machine(common.name, options.start_if_stopped())?;
            Ok(ssh(machine, user, None)?)
        }
        VMCommands::Run {
            common,
            user,
            command,
        } => {
            let machine = get_machine(common.name, options.start_if_stopped())?;
            Ok(ssh(machine, user, command)?)
        }
    }
}

/// Try to get a handle to a machine given it's name. Does not start the machine.
///
/// * `name`: The name of the machine to connect to. Defaults to an interactive picker
/// * `connect_options`: connection options
fn get_machine(name: Option<String>, connect_options: ConnectOptions) -> Result<Machine> {
    let machine_name = match name {
        Some(name) => name,
        None => select_machine(connect_options)?,
    };
    Ok(Machine::attach(machine_name)?)
}

fn select_machine(connect_options: ConnectOptions) -> Result<String> {
    let machines = Machine::list(&connect_options, &[])?;

    if machines.is_empty() {
        return Err(anyhow!("No machines"));
    }

    let select = Select::new("Machines").filterable(true).options(
        machines
            .iter()
            .map(|m| {
                DemandOption::new(m.name.clone()).label(&format!(
                    "{} ({})",
                    m.name,
                    m.state.as_str()
                ))
            })
            .collect(),
    );
    Ok(select.run()?)
}

fn ssh(machine: Machine, user: String, command: Option<String>) -> Result<()> {
    let ssh_connection = machine.ssh_connection()?;
    let mut cmd = Command::new("ssh");
    log::debug!("{:#?}", ssh_connection);
    cmd.arg("-F")
        .arg(ssh_connection.config)
        .arg(ssh_connection.host);

    cmd.args([
        "-t",
        "--",
        "systemd-run",
        "--system",
        "--scope",
        "sudo",
        "-iu",
        &user,
    ]);

    if let Some(command) = command {
        cmd.args(["sh", "-c", &command]);
    }

    cmd.spawn()?
        .wait()
        .expect("SSH connection failed to establish");
    Ok(())
}

fn create(create_args: CreateArgs) -> Result<()> {
    let image = format!(
        "{}/{}:v{}",
        create_args.repo, "sandbox-base", create_args.version,
    );

    let data_root = create_args.data_root.join(create_args.name);

    let config_dir = data_root.join("config");
    let local_dir = data_root.join("local");
    if let Err(e) = std::fs::create_dir_all(&config_dir) {
        return Err(anyhow!(e));
    }
    if let Err(e) = std::fs::create_dir_all(&local_dir) {
        return Err(anyhow!(e));
    }

    let local_config_dir = PathBuf::from_iter([std::env::var("HOME")?, ".config".to_string()]);

    let mut builder = Machine::builder(create_args.name)
        .image(image)
        .cpus(2)
        .memory_mib(4 * 1024)
        .gpu(true)
        .network(true)
        .network_backend(NetworkBackend::VirtioNet)
        .workdir("/workspace")
        .mount(Mount {
            source: config_dir
                .into_string()
                .expect("data_root must be valid utf-8"),
            target: "/home/sbx/.config".to_string(),
            read_only: false,
            staged: true,
        })
        .mount(Mount {
            source: local_dir
                .into_string()
                .expect("data_root must be valid utf-8"),
            target: "/home/sbx/.local".to_string(),
            read_only: false,
            staged: true,
        });

    match local_config_dir.join("nvim").into_string() {
        Ok(path) => {
            builder =
                builder.mount(Mount::new(path, "/home/sbx/.config/nvim".to_string()).read_only())
        }
        Err(buf) => log::error!("Filed to parse {buf:#?}: Not mounting"),
    }

    match local_config_dir.join("tmux").into_string() {
        Ok(path) => {
            builder =
                builder.mount(Mount::new(path, "/home/sbx/.config/tmux".to_string()).read_only())
        }
        Err(buf) => log::error!("Filed to parse {buf:#?}: Not mounting"),
    }

    if let Some(ssh_key_dir) = create_args.ssh_key_dir {
        builder = builder.mount(Mount {
            source: ssh_key_dir
                .into_string()
                .expect("data_root must be valid utf-8"),
            target: "/home/sbx/.config/tmux".to_string(),
            read_only: true,
            staged: true,
        });
    }

    let machine = builder.create()?;
    machine.start()?;

    println!("{:?}", machine.state());
    Ok(())
}
