# AI Sandbox

## Running Wayland forwarding

- required `--gpu`

```bash

# login as sbx _from root_
systemd-run --system --scope sudo -iu sbx

export DISPLAY=/run/user/$UID/wayland-0
export WAYLAND_DISPLAY=/run/user/$UID/wayland-0
export ELECTRON_ENABLE_WAYLAND=1

wayland-proxy-virtwl --virtio-gpu --wayland-display wayland-0 --x-display=0 &
# ---or---
# sommelier wayland-0 &

```

### kilo-code

```bash
kilo-desktop --ozone-platform=wayland
```

### VSCodium

```bash
codium --ozone-platform=wayland
```

#### code-flags.conf

```bash
--enable-features=UseOzonePlatform
--ozone-platform=wayland
```

### Chromium

```bash
chromium-browser --ozone-platform=wayland
```

#### chromium-flags.conf

```bash
--enable-features=UseOzonePlatform
--ozone-platform=wayland
```
