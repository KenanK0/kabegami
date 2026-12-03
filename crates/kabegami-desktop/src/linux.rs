//! Linux is best effort: each desktop (GNOME, KDE, Hyprland...) needs its own code.
//! Every method answers `Unsupported` until then (the trait's defaults).

use crate::Desktop;

pub struct LinuxDesktop;

impl Desktop for LinuxDesktop {}
