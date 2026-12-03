//! The engine's rules: which works to follow, how many wallpapers to fetch and keep, and the
//! minimum quality a wallpaper needs. Ported from `legacy/wallfetch/config.py`.

use serde::{Deserialize, Serialize};

/// An aspect ratio such as 16:9.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Ratio {
    pub width: u32,
    pub height: u32,
}

impl Ratio {
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    /// Wallhaven's spelling, e.g. `16x9`.
    pub fn as_param(&self) -> String {
        format!("{}x{}", self.width, self.height)
    }

    pub fn value(&self) -> f64 {
        f64::from(self.width) / f64::from(self.height)
    }
}

/// What a work is. The kind decides which Wallhaven categories are searched and whether
/// screenshots are acceptable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Anime,
    Game,
    /// A theme rather than a work: nature, space, cities…
    Theme,
    /// No tag: popular anime wallpapers of any series. Also gets the slots of exhausted works.
    Discovery,
}

impl Kind {
    /// Anime screenshots are usually blurry upscales, but photo-mode shots are often the best
    /// game wallpapers.
    pub fn allows_screenshots(self) -> bool {
        matches!(self, Kind::Game)
    }

    /// Wallhaven's `categories` flags: general, anime, people.
    pub fn categories(self) -> &'static str {
        match self {
            Kind::Anime | Kind::Game => "110",
            Kind::Theme => "100",
            Kind::Discovery => "010",
        }
    }
}

/// Settings shared by every work unless a work overrides them. Missing fields take their default,
/// so settings saved by an older version still load.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Defaults {
    /// New wallpapers per work and per run.
    pub per_run: u32,
    /// Wallpapers kept per work; the oldest are deleted beyond this.
    pub cap: u32,
    /// Wallpapers with fewer Wallhaven favourites are ignored.
    pub min_favorites: u32,
    pub min_width: u32,
    pub min_height: u32,
    /// Accepted aspect ratios: one per kind of screen the user has.
    pub ratios: Vec<Ratio>,
}

impl Default for Defaults {
    fn default() -> Self {
        Self {
            per_run: 5,
            cap: 30,
            min_favorites: 5,
            min_width: 1920,
            min_height: 1080,
            ratios: vec![Ratio::new(16, 9)],
        }
    }
}

impl Defaults {
    /// Wallhaven's `atleast` parameter, e.g. `1920x1080`.
    pub fn atleast(&self) -> String {
        format!("{}x{}", self.min_width, self.min_height)
    }
}

/// A work followed by the user (an anime, a game, a theme), or the discovery entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Work {
    pub name: String,
    pub kind: Kind,
    /// Exact Wallhaven tag ids. Several ids are interleaved. Empty for discovery.
    pub tags: Vec<u32>,
    pub per_run: u32,
    pub cap: u32,
}

impl Work {
    pub fn is_discovery(&self) -> bool {
        self.kind == Kind::Discovery
    }
}

/// Everything the fetcher needs to know.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EngineConfig {
    #[serde(default)]
    pub defaults: Defaults,
    /// A wallpaper is refused if one of its tags contains one of these as a whole word.
    #[serde(default)]
    pub blocklist: Vec<String>,
    /// In the user's order; the discovery entry is always processed last whatever its position.
    #[serde(default)]
    pub works: Vec<Work>,
}

impl EngineConfig {
    pub fn discovery(&self) -> Option<&Work> {
        self.works.iter().find(|w| w.is_discovery())
    }

    /// Every work except the discovery entry, in the user's order.
    pub fn regular_works(&self) -> impl Iterator<Item = &Work> {
        self.works.iter().filter(|w| !w.is_discovery())
    }

    pub fn work(&self, name: &str) -> Option<&Work> {
        self.works.iter().find(|w| w.name == name)
    }

    pub fn work_names(&self) -> Vec<String> {
        self.works.iter().map(|w| w.name.clone()).collect()
    }
}

/// A setting the engine cannot work with. Structured, so the interface can show it in the user's
/// language next to the field at fault; `Display` gives an English version for logs.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingsError {
    #[error("a work has no name")]
    EmptyName,
    /// Also raised when two names only differ by case or by characters Windows refuses in file
    /// names, since their files would share the same `[<name>]` prefix.
    #[error("two works are called '{0}'")]
    DuplicateName(String),
    #[error("'{0}' needs at least one Wallhaven tag")]
    NoTags(String),
    #[error("the discovery entry '{0}' takes no tag")]
    DiscoveryWithTags(String),
    #[error("only one discovery entry is allowed")]
    SeveralDiscoveries,
    #[error("'{work}': {field} must be at least 1")]
    Zero { work: String, field: &'static str },
    #[error("'{0}': the cap is smaller than the number of wallpapers fetched per run")]
    CapBelowPerRun(String),
    #[error("the minimum resolution must be at least 1x1")]
    ZeroResolution,
    #[error("at least one aspect ratio is needed")]
    NoRatio,
    #[error("an aspect ratio cannot have a zero side")]
    ZeroRatio,
}

impl EngineConfig {
    /// Every problem at once (an empty list means the settings are usable), so the interface can
    /// show them all instead of one at a time.
    pub fn validate(&self) -> Vec<SettingsError> {
        let mut errors = Vec::new();
        let d = &self.defaults;
        if d.min_width == 0 || d.min_height == 0 {
            errors.push(SettingsError::ZeroResolution);
        }
        if d.ratios.is_empty() {
            errors.push(SettingsError::NoRatio);
        }
        if d.ratios.iter().any(|r| r.width == 0 || r.height == 0) {
            errors.push(SettingsError::ZeroRatio);
        }

        let mut prefixes = std::collections::HashSet::new();
        for work in &self.works {
            let name = work.name.trim();
            if name.is_empty() {
                errors.push(SettingsError::EmptyName);
                continue;
            }
            if !prefixes.insert(crate::library::sanitize_for_windows(name).to_lowercase()) {
                errors.push(SettingsError::DuplicateName(name.to_string()));
            }
            match (work.is_discovery(), work.tags.is_empty()) {
                (false, true) => errors.push(SettingsError::NoTags(name.to_string())),
                (true, false) => errors.push(SettingsError::DiscoveryWithTags(name.to_string())),
                _ => {}
            }
            for (field, value) in [("per_run", work.per_run), ("cap", work.cap)] {
                if value == 0 {
                    errors.push(SettingsError::Zero {
                        work: name.to_string(),
                        field,
                    });
                }
            }
            if work.per_run > 0 && work.cap > 0 && work.cap < work.per_run {
                errors.push(SettingsError::CapBelowPerRun(name.to_string()));
            }
        }
        if self.works.iter().filter(|w| w.is_discovery()).count() > 1 {
            errors.push(SettingsError::SeveralDiscoveries);
        }
        errors
    }
}
