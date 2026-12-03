//! One download run: fill every work up to its quota, then rotate out the oldest beyond its cap.
//! Ported from `legacy/wallfetch/fetch.py`.
//!
//! Searches are pulled one page at a time, only when needed: the number and order of API calls,
//! and the page each search resumes from, depend on it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::library::{Library, LibraryError};
use crate::settings::EngineConfig;
use crate::wallhaven::WallhavenApi;

/// Range of the "top of the month" listing read before all-time favourites.
pub const TOPLIST_RANGE: &str = "1M";
pub const TOPLIST_PAGES: u32 = 3;

/// Stops a run between two wallpapers (the Stop button, quitting the app).
#[derive(Debug, Clone, Default)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// What happened to one work during a run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkReport {
    pub name: String,
    pub target: u32,
    pub downloaded: u32,
    pub rejected: u32,
    pub removed: u32,
    /// No candidate was left before the target was reached.
    pub exhausted: bool,
    /// Everything had been seen, so wallpapers rotated out earlier were allowed back.
    pub new_cycle: bool,
    /// The work failed (the others still ran).
    pub error: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("the download run was stopped")]
    Cancelled,
    #[error(transparent)]
    Library(#[from] LibraryError),
}

pub struct Fetcher<'a> {
    _config: &'a EngineConfig,
    _api: &'a mut dyn WallhavenApi,
    _library: &'a mut Library,
    _cancel: CancelFlag,
}

impl<'a> Fetcher<'a> {
    pub fn new(config: &'a EngineConfig, api: &'a mut dyn WallhavenApi, library: &'a mut Library, cancel: CancelFlag) -> Self {
        Self { _config: config, _api: api, _library: library, _cancel: cancel }
    }

    /// Works in the user's order, then discovery with the slots exhausted works left unused.
    pub fn run(&mut self) -> Result<Vec<WorkReport>, FetchError> {
        todo!("step 2: port Fetcher.run")
    }
}
