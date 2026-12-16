//! The palette: a small window opened with a global shortcut, to act on the wallpaper without
//! leaving what you are doing.
//!
//! It is created hidden at startup, so it shows at once. Each time, it opens at the bottom of the
//! screen under the mouse and acts on that screen's wallpaper. It hides when it loses the focus.
//!
//! The engine publishes what the palette shows ([`PaletteView`]) after every change; the palette
//! reads it without waiting for the engine, which may be busy with a transition.
//!
//! Hidden, the palette's page is suspended and asked to use little memory, and gets no updates:
//! it reads the latest view when it opens.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use kabegami_core::library::Library;
use kabegami_core::thumbs::Swatch;
use kabegami_core::wallhaven::{ClientOptions, WallhavenApi, WallhavenClient, WallpaperInfo};
use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

use crate::engine::Command;

pub const LABEL: &str = "palette";
/// Gap between the palette and the bottom of the screen's work area, in logical pixels. The window
/// also holds the shadow, 52 pixels below the card.
const BOTTOM_GAP: f64 = 8.0;

/// Everything the palette shows, as the engine last published it.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaletteView {
    /// Left to right.
    pub screens: Vec<ScreenView>,
    /// A wallpaper change is under way.
    pub busy: bool,
    pub paused: bool,
    pub pending_ban: Option<PendingBanView>,
    pub suggestion: Option<SuggestionView>,
    /// The collection has no wallpaper at all yet.
    pub empty: bool,
    pub shortcut: String,
    /// Unix time in milliseconds of the next automatic change; `None` while paused or locked.
    pub next_change_at: Option<u64>,
    pub interval_minutes: u32,
    pub fetch: FetchView,
    /// Goes up whenever the collection changes, so the window knows to read it again.
    pub revision: u64,
}

/// Downloads: the one running, the last one of this session, the next one.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchView {
    pub running: bool,
    /// The work being searched.
    pub work: Option<String>,
    pub works_done: u32,
    pub works_total: u32,
    pub downloaded: u32,
    pub refused: u32,
    /// The run of this session (running or ended) was stopped by the user.
    pub stopped: bool,
    /// RFC 3339.
    pub last_at: Option<String>,
    /// RFC 3339; `None` when downloads are manual only.
    pub next_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenView {
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub picture: Option<PictureView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PictureView {
    pub id: String,
    pub work: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub favourite: bool,
    /// A `data:` URL of the thumbnail.
    pub thumb: Option<String>,
    pub swatch: Option<Swatch>,
    pub added_at: String,
    /// The file's name, for a picture of the user's own folders.
    pub file: Option<String>,
    /// Who put it on Wallhaven, if known.
    pub uploader: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingBanView {
    pub id: String,
    pub work: String,
    pub screen: String,
    pub thumb: Option<String>,
    /// Unix time in milliseconds when the ban becomes final.
    pub ends_at: u64,
    pub seconds: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionView {
    pub tag_id: u32,
    pub name: String,
    pub bans: u32,
}

/// Sent when the palette opens: the screen it acts on, and what to show.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Opening {
    here: Option<String>,
    view: PaletteView,
}

/// The palette's details about one wallpaper (the "I" card).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InfoView {
    pub id: String,
    pub work: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub format: String,
    pub added_at: String,
    pub favourite: bool,
    /// `None` when they could not be fetched (offline).
    pub tags: Option<Vec<String>>,
    pub uploader: Option<String>,
    /// Where its uploader says it comes from: an address, or a few words.
    pub source: Option<String>,
}

/// What the palette asks the engine to do.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum PaletteAction {
    Next,
    Previous,
    Favourite { screen: String },
    Ban { screen: String, reason: String },
    Undo,
    OpenPage { id: String },
    OpenSource { id: String },
    BlockTag { tag_id: u32, name: String },
    DismissSuggestion { tag_id: u32 },
    DownloadNow,
}

/// The last published view, shared between the engine (which writes it) and the palette's
/// commands (which read it).
#[derive(Clone)]
pub struct Hub {
    app: AppHandle,
    view: Arc<Mutex<PaletteView>>,
    /// The scale factor and work area of the screen the palette is on.
    place: Arc<Mutex<Option<Place>>>,
    /// The card's size in logical pixels, as the page last measured it.
    size: Arc<Mutex<(f64, f64)>>,
    /// The palette is on screen, so it gets the updates.
    open: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Copy)]
struct Place {
    scale: f64,
    area_x: i32,
    area_y: i32,
    area_width: u32,
    area_height: u32,
}

impl Hub {
    pub fn new(app: AppHandle) -> Self {
        Self {
            app,
            view: Arc::default(),
            place: Arc::default(),
            size: Arc::new(Mutex::new((620.0, 248.0))),
            open: Arc::default(),
        }
    }

    pub fn publish(&self, view: PaletteView) {
        *self.view.lock().expect("palette view lock") = view.clone();
        if self.app.get_webview_window(crate::MAIN).is_some() {
            let _ = self.app.emit_to(crate::MAIN, "kabegami:view", view.clone());
        }
        if self.open.load(Ordering::Relaxed) {
            let _ = self.app.emit_to(LABEL, "palette:view", view);
        }
    }

    pub fn view(&self) -> PaletteView {
        self.view.lock().expect("palette view lock").clone()
    }
}

/// The engine's inbox, for the palette's commands.
pub struct EngineInbox(pub Sender<Command>);

/// Where the windows' commands find the library. The wallpaper folder can change (first run).
pub struct LibraryPaths {
    pub db: PathBuf,
    pub thumbs: PathBuf,
    pub images_dir: Mutex<PathBuf>,
}

impl LibraryPaths {
    pub fn images_dir(&self) -> PathBuf {
        self.images_dir.lock().expect("images dir lock").clone()
    }

    /// A connection of its own, for a command run beside the engine.
    pub fn open(&self) -> Result<Library, String> {
        Library::open_unreconciled(&self.db, &self.images_dir()).map_err(|e| e.to_string())
    }
}

/// Creates the palette window, hidden.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let page = format!("palette.html?lang={}", crate::i18n::lang());
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(page.into()))
        .title("Kabegami")
        .inner_size(600.0, 180.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .visible(false)
        .focused(false)
        // On a Mac, a window otherwise belongs to one virtual desktop.
        .visible_on_all_workspaces(cfg!(target_os = "macos"))
        .build()?;
    let palette = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::Focused(focused) = event {
            tracing::debug!("Palette focused: {focused}");
            if !focused {
                hide(&palette);
            }
        }
    });
    // The page loads now, then rests until it is first opened (see `palette_ready`).
    Ok(())
}

/// Loads the palette's page again in the app's language. The page wakes up to load, then rests
/// again once ready (`palette_ready`).
pub fn reload_in_language(app: &AppHandle) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    let mut url = match window.url() {
        Ok(url) => url,
        Err(err) => {
            tracing::warn!("Cannot read the palette's address: {err}");
            return;
        }
    };
    url.set_query(Some(&format!("lang={}", crate::i18n::lang())));
    rest(&window, false);
    if let Err(err) = window.navigate(url) {
        tracing::warn!("Cannot load the palette again: {err}");
    }
}

/// Hides the palette, and lets its page rest.
pub fn hide(window: &WebviewWindow) {
    if !window.is_visible().unwrap_or(false) {
        return;
    }
    tracing::debug!("Palette hidden");
    let _ = window.hide();
    #[cfg(target_os = "macos")]
    if window.get_webview_window(crate::MAIN).is_none() {
        // Gives the keyboard back to the app the user was in.
        let _ = window.app_handle().hide();
    }
    window.state::<Hub>().open.store(false, Ordering::Relaxed);
    rest(window, true);
}

/// A hidden page is suspended (no script runs) and told to keep its memory low; it wakes up
/// before it shows. Only WebView2 offers this.
#[cfg(windows)]
fn rest(window: &WebviewWindow, resting: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        ICoreWebView2_3, ICoreWebView2_19,
    };
    use webview2_com::TrySuspendCompletedHandler;
    use windows::core::Interface;

    let result = window.with_webview(move |webview| {
        let controller = webview.controller();
        // SAFETY: plain COM calls on the webview's own thread (with_webview runs there).
        unsafe {
            let Ok(core) = controller.CoreWebView2() else {
                return;
            };
            if let Ok(core) = core.cast::<ICoreWebView2_19>() {
                let level = if resting {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                };
                let _ = core.SetMemoryUsageTargetLevel(level);
            }
            let Ok(core) = core.cast::<ICoreWebView2_3>() else {
                return;
            };
            if resting {
                // Suspending needs the webview marked invisible.
                let _ = controller.SetIsVisible(false);
                let done = TrySuspendCompletedHandler::create(Box::new(|result, suspended| {
                    tracing::debug!("Palette page suspended: {suspended} ({result:?})");
                    Ok(())
                }));
                let _ = core.TrySuspend(&done);
            } else {
                let resumed = core.Resume();
                tracing::debug!("Palette page resumed: {resumed:?}");
                let _ = controller.SetIsVisible(true);
            }
        }
    });
    if let Err(err) = result {
        tracing::debug!("Cannot reach the palette's webview: {err}");
    }
}

#[cfg(not(windows))]
fn rest(_window: &WebviewWindow, _resting: bool) {}

/// Opens the palette on the screen under the mouse, or closes it if it is open.
pub fn toggle(app: &AppHandle) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        hide(&window);
        return;
    }
    let hub = app.state::<Hub>();
    let cursor = app.cursor_position().ok();
    let primary = app.primary_monitor().ok().flatten();
    // A Mac places the mouse and the screens in points. Tauri multiplies the mouse's by the main
    // screen's scale, and looks for a screen in points.
    let to_points = match &primary {
        Some(primary) if cfg!(target_os = "macos") => primary.scale_factor(),
        _ => 1.0,
    };
    let monitor = cursor
        .and_then(|c| {
            app.monitor_from_point(c.x / to_points, c.y / to_points)
                .ok()
                .flatten()
        })
        .or(primary);
    if let Some(monitor) = &monitor {
        let area = monitor.work_area();
        *hub.place.lock().expect("palette place lock") = Some(Place {
            scale: monitor.scale_factor(),
            area_x: area.position.x,
            area_y: area.position.y,
            area_width: area.size.width,
            area_height: area.size.height,
        });
    }
    // The wallpaper screen under the mouse: the palette acts on its wallpaper.
    let view = hub.view();
    let here = if cfg!(target_os = "macos") {
        // Each screen's place is in its own scale there: only the corners can be compared.
        monitor.and_then(|m| {
            let corner = *m.position();
            view.screens
                .iter()
                .find(|s| (s.x, s.y) == (corner.x, corner.y))
        })
    } else {
        cursor.and_then(|c| {
            view.screens.iter().find(|s| {
                let (x, y) = (c.x as i32, c.y as i32);
                x >= s.x && x < s.x + s.width as i32 && y >= s.y && y < s.y + s.height as i32
            })
        })
    }
    .or(view.screens.first())
    .map(|s| s.id.clone());

    #[cfg(target_os = "macos")]
    let _ = app.show(); // see `hide`
    rest(&window, false);
    hub.open.store(true, Ordering::Relaxed);
    place(&hub, &window);
    let _ = window.show();
    let _ = window.set_focus();
    tracing::debug!("Palette opening on {here:?}");
    let _ = app.emit_to(LABEL, "palette:open", Opening { here, view });
}

/// Sizes the window to the card and puts it at the bottom centre of its screen's work area.
fn place(hub: &Hub, window: &WebviewWindow) {
    let Some(place) = *hub.place.lock().expect("palette place lock") else {
        return;
    };
    let (width, height) = *hub.size.lock().expect("palette size lock");
    let size = PhysicalSize::new(
        (width * place.scale).round().max(1.0) as u32,
        (height * place.scale).round().max(1.0) as u32,
    );
    let x = place.area_x + (place.area_width as i32 - size.width as i32) / 2;
    let y = place.area_y + place.area_height as i32
        - size.height as i32
        - (BOTTOM_GAP * place.scale).round() as i32;
    let position = PhysicalPosition::new(x, y);
    // A Mac counts in points: the scale to divide by is this screen's, not the window's last one.
    #[cfg(target_os = "macos")]
    let (position, size) = (
        position.to_logical::<f64>(place.scale),
        size.to_logical::<f64>(place.scale),
    );
    // Moving to a screen of another scale makes Windows resize the window on the way: set the
    // position, then the size and the position again, on the right screen this time.
    let _ = window.set_position(position);
    let _ = window.set_size(size);
    let _ = window.set_position(position);
}

// -- commands, called by the palette's page ---------------------------------------------------

#[tauri::command]
pub fn palette_view(hub: State<'_, Hub>) -> PaletteView {
    hub.view()
}

#[tauri::command]
pub fn palette_act(action: PaletteAction, inbox: State<'_, EngineInbox>) -> Result<(), String> {
    let command = match action {
        PaletteAction::Next => Command::Navigate(1),
        PaletteAction::Previous => Command::Navigate(-1),
        PaletteAction::Favourite { screen } => Command::ToggleFavourite {
            screen: Some(screen),
        },
        PaletteAction::Ban { screen, reason } => Command::Ban {
            screen: Some(screen),
            why: Some(reason),
            undoable: true,
        },
        PaletteAction::Undo => Command::UndoBan,
        PaletteAction::OpenPage { id } => Command::OpenPage { id },
        PaletteAction::OpenSource { id } => Command::OpenSource { id },
        PaletteAction::BlockTag { tag_id, name } => Command::BlockTag { tag_id, name },
        PaletteAction::DismissSuggestion { tag_id } => Command::DismissSuggestion { tag_id },
        PaletteAction::DownloadNow => Command::DownloadNow,
    };
    inbox.0.send(command).map_err(|e| e.to_string())
}

/// The info card. The tags and the credits come from the library, or from Wallhaven the first time
/// (and are kept).
#[tauri::command]
pub async fn palette_info(id: String, paths: State<'_, LibraryPaths>) -> Result<InfoView, String> {
    let (db, images_dir) = (paths.db.clone(), paths.images_dir());
    tauri::async_runtime::spawn_blocking(move || info(&db, &images_dir, &id))
        .await
        .map_err(|e| e.to_string())?
}

fn info(db: &std::path::Path, images_dir: &std::path::Path, id: &str) -> Result<InfoView, String> {
    let mut library = Library::open_unreconciled(db, images_dir).map_err(|e| e.to_string())?;
    let record = library
        .file(id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("{id} is not in the collection"))?;
    let mut tags = library.tags_of(id).map_err(|e| e.to_string())?;
    let mut credits = library.credits(id).map_err(|e| e.to_string())?;
    if !record.is_local()
        && (tags.is_none() || credits.is_none())
        && let Some(details) = fetch_details(id, 0)
    {
        let _ = library.set_tags(id, &details.tag_names, &details.tag_ids);
        let _ = library.set_credits(id, &details.credits);
        tags = library.tags_of(id).ok().flatten();
        credits = Some(details.credits);
    }
    let credits = credits.unwrap_or_default();
    let format = record
        .filename
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_uppercase().replace("JPG", "JPEG"))
        .unwrap_or_default();
    Ok(InfoView {
        id: record.id.clone(),
        work: record.work,
        width: record.size.map(|s| s.0),
        height: record.size.map(|s| s.1),
        format,
        added_at: record.added_at,
        favourite: record.favourite,
        tags,
        uploader: credits.uploader,
        source: credits.source,
    })
}

/// A wallpaper's details from Wallhaven, with `retries` after the first try (none when someone is
/// waiting for them).
pub fn fetch_details(id: &str, retries: u32) -> Option<WallpaperInfo> {
    let mut client = WallhavenClient::new(ClientOptions {
        max_retries: retries,
        ..ClientOptions::default()
    });
    client.wallpaper(id).unwrap_or_else(|err| {
        tracing::warn!("Cannot fetch the details of {id}: {err}");
        None
    })
}

pub fn wallhaven_url(id: &str) -> String {
    format!("https://wallhaven.cc/w/{id}")
}

/// The page has loaded and listens: unless it is already open, it can rest.
#[tauri::command]
pub fn palette_ready(window: WebviewWindow, hub: State<'_, Hub>) {
    tracing::debug!("Palette page ready");
    if !hub.open.load(Ordering::Relaxed) {
        rest(&window, true);
    }
}

#[tauri::command]
pub fn palette_hide(window: WebviewWindow) {
    hide(&window);
}

/// The page tells its size (logical pixels) whenever its content changes; the window follows,
/// staying anchored to the bottom of the screen.
#[tauri::command]
pub fn palette_fit(window: WebviewWindow, hub: State<'_, Hub>, width: f64, height: f64) {
    *hub.size.lock().expect("palette size lock") = (width, height);
    place(&hub, &window);
}
