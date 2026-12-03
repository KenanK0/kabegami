//! Ported from `legacy/tests/test_library.py`. `state.json` became a SQLite database.

mod common;

use std::collections::BTreeSet;

use common::{Env, strings};

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn save_and_reload_round_trip() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    lib.store("One Piece", "abc123", "png", b"data", "md5a").unwrap();
    lib.mark_seen("One Piece", "zzz999").unwrap();
    lib.set_cursor("One Piece", "1394", 4).unwrap();
    lib.reject("bad1", "blocked tag 'bikini'", Some((&strings(&["bikini"]), &[1]))).unwrap();
    drop(lib);

    let again = env.open(&["One Piece"]);
    assert_eq!(again.file("abc123").unwrap().unwrap().filename, "[One Piece] abc123.png");
    assert_eq!(again.seen("One Piece").unwrap(), set(&["abc123", "zzz999"]));
    assert_eq!(again.get_cursor("One Piece", "1394").unwrap(), 4);
    assert_eq!(again.rejection("bad1").unwrap().unwrap().tag_names, Some(strings(&["bikini"])));
    assert_eq!(again.owner_of_md5("md5a").unwrap().as_deref(), Some("abc123"));
}

#[test]
fn corrupt_database_is_backed_up_and_rebuilt_from_the_folder() {
    let env = Env::new();
    std::fs::write(&env.db_path, b"{not a database").unwrap();
    std::fs::write(env.images_dir.join("[One Piece] abc123.png"), b"x").unwrap();
    std::fs::write(env.images_dir.join("[Unknown Show] def456.png"), b"y").unwrap();
    std::fs::write(env.images_dir.join("my photo.jpg"), b"z").unwrap();

    let lib = env.open(&["One Piece"]);

    let backups = common::list_dir(env.db_path.parent().unwrap()).into_iter().filter(|n| n.starts_with("library.db.corrupt-")).count();
    assert_eq!(backups, 1);
    // Only Kabegami-named files of known works are adopted.
    assert_eq!(lib.file_ids().unwrap(), set(&["abc123"]));
}

#[test]
fn files_deleted_by_hand_are_forgotten() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    lib.store("One Piece", "abc123", "png", b"data", "md5a").unwrap();
    std::fs::remove_file(env.images_dir.join("[One Piece] abc123.png")).unwrap();
    drop(lib);

    let again = env.open(&["One Piece"]);
    assert!(again.file_ids().unwrap().is_empty());
    assert!(again.is_seen("One Piece", "abc123").unwrap(), "still counts as seen for this cycle");
}

#[test]
fn enforce_cap_deletes_oldest_and_never_untracked_files() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    for (i, id) in ["w1", "w2", "w3", "w4"].iter().enumerate() {
        lib.store("One Piece", id, "png", id.as_bytes(), &format!("md5-{id}")).unwrap();
        lib.set_added_at(id, &format!("2026-01-0{}T00:00:00+00:00", i + 1)).unwrap();
    }
    std::fs::write(env.images_dir.join("my wallpaper.jpg"), b"mine").unwrap();

    let removed = lib.enforce_cap("One Piece", 2).unwrap();

    assert_eq!(removed, strings(&["[One Piece] w1.png", "[One Piece] w2.png"]));
    assert_eq!(env.on_disk(), strings(&["[One Piece] w3.png", "[One Piece] w4.png", "my wallpaper.jpg"]));
    assert_eq!(lib.owner_of_md5("md5-w1").unwrap(), None);
}

#[test]
fn store_never_overwrites_an_existing_untracked_file() {
    let env = Env::new();
    let mut lib = env.open(&[]);
    let existing = env.images_dir.join("[One Piece] abc123.png");
    std::fs::write(&existing, b"mine").unwrap();

    assert_eq!(lib.store("One Piece", "abc123", "png", b"new", "md5").unwrap(), None);
    assert_eq!(std::fs::read(&existing).unwrap(), b"mine");
}

#[test]
fn reset_cycle_only_reports_a_change_when_something_can_come_back() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    lib.store("One Piece", "w1", "png", b"1", "m1").unwrap();
    assert!(!lib.reset_cycle("One Piece").unwrap(), "seen == on disk, nothing to gain");
    lib.mark_seen("One Piece", "gone").unwrap();
    assert!(lib.reset_cycle("One Piece").unwrap());
    assert_eq!(lib.seen("One Piece").unwrap(), set(&["w1"]));
}

#[test]
fn every_store_is_saved_at_once() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    lib.store("One Piece", "w1", "png", b"1", "m1").unwrap();

    // A second connection sees it without any explicit save, and no temporary file is left.
    let other = env.open(&["One Piece"]);
    assert!(other.has("w1").unwrap());
    assert!(!env.on_disk().iter().any(|n| n.ends_with(".part")));
}
