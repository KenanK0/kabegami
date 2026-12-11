//! The wallpaper folder and what Kabegami remembers about it, in SQLite.
//! Ported from `legacy/wallfetch/library.py`, which kept the same data in `state.json`.
//!
//! Only files recorded here are ever deleted: anything else in the folder (pictures the user put
//! there by hand) is left alone. Every change is committed at once, so an interrupted run never
//! leaves the folder and the database out of step.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use md5::{Digest, Md5};
use regex::Regex;
use rusqlite::{Connection, ErrorCode, OptionalExtension, params};

pub const DB_FILENAME: &str = "library.db";

/// After this many failed downloads of the same wallpaper (over several runs), give up on it.
pub const MAX_DOWNLOAD_FAILURES: u32 = 3;

const SCHEMA_VERSION: i32 = 6;

/// Step 3: favourites, remembered screens, what was shown where, and small app values.
const SCHEMA_V2: &str = "
ALTER TABLE images ADD COLUMN favourite INTEGER NOT NULL DEFAULT 0;

-- Small values the app keeps between runs (rotation state, last download...), as JSON or text.
CREATE TABLE meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;

-- Every screen ever plugged in: their shapes are added to the searches.
CREATE TABLE screens (
    id        TEXT PRIMARY KEY,
    width     INTEGER NOT NULL,
    height    INTEGER NOT NULL,
    last_seen TEXT NOT NULL
) WITHOUT ROWID;

-- Each wallpaper change is a round: one picture per screen. Kept for Previous and the history.
CREATE TABLE history (
    round    INTEGER NOT NULL,
    screen   TEXT NOT NULL,
    image_id TEXT NOT NULL,
    shown_at TEXT NOT NULL,
    PRIMARY KEY (round, screen)
);
";

/// Step 4: each wallpaper's tags (for its info card and to suggest tags to block), and the
/// colours of its thumbnail.
const SCHEMA_V3: &str = "
ALTER TABLE images ADD COLUMN tagged INTEGER NOT NULL DEFAULT 0;
ALTER TABLE images ADD COLUMN swatch TEXT;

CREATE TABLE image_tags (
    image_id TEXT NOT NULL,
    tag_id   INTEGER NOT NULL,
    PRIMARY KEY (image_id, tag_id)
) WITHOUT ROWID;

CREATE TRIGGER image_tags_follow_images AFTER DELETE ON images BEGIN
    DELETE FROM image_tags WHERE image_id = old.id;
END;
";

/// Step 5: which work a banned wallpaper came from (for the Banned list), and the tag searches
/// made when adding a work.
const SCHEMA_V4: &str = "
ALTER TABLE rejections ADD COLUMN work TEXT;

CREATE TABLE tag_searches (
    query TEXT PRIMARY KEY,  -- lowercased and trimmed
    hits  TEXT NOT NULL,     -- JSON list of tag_search::TagHit
    at    TEXT NOT NULL
) WITHOUT ROWID;
";

/// What is known of the files that vanished from the folder (an unplugged drive, a file moved
/// by hand), so a favourite is still one if its file comes back.
const SCHEMA_V5: &str = "
CREATE TABLE forgotten (
    id        TEXT PRIMARY KEY,
    work      TEXT NOT NULL,
    filename  TEXT NOT NULL,
    added_at  TEXT NOT NULL,
    favourite INTEGER NOT NULL,
    tag_ids   TEXT              -- JSON array; NULL when the tags were never fetched
) WITHOUT ROWID;
";

/// The user's own folders (`folder` is set, and `filename` is the whole path), and who to credit
/// for each wallpaper (NULL when never asked, empty when nobody is named).
const SCHEMA_V6: &str = "
ALTER TABLE images ADD COLUMN folder TEXT;
ALTER TABLE images ADD COLUMN uploader TEXT;
ALTER TABLE images ADD COLUMN source TEXT;
";

/// The reason recorded when the user bans a wallpaper; with the user's own reason it reads
/// `banned: <why>`.
pub const BANNED: &str = "banned";

/// The refusal reason for a ban, with the user's reason if they gave one.
pub fn ban_reason(why: Option<&str>) -> String {
    match why.map(str::trim).filter(|w| !w.is_empty()) {
        Some(why) => format!("{BANNED}: {why}"),
        None => BANNED.to_string(),
    }
}

/// Rounds of history kept.
const HISTORY_ROUNDS: i64 = 1000;

const SCHEMA_V1: &str = "
CREATE TABLE images (
    id        TEXT PRIMARY KEY,
    work      TEXT NOT NULL,
    filename  TEXT NOT NULL UNIQUE,
    added_at  TEXT NOT NULL,   -- UTC ISO 8601; the rotation order, oldest first
    seq       INTEGER NOT NULL, -- insertion order, breaks ties between equal added_at
    md5       TEXT,
    width     INTEGER,         -- NULL when the file could not be read
    height    INTEGER
);
CREATE INDEX images_work ON images(work);
CREATE INDEX images_md5 ON images(md5);

-- Ids already shown to a work during the current cycle (they stay after the file is deleted).
CREATE TABLE seen (
    work TEXT NOT NULL,
    id   TEXT NOT NULL,
    PRIMARY KEY (work, id)
) WITHOUT ROWID;

-- The favourites page each search resumes from.
CREATE TABLE cursors (
    work TEXT NOT NULL,
    key  TEXT NOT NULL,
    page INTEGER NOT NULL,
    PRIMARY KEY (work, key)
) WITHOUT ROWID;

-- Wallhaven tag names, stored once instead of in every refusal.
CREATE TABLE tags (
    id   INTEGER PRIMARY KEY,
    name TEXT NOT NULL
);

-- Refused wallpapers. NULL tag_ids = permanent refusal; with tags it is checked again per work.
CREATE TABLE rejections (
    id             TEXT PRIMARY KEY,
    reason         TEXT NOT NULL,
    tag_ids        TEXT,  -- JSON array; names are in `tags`
    unpaired_names TEXT,  -- JSON array of names without an id (Wallhaven always gives one, in practice)
    at             TEXT NOT NULL
);

CREATE TABLE download_failures (
    id    TEXT PRIMARY KEY,
    count INTEGER NOT NULL
);
";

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
    /// In pixels; `None` when the file could not be read.
    pub size: Option<(u32, u32)>,
    /// Kept forever, outside the work's cap, and shown twice as often.
    pub favourite: bool,
    /// For a picture of one of the user's own folders: that folder. Its `filename` is then the
    /// whole path, and Kabegami never touches the file.
    pub folder: Option<String>,
}

impl FileRecord {
    pub fn is_local(&self) -> bool {
        self.folder.is_some()
    }

    /// The file's own name, without its folder.
    pub fn name(&self) -> &str {
        match self.folder {
            Some(_) => self
                .filename
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(&self.filename),
            None => &self.filename,
        }
    }
}

/// Who a wallpaper comes from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Credits {
    /// Who put it on Wallhaven.
    pub uploader: Option<String>,
    /// Where they say it comes from: often the artist's page.
    pub source: Option<String>,
}

/// A wallpaper the user banned.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BanRecord {
    pub id: String,
    /// The reason the user gave, if any.
    pub why: Option<String>,
    /// The work it came from (bans before step 5 do not know).
    pub work: Option<String>,
    pub at: String,
    pub tags: Vec<String>,
}

/// One wallpaper change: what each screen showed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Round {
    pub round: i64,
    pub shown_at: String,
    /// `(screen id, picture id)`.
    pub picks: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkCount {
    pub work: String,
    pub wallpapers: u32,
    pub favourites: u32,
    /// One of the user's own folders.
    pub local: bool,
}

/// A tag search's key: case and spaces do not matter.
fn normal_query(query: &str) -> String {
    query
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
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

impl Rejection {
    /// The user banned it: it never comes back, whatever the rules say.
    pub fn is_ban(&self) -> bool {
        self.reason == BANNED || self.reason.starts_with(&format!("{BANNED}:"))
    }
}

/// Makes a work name safe inside a Windows file name: the characters Windows refuses and
/// control characters become `_`, square brackets become parentheses (they delimit the name in
/// `[<work>] <id>.<ext>`), and very long names are cut.
pub fn sanitize_for_windows(name: &str) -> String {
    const INVALID: &str = "<>:\"/\\|?*";
    const MAX_CHARS: usize = 80;
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '[' => '(',
            ']' => ')',
            c if INVALID.contains(c) || c.is_control() => '_',
            c => c,
        })
        .take(MAX_CHARS)
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        "Wallpaper".to_string()
    } else {
        cleaned.to_string()
    }
}

/// `[<work>] <id>.<ext>`, e.g. `[One Piece] 94x38z.png`.
pub fn work_filename(work: &str, id: &str, ext: &str) -> String {
    format!(
        "[{}] {}.{}",
        sanitize_for_windows(work),
        id,
        ext.trim_start_matches('.').to_lowercase()
    )
}

static FILENAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\[([^\]]+)\] ([A-Za-z0-9]+)\.([A-Za-z0-9]+)$").unwrap());

/// Splits a Kabegami file name into `(work, id, ext)`. The work part is the sanitized name.
pub fn parse_filename(filename: &str) -> Option<(String, String, String)> {
    let caps = FILENAME.captures(filename)?;
    Some((
        caps[1].to_string(),
        caps[2].to_string(),
        caps[3].to_string(),
    ))
}

/// Current UTC time with milliseconds, e.g. `2026-12-02T14:08:26.172+00:00`.
pub fn utc_now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, false)
}

/// A file's modification time in UTC, to the second.
fn mtime_iso(path: &Path) -> Result<String> {
    let modified = std::fs::metadata(path)?.modified()?;
    Ok(chrono::DateTime::<chrono::Utc>::from(modified)
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, false))
}

pub fn md5_hex(data: &[u8]) -> String {
    Md5::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn md5_file(path: &Path) -> Result<String> {
    Ok(md5_hex(&std::fs::read(path)?))
}

/// Reads only the image header, so it stays fast on 4K files.
pub(crate) fn image_size(path: &Path) -> Option<(u32, u32)> {
    image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

const FILE_COLUMNS: &str = "id, work, filename, added_at, md5, width, height, favourite, folder";

/// What [`Library::open`] changed to match the folder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reconciled {
    /// Records of files deleted outside Kabegami.
    pub forgotten: usize,
    /// Kabegami-named files the database did not know.
    pub adopted: usize,
}

pub struct Library {
    conn: Connection,
    db_path: PathBuf,
    images_dir: PathBuf,
}

impl Library {
    /// Opens (or creates) the database, then reconciles it with the folder: records of files
    /// deleted by hand are dropped (their ids stay "seen"), and files named like Kabegami's own
    /// for one of `work_names` are adopted. A database that cannot be read is moved aside as
    /// `library.db.corrupt-<time>` and rebuilt from the folder.
    ///
    /// The folder is made if nothing is recorded yet. Otherwise a missing folder is out of reach
    /// (an unplugged drive), not empty: see [`Library::folder_available`].
    pub fn open(db_path: &Path, images_dir: &Path, work_names: &[String]) -> Result<Self> {
        let mut library = Self::open_unreconciled(db_path, images_dir)?;
        if !library.folder_available()
            && library.files()?.iter().all(FileRecord::is_local)
            && let Err(err) = std::fs::create_dir_all(images_dir)
        {
            tracing::warn!("Cannot make the folder {}: {err}", images_dir.display());
        }
        library.reconcile(work_names)?;
        Ok(library)
    }

    /// [`Library::open`] without looking at the folder, for the legacy import (which must fill
    /// the database before files are adopted with their modification time).
    ///
    /// Opens without matching the database to the folder: for a second connection, while the
    /// app's main one already did.
    pub fn open_unreconciled(db_path: &Path, images_dir: &Path) -> Result<Self> {
        let conn = match connect(db_path) {
            Ok(conn) => conn,
            Err(err) if is_corruption(&err) => {
                let backup = move_aside(db_path)?;
                tracing::error!(
                    "The library database was unreadable ({err}); moved it to {} and rebuilding from the folder",
                    backup.display()
                );
                connect(db_path)?
            }
            Err(err) => return Err(err),
        };
        Ok(Self {
            conn,
            db_path: db_path.to_path_buf(),
            images_dir: images_dir.to_path_buf(),
        })
    }

    pub(crate) fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    /// Whether nothing at all is recorded yet (a fresh install).
    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT NOT EXISTS(SELECT 1 FROM images) AND NOT EXISTS(SELECT 1 FROM seen)
                AND NOT EXISTS(SELECT 1 FROM cursors) AND NOT EXISTS(SELECT 1 FROM rejections)",
            [],
            |r| r.get(0),
        )?)
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    pub fn images_dir(&self) -> &Path {
        &self.images_dir
    }

    /// Whether the wallpaper folder can be reached now.
    pub fn folder_available(&self) -> bool {
        self.images_dir.is_dir()
    }

    // -- queries -------------------------------------------------------------------------------

    pub fn file(&self, id: &str) -> Result<Option<FileRecord>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {FILE_COLUMNS} FROM images WHERE id = ?1"),
                [id],
                file_record,
            )
            .optional()?)
    }

    /// Every managed file, in the order they were added.
    pub fn files(&self) -> Result<Vec<FileRecord>> {
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT {FILE_COLUMNS} FROM images ORDER BY seq"))?;
        let rows = stmt.query_map([], file_record)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn file_ids(&self) -> Result<BTreeSet<String>> {
        self.strings("SELECT id FROM images", [])
    }

    /// Whether any work already has this wallpaper.
    pub fn has(&self, id: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM images WHERE id = ?1)",
            [id],
            |r| r.get(0),
        )?)
    }

    pub fn owner_of_md5(&self, md5: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM images WHERE md5 = ?1 ORDER BY seq LIMIT 1",
                [md5],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn is_seen(&self, work: &str, id: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM seen WHERE work = ?1 AND id = ?2)",
            [work, id],
            |r| r.get(0),
        )?)
    }

    pub fn seen(&self, work: &str) -> Result<BTreeSet<String>> {
        self.strings("SELECT id FROM seen WHERE work = ?1", [work])
    }

    /// The work's wallpaper ids, oldest first.
    pub fn work_ids(&self, work: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM images WHERE work = ?1 AND folder IS NULL ORDER BY added_at, seq",
        )?;
        let rows = stmt.query_map([work], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn count(&self, work: &str) -> Result<usize> {
        let n: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM images WHERE work = ?1", [work], |r| {
                    r.get(0)
                })?;
        Ok(n as usize)
    }

    /// Whether the work already has as many wallpapers as it keeps (favourites do not count).
    pub fn is_full(&self, work: &str, cap: u32) -> Result<bool> {
        let n: u32 = self.conn.query_row(
            "SELECT COUNT(*) FROM images WHERE work = ?1 AND favourite = 0 AND folder IS NULL",
            [work],
            |r| r.get(0),
        )?;
        Ok(n >= cap)
    }

    pub fn rejection(&self, id: &str) -> Result<Option<Rejection>> {
        let row = self
            .conn
            .query_row(
                "SELECT reason, tag_ids, unpaired_names, at FROM rejections WHERE id = ?1",
                [id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()?;
        let Some((reason, ids_json, unpaired_json, at)) = row else {
            return Ok(None);
        };
        let Some(ids_json) = ids_json else {
            return Ok(Some(Rejection {
                reason,
                tag_names: None,
                tag_ids: None,
                at,
            }));
        };
        let tag_ids: Vec<u32> = serde_json::from_str(&ids_json).unwrap_or_default();
        let unpaired: Vec<String> = unpaired_json
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default();
        let tag_names = if unpaired.is_empty() {
            let mut stmt = self
                .conn
                .prepare_cached("SELECT name FROM tags WHERE id = ?1")?;
            let mut names = Vec::with_capacity(tag_ids.len());
            for tag in &tag_ids {
                if let Some(name) = stmt
                    .query_row([tag], |r| r.get::<_, String>(0))
                    .optional()?
                {
                    names.push(name);
                }
            }
            names
        } else {
            unpaired
        };
        Ok(Some(Rejection {
            reason,
            tag_names: Some(tag_names),
            tag_ids: Some(tag_ids),
            at,
        }))
    }

    /// The page to resume from for one of the work's searches (1 when none was saved).
    pub fn get_cursor(&self, work: &str, key: &str) -> Result<u32> {
        let page: Option<u32> = self
            .conn
            .query_row(
                "SELECT page FROM cursors WHERE work = ?1 AND key = ?2",
                [work, key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(page.unwrap_or(1))
    }

    // -- mutations -----------------------------------------------------------------------------

    pub fn set_added_at(&mut self, id: &str, added_at: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE images SET added_at = ?2 WHERE id = ?1",
            [id, added_at],
        )?;
        Ok(())
    }

    pub fn mark_seen(&mut self, work: &str, id: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO seen (work, id) VALUES (?1, ?2)",
            [work, id],
        )?;
        Ok(())
    }

    pub fn set_cursor(&mut self, work: &str, key: &str, page: u32) -> Result<()> {
        self.conn.execute(
            "INSERT INTO cursors (work, key, page) VALUES (?1, ?2, ?3)
             ON CONFLICT (work, key) DO UPDATE SET page = excluded.page",
            params![work, key, page],
        )?;
        Ok(())
    }

    /// Records a file already in the folder; also marks the id as seen for the work. Recording
    /// an id again updates it but keeps its place in the insertion order.
    pub fn add(
        &mut self,
        work: &str,
        id: &str,
        filename: &str,
        md5: Option<&str>,
        added_at: Option<&str>,
    ) -> Result<()> {
        let added_at = added_at.map_or_else(utc_now_iso, str::to_string);
        let size = image_size(&self.images_dir.join(filename));
        let tx = self.conn.transaction()?;
        insert_image(&tx, work, id, filename, &added_at, md5, size)?;
        tx.execute(
            "INSERT OR IGNORE INTO seen (work, id) VALUES (?1, ?2)",
            [work, id],
        )?;
        tx.execute("DELETE FROM download_failures WHERE id = ?1", [id])?;
        tx.execute("DELETE FROM forgotten WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    /// Remembers a refusal. With tags it is checked again for each work; without, it is final.
    pub fn reject(
        &mut self,
        id: &str,
        reason: &str,
        tags: Option<(&[String], &[u32])>,
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        insert_rejection(&tx, id, reason, tags, &utc_now_iso())?;
        tx.commit()?;
        Ok(())
    }

    /// Counts a failed download and returns how many times this wallpaper has failed so far.
    pub fn record_download_failure(&mut self, id: &str) -> Result<u32> {
        Ok(self.conn.query_row(
            "INSERT INTO download_failures (id, count) VALUES (?1, 1)
             ON CONFLICT (id) DO UPDATE SET count = count + 1
             RETURNING count",
            [id],
            |r| r.get(0),
        )?)
    }

    /// Writes the image as `<name>.part`, renames it into place and records it. Returns the file
    /// name, or `None` when a file of that name already exists (it is never overwritten).
    pub fn store(
        &mut self,
        work: &str,
        id: &str,
        ext: &str,
        data: &[u8],
        md5: &str,
    ) -> Result<Option<String>> {
        let filename = work_filename(work, id, ext);
        let target = self.images_dir.join(&filename);
        if target.exists() {
            tracing::warn!("Not overwriting the untracked file {filename}");
            return Ok(None);
        }
        let part = self.images_dir.join(format!("{filename}.part"));
        std::fs::write(&part, data)?;
        std::fs::rename(&part, &target)?;
        self.add(work, id, &filename, Some(md5), None)?;
        Ok(Some(filename))
    }

    /// Deletes the file and forgets it; the id stays seen. Returns the file name, if it was known.
    /// The user's own pictures are only forgotten: their files are never deleted.
    pub fn delete(&mut self, id: &str) -> Result<Option<String>> {
        self.conn
            .execute("DELETE FROM forgotten WHERE id = ?1", [id])?;
        let Some(record) = self.file(id)? else {
            return Ok(None);
        };
        if !record.is_local() {
            match std::fs::remove_file(self.images_dir.join(&record.filename)) {
                Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.into()),
                _ => {}
            }
        }
        self.conn
            .execute("DELETE FROM images WHERE id = ?1", [id])?;
        Ok(Some(record.filename))
    }

    /// Deletes the work's oldest wallpapers beyond `cap`. Favourites do not count and are never
    /// deleted. Returns the file names, oldest first.
    pub fn enforce_cap(&mut self, work: &str, cap: u32) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM images WHERE work = ?1 AND favourite = 0 AND folder IS NULL
             ORDER BY added_at, seq",
        )?;
        let ids: Vec<String> = stmt
            .query_map([work], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        drop(stmt);
        let excess = ids.len().saturating_sub(cap as usize);
        let mut removed = Vec::with_capacity(excess);
        for id in &ids[..excess] {
            if let Some(filename) = self.delete(id)? {
                removed.push(filename);
            }
        }
        Ok(removed)
    }

    /// Starts a new cycle for the work: only what is on disk stays seen, and searches restart
    /// from the first page. Returns whether a wallpaper seen before can now come back.
    ///
    /// (The Python version also returned true whenever a cursor existed, which caused a useless
    /// second pass over the whole catalogue.)
    pub fn reset_cycle(&mut self, work: &str) -> Result<bool> {
        let on_disk: BTreeSet<String> = self.work_ids(work)?.into_iter().collect();
        let changed = self.seen(work)? != on_disk;
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM seen WHERE work = ?1", [work])?;
        for id in &on_disk {
            tx.execute("INSERT INTO seen (work, id) VALUES (?1, ?2)", [work, id])?;
        }
        tx.execute("DELETE FROM cursors WHERE work = ?1", [work])?;
        tx.commit()?;
        Ok(changed)
    }

    /// Forgets the search progress (seen ids, cursors) of every work not in `listed`. Their files
    /// are not touched: the user decides what happens to them. Refusals stay, as they are global.
    pub fn prune_works(&mut self, listed: &[String]) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute_batch("CREATE TEMP TABLE IF NOT EXISTS listed (work TEXT PRIMARY KEY); DELETE FROM temp.listed;")?;
        for work in listed {
            tx.execute(
                "INSERT OR IGNORE INTO temp.listed (work) VALUES (?1)",
                [work],
            )?;
        }
        tx.execute_batch(
            "DELETE FROM seen WHERE work NOT IN (SELECT work FROM temp.listed);
             DELETE FROM cursors WHERE work NOT IN (SELECT work FROM temp.listed);
             DELETE FROM temp.listed;",
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The saved favourites page of every search, per work.
    pub fn cursors(&self) -> Result<Vec<(String, String, u32)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT work, key, page FROM cursors ORDER BY work, key")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Deletes the `.part` files an interrupted download left behind.
    pub fn remove_partial_downloads(&self) -> Result<()> {
        if !self.images_dir.is_dir() {
            return Ok(());
        }
        for entry in std::fs::read_dir(&self.images_dir)? {
            let path = entry?.path();
            let is_part = path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("part"));
            if is_part && path.is_file() {
                std::fs::remove_file(&path)?;
            }
        }
        Ok(())
    }

    // -- what the app remembers ----------------------------------------------------------------

    pub fn set_favourite(&mut self, id: &str, favourite: bool) -> Result<bool> {
        Ok(self.conn.execute(
            "UPDATE images SET favourite = ?2 WHERE id = ?1",
            params![id, favourite],
        )? > 0)
    }

    /// Deletes the wallpaper and refuses it for good, with the user's reason if any, and its tags
    /// if they are known (from [`Library::set_tags`] or given here). Returns its file name, if it
    /// was known.
    pub fn ban(
        &mut self,
        id: &str,
        why: Option<&str>,
        tags: Option<(&[String], &[u32])>,
    ) -> Result<Option<String>> {
        let known = match tags {
            Some(_) => None,
            None => self.tag_pairs(id)?,
        };
        let tags = tags.or(known.as_ref().map(|(n, i)| (n.as_slice(), i.as_slice())));
        let work = self.file(id)?.map(|f| f.work);
        let filename = self.delete(id)?;
        self.reject(id, &ban_reason(why), tags)?;
        if let Some(work) = work {
            self.conn.execute(
                "UPDATE rejections SET work = ?2 WHERE id = ?1",
                params![id, work],
            )?;
        }
        Ok(filename)
    }

    /// Every ban, the latest first.
    pub fn bans(&self) -> Result<Vec<BanRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, reason, work, at FROM rejections
             WHERE reason = ?1 OR reason LIKE ?2 ORDER BY at DESC, id",
        )?;
        let rows = stmt.query_map(params![BANNED, format!("{BANNED}:%")], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        let mut bans = Vec::new();
        for row in rows {
            let (id, reason, work, at) = row?;
            let why = reason
                .strip_prefix(&format!("{BANNED}:"))
                .map(|w| w.trim().to_string());
            let tags = self
                .rejection(&id)?
                .and_then(|r| r.tag_names)
                .unwrap_or_default();
            bans.push(BanRecord {
                id,
                why,
                work,
                at,
                tags,
            });
        }
        Ok(bans)
    }

    /// Lifts a ban: the wallpaper may come back if a search finds it again. False if it was not
    /// banned.
    pub fn unban(&mut self, id: &str) -> Result<bool> {
        if !self.rejection(id)?.is_some_and(|r| r.is_ban()) {
            return Ok(false);
        }
        self.conn
            .execute("DELETE FROM rejections WHERE id = ?1", [id])?;
        self.conn.execute("DELETE FROM seen WHERE id = ?1", [id])?;
        Ok(true)
    }

    /// For each work in the collection: its wallpapers and how many are favourites.
    pub fn work_counts(&self) -> Result<Vec<WorkCount>> {
        let mut stmt = self.conn.prepare(
            "SELECT work, COUNT(*), SUM(favourite), MAX(folder IS NOT NULL) FROM images
             GROUP BY work ORDER BY work",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(WorkCount {
                work: r.get(0)?,
                wallpapers: r.get(1)?,
                favourites: r.get::<_, Option<u32>>(2)?.unwrap_or(0),
                local: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A tag search made less than `max_age` ago, as JSON.
    pub fn cached_tag_search(
        &self,
        query: &str,
        max_age: chrono::Duration,
    ) -> Result<Option<String>> {
        let since =
            (chrono::Utc::now() - max_age).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        Ok(self
            .conn
            .query_row(
                "SELECT hits FROM tag_searches WHERE query = ?1 AND at >= ?2",
                params![normal_query(query), since],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn store_tag_search(&mut self, query: &str, hits_json: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO tag_searches (query, hits, at) VALUES (?1, ?2, ?3)",
            params![normal_query(query), hits_json, utc_now_iso()],
        )?;
        Ok(())
    }

    /// Adds the tags to a ban recorded without them (they were fetched afterwards).
    pub fn add_ban_tags(&mut self, id: &str, names: &[String], ids: &[u32]) -> Result<bool> {
        match self.rejection(id)? {
            Some(rejection) if rejection.is_ban() => {
                self.reject(id, &rejection.reason, Some((names, ids)))?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// For each tag shared by banned wallpapers, how many bans have it: `(tag id, name, count)`,
    /// most shared first.
    pub fn ban_tag_counts(&self) -> Result<Vec<(u32, String, u32)>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.id, t.name, COUNT(*) AS n
             FROM rejections r JOIN json_each(r.tag_ids) j JOIN tags t ON t.id = j.value
             WHERE r.reason = ?1 OR r.reason LIKE ?2
             GROUP BY t.id ORDER BY n DESC, t.name",
        )?;
        let rows = stmt.query_map(params![BANNED, format!("{BANNED}:%")], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Remembers a wallpaper's tags (names lowercased, as Wallhaven gives them).
    pub fn set_tags(&mut self, id: &str, names: &[String], ids: &[u32]) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut tag =
                tx.prepare_cached("INSERT OR IGNORE INTO tags (id, name) VALUES (?1, ?2)")?;
            let mut link = tx.prepare_cached(
                "INSERT OR IGNORE INTO image_tags (image_id, tag_id) VALUES (?1, ?2)",
            )?;
            for (tag_id, name) in ids.iter().zip(names) {
                tag.execute(params![tag_id, name])?;
                link.execute(params![id, tag_id])?;
            }
        }
        tx.execute("UPDATE images SET tagged = 1 WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    /// The wallpaper's tag names, or `None` if they were never fetched.
    pub fn tags_of(&self, id: &str) -> Result<Option<Vec<String>>> {
        Ok(self.tag_pairs(id)?.map(|(names, _)| names))
    }

    fn tag_pairs(&self, id: &str) -> Result<Option<(Vec<String>, Vec<u32>)>> {
        let tagged: Option<bool> = self
            .conn
            .query_row("SELECT tagged FROM images WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()?;
        if tagged != Some(true) {
            return Ok(None);
        }
        let mut stmt = self.conn.prepare(
            "SELECT t.name, t.id FROM image_tags i JOIN tags t ON t.id = i.tag_id
             WHERE i.image_id = ?1 ORDER BY t.name",
        )?;
        let rows = stmt.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?)))?;
        let pairs: Vec<(String, u32)> = rows.collect::<rusqlite::Result<_>>()?;
        Ok(Some(pairs.into_iter().unzip()))
    }

    /// Who to credit for the wallpaper, or `None` if that was never asked.
    pub fn credits(&self, id: &str) -> Result<Option<Credits>> {
        let row: Option<(Option<String>, Option<String>)> = self
            .conn
            .query_row(
                "SELECT uploader, source FROM images WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((Some(uploader), source)) = row else {
            return Ok(None);
        };
        Ok(Some(Credits {
            uploader: Some(uploader).filter(|u| !u.is_empty()),
            source: source.filter(|s| !s.is_empty()),
        }))
    }

    pub fn set_credits(&mut self, id: &str, credits: &Credits) -> Result<()> {
        self.conn.execute(
            "UPDATE images SET uploader = ?2, source = ?3 WHERE id = ?1",
            params![
                id,
                credits.uploader.as_deref().unwrap_or_default(),
                credits.source.as_deref().unwrap_or_default()
            ],
        )?;
        Ok(())
    }

    /// The colours of the wallpaper's thumbnail, as saved by [`Library::set_swatch`].
    pub fn swatch(&self, id: &str) -> Result<Option<crate::thumbs::Swatch>> {
        let json: Option<Option<String>> = self
            .conn
            .query_row("SELECT swatch FROM images WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(json.flatten().and_then(|j| serde_json::from_str(&j).ok()))
    }

    pub fn set_swatch(&mut self, id: &str, swatch: &crate::thumbs::Swatch) -> Result<()> {
        let json = serde_json::to_string(swatch).expect("a swatch serializes");
        self.conn.execute(
            "UPDATE images SET swatch = ?2 WHERE id = ?1",
            params![id, json],
        )?;
        Ok(())
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn set_meta(&mut self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    /// Remembers the screens plugged in now (`(id, width, height)`).
    pub fn remember_screens(&mut self, screens: &[(String, u32, u32)]) -> Result<()> {
        let now = utc_now_iso();
        let tx = self.conn.transaction()?;
        for (id, width, height) in screens {
            tx.execute(
                "INSERT INTO screens (id, width, height, last_seen) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (id) DO UPDATE SET width = excluded.width, height = excluded.height, last_seen = excluded.last_seen",
                params![id, width, height, now],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The size of every screen ever seen.
    pub fn screen_sizes(&self) -> Result<Vec<(u32, u32)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT DISTINCT width, height FROM screens ORDER BY width, height")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Records a wallpaper change (`(screen id, picture id)` per screen) and returns its round.
    pub fn record_round(&mut self, picks: &[(String, String)]) -> Result<i64> {
        let now = utc_now_iso();
        let tx = self.conn.transaction()?;
        let round: i64 =
            tx.query_row("SELECT COALESCE(MAX(round), 0) + 1 FROM history", [], |r| {
                r.get(0)
            })?;
        for (screen, image) in picks {
            tx.execute(
                "INSERT INTO history (round, screen, image_id, shown_at) VALUES (?1, ?2, ?3, ?4)",
                params![round, screen, image, now],
            )?;
        }
        tx.execute(
            "DELETE FROM history WHERE round <= ?1",
            [round - HISTORY_ROUNDS],
        )?;
        tx.commit()?;
        Ok(round)
    }

    /// What a round showed, `(screen id, picture id)`.
    pub fn round(&self, round: i64) -> Result<Vec<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT screen, image_id FROM history WHERE round = ?1 ORDER BY screen")?;
        let rows = stmt.query_map([round], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn last_round(&self) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row("SELECT MAX(round) FROM history", [], |r| r.get(0))?)
    }

    /// Up to `limit` rounds before `before` (or the latest ones), the latest first.
    pub fn history(&self, before: Option<i64>, limit: u32) -> Result<Vec<Round>> {
        let mut stmt = self.conn.prepare(
            "SELECT round, shown_at, screen, image_id FROM history
             WHERE round IN (SELECT DISTINCT round FROM history WHERE round < ?1
                             ORDER BY round DESC LIMIT ?2)
             ORDER BY round DESC, screen",
        )?;
        let rows = stmt.query_map(params![before.unwrap_or(i64::MAX), limit], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        let mut rounds: Vec<Round> = Vec::new();
        for row in rows {
            let (round, shown_at, screen, image) = row?;
            match rounds.last_mut() {
                Some(last) if last.round == round => last.picks.push((screen, image)),
                _ => rounds.push(Round {
                    round,
                    shown_at,
                    picks: vec![(screen, image)],
                }),
            }
        }
        Ok(rounds)
    }

    // -- internals -----------------------------------------------------------------------------

    fn strings<P: rusqlite::Params>(&self, sql: &str, params: P) -> Result<BTreeSet<String>> {
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params, |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Forgets files that vanished from the folder, and adopts Kabegami-named files the database
    /// does not know: those of known works (e.g. after rebuilding it), and those that vanished
    /// and came back, which get back what was known of them. Does nothing while the folder is out
    /// of reach.
    pub fn reconcile(&mut self, work_names: &[String]) -> Result<Reconciled> {
        if !self.folder_available() {
            tracing::warn!(
                "The wallpaper folder {} is out of reach",
                self.images_dir.display()
            );
            return Ok(Reconciled::default());
        }
        let mut records = self.files()?;
        records.retain(|r| !r.is_local());
        let gone: Vec<&FileRecord> = records
            .iter()
            .filter(|r| !self.images_dir.join(&r.filename).is_file())
            .collect();
        let tx = self.conn.transaction()?;
        for record in &gone {
            forget(&tx, &record.id)?;
        }
        tx.commit()?;
        if !gone.is_empty() {
            tracing::info!(
                "{} tracked file(s) were deleted outside Kabegami; forgetting them",
                gone.len()
            );
        }

        let by_prefix: HashMap<String, &String> = work_names
            .iter()
            .map(|n| (sanitize_for_windows(n), n))
            .collect();
        let tracked: HashSet<&str> = records.iter().map(|r| r.filename.as_str()).collect();
        let known = self.forgotten()?;
        let mut names: Vec<String> = std::fs::read_dir(&self.images_dir)?
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort_by_key(|n| (n.to_lowercase(), n.clone()));

        let mut adopted = 0;
        for name in names {
            if tracked.contains(name.as_str()) {
                continue;
            }
            let Some((prefix, id, _)) = parse_filename(&name) else {
                continue;
            };
            let returning = known.get(&name);
            let Some(work) = returning
                .map(|f| &f.work)
                .or_else(|| by_prefix.get(&prefix).copied())
            else {
                continue;
            };
            if self.has(&id)? || self.rejection(&id)?.is_some_and(|r| r.is_ban()) {
                continue;
            }
            let path = self.images_dir.join(&name);
            let added_at = match returning {
                Some(f) => f.added_at.clone(),
                None => mtime_iso(&path)?,
            };
            self.add(work, &id, &name, Some(&md5_file(&path)?), Some(&added_at))?;
            if let Some(f) = returning {
                restore(&self.conn, f)?;
            }
            adopted += 1;
        }
        if adopted > 0 {
            tracing::info!("Adopted {adopted} untracked file(s) named like Kabegami's own");
        }
        Ok(Reconciled {
            forgotten: gone.len(),
            adopted,
        })
    }

    /// The files that vanished, by file name.
    fn forgotten(&self) -> Result<HashMap<String, Forgotten>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, work, filename, added_at, favourite, tag_ids FROM forgotten")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get(2)?,
                Forgotten {
                    id: r.get(0)?,
                    work: r.get(1)?,
                    added_at: r.get(3)?,
                    favourite: r.get(4)?,
                    tag_ids: r.get(5)?,
                },
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Matches the library to the user's own folders, `(name, folder)`: adds their new pictures,
    /// forgets the ones that are gone and those of other folders. A folder out of reach (an
    /// unplugged drive) is left as it was. Returns whether anything changed.
    pub fn sync_folders(&mut self, folders: &[(String, PathBuf)]) -> Result<bool> {
        let mut records = self.files()?;
        records.retain(FileRecord::is_local);
        let mut changed = false;

        let (listed, others): (Vec<_>, Vec<_>) = records.into_iter().partition(|r| {
            folders
                .iter()
                .any(|(_, f)| r.folder.as_deref() == f.to_str())
        });
        let mut gone: Vec<String> = others.into_iter().map(|r| r.id).collect();
        let mut fresh = Vec::new();
        for (work, folder) in folders {
            let Some(folder_text) = folder.to_str() else {
                tracing::warn!("{}: this folder's name cannot be used", folder.display());
                continue;
            };
            let paths = match crate::local::scan(folder, &self.images_dir) {
                Ok(paths) => paths,
                Err(err) => {
                    tracing::warn!("{}: {err}", folder.display());
                    continue;
                }
            };
            let there: HashSet<&str> = paths.iter().filter_map(|p| p.to_str()).collect();
            let mut known = HashSet::new();
            for record in &listed {
                if record.folder.as_deref() == Some(folder_text)
                    && !there.contains(record.filename.as_str())
                {
                    gone.push(record.id.clone());
                } else {
                    known.insert(record.filename.as_str());
                }
            }
            for path in &there {
                if known.contains(path) {
                    continue;
                }
                let file = Path::new(path);
                let id = crate::local::id_of(file);
                if self.rejection(&id)?.is_some_and(|r| r.is_ban()) {
                    continue;
                }
                let Some((w, h)) = image_size(file) else {
                    continue;
                };
                if !crate::local::big_enough(w, h) {
                    continue;
                }
                fresh.push((
                    work,
                    folder_text,
                    id,
                    path.to_string(),
                    (w, h),
                    mtime_iso(file)?,
                ));
            }
        }

        let known = self.forgotten()?;
        let tx = self.conn.transaction()?;
        for id in &gone {
            forget(&tx, id)?;
            changed = true;
        }
        for (work, folder) in folders {
            // The folder's name can change when another folder or work takes it.
            changed |= tx.execute(
                "UPDATE images SET work = ?2 WHERE folder = ?1 AND work <> ?2",
                params![folder.to_str(), work],
            )? > 0;
        }
        for (work, folder, id, path, size, at) in fresh {
            insert_image(&tx, work, &id, &path, &at, None, Some(size))?;
            tx.execute(
                "UPDATE images SET folder = ?2 WHERE id = ?1",
                params![id, folder],
            )?;
            if let Some(known) = known.get(&path) {
                restore(&tx, known)?;
            }
            tx.execute("DELETE FROM forgotten WHERE id = ?1", [&id])?;
            changed = true;
        }
        tx.commit()?;
        Ok(changed)
    }
}

/// Drops a picture from the library, remembering what is needed if it comes back.
fn forget(conn: &Connection, id: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO forgotten (id, work, filename, added_at, favourite, tag_ids)
         SELECT id, work, filename, added_at, favourite, CASE WHEN tagged THEN
             (SELECT json_group_array(tag_id) FROM image_tags WHERE image_id = images.id)
         END
         FROM images WHERE id = ?1",
        [id],
    )?;
    conn.execute("DELETE FROM images WHERE id = ?1", [id])?;
    Ok(())
}

/// Gives a file that came back what was known of it.
fn restore(conn: &Connection, known: &Forgotten) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE images SET favourite = ?2, tagged = ?3 WHERE id = ?1",
        params![known.id, known.favourite, known.tag_ids.is_some()],
    )?;
    if let Some(tags) = &known.tag_ids {
        conn.execute(
            "INSERT OR IGNORE INTO image_tags (image_id, tag_id)
             SELECT ?1, value FROM json_each(?2)",
            params![known.id, tags],
        )?;
    }
    Ok(())
}

/// What is kept of a file that vanished from the folder.
struct Forgotten {
    id: String,
    work: String,
    added_at: String,
    favourite: bool,
    /// JSON array.
    tag_ids: Option<String>,
}

fn file_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<FileRecord> {
    let size = match (row.get::<_, Option<u32>>(5)?, row.get::<_, Option<u32>>(6)?) {
        (Some(w), Some(h)) => Some((w, h)),
        _ => None,
    };
    Ok(FileRecord {
        id: row.get(0)?,
        work: row.get(1)?,
        filename: row.get(2)?,
        added_at: row.get(3)?,
        md5: row.get(4)?,
        size,
        favourite: row.get(7)?,
        folder: row.get(8)?,
    })
}

/// Inserts or updates an image row. An id recorded again keeps its place in the insertion order.
pub(crate) fn insert_image(
    conn: &Connection,
    work: &str,
    id: &str,
    filename: &str,
    added_at: &str,
    md5: Option<&str>,
    size: Option<(u32, u32)>,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO images (id, work, filename, added_at, seq, md5, width, height)
         VALUES (?1, ?2, ?3, ?4, (SELECT COALESCE(MAX(seq), 0) + 1 FROM images), ?5, ?6, ?7)
         ON CONFLICT (id) DO UPDATE SET
            work = excluded.work, filename = excluded.filename, added_at = excluded.added_at,
            md5 = excluded.md5, width = excluded.width, height = excluded.height",
        params![
            id,
            work,
            filename,
            added_at,
            md5,
            size.map(|s| s.0),
            size.map(|s| s.1)
        ],
    )?;
    Ok(())
}

/// Records a refusal. Tag names go to the shared `tags` table when they pair up with the ids.
pub(crate) fn insert_rejection(
    conn: &Connection,
    id: &str,
    reason: &str,
    tags: Option<(&[String], &[u32])>,
    at: &str,
) -> rusqlite::Result<()> {
    let (ids_json, unpaired_json) = match tags {
        None => (None, None),
        Some((names, ids)) if names.len() == ids.len() => {
            let mut stmt =
                conn.prepare_cached("INSERT OR REPLACE INTO tags (id, name) VALUES (?1, ?2)")?;
            for (tag, name) in ids.iter().zip(names) {
                stmt.execute(params![tag, name])?;
            }
            (
                Some(serde_json::to_string(ids).expect("numbers serialize")),
                None,
            )
        }
        Some((names, ids)) => (
            Some(serde_json::to_string(ids).expect("numbers serialize")),
            Some(serde_json::to_string(names).expect("strings serialize")),
        ),
    };
    conn.execute(
        "INSERT OR REPLACE INTO rejections (id, reason, tag_ids, unpaired_names, at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, reason, ids_json, unpaired_json, at],
    )?;
    Ok(())
}

fn connect(db_path: &Path) -> Result<Connection> {
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut conn = Connection::open(db_path)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    // WAL lets the interface read while a download run writes.
    conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
    migrate(&mut conn)?;
    Ok(conn)
}

fn migrate(conn: &mut Connection) -> Result<()> {
    let version: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version >= SCHEMA_VERSION {
        return Ok(());
    }
    let tx = conn.transaction()?;
    if version < 1 {
        tx.execute_batch(SCHEMA_V1)?;
    }
    if version < 2 {
        tx.execute_batch(SCHEMA_V2)?;
    }
    if version < 3 {
        tx.execute_batch(SCHEMA_V3)?;
    }
    if version < 4 {
        tx.execute_batch(SCHEMA_V4)?;
    }
    if version < 5 {
        tx.execute_batch(SCHEMA_V5)?;
    }
    if version < 6 {
        tx.execute_batch(SCHEMA_V6)?;
    }
    tx.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION};"))?;
    tx.commit()?;
    Ok(())
}

fn is_corruption(err: &LibraryError) -> bool {
    matches!(err, LibraryError::Db(rusqlite::Error::SqliteFailure(e, _)) if matches!(e.code, ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt))
}

/// Renames an unreadable database (and its WAL files) to `library.db.corrupt-<local time>`.
fn move_aside(db_path: &Path) -> Result<PathBuf> {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let name = db_path
        .file_name()
        .map_or_else(|| DB_FILENAME.into(), |n| n.to_string_lossy().into_owned());
    let mut backup = db_path.with_file_name(format!("{name}.corrupt-{stamp}"));
    let mut n = 2;
    while backup.exists() {
        backup = db_path.with_file_name(format!("{name}.corrupt-{stamp}-{n}"));
        n += 1;
    }
    std::fs::rename(db_path, &backup)?;
    for suffix in ["-wal", "-shm"] {
        let side = db_path.with_file_name(format!("{name}{suffix}"));
        if side.exists() {
            std::fs::remove_file(side)?;
        }
    }
    Ok(backup)
}
