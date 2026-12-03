//! "Check my collection again": after the rules change (a new blocked tag, a smaller cap…),
//! find the wallpapers that no longer pass, show why, and delete them once the user confirms.
//! The rule-checking core of `legacy/wallfetch/clean.py`; its migration of old file names and
//! Reddit images is not needed any more.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use crate::library::{Library, LibraryError};
use crate::settings::EngineConfig;
use crate::wallhaven::{WallhavenApi, WallhavenError, WallpaperInfo};

/// Wallpaper details already fetched from Wallhaven, kept on disk so that previewing then
/// applying a recheck asks Wallhaven only once.
pub struct TagCache {
    _path: PathBuf,
    _entries: HashMap<String, Option<WallpaperInfo>>,
}

impl TagCache {
    pub fn open(_path: &Path) -> Self {
        todo!("step 2: load the JSON cache")
    }

    /// From the cache, or from Wallhaven on a miss. `None` when the wallpaper is gone.
    pub fn get(&mut self, _api: &mut dyn WallhavenApi, _id: &str) -> Result<Option<WallpaperInfo>, WallhavenError> {
        todo!("step 2")
    }

    pub fn flush(&self) -> std::io::Result<()> {
        todo!("step 2")
    }
}

/// A wallpaper that would be deleted, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
    pub id: String,
    pub filename: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecheckPlan {
    pub removals: Vec<Removal>,
    /// Wallpapers kept per work (every work listed, even at 0).
    pub kept: BTreeMap<String, usize>,
}

#[derive(Debug, thiserror::Error)]
pub enum RecheckError {
    #[error(transparent)]
    Wallhaven(#[from] WallhavenError),
    #[error(transparent)]
    Library(#[from] LibraryError),
}

/// Works out what no longer passes the rules, without changing anything.
pub fn plan(_config: &EngineConfig, _api: &mut dyn WallhavenApi, _library: &Library, _cache: &mut TagCache) -> Result<RecheckPlan, RecheckError> {
    todo!("step 2: port the rule checks of clean()")
}

/// Deletes what [`plan`] found, and remembers why so the wallpapers never come back.
pub fn apply(_plan: &RecheckPlan, _library: &mut Library) -> Result<(), LibraryError> {
    todo!("step 2")
}
