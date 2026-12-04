# rs-numbpad

Rust driver for the NumberPad built into the ASUS Zenbook UX3402ZA trackpad.

![NumberPad lit up on a Zenbook trackpad](assets/trackpad.jpg)

*Photo: Express.co.uk*

Tap the top-right corner to light up the printed keypad, then type on it like a
normal keyboard.

## Prerequisites

| Distro | Packages |
| --- | --- |
| Arch | `pacman -S rust cargo` |
| Debian / Ubuntu | `apt install rustc cargo udev` |
| Fedora | `dnf install rust cargo systemd` |

Load the virtual input module once: `sudo modprobe uinput`.

## Hardware

- Laptop: ASUS Zenbook UX3402ZA
- Touchpad: `ASUE140D:00 04F3:31B9`, found by name at runtime
- Layout: `up5401ea`, 5 × 4 cells plus two corner icons

## Permissions

The driver needs `/dev/uinput`, `/dev/hidrawN`, and `/dev/input/eventN`. logind
grants those to the active session when the devices carry the `uaccess` tag.
Example rules:

```udev
ACTION!="remove", SUBSYSTEM=="input", KERNEL=="event*", TAG+="uaccess"
ACTION!="remove", SUBSYSTEM=="hidraw", KERNEL=="i2c-ASUE140D:00", TAG+="uaccess"
SUBSYSTEM=="misc", KERNEL=="uinput", TAG+="uaccess"
```

Reload with `udevadm control --reload-rules && udevadm trigger`, then log in again.

## Build and install

```bash
git clone git@github.com:ftbhabuk/rs-numbpad.git
cd rs-numbpad
cargo build --release
install -Dm755 target/release/rs-numbpad ~/.local/bin/rs-numbpad
```

User service at `~/.config/systemd/user/rs-numbpad.service`:

```ini
[Unit]
Description=rs-numbpad — ASUS NumberPad driver
After=graphical-session.target

[Service]
Type=simple
ExecStart=%h/.local/bin/rs-numbpad watch
Restart=on-failure

[Install]
WantedBy=default.target
```

```bash
systemctl --user daemon-reload
systemctl --user enable --now rs-numbpad.service
```

## Configuration

`~/.config/rs-numbpad/config.toml` is written on first run:

```toml
brightness_step_secs = 0.2
default_level = 0x48
start_active = false
```

Restart the service after editing.

## Usage

| Gesture | Result |
| --- | --- |
| Tap top-right icon | Toggle keypad on/off |
| Tap a printed cell | Type that digit or operator while on |
| Tap top-left icon | Step brightness |
| Hold top-left icon | Cycle brightness at the configured interval |

`%` is sent as Shift+5, so it assumes a US-style keyboard layout.

## Troubleshooting

If the printed keypad does not light up, check the service log:

```bash
journalctl --user -u rs-numbpad.service -n 50
```

Look for `Found NumberPad backlight: /dev/hidrawN`. The driver discovers the
touchpad's hidraw node by its HID identity, so the `N` can change after a
reboot or device rescan without any config change. Keys are injected only
when the backlight command succeeds — a dark keypad never types numbers.

## Debug modes

These are excluded from the normal build:

```bash
cargo run --features debug-tools -- blink
cargo run --features debug-tools -- raw
cargo run --features debug-tools -- verify
```

## License

MIT — see `LICENSE`.

## Credits

The hardware protocol and layout geometry came from studying
[asus-numberpad-driver](https://github.com/asus-linux-drivers/asus-numberpad-driver).
This implementation is standalone and covers one laptop model.
