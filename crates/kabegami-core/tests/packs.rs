//! The starter packs offered on the first run.

use std::collections::HashSet;

use kabegami_core::packs;
use kabegami_core::settings::{Defaults, Kind};

#[test]
fn six_packs_each_with_works() {
    let packs = packs::all();
    let ids: Vec<&str> = packs.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        ["anime", "games", "nature", "space", "cities", "minimal"]
    );
    for pack in &packs {
        assert!(!pack.works.is_empty(), "{} has works", pack.id);
        assert!(!pack.name.fr.is_empty() && !pack.about.en.is_empty());
        for work in &pack.works {
            assert_eq!(
                work.tags.is_empty(),
                work.kind == Kind::Discovery,
                "{}: only discovery has no tag",
                work.name.get("en")
            );
        }
    }
}

#[test]
fn no_two_works_share_a_name_in_either_language() {
    for lang in ["fr", "en"] {
        let mut seen = HashSet::new();
        for pack in packs::all() {
            for work in &pack.works {
                let name = work.name.get(lang).to_lowercase();
                assert!(seen.insert(name.clone()), "{name} twice in {lang}");
            }
        }
    }
}

#[test]
fn chosen_packs_become_works_named_in_the_users_language() {
    let defaults = Defaults::default();
    let ids = ["space".to_string(), "minimal".to_string()];
    let fr = packs::works_of(&ids, "fr", &defaults);
    let en = packs::works_of(&ids, "en-GB", &defaults);
    assert_eq!(fr[0].name, "Espace");
    assert_eq!(
        en.iter().map(|w| w.name.as_str()).collect::<Vec<_>>(),
        [
            "Space",
            "Planets",
            "Nebulae",
            "Galaxies",
            "Minimalism",
            "Abstract"
        ]
    );
    assert!(
        en.iter()
            .all(|w| w.kind == Kind::Theme && w.per_run == defaults.per_run)
    );
}

#[test]
fn each_pack_shows_four_wallhaven_samples() {
    for pack in packs::all() {
        assert_eq!(pack.samples.len(), 4, "{}", pack.id);
        assert!(
            pack.samples
                .iter()
                .all(|id| id.len() == 6 && id.chars().all(|c| c.is_ascii_alphanumeric()))
        );
    }
}
