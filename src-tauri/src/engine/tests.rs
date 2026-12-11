//! The engine on a pretend desktop: what it shows, keeps and refuses, without a window, the
//! network or the real wallpaper.

use std::path::Path;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};

use kabegami_core::settings::{Kind, Work};
use kabegami_desktop::{Conditions, Monitor};
use serde_json::json;

use super::*;

/// What the engine did to the world around it.
#[derive(Default)]
struct World {
    monitors: Vec<Monitor>,
    conditions: Conditions,
    /// Every change, `(screen, file name)` for each screen changed.
    applied: Vec<Vec<(String, String)>>,
    notified: Vec<String>,
    views: Vec<PaletteView>,
    shortcut_taken: bool,
}

#[derive(Clone, Default)]
struct Pretend(Arc<Mutex<World>>);

impl Pretend {
    fn world(&self) -> std::sync::MutexGuard<'_, World> {
        self.0.lock().unwrap()
    }
}

impl Desktop for Pretend {
    fn monitors(&self) -> Result<Vec<Monitor>, DesktopError> {
        Ok(self.world().monitors.clone())
    }

    fn set_wallpapers(&self, pictures: &[(String, PathBuf)]) -> Result<(), DesktopError> {
        let change = pictures
            .iter()
            .map(|(screen, path)| {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                (screen.clone(), name)
            })
            .collect();
        self.world().applied.push(change);
        Ok(())
    }

    fn slideshow_on(&self) -> Result<bool, DesktopError> {
        Ok(false)
    }

    fn conditions(&self) -> Conditions {
        self.world().conditions
    }
}

impl Shell for Pretend {
    fn publish(&self, view: PaletteView) {
        self.world().views.push(view);
    }
    fn notify(&self, body: &str) {
        self.world().notified.push(body.to_string());
    }
    fn change_shortcut(&self, _old: &str, _new: &str) -> Result<(), String> {
        match self.world().shortcut_taken {
            true => Err("taken".into()),
            false => Ok(()),
        }
    }
    fn open_url(&self, _url: &str) {}
    fn set_paused(&self, _on: bool) {}
    fn set_favourite(&self, _on: bool) {}
    fn set_tooltip(&self, _text: &str) {}
    fn start_with_system(&self, _on: bool) {}
    fn relabel(&self, _shortcut: &str) {}
    fn reload_palette(&self) {}
    fn set_images_dir(&self, _folder: &Path) {}
}

struct Bench {
    _dir: tempfile::TempDir,
    engine: Engine,
    pretend: Pretend,
    images: PathBuf,
}

fn monitor(id: &str, x: i32) -> Monitor {
    Monitor {
        id: id.into(),
        width: 1920,
        height: 1080,
        x,
        y: 0,
    }
}

fn work(name: &str) -> Work {
    Work {
        name: name.into(),
        kind: Kind::Anime,
        tags: vec![1],
        per_run: 5,
        cap: 30,
    }
}

/// Two screens, downloads by hand, and a library holding `pictures`: `(work, id)`.
fn bench(pictures: &[(&str, &str)]) -> Bench {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let images = dir.path().join("images");
    let paths = Paths {
        settings: data.join("settings.json"),
        db: data.join("library.db"),
        logs: data.join("logs"),
        thumbs: data.join("thumbs"),
        default_images: images.clone(),
        data,
    };
    let mut settings = AppSettings::default();
    settings.downloads.mode = DownloadMode::Manual;
    settings.rotation.transition = false;
    for (name, _) in pictures {
        if !settings.engine.works.iter().any(|w| w.name == *name) {
            settings.engine.works.push(work(name));
        }
    }
    let mut library = Library::open(&paths.db, &images, &[]).unwrap();
    for (name, id) in pictures {
        library.store(name, id, "png", &png(), id).unwrap();
        // Known tags: a ban does not ask Wallhaven for them.
        library.set_tags(id, &["sky".into()], &[9]).unwrap();
    }
    drop(library);

    let pretend = Pretend::default();
    pretend.world().monitors = vec![monitor("left", 0), monitor("right", 1920)];
    let (tx, rx) = channel();
    std::mem::forget(rx); // the engine's messages to itself go nowhere, without failing
    let engine = Engine::new(
        Box::new(pretend.clone()),
        Box::new(pretend.clone()),
        paths,
        settings,
        tx,
    )
    .unwrap();
    Bench {
        _dir: dir,
        engine,
        pretend,
        images,
    }
}

/// 16:9, like the screens.
fn png() -> Vec<u8> {
    let mut bytes = Vec::new();
    image::RgbImage::from_pixel(160, 90, image::Rgb([40, 80, 120]))
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    bytes
}

impl Bench {
    fn shown(&self) -> Vec<(String, String)> {
        self.engine.current_picks()
    }

    fn on(&self, screen: &str) -> String {
        let picks = self.shown();
        picks.iter().find(|(s, _)| s == screen).unwrap().1.clone()
    }

    fn changes(&self) -> usize {
        self.pretend.world().applied.len()
    }

    fn update(&mut self, patch: serde_json::Value) -> Result<AppSettings, Vec<&'static str>> {
        self.engine
            .update_settings(patch)
            .map_err(|problems| problems.iter().map(|p| p.code).collect())
    }
}

const FOUR: [(&str, &str); 4] = [
    ("Frieren", "a1"),
    ("Frieren", "a2"),
    ("Bleach", "b1"),
    ("Bleach", "b2"),
];

#[test]
fn a_change_gives_each_screen_its_own_picture_of_one_work() {
    let mut b = bench(&FOUR);
    b.engine.tick();

    let (left, right) = (b.on("left"), b.on("right"));
    assert_ne!(left, right);
    assert_eq!(left[..1], right[..1], "coordinated: the same work");
    assert_eq!(b.changes(), 1);
}

#[test]
fn previous_and_next_walk_the_history() {
    let mut b = bench(&FOUR);
    b.engine.rotate();
    let first = b.shown();
    b.engine.rotate();
    let second = b.shown();
    assert_ne!(first, second);

    b.engine.handle(Command::Navigate(-1));
    assert_eq!(b.shown(), first);
    b.engine.handle(Command::Navigate(1));
    assert_eq!(b.shown(), second);
    // Past the latest: a new change.
    let before = b.engine.library.last_round().unwrap();
    b.engine.handle(Command::Navigate(1));
    assert!(b.engine.library.last_round().unwrap() > before);
}

#[test]
fn nothing_changes_while_paused_or_locked() {
    let mut b = bench(&FOUR);
    b.engine.handle(Command::TogglePause);
    b.engine.next_rotation = Instant::now();
    b.engine.tick();
    assert_eq!(b.changes(), 0);
    assert!(
        AppSettings::load(&b.engine.paths.settings)
            .unwrap()
            .unwrap()
            .rotation
            .paused
    );

    b.engine.handle(Command::TogglePause);
    b.engine.handle(Command::System(SystemEvent::Locked));
    b.engine.next_rotation = Instant::now();
    b.engine.tick();
    assert_eq!(b.changes(), 0);

    b.engine.handle(Command::System(SystemEvent::Unlocked));
    b.engine.next_rotation = Instant::now();
    b.engine.tick();
    assert_eq!(b.changes(), 1);
}

#[test]
fn a_ban_can_be_undone() {
    let mut b = bench(&FOUR);
    b.engine.rotate();
    let banned = b.on("left");
    let right = b.on("right");
    b.engine.handle(Command::Ban {
        screen: Some("left".into()),
        why: None,
        undoable: true,
    });
    assert_ne!(b.on("left"), banned);
    assert_eq!(b.on("right"), right, "the other screen is left alone");

    b.engine.handle(Command::UndoBan);
    assert_eq!(b.on("left"), banned);
    assert!(b.engine.library.has(&banned).unwrap());
}

#[test]
fn a_ban_is_final_after_its_delay() {
    let mut b = bench(&FOUR);
    b.engine.rotate();
    let banned = b.on("left");
    b.engine.handle(Command::Ban {
        screen: Some("left".into()),
        why: Some("off topic".into()),
        undoable: true,
    });
    b.engine.pending_ban.as_mut().unwrap().until = Instant::now();
    b.engine.tick();

    assert!(!b.engine.library.has(&banned).unwrap());
    assert_eq!(b.engine.library.bans().unwrap()[0].id, banned);
    assert_eq!(std::fs::read_dir(&b.images).unwrap().count(), 3);
    // Going back never shows it again.
    b.engine.handle(Command::Navigate(-5));
    assert!(b.shown().iter().all(|(_, id)| *id != banned));
}

#[test]
fn a_plugged_screen_gets_a_picture_once_things_settle() {
    let mut b = bench(&FOUR);
    b.pretend.world().monitors.pop();
    b.engine.rotate();
    b.engine.next_rotation = Instant::now() + Duration::from_secs(600);
    b.pretend.world().monitors.push(monitor("right", 1920));

    b.engine
        .handle(Command::System(SystemEvent::DisplaysChanged));
    b.engine.tick();
    assert_eq!(b.changes(), 1, "not settled yet");
    b.engine.screens_changed = Some(Instant::now());
    b.engine.tick();
    assert_eq!(b.changes(), 2);
    b.on("right");
}

#[test]
fn a_folder_out_of_reach_is_told_once_and_costs_nothing() {
    let mut b = bench(&FOUR);
    b.engine.library.set_favourite("a1", true).unwrap();
    let aside = b.images.with_file_name("unplugged");
    std::fs::rename(&b.images, &aside).unwrap();

    b.engine.rotate();
    b.engine.rotate();
    b.engine.handle(Command::DownloadNow);
    assert_eq!(b.changes(), 0);
    assert_eq!(b.pretend.world().notified.len(), 1);
    assert!(b.engine.fetching.is_none());
    assert_eq!(b.engine.library.file_ids().unwrap().len(), 4);

    std::fs::rename(&aside, &b.images).unwrap();
    b.engine.rotate();
    assert_eq!(b.changes(), 1);
    assert!(b.engine.library.file("a1").unwrap().unwrap().favourite);
}

#[test]
fn kabegami_starts_without_its_folder() {
    let b = bench(&FOUR);
    std::fs::rename(&b.images, b.images.with_file_name("unplugged")).unwrap();
    let (paths, settings) = (b.engine.paths.clone(), b.engine.settings.clone());
    let again = Engine::new(
        Box::new(b.pretend.clone()),
        Box::new(b.pretend.clone()),
        paths,
        settings,
        channel().0,
    );
    assert_eq!(again.unwrap().library.file_ids().unwrap().len(), 4);
    assert!(!b.images.exists(), "not made again, empty");
}

#[test]
fn pictures_deleted_by_hand_are_skipped() {
    let mut b = bench(&FOUR);
    for name in ["[Frieren] a1.png", "[Frieren] a2.png", "[Bleach] b1.png"] {
        std::fs::remove_file(b.images.join(name)).unwrap();
    }
    b.engine.rotate();
    assert_eq!(b.on("left"), "b2");
    assert_eq!(b.engine.library.file_ids().unwrap().len(), 1);
}

#[test]
fn no_automatic_download_by_hand_or_when_saving() {
    let mut b = bench(&FOUR);
    b.engine.fetch_if_due();
    assert!(b.engine.fetching.is_none(), "by hand");

    b.engine.settings.downloads.mode = DownloadMode::Automatic;
    for (battery_saver, metered) in [(true, false), (false, true)] {
        b.pretend.world().conditions = Conditions {
            battery_saver,
            metered,
        };
        b.engine.fetch_if_due();
        assert!(b.engine.fetching.is_none());
    }
}

#[test]
fn settings_are_merged_checked_and_saved() {
    let mut b = bench(&FOUR);
    let saved = b
        .update(json!({ "rotation": { "interval_minutes": 12 } }))
        .unwrap();
    assert_eq!(saved.rotation.interval_minutes, 12);
    assert!(!saved.rotation.transition, "the rest is left alone");
    let on_disk = AppSettings::load(&b.engine.paths.settings)
        .unwrap()
        .unwrap();
    assert_eq!(on_disk, saved);

    let refused = b.update(json!({ "rotation": { "interval_minutes": 0 } }));
    assert_eq!(refused.unwrap_err(), ["zeroInterval"]);
    let refused = b.update(json!({ "rotation": "often" }));
    assert_eq!(refused.unwrap_err(), ["invalid"]);
    assert_eq!(b.engine.settings, saved);
}

#[test]
fn a_folder_that_cannot_be_used_is_refused() {
    let mut b = bench(&FOUR);
    let file = b.images.join("[Frieren] a1.png");
    let refused = b.update(json!({ "images_dir": file.join("inside") }));
    assert_eq!(refused.unwrap_err(), ["folderUnusable"]);
    assert_eq!(b.engine.images_dir, b.images);
}

#[test]
fn a_shortcut_another_app_holds_is_refused() {
    let mut b = bench(&FOUR);
    b.pretend.world().shortcut_taken = true;
    let refused = b.update(json!({ "shortcuts": { "palette": "Super+Z" } }));
    assert_eq!(refused.unwrap_err(), ["shortcutTaken"]);
    assert_eq!(b.engine.settings.shortcuts.palette, "Super+Ctrl+W");
}

#[test]
fn a_work_removed_takes_its_pictures_but_not_the_favourites() {
    let mut b = bench(&FOUR);
    b.engine.library.set_favourite("a1", true).unwrap();
    b.engine.handle(Command::RemoveWork {
        name: "Frieren".into(),
        keep_files: false,
    });
    let left: Vec<String> = b.engine.library.file_ids().unwrap().into_iter().collect();
    assert_eq!(left, ["a1", "b1", "b2"]);
    assert_eq!(b.engine.settings.engine.work_names(), ["Bleach"]);
}

#[test]
fn every_change_is_published() {
    let mut b = bench(&FOUR);
    b.engine.rotate();
    let id = b.on("left");
    b.engine.handle(Command::SetFavourite { id, on: true });
    let world = b.pretend.world();
    let view = world.views.last().unwrap();
    assert!(view.screens[0].picture.as_ref().unwrap().favourite);
    assert!(!view.busy);
    assert!(view.revision > 0);
}
