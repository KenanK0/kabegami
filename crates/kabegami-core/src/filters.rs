//! Pure decision rules: is this wallpaper acceptable? Ported from `legacy/wallfetch/filters.py`.

use std::io::Cursor;
use std::sync::LazyLock;

use image::ImageReader;
use regex::Regex;

use crate::settings::{Defaults, Kind, Ratio};

/// Tag terms the user never wants to see, matched as whole words inside tag names.
///
/// - Plurals in `s`/`es` match: `bikini` blocks `black bikinis`.
/// - A hyphen in a term also matches a space: `thigh-highs` blocks `white thigh highs`.
/// - A hyphen counts as part of a word: `ass` blocks `big ass` but neither `glasses` nor `kick-ass`.
#[derive(Debug, Clone)]
pub struct Blocklist {
    pattern: Regex,
}

impl Blocklist {
    /// `None` when there is no term at all.
    pub fn compile<S: AsRef<str>>(terms: &[S]) -> Option<Self> {
        let mut cleaned: Vec<String> = terms
            .iter()
            .map(|t| t.as_ref().trim().to_lowercase())
            .filter(|t| !t.is_empty())
            .collect();
        cleaned.sort();
        cleaned.dedup();
        // Longest first, so "thigh-highs" is tried before "thigh".
        cleaned.sort_by_key(|t| std::cmp::Reverse(t.chars().count()));
        if cleaned.is_empty() {
            return None;
        }
        let alternatives = cleaned
            .iter()
            .map(|t| term_pattern(t))
            .collect::<Vec<_>>()
            .join("|");
        // The regex crate has no look-around, so the word boundaries are consumed instead of
        // asserted. That is equivalent here because we only ask whether a match exists.
        let pattern = Regex::new(&format!(r"(?i)(?:^|[^\w-])(?:{alternatives})(?:[^\w-]|$)"))
            .expect("escaped terms always compile");
        Some(Self { pattern })
    }

    pub fn matches(&self, tag: &str) -> bool {
        self.pattern.is_match(tag)
    }
}

/// "thigh-highs" also matches "thigh highs"; every term also matches its plural ("bikinis").
fn term_pattern(term: &str) -> String {
    let words: Vec<String> = term
        .split(|c: char| c == '-' || c.is_whitespace())
        .filter(|w| !w.is_empty())
        .map(regex::escape)
        .collect();
    format!(r"{}(?:e?s)?", words.join(r"[-\s]"))
}

static SCREENSHOT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bscreen ?shots?\b").unwrap());
static UPSCALED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bupscaled?\b").unwrap());

/// Everything [`rejection_reason`] looks at.
#[derive(Debug, Clone, Copy)]
pub struct RuleCheck<'a> {
    pub tag_names: &'a [String],
    pub tag_ids: &'a [u32],
    pub kind: Kind,
    /// The tag ids of the work being filled. Empty for discovery.
    pub work_tags: &'a [u32],
    /// `None` when unknown (then the threshold is not checked).
    pub favorites: Option<u32>,
    pub min_favorites: u32,
    pub blocklist: Option<&'a Blocklist>,
}

/// Why a wallpaper is refused, or `None` if it is acceptable. Checks, in order: favourites,
/// blocked tags, upscales, screenshots (except for games), and the work's own tag.
pub fn rejection_reason(check: &RuleCheck<'_>) -> Option<String> {
    if let Some(favorites) = check.favorites
        && favorites < check.min_favorites
    {
        return Some(format!("fewer than {} favorites", check.min_favorites));
    }

    let names: Vec<String> = check
        .tag_names
        .iter()
        .map(|n| n.trim().to_lowercase())
        .collect();
    if let Some(blocklist) = check.blocklist
        && let Some(name) = names.iter().find(|n| blocklist.matches(n))
    {
        return Some(format!("blocked tag '{name}'"));
    }

    if names.iter().any(|n| UPSCALED.is_match(n)) {
        return Some("upscaled".into());
    }

    if !check.kind.allows_screenshots() && names.iter().any(|n| SCREENSHOT.is_match(n)) {
        return Some("screen shot".into());
    }

    let has_work_tag = check.work_tags.iter().any(|t| check.tag_ids.contains(t));
    if check.kind != Kind::Discovery && !check.work_tags.is_empty() && !has_work_tag {
        return Some("missing the work's tag".into());
    }

    None
}

/// The size and shape an image must have.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageRules {
    pub min_width: u32,
    pub min_height: u32,
    /// The image must match one of these, within `tolerance`.
    pub ratios: Vec<Ratio>,
    /// Relative tolerance on the aspect ratio: 0.02 is 2 %.
    pub tolerance: f64,
}

impl ImageRules {
    pub fn from_defaults(defaults: &Defaults) -> Self {
        Self {
            min_width: defaults.min_width,
            min_height: defaults.min_height,
            ratios: defaults.ratios.clone(),
            tolerance: 0.02,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageCheck {
    /// `None` when the image is acceptable.
    pub problem: Option<String>,
    /// `None` when the bytes are not a readable image.
    pub size: Option<(u32, u32)>,
}

/// Decodes the image and checks its size and aspect ratio.
///
/// Unlike Pillow's `verify()`, the whole image is decoded, so a truncated file is refused too.
pub fn check_image(data: &[u8], rules: &ImageRules) -> ImageCheck {
    let (width, height) = match decode_size(data) {
        Ok(size) => size,
        Err(err) => {
            return ImageCheck {
                problem: Some(format!("not a valid image ({err})")),
                size: None,
            };
        }
    };
    let size = Some((width, height));
    if width < rules.min_width || height < rules.min_height {
        return ImageCheck {
            problem: Some(format!("too small ({width}x{height})")),
            size,
        };
    }
    let actual = f64::from(width) / f64::from(height);
    let fits = rules
        .ratios
        .iter()
        .any(|r| (actual - r.value()).abs() / r.value() <= rules.tolerance);
    if !fits {
        return ImageCheck {
            problem: Some(format!("wrong aspect ratio ({width}x{height})")),
            size,
        };
    }
    ImageCheck {
        problem: None,
        size,
    }
}

fn decode_size(data: &[u8]) -> Result<(u32, u32), String> {
    let mut reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    if reader.format().is_none() {
        return Err("unknown format".into());
    }
    reader.no_limits(); // 4K and larger wallpapers are expected
    let image = reader.decode().map_err(|e| e.to_string())?;
    Ok((image.width(), image.height()))
}
