//! Suggests blocking a tag once the user's bans keep sharing it. Kabegami only suggests: the tag
//! goes on the blocklist when the user says so, never on its own.

use std::collections::HashSet;

use serde::Serialize;

use crate::filters::Blocklist;

/// How many bans must share a tag before Kabegami suggests blocking it.
pub const SUGGEST_AFTER: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Suggestion {
    pub tag_id: u32,
    pub name: String,
    /// How many banned wallpapers had this tag.
    pub bans: u32,
}

/// The tag to suggest, if any. `counts` comes from
/// [`Library::ban_tag_counts`](crate::library::Library::ban_tag_counts), most shared first.
///
/// A tag qualifies when at least [`SUGGEST_AFTER`] bans share it, the blocklist does not catch it
/// already, no work is searched by it (banning three Frieren wallpapers must not suggest blocking
/// Frieren), and the user did not turn it down before.
pub fn tag_to_block(
    counts: &[(u32, String, u32)],
    blocklist: Option<&Blocklist>,
    work_tags: &HashSet<u32>,
    dismissed: &HashSet<u32>,
) -> Option<Suggestion> {
    counts
        .iter()
        .filter(|(_, _, bans)| *bans >= SUGGEST_AFTER)
        .find(|(id, name, _)| {
            !work_tags.contains(id)
                && !dismissed.contains(id)
                && !blocklist.is_some_and(|b| b.matches(name))
        })
        .map(|(id, name, bans)| Suggestion {
            tag_id: *id,
            name: name.clone(),
            bans: *bans,
        })
}
