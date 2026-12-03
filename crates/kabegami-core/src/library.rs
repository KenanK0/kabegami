//! The wallpaper folder and what Kabegami remembers about it, in SQLite.
//! Ported from `legacy/wallfetch/library.py`, which kept the same data in `state.json`.
//!
//! Only files recorded here are ever deleted: anything else in the folder (pictures the user put
//! there by hand) is left alone. Every change is committed at once, so an interrupted run never
//! leaves the folder and the database out of step.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use md5::{Digest, Md5};

pub const DB_FILENAME: &str = "library.db";

#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error("library database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("wallpaper folder: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T, E = LibraryError> = std::result::Result<T, E>;

/// A wallpaper file managed by Kabegami.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRecord {
    pub id: String,
    pub work: String,
    pub filename: String,
    /// UTC ISO 8601. Decides the rotation order: oldest first.
    pub added_at: String,
    pub md5: Option<String>,
}

/// A wallpaper that was refused, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejection {
    pub reason: String,
    /// `None` means the refusal is permanent (gone from Wallhaven, broken image). With tags, the
    /// refusal is checked again for each work, since the rules differ from one work to another.
    pub tag_names: Option<Vec<String>>,
    pub tag_ids: Option<Vec<u32>>,
    pub at: String,
}

/// Replaces the characters Windows refuses in file names.
pub fn sanitize_for_windows(_name: &str) -> String {
    todo!("step 2: port sanitize_for_windows, plus reserved names and trailing dots")
}

/// `[<work>] <id>.<ext>`, e.g. `[One Piece] 94x38z.png`.
pub fn work_filename(_work: &str, _id: &str, _ext: &str) -> String {
    todo!("step 2: port entry_filename")
}

/// Splits a Kabegami file name into `(work, id, ext)`.
pub fn parse_filename(_filename: &str) -> Option<(String, String, String)> {
    todo!("step 2: port FILENAME_RE")
}

/// Current UTC time with milliseconds, e.g. `2026-12-02T14:08:26.172+00:00`.
pub fn utc_now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, false)
}

pub fn md5_hex(data: &[u8]) -> String {
    Md5::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

pub struct Library {
    db_path: PathBuf,
    images_dir: PathBuf,
}

impl Library {
    /// Opens (or creates) the database, then reconciles it with the folder: records of files
    /// deleted by hand are dropped (their ids stay "seen"), and files named like Kabegami's own
    /// for one of `work_names` are adopted. A database that cannot be read is moved aside as
    /// `library.db.corrupt-<time>` and rebuilt from the folder.
    pub fn open(db_path: &Path, images_dir: &Path, _work_names: &[String]) -> Result<Self> {
        let _ = (db_path.to_path_buf(), images_dir.to_path_buf());
        todo!("step 2: SQLite schema, load, reconcile")
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    pub fn images_dir(&self) -> &Path {
        &self.images_dir
    }

    pub fn file(&self, _id: &str) -> Result<Option<FileRecord>> {
        todo!("step 2")
    }

    pub fn file_ids(&self) -> Result<BTreeSet<String>> {
        todo!("step 2")
    }

    pub fn set_added_at(&mut self, _id: &str, _added_at: &str) -> Result<()> {
        todo!("step 2")
    }

    /// Whether any work already has this wallpaper.
    pub fn has(&self, _id: &str) -> Result<bool> {
        todo!("step 2")
    }

    pub fn owner_of_md5(&self, _md5: &str) -> Result<Option<String>> {
        todo!("step 2")
    }

    pub fn is_seen(&self, _work: &str, _id: &str) -> Result<bool> {
        todo!("step 2")
    }

    pub fn seen(&self, _work: &str) -> Result<BTreeSet<String>> {
        todo!("step 2")
    }

    /// The work's wallpaper ids, oldest first.
    pub fn work_ids(&self, _work: &str) -> Result<Vec<String>> {
        todo!("step 2")
    }

    pub fn count(&self, _work: &str) -> Result<usize> {
        todo!("step 2")
    }

    pub fn rejection(&self, _id: &str) -> Result<Option<Rejection>> {
        todo!("step 2")
    }

    /// The page to resume from for one of the work's searches (1 when none was saved).
    pub fn get_cursor(&self, _work: &str, _key: &str) -> Result<u32> {
        todo!("step 2")
    }

    pub fn mark_seen(&mut self, _work: &str, _id: &str) -> Result<()> {
        todo!("step 2")
    }

    pub fn set_cursor(&mut self, _work: &str, _key: &str, _page: u32) -> Result<()> {
        todo!("step 2")
    }

    /// Records a file already in the folder; also marks the id as seen for the work.
    pub fn add(&mut self, _work: &str, _id: &str, _filename: &str, _md5: Option<&str>, _added_at: Option<&str>) -> Result<()> {
        todo!("step 2")
    }

    pub fn reject(&mut self, _id: &str, _reason: &str, _tags: Option<(&[String], &[u32])>) -> Result<()> {
        todo!("step 2")
    }

    /// Writes the image as `<name>.part`, renames it into place and records it. Returns the file
    /// name, or `None` when a file of that name already exists (it is never overwritten).
    pub fn store(&mut self, _work: &str, _id: &str, _ext: &str, _data: &[u8], _md5: &str) -> Result<Option<String>> {
        todo!("step 2")
    }

    /// Deletes the file and forgets it. The id stays seen.
    pub fn delete(&mut self, _id: &str) -> Result<()> {
        todo!("step 2")
    }

    /// Deletes the work's oldest wallpapers beyond `cap`. Returns their file names, oldest first.
    pub fn enforce_cap(&mut self, _work: &str, _cap: u32) -> Result<Vec<String>> {
        todo!("step 2")
    }

    /// Starts a new cycle for the work: only what is on disk stays seen, and searches restart
    /// from the first page. Returns whether a wallpaper seen before can now come back.
    pub fn reset_cycle(&mut self, _work: &str) -> Result<bool> {
        todo!("step 2")
    }

    /// Deletes the `.part` files an interrupted download left behind.
    pub fn remove_partial_downloads(&self) -> Result<()> {
        todo!("step 2")
    }
}
