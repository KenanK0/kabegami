//! What a work would bring, before it is added or changed: the first wallpapers its searches
//! find, each with the verdict a download run would give, refusals with their reason.
//!
//! Nothing is downloaded or recorded. The searches are the download run's first ones (the
//! month's toplist, then the most favourited), so the preview shows what the next run takes.

use std::collections::HashSet;

use serde::Serialize;

use crate::fetch::{CancelFlag, TOPLIST_RANGE};
use crate::filters::{Blocklist, RuleCheck, rejection_reason};
use crate::library::Library;
use crate::settings::{EngineConfig, Work};
use crate::wallhaven::{Search, SearchItem, Sorting, WallhavenApi, WallhavenError};

/// Wallpapers shown by a preview: enough to judge, few enough to come in under half a minute.
pub const PREVIEW_SIZE: usize = 18;

/// What a download run would do with a wallpaper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "verdict", rename_all = "camelCase")]
pub enum Verdict {
    /// It would be downloaded.
    Accepted,
    /// It is already in the collection.
    InCollection,
    /// The user banned it: it never comes back.
    Banned,
    /// Refused by the rules. The reason is the engine's (English, e.g. `blocked tag 'bikini'`);
    /// the interface translates the known ones.
    Refused { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewItem {
    pub id: String,
    /// A small picture from Wallhaven.
    pub thumb: Option<String>,
    pub width: u32,
    pub height: u32,
    pub favorites: u32,
    #[serde(flatten)]
    pub verdict: Verdict,
}

/// Searches like a download run would for `work`, and gives each of the first `limit`
/// wallpapers to `on_item` as soon as its verdict is known. Stops early when `cancel` is set.
/// Returns how many were given.
pub fn preview(
    work: &Work,
    config: &EngineConfig,
    api: &mut dyn WallhavenApi,
    library: Option<&Library>,
    limit: usize,
    cancel: &CancelFlag,
    on_item: &mut dyn FnMut(PreviewItem),
) -> Result<usize, WallhavenError> {
    let candidates = candidates(work, api, limit)?;
    let blocklist = Blocklist::compile(&config.blocklist);
    let min_favorites = config.defaults.min_favorites;
    let mut given = 0;
    for item in candidates {
        if cancel.is_cancelled() {
            break;
        }
        let check = |names: &[String], ids: &[u32]| {
            rejection_reason(&RuleCheck {
                tag_names: names,
                tag_ids: ids,
                kind: work.kind,
                work_tags: &work.tags,
                favorites: Some(item.favorites),
                min_favorites,
                blocklist: blocklist.as_ref(),
            })
        };
        let verdict = if library.is_some_and(|l| l.has(&item.id).unwrap_or(false)) {
            Verdict::InCollection
        } else if item.favorites < min_favorites {
            // Too few favourites: refused before any tag is looked at, so no need to ask.
            verdict_of(check(&[], &[]))
        } else {
            let cached = library.and_then(|l| l.rejection(&item.id).ok().flatten());
            match cached {
                Some(rejection) if rejection.is_ban() => Verdict::Banned,
                Some(rejection) if rejection.tag_names.is_some() => {
                    let names = rejection.tag_names.unwrap_or_default();
                    let ids = rejection.tag_ids.unwrap_or_default();
                    verdict_of(check(&names, &ids))
                }
                Some(rejection) => Verdict::Refused {
                    reason: rejection.reason,
                },
                None => match api.wallpaper(&item.id)? {
                    None => Verdict::Refused {
                        reason: "no longer on Wallhaven".into(),
                    },
                    Some(info) => verdict_of(check(&info.tag_names, &info.tag_ids)),
                },
            }
        };
        on_item(PreviewItem {
            id: item.id,
            thumb: item.thumb,
            width: item.width,
            height: item.height,
            favorites: item.favorites,
            verdict,
        });
        given += 1;
    }
    Ok(given)
}

fn verdict_of(reason: Option<String>) -> Verdict {
    match reason {
        Some(reason) => Verdict::Refused { reason },
        None => Verdict::Accepted,
    }
}

/// The first page of the month's toplist, then of the most favourited, for each of the work's
/// tags; the tags take turns, like in a download run. At most `limit`, without duplicates.
fn candidates(
    work: &Work,
    api: &mut dyn WallhavenApi,
    limit: usize,
) -> Result<Vec<SearchItem>, WallhavenError> {
    let queries: Vec<Option<String>> = if work.is_discovery() {
        vec![None]
    } else {
        work.tags
            .iter()
            .map(|tag| Some(format!("id:{tag}")))
            .collect()
    };
    let mut lists = Vec::with_capacity(queries.len());
    for query in &queries {
        let mut list = Vec::new();
        for sorting in [Sorting::Toplist, Sorting::Favorites] {
            let page = api.search(&Search {
                query: query.as_deref(),
                categories: work.kind.categories(),
                sorting,
                page: 1,
                top_range: (sorting == Sorting::Toplist).then_some(TOPLIST_RANGE),
            })?;
            list.extend(page.items);
            if list.len() >= limit {
                break;
            }
        }
        lists.push(list.into_iter());
    }
    let mut seen = HashSet::new();
    let mut picked = Vec::with_capacity(limit);
    while picked.len() < limit {
        let mut progressed = false;
        for list in &mut lists {
            if let Some(item) = list.next() {
                progressed = true;
                if seen.insert(item.id.clone()) && picked.len() < limit {
                    picked.push(item);
                }
            }
        }
        if !progressed {
            break;
        }
    }
    Ok(picked)
}
