//! The main window's commands: the collection, adding a work, the settings and the first run.
//!
//! Reads go to the library through a connection of their own, beside the engine. Changes go to
//! the engine, which owns the state; the window then hears of them through the published view.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

use kabegami_core::fetch::CancelFlag;
use kabegami_core::library::BanRecord;
use kabegami_core::packs;
use kabegami_core::preview::{PREVIEW_SIZE, PreviewItem, preview};
use kabegami_core::settings::{AppSettings, Kind, SettingsError, Work, min_resolution};
use kabegami_core::tag_search::{self, TagHit};
use kabegami_core::wallhaven::{ClientOptions, WallhavenClient};
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::engine::Command;
use crate::palette::{EngineInbox, LibraryPaths};
use crate::paths::Paths;

/// A tag search is asked again after a week: new tags appear on Wallhaven.
const TAG_SEARCH_TTL: chrono::TimeDelta = chrono::TimeDelta::days(7);
/// History rounds per page.
const HISTORY_PAGE: u32 = 40;

fn text(err: impl std::fmt::Display) -> String {
    err.to_string()
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(text)?
}

fn send(inbox: &EngineInbox, command: Command) -> Result<(), String> {
    inbox.0.send(command).map_err(text)
}

/// The settings as last saved by the engine (it saves after every change).
fn saved_settings(paths: &Paths) -> AppSettings {
    AppSettings::load(&paths.settings)
        .ok()
        .flatten()
        .unwrap_or_default()
}

// -- the app --------------------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: &'static str,
    pub lang: &'static str,
    pub setup_pending: bool,
    pub images_dir: String,
    pub default_images_dir: String,
}

#[tauri::command]
pub fn app_info(paths: State<'_, Paths>, library: State<'_, LibraryPaths>) -> AppInfo {
    let settings = saved_settings(&paths);
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        lang: crate::i18n::lang(),
        setup_pending: settings.setup_pending,
        images_dir: library.images_dir().display().to_string(),
        default_images_dir: paths.default_images.display().to_string(),
    }
}

// -- the collection -------------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkEntry {
    pub name: String,
    /// `None` for one of the user's own folders, and for a work no longer followed whose
    /// wallpapers are still there.
    pub kind: Option<Kind>,
    /// One of the user's own folders.
    pub local: bool,
    pub tags: Vec<u32>,
    pub per_run: u32,
    pub cap: u32,
    pub wallpapers: u32,
    pub favourites: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionSummary {
    /// The works followed, in the user's order, then the ones no longer followed.
    pub works: Vec<WorkEntry>,
    pub wallpapers: u32,
    pub favourites: u32,
    pub banned: u32,
}

#[tauri::command]
pub async fn collection_summary(
    paths: State<'_, Paths>,
    library: State<'_, LibraryPaths>,
) -> Result<CollectionSummary, String> {
    let settings = saved_settings(&paths);
    let library = library.open()?;
    blocking(move || {
        let counts = library.work_counts().map_err(text)?;
        let count_of = |name: &str| counts.iter().find(|c| c.work == name);
        let mut works: Vec<WorkEntry> = settings
            .engine
            .works
            .iter()
            .map(|w| WorkEntry {
                name: w.name.clone(),
                kind: Some(w.kind),
                local: false,
                tags: w.tags.clone(),
                per_run: w.per_run,
                cap: w.cap,
                wallpapers: count_of(&w.name).map_or(0, |c| c.wallpapers),
                favourites: count_of(&w.name).map_or(0, |c| c.favourites),
            })
            .collect();
        for count in &counts {
            if !works.iter().any(|w| w.name == count.work) {
                works.push(WorkEntry {
                    name: count.work.clone(),
                    kind: None,
                    local: count.local,
                    tags: Vec::new(),
                    per_run: 0,
                    cap: 0,
                    wallpapers: count.wallpapers,
                    favourites: count.favourites,
                });
            }
        }
        Ok(CollectionSummary {
            wallpapers: counts.iter().map(|c| c.wallpapers).sum(),
            favourites: counts.iter().map(|c| c.favourites).sum(),
            banned: library.bans().map_err(text)?.len() as u32,
            works,
        })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PictureItem {
    pub id: String,
    pub work: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub favourite: bool,
    pub added_at: String,
    /// The file's name, for a picture of the user's own folders.
    pub file: Option<String>,
}

/// The wallpapers of a work, or every favourite; the newest first.
#[tauri::command]
pub async fn collection_pictures(
    work: Option<String>,
    favourites: bool,
    library: State<'_, LibraryPaths>,
) -> Result<Vec<PictureItem>, String> {
    let library = library.open()?;
    blocking(move || {
        let mut records = library.files().map_err(text)?;
        records
            .retain(|r| work.as_ref().is_none_or(|w| &r.work == w) && (!favourites || r.favourite));
        records.sort_by(|a, b| b.added_at.cmp(&a.added_at));
        Ok(records
            .into_iter()
            .map(|r| PictureItem {
                file: r.is_local().then(|| r.name().to_string()),
                id: r.id,
                work: r.work,
                width: r.size.map(|s| s.0),
                height: r.size.map(|s| s.1),
                favourite: r.favourite,
                added_at: r.added_at,
            })
            .collect())
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoundView {
    pub round: i64,
    pub shown_at: String,
    pub picks: Vec<PickView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickView {
    pub screen: String,
    pub id: String,
    /// `None` when the wallpaper is no longer in the collection.
    pub work: Option<String>,
}

#[tauri::command]
pub async fn collection_history(
    before: Option<i64>,
    library: State<'_, LibraryPaths>,
) -> Result<Vec<RoundView>, String> {
    let library = library.open()?;
    blocking(move || {
        let rounds = library.history(before, HISTORY_PAGE).map_err(text)?;
        let mut views = Vec::with_capacity(rounds.len());
        for round in rounds {
            let mut picks = Vec::with_capacity(round.picks.len());
            for (screen, id) in round.picks {
                let work = library.file(&id).map_err(text)?.map(|r| r.work);
                picks.push(PickView { screen, id, work });
            }
            views.push(RoundView {
                round: round.round,
                shown_at: round.shown_at,
                picks,
            });
        }
        Ok(views)
    })
    .await
}

#[tauri::command]
pub async fn collection_bans(library: State<'_, LibraryPaths>) -> Result<Vec<BanRecord>, String> {
    let library = library.open()?;
    blocking(move || library.bans().map_err(text)).await
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum CollectionAction {
    Favourite { id: String, on: bool },
    Ban { id: String, reason: Option<String> },
    Unban { id: String },
    Show { id: String },
    OpenPage { id: String },
    OpenFolder,
    RemoveWork { name: String, keep_files: bool },
    Pause,
    Next,
    Previous,
    UndoBan,
    DownloadNow,
    CancelDownload,
}

#[tauri::command]
pub fn collection_act(
    action: CollectionAction,
    app: AppHandle,
    inbox: State<'_, EngineInbox>,
    library: State<'_, LibraryPaths>,
) -> Result<(), String> {
    let command = match action {
        CollectionAction::Favourite { id, on } => Command::SetFavourite { id, on },
        CollectionAction::Ban { id, reason } => Command::BanPicture { id, why: reason },
        CollectionAction::Unban { id } => Command::Unban { id },
        CollectionAction::Show { id } => Command::ShowPicture { id },
        CollectionAction::OpenPage { id } => Command::OpenPage { id },
        CollectionAction::OpenFolder => {
            return app
                .opener()
                .open_path(library.images_dir().display().to_string(), None::<&str>)
                .map_err(text);
        }
        CollectionAction::RemoveWork { name, keep_files } => {
            Command::RemoveWork { name, keep_files }
        }
        CollectionAction::Pause => Command::TogglePause,
        CollectionAction::Next => Command::Navigate(1),
        CollectionAction::Previous => Command::Navigate(-1),
        CollectionAction::UndoBan => Command::UndoBan,
        CollectionAction::DownloadNow => Command::DownloadNow,
        CollectionAction::CancelDownload => Command::CancelDownload,
    };
    send(&inbox, command)
}

// -- adding a work --------------------------------------------------------------------------------

#[tauri::command]
pub async fn tag_search(
    query: String,
    library: State<'_, LibraryPaths>,
) -> Result<Vec<TagHit>, String> {
    let mut library = library.open()?;
    blocking(move || {
        if let Some(json) = library
            .cached_tag_search(&query, TAG_SEARCH_TTL)
            .map_err(text)?
            && let Ok(hits) = serde_json::from_str(&json)
        {
            return Ok(hits);
        }
        let mut client = WallhavenClient::new(ClientOptions::default());
        let hits = tag_search::find(&mut client, &query).map_err(text)?;
        if let Ok(json) = serde_json::to_string(&hits) {
            let _ = library.store_tag_search(&query, &json);
        }
        Ok(hits)
    })
    .await
}

/// The preview under way, stopped when another one starts.
#[derive(Default)]
pub struct PreviewRun(Mutex<Option<CancelFlag>>);

impl PreviewRun {
    fn replace(&self, next: Option<CancelFlag>) {
        let mut slot = self.0.lock().expect("preview lock");
        if let Some(previous) = slot.take() {
            previous.cancel();
        }
        *slot = next;
    }
}

#[derive(Clone, Serialize)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum PreviewEvent {
    Item(PreviewItem),
    Done { count: usize },
    Failed { message: String },
}

/// Streams what a download run would do with `work`'s first wallpapers.
#[tauri::command]
pub fn work_preview(
    work: Work,
    on_event: Channel<PreviewEvent>,
    run: State<'_, PreviewRun>,
    paths: State<'_, Paths>,
    library: State<'_, LibraryPaths>,
) -> Result<(), String> {
    let cancel = CancelFlag::new();
    run.replace(Some(cancel.clone()));
    let settings = saved_settings(&paths);
    let library = library.open()?;
    std::thread::Builder::new()
        .name("kabegami-preview".into())
        .spawn(move || {
            let sizes = library.screen_sizes().unwrap_or_default();
            let config = settings.engine.for_screens(&sizes);
            let mut client = WallhavenClient::new(ClientOptions {
                atleast: config.defaults.atleast(),
                ratios: config.search_ratios(),
                ..ClientOptions::default()
            });
            let channel = on_event.clone();
            let result = preview(
                &work,
                &config,
                &mut client,
                Some(&library),
                PREVIEW_SIZE,
                &cancel,
                &mut |item| {
                    let _ = channel.send(PreviewEvent::Item(item));
                },
            );
            if cancel.is_cancelled() {
                return;
            }
            let _ = on_event.send(match result {
                Ok(count) => PreviewEvent::Done { count },
                Err(err) => PreviewEvent::Failed {
                    message: err.to_string(),
                },
            });
        })
        .map_err(text)?;
    Ok(())
}

#[tauri::command]
pub fn work_preview_stop(run: State<'_, PreviewRun>) {
    run.replace(None);
}

// -- settings -------------------------------------------------------------------------------------

/// A problem with the settings, for the window to show under the right field.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    /// `emptyName`, `duplicateName`, `noTags`, `zero`, `capBelowPerRun`, `shortcutTaken`…
    pub code: &'static str,
    pub work: Option<String>,
    pub field: Option<String>,
    /// In English, for the logs and for codes the window does not know.
    pub message: String,
}

impl Problem {
    pub fn new(code: &'static str, message: impl std::fmt::Display) -> Self {
        Self {
            code,
            work: None,
            field: None,
            message: message.to_string(),
        }
    }
}

impl From<&SettingsError> for Problem {
    fn from(err: &SettingsError) -> Self {
        let (code, work, field) = match err {
            SettingsError::EmptyName => ("emptyName", None, None),
            SettingsError::DuplicateName(w) => ("duplicateName", Some(w.clone()), None),
            SettingsError::NoTags(w) => ("noTags", Some(w.clone()), None),
            SettingsError::DiscoveryWithTags(w) => ("discoveryWithTags", Some(w.clone()), None),
            SettingsError::SeveralDiscoveries => ("severalDiscoveries", None, None),
            SettingsError::Zero { work, field } => {
                ("zero", Some(work.clone()), Some((*field).to_string()))
            }
            SettingsError::CapBelowPerRun(w) => ("capBelowPerRun", Some(w.clone()), None),
            SettingsError::ZeroResolution => ("zeroResolution", None, None),
            SettingsError::NoRatio => ("noRatio", None, None),
            SettingsError::ZeroRatio => ("zeroRatio", None, None),
            SettingsError::ZeroInterval => ("zeroInterval", None, None),
        };
        Self {
            code,
            work,
            field,
            message: err.to_string(),
        }
    }
}

#[tauri::command]
pub fn settings_get(paths: State<'_, Paths>) -> AppSettings {
    saved_settings(&paths)
}

/// Changes some settings: `patch` holds only what changed (objects are merged, lists replaced).
/// Returns the settings as saved, or every problem found.
#[tauri::command]
pub async fn settings_update(
    patch: serde_json::Value,
    inbox: State<'_, EngineInbox>,
) -> Result<AppSettings, Vec<Problem>> {
    let (reply, answer) = mpsc::channel();
    inbox
        .0
        .send(Command::UpdateSettings { patch, reply })
        .map_err(|e| vec![Problem::new("engine", e)])?;
    tauri::async_runtime::spawn_blocking(move || {
        // The engine may be in the middle of a transition (under 2 s).
        answer
            .recv_timeout(Duration::from_secs(15))
            .map_err(|e| vec![Problem::new("engine", e)])?
    })
    .await
    .map_err(|e| vec![Problem::new("engine", e)])?
}

/// Windows' folder picker; `None` when cancelled.
#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> Result<Option<String>, String> {
    blocking(move || {
        Ok(app
            .dialog()
            .file()
            .blocking_pick_folder()
            .and_then(|f| f.into_path().ok())
            .map(|p| p.display().to_string()))
    })
    .await
}

// -- first run ------------------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackView {
    pub id: String,
    pub name: String,
    pub about: String,
    pub works: Vec<String>,
    /// Wallhaven ids of a few wallpapers it brings, checked against the strict filter.
    pub samples: Vec<String>,
}

#[tauri::command]
pub fn setup_packs() -> Vec<PackView> {
    let lang = crate::i18n::lang();
    packs::all()
        .into_iter()
        .map(|pack| PackView {
            name: pack.name.get(lang).to_string(),
            about: pack.about.get(lang).to_string(),
            works: pack
                .works
                .iter()
                .map(|w| w.name.get(lang).to_string())
                .collect(),
            samples: pack.samples.clone(),
            id: pack.id,
        })
        .collect()
}

/// Ends the first run: the chosen packs become the works, then the first download starts.
#[tauri::command]
pub async fn setup_finish(
    packs: Vec<String>,
    folder: Option<String>,
    start_with_system: bool,
    app: AppHandle,
    inbox: State<'_, EngineInbox>,
    paths: State<'_, Paths>,
) -> Result<AppSettings, Vec<Problem>> {
    let defaults = saved_settings(&paths).engine.defaults;
    let works = packs::works_of(&packs, crate::i18n::lang(), &defaults);
    let images_dir = folder
        .filter(|f| !f.trim().is_empty())
        .map(PathBuf::from)
        .filter(|f| *f != paths.default_images);
    let screens: Vec<(u32, u32)> = app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| (m.size().width, m.size().height))
        .collect();
    let (min_width, min_height) = min_resolution(&screens);
    let patch = serde_json::json!({
        "engine": {
            "works": works,
            "defaults": { "min_width": min_width, "min_height": min_height },
        },
        "images_dir": images_dir,
        "start_with_system": start_with_system,
        "setup_pending": false,
    });
    let saved = settings_update(patch, inbox.clone()).await?;
    let _ = inbox.0.send(Command::DownloadNow);
    Ok(saved)
}
