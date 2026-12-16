//! Updates, from the project's GitHub releases. Kabegami looks once a day (unless the user turned
//! that off) and says when there is one; it only installs it when asked.
//!
//! The installer must be signed with the key whose public half is in `tauri.conf.json`.

use std::sync::Mutex;
use std::time::Duration;

use kabegami_core::settings::AppSettings;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::i18n::t;
use crate::paths::Paths;

/// The main window's event: an update was found.
const FOUND: &str = "kabegami:update";
/// Not right at startup, when the computer has enough to do.
const FIRST_CHECK: Duration = Duration::from_secs(60);
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// The update found, if any.
#[derive(Default)]
pub struct Found(Mutex<Option<Update>>);

#[derive(Debug, Clone, Serialize)]
pub struct UpdateView {
    pub version: String,
}

impl Found {
    fn view(&self) -> Option<UpdateView> {
        let found = self.0.lock().expect("update lock");
        found.as_ref().map(|u| UpdateView {
            version: u.version.clone(),
        })
    }
}

/// Looks for updates in the background, for as long as the app runs.
pub fn watch(app: &AppHandle) {
    if cfg!(debug_assertions) {
        return;
    }
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("kabegami-update".into())
        .spawn(move || {
            std::thread::sleep(FIRST_CHECK);
            loop {
                if wanted(&app) {
                    match tauri::async_runtime::block_on(check(&app)) {
                        Ok(Some(found)) => {
                            let body = format!("{} {}", t("update_found"), found.version);
                            crate::shell::notify(&app, &body);
                        }
                        Ok(None) => {}
                        Err(err) => tracing::info!("Cannot look for updates: {err}"),
                    }
                }
                std::thread::sleep(CHECK_EVERY);
            }
        });
    if let Err(err) = spawned {
        tracing::warn!("Cannot look for updates: {err}");
    }
}

fn wanted(app: &AppHandle) -> bool {
    AppSettings::load(&app.state::<Paths>().settings)
        .ok()
        .flatten()
        .is_none_or(|s| s.check_updates)
}

/// Looks for an update. Only answers with one that was not known yet.
async fn check(app: &AppHandle) -> Result<Option<UpdateView>, tauri_plugin_updater::Error> {
    let update = app.updater()?.check().await?;
    let found = app.state::<Found>();
    let known = found.view().map(|v| v.version);
    *found.0.lock().expect("update lock") = update;
    let view = found.view();
    if let Some(view) = &view {
        tracing::info!("Kabegami {} is available", view.version);
        let _ = app.emit_to(crate::MAIN, FOUND, view.clone());
    }
    Ok(view.filter(|v| Some(&v.version) != known.as_ref()))
}

/// The update already found, if any.
#[tauri::command]
pub fn update_status(found: State<'_, Found>) -> Option<UpdateView> {
    found.view()
}

/// Looks for an update now.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<UpdateView>, String> {
    check(&app).await.map_err(|e| {
        tracing::warn!("Cannot look for updates: {e}");
        e.to_string()
    })?;
    Ok(app.state::<Found>().view())
}

/// Downloads the update and starts its installer, which closes Kabegami and opens it again.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let update = app
        .state::<Found>()
        .0
        .lock()
        .expect("update lock")
        .clone()
        .ok_or("no update was found")?;
    tracing::info!("Installing Kabegami {}", update.version);
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| {
            tracing::error!("Cannot install the update: {e}");
            e.to_string()
        })?;
    app.restart();
}
