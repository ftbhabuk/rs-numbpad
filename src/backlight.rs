//! Control the NumberPad LEDs through the touchpad's HID feature report.
//!
//! The ELAN touchpad exposes a hidraw node (`/dev/hidraw0`). Writing a
//! 5-byte HID *feature report* to it toggles the backlight. This is the same
//! command the Windows driver sends; we are not using any proprietary code,
//! just the documented-by-observation hardware protocol:
//!
//! ```text
//! [ 0x0d, 0x14, 0x03, <level>, 0xad ]
//!   ^     ^     ^      ^        ^
//!   |     |     |      |        checksum / trailing byte
//!   |     |     |      brightness: 0x00 = off, 0x01 = on, 0x41..0x48 = levels
//!   |     |     command id (0x03 = set backlight)
//!   |     report payload length / sub-command
//!   report id (0x0d)
//! ```
//!
//! The Linux ioctl request code is built as:
//! `_IOC(_IOC_READ | _IOC_WRITE, 'H', 0x06, 5)` == `0xC0054806`.

use std::fs::OpenOptions;
use std::io;
use std::os::fd::AsRawFd;
#[cfg(feature = "debug-tools")]
use std::thread;
#[cfg(feature = "debug-tools")]
use std::time::Duration;

/// HIDIOCSFEATURE with a 5-byte payload.
const HIDIOCSFEATURE_5: libc::c_ulong = 0xC0054806;

const HIDRAW_PATH: &str = "/dev/hidraw0";

/// Backlight values used by the existing Python driver's `up5401ea` layout.
pub const OFF: u8 = 0x00;
pub const ON: u8 = 0x01;
pub const UNLOCK: u8 = 0x60;
#[allow(dead_code)] // used by the brightness milestone
pub const LEVEL_MIN: u8 = 0x41;
#[allow(dead_code)] // used by the brightness milestone
pub const LEVEL_MAX: u8 = 0x48;

/// Send one feature report to the touchpad.
pub fn set_backlight(level: u8) -> io::Result<()> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(HIDRAW_PATH)?;

    let mut report = [0x0du8, 0x14, 0x03, level, 0xad];

    // SAFETY: `report` is a live 5-byte buffer, and the ioctl request code
    // encodes that exact length, so the kernel will not write past it.
    let result = unsafe { libc::ioctl(file.as_raw_fd(), HIDIOCSFEATURE_5, report.as_mut_ptr()) };

    if result < 0 {
        return Err(io::Error::last_os_error());
    }

    Ok(())
}

/// Activate the NumberPad: both 0x60 (unlock) and 0x01 (on) are required
/// before a brightness level will actually light the LEDs.
pub fn activate(level: u8) -> io::Result<()> {
    set_backlight(UNLOCK)?;
    set_backlight(ON)?;
    set_backlight(level)
}

/// Deactivate the NumberPad.
pub fn deactivate() -> io::Result<()> {
    set_backlight(OFF)
}

#[cfg(feature = "debug-tools")]
/// Debug only: turn the LEDs on, wait, then turn them off.
/// This is our first tangible proof that Rust can talk to the hardware.
pub fn blink() -> io::Result<()> {
    println!("NumberPad: turning LEDs ON (level 0x01)...");
    set_backlight(ON)?;

    thread::sleep(Duration::from_secs(3));

    println!("NumberPad: turning LEDs OFF...");
    set_backlight(OFF)
}
