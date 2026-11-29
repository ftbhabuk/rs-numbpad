//! MILESTONE 4 — not implemented yet.
//!
//! Planned responsibilities:
//!   * create a virtual keyboard device through `/dev/uinput`
//!   * emit `EV_KEY` press/release events for numpad keys
//!   * emit `XF86Calculator` for the top-left swipe gesture
//!
//! Crate we will use: `uinput`.
//!
//! This is what makes every application believe a real numpad is plugged in.
//! The Linux compositor cannot tell the difference between these synthetic
//! key events and events from a physical keyboard.
