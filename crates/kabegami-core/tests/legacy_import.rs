//! Importing the Python fetcher's `config.yaml` and `state.json`.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use common::{full_hd, strings};
use kabegami_core::legacy_import::{ImportError, LegacyConfig, import};
use kabegami_core::settings::{Kind, Ratio, SettingsError};

struct Legacy {
    _dir: tempfile::TempDir,
    root: PathBuf,
    output_dir: PathBuf,
    images_dir: PathBuf,
    db_path: PathBuf,
}

impl Legacy {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let output_dir = root.join("Wallpapers");
        let images_dir = output_dir.join("all");
        std::fs::create_dir_all(&images_dir).unwrap();
        let db_path = root.join("appdata").join("library.db");
        Self {
            _dir: dir,
            root,
            output_dir,
            images_dir,
            db_path,
        }
    }

    /// A config like the user's: two works, one renamed by YAML into a number, plus discovery.
    fn config(&self) -> LegacyConfig {
        let yaml = format!(
            "output_dir: '{}'
defaults:
  per_run: 5
  cap: 30
  min_favorites: 5
  min_resolution: 1920x1080
  ratios: 16x9
blocklist:
  - Bikini
  - thigh-highs
entries:
  - name: One Piece
    kind: anime
    tags: [1394]
  - name: Naruto
    kind: anime
    tags: [78174, 541]
    aliases: [Naruto Shippuden]
    cap: 20
  - name: 86
    kind: anime
    tags: [111]
  - name: Découverte
    kind: discovery
",
            self.output_dir.display()
        );
        LegacyConfig::parse(&yaml, &self.root).unwrap()
    }

    fn put(&self, filename: &str) {
        std::fs::write(self.images_dir.join(filename), full_hd(filename)).unwrap();
    }

    fn write_state(&self, state: serde_json::Value) {
        std::fs::write(
            self.output_dir.join("state.json"),
            serde_json::to_vec_pretty(&state).unwrap(),
        )
        .unwrap();
    }
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn config_yaml_becomes_the_engine_config() {
    let legacy = Legacy::new();
    let imported = legacy.config();
    let cfg = &imported.config;

    assert_eq!(imported.images_dir, legacy.output_dir.join("all"));
    assert_eq!(cfg.blocklist, strings(&["bikini", "thigh-highs"]));
    assert_eq!(cfg.defaults.ratios, vec![Ratio::new(16, 9)]);
    assert_eq!(
        cfg.work_names(),
        strings(&["One Piece", "Naruto", "86", "Découverte"])
    );
    let naruto = cfg.work("Naruto").unwrap();
    assert_eq!(
        (naruto.tags.clone(), naruto.per_run, naruto.cap),
        (vec![78174, 541], 5, 20)
    );
    assert_eq!(cfg.discovery().unwrap().kind, Kind::Discovery);
}

#[test]
fn a_relative_output_dir_is_resolved_next_to_the_config_and_several_ratios_are_read() {
    let base = Path::new("C:/legacy");
    let yaml = "output_dir: Wallpapers\ndefaults:\n  ratios: [16x9, 21x9]\nentries:\n  - {name: A, kind: game, tags: [1]}\n";
    let imported = LegacyConfig::parse(yaml, base).unwrap();
    assert_eq!(imported.output_dir, base.join("Wallpapers"));
    assert_eq!(
        imported.config.defaults.ratios,
        vec![Ratio::new(16, 9), Ratio::new(21, 9)]
    );
}

#[test]
fn an_invalid_config_is_refused_with_every_problem() {
    let yaml = "output_dir: C:/w\nentries:\n  - {name: A, kind: anime}\n  - {name: a, kind: anime, tags: [1]}\n";
    match LegacyConfig::parse(yaml, Path::new(".")) {
        Err(ImportError::Settings(errors)) => {
            assert_eq!(
                errors,
                vec![
                    SettingsError::NoTags("A".into()),
                    SettingsError::DuplicateName("a".into())
                ]
            );
        }
        other => panic!("expected settings errors, got {other:?}"),
    }
    assert!(matches!(
        LegacyConfig::parse("entries: []", Path::new(".")),
        Err(ImportError::Config(_))
    ));
    let unknown_kind = "output_dir: C:/w\nentries:\n  - {name: A, kind: series, tags: [1]}\n";
    assert!(matches!(
        LegacyConfig::parse(unknown_kind, Path::new(".")),
        Err(ImportError::Config(_))
    ));
}

#[test]
fn state_json_is_imported_without_losing_the_rotation_order_or_the_cycle() {
    let legacy = Legacy::new();
    let cfg = legacy.config();
    for name in [
        "[One Piece] op2.png",
        "[One Piece] op1.png",
        "[Naruto] na1.png",
        "[Old Show] old1.png",
    ] {
        legacy.put(name);
    }
    let same_time = "2026-12-02T14:08:26.172+00:00";
    legacy.write_state(serde_json::json!({
        "version": 2,
        // op2 comes first in the file with the same added_at: it must stay first in the rotation.
        "files": {
            "op2": {"entry": "One Piece", "filename": "[One Piece] op2.png", "added_at": same_time, "md5": "aa"},
            "op1": {"entry": "One Piece", "filename": "[One Piece] op1.png", "added_at": same_time, "md5": "bb"},
            "na1": {"entry": "Naruto", "filename": "[Naruto] na1.png", "added_at": same_time, "md5": "cc"},
            "gone": {"entry": "Naruto", "filename": "[Naruto] gone.png", "added_at": same_time, "md5": "dd"},
            "old1": {"entry": "Old Show", "filename": "[Old Show] old1.png", "added_at": same_time, "md5": "ee"}
        },
        "seen": {"One Piece": ["op1", "op2", "op0"], "Naruto": ["na1", "gone"], "Old Show": ["old1"]},
        "cursor": {"One Piece": {"1394": 4}, "Naruto": {"78174": 2, "541": 1}, "Old Show": {"9": 3}},
        "rejected": {
            "sw1": {"reason": "blocked tag 'bikini'", "tag_names": ["one piece", "bikini"], "tag_ids": [1394, 2], "at": same_time},
            "bad1": {"reason": "not a valid image (UnidentifiedImageError)", "tag_names": null, "tag_ids": null, "at": same_time}
        }
    }));

    let (lib, report) = import(&cfg, &legacy.db_path).unwrap();

    assert_eq!(
        report.files,
        BTreeMap::from([
            ("Naruto".into(), 1),
            ("Old Show".into(), 1),
            ("One Piece".into(), 2)
        ])
    );
    assert_eq!((report.forgotten, report.adopted), (1, 0));
    assert_eq!(report.unlisted_works, strings(&["Old Show"]));
    assert_eq!(lib.work_ids("One Piece").unwrap(), strings(&["op2", "op1"]));
    assert_eq!(lib.file("op1").unwrap().unwrap().size, Some((1920, 1080)));

    // The cycle carries on: what was seen stays seen, even files deleted since.
    assert_eq!(lib.seen("One Piece").unwrap(), set(&["op0", "op1", "op2"]));
    assert_eq!(lib.seen("Naruto").unwrap(), set(&["gone", "na1"]));
    assert_eq!(lib.get_cursor("One Piece", "1394").unwrap(), 4);
    assert_eq!(lib.get_cursor("Naruto", "78174").unwrap(), 2);
    // A work no longer followed keeps its files, but not its search progress.
    assert!(lib.seen("Old Show").unwrap().is_empty());
    assert_eq!(lib.get_cursor("Old Show", "9").unwrap(), 1);

    let swim = lib.rejection("sw1").unwrap().unwrap();
    assert_eq!(
        (swim.tag_names, swim.tag_ids),
        (Some(strings(&["one piece", "bikini"])), Some(vec![1394, 2]))
    );
    let bad = lib.rejection("bad1").unwrap().unwrap();
    assert_eq!((bad.tag_names, bad.tag_ids), (None, None));
}

#[test]
fn without_state_json_the_folder_is_adopted() {
    let legacy = Legacy::new();
    let cfg = legacy.config();
    legacy.put("[One Piece] op1.png");
    legacy.put("[86] e1.png");
    legacy.put("my own picture.png");

    let (lib, report) = import(&cfg, &legacy.db_path).unwrap();

    assert_eq!(report.adopted, 2);
    assert_eq!(lib.file_ids().unwrap(), set(&["e1", "op1"]));
}

#[test]
fn the_import_runs_only_once() {
    let legacy = Legacy::new();
    let cfg = legacy.config();
    legacy.put("[One Piece] op1.png");
    drop(import(&cfg, &legacy.db_path).unwrap());

    assert!(matches!(
        import(&cfg, &legacy.db_path),
        Err(ImportError::AlreadyImported)
    ));
}

#[test]
fn an_unknown_state_version_is_refused() {
    let legacy = Legacy::new();
    let cfg = legacy.config();
    legacy.write_state(serde_json::json!({"version": 1, "downloaded": {}}));

    assert!(matches!(
        import(&cfg, &legacy.db_path),
        Err(ImportError::State(_))
    ));
}

/// Imports the real data of the machine this runs on, read-only, into a temporary database:
///
/// ```text
/// KABEGAMI_LEGACY_CONFIG=legacy/config.yaml cargo test -p kabegami-core --test legacy_import -- --ignored --nocapture
/// ```
#[test]
#[ignore = "needs the user's real config.yaml and state.json"]
fn the_real_state_imports_without_loss() {
    let config_path = std::env::var("KABEGAMI_LEGACY_CONFIG")
        .expect("set KABEGAMI_LEGACY_CONFIG to the legacy config.yaml");
    let config_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(config_path);
    let legacy = LegacyConfig::load(&config_path).unwrap();
    let tmp = tempfile::tempdir().unwrap();

    let (lib, report) = import(&legacy, &tmp.path().join("library.db")).unwrap();
    println!("{report:#?}");

    // What the Python recorded, read independently.
    let state: serde_json::Value =
        serde_json::from_slice(&std::fs::read(legacy.state_path()).unwrap()).unwrap();
    let mut expected_files: BTreeMap<String, usize> = BTreeMap::new();
    let mut missing = 0;
    for record in state["files"].as_object().unwrap().values() {
        if legacy
            .images_dir
            .join(record["filename"].as_str().unwrap())
            .is_file()
        {
            *expected_files
                .entry(record["entry"].as_str().unwrap().to_string())
                .or_default() += 1;
        } else {
            missing += 1;
        }
    }
    assert_eq!(report.files, expected_files);
    assert_eq!((report.forgotten, report.adopted), (missing, 0));

    for work in legacy.config.works.iter() {
        let seen: BTreeSet<String> = state["seen"][&work.name]
            .as_array()
            .map(|ids| {
                ids.iter()
                    .map(|id| id.as_str().unwrap().to_string())
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(
            lib.seen(&work.name).unwrap(),
            seen,
            "seen ids of {}",
            work.name
        );
        if let Some(keys) = state["cursor"][&work.name].as_object() {
            for (key, page) in keys {
                assert_eq!(
                    u64::from(lib.get_cursor(&work.name, key).unwrap()),
                    page.as_u64().unwrap(),
                    "cursor {key} of {}",
                    work.name
                );
            }
        }
    }

    let rejected = state["rejected"].as_object().unwrap();
    assert_eq!(report.rejections, rejected.len());
    for (id, python) in rejected {
        let rust = lib.rejection(id).unwrap().unwrap();
        assert_eq!(rust.reason, python["reason"].as_str().unwrap());
        let names: Option<Vec<String>> =
            serde_json::from_value(python["tag_names"].clone()).unwrap();
        assert_eq!(rust.tag_names, names, "tag names of refusal {id}");
    }
}
