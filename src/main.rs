//! rs-numbpad — a tiny Rust driver for the ASUS NumberPad 2.0 (UX3402ZA).
//!
//! Milestone 1: prove we can control the backlight from Rust.
//! Later milestones will add `touchpad` (reading finger coordinates) and
//! `keyboard` (emitting fake keypresses via uinput).

mod backlight;

fn main() {
    println!("rs-numbpad — milestone 1: backlight blink");

    if let Err(error) = backlight::blink() {
        eprintln!("Backlight error: {error}");
        eprintln!("Tip: make sure /dev/hidraw0 exists and is accessible.");
        std::process::exit(1);
    }

    println!("Done.");
}
