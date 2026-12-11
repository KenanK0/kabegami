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
    lib.store("One Piece", "abc123", "png", b"data", "md5a")
        .unwrap();
    lib.mark_seen("One Piece", "zzz999").unwrap();
    lib.set_cursor("One Piece", "1394", 4).unwrap();
    lib.reject(
        "bad1",
        "blocked tag 'bikini'",
        Some((&strings(&["bikini"]), &[1])),
    )
    .unwrap();
    drop(lib);

    let again = env.open(&["One Piece"]);
    assert_eq!(
        again.file("abc123").unwrap().unwrap().filename,
        "[One Piece] abc123.png"
    );
    assert_eq!(again.seen("One Piece").unwrap(), set(&["abc123", "zzz999"]));
    assert_eq!(again.get_cursor("One Piece", "1394").unwrap(), 4);
    assert_eq!(
        again.rejection("bad1").unwrap().unwrap().tag_names,
        Some(strings(&["bikini"]))
    );
    assert_eq!(
        again.owner_of_md5("md5a").unwrap().as_deref(),
        Some("abc123")
    );
}

#[test]
fn corrupt_database_is_backed_up_and_rebuilt_from_the_folder() {
    let env = Env::new();
    std::fs::write(&env.db_path, b"{not a database").unwrap();
    std::fs::write(env.images_dir.join("[One Piece] abc123.png"), b"x").unwrap();
    std::fs::write(env.images_dir.join("[Unknown Show] def456.png"), b"y").unwrap();
    std::fs::write(env.images_dir.join("my photo.jpg"), b"z").unwrap();

    let lib = env.open(&["One Piece"]);

    let backups = common::list_dir(env.db_path.parent().unwrap())
        .into_iter()
        .filter(|n| n.starts_with("library.db.corrupt-"))
        .count();
    assert_eq!(backups, 1);
    // Only Kabegami-named files of known works are adopted.
    assert_eq!(lib.file_ids().unwrap(), set(&["abc123"]));
}

#[test]
fn files_deleted_by_hand_are_forgotten() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    lib.store("One Piece", "abc123", "png", b"data", "md5a")
        .unwrap();
    std::fs::remove_file(env.images_dir.join("[One Piece] abc123.png")).unwrap();
    drop(lib);

    let again = env.open(&["One Piece"]);
    assert!(again.file_ids().unwrap().is_empty());
    assert!(
        again.is_seen("One Piece", "abc123").unwrap(),
        "still counts as seen for this cycle"
    );
}

/// The wallpaper folder is on a drive that gets unplugged.
#[test]
fn a_folder_out_of_reach_forgets_nothing() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    lib.store("One Piece", "abc123", "png", b"data", "md5a")
        .unwrap();
    lib.set_favourite("abc123", true).unwrap();
    drop(lib);
    let aside = env.root.join("unplugged");
    std::fs::rename(&env.images_dir, &aside).unwrap();

    let away = env.open(&["One Piece"]);

    assert_eq!(away.file_ids().unwrap(), set(&["abc123"]));
    drop(away);

    std::fs::rename(&aside, &env.images_dir).unwrap();
    let back = env.open(&["One Piece"]);

    assert!(back.file("abc123").unwrap().unwrap().favourite);
}

/// Same drive, but an empty folder of the same name was made in the meantime.
#[test]
fn files_that_come_back_are_favourites_again() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    lib.store("One Piece", "abc123", "png", b"data", "md5a")
        .unwrap();
    lib.set_favourite("abc123", true).unwrap();
    lib.set_added_at("abc123", "2026-01-01T00:00:00+00:00")
        .unwrap();
    lib.set_tags("abc123", &strings(&["one piece", "sea"]), &[1394, 7])
        .unwrap();
    drop(lib);
    let file = env.images_dir.join("[One Piece] abc123.png");
    let aside = env.root.join("aside.png");
    std::fs::rename(&file, &aside).unwrap();
    assert!(env.open(&["One Piece"]).file_ids().unwrap().is_empty());

    std::fs::rename(&aside, &file).unwrap();
    // Even if the work is no longer followed meanwhile.
    let mut back = env.open(&[]);

    let record = back.file("abc123").unwrap().unwrap();
    assert!(record.favourite);
    assert_eq!(record.added_at, "2026-01-01T00:00:00+00:00");
    assert_eq!(
        back.tags_of("abc123").unwrap(),
        Some(strings(&["one piece", "sea"]))
    );

    // Deleting it on purpose is final: a copy put back by hand starts afresh.
    back.delete("abc123").unwrap();
    std::fs::write(&file, b"data").unwrap();
    let again = env.open(&["One Piece"]);
    assert!(!again.file("abc123").unwrap().unwrap().favourite);
}

#[test]
fn enforce_cap_deletes_oldest_and_never_untracked_files() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    for (i, id) in ["w1", "w2", "w3", "w4"].iter().enumerate() {
        lib.store("One Piece", id, "png", id.as_bytes(), &format!("md5-{id}"))
            .unwrap();
        lib.set_added_at(id, &format!("2026-01-0{}T00:00:00+00:00", i + 1))
            .unwrap();
    }
    std::fs::write(env.images_dir.join("my wallpaper.jpg"), b"mine").unwrap();

    let removed = lib.enforce_cap("One Piece", 2).unwrap();

    assert_eq!(
        removed,
        strings(&["[One Piece] w1.png", "[One Piece] w2.png"])
    );
    assert_eq!(
        env.on_disk(),
        strings(&[
            "[One Piece] w3.png",
            "[One Piece] w4.png",
            "my wallpaper.jpg"
        ])
    );
    assert_eq!(lib.owner_of_md5("md5-w1").unwrap(), None);
}

#[test]
fn store_never_overwrites_an_existing_untracked_file() {
    let env = Env::new();
    let mut lib = env.open(&[]);
    let existing = env.images_dir.join("[One Piece] abc123.png");
    std::fs::write(&existing, b"mine").unwrap();

    assert_eq!(
        lib.store("One Piece", "abc123", "png", b"new", "md5")
            .unwrap(),
        None
    );
    assert_eq!(std::fs::read(&existing).unwrap(), b"mine");
}

#[test]
fn reset_cycle_only_reports_a_change_when_something_can_come_back() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    lib.store("One Piece", "w1", "png", b"1", "m1").unwrap();
    assert!(
        !lib.reset_cycle("One Piece").unwrap(),
        "seen == on disk, nothing to gain"
    );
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

// -- Behaviour the Python tests never covered -------------------------------------------------

#[test]
fn refusals_share_their_tag_names() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    let names = strings(&["one piece", "bikini"]);
    lib.reject("a", "blocked tag 'bikini'", Some((&names, &[1394, 2])))
        .unwrap();
    lib.reject(
        "b",
        "blocked tag 'bikini'",
        Some((&strings(&["bikini"]), &[2])),
    )
    .unwrap();
    // Names that do not pair up with ids are kept as they are.
    lib.reject(
        "c",
        "upscaled",
        Some((&strings(&["upscaled", "no id"]), &[5])),
    )
    .unwrap();
    lib.reject("d", "no longer on Wallhaven", None).unwrap();
    drop(lib);

    let lib = env.open(&["One Piece"]);
    let a = lib.rejection("a").unwrap().unwrap();
    assert_eq!((a.tag_names, a.tag_ids), (Some(names), Some(vec![1394, 2])));
    let c = lib.rejection("c").unwrap().unwrap();
    assert_eq!(c.tag_names, Some(strings(&["upscaled", "no id"])));
    let d = lib.rejection("d").unwrap().unwrap();
    assert_eq!((d.tag_names, d.tag_ids), (None, None));
    assert_eq!(lib.rejection("zzz").unwrap(), None);
}

#[test]
fn removing_a_work_forgets_its_search_progress_but_keeps_its_files() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece", "Naruto"]);
    lib.store("Naruto", "n1", "png", &common::full_hd("n1"), "m1")
        .unwrap();
    lib.mark_seen("Naruto", "n2").unwrap();
    lib.set_cursor("Naruto", "541", 3).unwrap();
    lib.set_cursor("One Piece", "1394", 2).unwrap();

    lib.prune_works(&strings(&["One Piece"])).unwrap();

    assert!(lib.seen("Naruto").unwrap().is_empty());
    assert_eq!(lib.get_cursor("Naruto", "541").unwrap(), 1);
    assert_eq!(lib.get_cursor("One Piece", "1394").unwrap(), 2);
    assert_eq!(lib.file_ids().unwrap(), set(&["n1"]));
    assert_eq!(env.on_disk(), strings(&["[Naruto] n1.png"]));
}

#[test]
fn image_sizes_are_recorded() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    lib.store(
        "One Piece",
        "big",
        "png",
        &common::png("big", 3840, 2160),
        "m1",
    )
    .unwrap();
    lib.store("One Piece", "odd", "png", b"not an image", "m2")
        .unwrap();

    assert_eq!(lib.file("big").unwrap().unwrap().size, Some((3840, 2160)));
    assert_eq!(lib.file("odd").unwrap().unwrap().size, None);
}

#[test]
fn a_fresh_library_is_empty() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    assert!(lib.is_empty().unwrap());
    lib.mark_seen("One Piece", "x").unwrap();
    assert!(!lib.is_empty().unwrap());
}
