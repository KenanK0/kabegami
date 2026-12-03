//! Starter packs: the works a new user can start with, picked on the first run.
//!
//! Each pack is a JSON file in `packs/`, built into the program. Anime and Video games come from
//! the fetcher's own list; the theme packs use Wallhaven's biggest tags for their subject.

use serde::{Deserialize, Serialize};

use crate::settings::{Defaults, Kind, Work};

const SOURCES: [&str; 6] = [
    include_str!("../packs/anime.json"),
    include_str!("../packs/games.json"),
    include_str!("../packs/nature.json"),
    include_str!("../packs/space.json"),
    include_str!("../packs/cities.json"),
    include_str!("../packs/minimal.json"),
];

/// A text in French and English.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Localized {
    pub fr: String,
    pub en: String,
}

impl Localized {
    /// The text in `lang` (`fr` or `en`); English for any other language.
    pub fn get(&self, lang: &str) -> &str {
        if lang.starts_with("fr") {
            &self.fr
        } else {
            &self.en
        }
    }
}

/// A name that is the same in every language (a series' title), or translated (a theme).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Name {
    Same(String),
    Translated(Localized),
}

impl Name {
    pub fn get(&self, lang: &str) -> &str {
        match self {
            Name::Same(name) => name,
            Name::Translated(names) => names.get(lang),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackWork {
    pub name: Name,
    pub kind: Kind,
    pub tags: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pack {
    pub id: String,
    pub name: Localized,
    pub about: Localized,
    pub works: Vec<PackWork>,
    /// Wallhaven ids of a few wallpapers the pack brings, shown on the first run. Each was
    /// checked with `examples/preview.rs` against the strict filter, and looked at.
    #[serde(default)]
    pub samples: Vec<String>,
}

impl Pack {
    /// The pack's works, named in `lang`, with the user's defaults.
    pub fn works_in(&self, lang: &str, defaults: &Defaults) -> Vec<Work> {
        self.works
            .iter()
            .map(|work| Work {
                name: work.name.get(lang).to_string(),
                kind: work.kind,
                tags: work.tags.clone(),
                per_run: defaults.per_run,
                cap: defaults.cap,
            })
            .collect()
    }
}

/// Every starter pack, in the order they are offered.
pub fn all() -> Vec<Pack> {
    SOURCES
        .iter()
        .map(|json| serde_json::from_str(json).expect("the starter packs are valid"))
        .collect()
}

/// The works of the chosen packs, in pack order, without the same name twice.
pub fn works_of(ids: &[String], lang: &str, defaults: &Defaults) -> Vec<Work> {
    let mut works: Vec<Work> = Vec::new();
    for pack in all().iter().filter(|p| ids.contains(&p.id)) {
        for work in pack.works_in(lang, defaults) {
            if !works
                .iter()
                .any(|w| w.name.eq_ignore_ascii_case(&work.name))
            {
                works.push(work);
            }
        }
    }
    works
}
