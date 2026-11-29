# rs-numbpad

A tiny, purpose-built Rust driver for the **ASUS NumberPad 2.0** built into the
**Zenbook UX3402ZA** trackpad.

![ASUS Zenbook trackpad NumberPad](assets/trackpad.jpg)

No Python runtime, no telemetry, no support for dozens of other laptops — just
one machine, one layout, one small binary.

## Features

- Tap the top-right corner to turn the illuminated numpad on/off
- Tap the printed cells to type digits and operators via a virtual keyboard
- Tap or hold the top-left icon to step through LED brightness levels
- Config file with three sane defaults
- Runs as a systemd user service; starts at login
- Optional debug modes behind a Cargo feature

## How it works

```
  finger → touchpad (evdev) → grid mapping → virtual keyboard (uinput) → compositor
                                    │
                                    └── HID feature report (hidraw) → LEDs
```

Three kernel interfaces are used:

| Interface | Path | Purpose |
| --- | --- | --- |
| evdev | `/dev/input/eventN` | read raw multitouch coordinates |
| uinput | `/dev/uinput` | create a virtual keyboard that emits real keypresses |
| hidraw | `/dev/hidrawN` | send the 5-byte feature report that controls the LEDs |

The activation sequence sends `0x60` (unlock), `0x01` (on), then a brightness
level (`0x41`–`0x48`). Sending only the brightness level does **not** light the
LEDs. This detail came from studying the upstream Python driver.

## Supported hardware

- **Laptop:** ASUS Zenbook UX3402ZA (`Zenbook UX3402ZA_UX3402ZA`)
- **Touchpad:** `ASUE140D:00 04F3:31B9` (found by name, so event numbers don't matter)
- **Layout:** `up5401ea` — 5 columns × 4 rows with top-left/top-right corner icons

Other ASUS models are intentionally out of scope.

## Install / build

```bash
cd ~/projects/rs-numbpad
cargo build --release
install -Dm755 target/release/rs-numbpad ~/.local/bin/rs-numbpad
```

Create the systemd user service at
`~/.config/systemd/user/rs-numbpad.service`:

```ini
[Unit]
Description=rs-numbpad — Rust ASUS NumberPad driver (UX3402ZA)
After=graphical-session.target

[Service]
Type=simple
ExecStart=/home/YOUR_USER/.local/bin/rs-numbpad watch
Restart=on-failure
RestartSec=1

[Install]
WantedBy=default.target
```

Then:

```bash
systemctl --user daemon-reload
systemctl --user enable --now rs-numbpad.service
```

The driver needs access to `/dev/uinput`, `/dev/hidrawN`, and `/dev/input/eventN`.
On this machine udev rules with `TAG+="uaccess"` provide that access.

## Configuration

The config file is created automatically on first run at
`~/.config/rs-numbpad/config.toml`:

```toml
# Seconds between brightness steps while holding the top-left icon
brightness_step_secs = 0.2

# Brightness level used on activation
default_level = 0x48

# Light the LEDs as soon as the service starts
start_active = false
```

After editing: `systemctl --user restart rs-numbpad.service`.

## Usage

| Gesture | Result |
| --- | --- |
| Tap top-right icon | Toggle numpad ON/OFF (LEDs follow) |
| Tap a printed cell | Type that digit/operator (only while ON) |
| Tap top-left icon | Step brightness one level |
| Hold top-left icon | Cycle brightness every `brightness_step_secs` |

`%` is sent as Shift+5. The corner icons themselves do not type anything.

## Debug modes

Debug modes are not compiled into the normal binary. Build with the feature:

```bash
cargo run --features debug-tools -- blink   # blink LEDs
cargo run --features debug-tools -- raw     # dump raw evdev events
cargo run --features debug-tools -- verify  # watch injected uinput events
```

If another process has grabbed the touchpad (e.g. a leftover driver), stop it
first — an evdev grab redirects all events to the grabber.

## Troubleshooting

```bash
systemctl --user status rs-numbpad.service
journalctl --user -u rs-numbpad.service -f
ls -l /dev/uinput /dev/hidraw*
udevadm info --query=property --name=/dev/hidraw0
```

- LEDs don't light → check `hidraw` permissions and the unlock sequence above
- Digits don't type → check `/dev/uinput` access and that the numpad is ON
- Wrong keys → check the `up5401ea` grid constants in `src/touchpad.rs`

## Project files

| File | Purpose |
| --- | --- |
| `src/main.rs` | entry point / mode selection |
| `src/touchpad.rs` | evdev discovery, multitouch, grid mapping, gestures |
| `src/keyboard.rs` | uinput virtual keyboard and key emission |
| `src/backlight.rs` | HID feature report / LED control |
| `src/config.rs` | tiny `key = value` config parser |

## Credits

Hardware protocol research was based on the excellent
[asus-numberpad-driver](https://github.com/asus-linux-drivers/asus-numberpad-driver)
project. This Rust implementation is original and limited to one laptop model.
