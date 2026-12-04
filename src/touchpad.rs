//! Touchpad side of the driver: find the ELAN device, track multitouch slots,
//! map taps onto the `up5401ea` grid, and handle the two corner icons.
//!
//! Coordinates arrive as `ABS_MT_*` events over evdev. A tap is bracketed by
//! `BTN_TOUCH` down/up. The device is not grabbed — an evdev grab would stop
//! the compositor from receiving normal pointer events.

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
const SYN_DROPPED: u16 = 3;

const MAX_SLOTS: usize = 5;

// Key events from linux/input-event-codes.h.
const BTN_TOUCH: u16 = 330; // 0x14a

// `up5401ea` grid geometry.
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

/// Debug mode: grab the device and print every raw event.
#[cfg(feature = "debug-tools")]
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

#[cfg(feature = "debug-tools")]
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
// Nested `if let` blocks are intentional: let-chains trip older rust-analyzer
// versions used by some editors. Keep this file parseable by every toolchain.
#[allow(clippy::collapsible_if)]
pub fn watch(
    keyboard: &mut crate::keyboard::VirtualKeyboard,
    config: &crate::config::Config,
) -> io::Result<()> {
    let mut device = find_touchpad()?;

    // Each slot is `None` (finger lifted) or `Some((x, y))`.
    let mut slots: [Option<(i32, i32)>; MAX_SLOTS] = [None; MAX_SLOTS];
    let mut current_slot: usize = 0;
    // Where each finger landed; consumed on BTN_TOUCH up. Capturing per slot
    // avoids a stale/palm coordinate being typed when several fingers move.
    let mut tap_starts: [Option<(i32, i32)>; MAX_SLOTS] = [None; MAX_SLOTS];
    let mut last_motion_slot: usize = 0;

    // Runtime state, seeded from the config file. `active` only changes when
    // the hardware accepted the matching backlight command, so typing can
    // never run while the display is dark.
    let levels: [u8; 8] = [0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48];
    let mut level_index = levels
        .iter()
        .position(|level| *level == config.default_level)
        .unwrap_or(levels.len() - 1);
    let mut active = false;
    let mut top_left_hold: Option<(Instant, (i32, i32))> = None;

    // Reconcile the LEDs with the config at startup. A stale lit display from
    // a previous run (or firmware) must not disagree with our `active` flag.
    let startup_result = if config.start_active {
        crate::backlight::activate(levels[level_index])
    } else {
        crate::backlight::deactivate()
    };
    match startup_result {
        Ok(()) => {
            active = config.start_active;
            println!(
                "Numpad {} at startup (0x{:02x})",
                if active { "ON" } else { "OFF" },
                levels[level_index]
            );
        }
        Err(error) => eprintln!("Startup backlight error: {error} — typing stays disabled"),
    }

    // Diagnostic: the kernel can tell us the level actually set. Informational
    // only — if the report is unsupported, command success remains the source
    // of truth for `active`.
    match crate::backlight::current_level() {
        Ok(Some(level)) => println!("Backlight reports level 0x{level:02x}"),
        Ok(None) => println!("Backlight readback not supported by this firmware"),
        Err(error) => eprintln!("Backlight readback unavailable: {error}"),
    }

    // `fetch_events` blocks until events arrive and transparently handles
    // SYN_DROPPED by injecting synthetic events to resynchronize state.
    // IMPORTANT: `fetch_events()` drains only one buffered block and then its
    // iterator ends. The outer loop is what keeps the watcher alive and
    // blocks waiting for the next frame.
    loop {
        for event in device.fetch_events()? {
            // While the top-left icon is held, cycle brightness at the configured interval.
            // Only while active: writing a level while the pad is off could light
            // the LEDs without `active` ever becoming true.
            if let Some((started, origin)) = top_left_hold {
                if active && started.elapsed().as_secs_f64() >= config.brightness_step_secs {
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
                        last_motion_slot = current_slot;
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
                    // Finger down: snapshot every tracked finger. The slot
                    // that moved last is the deliberate tap; the others are
                    // ignored instead of being typed as phantom keys.
                    for (slot, position) in slots.iter().enumerate() {
                        tap_starts[slot] = *position;
                    }
                    if tap_starts.iter().all(Option::is_none) {
                        if let Some(position) = slots.iter().flatten().copied().next() {
                            tap_starts[last_motion_slot] = Some(position);
                        }
                    }
                    if let Some(pos) = tap_starts[last_motion_slot] {
                        if pos.0 < ICON_SIZE && pos.1 < ICON_SIZE {
                            top_left_hold = Some((Instant::now(), pos));
                        }
                    }
                } else if value == 0 {
                    // Finger up: resolve the tap into a grid key.
                    let tap_start = tap_starts[last_motion_slot]
                        .or_else(|| tap_starts.iter().flatten().copied().next());
                    tap_starts = [None; MAX_SLOTS];
                    if let Some((x, y)) = tap_start {
                        let name = map_to_key(x, y);
                        println!("TAP ({x},{y}) -> {name}");

                        match name {
                            "TOP_RIGHT_ICON" => {
                                // Commit `active` only when the LEDs actually
                                // obeyed. Flipping it on a failed write is what
                                // produced typing with a dark display.
                                let next = !active;
                                let result = if next {
                                    crate::backlight::activate(levels[level_index])
                                } else {
                                    crate::backlight::deactivate()
                                };
                                match result {
                                    Ok(()) => {
                                        active = next;
                                        println!("  numpad {}", if active { "ON" } else { "OFF" });
                                    }
                                    Err(error) => {
                                        eprintln!("  backlight error: {error}");
                                        eprintln!(
                                            "  state unchanged ({}); no keys injected",
                                            if active { "ON" } else { "OFF" }
                                        );
                                    }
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
            } else if kind == EventType::SYNCHRONIZATION && code == SYN_DROPPED {
                eprintln!("[SYN_DROPPED] kernel dropped events, resynced");
            }
        }
    }

    #[allow(unreachable_code)]
    Ok(())
}
