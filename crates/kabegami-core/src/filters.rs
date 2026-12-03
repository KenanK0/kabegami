//! Pure decision rules: is this wallpaper acceptable? Ported from `legacy/wallfetch/filters.py`.

use crate::settings::{Defaults, Kind, Ratio};

/// Tag terms the user never wants to see, matched as whole words inside tag names.
///
/// - Plurals in `s`/`es` match: `bikini` blocks `black bikinis`.
/// - A hyphen in a term also matches a space: `thigh-highs` blocks `white thigh highs`.
/// - A hyphen counts as part of a word: `ass` blocks `big ass` but neither `glasses` nor `kick-ass`.
#[derive(Debug, Clone)]
pub struct Blocklist {
    _pattern: regex::Regex,
}

impl Blocklist {
    /// `None` when there is no term at all.
    pub fn compile<S: AsRef<str>>(_terms: &[S]) -> Option<Self> {
        todo!("step 2: port compile_blocklist")
    }

    pub fn matches(&self, _tag: &str) -> bool {
        todo!("step 2: whole-word match")
    }
}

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
pub fn rejection_reason(_check: &RuleCheck<'_>) -> Option<String> {
    todo!("step 2: port rejection_reason")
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
pub fn check_image(_data: &[u8], _rules: &ImageRules) -> ImageCheck {
    todo!("step 2: port check_image with the image crate")
}
