//! macOS waits for a tester (NSWorkspace setDesktopImageURL, per screen, current Space only).
//! Every method answers `Unsupported` until then (the trait's defaults).

use crate::Desktop;

pub struct MacDesktop;

impl Desktop for MacDesktop {}
