//! "Check my collection again": after the rules change (a new blocked tag, a smaller cap…),
//! find the wallpapers that no longer pass, show why, and delete them once the user confirms.
//! The rule-checking core of `legacy/wallfetch/clean.py`; its migration of old file names and
//! Reddit images is not needed any more.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::filters::{Blocklist, ImageRules, RuleCheck, check_image, rejection_reason};
use crate::library::{FileRecord, Library, LibraryError, md5_hex};
use crate::settings::EngineConfig;
use crate::wallhaven::{WallhavenApi, WallhavenError, WallpaperInfo};

/// Cached details older than this are fetched again: tags on Wallhaven do change.
const CACHE_MAX_AGE_SECS: i64 = 7 * 24 * 3600;
/// Written to disk every this many new lookups, so an interrupted recheck keeps its progress.
const FLUSH_EVERY: usize = 25;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedInfo {
    fetched_at: i64,
    /// `None`: the wallpaper is gone from Wallhaven.
    info: Option<CachedWallpaper>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedWallpaper {
    url: String,
    favorites: u32,
    tag_names: Vec<String>,
    tag_ids: Vec<u32>,
}

/// Wallpaper details already fetched from Wallhaven, kept on disk so that previewing then
/// applying a recheck asks Wallhaven only once.
pub struct TagCache {
    path: PathBuf,
    entries: HashMap<String, CachedInfo>,
    unsaved: usize,
}

impl TagCache {
    /// Loads the cache; a missing or unreadable file gives an empty one.
    pub fn open(path: &Path) -> Self {
        let entries = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            path: path.to_path_buf(),
            entries,
            unsaved: 0,
        }
    }

    /// From the cache, or from Wallhaven on a miss. `None` when the wallpaper is gone.
    pub fn get(
        &mut self,
        api: &mut dyn WallhavenApi,
        id: &str,
    ) -> Result<Option<WallpaperInfo>, WallhavenError> {
        let now = chrono::Utc::now().timestamp();
        let fresh = self
            .entries
            .get(id)
            .is_some_and(|e| now - e.fetched_at < CACHE_MAX_AGE_SECS);
        if !fresh {
            let info = api.wallpaper(id)?;
            let cached = info.map(|i| CachedWallpaper {
                url: i.url,
                favorites: i.favorites,
                tag_names: i.tag_names,
                tag_ids: i.tag_ids,
            });
            self.entries.insert(
                id.to_string(),
                CachedInfo {
                    fetched_at: now,
                    info: cached,
                },
            );
            self.unsaved += 1;
            if self.unsaved >= FLUSH_EVERY
                && let Err(err) = self.flush()
            {
                tracing::warn!("Could not save the tag cache: {err}");
            }
        }
        Ok(self.entries[id].info.clone().map(|c| WallpaperInfo {
            id: id.to_string(),
            url: c.url,
            favorites: c.favorites,
            tag_names: c.tag_names,
            tag_ids: c.tag_ids,
            ..WallpaperInfo::default()
        }))
    }

    /// Writes the cache to disk (through a temporary file, so it is never half-written).
    pub fn flush(&mut self) -> std::io::Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut tmp = self.path.clone().into_os_string();
        tmp.push(".tmp");
        std::fs::write(&tmp, serde_json::to_vec(&self.entries)?)?;
        std::fs::rename(&tmp, &self.path)?;
        self.unsaved = 0;
        Ok(())
    }
}

/// Whether a removed wallpaper must also be refused for good, so that no download brings it back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Refused whatever the work (broken image, gone from Wallhaven).
    Permanent,
    /// Refused by the tag rules: checked again for each work, since the rules differ per work.
    Tags { names: Vec<String>, ids: Vec<u32> },
}

/// A wallpaper that would be deleted, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
    pub id: String,
    pub filename: String,
    pub reason: String,
    /// `None` for removals that are not about the wallpaper itself (over the cap, a duplicate,
    /// a work no longer followed): it may come back later.
    pub refusal: Option<Refusal>,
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

/// Works out what no longer passes the rules, without changing anything. In order:
/// 1. files of works no longer in the list;
/// 2. identical images (the oldest copy is kept);
/// 3. the rules of new downloads: tags (one Wallhaven call each, cached), then size and shape;
/// 4. each work's cap: the newest are kept.
///
/// Files the user put in the folder by hand are not managed by Kabegami and never listed.
pub fn plan(
    config: &EngineConfig,
    api: &mut dyn WallhavenApi,
    library: &Library,
    cache: &mut TagCache,
) -> Result<RecheckPlan, RecheckError> {
    let blocklist = Blocklist::compile(&config.blocklist);
    let image_rules = ImageRules::from_defaults(&config.defaults);
    let mut removals = Vec::new();
    let remove = |removals: &mut Vec<Removal>,
                  record: &FileRecord,
                  reason: String,
                  refusal: Option<Refusal>| {
        removals.push(Removal {
            id: record.id.clone(),
            filename: record.filename.clone(),
            reason,
            refusal,
        });
    };

    // Oldest first: the order duplicates and caps are decided in.
    let mut files = library.files()?;
    files.retain(|r| !r.is_local()); // the user's own: no rule applies
    files.sort_by(|a, b| a.added_at.cmp(&b.added_at));

    let mut candidates = Vec::new();
    for record in files {
        if config.work(&record.work).is_none() {
            remove(
                &mut removals,
                &record,
                "work no longer in your list".into(),
                None,
            );
        } else {
            candidates.push(record);
        }
    }

    let mut seen_md5 = HashSet::new();
    let mut unique = Vec::new();
    for record in candidates {
        let path = library.images_dir().join(&record.filename);
        let md5 = match &record.md5 {
            Some(md5) => md5.clone(),
            None => md5_hex(&std::fs::read(&path).map_err(LibraryError::from)?),
        };
        if seen_md5.insert(md5) {
            unique.push(record);
        } else {
            remove(&mut removals, &record, "duplicate image".into(), None);
        }
    }

    let mut survivors: BTreeMap<&str, Vec<FileRecord>> = BTreeMap::new();
    for (i, record) in unique.into_iter().enumerate() {
        if i > 0 && i % 50 == 0 {
            tracing::info!("Checked {i} wallpapers...");
        }
        let work = config
            .work(&record.work)
            .expect("works no longer listed were removed above");
        let Some(info) = cache.get(api, &record.id)? else {
            remove(
                &mut removals,
                &record,
                "no longer on Wallhaven".into(),
                Some(Refusal::Permanent),
            );
            continue;
        };
        let reason = rejection_reason(&RuleCheck {
            tag_names: &info.tag_names,
            tag_ids: &info.tag_ids,
            kind: work.kind,
            work_tags: &work.tags,
            favorites: Some(info.favorites),
            min_favorites: config.defaults.min_favorites,
            blocklist: blocklist.as_ref(),
        });
        if let Some(reason) = reason {
            remove(
                &mut removals,
                &record,
                reason,
                Some(Refusal::Tags {
                    names: info.tag_names,
                    ids: info.tag_ids,
                }),
            );
            continue;
        }
        let data = std::fs::read(library.images_dir().join(&record.filename))
            .map_err(LibraryError::from)?;
        if let Some(problem) = check_image(&data, &image_rules).problem {
            remove(&mut removals, &record, problem, Some(Refusal::Permanent));
            continue;
        }
        survivors
            .entry(work.name.as_str())
            .or_default()
            .push(record);
    }

    let mut kept = BTreeMap::new();
    for work in &config.works {
        let group = survivors.remove(work.name.as_str()).unwrap_or_default();
        // Favourites are outside the cap.
        let capped: Vec<&FileRecord> = group.iter().filter(|r| !r.favourite).collect();
        let excess = capped.len().saturating_sub(work.cap as usize);
        for record in capped.into_iter().take(excess) {
            remove(
                &mut removals,
                record,
                format!("over the cap of {} (oldest)", work.cap),
                None,
            );
        }
        kept.insert(work.name.clone(), group.len() - excess);
    }

    Ok(RecheckPlan { removals, kept })
}

/// Deletes what [`plan`] found, and remembers the refusals so those wallpapers never come back.
pub fn apply(plan: &RecheckPlan, library: &mut Library) -> Result<(), LibraryError> {
    for removal in &plan.removals {
        library.delete(&removal.id)?;
        match &removal.refusal {
            None => {}
            Some(Refusal::Permanent) => library.reject(&removal.id, &removal.reason, None)?,
            Some(Refusal::Tags { names, ids }) => {
                library.reject(&removal.id, &removal.reason, Some((names, ids)))?
            }
        }
    }
    Ok(())
}
