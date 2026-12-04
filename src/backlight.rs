//! LED control through the touchpad's HID feature report.
//!
//! The ELAN touchpad exposes a hidraw node (for example `/dev/hidraw2`). A
//! five-byte feature report written with `HIDIOCSFEATURE` controls the
//! backlight:
//!
//! ```text
//! [ 0x0d, 0x14, 0x03, <level>, 0xad ]
//! ```
//!
//! Activation needs `0x60` (unlock) and `0x01` (on) before the level; sending
//! only a brightness level leaves the LEDs dark.
//!
//! The hidraw number is NOT stable: on this machine `/dev/hidraw0` became
//! `/dev/hidraw2` after a device rescan. We find the node by the touchpad's
//! HID identity in sysfs for every operation instead of hardcoding a path.

use std::fs::{self, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::Once;
#[cfg(feature = "debug-tools")]
use std::thread;
#[cfg(feature = "debug-tools")]
use std::time::Duration;

/// HIDIOCSFEATURE with a 5-byte payload: `_IOC(RW, 'H', 0x06, 5)`.
const HIDIOCSFEATURE_5: libc::c_ulong = 0xC0054806;
/// HIDIOCGFEATURE with a 5-byte payload: `_IOC(RW, 'H', 0x07, 5)`.
const HIDIOCGFEATURE_5: libc::c_ulong = 0xC0054807;

const HIDRAW_SYSFS: &str = "/sys/class/hidraw";
const HIDRAW_DEV: &str = "/dev";

/// sysfs identity of the ELAN touchpad on the UX3402ZA.
const TOUCHPAD_HID_PHYS: &str = "i2c-ASUE140D:00";
const TOUCHPAD_HID_ID: &str = "0018:000004F3:000031B9";

/// Backlight values used by the `up5401ea` layout.
pub const OFF: u8 = 0x00;
pub const ON: u8 = 0x01;
pub const UNLOCK: u8 = 0x60;

static ANNOUNCE: Once = Once::new();

/// Does this `device/uevent` blob belong to our touchpad?
fn is_touchpad_uevent(uevent: &str) -> bool {
    uevent.lines().any(|line| {
        line == format!("HID_PHYS={TOUCHPAD_HID_PHYS}")
            || line == format!("HID_ID={TOUCHPAD_HID_ID}")
    })
}

/// Find the touchpad's current hidraw node by its HID identity.
pub fn find_hidraw() -> io::Result<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(entries) = fs::read_dir(HIDRAW_SYSFS) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with("hidraw") {
                continue;
            }
            let Ok(uevent) = fs::read_to_string(entry.path().join("device/uevent")) else {
                continue;
            };
            if is_touchpad_uevent(&uevent) {
                candidates.push(Path::new(HIDRAW_DEV).join(name.as_ref()));
            }
        }
    }

    // hidraw2 sorts before hidraw10; keep discovery deterministic.
    candidates.sort();

    if candidates.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "no hidraw device with HID_PHYS={TOUCHPAD_HID_PHYS} or HID_ID={TOUCHPAD_HID_ID}"
            ),
        ));
    }

    for path in &candidates {
        if OpenOptions::new().read(true).write(true).open(path).is_ok() {
            ANNOUNCE.call_once(|| println!("Found NumberPad backlight: {}", path.display()));
            return Ok(path.clone());
        }
    }

    let found = candidates
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("found {found} but cannot open it — check uaccess permissions"),
    ))
}

/// Send one feature report to the currently resolved touchpad node.
fn write_report_once(path: &Path, level: u8) -> io::Result<()> {
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    let mut report = [0x0du8, 0x14, 0x03, level, 0xad];

    // SAFETY: `report` is a live 5-byte buffer, and the ioctl request code
    // encodes that exact length, so the kernel will not write past it.
    let result = unsafe { libc::ioctl(file.as_raw_fd(), HIDIOCSFEATURE_5, report.as_mut_ptr()) };

    if result < 0 {
        return Err(io::Error::last_os_error());
    }

    Ok(())
}

/// Send one feature report, retrying once against a freshly resolved node.
/// Suspend/resume or a driver reload can renumber hidraw nodes mid-run.
pub fn set_backlight(level: u8) -> io::Result<()> {
    let path = find_hidraw()?;
    match write_report_once(&path, level) {
        Ok(()) => Ok(()),
        Err(first_error) => {
            eprintln!(
                "backlight: write to {} failed ({first_error}); rescanning hidraw nodes",
                path.display()
            );
            let path = find_hidraw()?;
            write_report_once(&path, level)
        }
    }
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

/// Best-effort read of the current backlight level via `HIDIOCGFEATURE`.
///
/// Returns `Ok(None)` when the firmware answers with an unexpected report;
/// some firmwares do not implement GET_FEATURE for this report id. Callers
/// must not depend on this for typing — it is for diagnostics/state checks.
pub fn current_level() -> io::Result<Option<u8>> {
    let path = find_hidraw()?;
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    let mut report = [0x0du8, 0u8, 0u8, 0u8, 0u8];

    // SAFETY: same 5-byte buffer argument as the SET ioctl above.
    let result = unsafe { libc::ioctl(file.as_raw_fd(), HIDIOCGFEATURE_5, report.as_mut_ptr()) };
    if result < 0 {
        return Err(io::Error::last_os_error());
    }

    // Report id included: [0d 14 03 level ad]. Some firmwares strip the id:
    // [14 03 level ad 00]. Accept both shapes.
    if report[0] == 0x0d && report[1] == 0x14 && report[2] == 0x03 && report[4] == 0xad {
        Ok(Some(report[3]))
    } else if report[0] == 0x14 && report[1] == 0x03 && report[3] == 0xad {
        Ok(Some(report[2]))
    } else {
        Ok(None)
    }
}

#[cfg(feature = "debug-tools")]
/// Debug only: turn the LEDs on, wait, then turn them off.
pub fn blink() -> io::Result<()> {
    println!("NumberPad: turning LEDs ON (level 0x01)...");
    set_backlight(ON)?;

    thread::sleep(Duration::from_secs(3));

    println!("NumberPad: turning LEDs OFF...");
    set_backlight(OFF)
}

#[cfg(test)]
mod tests {
    use super::is_touchpad_uevent;

    #[test]
    fn matches_touchpad_by_phys_or_id() {
        assert!(is_touchpad_uevent(
            "DRIVER=hid-multitouch\nHID_ID=0018:000004F3:000031B9\nHID_NAME=ASUE140D:00 04F3:31B9\nHID_PHYS=i2c-ASUE140D:00\n"
        ));
        assert!(is_touchpad_uevent("HID_ID=0018:000004F3:000031B9\n"));
        assert!(!is_touchpad_uevent("HID_PHYS=i2c-OTHER:00\n"));
        assert!(!is_touchpad_uevent(""));
    }
}
