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

    /// The reduced ratio of a size: 1920×1080 gives 16:9, 3440×1440 gives 43:18.
    pub fn of(width: u32, height: u32) -> Self {
        let (mut a, mut b) = (width, height);
        while b != 0 {
            (a, b) = (b, a % b);
        }
        let gcd = a.max(1);
        Self::new(width / gcd, height / gcd)
    }

    /// Whether Wallhaven's `ratios` search parameter accepts this ratio.
    pub fn is_wallhaven(&self) -> bool {
        WALLHAVEN_RATIOS.contains(self)
    }

    /// The Wallhaven ratio closest to this one, if one is within 5 % (a 3440×1440 screen is
    /// searched as 21:9).
    pub fn nearest_wallhaven(&self) -> Option<Ratio> {
        WALLHAVEN_RATIOS
            .iter()
            .map(|r| (*r, (r.value() - self.value()).abs() / self.value()))
            .filter(|(_, gap)| *gap <= 0.05)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(r, _)| r)
    }
}

/// The only ratios Wallhaven's search understands.
pub const WALLHAVEN_RATIOS: [Ratio; 12] = [
    Ratio::new(16, 9),
    Ratio::new(16, 10),
    Ratio::new(21, 9),
    Ratio::new(32, 9),
    Ratio::new(48, 9),
    Ratio::new(9, 16),
    Ratio::new(10, 16),
    Ratio::new(9, 18),
    Ratio::new(1, 1),
    Ratio::new(3, 2),
    Ratio::new(4, 3),
    Ratio::new(5, 4),
];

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

/// The minimum resolution a new user starts with: 1440p as soon as one screen shows it, so a
/// 4K screen does not get stretched 1080p pictures. Asking for 4K would leave little choice.
pub fn min_resolution(screens: &[(u32, u32)]) -> (u32, u32) {
    let big = screens
        .iter()
        .any(|&(w, h)| w.max(h) >= 2560 && w.min(h) >= 1440);
    if big { (2560, 1440) } else { (1920, 1080) }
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

/// The blocklist a new user starts with: the fetcher's own. Editable in the settings.
pub const STRICT_BLOCKLIST: [&str; 25] = [
    "bikini",
    "swimwear",
    "swimsuit",
    "cleavage",
    "boobs",
    "breasts",
    "underboob",
    "sideboob",
    "lingerie",
    "underwear",
    "panties",
    "bra",
    "ecchi",
    "nude",
    "nudity",
    "topless",
    "ass",
    "thigh",
    "thigh-highs",
    "pantyhose",
    "stockings",
    "bunny suit",
    "bunny girl",
    "wet body",
    "wet clothing",
];

pub fn strict_blocklist() -> Vec<String> {
    STRICT_BLOCKLIST.map(String::from).to_vec()
}

/// Everything the fetcher needs to know.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EngineConfig {
    #[serde(default)]
    pub defaults: Defaults,
    /// A wallpaper is refused if one of its tags contains one of these as a whole word. Missing
    /// from the file, it is the strict one: only the user can empty it.
    #[serde(default = "strict_blocklist")]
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
    #[error("the wallpaper cannot change more often than once a minute")]
    ZeroInterval,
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

impl EngineConfig {
    /// The config used for the given screen sizes: each screen's exact ratio and its nearest
    /// Wallhaven ratio are accepted too, so every screen gets pictures of its own shape.
    pub fn for_screens(&self, sizes: &[(u32, u32)]) -> Self {
        let mut config = self.clone();
        for &(width, height) in sizes {
            if width == 0 || height == 0 {
                continue;
            }
            let exact = Ratio::of(width, height);
            for ratio in std::iter::once(exact).chain(exact.nearest_wallhaven()) {
                if !config.defaults.ratios.contains(&ratio) {
                    config.defaults.ratios.push(ratio);
                }
            }
        }
        config
    }

    /// The ratios to send to Wallhaven's search, which only knows a fixed list: the others are
    /// replaced by their nearest known ratio, or dropped.
    pub fn search_ratios(&self) -> Vec<Ratio> {
        let mut ratios = Vec::new();
        for ratio in &self.defaults.ratios {
            let searched = if ratio.is_wallhaven() {
                Some(*ratio)
            } else {
                ratio.nearest_wallhaven()
            };
            if let Some(r) = searched.filter(|r| !ratios.contains(r)) {
                ratios.push(r);
            }
        }
        ratios
    }
}

/// How often and how the wallpaper changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RotationSettings {
    pub interval_minutes: u32,
    /// Also change it when the session is unlocked.
    pub on_unlock: bool,
    pub mode: crate::rotation::Mode,
    /// No automatic change while paused (Next still works).
    pub paused: bool,
    /// Kabegami's own transition between wallpapers ("develop") instead of an instant change.
    pub transition: bool,
}

impl Default for RotationSettings {
    fn default() -> Self {
        Self {
            interval_minutes: 1,
            on_unlock: true,
            mode: crate::rotation::Mode::default(),
            paused: false,
            transition: true,
        }
    }
}

/// When new wallpapers are downloaded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadMode {
    /// In the background, silently.
    Automatic,
    /// Only with "Download now".
    Manual,
    /// In the background, with a notification summing up what came in.
    #[default]
    AutomaticWithSummary,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DownloadSettings {
    pub mode: DownloadMode,
}

/// Everything the user can set, saved as `settings.json` in the app's data folder. Missing
/// fields take their default and unknown ones are ignored, so the file survives app updates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub engine: EngineConfig,
    /// The wallpaper folder; `None` means the default one (`Pictures\Kabegami`).
    pub images_dir: Option<std::path::PathBuf>,
    /// The user's own folders of pictures, shown along with the rest.
    pub local_folders: Vec<std::path::PathBuf>,
    pub rotation: RotationSettings,
    pub downloads: DownloadSettings,
    pub shortcuts: ShortcutSettings,
    pub start_with_system: bool,
    /// Look for updates once a day.
    pub check_updates: bool,
    /// `fr` or `en`; `None` follows the system's language.
    pub language: Option<String>,
    /// A new user has not picked their starter packs and folder yet: the window opens on the
    /// first-run screen. Settings saved without it are past that.
    pub setup_pending: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            engine: EngineConfig {
                blocklist: strict_blocklist(),
                ..EngineConfig::default()
            },
            images_dir: None,
            local_folders: Vec::new(),
            rotation: RotationSettings::default(),
            downloads: DownloadSettings::default(),
            shortcuts: ShortcutSettings::default(),
            start_with_system: true,
            check_updates: true,
            language: None,
            setup_pending: false,
        }
    }
}

/// Global keyboard shortcuts, in the `Super+Ctrl+W` form (`Super` is the Windows key).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortcutSettings {
    /// Opens the palette.
    pub palette: String,
}

impl Default for ShortcutSettings {
    fn default() -> Self {
        Self {
            // Not Win+Alt+W: the Xbox Game Bar holds it on many PCs (broadcast).
            palette: "Super+Ctrl+W".into(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsFileError {
    #[error("cannot read {0}: {1}")]
    Io(std::path::PathBuf, std::io::Error),
    #[error("{0} is not valid: {1}")]
    Json(std::path::PathBuf, serde_json::Error),
}

/// `settings.json` → `settings.json<suffix>`.
fn sibling(path: &std::path::Path, suffix: &str) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

impl AppSettings {
    /// `Ok(None)` when the file does not exist yet (first launch).
    pub fn load(path: &std::path::Path) -> Result<Option<Self>, SettingsFileError> {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(SettingsFileError::Io(path.to_path_buf(), err)),
        };
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| SettingsFileError::Json(path.to_path_buf(), e))
    }

    /// [`AppSettings::load`] that never gives up on a damaged file: it is set aside as
    /// `<name>.corrupt-<time>`, and the copy made at the last good start is used, or else the
    /// defaults (then the first run starts again). The `bool` says whether that happened.
    pub fn load_or_recover(
        path: &std::path::Path,
    ) -> Result<Option<(Self, bool)>, SettingsFileError> {
        let copy = sibling(path, ".bak");
        match Self::load(path) {
            Ok(None) => Ok(None),
            Ok(Some(settings)) => {
                if let Err(err) = std::fs::copy(path, &copy) {
                    tracing::warn!("Cannot copy the settings: {err}");
                }
                Ok(Some((settings, false)))
            }
            Err(SettingsFileError::Io(path, err)) => Err(SettingsFileError::Io(path, err)),
            Err(err @ SettingsFileError::Json(..)) => {
                let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
                let aside = sibling(path, &format!(".corrupt-{stamp}"));
                tracing::error!("{err}; set aside as {}", aside.display());
                let io = |e| SettingsFileError::Io(path.to_path_buf(), e);
                std::fs::rename(path, &aside).map_err(io)?;
                let settings = Self::load(&copy).ok().flatten().unwrap_or(Self {
                    setup_pending: true,
                    ..Self::default()
                });
                settings.save(path).map_err(io)?;
                Ok(Some((settings, true)))
            }
        }
    }

    /// Writes through a temporary file, so a crash never leaves half a file.
    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = sibling(path, ".tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, path)
    }

    pub fn validate(&self) -> Vec<SettingsError> {
        let mut errors = self.engine.validate();
        if self.rotation.interval_minutes == 0 {
            errors.push(SettingsError::ZeroInterval);
        }
        errors
    }
}
