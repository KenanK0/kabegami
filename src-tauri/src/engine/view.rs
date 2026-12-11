//! What the palette shows, rebuilt and published after every change.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use base64::prelude::{BASE64_STANDARD, Engine as _};
use chrono::Utc;
use kabegami_core::library::FileRecord;
use kabegami_core::schedule;
use kabegami_core::settings::DownloadMode;
use kabegami_core::thumbs::{self, Swatch};

use super::Engine;
use super::bans::UNDO_WINDOW;
use crate::first_run::{INSTALLED_AT, LAST_FETCH_AT};
use crate::palette::{
    FetchView, PaletteView, PendingBanView, PictureView, ScreenView, SuggestionView,
};

impl Engine {
    /// Tells the palette a change started or ended, without rebuilding everything.
    pub(super) fn set_busy(&mut self, busy: bool) {
        self.busy = busy;
        self.view.busy = busy;
        self.shell.publish(self.view.clone());
    }

    pub(super) fn publish(&mut self) {
        let view = self.build_view();
        // Only the thumbnails on show stay in memory.
        let shown: Vec<String> = view
            .screens
            .iter()
            .filter_map(|s| s.picture.as_ref().map(|p| p.id.clone()))
            .chain(view.pending_ban.as_ref().map(|b| b.id.clone()))
            .collect();
        self.thumb_urls.retain(|id, _| shown.contains(id));
        self.view = view.clone();
        self.shell.publish(view);
    }

    fn build_view(&mut self) -> PaletteView {
        let mut monitors = self.desktop.monitors().unwrap_or_default();
        monitors.sort_by_key(|m| (m.x, m.y));
        let picks = self.current_picks();
        let mut screens = Vec::with_capacity(monitors.len());
        for monitor in monitors {
            let picture = picks
                .iter()
                .find(|(screen, _)| *screen == monitor.id)
                .and_then(|(_, id)| self.picture_view(id));
            screens.push(ScreenView {
                id: monitor.id,
                x: monitor.x,
                y: monitor.y,
                width: monitor.width,
                height: monitor.height,
                picture,
            });
        }
        let pending = self
            .pending_ban
            .as_ref()
            .map(|b| (b.id.clone(), b.screen.clone(), b.ends_at_ms));
        let pending_ban = pending.and_then(|(id, screen, ends_at)| {
            let picture = self.picture_view(&id)?;
            Some(PendingBanView {
                id,
                work: picture.work,
                screen,
                thumb: picture.thumb,
                ends_at,
                seconds: UNDO_WINDOW.as_secs(),
            })
        });
        PaletteView {
            screens,
            busy: self.busy,
            paused: self.settings.rotation.paused,
            pending_ban,
            suggestion: self.suggestion.as_ref().map(|s| SuggestionView {
                tag_id: s.tag_id,
                name: s.name.clone(),
                bans: s.bans,
            }),
            empty: self.library.is_empty().unwrap_or(false),
            shortcut: self.settings.shortcuts.palette.clone(),
            next_change_at: self.next_change_at(),
            interval_minutes: self.settings.rotation.interval_minutes,
            fetch: self.fetch_view(),
            revision: self.revision,
        }
    }

    fn next_change_at(&self) -> Option<u64> {
        if self.settings.rotation.paused || self.locked {
            return None;
        }
        let left = self.next_rotation.saturating_duration_since(Instant::now());
        let at = SystemTime::now() + left;
        Some(at.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64)
    }

    fn fetch_view(&self) -> FetchView {
        let last = self.meta_time(LAST_FETCH_AT);
        let next_at = (self.settings.downloads.mode != DownloadMode::Manual).then(|| {
            let installed = self.meta_time(INSTALLED_AT).unwrap_or_else(Utc::now);
            schedule::next_fetch(installed, last).to_rfc3339()
        });
        FetchView {
            last_at: last.map(|t| t.to_rfc3339()),
            next_at,
            ..self.progress.clone()
        }
    }

    fn picture_view(&mut self, id: &str) -> Option<PictureView> {
        let record = self.library.file(id).ok().flatten()?;
        let (thumb, swatch) = self.thumb(&record);
        let credits = self.library.credits(id).ok().flatten().unwrap_or_default();
        Some(PictureView {
            id: record.id.clone(),
            work: record.work.clone(),
            width: record.size.map(|s| s.0),
            height: record.size.map(|s| s.1),
            favourite: record.favourite,
            thumb,
            swatch,
            added_at: record.added_at.clone(),
            file: record.is_local().then(|| record.name().to_string()),
            uploader: credits.uploader,
        })
    }

    /// The wallpaper's thumbnail as a `data:` URL, and its colours. Both are made on first use
    /// and kept (the thumbnail in `%APPDATA%\Kabegami\thumbs`, the colours in the library).
    fn thumb(&mut self, record: &FileRecord) -> (Option<String>, Option<Swatch>) {
        let path = self.paths.thumbs.join(format!("{}.jpg", record.id));
        let mut swatch = self.library.swatch(&record.id).ok().flatten();
        if !path.is_file() || swatch.is_none() {
            match thumbs::make(&self.images_dir.join(&record.filename), &path) {
                Ok(made) => {
                    if let Err(err) = self.library.set_swatch(&record.id, &made) {
                        tracing::warn!("Cannot keep the colours of {}: {err}", record.id);
                    }
                    swatch = Some(made);
                    self.thumb_urls.remove(&record.id);
                }
                Err(err) => {
                    tracing::warn!("Cannot make the thumbnail of {}: {err}", record.id);
                    return (None, swatch);
                }
            }
        }
        if let Some(url) = self.thumb_urls.get(&record.id) {
            return (Some(url.clone()), swatch);
        }
        match std::fs::read(&path) {
            Ok(bytes) => {
                let url = format!("data:image/jpeg;base64,{}", BASE64_STANDARD.encode(bytes));
                self.thumb_urls.insert(record.id.clone(), url.clone());
                (Some(url), swatch)
            }
            Err(err) => {
                tracing::warn!("Cannot read {}: {err}", path.display());
                (None, swatch)
            }
        }
    }
}
