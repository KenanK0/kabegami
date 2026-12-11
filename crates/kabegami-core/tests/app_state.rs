//! What the app keeps besides the files: favourites, bans, screens, history, settings.

mod common;

use std::collections::BTreeSet;

use common::{Env, full_hd, strings};
use kabegami_core::library::BANNED;
use kabegami_core::rotation::Mode;
use kabegami_core::settings::{AppSettings, EngineConfig, Ratio, SettingsError};

fn put(lib: &mut kabegami_core::library::Library, work: &str, id: &str) {
    lib.store(work, id, "png", &full_hd(id), &format!("md5-{id}"))
        .unwrap();
}

#[test]
fn favourites_are_outside_the_cap() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    for (i, id) in ["w1", "w2", "w3", "w4"].iter().enumerate() {
        put(&mut lib, "One Piece", id);
        lib.set_added_at(id, &format!("2026-01-0{}T00:00:00+00:00", i + 1))
            .unwrap();
    }
    lib.set_favourite("w1", true).unwrap();

    let removed = lib.enforce_cap("One Piece", 2).unwrap();

    assert_eq!(removed, strings(&["[One Piece] w2.png"]));
    assert!(lib.file("w1").unwrap().unwrap().favourite);
    assert_eq!(lib.count("One Piece").unwrap(), 3);
}

#[test]
fn a_banned_wallpaper_is_deleted_and_never_comes_back() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    put(&mut lib, "One Piece", "bad");

    assert_eq!(
        lib.ban("bad", None, None).unwrap(),
        Some("[One Piece] bad.png".into())
    );

    assert!(env.on_disk().is_empty());
    let refusal = lib.rejection("bad").unwrap().unwrap();
    assert_eq!((refusal.reason.as_str(), refusal.tag_names), (BANNED, None));
}

#[test]
fn screens_history_and_values_are_remembered() {
    let env = Env::new();
    let mut lib = env.open(&[]);
    lib.remember_screens(&[("laptop".into(), 1920, 1080), ("wide".into(), 3440, 1440)])
        .unwrap();
    lib.remember_screens(&[("laptop".into(), 1920, 1080)])
        .unwrap();
    let first = lib
        .record_round(&[("laptop".into(), "a".into()), ("wide".into(), "b".into())])
        .unwrap();
    let second = lib.record_round(&[("laptop".into(), "c".into())]).unwrap();
    lib.set_meta("last_fetch_at", "2026-12-03T10:26:00+00:00")
        .unwrap();
    drop(lib);

    let lib = env.open(&[]);
    assert_eq!(
        lib.screen_sizes().unwrap(),
        vec![(1920, 1080), (3440, 1440)]
    );
    assert_eq!((first, second, lib.last_round().unwrap()), (1, 2, Some(2)));
    assert_eq!(
        lib.round(1).unwrap(),
        vec![("laptop".into(), "a".into()), ("wide".into(), "b".into())]
    );
    assert_eq!(
        lib.meta("last_fetch_at").unwrap().as_deref(),
        Some("2026-12-03T10:26:00+00:00")
    );
    assert_eq!(lib.meta("nothing").unwrap(), None);
}

#[test]
fn every_screen_shape_is_searched_and_accepted() {
    let cfg = EngineConfig::default(); // 16:9
    let wide = cfg.for_screens(&[(1920, 1080), (3440, 1440), (2560, 1080)]);

    let accepted: BTreeSet<String> = wide.defaults.ratios.iter().map(Ratio::as_param).collect();
    let expected: BTreeSet<String> = ["16x9", "43x18", "21x9", "64x27"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(accepted, expected);
    // Wallhaven only knows its own list of ratios.
    assert_eq!(
        wide.search_ratios(),
        vec![Ratio::new(16, 9), Ratio::new(21, 9)]
    );
    // 1920×1200 reduces to 8:5, which Wallhaven spells 16x10.
    assert_eq!(Ratio::of(1920, 1200), Ratio::new(8, 5));
    assert_eq!(
        Ratio::of(1920, 1200).nearest_wallhaven(),
        Some(Ratio::new(16, 10))
    );
}

#[test]
fn settings_survive_a_round_trip_and_fill_in_missing_fields() {
    let env = Env::new();
    let path = env.root.join("settings.json");
    assert!(AppSettings::load(&path).unwrap().is_none());

    let mut settings = AppSettings::default();
    assert_eq!(settings.rotation.interval_minutes, 1);
    assert!(settings.rotation.transition);
    settings.rotation.mode = Mode::Independent;
    settings.save(&path).unwrap();
    assert_eq!(AppSettings::load(&path).unwrap(), Some(settings));

    std::fs::write(
        &path,
        r#"{"rotation": {"interval_minutes": 0}, "from_the_future": true}"#,
    )
    .unwrap();
    let partial = AppSettings::load(&path).unwrap().unwrap();
    assert_eq!(partial.rotation.mode, Mode::Coordinated);
    assert!(partial.start_with_system);
    assert_eq!(partial.validate(), vec![SettingsError::ZeroInterval]);
}

#[test]
fn damaged_settings_come_back_from_the_last_good_start() {
    let env = Env::new();
    let path = env.root.join("settings.json");
    assert!(AppSettings::load_or_recover(&path).unwrap().is_none());

    let mut settings = AppSettings::default();
    settings.rotation.interval_minutes = 7;
    settings.save(&path).unwrap();
    let (loaded, recovered) = AppSettings::load_or_recover(&path).unwrap().unwrap();
    assert_eq!((loaded, recovered), (settings.clone(), false));

    std::fs::write(&path, b"{ half a fi").unwrap();
    let (loaded, recovered) = AppSettings::load_or_recover(&path).unwrap().unwrap();
    assert_eq!((loaded, recovered), (settings.clone(), true));
    // Saved again, with the damaged file kept aside.
    assert_eq!(AppSettings::load(&path).unwrap(), Some(settings));
    assert!(
        common::list_dir(&env.root)
            .iter()
            .any(|n| n.starts_with("settings.json.corrupt-"))
    );
}

#[test]
fn damaged_settings_without_a_copy_start_the_first_run_again() {
    let env = Env::new();
    let path = env.root.join("settings.json");
    std::fs::write(&path, b"").unwrap();
    let (loaded, recovered) = AppSettings::load_or_recover(&path).unwrap().unwrap();
    assert!(recovered && loaded.setup_pending);
}

#[test]
fn the_filter_is_strict_unless_the_user_empties_it() {
    let env = Env::new();
    let path = env.root.join("settings.json");
    std::fs::write(&path, r#"{"engine": {"works": []}}"#).unwrap();
    let settings = AppSettings::load(&path).unwrap().unwrap();
    assert!(settings.engine.blocklist.contains(&"bikini".to_string()));

    std::fs::write(&path, r#"{"engine": {"blocklist": []}}"#).unwrap();
    let settings = AppSettings::load(&path).unwrap().unwrap();
    assert!(settings.engine.blocklist.is_empty());
}
