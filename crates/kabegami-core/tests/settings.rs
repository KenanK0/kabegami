//! Settings validation and the file names derived from work names.

use kabegami_core::library::{parse_filename, sanitize_for_windows, work_filename};
use kabegami_core::settings::{Defaults, EngineConfig, Kind, Ratio, SettingsError, Work};

fn work(name: &str, kind: Kind, tags: &[u32], per_run: u32, cap: u32) -> Work {
    Work {
        name: name.into(),
        kind,
        tags: tags.to_vec(),
        per_run,
        cap,
    }
}

fn config(works: Vec<Work>) -> EngineConfig {
    EngineConfig {
        works,
        ..EngineConfig::default()
    }
}

#[test]
fn a_usable_config_has_no_error() {
    let cfg = config(vec![
        work("One Piece", Kind::Anime, &[1394], 5, 30),
        work("Découverte", Kind::Discovery, &[], 5, 30),
    ]);
    assert_eq!(cfg.validate(), vec![]);
}

#[test]
fn every_problem_is_reported_at_once() {
    let cfg = EngineConfig {
        defaults: Defaults {
            min_width: 0,
            ratios: vec![],
            ..Defaults::default()
        },
        blocklist: vec![],
        works: vec![
            work(" ", Kind::Anime, &[1], 5, 30),
            work("Naruto", Kind::Anime, &[], 5, 30),
            work("Elden Ring", Kind::Game, &[2], 0, 30),
            work("GTA", Kind::Game, &[3], 10, 4),
            work("D1", Kind::Discovery, &[9], 5, 30),
            work("D2", Kind::Discovery, &[], 5, 30),
        ],
    };
    assert_eq!(
        cfg.validate(),
        vec![
            SettingsError::ZeroResolution,
            SettingsError::NoRatio,
            SettingsError::EmptyName,
            SettingsError::NoTags("Naruto".into()),
            SettingsError::Zero {
                work: "Elden Ring".into(),
                field: "per_run"
            },
            SettingsError::CapBelowPerRun("GTA".into()),
            SettingsError::DiscoveryWithTags("D1".into()),
            SettingsError::SeveralDiscoveries,
        ]
    );
}

#[test]
fn names_that_would_share_files_are_duplicates() {
    // Both become "[Re_Zero] <id>.<ext>"; case does not matter on Windows either.
    let cfg = config(vec![
        work("Re:Zero", Kind::Anime, &[1], 5, 30),
        work("re_zero", Kind::Anime, &[2], 5, 30),
    ]);
    assert_eq!(
        cfg.validate(),
        vec![SettingsError::DuplicateName("re_zero".into())]
    );
    let cfg = config(vec![work("A", Kind::Anime, &[1], 5, 30)]);
    let ratios = EngineConfig {
        defaults: Defaults {
            ratios: vec![Ratio::new(16, 0)],
            ..Defaults::default()
        },
        ..cfg
    };
    assert_eq!(ratios.validate(), vec![SettingsError::ZeroRatio]);
}

#[test]
fn work_names_become_safe_file_names() {
    assert_eq!(
        sanitize_for_windows("Re:Zero / Season 2?"),
        "Re_Zero _ Season 2_"
    );
    assert_eq!(
        sanitize_for_windows("Fate [Stay Night]"),
        "Fate (Stay Night)"
    );
    assert_eq!(sanitize_for_windows("  "), "Wallpaper");
    assert_eq!(sanitize_for_windows(&"a".repeat(200)).chars().count(), 80);
    // Reserved device names and trailing dots are harmless here: the name sits inside brackets.
    assert_eq!(work_filename("CON", "abc123", "PNG"), "[CON] abc123.png");
    assert_eq!(
        work_filename("Mr. Robot.", "abc123", ".jpg"),
        "[Mr. Robot.] abc123.jpg"
    );
}

#[test]
fn file_names_parse_back() {
    let name = work_filename("Ghost of Yōtei", "x8k2p1", "jpg");
    assert_eq!(
        parse_filename(&name),
        Some(("Ghost of Yōtei".into(), "x8k2p1".into(), "jpg".into()))
    );
    assert_eq!(parse_filename("my own picture.jpg"), None);
    assert_eq!(parse_filename("[One Piece] abc.png.part"), None);
}

#[test]
fn a_new_user_starts_with_the_strict_filter() {
    let settings = kabegami_core::settings::AppSettings::default();
    assert_eq!(settings.engine.blocklist.len(), 25);
    assert!(settings.engine.blocklist.contains(&"bikini".to_string()));
    assert!(!settings.setup_pending);
}

#[test]
fn settings_saved_before_the_first_run_screen_are_past_it() {
    // A step 4 settings file: no language, no setup flag, the user's own blocklist.
    let json = r#"{"engine": {"blocklist": ["bikini"], "works": []}, "start_with_system": true}"#;
    let settings: kabegami_core::settings::AppSettings = serde_json::from_str(json).unwrap();
    assert!(!settings.setup_pending);
    assert_eq!(settings.language, None);
    assert_eq!(
        settings.engine.blocklist,
        ["bikini"],
        "the user's list is kept as is"
    );
}

#[test]
fn the_strict_filter_is_the_fetchers_own() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../legacy/config.yaml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    let legacy =
        kabegami_core::legacy_import::LegacyConfig::parse(&text, std::path::Path::new("."))
            .unwrap();
    assert_eq!(
        legacy.config.blocklist,
        kabegami_core::settings::STRICT_BLOCKLIST.map(String::from)
    );
}

#[test]
fn a_big_screen_asks_for_bigger_pictures() {
    use kabegami_core::settings::min_resolution;
    assert_eq!(min_resolution(&[]), (1920, 1080));
    assert_eq!(min_resolution(&[(1920, 1080), (1366, 768)]), (1920, 1080));
    assert_eq!(min_resolution(&[(1920, 1080), (3840, 2160)]), (2560, 1440));
    assert_eq!(min_resolution(&[(1440, 2560)]), (2560, 1440));
    assert_eq!(min_resolution(&[(2560, 1080)]), (1920, 1080));
}
