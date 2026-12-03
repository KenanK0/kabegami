//! Kabegami's platform layer: list the screens and apply a wallpaper to each of them.
//! Everything that differs between Windows, macOS and Linux lives behind [`Desktop`].
//! Windows comes first (step 3 of the plan); macOS and Linux compile but are not implemented yet.

use std::path::Path;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

/// A screen as the OS reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    /// Stable across reboots and re-plugging, so per-screen settings can be remembered.
    pub id: String,
    /// Physical pixels, not scaled ones (1920×1080, not 1536×864 at 125 %).
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, thiserror::Error)]
pub enum DesktopError {
    #[error("not supported on this system yet")]
    Unsupported,
    #[error("{0}")]
    Os(String),
}

pub trait Desktop {
    fn monitors(&self) -> Result<Vec<Monitor>, DesktopError>;
    fn set_wallpaper(&self, monitor_id: &str, image: &Path) -> Result<(), DesktopError>;
}

/// This system's implementation.
pub fn platform() -> Box<dyn Desktop> {
    #[cfg(windows)]
    return Box::new(windows::WindowsDesktop);
    #[cfg(target_os = "macos")]
    return Box::new(macos::MacDesktop);
    #[cfg(target_os = "linux")]
    return Box::new(linux::LinuxDesktop);
}
