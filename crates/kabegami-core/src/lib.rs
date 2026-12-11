//! Kabegami's engine: where wallpapers come from, what gets refused, what is kept on disk and
//! which one is shown next. It has no UI and makes no OS calls, so all of it can be tested alone.
//!
//! The behaviour is ported from the Python fetcher in `legacy/wallfetch/`; its tests were ported
//! first and act as the specification (see `tests/`).

pub mod fetch;
pub mod filters;
pub mod legacy_import;
pub mod library;
pub mod local;
pub mod packs;
pub mod preview;
pub mod recheck;
pub mod rotation;
pub mod schedule;
pub mod settings;
pub mod suggest;
pub mod tag_search;
pub mod thumbs;
pub mod wallhaven;
