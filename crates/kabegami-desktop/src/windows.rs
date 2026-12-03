//! Windows (IDesktopWallpaper) arrives in step 3 of the plan.

use std::path::Path;

use crate::{Desktop, DesktopError, Monitor};

pub struct WindowsDesktop;

impl Desktop for WindowsDesktop {
    fn monitors(&self) -> Result<Vec<Monitor>, DesktopError> {
        Err(DesktopError::Unsupported)
    }

    fn set_wallpaper(&self, _monitor_id: &str, _image: &Path) -> Result<(), DesktopError> {
        Err(DesktopError::Unsupported)
    }
}
