//! Shared contract between the service, the watchdog and the UI.
pub mod board;
pub mod handback;
pub mod catalog;
pub mod control;
pub mod protocol;
#[cfg(windows)]
pub mod wmi_lock;
