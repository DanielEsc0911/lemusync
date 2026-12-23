//! `lemusyncd` internals: the run loop around `engine::Service`, logging, desktop presence
//! (tray, notifications, power), the tray view and the GUI and
//! emulator launches.
//! Spec: docs/specs/architecture.md §Process model.

pub mod activity;
pub mod gui;
pub mod i18n;
pub mod launcher;
pub mod logging;
pub mod notices;
pub mod platform;
pub mod run;
pub mod view;
