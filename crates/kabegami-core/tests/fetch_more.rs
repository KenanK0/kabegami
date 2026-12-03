//! Download runs: behaviour the Python tests never covered, and the fixes made on purpose.

mod common;

use std::collections::BTreeSet;

use common::{Env, FakeSource, Wall, config, run, strings, work};
use kabegami_core::settings::Kind;
use kabegami_core::wallhaven::Sorting;

/// A wallpaper of `tag` found by searching that tag.
fn tagged(api: &mut FakeSource, id: &str, tag: u32, favorites: u32) {
    let query = format!("id:{tag}");
    api.add(
        id,
        Wall {
            query: Some(&query),
            tag_ids: &[tag],
            favorites,
            ..Wall::default()
        },
    );
}

#[test]
fn a_works_tags_take_turns() {
    let env = Env::new();
    let cfg = config(vec![work("Naruto", Kind::Anime, &[1, 2], 4, 10)]);
    let mut api = FakeSource::new();
    for (i, favorites) in [90, 80, 70].into_iter().enumerate() {
        tagged(&mut api, &format!("a{i}"), 1, favorites);
        tagged(&mut api, &format!("b{i}"), 2, favorites);
    }

    let (_, lib) = run(&env, &cfg, &mut api);

    assert_eq!(
        lib.work_ids("Naruto").unwrap(),
        strings(&["a0", "b0", "a1", "b1"])
    );
}

#[test]
fn the_kind_decides_the_wallhaven_categories() {
    let env = Env::new();
    let cfg = config(vec![
        work("One Piece", Kind::Anime, &[1], 1, 3),
        work("Elden Ring", Kind::Game, &[2], 1, 3),
        work("Nature", Kind::Theme, &[3], 1, 3),
        work("Découverte", Kind::Discovery, &[], 1, 3),
    ]);
    let mut api = FakeSource::new();

    run(&env, &cfg, &mut api);

    let categories: BTreeSet<(Option<String>, String)> = api.category_calls.into_iter().collect();
    let expected: BTreeSet<(Option<String>, String)> = [
        (Some("id:1"), "110"),
        (Some("id:2"), "110"),
        (Some("id:3"), "100"),
        (None, "010"),
    ]
    .into_iter()
    .map(|(q, c)| (q.map(String::from), c.to_string()))
    .collect();
    assert_eq!(categories, expected);
}

#[test]
fn the_monthly_toplist_is_read_three_pages_at_most() {
    let env = Env::new();
    let cfg = config(vec![work("One Piece", Kind::Anime, &[1], 30, 30)]);
    let mut api = FakeSource::new();
    for i in 0..12 {
        api.add(
            &format!("t{i:02}"),
            Wall {
                query: Some("id:1"),
                tag_ids: &[1],
                favorites: 100 - i,
                toplist: true,
                ..Wall::default()
            },
        );
    }

    run(&env, &cfg, &mut api);

    let toplist_pages: Vec<u32> = api
        .search_calls
        .iter()
        .filter(|(_, sorting, _)| *sorting == Sorting::Toplist)
        .map(|(_, _, page)| *page)
        .collect();
    assert_eq!(toplist_pages, vec![1, 2, 3]);
    // The fourth page still comes, from the all-time favourites.
    assert_eq!(env.on_disk().len(), 12);
}

#[test]
fn a_refusal_is_checked_again_for_another_work_without_asking_wallhaven() {
    let env = Env::new();
    // Found while filling One Piece, but it only carries Hololive's tag.
    let cfg = config(vec![
        work("One Piece", Kind::Anime, &[1394], 1, 3),
        work("Hololive", Kind::Anime, &[777], 1, 3),
    ]);
    let mut api = FakeSource::new();
    for query in ["id:1394", "id:777"] {
        api.add(
            "holo",
            Wall {
                query: Some(query),
                tags: &["hololive"],
                tag_ids: &[777],
                ..Wall::default()
            },
        );
    }

    let (reports, lib) = run(&env, &cfg, &mut api);

    assert_eq!(reports["One Piece"].rejected, 1);
    assert_eq!(reports["Hololive"].downloaded, 1);
    assert_eq!(api.wallpaper_calls, strings(&["holo"]));
    assert_eq!(lib.file("holo").unwrap().unwrap().work, "Hololive");
}

#[test]
fn a_broken_image_is_refused_for_good() {
    let env = Env::new();
    let cfg = config(vec![
        work("One Piece", Kind::Anime, &[1394], 1, 3),
        work("Hololive", Kind::Anime, &[777], 1, 3),
    ]);
    let mut api = FakeSource::new();
    for query in ["id:1394", "id:777"] {
        let item = api.add(
            "junk",
            Wall {
                query: Some(query),
                tag_ids: &[1394, 777],
                ..Wall::default()
            },
        );
        api.images.insert(item.url, b"not an image".to_vec());
    }

    let (_, lib) = run(&env, &cfg, &mut api);
    run(&env, &cfg, &mut api);

    assert_eq!(api.download_calls.len(), 1);
    let refusal = lib.rejection("junk").unwrap().unwrap();
    assert!(
        refusal.reason.starts_with("not a valid image"),
        "{}",
        refusal.reason
    );
    assert_eq!(refusal.tag_names, None);
}

#[test]
fn a_download_that_keeps_failing_is_given_up_after_three_runs() {
    let env = Env::new();
    let cfg = config(vec![work("One Piece", Kind::Anime, &[1394], 1, 3)]);
    let mut api = FakeSource::new();
    let item = api.add(
        "flaky",
        Wall {
            query: Some("id:1394"),
            tag_ids: &[1394],
            ..Wall::default()
        },
    );
    api.images.remove(&item.url);

    for _ in 0..4 {
        run(&env, &cfg, &mut api);
    }

    assert_eq!(api.download_calls.len(), 3);
    let lib = env.open(&["One Piece"]);
    assert_eq!(
        lib.rejection("flaky").unwrap().unwrap().reason,
        "download kept failing"
    );
}

#[test]
fn partial_downloads_are_removed_before_a_run() {
    let env = Env::new();
    let cfg = config(vec![work("One Piece", Kind::Anime, &[1394], 1, 3)]);
    std::fs::write(env.images_dir.join("[One Piece] cut.png.part"), b"half").unwrap();
    std::fs::write(env.images_dir.join("my own picture.png"), b"mine").unwrap();

    run(&env, &cfg, &mut FakeSource::new());

    assert_eq!(env.on_disk(), strings(&["my own picture.png"]));
}

#[test]
fn discovery_gets_the_unused_slots_but_never_more_than_its_cap() {
    let env = Env::new();
    let cfg = config(vec![
        work("Fire Force", Kind::Anime, &[87455], 5, 10),
        work("Découverte", Kind::Discovery, &[], 2, 4),
    ]);
    let mut api = FakeSource::new();
    for i in 0..8 {
        api.add(
            &format!("d{i}"),
            Wall {
                favorites: 100 - i,
                ..Wall::default()
            },
        );
    }

    let (reports, _) = run(&env, &cfg, &mut api);

    assert_eq!(reports["Découverte"].target, 4);
    assert_eq!(reports["Découverte"].downloaded, 4);
}

#[test]
fn a_saved_cursor_alone_does_not_start_a_second_pass() {
    let env = Env::new();
    let cfg = config(vec![work("One Piece", Kind::Anime, &[1394], 3, 5)]);
    let mut api = FakeSource::new();
    for (id, favorites) in [("a", 90), ("b", 80)] {
        tagged(&mut api, id, 1394, favorites);
    }

    let (reports, _) = run(&env, &cfg, &mut api);

    // Both were downloaded and nothing was rotated out: nothing can come back, so the catalogue
    // is not searched again (the Python did, because a cursor existed).
    assert!(reports["One Piece"].exhausted);
    assert!(!reports["One Piece"].new_cycle);
    assert_eq!(api.favourite_pages(), vec![1]);
}
