//! The app's heart, on its own thread: it changes the wallpaper on time, on unlock and when
//! screens change, starts downloads when they are due, and runs the commands of the tray and the
//! palette.
//!
//! Everything arrives as a [`Command`] on one channel, so the state needs no lock. Downloads run
//! on another thread with their own database connection, and report back with
//! [`Command::FetchDone`]. After every change the engine publishes what the palette shows
//! ([`view`]).

mod bans;
mod collection;
#[cfg(test)]
mod tests;
mod view;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use crate::first_run::{INSTALLED_AT, LAST_FETCH_AT, images_dir};
use crate::i18n::{new_wallpapers, t};
use crate::palette::{PaletteView, wallhaven_url};
use crate::paths::Paths;
use crate::shell::Shell;
use chrono::{DateTime, Utc};
use kabegami_core::fetch::{CancelFlag, FetchEvent, Fetcher, WorkReport};
use kabegami_core::library::{Library, utc_now_iso};
use kabegami_core::local;
use kabegami_core::rotation::{Assignment, Picture, Rotation, RotationState, Screen};
use kabegami_core::schedule;
use kabegami_core::settings::{AppSettings, DownloadMode};
use kabegami_core::suggest::Suggestion;
use kabegami_core::wallhaven::{ClientOptions, WallhavenApi, WallhavenClient};
use kabegami_desktop::{Desktop, DesktopError, SystemEvent};

/// How many times to pick again when the files picked turn out to be gone.
const PICK_ATTEMPTS: usize = 5;
const ROTATION_STATE: &str = "rotation_state";
/// Screens send several "changed" messages in a row; react once they settle.
const SCREENS_SETTLE: Duration = Duration::from_secs(3);
/// How often to look whether a download is due.
const FETCH_CHECK: Duration = Duration::from_secs(15 * 60);
/// How often to look for new pictures in the user's own folders.
const FOLDER_SCAN: Duration = Duration::from_secs(60 * 60);
/// How long Kabegami's transition between two wallpapers lasts.
const TRANSITION: Duration = Duration::from_millis(1600);
/// After unlocking, wait for the lock screen to fade away, so the transition is seen.
const UNLOCK_DELAY: Duration = Duration::from_secs(1);

#[derive(Debug)]
pub enum Command {
    /// Forward (positive) or back through the history; past the latest, a new wallpaper.
    Navigate(i32),
    /// On the given screen, or the main one.
    ToggleFavourite {
        screen: Option<String>,
    },
    /// Bans the wallpaper of the given screen (or the main one). With `undoable`, it is only
    /// final after a few seconds, during which [`Command::UndoBan`] brings it back.
    Ban {
        screen: Option<String>,
        why: Option<String>,
        undoable: bool,
    },
    UndoBan,
    /// The main screen's wallpaper page on Wallhaven (from the tray).
    Info,
    /// A wallpaper's page on Wallhaven; one of the user's own opens in their viewer.
    OpenPage {
        id: String,
    },
    /// Where its uploader says the wallpaper comes from.
    OpenSource {
        id: String,
    },
    BlockTag {
        tag_id: u32,
        name: String,
    },
    DismissSuggestion {
        tag_id: u32,
    },
    /// The tags of a banned wallpaper, fetched after the ban.
    BanTags {
        id: String,
        names: Vec<String>,
        ids: Vec<u32>,
    },
    TogglePause,
    DownloadNow,
    CancelDownload,
    System(SystemEvent),
    FetchProgress(FetchEvent),
    FetchDone(Result<Vec<WorkReport>, String>),
    /// The user's own folders were looked at: whether anything changed there.
    FoldersScanned(Result<bool, String>),
    // -- from the window --
    SetFavourite {
        id: String,
        on: bool,
    },
    /// On screen, it is replaced and can be undone like from the palette; elsewhere it is final.
    BanPicture {
        id: String,
        why: Option<String>,
    },
    Unban {
        id: String,
    },
    /// Shows a wallpaper of the collection on the main screen now.
    ShowPicture {
        id: String,
    },
    /// Changes some settings (objects are merged, lists replaced); answers with the settings
    /// as saved, or every problem found.
    UpdateSettings {
        patch: serde_json::Value,
        reply: Sender<Result<AppSettings, Vec<crate::window::Problem>>>,
    },
    /// Stops following a work; its wallpapers go too unless `keep_files`. Favourites stay.
    RemoveWork {
        name: String,
        keep_files: bool,
    },
}

enum Shown {
    /// `(screen, picture)`.
    PerScreen(Vec<(String, PathBuf)>),
    /// One picture across every screen.
    Span(PathBuf),
}

pub struct Engine {
    shell: Box<dyn Shell>,
    desktop: Box<dyn Desktop>,
    paths: Paths,
    settings: AppSettings,
    images_dir: PathBuf,
    library: Library,
    /// The wallpaper folder is out of reach (an unplugged drive), and the user was told.
    folder_missing: bool,
    next_scan: Instant,
    /// The user's own folders are being looked at.
    scanning: bool,
    /// The folders changed meanwhile: look again.
    scan_again: bool,
    rotation: Rotation,
    tx: Sender<Command>,
    /// The round on screen while stepping back with Previous; `None` means the latest.
    position: Option<i64>,
    next_rotation: Instant,
    screens_changed: Option<Instant>,
    /// The session is locked: nobody sees the wallpaper, so it does not change.
    locked: bool,
    next_fetch_check: Instant,
    fetching: Option<CancelFlag>,
    /// Shows a summary when the run ends (manual runs always do).
    announce_fetch: bool,
    /// A ban the user can still undo.
    pending_ban: Option<bans::PendingBan>,
    /// A tag to suggest blocking, shown in the palette.
    suggestion: Option<Suggestion>,
    /// A wallpaper change is under way.
    busy: bool,
    /// What the desktop was last told to show.
    shown: Option<Shown>,
    /// Thumbnails as `data:` URLs, by wallpaper id.
    thumb_urls: HashMap<String, String>,
    /// The download of this session: running or the last one.
    progress: crate::palette::FetchView,
    /// Goes up whenever the collection changes.
    revision: u64,
    /// The last view published.
    view: PaletteView,
}

impl Engine {
    pub fn new(
        shell: Box<dyn Shell>,
        desktop: Box<dyn Desktop>,
        paths: Paths,
        settings: AppSettings,
        tx: Sender<Command>,
    ) -> Result<Self, String> {
        let images_dir = images_dir(&settings, &paths);
        let library = Library::open(&paths.db, &images_dir, &settings.engine.work_names())
            .map_err(|e| e.to_string())?;
        let state: RotationState = library
            .meta(ROTATION_STATE)
            .ok()
            .flatten()
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default();
        let now = Instant::now();
        Ok(Self {
            shell,
            desktop,
            paths,
            images_dir,
            library,
            folder_missing: false,
            next_scan: now,
            scanning: false,
            scan_again: false,
            rotation: Rotation::new(state),
            tx,
            position: None,
            next_rotation: now, // a fresh wallpaper at startup
            screens_changed: None,
            locked: false,
            next_fetch_check: now, // catch up at startup
            fetching: None,
            announce_fetch: false,
            pending_ban: None,
            suggestion: None,
            busy: false,
            shown: None,
            thumb_urls: HashMap::new(),
            progress: Default::default(),
            revision: 0,
            view: PaletteView::default(),
            settings,
        })
    }

    pub fn run(mut self, rx: Receiver<Command>) {
        self.shell.set_paused(self.settings.rotation.paused);
        self.update_suggestion();
        let mut backlog: VecDeque<Command> = VecDeque::new();
        loop {
            let command = match backlog.pop_front() {
                Some(command) => Ok(command),
                None => rx.recv_timeout(self.next_wake().saturating_duration_since(Instant::now())),
            };
            match command {
                // Several presses while a change was under way make one move, not a queue of
                // transitions: the steps add up, and only the last wallpaper is shown.
                Ok(Command::Navigate(mut steps)) => {
                    while let Ok(more) = rx.try_recv() {
                        match more {
                            Command::Navigate(more_steps) => steps += more_steps,
                            other => backlog.push_back(other),
                        }
                    }
                    self.navigate(steps);
                }
                Ok(command) => self.handle(command),
                Err(RecvTimeoutError::Timeout) => self.tick(),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    fn next_wake(&self) -> Instant {
        let mut wake = self.next_fetch_check.min(self.next_scan);
        if !self.settings.rotation.paused && !self.locked {
            wake = wake.min(self.next_rotation);
        }
        if let Some(at) = self.screens_changed {
            wake = wake.min(at);
        }
        if let Some(ban) = &self.pending_ban {
            wake = wake.min(ban.until);
        }
        wake
    }

    fn tick(&mut self) {
        let now = Instant::now();
        if self.pending_ban.as_ref().is_some_and(|b| now >= b.until) {
            self.commit_ban();
        }
        if self.screens_changed.is_some_and(|at| now >= at) {
            self.screens_changed = None;
            // A screen that was just plugged in needs a wallpaper of its own shape, unless the
            // regular change already gave it one.
            if !self.every_screen_covered() {
                self.rotate();
            }
        } else if !self.settings.rotation.paused && !self.locked && now >= self.next_rotation {
            self.rotate();
        }
        if now >= self.next_fetch_check {
            self.next_fetch_check = now + FETCH_CHECK;
            self.fetch_if_due();
        }
        if now >= self.next_scan {
            self.scan_folders();
        }
    }

    fn handle(&mut self, command: Command) {
        match &command {
            // A patch can hold every work: its keys say enough.
            Command::UpdateSettings { patch, .. } => {
                let keys: Vec<&String> = patch
                    .as_object()
                    .map(|o| o.keys().collect())
                    .unwrap_or_default();
                tracing::debug!("UpdateSettings {keys:?}");
            }
            // One a picture: the download logs its own outcome.
            Command::FetchProgress(_) => {}
            command => tracing::debug!("{command:?}"),
        }
        match command {
            Command::Navigate(steps) => self.navigate(steps),
            Command::ToggleFavourite { screen } => self.toggle_favourite(screen.as_deref()),
            Command::Ban {
                screen,
                why,
                undoable,
            } => self.ban(screen.as_deref(), why, undoable),
            Command::UndoBan => self.undo_ban(),
            Command::Info => {
                if let Some(id) = self.current_primary() {
                    self.open_page(&id);
                }
            }
            Command::OpenPage { id } => self.open_page(&id),
            Command::OpenSource { id } => self.open_source(&id),
            Command::BlockTag { tag_id, name } => self.block_tag(tag_id, &name),
            Command::DismissSuggestion { tag_id } => self.dismiss_suggestion(tag_id),
            Command::BanTags { id, names, ids } => self.ban_tags(&id, &names, &ids),
            Command::TogglePause => {
                self.settings.rotation.paused = !self.settings.rotation.paused;
                self.shell.set_paused(self.settings.rotation.paused);
                self.save_settings();
                self.next_rotation = Instant::now() + self.interval();
                self.publish();
            }
            Command::DownloadNow => self.start_fetch(true),
            Command::CancelDownload => {
                if let Some(cancel) = &self.fetching {
                    tracing::info!("Download stopped by the user");
                    cancel.cancel();
                    self.progress.stopped = true;
                    self.publish();
                }
            }
            Command::System(event) => self.on_system(event),
            Command::FetchProgress(event) => self.fetch_progress(event),
            Command::FetchDone(result) => self.fetch_done(result),
            Command::FoldersScanned(result) => self.folders_scanned(result),
            Command::SetFavourite { id, on } => self.set_favourite(&id, on),
            Command::BanPicture { id, why } => self.ban_picture(&id, why),
            Command::Unban { id } => self.unban(&id),
            Command::ShowPicture { id } => self.show_picture(&id),
            Command::UpdateSettings { patch, reply } => {
                let _ = reply.send(self.update_settings(patch));
            }
            Command::RemoveWork { name, keep_files } => self.remove_work(&name, keep_files),
        }
    }

    fn open_page(&self, id: &str) {
        if local::is_local(id) {
            if let Some(path) = self.path_of(id) {
                self.shell.open_file(&path);
            }
        } else {
            self.shell.open_url(&wallhaven_url(id));
        }
    }

    fn open_source(&self, id: &str) {
        let source = self.library.credits(id).ok().flatten();
        // Anyone can write anything there: only web pages are opened.
        if let Some(url) = source.and_then(|c| c.source).filter(|s| is_web_page(s)) {
            self.shell.open_url(&url);
        }
    }

    /// Changes the wallpapers, with the transition if it is on. The palette shows the change as
    /// under way meanwhile.
    fn apply(&mut self, pictures: &[(String, PathBuf)]) -> Result<(), DesktopError> {
        self.set_busy(true);
        let result = if self.settings.rotation.transition {
            self.desktop
                .set_wallpapers_with_transition(pictures, TRANSITION)
        } else {
            self.desktop.set_wallpapers(pictures)
        };
        self.set_busy(false);
        if result.is_ok() {
            self.shown = Some(Shown::PerScreen(pictures.to_vec()));
        }
        result
    }

    /// Another virtual desktop is on show, with an older wallpaper: gives it the current one.
    /// Nothing is picked, recorded or delayed, and there is no transition.
    fn show_again(&self) {
        let result = match &self.shown {
            Some(Shown::PerScreen(pictures)) if pictures.iter().all(|(_, p)| p.is_file()) => {
                self.desktop.set_wallpapers(pictures)
            }
            Some(Shown::Span(picture)) if picture.is_file() => self.desktop.set_span(picture),
            _ => return,
        };
        if let Err(err) = result {
            tracing::warn!("Cannot show the wallpaper on this desktop: {err}");
        }
    }

    /// Whether every screen plugged in now got a picture in the round on screen.
    fn every_screen_covered(&self) -> bool {
        match self.desktop.monitors() {
            Ok(monitors) => {
                let picks = self.current_picks();
                monitors
                    .iter()
                    .all(|m| picks.iter().any(|(screen, _)| screen == &m.id))
            }
            Err(_) => false,
        }
    }

    fn interval(&self) -> Duration {
        Duration::from_secs(u64::from(self.settings.rotation.interval_minutes.max(1)) * 60)
    }

    fn save_settings(&self) {
        if let Err(err) = self.settings.save(&self.paths.settings) {
            tracing::error!("Cannot save the settings: {err}");
        }
    }

    fn notify(&self, body: &str) {
        self.shell.notify(body);
    }

    // -- the wallpaper folder --------------------------------------------------------------------

    /// Whether the wallpaper folder can be reached. Tells the user once when it cannot (an
    /// unplugged drive), and catches up when it comes back.
    fn folder_ready(&mut self) -> bool {
        let ready = self.library.folder_available();
        if ready && self.folder_missing {
            tracing::info!("The wallpaper folder is back");
            self.match_folder();
        } else if !ready && !self.folder_missing {
            tracing::warn!("{} is out of reach", self.images_dir.display());
            self.notify(&format!(
                "{} {}",
                t("folder_missing"),
                self.images_dir.display()
            ));
        }
        self.folder_missing = !ready;
        ready
    }

    /// Files were deleted or came back while Kabegami was running.
    fn match_folder(&mut self) {
        let works = self.settings.engine.work_names();
        if let Err(err) = self.library.reconcile(&works) {
            tracing::warn!("Cannot match the library to the folder: {err}");
        }
        self.revision += 1;
    }

    // -- the user's own folders ------------------------------------------------------------------

    /// Looks for what changed in the user's own folders, on a thread: they can be big, or on a
    /// slow drive.
    fn scan_folders(&mut self) {
        self.next_scan = Instant::now() + FOLDER_SCAN;
        if self.scanning {
            self.scan_again = true;
            return;
        }
        let counts = self.library.work_counts().unwrap_or_default();
        if self.settings.local_folders.is_empty() && !counts.iter().any(|c| c.local) {
            return;
        }
        let taken: Vec<String> = counts
            .into_iter()
            .filter(|c| !c.local)
            .map(|c| c.work)
            .chain(self.settings.engine.work_names())
            .collect();
        let folders = local::named(&self.settings.local_folders, &taken);
        let (db, images_dir, tx) = (
            self.paths.db.clone(),
            self.images_dir.clone(),
            self.tx.clone(),
        );
        let spawned = std::thread::Builder::new()
            .name("kabegami-folders".into())
            .spawn(move || {
                let result = Library::open_unreconciled(&db, &images_dir)
                    .and_then(|mut library| library.sync_folders(&folders))
                    .map_err(|e| e.to_string());
                let _ = tx.send(Command::FoldersScanned(result));
            });
        match spawned {
            Ok(_) => self.scanning = true,
            Err(err) => tracing::error!("Cannot look at the user's folders: {err}"),
        }
    }

    fn folders_scanned(&mut self, result: Result<bool, String>) {
        self.scanning = false;
        match result {
            Ok(true) => {
                tracing::info!("The user's own folders changed");
                self.changed();
                // The first pictures of an empty collection show at once.
                if self.current_picks().is_empty() && !self.locked {
                    self.rotate();
                }
            }
            Ok(false) => {}
            Err(err) => tracing::warn!("Cannot look at the user's folders: {err}"),
        }
        if std::mem::take(&mut self.scan_again) {
            self.scan_folders();
        }
    }

    // -- rotation ------------------------------------------------------------------------------

    /// What each screen shows now, `(screen id, picture id)`.
    fn current_picks(&self) -> Vec<(String, String)> {
        let round = match self.position {
            Some(round) => Some(round),
            None => self.library.last_round().ok().flatten(),
        };
        round
            .and_then(|r| self.library.round(r).ok())
            .unwrap_or_default()
    }

    /// Moves `steps` rounds through the history (back when negative). Going past the latest
    /// round picks new wallpapers. Rounds whose files are gone are skipped, and only the round
    /// reached is shown.
    fn navigate(&mut self, steps: i32) {
        if steps == 0 {
            return;
        }
        let last = match self.library.last_round() {
            Ok(Some(last)) => last,
            _ => {
                if steps > 0 {
                    self.rotate();
                }
                return;
            }
        };
        let from = self.position.unwrap_or(last);
        let direction: i64 = if steps > 0 { 1 } else { -1 };
        let mut remaining = steps.unsigned_abs();
        let mut target = None;
        let mut round = from + direction;
        while remaining > 0 && round >= 1 && round <= last {
            if self.round_available(round) {
                target = Some(round);
                remaining -= 1;
            }
            round += direction;
        }
        if steps > 0 && remaining > 0 {
            self.rotate(); // past the latest
        } else if let Some(round) = target
            && self.show_round(round)
        {
            self.position = (round < last).then_some(round);
        }
    }

    /// Whether a past round can be shown again: all its files are there, none being banned.
    fn round_available(&self, round: i64) -> bool {
        let Ok(picks) = self.library.round(round) else {
            return false;
        };
        !picks.is_empty()
            && picks
                .iter()
                .all(|(_, id)| !self.is_being_banned(id) && self.path_of(id).is_some())
    }

    /// Shows a past round again, without recording it. False if one of its files is gone.
    fn show_round(&mut self, round: i64) -> bool {
        let Ok(picks) = self.library.round(round) else {
            return false;
        };
        let mut pictures = Vec::with_capacity(picks.len());
        for (screen, id) in &picks {
            match self.path_of(id) {
                Some(path) => pictures.push((screen.clone(), path)),
                None => return false,
            }
        }
        if pictures.is_empty() {
            return false;
        }
        match self.apply(&pictures) {
            Ok(()) => {
                self.next_rotation = Instant::now() + self.interval();
                self.position = Some(round);
                self.after_change(&picks);
                true
            }
            Err(err) => {
                tracing::warn!("Cannot show round {round} again: {err}");
                false
            }
        }
    }

    fn path_of(&self, id: &str) -> Option<PathBuf> {
        let record = self.library.file(id).ok().flatten()?;
        let path = self.images_dir.join(record.filename);
        path.is_file().then_some(path)
    }

    /// Every wallpaper that may be shown: in a folder that can be reached, and not being banned.
    fn showable(&self) -> Option<Vec<Picture>> {
        let records = match self.library.files() {
            Ok(records) => records,
            Err(err) => {
                tracing::error!("Cannot read the library: {err}");
                return None;
            }
        };
        let mut reachable: HashMap<Option<String>, bool> = HashMap::new();
        Some(
            records
                .into_iter()
                .filter(|r| {
                    *reachable
                        .entry(r.folder.clone())
                        .or_insert_with(|| match &r.folder {
                            Some(folder) => Path::new(folder).is_dir(),
                            None => self.library.folder_available(),
                        })
                })
                .filter(|r| !self.is_being_banned(&r.id))
                .map(|r| Picture {
                    id: r.id,
                    work: r.work,
                    size: r.size,
                    favourite: r.favourite,
                })
                .collect(),
        )
    }

    fn save_rotation(&mut self) {
        match serde_json::to_string(self.rotation.state()) {
            Ok(json) => {
                if let Err(err) = self.library.set_meta(ROTATION_STATE, &json) {
                    tracing::warn!("Cannot save the rotation: {err}");
                }
            }
            Err(err) => tracing::warn!("Cannot save the rotation: {err}"),
        }
    }

    /// The next wallpapers, all of them there. When some were deleted outside Kabegami, the
    /// library catches up with the folders.
    fn pick(&mut self, screens: &[Screen]) -> Option<Assignment> {
        let mut missing: HashSet<String> = HashSet::new();
        for attempt in 0..PICK_ATTEMPTS {
            let mut pictures = self.showable()?;
            pictures.retain(|p| !missing.contains(&p.id));
            let assignment = self
                .rotation
                .next(&pictures, screens, self.settings.rotation.mode)?;
            let ids: Vec<&String> = match &assignment {
                Assignment::PerScreen(picks) => picks.iter().map(|(_, id)| id).collect(),
                Assignment::Span(id) => vec![id],
            };
            let before = missing.len();
            for id in ids {
                if self.path_of(id).is_none() {
                    missing.insert(id.clone());
                }
            }
            if missing.len() == before {
                return Some(assignment);
            }
            if attempt == 0 {
                self.match_folder();
                self.scan_folders();
            }
        }
        None
    }

    /// Picks and applies the next wallpapers.
    fn rotate(&mut self) {
        self.next_rotation = Instant::now() + self.interval();
        self.position = None;
        let monitors = match self.desktop.monitors() {
            Ok(m) if !m.is_empty() => m,
            Ok(_) => return,
            Err(err) => {
                tracing::warn!("Cannot list the screens: {err}");
                return;
            }
        };
        let sizes: Vec<(String, u32, u32)> = monitors
            .iter()
            .map(|m| (m.id.clone(), m.width, m.height))
            .collect();
        if let Err(err) = self.library.remember_screens(&sizes) {
            tracing::warn!("Cannot remember the screens: {err}");
        }
        self.folder_ready();
        let screens: Vec<Screen> = monitors
            .iter()
            .map(|m| Screen {
                id: m.id.clone(),
                x: m.x,
                y: m.y,
                width: m.width,
                height: m.height,
            })
            .collect();
        let Some(assignment) = self.pick(&screens) else {
            tracing::info!("Nothing to show yet");
            self.publish();
            return;
        };

        let picks: Vec<(String, String)> = match &assignment {
            Assignment::PerScreen(picks) => picks.clone(),
            Assignment::Span(id) => screens.iter().map(|s| (s.id.clone(), id.clone())).collect(),
        };
        let first_image = picks.first().and_then(|(_, id)| self.path_of(id));

        // The Windows slideshow would put its own pictures back: turn it off once.
        if let (Ok(true), Some(image)) = (self.desktop.slideshow_on(), &first_image) {
            match self.desktop.stop_slideshow(image) {
                Ok(()) => tracing::info!("Turned the Windows slideshow off"),
                Err(err) => tracing::warn!("Cannot turn the Windows slideshow off: {err}"),
            }
        }

        let applied = match &assignment {
            Assignment::PerScreen(picks) => {
                let files: Vec<(String, PathBuf)> = picks
                    .iter()
                    .filter_map(|(screen, id)| Some((screen.clone(), self.path_of(id)?)))
                    .collect();
                self.apply(&files)
            }
            Assignment::Span(id) => match self.path_of(id) {
                Some(path) => {
                    let result = self.desktop.set_span(&path);
                    if result.is_ok() {
                        self.shown = Some(Shown::Span(path));
                    }
                    result
                }
                None => return,
            },
        };
        if let Err(err) = applied {
            tracing::warn!("Cannot set the wallpaper: {err}");
            return;
        }

        if let Err(err) = self.library.record_round(&picks) {
            tracing::warn!("Cannot record the history: {err}");
        }
        self.save_rotation();
        self.after_change(&picks);
    }

    /// Updates the tray and the palette to what is on screen now.
    fn after_change(&mut self, picks: &[(String, String)]) {
        let mut works: Vec<String> = Vec::new();
        for (_, id) in picks {
            if let Ok(Some(record)) = self.library.file(id)
                && !works.contains(&record.work)
            {
                works.push(record.work);
            }
        }
        self.shell
            .set_tooltip(&format!("Kabegami · {}", works.join(" · ")));
        let favourite = self
            .current_primary()
            .and_then(|id| self.library.file(&id).ok().flatten())
            .is_some_and(|r| r.favourite);
        self.shell.set_favourite(favourite);
        let ids: Vec<&str> = picks.iter().map(|(_, id)| id.as_str()).collect();
        tracing::info!("Wallpaper: {}", ids.join(", "));
        self.publish();
    }

    /// The picture on the main screen (the first one Windows lists).
    fn current_primary(&self) -> Option<String> {
        let picks = self.current_picks();
        let monitors = self.desktop.monitors().ok()?;
        monitors
            .iter()
            .find_map(|m| picks.iter().find(|(screen, _)| screen == &m.id))
            .or(picks.first())
            .map(|(_, id)| id.clone())
    }

    /// The picture on `screen`, or on the main screen.
    fn picture_on(&self, screen: Option<&str>) -> Option<(String, String)> {
        match screen {
            Some(screen) => self.current_picks().into_iter().find(|(s, _)| s == screen),
            None => {
                let id = self.current_primary()?;
                self.current_picks().into_iter().find(|(_, i)| *i == id)
            }
        }
    }

    fn toggle_favourite(&mut self, screen: Option<&str>) {
        let Some((_, id)) = self.picture_on(screen) else {
            return;
        };
        let Ok(Some(record)) = self.library.file(&id) else {
            return;
        };
        let favourite = !record.favourite;
        match self.library.set_favourite(&id, favourite) {
            Ok(_) => {
                tracing::info!("Favourite {id}: {favourite}");
                if self.current_primary().as_deref() == Some(id.as_str()) {
                    self.shell.set_favourite(favourite);
                }
                // The palette shows it; from the tray, a notification does.
                if screen.is_none() {
                    self.notify(t(if favourite {
                        "favourite_on"
                    } else {
                        "favourite_off"
                    }));
                }
                self.publish();
            }
            Err(err) => tracing::warn!("Cannot change the favourite: {err}"),
        }
    }

    fn on_system(&mut self, event: SystemEvent) {
        tracing::info!("System event: {event:?}");
        match event {
            SystemEvent::Locked => self.locked = true,
            SystemEvent::Unlocked => {
                self.locked = false;
                if self.settings.rotation.on_unlock && !self.settings.rotation.paused {
                    self.next_rotation = Instant::now() + UNLOCK_DELAY;
                }
            }
            SystemEvent::DisplaysChanged => {
                self.screens_changed = Some(Instant::now() + SCREENS_SETTLE)
            }
            SystemEvent::Resumed => self.next_fetch_check = Instant::now(),
            SystemEvent::SpaceChanged => self.show_again(),
        }
    }

    // -- downloads -----------------------------------------------------------------------------

    pub(super) fn meta_time(&self, key: &str) -> Option<DateTime<Utc>> {
        let text = self.library.meta(key).ok().flatten()?;
        DateTime::parse_from_rfc3339(&text)
            .ok()
            .map(|t| t.with_timezone(&Utc))
    }

    fn fetch_if_due(&mut self) {
        if self.settings.downloads.mode == DownloadMode::Manual || self.fetching.is_some() {
            return;
        }
        let installed = self.meta_time(INSTALLED_AT).unwrap_or_else(Utc::now);
        let due = schedule::next_fetch(installed, self.meta_time(LAST_FETCH_AT));
        if Utc::now() < due {
            tracing::debug!("Next download due {due}");
            return;
        }
        let conditions = self.desktop.conditions();
        if conditions.saving() {
            tracing::info!("Download postponed: {conditions:?}");
            return;
        }
        self.start_fetch(false);
    }

    fn start_fetch(&mut self, manual: bool) {
        if self.fetching.is_some() {
            if manual {
                self.notify(t("fetch_already"));
            }
            return;
        }
        // The folder's absence is told by `folder_ready`.
        if !self.folder_ready() {
            return;
        }
        let screen_sizes = self.library.screen_sizes().unwrap_or_default();
        let config = self.settings.engine.for_screens(&screen_sizes);
        let options = ClientOptions {
            atleast: config.defaults.atleast(),
            ratios: config.search_ratios(),
            ..ClientOptions::default()
        };
        let cancel = CancelFlag::new();
        self.fetching = Some(cancel.clone());
        self.progress = crate::palette::FetchView {
            running: true,
            works_total: config.works.len() as u32,
            ..Default::default()
        };
        self.publish();
        self.announce_fetch =
            manual || self.settings.downloads.mode == DownloadMode::AutomaticWithSummary;
        if manual {
            self.notify(t("fetch_started"));
        }
        let (db, images_dir, tx) = (
            self.paths.db.clone(),
            self.images_dir.clone(),
            self.tx.clone(),
        );
        self.match_folder();
        tracing::info!(
            "Download run started ({} works, ratios {:?})",
            config.works.len(),
            options.ratios
        );
        let spawned = std::thread::Builder::new()
            .name("kabegami-fetch".into())
            .spawn(move || {
                let result = (|| {
                    let mut library =
                        Library::open_unreconciled(&db, &images_dir).map_err(|e| e.to_string())?;
                    let mut client = WallhavenClient::new(options);
                    let events = tx.clone();
                    let reports = Fetcher::new(&config, &mut client, &mut library, cancel)
                        .on_event(move |event| {
                            let _ = events.send(Command::FetchProgress(event.clone()));
                        })
                        // Nobody is waiting for the automatic ones.
                        .light(!manual)
                        .run()
                        .map_err(|e| e.to_string());
                    tracing::info!("{} API calls", client.api_calls());
                    reports
                })();
                let _ = tx.send(Command::FetchDone(result));
            });
        if let Err(err) = spawned {
            tracing::error!("Cannot start the download: {err}");
            self.fetching = None;
        }
    }

    fn fetch_progress(&mut self, event: FetchEvent) {
        match event {
            FetchEvent::WorkStarted { work, .. } => self.progress.work = Some(work),
            FetchEvent::Downloaded { .. } => {
                self.progress.downloaded += 1;
                self.revision += 1;
            }
            FetchEvent::Refused { .. } => self.progress.refused += 1,
            FetchEvent::WorkFinished(_) => self.progress.works_done += 1,
        }
        self.publish();
    }

    fn fetch_done(&mut self, result: Result<Vec<WorkReport>, String>) {
        self.fetching = None;
        self.progress.running = false;
        self.progress.work = None;
        self.revision += 1;
        if self.progress.stopped {
            tracing::info!("Download run stopped");
            self.publish();
            return;
        }
        match result {
            Ok(reports) => {
                if let Err(err) = self.library.set_meta(LAST_FETCH_AT, &utc_now_iso()) {
                    tracing::warn!("Cannot record the download time: {err}");
                }
                let added: u32 = reports.iter().map(|r| r.downloaded).sum();
                let removed: u32 = reports.iter().map(|r| r.removed).sum();
                let refused: u32 = reports.iter().map(|r| r.rejected).sum();
                tracing::info!(
                    "Download run finished: +{added} new, -{removed} rotated out, {refused} refused"
                );
                for report in reports.iter().filter(|r| r.error.is_some()) {
                    tracing::warn!(
                        "{}: {}",
                        report.name,
                        report.error.as_deref().unwrap_or_default()
                    );
                }
                if self.announce_fetch {
                    self.notify(&if added > 0 {
                        new_wallpapers(added)
                    } else {
                        t("nothing_new").to_string()
                    });
                }
            }
            Err(err) => {
                tracing::error!("Download run failed: {err}");
                if self.announce_fetch {
                    self.notify(&format!("{} {err}", t("fetch_failed")));
                }
            }
        }
        self.publish();
    }
}

fn is_web_page(text: &str) -> bool {
    text.starts_with("https://") || text.starts_with("http://")
}
