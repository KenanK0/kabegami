//! Finding Wallhaven tags by name: the website's page first, the API as a fallback.

mod common;

use common::{FakeSource, Wall};
use kabegami_core::tag_search::{self, TagHit};

const PAGE: &str = include_str!("fixtures/tag_search_frieren.html");

fn names(hits: &[TagHit]) -> Vec<&str> {
    hits.iter().map(|h| h.name.as_str()).collect()
}

#[test]
fn the_website_page_gives_each_tag_with_its_category_and_size() {
    let hits = tag_search::parse_page(PAGE);
    let frieren = hits
        .iter()
        .find(|h| h.id == 148110)
        .expect("Frieren is listed");
    assert_eq!(frieren.name, "Frieren");
    assert_eq!(frieren.category, ["Anime & Manga", "Characters"]);
    assert_eq!(frieren.wallpapers, Some(834));
    let series = hits.iter().find(|h| h.id == 117482).unwrap();
    assert_eq!(
        series.wallpapers,
        Some(1377),
        "thousands separators are read"
    );
}

#[test]
fn only_sfw_tags_with_wallpapers_are_offered() {
    let hits = tag_search::parse_page(PAGE);
    assert!(
        !hits.iter().any(|h| h.id == 999001),
        "a sketchy tag is never offered"
    );
    assert!(
        !hits.iter().any(|h| h.id == 152095),
        "a tag without wallpapers brings nothing"
    );
    assert_eq!(hits.len(), 3);
}

#[test]
fn the_exact_name_comes_first_then_the_biggest_tags() {
    let hits = tag_search::rank("frieren", tag_search::parse_page(PAGE));
    assert_eq!(
        names(&hits),
        ["Frieren", "Sousou No Frieren", "Lawine (Sousou no Frieren)"]
    );
}

#[test]
fn the_page_is_used_when_it_lists_tags() {
    let mut source = FakeSource::new();
    source.tag_page = Some(PAGE.into());
    let hits = tag_search::find(&mut source, "  Frieren ").unwrap();
    assert_eq!(hits[0].id, 148110);
    assert!(source.search_calls.is_empty(), "no API search needed");
}

#[test]
fn without_a_page_the_tags_of_a_text_search_are_ranked_by_frequency() {
    let mut source = FakeSource::new();
    source.page_size = 24;
    let walls: [(&str, &[&str], &[u32]); 4] = [
        (
            "a1",
            &["frieren", "fern (sousou no frieren)", "forest"],
            &[148110, 148650, 7],
        ),
        (
            "a2",
            &["frieren", "fern (sousou no frieren)"],
            &[148110, 148650],
        ),
        ("a3", &["frieren", "sky"], &[148110, 9]),
        ("a4", &["frieren", "forest"], &[148110, 7]),
    ];
    for (id, tags, tag_ids) in walls {
        source.add(
            id,
            Wall {
                query: Some("frieren"),
                tags,
                tag_ids,
                ..Wall::default()
            },
        );
    }
    let hits = tag_search::find(&mut source, "frieren").unwrap();
    // "sky" came up once and does not match the name: noise. Ties go by name.
    let found: Vec<(u32, Option<u32>)> = hits.iter().map(|h| (h.id, h.sampled)).collect();
    assert_eq!(found, [(148110, Some(4)), (148650, Some(2)), (7, Some(2))]);
}

#[test]
fn an_empty_query_asks_nothing() {
    let mut source = FakeSource::new();
    assert!(tag_search::find(&mut source, "   ").unwrap().is_empty());
    assert_eq!(source.calls, 0);
}

#[test]
fn names_with_every_word_typed_come_before_bigger_partial_matches() {
    let hit = |id, name: &str, wallpapers| TagHit {
        id,
        name: name.into(),
        category: Vec::new(),
        wallpapers: Some(wallpapers),
        sampled: None,
    };
    let hits = vec![
        hit(72727, "nose ring", 4516),
        hit(130982, "Ranni (Elden Ring)", 145),
        hit(108698, "Elden Ring", 1046),
        hit(142058, "Elden Ring: Shadow of the Erdtree", 124),
    ];
    let ranked = tag_search::rank("elden ring", hits);
    assert_eq!(
        names(&ranked),
        [
            "Elden Ring",
            "Ranni (Elden Ring)",
            "Elden Ring: Shadow of the Erdtree",
            "nose ring"
        ]
    );
}
