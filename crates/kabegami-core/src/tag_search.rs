//! Finding Wallhaven tags by name, so a work can be added by typing its name instead of a tag id.
//!
//! The API has no search of tags by name, so Kabegami reads the website's tag search page first.
//! If that page gives nothing (or changes shape one day), it falls back to the API: a text search,
//! then the tags of the first results, ranked by how often they come up.
//!
//! Only SFW tags are ever offered.

use std::collections::HashMap;

use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};

use crate::wallhaven::{Search, Sorting, WallhavenApi, WallhavenError};

/// At most this many tags are offered.
pub const MAX_HITS: usize = 12;
/// The fallback reads the tags of this many search results.
pub const FALLBACK_SAMPLE: usize = 15;

/// A Wallhaven tag that may match what the user typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagHit {
    pub id: u32,
    pub name: String,
    /// From the broadest, e.g. `["Anime & Manga", "Characters"]`. Empty when unknown.
    pub category: Vec<String>,
    /// Wallpapers carrying the tag on Wallhaven, when the website says.
    pub wallpapers: Option<u32>,
    /// With the API fallback: how many of the sampled results carry it.
    pub sampled: Option<u32>,
}

/// The tags matching `query`, best first: the website's page, or else the API.
pub fn find(api: &mut dyn WallhavenApi, query: &str) -> Result<Vec<TagHit>, WallhavenError> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let from_page = match api.tag_search_page(query) {
        Ok(Some(html)) => parse_page(&html),
        Ok(None) => Vec::new(),
        Err(err) => {
            tracing::warn!("Wallhaven's tag search page failed, using the API: {err}");
            Vec::new()
        }
    };
    if !from_page.is_empty() {
        return Ok(rank(query, from_page));
    }
    from_api(api, query)
}

/// The SFW tags listed on a tag search page, in the page's order. Tags without a wallpaper are
/// left out: they would bring nothing.
pub fn parse_page(html: &str) -> Vec<TagHit> {
    static SELECTORS: std::sync::LazyLock<[Selector; 4]> = std::sync::LazyLock::new(|| {
        [
            "#taglist .taglist-tagmain",
            ".taglist-name a",
            ".taglist-category a",
            ".taglist-wallcount",
        ]
        .map(|s| Selector::parse(s).expect("valid selector"))
    });
    let [main, name, category, wallcount] = &*SELECTORS;

    let doc = Html::parse_document(html);
    doc.select(main)
        .filter_map(|tag| {
            let link = tag.select(name).next()?;
            if !link.value().classes().any(|c| c == "sfw") {
                return None;
            }
            let id = link
                .value()
                .attr("href")?
                .rsplit('/')
                .next()?
                .parse()
                .ok()?;
            let name = text(link);
            if name.is_empty() {
                return None;
            }
            // The counts are in the next sibling, `.taglist-stats`.
            let wallpapers = tag
                .next_siblings()
                .find_map(ElementRef::wrap)
                .and_then(|stats| stats.select(wallcount).next())
                .and_then(|count| count_in(&text(count)));
            if wallpapers == Some(0) {
                return None;
            }
            Some(TagHit {
                id,
                name,
                category: tag.select(category).map(text).collect(),
                wallpapers,
                sampled: None,
            })
        })
        .collect()
}

/// The exact name first, then the names with every word typed ("Ranni (Elden Ring)" before
/// "nose ring"), each group by wallpapers, then by name; at most [`MAX_HITS`].
pub fn rank(query: &str, mut hits: Vec<TagHit>) -> Vec<TagHit> {
    let query = query.trim().to_lowercase();
    let typed = words(&query);
    hits.sort_by_cached_key(|hit| {
        let name = hit.name.to_lowercase();
        let has = words(&name);
        let tier = if name == query {
            0
        } else if typed.iter().all(|w| has.contains(w)) {
            1
        } else {
            2
        };
        (
            tier,
            std::cmp::Reverse(hit.wallpapers.or(hit.sampled).unwrap_or(0)),
            name,
        )
    });
    hits.truncate(MAX_HITS);
    hits
}

/// A text search, then the tags of its first results, ranked by how often they come up. Tags
/// seen only once are noise and left out, unless the name itself matches.
fn from_api(api: &mut dyn WallhavenApi, query: &str) -> Result<Vec<TagHit>, WallhavenError> {
    let page = api.search(&Search {
        query: Some(query),
        categories: "111",
        sorting: Sorting::Relevance,
        page: 1,
        top_range: None,
    })?;
    let mut counts: HashMap<u32, (String, u32)> = HashMap::new();
    for item in page.items.iter().take(FALLBACK_SAMPLE) {
        let Some(info) = api.wallpaper(&item.id)? else {
            continue;
        };
        for (id, name) in info.tag_ids.iter().zip(&info.tag_names) {
            counts.entry(*id).or_insert_with(|| (name.clone(), 0)).1 += 1;
        }
    }
    let lowered = query.to_lowercase();
    let hits = counts
        .into_iter()
        .filter(|(_, (name, seen))| *seen > 1 || name.contains(&lowered))
        .map(|(id, (name, seen))| TagHit {
            id,
            name,
            category: Vec::new(),
            wallpapers: None,
            sampled: Some(seen),
        })
        .collect();
    Ok(rank(query, hits))
}

/// The words of a lowercased name, without punctuation: "ranni (elden ring)" → ranni, elden, ring.
fn words(name: &str) -> Vec<&str> {
    name.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect()
}

fn text(element: ElementRef<'_>) -> String {
    element.text().collect::<String>().trim().to_string()
}

/// `"&nbsp;1,377 "` → 1377.
fn count_in(text: &str) -> Option<u32> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}
