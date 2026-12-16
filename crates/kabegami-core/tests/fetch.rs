//! Download runs: quotas, refusals, cycles and the cap.

mod common;

use common::{Env, FakeSource, Wall, anime, config, run, strings, try_run, work};
use kabegami_core::fetch::{CancelFlag, FetchError, Fetcher};
use kabegami_core::settings::Kind;

const OP: Option<&str> = Some("id:1394");

#[test]
fn downloads_per_run_quota_with_the_new_names() {
    let env = Env::new();
    let cfg = config(vec![work("One Piece", Kind::Anime, &[1394], 2, 3)]);
    let mut api = FakeSource::new();
    for i in 0..5 {
        api.add(
            &format!("op{i}"),
            Wall {
                query: OP,
                tag_ids: &[1394],
                favorites: 100 - i,
                ..Wall::default()
            },
        );
    }

    let (reports, lib) = run(&env, &cfg, &mut api);

    assert_eq!(reports["One Piece"].downloaded, 2);
    assert_eq!(
        env.on_disk(),
        strings(&["[One Piece] op0.png", "[One Piece] op1.png"])
    );
    assert_eq!(
        lib.file_ids().unwrap().into_iter().collect::<Vec<_>>(),
        strings(&["op0", "op1"])
    );
}

#[test]
fn toplist_comes_before_all_time_favourites() {
    let env = Env::new();
    let cfg = config(vec![work("One Piece", Kind::Anime, &[1394], 1, 3)]);
    let mut api = FakeSource::new();
    api.add(
        "classic",
        Wall {
            query: OP,
            tag_ids: &[1394],
            favorites: 900,
            ..Wall::default()
        },
    );
    api.add(
        "fresh",
        Wall {
            query: OP,
            tag_ids: &[1394],
            favorites: 40,
            toplist: true,
            ..Wall::default()
        },
    );

    run(&env, &cfg, &mut api);

    assert_eq!(env.on_disk(), strings(&["[One Piece] fresh.png"]));
}

#[test]
fn refused_wallpapers_are_not_checked_twice() {
    let env = Env::new();
    let cfg = config(vec![work("One Piece", Kind::Anime, &[1394], 1, 5)]);
    let mut api = FakeSource::new();
    api.add(
        "swim",
        Wall {
            query: OP,
            tags: &["bikini"],
            tag_ids: &[1394],
            favorites: 99,
            ..Wall::default()
        },
    );
    api.add(
        "ok1",
        Wall {
            query: OP,
            tag_ids: &[1394],
            favorites: 50,
            ..Wall::default()
        },
    );
    api.add(
        "ok2",
        Wall {
            query: OP,
            tag_ids: &[1394],
            favorites: 40,
            ..Wall::default()
        },
    );

    let (reports, _) = run(&env, &cfg, &mut api);
    assert_eq!(reports["One Piece"].rejected, 1);
    run(&env, &cfg, &mut api);

    assert_eq!(
        api.wallpaper_calls
            .iter()
            .filter(|id| *id == "swim")
            .count(),
        1
    );
    assert_eq!(
        env.on_disk(),
        strings(&["[One Piece] ok1.png", "[One Piece] ok2.png"])
    );
}

#[test]
fn bad_images_are_refused() {
    let env = Env::new();
    let cfg = config(vec![work("One Piece", Kind::Anime, &[1394], 1, 3)]);
    let mut api = FakeSource::new();
    api.add(
        "phone",
        Wall {
            query: OP,
            tag_ids: &[1394],
            favorites: 99,
            size: (1080, 1920),
            ..Wall::default()
        },
    );
    api.add(
        "good",
        Wall {
            query: OP,
            tag_ids: &[1394],
            favorites: 50,
            ..Wall::default()
        },
    );

    run(&env, &cfg, &mut api);

    assert_eq!(env.on_disk(), strings(&["[One Piece] good.png"]));
}

#[test]
fn a_wallpaper_shared_by_two_works_is_downloaded_once() {
    let env = Env::new();
    let cfg = config(vec![
        work("Cyberpunk 2077", Kind::Game, &[2908], 2, 3),
        anime("Edgerunners", &[136548]),
    ]);
    let mut api = FakeSource::new();
    api.add(
        "shared",
        Wall {
            query: Some("id:2908"),
            tag_ids: &[2908, 136548],
            favorites: 99,
            ..Wall::default()
        },
    );
    api.add(
        "shared",
        Wall {
            query: Some("id:136548"),
            tag_ids: &[2908, 136548],
            favorites: 99,
            ..Wall::default()
        },
    );
    api.add(
        "cp",
        Wall {
            query: Some("id:2908"),
            tag_ids: &[2908],
            favorites: 50,
            ..Wall::default()
        },
    );
    api.add(
        "er",
        Wall {
            query: Some("id:136548"),
            tag_ids: &[136548],
            favorites: 50,
            ..Wall::default()
        },
    );

    run(&env, &cfg, &mut api);

    assert_eq!(
        env.on_disk(),
        strings(&[
            "[Cyberpunk 2077] cp.png",
            "[Cyberpunk 2077] shared.png",
            "[Edgerunners] er.png"
        ])
    );
}

#[test]
fn identical_bytes_under_another_id_are_skipped() {
    let env = Env::new();
    let cfg = config(vec![work("One Piece", Kind::Anime, &[1394], 2, 3)]);
    let mut api = FakeSource::new();
    api.add(
        "orig",
        Wall {
            query: OP,
            tag_ids: &[1394],
            favorites: 99,
            image_seed: Some("same"),
            ..Wall::default()
        },
    );
    api.add(
        "reupload",
        Wall {
            query: OP,
            tag_ids: &[1394],
            favorites: 90,
            image_seed: Some("same"),
            ..Wall::default()
        },
    );
    api.add(
        "other",
        Wall {
            query: OP,
            tag_ids: &[1394],
            favorites: 80,
            ..Wall::default()
        },
    );

    run(&env, &cfg, &mut api);

    assert_eq!(
        env.on_disk(),
        strings(&["[One Piece] orig.png", "[One Piece] other.png"])
    );
}

#[test]
fn rotation_keeps_the_cap_and_removes_the_oldest() {
    let env = Env::new();
    let cfg = config(vec![work("One Piece", Kind::Anime, &[1394], 2, 3)]);
    let mut api = FakeSource::new();
    for i in 0..6 {
        api.add(
            &format!("op{i}"),
            Wall {
                query: OP,
                tag_ids: &[1394],
                favorites: 100 - i,
                ..Wall::default()
            },
        );
    }

    run(&env, &cfg, &mut api); // op0, op1
    let (_, lib) = run(&env, &cfg, &mut api); // op2, op3 -> 4 files, cap 3 drops op0

    assert_eq!(
        env.on_disk(),
        strings(&[
            "[One Piece] op1.png",
            "[One Piece] op2.png",
            "[One Piece] op3.png"
        ])
    );
    assert_eq!(lib.count("One Piece").unwrap(), 3);
}

#[test]
fn cursor_resumes_deep_pages() {
    let env = Env::new();
    let cfg = config(vec![work("One Piece", Kind::Anime, &[1394], 4, 50)]);
    let mut api = FakeSource::new();
    for i in 0..9 {
        // 3 pages of 3
        api.add(
            &format!("op{i}"),
            Wall {
                query: OP,
                tag_ids: &[1394],
                favorites: 100 - i,
                ..Wall::default()
            },
        );
    }

    run(&env, &cfg, &mut api);
    api.search_calls.clear();
    run(&env, &cfg, &mut api);

    assert_eq!(
        api.favourite_pages()[0],
        2,
        "resumed where run 1 stopped, not from page 1"
    );
}

#[test]
fn low_favourites_end_the_catalogue() {
    let env = Env::new();
    let cfg = config(vec![work("One Piece", Kind::Anime, &[1394], 3, 3)]);
    let mut api = FakeSource::new();
    api.add(
        "good",
        Wall {
            query: OP,
            tag_ids: &[1394],
            favorites: 50,
            ..Wall::default()
        },
    );
    api.add(
        "meh",
        Wall {
            query: OP,
            tag_ids: &[1394],
            favorites: 2,
            ..Wall::default()
        },
    );

    let (reports, _) = run(&env, &cfg, &mut api);

    assert_eq!(env.on_disk(), strings(&["[One Piece] good.png"]));
    assert!(reports["One Piece"].exhausted);
}

#[test]
fn exhausted_work_gives_its_slots_to_discovery() {
    let env = Env::new();
    let cfg = config(vec![
        anime("Fire Force", &[87455]),
        work("Découverte", Kind::Discovery, &[], 2, 10),
    ]);
    let mut api = FakeSource::new();
    for i in 0..6 {
        api.add(
            &format!("d{i}"),
            Wall {
                query: None,
                tags: &["anime", "sky"],
                favorites: 100 - i,
                ..Wall::default()
            },
        );
    }

    let (reports, _) = run(&env, &cfg, &mut api);

    assert!(reports["Fire Force"].exhausted);
    assert_eq!(reports["Découverte"].target, 4);
    assert_eq!(reports["Découverte"].downloaded, 4);
}

#[test]
fn a_new_cycle_brings_rotated_images_back_once_everything_was_seen() {
    let env = Env::new();
    let cfg = config(vec![work("Ghost", Kind::Game, &[1], 2, 2)]);
    let mut api = FakeSource::new();
    for id in ["a", "b", "c"] {
        api.add(
            id,
            Wall {
                query: Some("id:1"),
                tag_ids: &[1],
                favorites: 50,
                ..Wall::default()
            },
        );
    }

    run(&env, &cfg, &mut api); // a, b
    let (reports, _) = run(&env, &cfg, &mut api); // c, then the catalogue is exhausted; cap drops a
    assert_eq!(reports["Ghost"].downloaded, 1);
    assert!(reports["Ghost"].exhausted);
    assert_eq!(env.on_disk(), strings(&["[Ghost] b.png", "[Ghost] c.png"]));

    let (reports, _) = run(&env, &cfg, &mut api); // new cycle: a may come back
    assert!(reports["Ghost"].new_cycle);
    assert!(env.on_disk().contains(&"[Ghost] a.png".to_string()));
    assert_eq!(env.on_disk().len(), 2);
}

#[test]
fn an_api_failure_on_one_work_does_not_stop_the_others() {
    let env = Env::new();
    let cfg = config(vec![anime("Broken", &[1]), anime("Fine", &[2])]);
    let mut api = FakeSource::new();
    api.failing_queries.push("id:1".into());
    api.add(
        "ok",
        Wall {
            query: Some("id:2"),
            tag_ids: &[2],
            favorites: 50,
            ..Wall::default()
        },
    );

    let (reports, _) = run(&env, &cfg, &mut api);

    assert!(reports["Broken"].error.is_some());
    assert_eq!(env.on_disk(), strings(&["[Fine] ok.png"]));
}

#[test]
fn a_stopped_run_leaves_a_consistent_state() {
    let env = Env::new();
    let cfg = config(vec![work("One Piece", Kind::Anime, &[1394], 5, 10)]);
    let mut api = FakeSource::new();
    for i in 0..5 {
        api.add(
            &format!("op{i}"),
            Wall {
                query: OP,
                tag_ids: &[1394],
                favorites: 100 - i,
                ..Wall::default()
            },
        );
    }
    let cancel = CancelFlag::new();
    api.cancel_on_download = Some((3, cancel.clone()));

    let (result, lib) = try_run(&env, &cfg, &mut api, cancel);
    assert!(matches!(result, Err(FetchError::Cancelled)));
    drop(lib);

    let lib = env.open(&["One Piece"]);
    assert_eq!(
        lib.file_ids().unwrap().into_iter().collect::<Vec<_>>(),
        strings(&["op0", "op1"])
    );
    assert_eq!(
        env.on_disk(),
        strings(&["[One Piece] op0.png", "[One Piece] op1.png"])
    );
    drop(lib);

    api.cancel_on_download = None;
    run(&env, &cfg, &mut api);
    assert_eq!(env.on_disk().len(), 5);
}

#[test]
fn a_light_run_only_freshens_the_works_that_are_full() {
    let env = Env::new();
    let full = work("Full", Kind::Anime, &[1], 5, 5);
    let growing = work("Growing", Kind::Anime, &[2], 5, 10);
    let cfg = config(vec![full, growing]);
    let mut api = FakeSource::new();
    for (tag, query) in [(1, "id:1"), (2, "id:2")] {
        for i in 0..15 {
            api.add(
                &format!("t{tag}n{i}"),
                Wall {
                    query: Some(query),
                    tag_ids: &[tag],
                    favorites: 100 - i,
                    ..Wall::default()
                },
            );
        }
    }
    let mut lib = env.open(&["Full", "Growing"]);
    let mut light = |lib: &mut _| -> Vec<u32> {
        let mut fetcher = Fetcher::new(&cfg, &mut api, lib, CancelFlag::new()).light(true);
        let reports = fetcher.run().unwrap();
        reports.iter().map(|r| r.downloaded).collect()
    };

    assert_eq!(light(&mut lib), [5, 5], "nothing yet: as usual");
    assert_eq!(light(&mut lib), [1, 5]);
    assert_eq!(light(&mut lib), [1, 1]);
    // Favourites leave room for others.
    for id in lib.work_ids("Full").unwrap() {
        lib.set_favourite(&id, true).unwrap();
    }
    assert_eq!(light(&mut lib), [5, 1]);
}

#[test]
fn a_download_keeps_who_to_credit() {
    let env = Env::new();
    let cfg = config(vec![anime("One Piece", &[1394])]);
    let mut api = FakeSource::new();
    api.add(
        "op",
        Wall {
            query: OP,
            tag_ids: &[1394],
            ..Wall::default()
        },
    );
    let (_, lib) = run(&env, &cfg, &mut api);
    let credits = lib.credits("op").unwrap().unwrap();
    assert_eq!(credits.uploader.as_deref(), Some("by-op"));
    assert_eq!(credits.source, None);
}
