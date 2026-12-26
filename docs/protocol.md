# Ducky OK-HE WebHID protocol

This document records the vendor HID protocol used by the official OK-HE
configurator at [https://ok-he.duckyhub.io/device](https://ok-he.duckyhub.io/device).
It was recovered from the public SPA JavaScript bundles. USB identification
was later confirmed on a physical OK-HE-75 (`3233:2603`). Protocol payloads
still need a full hardware pass.

Sources inspected (2026-12-23, lighting areas re-checked 2026-12-25):

- `https://ok-he.duckyhub.io/device` (and `/`)
- `./js/device.js` — WebHID filter list
- `./js/index-CSDd6r4j.js` — HID service, packet packers, command enums
- `./js/index-DKeJDdYo.js` — device UI, lighting sliders, keymap tables
- `./js/index-BZ3DGhGX.js` — connect page; first command after connect is protocol version
- `./js/utils-Bbb6eH30.js` — Vue/axios helpers, no HID protocol

Source maps (`*.js.map`) are **not** published; those URLs fall back to the SPA
HTML. Protocol recovery therefore used the minified bundles directly.

The configurator is a rebranded Xingshan / SparkLink-style magnetic-keyboard
driver (`XSYD`, `sparklinkplayjoy.com` links remain in the UI). The wire format
matches that family: 64-byte reports, category + command header, little-endian
payloads.

## Confidence legend

| Mark | Meaning |
| --- | --- |
| **Confirmed from JS** | Present in the public configurator bundles |
| **Unverified on hardware** | Implemented from JS, not exercised against an OK-HE-75 |
| **Missing / needs capture** | Not identifiable from the public assets |

Everything below is **confirmed from JS** unless marked otherwise.

## USB identification

The connect page calls `navigator.hid.requestDevice({ filters })` with the full
list exported from `device.js` (`export { o as F, e as S }`). The app stores
`configs: F`.

| Field | Value |
| --- | --- |
| Hardware-confirmed OK-HE-75 IDs | VID `0x3233` (`12851`, DuckyChannel), PID `0x2603` (`9731`) |
| Physical interfaces | USB interface 0: boot keyboard; interface 1: keyboard/mouse; **interface 2: vendor HID Device** (`hidraw`) |
| Configurator primary vendor ID | `7334` (`0x1CA6`) |
| Other vendor IDs in the same filter list | `0x38A6`, `0x1A86`, `0x391D`, `0x371C`, `0x3806`, `0x31E3` |
| HID usage page | `65456` (`0xFFB0`); a few filters also use `65408` (`0xFF80`) |
| HID usage | `1` |
| HID service init | `usage: 1`, `usagePage: [65456, 65408]` |

A second pass over the live bundles on 2026-12-23 searched every published
`/js/*.js` file for hex and decimal forms of the hardware IDs (`0x3233`,
`3233`, `12851`, `0x2603`, `2603`, `9731`). `device.js` still exports only
the seven configurator vendor IDs above; decimal `12851` and `9731` are
absent. The strings `3233` / `2603` / `9731` appear only as substrings of
unrelated numeric constants in `index-CSDd6r4j.js`. Usage pages in the
filter list remain `65456` and `65408` only. The public JS therefore does
**not** list the physical OK-HE-75 IDs, which is why the first discovery
pass missed `3233:2603`.

Linux `dmesg` from a physical board:

```
usb 1-11.1: New USB device found, idVendor=3233, idProduct=2603
hid-generic 0003:3233:2603.0011: ... Keyboard ... input0
hid-generic 0003:3233:2603.0012: ... Keyboard ... input1
hid-generic 0003:3233:2603.0013: hiddev97,hidraw5: USB HID v1.10 Device ... input2
```

`quackctl` matches known vendor IDs and then selects the vendor collection:
usage page `0xFFB0` or `0xFF80`, any vendor-defined usage page `>= 0xFF00`,
or USB interface 2 when the IDs are `3233:2603`. Boot keyboard/mouse
interfaces are ignored. `quackctl devices --all` prints VID, PID, interface
number, usage page, usage, path, and product string for every interface of
known vendor IDs.

After plugging in the keyboard, record:

```bash
lsusb
quackctl devices --all
# then, for each hidraw node:
cat /sys/class/hidraw/hidrawN/device/uevent
```

and, if possible, a Chrome WebHID capture of the first `sendReport` /
`inputreport` exchange.

`device.js` array `S` (27 entries) is used only for a special-case VID/PID
check after connect. Array `F` is the union of all groups and is the list the
browser chooser uses.

## Transport and framing

Confirmed from the HID service class in `index-CSDd6r4j.js`:

1. Open the selected `HIDDevice`.
2. Listen for `inputreport`.
3. Send with `device.sendReport(0, payload)`.

| Item | Value |
| --- | --- |
| Report ID | `0` (passed separately to WebHID; **not** part of the 64-byte payload) |
| Payload length | 64 bytes |
| Packer | `N = e => { const t = new Uint8Array(64).fill(0); e.forEach(...); return t }` |
| Header | byte 0 = category, byte 1 = command |
| Endianness | multi-byte integers are little-endian, except `boardId` which is assembled big-endian |
| Distances | millimetres × 1000 (micrometres), stored as `u16` LE |
| Checksum | **none** in the packer. Bytes after the payload stay `0`. The firmware can still return status `252` (`ChecksumError`) for some categories |
| Timeout / retries | 1000 ms, up to 3 attempts |
| Response matching | JS waits for the next input report; `quackctl` additionally requires the response to echo category and command. Lighting, keymap row, performance and macro reads also check the returned selectors |

On Linux hidraw / `hidapi`, writes prepend the report ID, so the host write is
65 bytes: `[0x00, 64-byte payload]`. Reads may or may not include that ID byte
depending on the stack; `quackctl` accepts both.

There is no separate “commit” opcode in the lighting/keymap/macro write path.
A `SaveParam` global command exists (`02 02`) and is documented below.

## Categories

| ID | Name | Notes |
| --- | --- | --- |
| 1 | Device | protocol, info, features |
| 2 | Global | profiles, OS mode, polling, lighting areas, sleep, RT precision |
| 3 | LayoutAndKey | matrix geometry and keycodes |
| 4 | Performance | actuation, rapid trigger, deadzones, live travel |
| 5 | Lighting | base effect, palette, correction, custom/per-key |
| 6 | HigherKey | DKS, MPT, MT, TGL, END, SOCD, RS |
| 7 | Macro | macro mode and action pages |
| 8 | FirmwareUpgrade | bootloader / flash — **not implemented** in `quackctl` |
| 10 | CustomCommand | shell colour, web-driver handshake |
| 12 | Displayer | screen boards |
| 13 | ThreeMode | wireless boards |
| 14 | Voice | voice boards |
| 15 | Touch | haptic boards |
| 16 | Handle | gamepad mode |
| 17 | ThreeD | 3D magnetic |
| 18 | USBModeSetting | first byte is 18, not category 2 |

OK-HE-75 is a wired Hall-effect board. Categories 12–17 are present in the
shared driver and are unused unless the attached board reports those features.

## Device queries (category 1)

| Request | Reply |
| --- | --- |
| `01 01` | bytes 2–5: main, sub, hardware, software protocol version |
| `01 02` | byte 2 type, 3 subtype, 4–7 board id (**big-endian**), 8–11 app version, 12–15 PCB, 16 run mode, 17–28 serial digits, 29–40 timestamp ASCII |
| `01 03` | byte 2 switch bits (1 mechanical, 2 magnetic, 4 optical, 8 inductive, 16 magnetic 3D); byte 3 connection bits (1 USB, 2 2.4 GHz, 4 BLE, 8 USB3); byte 4 bit0 RGB, bit1 knob |

The connect flow refuses to continue unless `01 01` succeeds.

## Global (category 2)

Read/write selector used by several commands: `0` list, `1` read, `2` write.

| Request | Meaning |
| --- | --- |
| `02 01 n` | restore / factory reset of subset `n` (0 all, 1 calibration, 2 performance, 3 lighting, 4 layout, 5 higher-key, 6 macro, 7 axis). **Not exposed by default** |
| `02 02 n` | save parameter subset |
| `02 03 00` / `01` / `02 n` | profile count / current profile / switch profile |
| `02 03 03 n` / `02 03 04 n <utf8>` | profile name read / write (≤ 32 bytes) |
| `02 04 00` / `01` / `02 n` | OS mode list / read / write (`0` Windows, `1` macOS) |
| `02 05 00` / `01` / `02 n` | polling rate list / read / write (`0` 8 kHz … `6` 125 Hz). Changing rate can restart the keyboard |
| `02 06 n` | calibration (`0` open, `1` close) |
| `02 08 00` | lighting zones: count at byte 3, then `[index, effects, rows, cols]` per zone |
| `02 0C 00` | rapid-trigger precision; byte 3 is micrometres |
| `02 0D 01` / `02 0D 00 lo hi` | lighting sleep minutes, `u16` LE, `0` = never |
| `02 0E 00` | macro space: byte 3 count, bytes 4–5 size |

## Layout and keymap (category 3)

The matrix is addressed as **21 columns per row**.

| Request | Meaning |
| --- | --- |
| `03 05 row` | physical geometry for one row. Each column is a `u16` LE at byte `3 + 2·col`: bits 15–11 = y, bits 10–4 = x, bits 3–0 = size code (`12` = knob). The official UI divides x and y by 4, so the firmware reports quarter-units. Byte 2 = `0xFF` ends the table |
| `03 01 layer row` | 21 keycodes as `u16` LE starting at byte 4 |
| `03 02 layer row <u16…>` | write a whole row |
| `03 03 layer row col` | read one key |
| `03 04 layer row col lo hi` | write one key |
| `03 06 sys_fn row` | default layout; byte 2 packs `system << 4 \| fn` |

Keycode map (from the UI table):

- `0x0000` empty, `0x0001` transparent
- `0x0004`–`0x00E7` standard HID keyboard usages
- `0xF100`–`0xF103` Fn layers
- `0xF200` factory reset (long press), `0xF203` calibration
- `0xF300`–`0xF308` lighting controls
- `0xF500`–`0xF50F` macros 0–15
- values `4097`–`8191` encode modifier combos

The TUI draws a 75% virtual keyboard from `03 05` when the device returns a
complete map. The built-in fallback follows the physical OK-HE-75: Esc, F1–F12,
Del and the knob on the function row; Ins/End/PgUp/PgDn in the right-hand
cluster; inverted-T arrows; ANSI modifiers and a 6.25u spacebar. Fallback
matrix rows follow those six physical rows, with columns numbered left to
right.

**Unverified:** the exact OK-HE-75 matrix row/column assignment on hardware.
`quackctl` prefers live `03 05` geometry when it is present.

## Performance / Hall-effect (category 4)

| Request | Meaning |
| --- | --- |
| `04 01 row col` | read one key |
| `04 02 row col …` | write one key |
| `04 03 00/01/02/03 row` | live ADC / travel / calibrate / key-status for a row |

Write/read payload after `row, col`:

| Offset | Field |
| --- | --- |
| 4 | mode: `0` fixed actuation, `1` rapid trigger |
| 5–6 | actuation point (µm) |
| 7–8 | release point (µm); official driver writes `0` |
| 9–10 | rapid-trigger first actuation (µm) |
| 11–12 | rapid-trigger press sensitivity (µm) |
| 13–14 | rapid-trigger release sensitivity (µm) |
| 15–16 | press deadzone (µm) |
| 17–18 | release deadzone (µm) |
| 19 | switch index (echo) |
| 20 | calibration flag (official driver writes `0`) |
| 21–22 | switch id |
| 23–24 | switch range |
| 25–26 | switch coefficient |

There is no “all keys” opcode; the configurator writes selected keys one at a
time. `quackctl` preserves the echo fields from a prior read when possible.

## Lighting (category 5)

The official configurator enumerates zones with `getLightingArea()`, which
sends `02 08 00` (`EffectAreaQuery`). The reply stores the zone count at byte
3, then 4 bytes per zone starting at byte 4: `index`, effect count, rows,
cols. Confirmed from live `index-CSDd6r4j.js` on 2026-12-25:

```
GFSLightingAreaQuery = () => N([Global, EffectAreaQuery, 0])  // 02 08 00
// reply: total = t[3]; for each zone: index, count, rows, cols
```

The lighting page then maps those indexes to names:

| Index | Protocol name | Official UI label |
| --- | --- | --- |
| 0 | `Keyboard` | Main Keyboard |
| 1 | `Decorate1` | Decorative1 |
| 2–5 | `Decorate2`–`Decorate5` | Decorative2–Decorative5 |

The UI builds decorative labels as `messages.lightingDecorate` (`Decorative`)
plus the zone number, which is why a two-zone board shows **Main Keyboard**
and **Decorative1**. Base, palette, and colour-correction packets put that
index in byte 2: `[5, 1|2, area, config, …]`. Decorative zones always use
single-lighting open/close (`0`/`1`).

`quackctl info` previously printed `lighting.area` from a base read of zone
0 only, so it always showed `"area": 0` even when `02 08 00` would have
reported more zones. Detection now uses the global area query.

Base effect:

| Request | Meaning |
| --- | --- |
| `05 01 area 00` | read base settings |
| `05 02 area 00 open mode luminance speed direction color` | write base settings |

Areas: `0` keyboard / main, `1`–`5` decorative zones.

| Field | Encoding |
| --- | --- |
| open | `0` off, `1` on. Dual-light boards also use `1` down, `2` up, `3` both |
| mode | effect index, see below |
| luminance | UI slider `0`–`100` |
| speed | UI slider `0`–`100` |
| direction | `0` forward, `1` backward |
| color | palette index; `0` is treated as the first / multicolour slot by the UI |

Palette:

- `05 01 area 01` read
- `05 02 area 01` + 8 × `(B, G, R, H)` write

Colour correction is `05 01/02 area 02` plus `R, G, B`.

Per-key lighting uses `05 03 00 page` to read and `05 04 00 page` to write
the main keyboard. The configurator flattens the 6×21 key matrix in row
order, independently of the dimensions returned by zone enumeration. Pages
0–8 hold up to 15 entries each starting at byte 4. Each entry is
`B, G, R, flag` with `FF` for an override and `00` to inherit the effect.
The TUI reads the page before editing one entry and preserves the other
bytes. Clearing only resets the flag. Direct-drive preview (command 5) is
unused. The Lighting pane has been tested on a physical keyboard.

Effect indices from the configurator enums:

| ID | Name |
| --- | --- |
| 0 | off / static (UI also uses open=0 to turn lighting off) |
| 1 | ripple |
| 2 | ebb-and-flow |
| 3 | ripple-gently |
| 4 | rotating-storm |
| 5 | lucky-rainbow |
| 6 | shining-rainbow |
| 7 | shining |
| 8 | moving-window |
| 9 | wave-transformation |
| 10 | shift |
| 11 | sine-curve |
| 12 | cloud-flow |
| 13 | blooming |
| 14 | rainbow |
| 15 | rainfall |
| 16 | jump |

**Unverified:** whether OK-HE-75 firmware accepts every effect index, and
whether brightness/speed are strictly `0`–`100` on this board. The UI sliders
use that range.

## Macros (category 7)

| Request | Meaning |
| --- | --- |
| `07 01 id` | read mode |
| `07 02 id valid actLo actHi repLo repHi mode` | write mode |
| `07 03 id offset` | read up to 15 actions |
| `07 04 id offset <actions>` | write a page of actions |

Reads use the mode's action count and request up to 15 actions per page.
The one-byte action offset limits quackctl to 256 addressable actions.
Actual device capacity and selector echoing still need hardware confirmation.

Each action is a `u32` LE:

- bit 31: `1` press, `0` release
- bits 30–16: delay ms (`≤ 32767`)
- bits 15–0: keycode

## Advanced keys (category 6)

Read/write header: `06 01/02 row col mode`.

Modes: `0` none, `1` DKS, `2` MPT, `3` MT, `4` TGL, `5` END, `6` SOCD, `7` RS.
SOCD and RS are two-packet writes that cross-link a pair of keys. Distances
are again millimetres × 1000.

`quackctl` documents this category and can be extended once a hardware capture
confirms OK-HE-75 support. The current CLI/TUI focus on keymap, lighting,
macros, and per-key actuation / rapid trigger.

## What still needs a physical keyboard or browser capture

1. Whether a second PID is used for a bootloader. Application mode is
   `3233:2603`.
2. The vendor interface usage page and usage from the interface 2 report
   descriptor. Matching no longer requires `0xFFB0` / `0xFF80`.
3. Whether input reports include a leading report ID on Linux hidraw.
4. Confirm live `03 05` geometry and the default keymap against a physical OK-HE-75.
5. Which lighting effect indices the OK-HE firmware actually implements.
6. Whether writes persist without `02 02` SaveParam.
7. Confirm the live `02 08 00` reply on a physical OK-HE-75 (expected: two
   zones, index 0 main keyboard and index 1 Decorative1 / side-underside
   accents) and that `05 02 01 …` writes change those accent lights.
8. A Chrome `chrome://device-log` or USB capture of connect + lighting toggle,
   to confirm response echoing and timing.

If you can provide `lsusb -v`, the hidraw report descriptor, or a WebHID
capture from `ok-he.duckyhub.io`, those items can be marked verified.
