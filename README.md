# quackctl

Offline configuration and control for the **Ducky OK-HE-75** Hall-effect
keyboard on Linux (x86_64). `quackctl` talks to the vendor HID interface used
by [ok-he.duckyhub.io](https://ok-he.duckyhub.io/device), so you can change
lighting, keymaps, macros, and actuation without the browser.

The protocol notes live in [docs/protocol.md](docs/protocol.md). Several
details still need a pass on real hardware; those items are listed there.

## Features

- HID protocol client with a mock transport for tests and `--mock`
- CLI for device info, lighting, keymaps, macros, and Hall-effect settings
- Interactive TUI (`quackctl tui`)
- Webhook daemon (`quackctl daemon`) for Home Assistant
- GitHub Actions CI and tagged amd64 Linux releases

## Install

### From a GitHub Release

Download the `x86_64-unknown-linux-gnu` tarball from Releases, then:

```bash
tar -xzf quackctl-v0.1.0-x86_64-unknown-linux-gnu.tar.gz
sudo install -m 755 quackctl-v0.1.0-x86_64-unknown-linux-gnu/quackctl /usr/local/bin/
```

### From source

```bash
sudo apt-get install -y build-essential pkg-config libudev-dev
cargo build --release
sudo install -m 755 target/release/quackctl /usr/local/bin/
```

## Linux HID access (udev)

The vendor interface is not available to unprivileged users by default.

```bash
sudo cp udev/99-ducky-ok-he.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules
sudo udevadm trigger
```

Unplug and replug the keyboard. Confirm the IDs with `lsusb` and
`quackctl devices`. A physical OK-HE-75 enumerates as **`3233:2603`**
(DuckyChannel VID `0x3233`, PID `0x2603`). The vendor HID collection is USB
interface 2 (`hidraw` node reported as `USB HID ... Device`). If discovery
still fails, run `quackctl devices --all` (or `--verbose`) to print VID, PID,
interface number, usage page, usage, path, and product string for every
interface of known vendor IDs.

The official configurator filter list still names vendor `0x1CA6` and usage
page `0xFFB0` / `0xFF80`; those IDs remain supported. Matching also accepts
vendor-defined usage pages `>= 0xFF00`, and interface 2 on `3233:2603`.

## CLI

```bash
quackctl devices
quackctl devices --all
quackctl info
quackctl lighting status
quackctl lighting on
quackctl lighting off
quackctl lighting brightness 40
quackctl lighting mode rainbow
quackctl lighting speed 20
quackctl lighting color '#3366FF'
quackctl lighting sleep 5

# Lighting commands default to every detected zone (main + decorative).
# Pass --area / -a to target one zone by index or name.
quackctl lighting status --area decorative1
quackctl lighting off --area main
quackctl lighting brightness 15 --area 1
quackctl lighting on -a all

quackctl keymap dump --layer 0 --rows 6
quackctl keymap set 1 0 4          # row 1, col 0 -> HID A
quackctl keymap apply examples/keymap.toml

quackctl macro dump 0
quackctl macro apply examples/macro.toml

quackctl perf get 1 0
quackctl perf set 1 0 --actuation 1.5 --rapid-trigger --rt-press 0.3 --rt-release 0.3
quackctl apply examples/lighting.toml
```

### Back up and restore

```bash
quackctl keymap dump --layer 0 --rows 6 > layer0.json
quackctl macro dump 0 > macro0.json
quackctl keymap apply layer0.json
quackctl macro apply macro0.json
```

Keep the `.json` extension so that `apply` selects the JSON parser. The dump
format has changed. Keymaps now contain `layer` and a list of `keys` with
row, column and keycode. Macro files contain `id`, `mode`, `repeat` and
`actions`. Applying an empty macro clears that slot.

Use `--mock` (or `QUACKCTL_MOCK=1`) to exercise the CLI, TUI, and daemon
without a keyboard attached.

## TUI

```bash
quackctl tui
# or, offline:
quackctl --mock tui
```

The Lighting, Keymap and Hall-effect panes draw the OK-HE-75 as a virtual 75% keyboard
(function row, exploded navigation cluster, and volume knob). Geometry comes
from the keyboard when `03 05` reports a complete map; otherwise the TUI uses
the built-in layout reconstructed from the board photos and the official
configurator.

| Key | Action |
| --- | --- |
| `Tab` / `Shift-Tab` | Switch panes |
| Arrows | Move across the virtual keyboard |
| `Enter` | Open the key inspector (hex keycode, human-readable name, matrix row/col, layer) |
| `[` / `]` | Previous / next keymap layer |
| Name or hex, then `Enter` | Remap the selected key (`A`, `Left Shift`, `Mute`, `Fn`, `0x0004`, …) |
| `Esc` | Close the inspector and return to keyboard navigation |
| `t` | Toggle fixed / rapid-trigger on the Hall-effect pane |
| `o` / `f` | Lighting on / off (selected area, default all) |
| `Enter` on Lighting | Type six hex digits (e.g. `3366FF`), then `Enter` to save or `Esc` to cancel |
| `Delete` on Lighting | Remove the selected key’s override and restore the area effect |
| `+` / `-` | Brightness |
| `,` / `.` | Decrease / increase effect speed |
| `m` | Next lighting mode |
| `r` | Rainbow mode |
| `[` / `]` | Previous / next lighting area on the Lighting pane (`all`, `main`, `decorative1`, …) |
| `q` | Quit |

Lighting reads the keyboard’s saved overrides. A key override applies to its
physical position across layers, even when a decorative area is selected for
the area controls. The preview scales colours by main keyboard brightness
and approximates multicolour effects with a static palette pattern. The
selected key shows the original RGB value before dimming.

The TUI refreshes the active status, lighting or performance pane every
three seconds while idle. Macros load one slot at a time on entry. Press
`r` in Macros to reload the list or retry a failed read. Tab can switch
panes while the list loads.

If the terminal is smaller than 72×22, the TUI shows a resize notice instead of
clipping the keyboard.

## Daemon and Home Assistant

Copy the example config and start the daemon:

```bash
mkdir -p ~/.config/quackctl
cp examples/config.toml ~/.config/quackctl/config.toml
# optional: set daemon.token
quackctl daemon
```

Default bind address is `127.0.0.1:8787`. Override with `--bind` or the config
file. If `token` is set, requests except `GET /health` need
`Authorization: Bearer <token>`.

A missing default configuration file is optional. An invalid or unreadable
configuration file, or a missing explicit `--config` file, stops startup.

The daemon opens the keyboard on demand. After disconnection it tries to
open the keyboard again on the next device request. Check `/status` for
connectivity. The `/health` endpoint reports whether the service is running.

### systemd user unit

```bash
mkdir -p ~/.local/bin ~/.config/systemd/user
install -m 755 target/release/quackctl ~/.local/bin/quackctl
cp systemd/quackctl.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now quackctl.service
```

### Endpoints

| Method | Path | Body |
| --- | --- | --- |
| `GET` | `/health` | — |
| `GET` | `/status` | optional `?area=all\|main\|decorative1\|0\|1` |
| `POST` | `/lighting/on` | optional `?area=` (default all zones) |
| `POST` | `/lighting/off` | optional `?area=` (default all zones) |
| `POST` | `/lighting/brightness` | `{"brightness": 40}` plus optional `"area"` |
| `POST` | `/lighting/mode` | `{"mode": "rainbow"}` plus optional `"area"` |
| `POST` | `/lighting/speed` | `{"speed": 20}` plus optional `"area"` |
| `POST` | `/lighting/color` | `{"color": "#3366FF"}` plus optional `"area"` |
| `POST` | `/lighting` | any of `on`, `brightness`, `mode`, `speed`, `color`, `area` |

In a combined update, explicit `on: false` keeps lights off even when
brightness, mode or color changes. Invalid modes and colors return HTTP 400
before any changes. A device error can leave some zones updated. Check
`/status` before retrying.

Existing Home Assistant `rest_command` calls that omit `area` now update
**every** detected lighting zone, so night-time dim/off also covers the
side/underside Decorative1 accents.

### Home Assistant

```yaml
rest_command:
  okhe_lights_off:
    url: http://127.0.0.1:8787/lighting/off
    method: POST
    headers:
      Authorization: Bearer YOUR_TOKEN
  okhe_lights_on:
    url: http://127.0.0.1:8787/lighting/on
    method: POST
    headers:
      Authorization: Bearer YOUR_TOKEN
  okhe_lights_night:
    url: http://127.0.0.1:8787/lighting
    method: POST
    headers:
      Authorization: Bearer YOUR_TOKEN
      Content-Type: application/json
    payload: '{"on": true, "brightness": 15, "mode": "static"}'
  okhe_accent_off:
    url: http://127.0.0.1:8787/lighting/off?area=decorative1
    method: POST
    headers:
      Authorization: Bearer YOUR_TOKEN

automation:
  - alias: OK-HE lights off at night
    trigger:
      - platform: time
        at: "23:00:00"
    action:
      - service: rest_command.okhe_lights_off
```

If Home Assistant runs on another host, bind the daemon to a LAN address and
keep the bearer token enabled.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

`--mock` uses the same protocol encoder/decoder as the real HID path.

## Hardware status

USB discovery is confirmed on a physical OK-HE-75 (`3233:2603`, vendor HID on
interface 2). Lighting-area enumeration follows the official configurator
(`02 08 00`, then per-zone `05 01`/`05 02` packets). Confirm on hardware with:

```bash
quackctl info
quackctl lighting status
quackctl lighting off                 # main + decorative accents
quackctl lighting on --area decorative1
```

Keymap, macro, and rapid-trigger packets still match the public configurator
JavaScript and have **not** been fully confirmed on hardware. See
[docs/protocol.md](docs/protocol.md) for the capture checklist.
