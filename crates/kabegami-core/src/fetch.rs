//! One download run: fill every work up to its quota, then rotate out the oldest beyond its cap.
//! Ported from `legacy/wallfetch/fetch.py`.
//!
//! Searches are pulled one page at a time, only when needed: the number and order of API calls,
//! and the page each search resumes from, depend on it. The Python generators became small state
//! machines ([`TagStream`], [`Candidates`]) that borrow the client only while pulling.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::filters::{Blocklist, ImageRules, RuleCheck, check_image, rejection_reason};
use crate::library::{Library, LibraryError, MAX_DOWNLOAD_FAILURES, md5_hex};
use crate::settings::{EngineConfig, Work};
use crate::wallhaven::{Search, SearchItem, Sorting, WallhavenApi, WallhavenError};

/// Range of the "top of the month" listing read before all-time favourites.
pub const TOPLIST_RANGE: &str = "1M";
pub const TOPLIST_PAGES: u32 = 3;

/// In a light run, a full work gets this fraction of its usual new wallpapers.
const LIGHT_SHARE: u32 = 5;

/// Stops a run between two steps (the Stop button, quitting the app).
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

/// Live progress, for the interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchEvent {
    WorkStarted {
        work: String,
        target: u32,
    },
    Downloaded {
        work: String,
        filename: String,
    },
    Refused {
        work: String,
        id: String,
        reason: String,
    },
    WorkFinished(WorkReport),
}

#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("the download run was stopped")]
    Cancelled,
    /// For example on a drive that is unplugged.
    #[error("the wallpaper folder is out of reach")]
    FolderMissing,
    #[error(transparent)]
    Library(#[from] LibraryError),
}

/// Why filling one work stopped early.
#[derive(Debug, thiserror::Error)]
enum FillError {
    #[error("stopped")]
    Cancelled,
    #[error(transparent)]
    Wallhaven(#[from] WallhavenError),
    #[error(transparent)]
    Library(#[from] LibraryError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Downloaded,
    Rejected,
    Skipped,
    Failed,
}

/// Receives each [`FetchEvent`] as it happens.
type EventHandler<'a> = Box<dyn FnMut(&FetchEvent) + 'a>;

pub struct Fetcher<'a> {
    config: &'a EngineConfig,
    api: &'a mut dyn WallhavenApi,
    library: &'a mut Library,
    cancel: CancelFlag,
    blocklist: Option<Blocklist>,
    image_rules: ImageRules,
    light: bool,
    on_event: Option<EventHandler<'a>>,
}

impl<'a> Fetcher<'a> {
    pub fn new(
        config: &'a EngineConfig,
        api: &'a mut dyn WallhavenApi,
        library: &'a mut Library,
        cancel: CancelFlag,
    ) -> Self {
        Self {
            config,
            api,
            library,
            cancel,
            blocklist: Blocklist::compile(&config.blocklist),
            image_rules: ImageRules::from_defaults(&config.defaults),
            light: false,
            on_event: None,
        }
    }

    /// Goes easy on the connection: a work that is already full only gets a few new wallpapers,
    /// enough to keep it fresh.
    pub fn light(mut self, light: bool) -> Self {
        self.light = light;
        self
    }

    /// How many new wallpapers the work gets in this run.
    fn quota(&self, work: &Work) -> Result<u32, LibraryError> {
        if self.light && self.library.is_full(&work.name, work.cap)? {
            return Ok((work.per_run / LIGHT_SHARE).max(1));
        }
        Ok(work.per_run)
    }

    /// Calls `f` for every step of the run.
    pub fn on_event(mut self, f: impl FnMut(&FetchEvent) + 'a) -> Self {
        self.on_event = Some(Box::new(f));
        self
    }

    /// Works in the user's order, then discovery with the slots exhausted works left unused.
    pub fn run(&mut self) -> Result<Vec<WorkReport>, FetchError> {
        if !self.library.folder_available() {
            return Err(FetchError::FolderMissing);
        }
        self.library.remove_partial_downloads()?;
        let config = self.config;
        let mut reports = Vec::new();
        let mut unused_slots = 0;
        for work in config.regular_works() {
            let report = self.process(work, self.quota(work)?)?;
            if report.exhausted {
                unused_slots += report.target.saturating_sub(report.downloaded);
            }
            reports.push(report);
        }
        if let Some(discovery) = config.discovery() {
            let quota = self.quota(discovery)?;
            let target = (quota + unused_slots).min(discovery.cap);
            if unused_slots > 0 {
                tracing::info!(
                    "{} gets {} extra slot(s) from exhausted works",
                    discovery.name,
                    target.saturating_sub(quota)
                );
            }
            reports.push(self.process(discovery, target)?);
        }
        Ok(reports)
    }

    fn emit(&mut self, event: FetchEvent) {
        if let Some(f) = self.on_event.as_mut() {
            f(&event);
        }
    }

    fn process(&mut self, work: &Work, target: u32) -> Result<WorkReport, FetchError> {
        self.emit(FetchEvent::WorkStarted {
            work: work.name.clone(),
            target,
        });
        let mut report = WorkReport {
            name: work.name.clone(),
            target,
            ..WorkReport::default()
        };
        match self.fill(work, &mut report) {
            Ok(()) => {}
            Err(FillError::Cancelled) => return Err(FetchError::Cancelled),
            Err(err) => {
                tracing::error!("{}: skipping this work for now ({err})", work.name);
                report.error = Some(err.to_string());
            }
        }
        report.removed = self.library.enforce_cap(&work.name, work.cap)?.len() as u32;
        tracing::info!(
            "{}: +{} new, -{} rotated out, {} refused{}",
            work.name,
            report.downloaded,
            report.removed,
            report.rejected,
            if report.exhausted {
                " (catalogue exhausted)"
            } else {
                ""
            }
        );
        self.emit(FetchEvent::WorkFinished(report.clone()));
        Ok(report)
    }

    fn fill(&mut self, work: &Work, report: &mut WorkReport) -> Result<(), FillError> {
        if report.target == 0 {
            return Ok(());
        }
        for attempt in 1..=2 {
            let mut candidates = Candidates::new(work);
            loop {
                self.check_cancel()?;
                let Some(item) = candidates.next(
                    &mut *self.api,
                    &mut *self.library,
                    self.config.defaults.min_favorites,
                )?
                else {
                    break;
                };
                match self.consider(work, &item)? {
                    Outcome::Downloaded => report.downloaded += 1,
                    Outcome::Rejected => report.rejected += 1,
                    Outcome::Skipped | Outcome::Failed => {}
                }
                if report.downloaded >= report.target {
                    report.exhausted = false;
                    return Ok(());
                }
            }
            // Every candidate was used up before reaching the target.
            report.exhausted = true;
            if attempt == 1 && self.library.reset_cycle(&work.name)? {
                report.new_cycle = true;
                tracing::info!("{}: whole catalogue seen, starting a new cycle", work.name);
                continue;
            }
            return Ok(());
        }
        Ok(())
    }

    fn check_cancel(&self) -> Result<(), FillError> {
        if self.cancel.is_cancelled() {
            Err(FillError::Cancelled)
        } else {
            Ok(())
        }
    }

    fn reason(
        &self,
        work: &Work,
        tag_names: &[String],
        tag_ids: &[u32],
        favorites: u32,
    ) -> Option<String> {
        rejection_reason(&RuleCheck {
            tag_names,
            tag_ids,
            kind: work.kind,
            work_tags: &work.tags,
            favorites: Some(favorites),
            min_favorites: self.config.defaults.min_favorites,
            blocklist: self.blocklist.as_ref(),
        })
    }

    fn refuse(
        &mut self,
        work: &Work,
        id: &str,
        reason: &str,
        tags: Option<(&[String], &[u32])>,
    ) -> Result<Outcome, FillError> {
        self.library.reject(id, reason, tags)?;
        tracing::debug!("{}: refused {id} ({reason})", work.name);
        self.emit(FetchEvent::Refused {
            work: work.name.clone(),
            id: id.to_string(),
            reason: reason.to_string(),
        });
        Ok(Outcome::Rejected)
    }

    fn consider(&mut self, work: &Work, item: &SearchItem) -> Result<Outcome, FillError> {
        let id = item.id.as_str();
        if self.library.has(id)?
            || self.library.is_seen(&work.name, id)?
            || item.favorites < self.config.defaults.min_favorites
        {
            return Ok(Outcome::Skipped);
        }

        let mut credits = None;
        let tags = match self.library.rejection(id)? {
            // The user banned it: never again.
            Some(cached) if cached.is_ban() => return Ok(Outcome::Skipped),
            Some(cached) => {
                // Without tags the refusal is permanent (broken image, deleted wallpaper).
                let Some(names) = cached.tag_names else {
                    return Ok(Outcome::Skipped);
                };
                let ids = cached.tag_ids.unwrap_or_default();
                if self.reason(work, &names, &ids, item.favorites).is_some() {
                    return Ok(Outcome::Skipped);
                }
                (names, ids)
            }
            None => match self.api.wallpaper(id)? {
                None => return self.refuse(work, id, "no longer on Wallhaven", None),
                Some(info) => {
                    if let Some(reason) =
                        self.reason(work, &info.tag_names, &info.tag_ids, info.favorites)
                    {
                        return self.refuse(
                            work,
                            id,
                            &reason,
                            Some((&info.tag_names, &info.tag_ids)),
                        );
                    }
                    credits = Some(info.credits);
                    (info.tag_names, info.tag_ids)
                }
            },
        };

        self.check_cancel()?;
        let Some(data) = self.api.download(&item.url) else {
            if self.library.record_download_failure(id)? >= MAX_DOWNLOAD_FAILURES {
                return self.refuse(work, id, "download kept failing", None);
            }
            return Ok(Outcome::Failed);
        };
        self.check_cancel()?; // stopped during the download: do not keep a half-finished step

        if let Some(problem) = check_image(&data, &self.image_rules).problem {
            return self.refuse(work, id, &problem, None);
        }

        let md5 = md5_hex(&data);
        if self.library.owner_of_md5(&md5)?.is_some() {
            self.library.mark_seen(&work.name, id)?;
            return Ok(Outcome::Skipped);
        }

        match self
            .library
            .store(&work.name, id, &extension_of(&item.url), &data, &md5)?
        {
            None => Ok(Outcome::Failed),
            Some(filename) => {
                // Kept for its info card, and to suggest tags to block if it gets banned.
                if tags.0.len() == tags.1.len() {
                    self.library.set_tags(id, &tags.0, &tags.1)?;
                }
                if let Some(credits) = &credits {
                    self.library.set_credits(id, credits)?;
                }
                tracing::info!("{}: + {filename}", work.name);
                self.emit(FetchEvent::Downloaded {
                    work: work.name.clone(),
                    filename,
                });
                Ok(Outcome::Downloaded)
            }
        }
    }
}

/// The file extension of an image URL, `jpg` when there is none.
fn extension_of(url: &str) -> String {
    let last = url.rsplit(['/', '\\']).next().unwrap_or_default();
    match last.rsplit_once('.') {
        Some((stem, ext))
            if !stem.is_empty()
                && !ext.is_empty()
                && ext.chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            ext.to_lowercase()
        }
        _ => "jpg".into(),
    }
}

/// The candidates of one work: its tags' streams take turns, one item at a time.
struct Candidates {
    streams: Vec<TagStream>,
    index: usize,
}

impl Candidates {
    fn new(work: &Work) -> Self {
        let streams = if work.is_discovery() {
            vec![TagStream::new(work, None)]
        } else {
            work.tags
                .iter()
                .map(|&tag| TagStream::new(work, Some(tag)))
                .collect()
        };
        Self { streams, index: 0 }
    }

    fn next(
        &mut self,
        api: &mut dyn WallhavenApi,
        library: &mut Library,
        min_favorites: u32,
    ) -> Result<Option<SearchItem>, FillError> {
        while !self.streams.is_empty() {
            if self.index >= self.streams.len() {
                self.index = 0;
            }
            match self.streams[self.index].next(api, library, min_favorites)? {
                Some(item) => {
                    self.index += 1;
                    return Ok(Some(item));
                }
                // The next stream slides into this index.
                None => {
                    self.streams.remove(self.index);
                }
            }
        }
        Ok(None)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// This month's most popular; `next` is the page to fetch next.
    Toplist {
        next: u32,
    },
    /// About to start the all-time favourites from the saved cursor.
    FavouritesStart,
    Favourites {
        next: u32,
    },
    Done,
}

/// One tag's search: this month's top list, then all-time favourites from the saved page.
struct TagStream {
    work: String,
    categories: &'static str,
    query: Option<String>,
    /// Cursor key: the tag id, or `discovery`.
    key: String,
    phase: Phase,
    buffer: VecDeque<SearchItem>,
    /// The buffered items come from the favourites listing (where low favourites end the stream).
    buffer_is_favourites: bool,
}

impl TagStream {
    fn new(work: &Work, tag: Option<u32>) -> Self {
        Self {
            work: work.name.clone(),
            categories: work.kind.categories(),
            query: tag.map(|t| format!("id:{t}")),
            key: tag.map_or_else(|| "discovery".to_string(), |t| t.to_string()),
            phase: Phase::Toplist { next: 1 },
            buffer: VecDeque::new(),
            buffer_is_favourites: false,
        }
    }

    fn next(
        &mut self,
        api: &mut dyn WallhavenApi,
        library: &mut Library,
        min_favorites: u32,
    ) -> Result<Option<SearchItem>, FillError> {
        loop {
            if let Some(item) = self.buffer.pop_front() {
                if self.buffer_is_favourites && item.favorites < min_favorites {
                    // Sorted by favourites: everything after this is below the bar.
                    self.buffer.clear();
                    self.phase = Phase::Done;
                    return Ok(None);
                }
                return Ok(Some(item));
            }
            match self.phase {
                Phase::Done => return Ok(None),
                Phase::Toplist { next } => {
                    let page = api.search(&Search {
                        query: self.query.as_deref(),
                        categories: self.categories,
                        sorting: Sorting::Toplist,
                        page: next,
                        top_range: Some(TOPLIST_RANGE),
                    })?;
                    let last =
                        page.items.is_empty() || next >= page.last_page || next >= TOPLIST_PAGES;
                    self.phase = if last {
                        Phase::FavouritesStart
                    } else {
                        Phase::Toplist { next: next + 1 }
                    };
                    self.buffer = page.items.into();
                    self.buffer_is_favourites = false;
                }
                Phase::FavouritesStart => {
                    self.phase = Phase::Favourites {
                        next: library.get_cursor(&self.work, &self.key)?,
                    };
                }
                Phase::Favourites { next } => {
                    library.set_cursor(&self.work, &self.key, next)?;
                    let page = api.search(&Search {
                        query: self.query.as_deref(),
                        categories: self.categories,
                        sorting: Sorting::Favorites,
                        page: next,
                        top_range: None,
                    })?;
                    let last = page.items.is_empty() || next >= page.last_page;
                    self.phase = if last {
                        Phase::Done
                    } else {
                        Phase::Favourites { next: next + 1 }
                    };
                    self.buffer = page.items.into();
                    self.buffer_is_favourites = true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::extension_of;

    #[test]
    fn extension_comes_from_the_url_with_jpg_as_fallback() {
        assert_eq!(
            extension_of("https://w.wallhaven.cc/full/94/wallhaven-94x38z.PNG"),
            "png"
        );
        assert_eq!(
            extension_of("https://w.wallhaven.cc/full/94/wallhaven-94x38z"),
            "jpg"
        );
        assert_eq!(extension_of("https://w.example/full/.hidden"), "jpg");
    }
}
