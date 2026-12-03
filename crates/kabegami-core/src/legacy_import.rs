//! One-time import of the Python fetcher's data, so switching to Kabegami downloads nothing again:
//! - `config.yaml`: works, blocklist and defaults (`aliases` are dropped: only the old `clean`
//!   command used them);
//! - `state.json` v2: managed files with their rotation order, seen ids, cursors and refusals.
//!
//! The images stay where they are. The legacy files are only read: moving `state.json` aside,
//! so the Python script cannot write to the folder any more, is up to the caller.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;
use serde_yaml_ng::Value as Yaml;

use crate::library::{
    Library, LibraryError, image_size, insert_image, insert_rejection, utc_now_iso,
};
use crate::settings::{Defaults, EngineConfig, Kind, Ratio, SettingsError, Work};

pub const STATE_FILENAME: &str = "state.json";
const STATE_VERSION: u32 = 2;

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("cannot read {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("config.yaml: {0}")]
    Config(String),
    #[error("config.yaml: {}", .0.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))]
    Settings(Vec<SettingsError>),
    #[error("state.json: {0}")]
    State(String),
    #[error("Kabegami already has a library: the import only runs on a fresh install")]
    AlreadyImported,
    #[error(transparent)]
    Library(#[from] LibraryError),
}

impl From<rusqlite::Error> for ImportError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Library(LibraryError::Db(err))
    }
}

/// What `config.yaml` describes.
#[derive(Debug, Clone, PartialEq)]
pub struct LegacyConfig {
    pub config: EngineConfig,
    /// The configured `output_dir`, which holds `state.json`.
    pub output_dir: PathBuf,
    /// `<output_dir>/all`, where the images are.
    pub images_dir: PathBuf,
}

#[derive(Deserialize)]
struct RawConfig {
    output_dir: Option<Yaml>,
    #[serde(default)]
    defaults: RawDefaults,
    #[serde(default)]
    blocklist: Vec<Yaml>,
    #[serde(default)]
    entries: Vec<RawEntry>,
}

#[derive(Deserialize, Default)]
struct RawDefaults {
    per_run: Option<u32>,
    cap: Option<u32>,
    min_favorites: Option<u32>,
    min_resolution: Option<Yaml>,
    ratios: Option<Yaml>,
}

#[derive(Deserialize)]
struct RawEntry {
    name: Option<Yaml>,
    kind: Option<Yaml>,
    #[serde(default)]
    tags: Vec<u32>,
    per_run: Option<u32>,
    cap: Option<u32>,
}

/// YAML reads `name: 86` as a number; the Python called `str()` on every such value.
fn scalar(value: &Yaml) -> Option<String> {
    match value {
        Yaml::String(s) => Some(s.trim().to_string()),
        Yaml::Number(n) => Some(n.to_string()),
        Yaml::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

static PAIR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(\d+)\s*[xX]\s*(\d+)\s*$").unwrap());

fn pair(text: &str, field: &str) -> Result<(u32, u32), ImportError> {
    let caps = PAIR.captures(text).ok_or_else(|| {
        ImportError::Config(format!("'{field}' must look like 1920x1080, got '{text}'"))
    })?;
    let parse = |i: usize| {
        caps[i]
            .parse::<u32>()
            .map_err(|_| ImportError::Config(format!("'{field}' is too large: '{text}'")))
    };
    Ok((parse(1)?, parse(2)?))
}

/// `16x9`, `16x9,21x9` or a YAML list of those.
fn ratios(value: &Yaml) -> Result<Vec<Ratio>, ImportError> {
    let items: Vec<String> = match value {
        Yaml::Sequence(seq) => seq.iter().filter_map(scalar).collect(),
        other => scalar(other)
            .map(|s| s.split(',').map(str::to_string).collect())
            .unwrap_or_default(),
    };
    items
        .iter()
        .filter(|s| !s.trim().is_empty())
        .map(|s| pair(s, "defaults.ratios").map(|(w, h)| Ratio::new(w, h)))
        .collect()
}

impl LegacyConfig {
    pub fn load(path: &Path) -> Result<Self, ImportError> {
        let text = std::fs::read_to_string(path).map_err(|source| ImportError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        Self::parse(&text, path.parent().unwrap_or(Path::new(".")))
    }

    /// `base_dir` resolves a relative `output_dir`, like the Python did with the file's folder.
    pub fn parse(text: &str, base_dir: &Path) -> Result<Self, ImportError> {
        let raw: RawConfig =
            serde_yaml_ng::from_str(text).map_err(|e| ImportError::Config(e.to_string()))?;

        let output_dir = raw
            .output_dir
            .as_ref()
            .and_then(scalar)
            .filter(|s| !s.is_empty());
        let output_dir = PathBuf::from(
            output_dir.ok_or_else(|| ImportError::Config("'output_dir' is missing".into()))?,
        );
        let output_dir = if output_dir.is_absolute() {
            output_dir
        } else {
            base_dir.join(output_dir)
        };

        let base = Defaults::default();
        let d = raw.defaults;
        let (min_width, min_height) = match d.min_resolution.as_ref().and_then(scalar) {
            Some(text) => pair(&text, "defaults.min_resolution")?,
            None => (base.min_width, base.min_height),
        };
        let defaults = Defaults {
            per_run: d.per_run.unwrap_or(base.per_run),
            cap: d.cap.unwrap_or(base.cap),
            min_favorites: d.min_favorites.unwrap_or(base.min_favorites),
            min_width,
            min_height,
            ratios: match &d.ratios {
                Some(value) => ratios(value)?,
                None => base.ratios,
            },
        };

        let blocklist = raw
            .blocklist
            .iter()
            .filter_map(scalar)
            .map(|t| t.to_lowercase())
            .filter(|t| !t.is_empty())
            .collect();

        let mut works = Vec::with_capacity(raw.entries.len());
        for (index, entry) in raw.entries.into_iter().enumerate() {
            let name = entry.name.as_ref().and_then(scalar).unwrap_or_default();
            let kind_text = entry
                .kind
                .as_ref()
                .and_then(scalar)
                .unwrap_or_default()
                .to_lowercase();
            let kind = match kind_text.as_str() {
                "anime" => Kind::Anime,
                "game" => Kind::Game,
                "theme" => Kind::Theme,
                "discovery" => Kind::Discovery,
                other => {
                    return Err(ImportError::Config(format!(
                        "entries[{index}] '{name}': unknown kind '{other}'"
                    )));
                }
            };
            works.push(Work {
                name,
                kind,
                tags: entry.tags,
                per_run: entry.per_run.unwrap_or(defaults.per_run),
                cap: entry.cap.unwrap_or(defaults.cap),
            });
        }

        let config = EngineConfig {
            defaults,
            blocklist,
            works,
        };
        let errors = config.validate();
        if !errors.is_empty() {
            return Err(ImportError::Settings(errors));
        }
        let images_dir = output_dir.join("all");
        Ok(Self {
            config,
            output_dir,
            images_dir,
        })
    }

    pub fn state_path(&self) -> PathBuf {
        self.output_dir.join(STATE_FILENAME)
    }
}

#[derive(Deserialize)]
struct RawState {
    version: u32,
    /// Kept as a map in file order: that order broke ties between equal `added_at`.
    #[serde(default)]
    files: serde_json::Map<String, serde_json::Value>,
    #[serde(default)]
    seen: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    cursor: BTreeMap<String, BTreeMap<String, u32>>,
    #[serde(default)]
    rejected: serde_json::Map<String, serde_json::Value>,
}

#[derive(Deserialize)]
struct RawFile {
    entry: String,
    filename: String,
    added_at: Option<String>,
    md5: Option<String>,
}

#[derive(Deserialize)]
struct RawRejection {
    reason: String,
    tag_names: Option<Vec<String>>,
    tag_ids: Option<Vec<u32>>,
    at: Option<String>,
}

/// What the import brought over.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// Files per work, once the folder is checked.
    pub files: BTreeMap<String, usize>,
    pub seen: usize,
    pub cursors: usize,
    pub rejections: usize,
    /// Recorded in `state.json` but no longer in the folder.
    pub forgotten: usize,
    /// In the folder, named like the fetcher's files, but not in `state.json`.
    pub adopted: usize,
    /// Works that still have files but are not in `config.yaml` any more: the interface asks
    /// whether to keep or delete their files.
    pub unlisted_works: Vec<String>,
}

/// Fills a fresh library from `state.json` (if there is one), then checks it against the folder.
/// Everything is written in one transaction: an interrupted import leaves nothing behind.
/// Search progress (`seen`, cursors) of works no longer in `config.yaml` is not imported.
pub fn import(
    legacy: &LegacyConfig,
    db_path: &Path,
) -> Result<(Library, ImportReport), ImportError> {
    let mut library = Library::open_unreconciled(db_path, &legacy.images_dir)?;
    if !library.is_empty()? {
        return Err(ImportError::AlreadyImported);
    }
    let config = &legacy.config;
    let mut report = ImportReport::default();

    let state_path = legacy.state_path();
    if state_path.is_file() {
        let bytes = std::fs::read(&state_path).map_err(|source| ImportError::Read {
            path: state_path.clone(),
            source,
        })?;
        let state: RawState =
            serde_json::from_slice(&bytes).map_err(|e| ImportError::State(e.to_string()))?;
        if state.version != STATE_VERSION {
            return Err(ImportError::State(format!(
                "version {} is not supported (expected {STATE_VERSION})",
                state.version
            )));
        }

        let images_dir = legacy.images_dir.clone();
        let tx = library.conn_mut().transaction()?;
        for (id, value) in state.files {
            let file: RawFile = serde_json::from_value(value)
                .map_err(|e| ImportError::State(format!("file '{id}': {e}")))?;
            let path = images_dir.join(&file.filename);
            let added_at = match file.added_at {
                Some(at) => at,
                None => std::fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .map(|t| {
                        chrono::DateTime::<chrono::Utc>::from(t)
                            .to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
                    })
                    .unwrap_or_else(|_| utc_now_iso()),
            };
            insert_image(
                &tx,
                &file.entry,
                &id,
                &file.filename,
                &added_at,
                file.md5.as_deref(),
                image_size(&path),
            )?;
        }
        for (work, ids) in state
            .seen
            .iter()
            .filter(|(work, _)| config.work(work).is_some())
        {
            for id in ids {
                report.seen += tx.execute(
                    "INSERT OR IGNORE INTO seen (work, id) VALUES (?1, ?2)",
                    [work, id],
                )?;
            }
        }
        for (work, keys) in state
            .cursor
            .iter()
            .filter(|(work, _)| config.work(work).is_some())
        {
            for (key, page) in keys {
                tx.execute(
                    "INSERT INTO cursors (work, key, page) VALUES (?1, ?2, ?3)",
                    rusqlite::params![work, key, page],
                )?;
                report.cursors += 1;
            }
        }
        for (id, value) in state.rejected {
            let r: RawRejection = serde_json::from_value(value)
                .map_err(|e| ImportError::State(format!("refusal '{id}': {e}")))?;
            let ids = r.tag_ids.unwrap_or_default();
            let tags = r.tag_names.as_deref().map(|names| (names, ids.as_slice()));
            insert_rejection(
                &tx,
                &id,
                &r.reason,
                tags,
                r.at.as_deref().unwrap_or(&utc_now_iso()),
            )?;
            report.rejections += 1;
        }
        tx.commit()?;
    } else {
        tracing::info!(
            "No {} next to the images: adopting the folder's files only",
            STATE_FILENAME
        );
    }

    let reconciled = library.reconcile(&config.work_names())?;
    report.forgotten = reconciled.forgotten;
    report.adopted = reconciled.adopted;
    for record in library.files()? {
        *report.files.entry(record.work).or_default() += 1;
    }
    report.unlisted_works = report
        .files
        .keys()
        .filter(|w| config.work(w).is_none())
        .cloned()
        .collect();
    Ok((library, report))
}
