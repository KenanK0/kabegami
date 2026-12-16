//! What the engine asks of the app around it: the tray, the windows, notifications, the system.
//! Behind a trait, so the engine's tests run without a desktop.

use std::path::Path;

use kabegami_desktop::{DesktopError, autostart};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::GlobalShortcutExt;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

use crate::palette::{Hub, LibraryPaths, PaletteView};
use crate::tray::TrayHandles;

pub trait Shell: Send {
    /// What the palette and the window show from now on.
    fn publish(&self, view: PaletteView);
    fn notify(&self, body: &str);
    fn open_url(&self, url: &str);
    /// Opens a picture with the system's own viewer.
    fn open_file(&self, path: &Path);
    fn set_paused(&self, on: bool);
    /// Whether the main screen's wallpaper is a favourite.
    fn set_favourite(&self, on: bool);
    fn set_tooltip(&self, text: &str);
    /// Swaps the palette's global shortcut. The old one stays if the new one is refused.
    fn change_shortcut(&self, old: &str, new: &str) -> Result<(), String>;
    fn start_with_system(&self, on: bool);
    /// The language or the shortcut changed: the tray's texts are written again.
    fn relabel(&self, shortcut: &str);
    /// The palette's page takes its language from its address.
    fn reload_palette(&self);
    /// The windows read the wallpapers from this folder from now on.
    fn set_images_dir(&self, folder: &Path);
}

pub struct AppShell {
    pub app: AppHandle,
    pub tray: TrayHandles,
    pub hub: Hub,
}

/// Shows a notification, on any thread.
pub fn notify(app: &AppHandle, body: &str) {
    if let Err(err) = app
        .notification()
        .builder()
        .title("Kabegami")
        .body(body)
        .show()
    {
        tracing::warn!("Cannot show a notification: {err}");
    }
}

impl Shell for AppShell {
    fn publish(&self, view: PaletteView) {
        self.hub.publish(view);
    }

    fn notify(&self, body: &str) {
        notify(&self.app, body);
    }

    fn open_url(&self, url: &str) {
        if let Err(err) = self.app.opener().open_url(url, None::<&str>) {
            tracing::warn!("Cannot open the browser: {err}");
        }
    }

    fn open_file(&self, path: &Path) {
        let path = path.display().to_string();
        if let Err(err) = self.app.opener().open_path(&path, None::<&str>) {
            tracing::warn!("Cannot open {path}: {err}");
        }
    }

    fn set_paused(&self, on: bool) {
        self.tray.set_paused(on);
    }

    fn set_favourite(&self, on: bool) {
        self.tray.set_favourite(on);
    }

    fn set_tooltip(&self, text: &str) {
        self.tray.set_tooltip(text);
    }

    fn change_shortcut(&self, old: &str, new: &str) -> Result<(), String> {
        let shortcuts = self.app.global_shortcut();
        let _ = shortcuts.unregister(old);
        shortcuts.register(new).map_err(|err| {
            let _ = shortcuts.register(old);
            err.to_string()
        })
    }

    fn start_with_system(&self, on: bool) {
        let result = if on {
            this_exe().and_then(|exe| autostart::enable(NAME, &exe, HIDDEN))
        } else {
            autostart::disable(NAME)
        };
        log_autostart(result);
    }

    fn relabel(&self, shortcut: &str) {
        self.tray.relabel(shortcut);
    }

    fn reload_palette(&self) {
        crate::palette::reload_in_language(&self.app);
    }

    fn set_images_dir(&self, folder: &Path) {
        *self
            .app
            .state::<LibraryPaths>()
            .images_dir
            .lock()
            .expect("images dir lock") = folder.to_path_buf();
    }
}

/// The argument of a launch at sign-in: no window.
pub const HIDDEN: &str = "--hidden";
/// The entry's name, which the uninstaller removes (`windows/hooks.nsh`).
const NAME: &str = "Kabegami";

/// At launch: keeps the entry right, without undoing what the user chose in the Task Manager.
pub fn refresh_autostart(on: bool) {
    log_autostart(if on {
        this_exe().and_then(|exe| autostart::refresh(NAME, &exe, HIDDEN))
    } else {
        autostart::disable(NAME)
    });
}

fn this_exe() -> Result<std::path::PathBuf, DesktopError> {
    std::env::current_exe().map_err(|err| DesktopError::Os(err.to_string()))
}

fn log_autostart(result: Result<(), DesktopError>) {
    if let Err(err) = result {
        tracing::warn!("Cannot change the start with the system: {err}");
    }
}
