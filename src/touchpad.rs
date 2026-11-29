//! Milestone 2: read raw multitouch coordinates from the ELAN touchpad.
//!
//! We do NOT call `grab()` here — this milestone is only an observer. The
//! Python driver normally grabs the device, so stop it before running this:
//!
//! ```bash
//! systemctl --user stop asus_numberpad_driver@bbook.service
//! cargo run
//! ```
//!
//! The output is one compact line per touch frame, showing each active finger
//! slot with its (x, y) coordinates, e.g.:
//!
//! ```text
//! s0(1234,567)
//! s0(1240,572) s1(300,1800)
//! ```

use std::io;
use std::time::Instant;

use evdev::{Device, EventType};

/// Exact kernel device name on the UX3402ZA.
const TOUCHPAD_NAME: &str = "ASUE140D:00 04F3:31B9 Touchpad";

// Raw ABS event codes from linux/input-event-codes.h.
const ABS_MT_SLOT: u16 = 47;
const ABS_MT_POSITION_X: u16 = 53;
const ABS_MT_POSITION_Y: u16 = 54;
const ABS_MT_TRACKING_ID: u16 = 57;

// Raw SYN event codes.
const SYN_REPORT: u16 = 0;
const SYN_DROPPED: u16 = 3;

const MAX_SLOTS: usize = 5;

// Key events from linux/input-event-codes.h.
const BTN_TOUCH: u16 = 330; // 0x14a

// `up5401ea` grid geometry, measured by the Python driver on this machine.
const MINX: i32 = 200;
const MAXX: i32 = 3680;
const MINY: i32 = 200;
const MAXY: i32 = 2219;
const ICON_SIZE: i32 = 250;

const KEYS: [[&str; 5]; 4] = [
    ["7", "8", "9", "SLASH", "BACKSPACE"],
    ["4", "5", "6", "ASTERISK", "BACKSPACE"],
    ["1", "2", "3", "MINUS", "PERCENT"],
    ["0", "PERIOD", "RETURN", "PLUS", "EQUAL"],
];

/// Translate a touch position into the key printed at that spot.
fn map_to_key(x: i32, y: i32) -> &'static str {
    if x < ICON_SIZE && y < ICON_SIZE {
        return "TOP_LEFT_ICON";
    }
    if x > MAXX - ICON_SIZE && y < ICON_SIZE {
        return "TOP_RIGHT_ICON";
    }
    if x <= MINX || x >= MAXX || y <= MINY || y >= MAXY {
        return "OFFSET_AREA";
    }

    let column = ((x - MINX) * 5 / (MAXX - MINX)) as usize;
    let row = ((y - MINY) * 4 / (MAXY - MINY)) as usize;
    KEYS[row.min(3)][column.min(4)]
}

/// Find the touchpad by name instead of hardcoding `/dev/input/event10`,
/// because event numbers can change after a reboot or device rescan.
pub fn find_touchpad() -> io::Result<Device> {
    for (path, device) in evdev::enumerate() {
        if device.name() == Some(TOUCHPAD_NAME) {
            println!("Found touchpad: {} ({})", path.display(), TOUCHPAD_NAME);
            return Ok(device);
        }
    }

    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "touchpad with the expected name was not found",
    ))
}

/// Debug mode: print every raw event, and grab the device like the Python driver does.
pub fn watch_raw() -> io::Result<()> {
    let mut device = find_touchpad()?;
    device.grab()?;
    println!("RAW MODE (device grabbed) — every event below:");

    // `fetch_events()` only drains the currently buffered block; call it in
    // an outer loop so we keep waiting for new frames.
    loop {
        for event in device.fetch_events()? {
            println!(
                "type={:?} code={} value={}",
                event.event_type(),
                event.code(),
                event.value()
            );
        }
    }

    #[allow(unreachable_code)]
    Ok(())
}

/// Listen to our own virtual keyboard and print the injected key events.
/// This proves the uinput events actually reach the kernel.
pub fn verify_virtual_keyboard() -> io::Result<()> {
    use std::thread;
    use std::time::Duration;

    let mut device = loop {
        let found = evdev::enumerate().find(|(_, device)| device.name() == Some("rs-numbpad"));
        if let Some((path, device)) = found {
            println!("Found virtual keyboard: {}", path.display());
            break device;
        }
        thread::sleep(Duration::from_millis(200));
    };

    println!("Listening for injected keys. Press Ctrl-C to quit.");
    loop {
        for event in device.fetch_events()? {
            if event.event_type() == EventType::KEY && event.value() != 2 {
                println!("INJECTED KEY code={} value={}", event.code(), event.value());
            }
        }
    }

    #[allow(unreachable_code)]
    Ok(())
}

/// Watch finger movement until Ctrl-C, typing each tapped cell on `keyboard`.
pub fn watch(
    keyboard: &mut crate::keyboard::VirtualKeyboard,
    config: &crate::config::Config,
) -> io::Result<()> {
    let mut device = find_touchpad()?;

    println!("Watching coordinates and taps — tap cells on the NumberPad.");
    println!("Press Ctrl-C to quit.");

    // Each slot is `None` (finger lifted) or `Some((x, y))`.
    let mut slots: [Option<(i32, i32)>; MAX_SLOTS] = [None; MAX_SLOTS];
    let mut last_printed: [Option<(i32, i32)>; MAX_SLOTS] = [None; MAX_SLOTS];
    let mut current_slot: usize = 0;
    // Position captured when BTN_TOUCH goes down; used when it goes up.
    let mut tap_start: Option<(i32, i32)> = None;

    // Milestone 5 state, seeded from the config file.
    let levels: [u8; 8] = [0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48];
    let mut level_index = levels
        .iter()
        .position(|level| *level == config.default_level)
        .unwrap_or(levels.len() - 1);
    let mut active = config.start_active;
    let mut top_left_hold: Option<(Instant, (i32, i32))> = None;

    if active {
        match crate::backlight::activate(levels[level_index]) {
            Ok(()) => println!("Numpad ON at startup (0x{:02x})", levels[level_index]),
            Err(error) => eprintln!("Startup backlight error: {error}"),
        }
    }

    // `fetch_events` blocks until events arrive and transparently handles
    // SYN_DROPPED by injecting synthetic events to resynchronize state.
    // IMPORTANT: `fetch_events()` drains only one buffered block and then its
    // iterator ends. The outer loop is what keeps the watcher alive and
    // blocks waiting for the next frame.
    loop {
        for event in device.fetch_events()? {
            // While the top-left icon is held, cycle brightness every 0.2s.
            if let Some((started, origin)) = top_left_hold {
                if started.elapsed().as_secs_f64() >= config.brightness_step_secs {
                    level_index = (level_index + 1) % levels.len();
                    match crate::backlight::set_backlight(levels[level_index]) {
                        Ok(()) => println!("BRIGHTNESS -> 0x{:02x}", levels[level_index]),
                        Err(error) => eprintln!("backlight error: {error}"),
                    }
                    top_left_hold = Some((Instant::now(), origin));
                }
            }

            let kind = event.event_type();
            let code = event.code();
            let value = event.value();

            if kind == EventType::ABSOLUTE {
                match code {
                    ABS_MT_SLOT => {
                        if value >= 0 && (value as usize) < MAX_SLOTS {
                            current_slot = value as usize;
                        }
                    }
                    ABS_MT_POSITION_X | ABS_MT_POSITION_Y => {
                        let (x, y) = slots[current_slot].unwrap_or((0, 0));
                        let updated = if code == ABS_MT_POSITION_X {
                            (value, y)
                        } else {
                            (x, value)
                        };
                        slots[current_slot] = Some(updated);
                    }
                    ABS_MT_TRACKING_ID => {
                        // -1 means this finger was lifted.
                        if value == -1 {
                            slots[current_slot] = None;
                        }
                    }
                    _ => {}
                }
            } else if kind == EventType::KEY && code == BTN_TOUCH {
                if value == 1 {
                    // Finger down: remember where it landed.
                    tap_start =
                        slots[current_slot].or_else(|| slots.iter().flatten().copied().next());
                    if let Some(pos) = tap_start {
                        if pos.0 < ICON_SIZE && pos.1 < ICON_SIZE {
                            top_left_hold = Some((Instant::now(), pos));
                        }
                    }
                } else if value == 0 {
                    // Finger up: resolve the tap into a grid key.
                    if let Some((x, y)) = tap_start.take() {
                        let name = map_to_key(x, y);
                        println!("TAP ({x},{y}) -> {name}");

                        match name {
                            "TOP_RIGHT_ICON" => {
                                active = !active;
                                let result = if active {
                                    crate::backlight::activate(levels[level_index])
                                } else {
                                    crate::backlight::deactivate()
                                };
                                match result {
                                    Ok(()) => {
                                        println!("  numpad {}", if active { "ON" } else { "OFF" })
                                    }
                                    Err(error) => eprintln!("  backlight error: {error}"),
                                }
                            }
                            "TOP_LEFT_ICON" => {
                                if let Some((started, _)) = top_left_hold.take() {
                                    if started.elapsed().as_secs_f64() < config.brightness_step_secs
                                    {
                                        level_index = (level_index + 1) % levels.len();
                                        if active {
                                            match crate::backlight::set_backlight(
                                                levels[level_index],
                                            ) {
                                                Ok(()) => println!(
                                                    "  BRIGHTNESS -> 0x{:02x}",
                                                    levels[level_index]
                                                ),
                                                Err(error) => {
                                                    eprintln!("  backlight error: {error}")
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            _ if active => match keyboard.tap(name) {
                                Ok(true) => println!("  typed {name}"),
                                Ok(false) => println!("  (no key bound for {name})"),
                                Err(error) => eprintln!("  key injection failed: {error}"),
                            },
                            _ => println!("  (numpad inactive — tap the top-right icon first)"),
                        }
                    }
                }
            } else if kind == EventType::SYNCHRONIZATION {
                match code {
                    SYN_REPORT => {
                        // A SYN_REPORT closes one frame: now the slot values are
                        // consistent, so it is safe to print them.
                        if slots != last_printed {
                            let active: Vec<String> = slots
                                .iter()
                                .enumerate()
                                .filter_map(|(index, slot)| {
                                    slot.map(|(x, y)| format!("s{index}({x},{y})"))
                                })
                                .collect();

                            if !active.is_empty() {
                                println!("{}", active.join(" "));
                            }

                            last_printed = slots;
                        }
                    }
                    SYN_DROPPED => println!("[SYN_DROPPED] kernel dropped events, resynced"),
                    _ => {}
                }
            }
        }
    }

    #[allow(unreachable_code)]
    Ok(())
}
