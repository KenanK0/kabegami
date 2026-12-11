//! The user's own folders of pictures.

mod common;

use std::path::{Path, PathBuf};

use common::{Env, png};
use kabegami_core::library::{FileRecord, Library};
use kabegami_core::local::{id_of, is_local, named};

fn picture(path: &Path, size: (u32, u32)) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, png("mine", size.0, size.1)).unwrap();
    path.to_path_buf()
}

/// `Photos` with two wallpapers, one of them in a subfolder, and things that are not.
fn photos(env: &Env) -> Vec<(String, PathBuf)> {
    let folder = env.root.join("Photos");
    picture(&folder.join("sea.png"), (1920, 1080));
    picture(&folder.join("2026").join("tower.PNG"), (1080, 1920));
    picture(&folder.join("icon.png"), (64, 64));
    picture(&folder.join(".cache").join("hidden.png"), (1920, 1080));
    std::fs::write(folder.join("notes.txt"), b"").unwrap();
    std::fs::write(folder.join("broken.png"), b"not an image").unwrap();
    vec![("Photos".into(), folder)]
}

fn names(lib: &Library) -> Vec<String> {
    let mut names: Vec<String> = lib
        .files()
        .unwrap()
        .iter()
        .filter(|r| r.is_local())
        .map(|r| r.name().to_string())
        .collect();
    names.sort();
    names
}

fn sea(lib: &Library) -> FileRecord {
    let records = lib.files().unwrap();
    records
        .into_iter()
        .find(|r| r.name() == "sea.png")
        .expect("sea.png is there")
}

#[test]
fn a_folder_brings_its_pictures_and_follows_changes() {
    let env = Env::new();
    let mut lib = env.open(&[]);
    let folders = photos(&env);

    assert!(lib.sync_folders(&folders).unwrap());
    assert_eq!(names(&lib), ["sea.png", "tower.PNG"]);
    let record = sea(&lib);
    assert_eq!(
        (record.work.as_str(), record.size),
        ("Photos", Some((1920, 1080)))
    );
    assert!(is_local(&record.id) && !is_local("94x38z") && !is_local("local1"));
    assert!(!lib.sync_folders(&folders).unwrap(), "nothing new");

    std::fs::remove_file(folders[0].1.join("sea.png")).unwrap();
    picture(&folders[0].1.join("lake.png"), (2560, 1440));
    assert!(lib.sync_folders(&folders).unwrap());
    assert_eq!(names(&lib), ["lake.png", "tower.PNG"]);
}

#[test]
fn the_files_are_never_deleted() {
    let env = Env::new();
    let mut lib = env.open(&[]);
    let folders = photos(&env);
    lib.sync_folders(&folders).unwrap();
    let id = sea(&lib).id;
    let file = folders[0].1.join("sea.png");

    // Banned: not shown any more, the file stays.
    lib.ban(&id, Some("not my taste"), None).unwrap();
    assert!(!lib.sync_folders(&folders).unwrap());
    assert!(file.is_file() && !lib.has(&id).unwrap());
    lib.unban(&id).unwrap();
    lib.sync_folders(&folders).unwrap();
    assert!(lib.has(&id).unwrap());

    // A work of the same name that keeps nothing does not touch them either.
    assert!(lib.enforce_cap("Photos", 0).unwrap().is_empty());
    lib.reconcile(&[]).unwrap();
    lib.delete(&id).unwrap();
    assert!(file.is_file());
}

#[test]
fn a_folder_taken_off_the_list_keeps_its_favourites_for_later() {
    let env = Env::new();
    let mut lib = env.open(&[]);
    let folders = photos(&env);
    lib.sync_folders(&folders).unwrap();
    lib.set_favourite(&sea(&lib).id, true).unwrap();

    assert!(lib.sync_folders(&[]).unwrap());
    assert!(names(&lib).is_empty());
    lib.sync_folders(&folders).unwrap();
    assert!(sea(&lib).favourite);
}

#[test]
fn a_folder_out_of_reach_stays_as_it_was() {
    let env = Env::new();
    let mut lib = env.open(&[]);
    let folders = photos(&env);
    lib.sync_folders(&folders).unwrap();
    std::fs::rename(&folders[0].1, env.root.join("unplugged")).unwrap();

    assert!(!lib.sync_folders(&folders).unwrap());
    assert_eq!(names(&lib).len(), 2);
}

#[test]
fn one_folder_inside_another_counts_once() {
    let env = Env::new();
    let mut lib = env.open(&[]);
    let mut folders = photos(&env);
    let inside = folders[0].1.join("2026");
    folders.push(("2026".into(), inside));
    lib.sync_folders(&folders).unwrap();
    assert_eq!(names(&lib), ["sea.png", "tower.PNG"]);
    assert!(!lib.sync_folders(&folders).unwrap());

    // Without the outer folder, the inner one still brings its own.
    lib.sync_folders(&folders[1..]).unwrap();
    assert_eq!(names(&lib), ["tower.PNG"]);
}

#[test]
fn kabegamis_own_folder_is_left_out() {
    let env = Env::new();
    let mut lib = env.open(&["One Piece"]);
    let data = png("a", 1920, 1080);
    lib.store("One Piece", "abc123", "png", &data, "md5a")
        .unwrap();
    let outer = vec![("out".to_string(), env.root.join("out"))];
    lib.sync_folders(&outer).unwrap();
    assert!(names(&lib).is_empty());
}

#[test]
fn folders_get_distinct_names() {
    let folders = ["C:/a/Photos", "D:/photos", "D:/Frieren"].map(PathBuf::from);
    let names: Vec<String> = named(&folders, &["Frieren".into()])
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["Photos", "photos (2)", "Frieren (2)"]);
}

#[test]
fn an_id_follows_the_path_whatever_its_case() {
    assert_eq!(
        id_of(Path::new("C:/A/b.png")),
        id_of(Path::new("c:/a/B.PNG"))
    );
}
