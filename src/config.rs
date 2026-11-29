//! Milestone 6: small human-readable config file.
//!
//! Stored at `~/.config/rs-numbpad/config.toml`. A default file is created
//! automatically on first run. Keys are simple `key = value` lines; `#` starts
//! a comment. No external crate needed.

use std::fs;
use std::io;
use std::path::PathBuf;

/// Settings mirrored from the tuned Python driver.
pub struct Config {
    /// Seconds between brightness steps while the top-left icon is held.
    pub brightness_step_secs: f64,
    /// Brightness level used when the numpad activates (e.g. `0x48`).
    pub default_level: u8,
    /// Whether to activate the LEDs at startup.
    pub start_active: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            brightness_step_secs: 0.2,
            default_level: 0x48,
            start_active: false,
        }
    }
}

fn config_path() -> io::Result<PathBuf> {
    let home = std::env::var("HOME").map_err(|_| io::Error::other("HOME is not set"))?;
    Ok(PathBuf::from(home).join(".config/rs-numbpad/config.toml"))
}

fn default_file() -> String {
    String::from(
        "# rs-numbpad configuration\n\
         # Seconds between brightness steps while holding the top-left icon\n\
         brightness_step_secs = 0.2\n\
         # Brightness on activation (0x01..=0x48; 0x41..=0x48 are the steps)\n\
         default_level = 0x48\n\
         # Light the LEDs as soon as the service starts\n\
         start_active = false\n",
    )
}

/// Load the config, creating a documented default file if none exists.
pub fn load() -> io::Result<Config> {
    let path = config_path()?;
    let mut config = Config::default();

    if !path.exists() {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, default_file())?;
        println!("Created default config: {}", path.display());
        return Ok(config);
    }

    let contents = fs::read_to_string(&path)?;
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();

        match key {
            "brightness_step_secs" => {
                if let Ok(parsed) = value.parse::<f64>() {
                    config.brightness_step_secs = parsed;
                }
            }
            "default_level" => {
                let cleaned = value.trim_start_matches("0x").trim_start_matches("0X");
                if let Ok(parsed) = u8::from_str_radix(cleaned, 16) {
                    config.default_level = parsed;
                }
            }
            "start_active" => {
                config.start_active = value.eq_ignore_ascii_case("true");
            }
            _ => {}
        }
    }

    Ok(config)
}
