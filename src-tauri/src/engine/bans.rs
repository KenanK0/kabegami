//! Bans and what follows them: from the palette a ban can be undone for a few seconds, the
//! screen gets another wallpaper at once, and once bans keep sharing a tag, Kabegami suggests
//! blocking it.

use std::collections::HashSet;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use kabegami_core::filters::Blocklist;
use kabegami_core::local::is_local;
use kabegami_core::rotation::{Assignment, Mode, Screen};
use kabegami_core::suggest::tag_to_block;

use super::{Command, Engine};
use crate::i18n::t;
use crate::palette::fetch_details;

/// How long a ban from the palette can be undone.
pub(super) const UNDO_WINDOW: Duration = Duration::from_secs(10);
/// Meta key: the tags the user chose not to block, as a JSON list of ids.
const DISMISSED_TAGS: &str = "dismissed_tag_suggestions";

pub(super) struct PendingBan {
    pub id: String,
    pub why: Option<String>,
    /// Where it was shown, to put it back on Undo.
    pub screen: String,
    pub until: Instant,
    /// The same moment, as Unix milliseconds, for the palette's countdown.
    pub ends_at_ms: u64,
}

impl Engine {
    pub(super) fn is_being_banned(&self, id: &str) -> bool {
        self.pending_ban.as_ref().is_some_and(|b| b.id == id)
    }

    /// Bans the wallpaper on `screen` (or the main one) and shows another one there.
    pub(super) fn ban(&mut self, screen: Option<&str>, why: Option<String>, undoable: bool) {
        let Some((screen, id)) = self.picture_on(screen) else {
            return;
        };
        // One ban at a time: an earlier one becomes final now.
        self.commit_ban();
        if undoable {
            tracing::info!(
                "Banning {id} ({}), undoable for a few seconds",
                why.as_deref().unwrap_or("no reason")
            );
            let now_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64);
            self.pending_ban = Some(PendingBan {
                id,
                why,
                screen: screen.clone(),
                until: Instant::now() + UNDO_WINDOW,
                ends_at_ms: now_ms + UNDO_WINDOW.as_millis() as u64,
            });
            // The palette offers Undo at once, before the replacement's transition (seconds).
            self.publish();
        } else {
            self.ban_now(&id, why.as_deref());
            self.notify(t("banned"));
        }
        self.replace_on(&screen);
    }

    /// Cancels the pending ban and puts the wallpaper back where it was.
    pub(super) fn undo_ban(&mut self) {
        let Some(ban) = self.pending_ban.take() else {
            return;
        };
        tracing::info!("Ban of {} undone", ban.id);
        // The palette drops the Undo bar at once; the picture comes back after the transition.
        self.publish();
        let Some(path) = self.path_of(&ban.id) else {
            self.publish();
            return;
        };
        if let Err(err) = self.apply(&[(ban.screen.clone(), path)]) {
            tracing::warn!("Cannot put {} back: {err}", ban.id);
            self.publish();
            return;
        }
        let picks = with_pick(self.current_picks(), &ban.screen, &ban.id);
        self.record(&picks);
    }

    /// Makes the pending ban final, if there is one.
    pub(super) fn commit_ban(&mut self) {
        if let Some(ban) = self.pending_ban.take() {
            self.ban_now(&ban.id, ban.why.as_deref());
            self.publish();
        }
    }

    /// Deletes the file and refuses the id for good. Without its tags, they are fetched
    /// afterwards, so the ban can count towards a tag suggestion.
    pub(super) fn ban_now(&mut self, id: &str, why: Option<&str>) {
        let tags_known = matches!(self.library.tags_of(id), Ok(Some(_)));
        match self.library.ban(id, why, None) {
            Ok(filename) => {
                tracing::info!("Banned {id} ({})", filename.unwrap_or_default());
                self.thumb_urls.remove(id);
                if tags_known || is_local(id) {
                    self.update_suggestion();
                } else {
                    let (id, tx) = (id.to_string(), self.tx.clone());
                    let _ = std::thread::Builder::new()
                        .name("kabegami-ban-tags".into())
                        .spawn(move || {
                            if let Some(details) = fetch_details(&id, 2) {
                                let (names, ids) = (details.tag_names, details.tag_ids);
                                let _ = tx.send(Command::BanTags { id, names, ids });
                            }
                        });
                }
            }
            Err(err) => tracing::warn!("Cannot ban {id}: {err}"),
        }
    }

    pub(super) fn ban_tags(&mut self, id: &str, names: &[String], ids: &[u32]) {
        match self.library.add_ban_tags(id, names, ids) {
            Ok(_) => {
                self.update_suggestion();
                self.publish();
            }
            Err(err) => tracing::warn!("Cannot keep the tags of {id}: {err}"),
        }
    }

    /// Gives `screen` another wallpaper, leaving the other screens as they are.
    pub(super) fn replace_on(&mut self, screen: &str) {
        let monitor = self
            .desktop
            .monitors()
            .ok()
            .and_then(|m| m.into_iter().find(|m| m.id == screen));
        let Some(monitor) = monitor else {
            self.publish();
            return;
        };
        let current = self.current_picks();
        let elsewhere: HashSet<&str> = current
            .iter()
            .filter(|(s, _)| s != screen)
            .map(|(_, id)| id.as_str())
            .collect();
        let Some(mut pictures) = self.showable() else {
            return;
        };
        pictures.retain(|p| !elsewhere.contains(p.id.as_str()));
        let target = [Screen {
            id: monitor.id.clone(),
            x: monitor.x,
            y: monitor.y,
            width: monitor.width,
            height: monitor.height,
        }];
        let Some(Assignment::PerScreen(picks)) =
            self.rotation.next(&pictures, &target, Mode::Independent)
        else {
            tracing::info!("Nothing else to show on {screen}");
            self.publish();
            return;
        };
        let Some((_, id)) = picks.into_iter().next() else {
            return;
        };
        let Some(path) = self.path_of(&id) else {
            return;
        };
        if let Err(err) = self.apply(&[(screen.to_string(), path)]) {
            tracing::warn!("Cannot set the wallpaper: {err}");
            self.publish();
            return;
        }
        self.save_rotation();
        let picks = with_pick(current, screen, &id);
        self.record(&picks);
    }

    /// Records the screens' pictures as a new round, the latest.
    pub(super) fn record(&mut self, picks: &[(String, String)]) {
        if let Err(err) = self.library.record_round(picks) {
            tracing::warn!("Cannot record the history: {err}");
        }
        self.position = None;
        self.after_change(picks);
    }

    pub(super) fn update_suggestion(&mut self) {
        let counts = match self.library.ban_tag_counts() {
            Ok(counts) => counts,
            Err(err) => {
                tracing::warn!("Cannot count the tags of bans: {err}");
                return;
            }
        };
        let blocklist = Blocklist::compile(&self.settings.engine.blocklist);
        let work_tags: HashSet<u32> = self
            .settings
            .engine
            .works
            .iter()
            .flat_map(|w| w.tags.iter().copied())
            .collect();
        let dismissed: HashSet<u32> = self.dismissed_tags().into_iter().collect();
        self.suggestion = tag_to_block(&counts, blocklist.as_ref(), &work_tags, &dismissed);
        if let Some(s) = &self.suggestion {
            tracing::info!("Suggesting to block \"{}\" ({} bans)", s.name, s.bans);
        }
    }

    fn dismissed_tags(&self) -> Vec<u32> {
        self.library
            .meta(DISMISSED_TAGS)
            .ok()
            .flatten()
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default()
    }

    /// Puts the tag on the blocklist: future downloads refuse it.
    pub(super) fn block_tag(&mut self, tag_id: u32, name: &str) {
        let name = name.trim().to_lowercase();
        let blocklist = &mut self.settings.engine.blocklist;
        if !blocklist.iter().any(|b| b.eq_ignore_ascii_case(&name)) {
            blocklist.push(name.clone());
            self.save_settings();
            tracing::info!("Blocked the tag \"{name}\" ({tag_id})");
        }
        self.update_suggestion();
        self.publish();
    }

    pub(super) fn dismiss_suggestion(&mut self, tag_id: u32) {
        let mut dismissed = self.dismissed_tags();
        if !dismissed.contains(&tag_id) {
            dismissed.push(tag_id);
            let json = serde_json::to_string(&dismissed).expect("numbers serialize");
            if let Err(err) = self.library.set_meta(DISMISSED_TAGS, &json) {
                tracing::warn!("Cannot remember the dismissed tag: {err}");
            }
        }
        self.update_suggestion();
        self.publish();
    }
}

/// `picks` with `screen` showing `id`.
pub(super) fn with_pick(
    mut picks: Vec<(String, String)>,
    screen: &str,
    id: &str,
) -> Vec<(String, String)> {
    match picks.iter_mut().find(|(s, _)| s == screen) {
        Some(pick) => pick.1 = id.to_string(),
        None => picks.push((screen.to_string(), id.to_string())),
    }
    picks
}
