#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "linux")]
mod x11;

#[cfg(target_os = "macos")]
pub use mac::{Present, clear_glass};
#[cfg(windows)]
pub use windows::{Present, clear_glass};
#[cfg(target_os = "linux")]
pub use x11::{Present, clear_glass};
