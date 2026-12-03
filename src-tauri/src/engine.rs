//! The app's heart, on its own thread: it changes the wallpaper on time, on unlock and when
//! screens change, starts downloads when they are due, and runs the tray's commands.
//!
//! Everything arrives as a [`Command`] on one channel, so the state needs no lock. Downloads run
//! on another thread with their own database connection, and report back with
//! [`Command::FetchDone`].

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use kabegami_core::fetch::{CancelFlag, Fetcher, WorkReport};
use kabegami_core::library::{Library, utc_now_iso};
use kabegami_core::rotation::{Assignment, Picture, Rotation, RotationState, Screen};
use kabegami_core::schedule;
use kabegami_core::settings::{AppSettings, DownloadMode};
use kabegami_core::wallhaven::{ClientOptions, WallhavenApi, WallhavenClient};
use kabegami_desktop::{Desktop, DesktopError, SystemEvent};
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

use crate::first_run::{INSTALLED_AT, LAST_FETCH_AT, images_dir};
use crate::i18n::{new_wallpapers, t};
use crate::paths::Paths;
use crate::tray::TrayHandles;

const ROTATION_STATE: &str = "rotation_state";
/// Screens send several "changed" messages in a row; react once they settle.
const SCREENS_SETTLE: Duration = Duration::from_secs(3);
/// How often to look whether a download is due.
const FETCH_CHECK: Duration = Duration::from_secs(15 * 60);
/// How long Kabegami's transition between two wallpapers lasts.
const TRANSITION: Duration = Duration::from_millis(1600);
/// After unlocking, wait for the lock screen to fade away, so the transition is seen.
const UNLOCK_DELAY: Duration = Duration::from_secs(1);

#[derive(Debug)]
pub enum Command {
    Next,
    Previous,
    ToggleFavourite,
    Ban,
    Info,
    TogglePause,
    DownloadNow,
    System(SystemEvent),
    FetchDone(Result<Vec<WorkReport>, String>),
}

pub struct Engine {
    app: AppHandle,
    tray: TrayHandles,
    paths: Paths,
    settings: AppSettings,
    images_dir: PathBuf,
    desktop: Box<dyn Desktop>,
    library: Library,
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
}

impl Engine {
    pub fn new(
        app: AppHandle,
        tray: TrayHandles,
        paths: Paths,
        settings: AppSettings,
        tx: Sender<Command>,
    ) -> Result<Self, String> {
        let images_dir = images_dir(&settings, &paths);
        std::fs::create_dir_all(&images_dir)
            .map_err(|e| format!("{}: {e}", images_dir.display()))?;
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
            app,
            tray,
            paths,
            images_dir,
            desktop: kabegami_desktop::platform(),
            library,
            rotation: Rotation::new(state),
            tx,
            position: None,
            next_rotation: now, // a fresh wallpaper at startup
            screens_changed: None,
            locked: false,
            next_fetch_check: now, // catch up at startup
            fetching: None,
            announce_fetch: false,
            settings,
        })
    }

    pub fn run(mut self, rx: Receiver<Command>) {
        self.tray.set_paused(self.settings.rotation.paused);
        loop {
            let now = Instant::now();
            let mut wake = self.next_fetch_check;
            if !self.settings.rotation.paused && !self.locked {
                wake = wake.min(self.next_rotation);
            }
            if let Some(at) = self.screens_changed {
                wake = wake.min(at);
            }
            match rx.recv_timeout(wake.saturating_duration_since(now)) {
                Ok(command) => self.handle(command),
                Err(RecvTimeoutError::Timeout) => self.tick(),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    fn tick(&mut self) {
        let now = Instant::now();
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
    }

    fn handle(&mut self, command: Command) {
        tracing::debug!("{command:?}");
        match command {
            Command::Next => self.next(),
            Command::Previous => self.previous(),
            Command::ToggleFavourite => self.toggle_favourite(),
            Command::Ban => self.ban(),
            Command::Info => {
                if let Some(id) = self.current_primary() {
                    let url = format!("https://wallhaven.cc/w/{id}");
                    if let Err(err) = self.app.opener().open_url(url, None::<&str>) {
                        tracing::warn!("Cannot open the browser: {err}");
                    }
                }
            }
            Command::TogglePause => {
                self.settings.rotation.paused = !self.settings.rotation.paused;
                self.tray.set_paused(self.settings.rotation.paused);
                self.save_settings();
                self.next_rotation = Instant::now() + self.interval();
            }
            Command::DownloadNow => self.start_fetch(true),
            Command::System(event) => self.on_system(event),
            Command::FetchDone(result) => self.fetch_done(result),
        }
    }

    /// Changes the wallpapers, with the transition if it is on.
    fn apply(&self, pictures: &[(String, PathBuf)]) -> Result<(), DesktopError> {
        if self.settings.rotation.transition {
            self.desktop
                .set_wallpapers_with_transition(pictures, TRANSITION)
        } else {
            self.desktop.set_wallpapers(pictures)
        }
    }

    /// Whether every screen plugged in now got a picture in the round on screen.
    fn every_screen_covered(&self) -> bool {
        let round = match self.position {
            Some(round) => round,
            None => match self.library.last_round() {
                Ok(Some(last)) => last,
                _ => return false,
            },
        };
        match (self.desktop.monitors(), self.library.round(round)) {
            (Ok(monitors), Ok(picks)) => monitors
                .iter()
                .all(|m| picks.iter().any(|(screen, _)| screen == &m.id)),
            _ => false,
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
        if let Err(err) = self
            .app
            .notification()
            .builder()
            .title("Kabegami")
            .body(body)
            .show()
        {
            tracing::warn!("Cannot show a notification: {err}");
        }
    }

    // -- rotation ------------------------------------------------------------------------------

    fn next(&mut self) {
        // After Previous, Next walks forward through the history first.
        if let (Some(position), Ok(Some(last))) = (self.position, self.library.last_round())
            && position < last
            && self.show_round(position + 1)
        {
            self.position = (position + 1 < last).then_some(position + 1);
            return;
        }
        self.rotate();
    }

    fn previous(&mut self) {
        let Ok(Some(last)) = self.library.last_round() else {
            return;
        };
        let mut round = self.position.unwrap_or(last) - 1;
        // Skip rounds whose files were deleted since (banned, rotated out).
        while round >= 1 {
            if self.show_round(round) {
                self.position = Some(round);
                return;
            }
            round -= 1;
        }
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
        let records = match self.library.files() {
            Ok(records) => records,
            Err(err) => {
                tracing::error!("Cannot read the library: {err}");
                return;
            }
        };
        let pictures: Vec<Picture> = records
            .iter()
            .map(|r| Picture {
                id: r.id.clone(),
                work: r.work.clone(),
                size: r.size,
                favourite: r.favourite,
            })
            .collect();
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
        let Some(assignment) = self
            .rotation
            .next(&pictures, &screens, self.settings.rotation.mode)
        else {
            tracing::info!("Nothing to show yet");
            return;
        };

        let filename_of = |id: &str| {
            records
                .iter()
                .find(|r| r.id == id)
                .map(|r| self.images_dir.join(&r.filename))
        };
        let picks: Vec<(String, String)> = match &assignment {
            Assignment::PerScreen(picks) => picks.clone(),
            Assignment::Span(id) => screens.iter().map(|s| (s.id.clone(), id.clone())).collect(),
        };
        let first_image = picks.first().and_then(|(_, id)| filename_of(id));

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
                    .filter_map(|(screen, id)| Some((screen.clone(), filename_of(id)?)))
                    .collect();
                self.apply(&files)
            }
            Assignment::Span(id) => match filename_of(id) {
                Some(path) => self.desktop.set_span(&path),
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
        match serde_json::to_string(self.rotation.state()) {
            Ok(json) => {
                if let Err(err) = self.library.set_meta(ROTATION_STATE, &json) {
                    tracing::warn!("Cannot save the rotation: {err}");
                }
            }
            Err(err) => tracing::warn!("Cannot save the rotation: {err}"),
        }
        self.after_change(&picks);
    }

    /// Updates the tray to what is on screen now.
    fn after_change(&mut self, picks: &[(String, String)]) {
        let mut works: Vec<String> = Vec::new();
        for (_, id) in picks {
            if let Ok(Some(record)) = self.library.file(id)
                && !works.contains(&record.work)
            {
                works.push(record.work);
            }
        }
        self.tray
            .set_tooltip(&format!("Kabegami · {}", works.join(" · ")));
        let favourite = self
            .current_primary()
            .and_then(|id| self.library.file(&id).ok().flatten())
            .is_some_and(|r| r.favourite);
        self.tray.set_favourite(favourite);
        let ids: Vec<&str> = picks.iter().map(|(_, id)| id.as_str()).collect();
        tracing::info!("Wallpaper: {}", ids.join(", "));
    }

    /// The picture on the main screen (the first one Windows lists).
    fn current_primary(&self) -> Option<String> {
        let round = match self.position {
            Some(round) => round,
            None => self.library.last_round().ok().flatten()?,
        };
        let picks = self.library.round(round).ok()?;
        let monitors = self.desktop.monitors().ok()?;
        monitors
            .iter()
            .find_map(|m| picks.iter().find(|(screen, _)| screen == &m.id))
            .or(picks.first())
            .map(|(_, id)| id.clone())
    }

    fn toggle_favourite(&mut self) {
        let Some(id) = self.current_primary() else {
            return;
        };
        let Ok(Some(record)) = self.library.file(&id) else {
            return;
        };
        let favourite = !record.favourite;
        match self.library.set_favourite(&id, favourite) {
            Ok(_) => {
                self.tray.set_favourite(favourite);
                self.notify(t(if favourite {
                    "favourite_on"
                } else {
                    "favourite_off"
                }));
            }
            Err(err) => tracing::warn!("Cannot change the favourite: {err}"),
        }
    }

    fn ban(&mut self) {
        let Some(id) = self.current_primary() else {
            return;
        };
        match self.library.ban(&id) {
            Ok(filename) => {
                tracing::info!("Banned {id} ({})", filename.unwrap_or_default());
                self.notify(t("banned"));
                self.rotate();
            }
            Err(err) => tracing::warn!("Cannot ban {id}: {err}"),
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
        }
    }

    // -- downloads -----------------------------------------------------------------------------

    fn meta_time(&self, key: &str) -> Option<DateTime<Utc>> {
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
        let screen_sizes = self.library.screen_sizes().unwrap_or_default();
        let config = self.settings.engine.for_screens(&screen_sizes);
        let options = ClientOptions {
            atleast: config.defaults.atleast(),
            ratios: config.search_ratios(),
            ..ClientOptions::default()
        };
        let cancel = CancelFlag::new();
        self.fetching = Some(cancel.clone());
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
        tracing::info!(
            "Download run started ({} works, ratios {:?})",
            config.works.len(),
            options.ratios
        );
        let spawned = std::thread::Builder::new()
            .name("kabegami-fetch".into())
            .spawn(move || {
                let result = (|| {
                    let mut library = Library::open(&db, &images_dir, &config.work_names())
                        .map_err(|e| e.to_string())?;
                    let mut client = WallhavenClient::new(options);
                    let reports = Fetcher::new(&config, &mut client, &mut library, cancel)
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

    fn fetch_done(&mut self, result: Result<Vec<WorkReport>, String>) {
        self.fetching = None;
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
    }
}
