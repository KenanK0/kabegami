//! What the interface reads from the library: bans with their reasons, history pages, counts per
//! work, and the cache of tag searches.

mod common;

use common::{Env, full_hd};
use kabegami_core::library::Library;

fn put(lib: &mut Library, work: &str, id: &str) {
    lib.store(work, id, "png", &full_hd(id), &format!("md5-{id}"))
        .unwrap();
}

#[test]
fn bans_keep_their_reason_their_work_and_their_tags() {
    let env = Env::new();
    let mut lib = env.open(&["Frieren"]);
    put(&mut lib, "Frieren", "a1");
    put(&mut lib, "Frieren", "a2");
    let names = vec!["frieren".to_string(), "bikini".to_string()];
    lib.ban("a1", Some("fanservice"), Some((&names, &[148110, 8])))
        .unwrap();
    lib.ban("a2", None, None).unwrap();

    let bans = lib.bans().unwrap();
    assert_eq!(bans.len(), 2);
    let a1 = bans.iter().find(|b| b.id == "a1").unwrap();
    assert_eq!(a1.why.as_deref(), Some("fanservice"));
    assert_eq!(a1.work.as_deref(), Some("Frieren"));
    assert_eq!(a1.tags, ["frieren", "bikini"]);
    let a2 = bans.iter().find(|b| b.id == "a2").unwrap();
    assert_eq!(a2.why, None);
}

#[test]
fn a_lifted_ban_lets_the_wallpaper_come_back() {
    let env = Env::new();
    let mut lib = env.open(&["Frieren"]);
    put(&mut lib, "Frieren", "a1");
    lib.mark_seen("Frieren", "a1").unwrap();
    lib.ban("a1", None, None).unwrap();

    assert!(lib.unban("a1").unwrap());
    assert!(lib.rejection("a1").unwrap().is_none());
    assert!(
        !lib.is_seen("Frieren", "a1").unwrap(),
        "a search may find it again"
    );
    assert!(lib.bans().unwrap().is_empty());
    assert!(!lib.unban("a1").unwrap(), "nothing left to lift");
}

#[test]
fn only_bans_can_be_lifted() {
    let env = Env::new();
    let mut lib = env.open(&["Frieren"]);
    lib.reject("x", "upscaled", None).unwrap();
    assert!(!lib.unban("x").unwrap());
    assert!(lib.rejection("x").unwrap().is_some());
}

#[test]
fn the_history_comes_by_pages_latest_first() {
    let env = Env::new();
    let mut lib = env.open(&["Frieren"]);
    for n in 1..=5 {
        lib.record_round(&[
            ("left".into(), format!("l{n}")),
            ("right".into(), format!("r{n}")),
        ])
        .unwrap();
    }
    let first = lib.history(None, 2).unwrap();
    assert_eq!(first.iter().map(|r| r.round).collect::<Vec<_>>(), [5, 4]);
    assert_eq!(
        first[0].picks,
        [("left".into(), "l5".into()), ("right".into(), "r5".into())]
    );
    let next = lib.history(Some(4), 2).unwrap();
    assert_eq!(next.iter().map(|r| r.round).collect::<Vec<_>>(), [3, 2]);
    assert!(!next[0].shown_at.is_empty());
}

#[test]
fn each_work_counts_its_wallpapers_and_favourites() {
    let env = Env::new();
    let mut lib = env.open(&["Frieren", "Ghibli"]);
    put(&mut lib, "Frieren", "a1");
    put(&mut lib, "Frieren", "a2");
    put(&mut lib, "Ghibli", "g1");
    lib.set_favourite("a2", true).unwrap();

    let counts = lib.work_counts().unwrap();
    let frieren = counts.iter().find(|c| c.work == "Frieren").unwrap();
    assert_eq!((frieren.wallpapers, frieren.favourites), (2, 1));
    let ghibli = counts.iter().find(|c| c.work == "Ghibli").unwrap();
    assert_eq!((ghibli.wallpapers, ghibli.favourites), (1, 0));
}

#[test]
fn a_tag_search_is_kept_for_a_while_whatever_its_case() {
    let env = Env::new();
    let mut lib = env.open(&[]);
    lib.store_tag_search("  Sousou   no Frieren ", "[1]")
        .unwrap();

    let week = chrono::Duration::days(7);
    assert_eq!(
        lib.cached_tag_search("sousou no frieren", week)
            .unwrap()
            .as_deref(),
        Some("[1]")
    );
    assert_eq!(
        lib.cached_tag_search("sousou no frieren", chrono::Duration::seconds(-5))
            .unwrap(),
        None,
        "too old"
    );
}
