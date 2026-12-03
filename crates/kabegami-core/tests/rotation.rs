//! Which wallpaper is shown next, and on which screen.

use std::collections::{BTreeMap, BTreeSet};

use kabegami_core::rotation::{Assignment, Mode, Picture, Rotation, RotationState, Screen};

fn picture(id: &str, work: &str, size: (u32, u32)) -> Picture {
    Picture {
        id: id.into(),
        work: work.into(),
        size: Some(size),
        favourite: false,
    }
}

/// `per_work` full-HD pictures for each work, named `<work><n>`.
fn collection(works: &[&str], per_work: usize) -> Vec<Picture> {
    works
        .iter()
        .flat_map(|w| (0..per_work).map(move |n| picture(&format!("{w}{n}"), w, (1920, 1080))))
        .collect()
}

fn screen(id: &str, x: i32, width: u32, height: u32) -> Screen {
    Screen {
        id: id.into(),
        x,
        y: 0,
        width,
        height,
    }
}

fn laptop() -> Vec<Screen> {
    vec![screen("laptop", 0, 1920, 1080)]
}

fn work_of<'a>(pictures: &'a [Picture], id: &str) -> &'a str {
    &pictures.iter().find(|p| p.id == id).unwrap().work
}

/// The picture ids shown on a single screen, `n` times in a row.
fn draw(rotation: &mut Rotation, pictures: &[Picture], n: usize) -> Vec<String> {
    (0..n)
        .map(|_| {
            match rotation
                .next(pictures, &laptop(), Mode::Coordinated)
                .unwrap()
            {
                Assignment::PerScreen(picks) => picks[0].1.clone(),
                Assignment::Span(_) => unreachable!(),
            }
        })
        .collect()
}

#[test]
fn every_wallpaper_is_shown_once_before_any_comes_back() {
    let pictures = collection(&["A", "B", "C", "D"], 3);
    let mut rotation = Rotation::with_seed(RotationState::default(), 1);
    let all: BTreeSet<String> = pictures.iter().map(|p| p.id.clone()).collect();

    for _ in 0..3 {
        let pass: BTreeSet<String> = draw(&mut rotation, &pictures, 12).into_iter().collect();
        assert_eq!(pass, all);
    }
}

#[test]
fn the_same_work_never_comes_twice_in_a_row() {
    for seed in 0..50 {
        // Uneven works: B and C alone could not separate A's six pictures, the order has to.
        let mut pictures = collection(&["A"], 6);
        pictures.extend(collection(&["B", "C"], 3));
        let mut rotation = Rotation::with_seed(RotationState::default(), seed);
        let shown = draw(&mut rotation, &pictures, 36);
        for pair in shown.windows(2) {
            assert_ne!(
                work_of(&pictures, &pair[0]),
                work_of(&pictures, &pair[1]),
                "seed {seed}: {shown:?}"
            );
        }
    }
}

#[test]
fn favourites_come_back_twice_as_often() {
    let mut pictures = collection(&["A", "B", "C", "D", "E"], 2);
    pictures[0].favourite = true;
    let mut rotation = Rotation::with_seed(RotationState::default(), 7);

    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for id in draw(&mut rotation, &pictures, 11 * 10) {
        *counts.entry(id).or_default() += 1;
    }

    assert_eq!(counts["A0"], 20);
    assert_eq!(counts["A1"], 10);
}

#[test]
fn new_wallpapers_join_the_current_pass_and_deleted_ones_leave_it() {
    let mut pictures = collection(&["A", "B", "C"], 2);
    let mut rotation = Rotation::with_seed(RotationState::default(), 3);
    let first = draw(&mut rotation, &pictures, 2);

    pictures.retain(|p| !first.contains(&p.id) && p.id != "C1");
    pictures.extend(collection(&["D"], 2));
    let rest: BTreeSet<String> = draw(&mut rotation, &pictures, pictures.len())
        .into_iter()
        .collect();

    let expected: BTreeSet<String> = pictures.iter().map(|p| p.id.clone()).collect();
    assert_eq!(rest, expected);
    assert!(!rest.contains("C1"));
}

#[test]
fn the_pass_survives_a_restart() {
    let pictures = collection(&["A", "B", "C"], 2);
    let mut rotation = Rotation::with_seed(RotationState::default(), 5);
    let mut shown = draw(&mut rotation, &pictures, 3);

    let saved = serde_json::to_string(rotation.state()).unwrap();
    let mut restarted = Rotation::with_seed(serde_json::from_str(&saved).unwrap(), 99);
    shown.extend(draw(&mut restarted, &pictures, 3));

    let unique: BTreeSet<&String> = shown.iter().collect();
    assert_eq!(unique.len(), 6, "{shown:?}");
}

#[test]
fn coordinated_screens_show_one_work_each_fitted_to_its_shape() {
    let mut pictures = collection(&["A", "B"], 3);
    pictures.push(picture("Awide", "A", (3440, 1440)));
    pictures.push(picture("Bwide", "B", (2560, 1080)));
    let screens = vec![
        screen("laptop", 0, 1920, 1080),
        screen("ultrawide", 1920, 3440, 1440),
    ];
    for seed in 0..30 {
        let mut rotation = Rotation::with_seed(RotationState::default(), seed);
        let mut previous_work = String::new();
        for _ in 0..8 {
            let Some(Assignment::PerScreen(picks)) =
                rotation.next(&pictures, &screens, Mode::Coordinated)
            else {
                panic!()
            };
            let (laptop_pick, wide_pick) = (&picks[0].1, &picks[1].1);
            let work = work_of(&pictures, laptop_pick).to_string();
            assert_eq!(work_of(&pictures, wide_pick), work);
            assert_ne!(laptop_pick, wide_pick);
            assert!(!laptop_pick.ends_with("wide"));
            assert_eq!(wide_pick, &format!("{work}wide"));
            assert_ne!(work, previous_work, "seed {seed}");
            previous_work = work;
        }
    }
}

#[test]
fn independent_screens_show_different_works() {
    let pictures = collection(&["A", "B", "C"], 4);
    let screens = vec![
        screen("left", 0, 1920, 1080),
        screen("right", 1920, 1920, 1080),
    ];
    for seed in 0..30 {
        let mut rotation = Rotation::with_seed(RotationState::default(), seed);
        // Three passes: the end of a pass must not leave one work for both screens.
        for round in 0..18 {
            let Some(Assignment::PerScreen(picks)) =
                rotation.next(&pictures, &screens, Mode::Independent)
            else {
                panic!()
            };
            assert_ne!(
                work_of(&pictures, &picks[0].1),
                work_of(&pictures, &picks[1].1),
                "seed {seed}, round {round}"
            );
        }
    }
}

#[test]
fn panorama_spans_one_picture_shaped_like_all_screens() {
    let mut pictures = collection(&["A", "B"], 3);
    pictures.push(picture("dual", "B", (3840, 1080)));
    let screens = vec![
        screen("left", 0, 1920, 1080),
        screen("right", 1920, 1920, 1080),
    ];
    let mut rotation = Rotation::with_seed(RotationState::default(), 4);

    assert_eq!(
        rotation.next(&pictures, &screens, Mode::Panorama),
        Some(Assignment::Span("dual".into()))
    );
}

#[test]
fn more_screens_than_pictures_still_fills_every_screen() {
    let pictures = collection(&["A"], 1);
    let screens = vec![
        screen("left", 0, 1920, 1080),
        screen("right", 1920, 1920, 1080),
    ];
    let mut rotation = Rotation::with_seed(RotationState::default(), 8);

    let Some(Assignment::PerScreen(picks)) = rotation.next(&pictures, &screens, Mode::Coordinated)
    else {
        panic!()
    };
    assert_eq!(
        picks,
        vec![("left".into(), "A0".into()), ("right".into(), "A0".into())]
    );
}

#[test]
fn nothing_to_show_gives_nothing() {
    let mut rotation = Rotation::new(RotationState::default());
    assert_eq!(rotation.next(&[], &laptop(), Mode::Coordinated), None);
    assert_eq!(
        rotation.next(&collection(&["A"], 1), &[], Mode::Coordinated),
        None
    );
}
