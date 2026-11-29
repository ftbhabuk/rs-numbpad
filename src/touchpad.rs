//! MILESTONE 2 & 3 — not implemented yet.
//!
//! Planned responsibilities:
//!   * open `/dev/input/event10` (the ELAN touchpad, `04F3:31B9`)
//!   * read `EV_ABS` `ABS_MT_SLOT`, `ABS_MT_POSITION_X`, `ABS_MT_POSITION_Y`
//!   * track up to 5 simultaneous fingers
//!   * convert raw coordinates into grid cells from the `up5401ea` layout
//!
//! Crate we will use: `evdev`.
//!
//! Hardware facts observed on this machine:
//!   touchpad x range: 0..=3880
//!   touchpad y range: 0..=2299
//!   numpad active area after offsets: x 200..=3680, y 200..=2219
