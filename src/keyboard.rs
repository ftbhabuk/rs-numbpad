//! Milestone 4: emit keypresses through a virtual kernel keyboard (uinput).
//!
//! From the compositor's point of view this is indistinguishable from a real
//! keyboard plugged into the laptop, so no app-specific support is needed.

use std::io;

use uinput::device::Device;
use uinput::event::Keyboard;
use uinput::event::keyboard::{Key, KeyPad};

fn io_error(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(format!("uinput: {error}"))
}

/// A virtual keyboard device created through `/dev/uinput`.
pub struct VirtualKeyboard {
    device: Device,
}

impl VirtualKeyboard {
    pub fn new() -> io::Result<Self> {
        let device = uinput::default()
            .map_err(io_error)?
            .name("rs-numbpad")
            .map_err(io_error)?
            .event(Keyboard::All)
            .map_err(io_error)?
            .create()
            .map_err(io_error)?;

        println!("Created virtual keyboard 'rs-numbpad' via /dev/uinput");

        Ok(Self { device })
    }

    /// Type the character printed on the tapped cell.
    /// Returns false for cells we cannot represent yet (corner icons).
    pub fn tap(&mut self, key: &str) -> io::Result<bool> {
        match key {
            "7" => self.click_keypad(KeyPad::_7),
            "8" => self.click_keypad(KeyPad::_8),
            "9" => self.click_keypad(KeyPad::_9),
            "4" => self.click_keypad(KeyPad::_4),
            "5" => self.click_keypad(KeyPad::_5),
            "6" => self.click_keypad(KeyPad::_6),
            "1" => self.click_keypad(KeyPad::_1),
            "2" => self.click_keypad(KeyPad::_2),
            "3" => self.click_keypad(KeyPad::_3),
            "0" => self.click_keypad(KeyPad::_0),
            "SLASH" => self.click_keypad(KeyPad::Slash),
            "ASTERISK" => self.click_keypad(KeyPad::Asterisk),
            "MINUS" => self.click_keypad(KeyPad::Minus),
            "PLUS" => self.click_keypad(KeyPad::Plus),
            "PERIOD" => self.click_keypad(KeyPad::Dot),
            "RETURN" => self.click_keypad(KeyPad::Enter),
            "EQUAL" => self.click_keypad(KeyPad::Equal),
            "BACKSPACE" => self
                .device
                .click(&Keyboard::Key(Key::BackSpace))
                .map_err(io_error),
            // No keypad keysym for '%': use Shift+5 (US layout).
            "PERCENT" => {
                self.device
                    .press(&Keyboard::Key(Key::LeftShift))
                    .map_err(io_error)?;
                self.device
                    .click(&Keyboard::Key(Key::_5))
                    .map_err(io_error)?;
                self.device
                    .release(&Keyboard::Key(Key::LeftShift))
                    .map_err(io_error)
            }
            _ => return Ok(false),
        }?;

        self.device.synchronize().map_err(io_error)?;
        Ok(true)
    }

    fn click_keypad(&mut self, key: KeyPad) -> io::Result<()> {
        self.device.click(&key).map_err(io_error)
    }
}
