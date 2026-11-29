//! rs-numbpad — a tiny Rust driver for the ASUS NumberPad 2.0 (UX3402ZA).
//!
//! Usage:
//!   rs-numbpad             watch the touchpad (normal mode, used by the service)
//!
//! Debug modes are opt-in at build time:
//!   cargo run --features debug-tools -- blink
//!   cargo run --features debug-tools -- raw
//!   cargo run --features debug-tools -- verify

mod backlight;
mod config;
mod keyboard;
mod touchpad;

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "watch".into());

    let result = match mode.as_str() {
        "watch" => {
            println!("rs-numbpad — milestone 4: touchpad → virtual keyboard");
            let config = match config::load() {
                Ok(config) => config,
                Err(error) => {
                    eprintln!("Could not load config: {error}");
                    std::process::exit(1);
                }
            };
            match keyboard::VirtualKeyboard::new() {
                Ok(mut keyboard) => touchpad::watch(&mut keyboard, &config),
                Err(error) => {
                    eprintln!("Could not create virtual keyboard: {error}");
                    std::process::exit(1);
                }
            }
        }
        #[cfg(feature = "debug-tools")]
        "blink" => {
            println!("rs-numbpad — debug: backlight blink");
            backlight::blink()
        }
        #[cfg(feature = "debug-tools")]
        "raw" => {
            println!("rs-numbpad — debug: raw events");
            touchpad::watch_raw()
        }
        #[cfg(feature = "debug-tools")]
        "verify" => {
            println!("rs-numbpad — debug: verify virtual keyboard");
            touchpad::verify_virtual_keyboard()
        }
        other => {
            eprintln!("Unknown mode '{other}'. Use 'watch'.");
            std::process::exit(2);
        }
    };

    if let Err(error) = result {
        eprintln!("Error: {error}");
        eprintln!("Hint: stop the Python driver before testing this binary.");
        std::process::exit(1);
    }
}
