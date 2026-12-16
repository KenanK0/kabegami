//! Kabegami's platform layer: list the screens, apply a wallpaper to each of them, and tell the
//! app when the system changes (unlock, screens plugged in, wake from sleep, saving modes).
//! Everything that differs between Windows, macOS and Linux lives behind [`Desktop`].
//! Windows comes first; macOS and Linux compile but answer [`DesktopError::Unsupported`].

use std::path::{Path, PathBuf};
use std::time::Duration;

pub mod autostart;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(any(target_os = "macos", test))]
mod panorama;
pub mod transition;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
mod windows_overlay;

/// A screen as the OS reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    /// Stable across reboots and re-plugging, so per-screen settings can be remembered.
    pub id: String,
    /// Physical pixels, not scaled ones (1920×1080, not 1536×864 at 125 %). On Windows this
    /// needs a per-monitor DPI-aware process, which Tauri apps are.
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
}

/// What the system says about saving energy and data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Conditions {
    /// The OS's battery saver is on.
    pub battery_saver: bool,
    /// The connection is metered (a phone's hotspot, a data plan).
    pub metered: bool,
}

impl Conditions {
    /// Downloads wait while this is true.
    pub fn saving(&self) -> bool {
        self.battery_saver || self.metered
    }
}

/// Something that should make the app react.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemEvent {
    /// The session was locked: nobody sees the wallpaper until it is unlocked.
    Locked,
    /// The user unlocked the session: time for a new wallpaper.
    Unlocked,
    /// A screen was plugged in or out, or its resolution changed. Often sent several times in a
    /// row: wait for things to settle before reacting.
    DisplaysChanged,
    /// The computer woke up from sleep: catch up on what was missed.
    Resumed,
    /// Another virtual desktop is on show, with a wallpaper of its own (macOS): it needs the
    /// current one.
    SpaceChanged,
}

#[derive(Debug, thiserror::Error)]
pub enum DesktopError {
    #[error("not supported on this system yet")]
    Unsupported,
    #[error("{0}")]
    Os(String),
}

/// Stops watching system events when dropped.
pub struct Watcher {
    stop: Option<Box<dyn FnOnce() + Send + Sync>>,
}

impl Watcher {
    pub fn new(stop: impl FnOnce() + Send + Sync + 'static) -> Self {
        Self {
            stop: Some(Box::new(stop)),
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop();
        }
    }
}

pub trait Desktop: Send + Sync {
    /// The screens currently plugged in.
    fn monitors(&self) -> Result<Vec<Monitor>, DesktopError> {
        Err(DesktopError::Unsupported)
    }

    /// Gives each screen its own picture (`(monitor id, image)`), filling it: a picture of
    /// another shape is cropped, never distorted.
    fn set_wallpapers(&self, _pictures: &[(String, PathBuf)]) -> Result<(), DesktopError> {
        Err(DesktopError::Unsupported)
    }

    /// Like [`set_wallpapers`](Desktop::set_wallpapers), with Kabegami's own transition
    /// ([`transition`]) lasting `duration`. Wherever it cannot be shown (the current wallpaper is
    /// unknown or unreadable, the desktop is laid out differently), the change is instant.
    fn set_wallpapers_with_transition(
        &self,
        pictures: &[(String, PathBuf)],
        _duration: Duration,
    ) -> Result<(), DesktopError> {
        self.set_wallpapers(pictures)
    }

    /// Stretches one picture across every screen.
    fn set_span(&self, _image: &Path) -> Result<(), DesktopError> {
        Err(DesktopError::Unsupported)
    }

    /// Whether the system's own slideshow is on. It would fight Kabegami for the wallpaper.
    fn slideshow_on(&self) -> Result<bool, DesktopError> {
        Err(DesktopError::Unsupported)
    }

    /// Turns the system's own slideshow off for good (also after the next sign-in), leaving
    /// `image` as the wallpaper of every screen.
    fn stop_slideshow(&self, _image: &Path) -> Result<(), DesktopError> {
        Err(DesktopError::Unsupported)
    }

    /// Battery saver and metered connection. Unknown counts as "not saving".
    fn conditions(&self) -> Conditions {
        Conditions::default()
    }

    /// Calls `on_event` from a background thread until the returned [`Watcher`] is dropped.
    fn watch(&self, _on_event: Box<dyn Fn(SystemEvent) + Send>) -> Result<Watcher, DesktopError> {
        Err(DesktopError::Unsupported)
    }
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
