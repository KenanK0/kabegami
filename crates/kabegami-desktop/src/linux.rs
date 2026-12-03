//! Linux is best effort: each desktop (GNOME, KDE, Hyprland...) needs its own code.

use std::path::Path;

use crate::{Desktop, DesktopError, Monitor};

pub struct LinuxDesktop;

impl Desktop for LinuxDesktop {
    fn monitors(&self) -> Result<Vec<Monitor>, DesktopError> {
        Err(DesktopError::Unsupported)
    }

    fn set_wallpaper(&self, _monitor_id: &str, _image: &Path) -> Result<(), DesktopError> {
        Err(DesktopError::Unsupported)
    }
}
