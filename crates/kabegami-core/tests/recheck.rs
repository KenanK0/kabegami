//! Adapted from `legacy/tests/test_clean.py`. The Python `clean` also migrated old file names and
//! Reddit images; Kabegami only keeps its core: check the collection again against the rules.

mod common;

use std::collections::BTreeMap;

use common::{Env, FakeSource, Wall, config, full_hd, png, strings, work};
use kabegami_core::library::{Library, md5_hex};
use kabegami_core::recheck::{RecheckPlan, TagCache, apply, plan};
use kabegami_core::settings::{EngineConfig, Kind};

/// Stores a file as if Kabegami had downloaded it.
fn put(lib: &mut Library, work: &str, id: &str, data: &[u8]) {
    lib.store(work, id, "png", data, &md5_hex(data)).unwrap();
}

/// A collection where most wallpapers break today's rules, plus one picture of the user's own.
fn build(env: &Env, api: &mut FakeSource) -> EngineConfig {
    let cfg = config(vec![
        work("One Piece", Kind::Anime, &[1394], 2, 30),
        work("Naruto", Kind::Anime, &[78174, 541], 2, 30),
    ]);
    // "Old Anime" was in the list when its wallpaper was downloaded, and has been removed since.
    let mut lib = env.open(&["One Piece", "Naruto", "Old Anime"]);
    put(&mut lib, "One Piece", "good01", &full_hd("good01"));
    put(&mut lib, "One Piece", "swim01", &full_hd("swim01"));
    put(&mut lib, "One Piece", "holo01", &full_hd("holo01"));
    put(&mut lib, "One Piece", "tall01", &png("tall01", 1080, 1920));
    put(&mut lib, "Naruto", "nar01", &full_hd("nar01"));
    put(&mut lib, "Naruto", "nar02", &full_hd("nar01")); // same bytes as nar01, added later
    put(&mut lib, "Old Anime", "old01", &full_hd("old01"));
    std::fs::write(env.images_dir.join("my own picture.jpg"), b"mine").unwrap();

    let x = Some("x");
    api.add(
        "good01",
        Wall {
            query: x,
            tags: &["one piece", "luffy"],
            tag_ids: &[1394],
            ..Wall::default()
        },
    );
    api.add(
        "swim01",
        Wall {
            query: x,
            tags: &["one piece", "bikini"],
            tag_ids: &[1394],
            ..Wall::default()
        },
    );
    api.add(
        "holo01",
        Wall {
            query: x,
            tags: &["hololive", "one-piece swimsuit"],
            tag_ids: &[777],
            ..Wall::default()
        },
    );
    api.add(
        "tall01",
        Wall {
            query: x,
            tags: &["one piece"],
            tag_ids: &[1394],
            ..Wall::default()
        },
    );
    api.add(
        "nar01",
        Wall {
            query: x,
            tags: &["naruto shippuden"],
            tag_ids: &[541],
            ..Wall::default()
        },
    );
    api.add(
        "nar02",
        Wall {
            query: x,
            tags: &["naruto shippuden"],
            tag_ids: &[541],
            ..Wall::default()
        },
    );
    cfg
}

fn preview(env: &Env, cfg: &EngineConfig, api: &mut FakeSource) -> RecheckPlan {
    let lib = env.open(&["One Piece", "Naruto", "Old Anime"]);
    let mut cache = TagCache::open(&env.root.join("tag-cache.json"));
    let result = plan(cfg, api, &lib, &mut cache).unwrap();
    cache.flush().unwrap();
    result
}

#[test]
fn a_preview_changes_nothing() {
    let env = Env::new();
    let mut api = FakeSource::new();
    let cfg = build(&env, &mut api);
    let before = env.on_disk();

    let result = preview(&env, &cfg, &mut api);

    assert_eq!(env.on_disk(), before);
    assert_eq!(result.removals.len(), 5);
    assert_eq!(
        result.kept,
        BTreeMap::from([("Naruto".to_string(), 1), ("One Piece".to_string(), 1)])
    );
}

#[test]
fn applying_removes_what_breaks_the_rules_and_nothing_else() {
    let env = Env::new();
    let mut api = FakeSource::new();
    let cfg = build(&env, &mut api);

    let result = preview(&env, &cfg, &mut api);
    let reasons: BTreeMap<String, String> = result
        .removals
        .iter()
        .map(|r| (r.filename.clone(), r.reason.clone()))
        .collect();
    assert_eq!(reasons["[One Piece] swim01.png"], "blocked tag 'bikini'");
    assert_eq!(reasons["[One Piece] holo01.png"], "missing the work's tag");
    assert!(reasons["[One Piece] tall01.png"].starts_with("too small"));
    assert_eq!(reasons["[Naruto] nar02.png"], "duplicate image");
    assert_eq!(
        reasons["[Old Anime] old01.png"],
        "work no longer in your list"
    );

    let mut lib = env.open(&["One Piece", "Naruto", "Old Anime"]);
    apply(&result, &mut lib).unwrap();

    assert_eq!(
        env.on_disk(),
        strings(&[
            "[Naruto] nar01.png",
            "[One Piece] good01.png",
            "my own picture.jpg"
        ])
    );
    assert_eq!(
        lib.file_ids().unwrap().into_iter().collect::<Vec<_>>(),
        strings(&["good01", "nar01"])
    );
    assert_eq!(
        lib.rejection("swim01").unwrap().unwrap().reason,
        "blocked tag 'bikini'"
    );
}

#[test]
fn a_preview_then_applying_asks_wallhaven_only_once() {
    let env = Env::new();
    let mut api = FakeSource::new();
    let cfg = build(&env, &mut api);

    preview(&env, &cfg, &mut api);
    let calls = api.wallpaper_calls.len();
    preview(&env, &cfg, &mut api);

    assert_eq!(api.wallpaper_calls.len(), calls);
}

#[test]
fn a_smaller_cap_keeps_the_newest() {
    let env = Env::new();
    let mut api = FakeSource::new();
    let cfg = config(vec![work("One Piece", Kind::Anime, &[1394], 2, 2)]);
    let mut lib = env.open(&["One Piece"]);
    for (i, id) in ["w1", "w2", "w3"].iter().enumerate() {
        put(&mut lib, "One Piece", id, &full_hd(id));
        lib.set_added_at(id, &format!("2026-01-0{}T00:00:00+00:00", i + 1))
            .unwrap();
        api.add(
            id,
            Wall {
                query: Some("x"),
                tags: &["one piece"],
                tag_ids: &[1394],
                ..Wall::default()
            },
        );
    }
    drop(lib);

    let result = preview(&env, &cfg, &mut api);

    let reasons: Vec<(&str, &str)> = result
        .removals
        .iter()
        .map(|r| (r.filename.as_str(), r.reason.as_str()))
        .collect();
    assert_eq!(
        reasons,
        vec![("[One Piece] w1.png", "over the cap of 2 (oldest)")]
    );
}
