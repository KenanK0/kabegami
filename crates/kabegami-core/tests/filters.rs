//! What is accepted, what is refused, and why.

mod common;

use common::{png, strings};
use kabegami_core::filters::{Blocklist, ImageRules, RuleCheck, check_image, rejection_reason};
use kabegami_core::settings::{Kind, Ratio};

fn blocklist() -> Blocklist {
    Blocklist::compile(&[
        "ass",
        "thigh",
        "thigh-highs",
        "bra",
        "swimsuit",
        "bikini",
        "breasts",
    ])
    .unwrap()
}

#[test]
fn blocklist_does_not_match_inside_other_words() {
    let block = blocklist();
    for tag in [
        "glasses",
        "tassels",
        "glass",
        "brazil",
        "kick-ass",
        "abrasion",
        "one piece",
        "bass",
        "brave",
        "thighbone",
    ] {
        assert!(!block.matches(tag), "{tag:?} should not be blocked");
    }
}

#[test]
fn blocklist_matches_whole_words_plurals_and_spacing_variants() {
    let block = blocklist();
    for tag in [
        "thighs",
        "thighs together",
        "thigh strap",
        "white thigh highs", // real Wallhaven tag, space instead of hyphen
        "big ass",
        "bra straps",
        "one-piece swimsuit",
        "school swimsuits", // plural
        "black bikinis",
        "Bikini",
        "huge breasts",
    ] {
        assert!(block.matches(tag), "{tag:?} should be blocked");
    }
}

#[test]
fn an_empty_blocklist_compiles_to_nothing() {
    assert!(Blocklist::compile::<&str>(&[]).is_none());
    assert!(Blocklist::compile(&["  "]).is_none());
}

fn reason(
    names: &[&str],
    ids: &[u32],
    kind: Kind,
    work_tags: &[u32],
    favorites: u32,
) -> Option<String> {
    let block = blocklist();
    let names = strings(names);
    rejection_reason(&RuleCheck {
        tag_names: &names,
        tag_ids: ids,
        kind,
        work_tags,
        favorites: Some(favorites),
        min_favorites: 5,
        blocklist: Some(&block),
    })
}

/// An anime wallpaper of One Piece (tag 1394) with 50 favourites.
fn one_piece(names: &[&str], ids: &[u32]) -> Option<String> {
    reason(names, ids, Kind::Anime, &[1394], 50)
}

#[test]
fn accepts_a_clean_wallpaper_of_the_work() {
    assert_eq!(
        one_piece(&["one piece", "monkey d. luffy", "anime"], &[1394, 7]),
        None
    );
}

#[test]
fn refuses_fanservice_tags() {
    assert_eq!(
        one_piece(&["one piece", "one-piece swimsuit"], &[1394]).as_deref(),
        Some("blocked tag 'one-piece swimsuit'")
    );
}

#[test]
fn refuses_a_wallpaper_without_the_work_tag() {
    // The old fuzzy search returned Hololive girls for "one piece".
    assert_eq!(
        one_piece(&["hololive", "beach"], &[999]).as_deref(),
        Some("missing the work's tag")
    );
}

#[test]
fn screenshots_refused_for_anime_and_discovery_but_kept_for_games() {
    assert_eq!(
        reason(&["screen shot"], &[1394], Kind::Anime, &[1394], 50).as_deref(),
        Some("screen shot")
    );
    assert_eq!(
        reason(&["screen shot"], &[], Kind::Discovery, &[], 50).as_deref(),
        Some("screen shot")
    );
    assert_eq!(
        reason(
            &["screen shot", "ghost of tsushima"],
            &[1394],
            Kind::Game,
            &[1394],
            50
        ),
        None
    );
}

#[test]
fn upscaled_refused_everywhere() {
    assert_eq!(
        reason(&["upscaled"], &[1394], Kind::Game, &[1394], 50).as_deref(),
        Some("upscaled")
    );
}

#[test]
fn discovery_needs_no_work_tag() {
    assert_eq!(
        reason(&["anime", "sky"], &[5], Kind::Discovery, &[], 50),
        None
    );
}

#[test]
fn favorites_threshold() {
    assert_eq!(
        reason(&["one piece"], &[1394], Kind::Anime, &[1394], 4).as_deref(),
        Some("fewer than 5 favorites")
    );
    assert_eq!(
        reason(&["one piece"], &[1394], Kind::Anime, &[1394], 5),
        None
    );
}

fn rules() -> ImageRules {
    ImageRules {
        min_width: 1920,
        min_height: 1080,
        ratios: vec![Ratio::new(16, 9)],
        tolerance: 0.02,
    }
}

#[test]
fn check_image_accepts_16_9_full_hd_and_4k() {
    let check = check_image(&png("a", 1920, 1080), &rules());
    assert_eq!((check.problem, check.size), (None, Some((1920, 1080))));
    assert_eq!(check_image(&png("b", 3840, 2160), &rules()).problem, None);
}

#[test]
fn check_image_refuses_bad_sizes() {
    for ((w, h), expected) in [
        ((1080, 1920), "too small"),
        ((1280, 720), "too small"),
        ((2560, 1080), "wrong aspect ratio"),
        ((1920, 1200), "wrong aspect ratio"),
    ] {
        let problem = check_image(&png("c", w, h), &rules())
            .problem
            .unwrap_or_default();
        assert!(
            problem.starts_with(expected),
            "{w}x{h}: got {problem:?}, expected {expected:?}"
        );
    }
}

#[test]
fn check_image_refuses_non_images() {
    let check = check_image(b"<html>error page</html>", &rules());
    assert!(
        check
            .problem
            .unwrap_or_default()
            .starts_with("not a valid image")
    );
    assert_eq!(check.size, None);
}
