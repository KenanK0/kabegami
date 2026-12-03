//! The preview of a work: what a download run would take, and what it would refuse and why,
//! without downloading anything.

mod common;

use common::{Env, FakeSource, Wall, config, full_hd, work};
use kabegami_core::fetch::CancelFlag;
use kabegami_core::preview::{PreviewItem, Verdict, preview};
use kabegami_core::settings::{EngineConfig, Kind};

fn frieren() -> kabegami_core::settings::Work {
    work("Frieren", Kind::Anime, &[148110], 5, 30)
}

fn wall<'a>(tags: &'a [&'a str], tag_ids: &'a [u32], favorites: u32) -> Wall<'a> {
    Wall {
        query: Some("id:148110"),
        tags,
        tag_ids,
        favorites,
        toplist: true,
        ..Wall::default()
    }
}

fn run(
    cfg: &EngineConfig,
    api: &mut FakeSource,
    lib: Option<&kabegami_core::library::Library>,
) -> Vec<PreviewItem> {
    let mut items = Vec::new();
    let work = cfg.works[0].clone();
    preview(&work, cfg, api, lib, 18, &CancelFlag::new(), &mut |i| {
        items.push(i)
    })
    .unwrap();
    items
}

fn verdict_of<'a>(items: &'a [PreviewItem], id: &str) -> &'a Verdict {
    &items
        .iter()
        .find(|i| i.id == id)
        .expect("in the preview")
        .verdict
}

#[test]
fn each_wallpaper_gets_the_verdict_of_a_download_run() {
    let cfg = config(vec![frieren()]);
    let mut api = FakeSource::new();
    api.page_size = 24;
    api.add("good", wall(&["frieren", "forest"], &[148110, 7], 90));
    api.add("swim", wall(&["frieren", "bikini"], &[148110, 8], 80));
    api.add(
        "shot",
        wall(&["frieren", "anime screenshot"], &[148110, 9], 70),
    );
    api.add("other", wall(&["fern (sousou no frieren)"], &[148650], 60));
    api.add("few", wall(&["frieren"], &[148110], 2));

    let items = run(&cfg, &mut api, None);

    assert_eq!(*verdict_of(&items, "good"), Verdict::Accepted);
    let refused = |reason: &str| Verdict::Refused {
        reason: reason.into(),
    };
    assert_eq!(*verdict_of(&items, "swim"), refused("blocked tag 'bikini'"));
    assert_eq!(*verdict_of(&items, "shot"), refused("screen shot"));
    assert_eq!(
        *verdict_of(&items, "other"),
        refused("missing the work's tag")
    );
    assert_eq!(
        *verdict_of(&items, "few"),
        refused("fewer than 5 favorites")
    );
    assert!(
        !api.wallpaper_calls.contains(&"few".to_string()),
        "too few favourites: refused without asking for the tags"
    );
    assert!(api.download_calls.is_empty(), "a preview downloads nothing");
}

#[test]
fn what_the_collection_has_or_the_user_banned_is_shown_as_such() {
    let env = Env::new();
    let cfg = config(vec![frieren()]);
    let mut lib = env.open(&["Frieren"]);
    lib.store("Frieren", "have", "png", &full_hd("have"), "md5-have")
        .unwrap();
    lib.store("Frieren", "gone", "png", &full_hd("gone"), "md5-gone")
        .unwrap();
    lib.ban("gone", Some("not my taste"), None).unwrap();
    let mut api = FakeSource::new();
    api.page_size = 24;
    api.add("have", wall(&["frieren"], &[148110], 50));
    api.add("gone", wall(&["frieren"], &[148110], 50));

    let items = run(&cfg, &mut api, Some(&lib));

    assert_eq!(*verdict_of(&items, "have"), Verdict::InCollection);
    assert_eq!(*verdict_of(&items, "gone"), Verdict::Banned);
    assert!(api.wallpaper_calls.is_empty(), "nothing to ask Wallhaven");
}

#[test]
fn a_refusal_kept_with_its_tags_is_judged_again_for_this_work() {
    let env = Env::new();
    // Refused for Hololive (missing its tag), but fine for Frieren.
    let mut lib = env.open(&["Frieren"]);
    let names = vec!["frieren".to_string()];
    lib.reject("x1", "missing the work's tag", Some((&names, &[148110])))
        .unwrap();
    let cfg = config(vec![frieren()]);
    let mut api = FakeSource::new();
    api.add("x1", wall(&["frieren"], &[148110], 50));

    let items = run(&cfg, &mut api, Some(&lib));

    assert_eq!(*verdict_of(&items, "x1"), Verdict::Accepted);
    assert!(api.wallpaper_calls.is_empty(), "the kept tags are enough");
}

#[test]
fn the_tags_take_turns_and_the_preview_stops_at_its_size() {
    let mut cfg = config(vec![work("Frieren", Kind::Anime, &[1, 2], 5, 30)]);
    cfg.blocklist.clear();
    let mut api = FakeSource::new();
    api.page_size = 24;
    for n in 0..10 {
        for (tag, query) in [(1, "id:1"), (2, "id:2")] {
            api.add(
                &format!("t{tag}-{n}"),
                Wall {
                    query: Some(query),
                    tag_ids: &[1, 2],
                    tags: &["frieren"],
                    toplist: true,
                    ..Wall::default()
                },
            );
        }
    }
    let mut ids = Vec::new();
    let work = cfg.works[0].clone();
    let given = preview(
        &work,
        &cfg,
        &mut api,
        None,
        4,
        &CancelFlag::new(),
        &mut |i| ids.push(i.id),
    )
    .unwrap();
    assert_eq!(given, 4);
    assert_eq!(ids, ["t1-0", "t2-0", "t1-1", "t2-1"]);
}

#[test]
fn a_cancelled_preview_stops() {
    let cfg = config(vec![frieren()]);
    let mut api = FakeSource::new();
    api.add("a", wall(&["frieren"], &[148110], 50));
    let cancel = CancelFlag::new();
    cancel.cancel();
    let work = cfg.works[0].clone();
    let given = preview(&work, &cfg, &mut api, None, 18, &cancel, &mut |_| {}).unwrap();
    assert_eq!(given, 0);
    assert!(api.wallpaper_calls.is_empty());
}
