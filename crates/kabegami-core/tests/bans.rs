//! Bans, the tags kept for each wallpaper, the suggestion of tags to block, and thumbnails.

mod common;

use std::collections::HashSet;

use common::{Env, FakeSource, Wall, config, full_hd, strings, work};
use kabegami_core::filters::Blocklist;
use kabegami_core::library::{BANNED, Library};
use kabegami_core::settings::Kind;
use kabegami_core::suggest::{SUGGEST_AFTER, Suggestion, tag_to_block};
use kabegami_core::thumbs;

fn put(lib: &mut Library, id: &str, tags: &[(&str, u32)]) {
    lib.store("One Piece", id, "png", &full_hd(id), &format!("md5-{id}"))
        .unwrap();
    let names: Vec<String> = tags.iter().map(|(n, _)| n.to_string()).collect();
    let ids: Vec<u32> = tags.iter().map(|(_, i)| *i).collect();
    lib.set_tags(id, &names, &ids).unwrap();
}

#[test]
fn a_downloaded_wallpaper_keeps_its_tags() {
    let env = Env::new();
    let cfg = config(vec![work("One Piece", Kind::Anime, &[1394], 1, 3)]);
    let mut api = FakeSource::new();
    api.add(
        "w1",
        Wall {
            query: Some("id:1394"),
            tags: &["one piece", "luffy"],
            tag_ids: &[1394, 42],
            ..Wall::default()
        },
    );

    let (_, lib) = common::run(&env, &cfg, &mut api);

    assert_eq!(
        lib.tags_of("w1").unwrap(),
        Some(strings(&["luffy", "one piece"]))
    );
}

#[test]
fn a_banned_wallpaper_never_comes_back_even_when_another_work_would_take_it() {
    let env = Env::new();
    // It carries both works' tags: One Piece takes it first, then the user bans it.
    let cfg = config(vec![
        work("One Piece", Kind::Anime, &[1394], 1, 3),
        work("Hololive", Kind::Anime, &[777], 1, 3),
    ]);
    let mut api = FakeSource::new();
    for query in ["id:1394", "id:777"] {
        api.add(
            "both",
            Wall {
                query: Some(query),
                tags: &["one piece", "hololive"],
                tag_ids: &[1394, 777],
                ..Wall::default()
            },
        );
    }
    let (_, mut lib) = common::run(&env, &cfg, &mut api);
    assert_eq!(lib.file("both").unwrap().unwrap().work, "One Piece");

    assert_eq!(
        lib.ban("both", Some("not my taste"), None).unwrap(),
        Some("[One Piece] both.png".into())
    );
    let refusal = lib.rejection("both").unwrap().unwrap();
    assert!(refusal.is_ban());
    assert_eq!(refusal.reason, format!("{BANNED}: not my taste"));
    assert_eq!(
        refusal.tag_names,
        Some(strings(&["hololive", "one piece"])),
        "the kept tags go with the ban"
    );
    drop(lib);

    let (reports, lib) = common::run(&env, &cfg, &mut api);

    assert_eq!(reports["Hololive"].downloaded, 0);
    assert!(!lib.has("both").unwrap());
    assert_eq!(api.download_calls.len(), 1, "never downloaded again");
}

#[test]
fn tags_go_with_their_wallpaper() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    put(&mut lib, "w1", &[("luffy", 42)]);
    lib.store("One Piece", "w2", "png", &full_hd("w2"), "md5-w2")
        .unwrap();

    assert_eq!(lib.tags_of("w1").unwrap(), Some(strings(&["luffy"])));
    assert_eq!(lib.tags_of("w2").unwrap(), None, "never fetched");
    lib.delete("w1").unwrap();
    assert_eq!(lib.tags_of("w1").unwrap(), None);
}

#[test]
fn tags_fetched_after_a_ban_are_added_to_it() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    lib.store("One Piece", "w1", "png", &full_hd("w1"), "md5-w1")
        .unwrap();
    lib.ban("w1", None, None).unwrap();
    assert_eq!(lib.rejection("w1").unwrap().unwrap().tag_names, None);

    assert!(
        lib.add_ban_tags("w1", &strings(&["swimsuit"]), &[9])
            .unwrap()
    );

    let refusal = lib.rejection("w1").unwrap().unwrap();
    assert_eq!(
        (refusal.reason.as_str(), refusal.tag_names),
        (BANNED, Some(strings(&["swimsuit"])))
    );
    assert!(
        !lib.add_ban_tags("never-banned", &strings(&["x"]), &[1])
            .unwrap()
    );
}

#[test]
fn a_tag_shared_by_three_bans_is_suggested_unless_it_should_not_be() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    for id in ["a", "b", "c"] {
        put(
            &mut lib,
            id,
            &[("one piece", 1394), ("beach", 500), ("bikini", 600)],
        );
        lib.ban(id, Some("fanservice"), None).unwrap();
    }
    put(&mut lib, "d", &[("beach", 500)]); // not banned: does not count

    let counts = lib.ban_tag_counts().unwrap();
    assert_eq!(
        counts,
        vec![
            (500, "beach".into(), 3),
            (600, "bikini".into(), 3),
            (1394, "one piece".into(), 3)
        ]
    );

    let blocklist = Blocklist::compile(&["bikini"]);
    let work_tags: HashSet<u32> = [1394].into();
    let none = HashSet::new();
    assert_eq!(
        tag_to_block(&counts, blocklist.as_ref(), &work_tags, &none),
        Some(Suggestion {
            tag_id: 500,
            name: "beach".into(),
            bans: SUGGEST_AFTER
        })
    );
    let dismissed: HashSet<u32> = [500].into();
    assert_eq!(
        tag_to_block(&counts, blocklist.as_ref(), &work_tags, &dismissed),
        None
    );
    let two_bans: Vec<_> = counts.iter().map(|(i, n, _)| (*i, n.clone(), 2)).collect();
    assert_eq!(tag_to_block(&two_bans, None, &HashSet::new(), &none), None);
}

#[test]
fn a_thumbnail_is_small_and_knows_the_colours_of_its_picture() {
    let env = Env::new();
    // Mostly deep blue, with a red band covering a tenth of it.
    let picture = image::RgbImage::from_fn(1920, 1080, |x, _| {
        if x < 192 {
            image::Rgb([220, 30, 40])
        } else {
            image::Rgb([20, 40, 120])
        }
    });
    let source = env.root.join("source.png");
    picture.save(&source).unwrap();
    let dest = env.root.join("thumbs").join("p.jpg");

    let swatch = thumbs::make(&source, &dest).unwrap();

    let thumb = image::open(&dest).unwrap();
    assert_eq!((thumb.width(), thumb.height()), (thumbs::THUMB_WIDTH, 270));
    let rgb = |hex: &str| u32::from_str_radix(&hex[1..], 16).unwrap().to_be_bytes();
    let [_, r, g, b] = rgb(&swatch.dominant);
    assert!(b > r && b > g, "dominant is the blue: {}", swatch.dominant);
    let [_, r, g, b] = rgb(&swatch.vivid);
    assert!(
        r > 150 && g < 80 && b < 80,
        "vivid is the red: {}",
        swatch.vivid
    );
    assert!(!swatch.light);

    let white = image::RgbImage::from_pixel(800, 450, image::Rgb([245, 245, 240]));
    white.save(&source).unwrap();
    let swatch = thumbs::make(&source, &dest).unwrap();
    assert!(swatch.light);
    assert_eq!(
        swatch.vivid, swatch.dominant,
        "no vivid colour in a white picture"
    );
}
