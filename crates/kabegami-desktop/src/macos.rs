//! macOS waits for a tester (NSWorkspace setDesktopImageURL, per screen, current Space only).

use std::path::Path;

use crate::{Desktop, DesktopError, Monitor};

pub struct MacDesktop;

impl Desktop for MacDesktop {
    fn monitors(&self) -> Result<Vec<Monitor>, DesktopError> {
        Err(DesktopError::Unsupported)
    }

    fn set_wallpaper(&self, _monitor_id: &str, _image: &Path) -> Result<(), DesktopError> {
        Err(DesktopError::Unsupported)
    }
}
