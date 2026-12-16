//! What the window does to the collection and the settings. The window reads the library with
//! its own connection; every change goes through here, so the engine's state stays right.

use std::path::Path;
use std::time::Instant;

use kabegami_core::library::Library;
use kabegami_core::local::inside;
use kabegami_core::settings::AppSettings;

use super::Engine;
use super::bans::with_pick;
use crate::first_run::images_dir;
use crate::window::Problem;

/// Puts `patch` into `value`: objects are merged key by key, anything else replaced.
fn merge(value: &mut serde_json::Value, patch: serde_json::Value) {
    match (value, patch) {
        (serde_json::Value::Object(target), serde_json::Value::Object(patch)) => {
            for (key, patch) in patch {
                match target.get_mut(&key) {
                    Some(slot) => merge(slot, patch),
                    None => {
                        target.insert(key, patch);
                    }
                }
            }
        }
        (slot, patch) => *slot = patch,
    }
}

impl Engine {
    pub(super) fn changed(&mut self) {
        self.revision += 1;
        self.publish();
    }

    pub(super) fn set_favourite(&mut self, id: &str, on: bool) {
        match self.library.set_favourite(id, on) {
            Ok(_) => {
                tracing::info!("Favourite {id}: {on}");
                if self.current_primary().as_deref() == Some(id) {
                    self.shell.set_favourite(on);
                }
                self.changed();
            }
            Err(err) => tracing::warn!("Cannot change the favourite: {err}"),
        }
    }

    pub(super) fn ban_picture(&mut self, id: &str, why: Option<String>) {
        if let Some((screen, _)) = self.current_picks().into_iter().find(|(_, i)| i == id) {
            self.ban(Some(&screen), why, true);
        } else {
            self.commit_ban();
            self.ban_now(id, why.as_deref());
        }
        self.changed();
    }

    pub(super) fn unban(&mut self, id: &str) {
        match self.library.unban(id) {
            Ok(true) => {
                tracing::info!("Ban of {id} lifted");
                self.update_suggestion();
                self.changed();
            }
            Ok(false) => {}
            Err(err) => tracing::warn!("Cannot lift the ban of {id}: {err}"),
        }
    }

    pub(super) fn show_picture(&mut self, id: &str) {
        let Some(path) = self.path_of(id) else {
            return;
        };
        let screen = match self.picture_on(None) {
            Some((screen, _)) => screen,
            None => match self
                .desktop
                .monitors()
                .ok()
                .and_then(|m| m.into_iter().next())
            {
                Some(monitor) => monitor.id,
                None => return,
            },
        };
        if let Err(err) = self.apply(&[(screen.clone(), path)]) {
            tracing::warn!("Cannot show {id}: {err}");
            self.publish();
            return;
        }
        self.next_rotation = Instant::now() + self.interval();
        let picks = with_pick(self.current_picks(), &screen, id);
        self.record(&picks);
    }

    /// Merges `patch` into the settings, checks them, then applies what changed: the shortcut
    /// (refused if another app holds it), the start with the system, the language, the rest.
    pub(super) fn update_settings(
        &mut self,
        patch: serde_json::Value,
    ) -> Result<AppSettings, Vec<Problem>> {
        let mut value =
            serde_json::to_value(&self.settings).map_err(|e| vec![Problem::new("invalid", e)])?;
        merge(&mut value, patch);
        let mut new: AppSettings =
            serde_json::from_value(value).map_err(|e| vec![Problem::new("invalid", e)])?;
        // Pause is the palette's and the tray's: a window's copy may be out of date.
        new.rotation.paused = self.settings.rotation.paused;
        let problems: Vec<Problem> = new.validate().iter().map(Problem::from).collect();
        if !problems.is_empty() {
            return Err(problems);
        }

        let folder = images_dir(&new, &self.paths);
        let mut unique: Vec<std::path::PathBuf> = Vec::new();
        for path in std::mem::take(&mut new.local_folders) {
            if inside(&path, &folder) {
                let mut problem = Problem::new("ownFolder", path.display());
                problem.field = Some("local_folders".into());
                return Err(vec![problem]);
            }
            if !unique.iter().any(|p| inside(p, &path) && inside(&path, p)) {
                unique.push(path);
            }
        }
        new.local_folders = unique;
        if folder != self.images_dir
            && let Err(err) = usable(&folder)
        {
            tracing::warn!("Cannot use the folder {}: {err}", folder.display());
            let mut problem = Problem::new("folderUnusable", err);
            problem.field = Some("images_dir".into());
            return Err(vec![problem]);
        }

        let old_shortcut = self.settings.shortcuts.palette.clone();
        let new_shortcut = new.shortcuts.palette.clone();
        if new_shortcut != old_shortcut {
            if let Err(err) = self.shell.change_shortcut(&old_shortcut, &new_shortcut) {
                tracing::warn!("Cannot use the shortcut {new_shortcut}: {err}");
                let mut problem = Problem::new("shortcutTaken", err);
                problem.field = Some("shortcuts.palette".into());
                return Err(vec![problem]);
            }
            tracing::info!("Palette shortcut: {new_shortcut}");
        }
        // The first run asks before anything starts with the system.
        let set_up = self.settings.setup_pending && !new.setup_pending;
        if set_up || new.start_with_system != self.settings.start_with_system {
            self.shell.start_with_system(new.start_with_system);
        }
        let language_changed = new.language != self.settings.language;

        self.apply_settings(new);

        if language_changed {
            crate::i18n::set(self.settings.language.as_deref());
            tracing::info!("Language: {}", crate::i18n::lang());
            self.shell.reload_palette();
        }
        if language_changed || new_shortcut != old_shortcut {
            self.shell.relabel(&new_shortcut);
        }
        Ok(self.settings.clone())
    }

    fn apply_settings(&mut self, settings: AppSettings) {
        let old = std::mem::replace(&mut self.settings, settings);
        let new = &self.settings;
        let folder = images_dir(new, &self.paths);
        if folder != self.images_dir {
            match Library::open(&self.paths.db, &folder, &new.engine.work_names()) {
                Ok(library) => {
                    tracing::info!("Wallpaper folder: {}", folder.display());
                    self.shell.set_images_dir(&folder);
                    self.library = library;
                    self.images_dir = folder;
                    self.thumb_urls.clear();
                }
                Err(err) => tracing::error!("Cannot use {}: {err}", folder.display()),
            }
        }
        if old.rotation.interval_minutes != new.rotation.interval_minutes
            || old.rotation.paused != new.rotation.paused
        {
            self.next_rotation = Instant::now() + self.interval();
        }
        self.shell.set_paused(self.settings.rotation.paused);
        if old.engine.blocklist != self.settings.engine.blocklist
            || old.engine.works != self.settings.engine.works
        {
            self.update_suggestion();
        }
        if old.local_folders != self.settings.local_folders {
            self.scan_folders();
        }
        self.save_settings();
        tracing::info!("Settings saved");
        self.changed();
    }

    pub(super) fn remove_work(&mut self, name: &str, keep_files: bool) {
        self.settings.engine.works.retain(|w| w.name != name);
        self.save_settings();
        if !keep_files {
            let mut records = self.library.files().unwrap_or_default();
            records.retain(|r| {
                r.work == name && !r.is_local() && !r.favourite && !self.is_being_banned(&r.id)
            });
            let mut removed = 0;
            for record in &records {
                match self.library.delete(&record.id) {
                    Ok(_) => removed += 1,
                    Err(err) => tracing::warn!("Cannot delete {}: {err}", record.filename),
                }
            }
            tracing::info!("Work {name} removed with {removed} wallpapers");
        } else {
            tracing::info!("Work {name} removed, its wallpapers kept");
        }
        self.changed();
    }
}

/// Makes the folder if needed, and checks that files can be written there.
fn usable(folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let probe = folder.join(format!(".kabegami-{}.tmp", std::process::id()));
    std::fs::write(&probe, b"")?;
    std::fs::remove_file(&probe)
}
