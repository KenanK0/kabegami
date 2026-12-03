//! Tag search and work previews against the real Wallhaven, without the app: how the starter
//! packs were checked, and the end-to-end check of adding a work.
//!
//! ```text
//! cargo run -p kabegami-core --example preview -- find <name>
//! cargo run -p kabegami-core --example preview -- work <anime|game|theme> <tag id>...
//! cargo run -p kabegami-core --example preview -- pack <pack id>
//! ```
//!
//! Uses the strict blocklist and the default settings of a new user. Nothing is downloaded.

use std::process::ExitCode;

use kabegami_core::fetch::CancelFlag;
use kabegami_core::packs;
use kabegami_core::preview::{PREVIEW_SIZE, Verdict, preview};
use kabegami_core::settings::{AppSettings, Kind, Work};
use kabegami_core::tag_search;
use kabegami_core::wallhaven::{ClientOptions, WallhavenClient};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut api = WallhavenClient::new(ClientOptions::default());
    let settings = AppSettings::default();
    let config = settings.engine;
    match args.first().map(String::as_str) {
        Some("find") if args.len() > 1 => {
            let query = args[1..].join(" ");
            match tag_search::find(&mut api, &query) {
                Ok(hits) => {
                    for hit in hits {
                        let size = hit
                            .wallpapers
                            .map(|n| format!("{n} wallpapers"))
                            .or(hit.sampled.map(|n| format!("in {n} of the results")))
                            .unwrap_or_default();
                        println!(
                            "{:>7}  {}  ({}) {size}",
                            hit.id,
                            hit.name,
                            hit.category.join(" / ")
                        );
                    }
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("{err}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("work") if args.len() > 2 => {
            let kind = match args[1].as_str() {
                "anime" => Kind::Anime,
                "game" => Kind::Game,
                "theme" => Kind::Theme,
                other => {
                    eprintln!("unknown kind {other}");
                    return ExitCode::from(2);
                }
            };
            let tags: Vec<u32> = args[2..].iter().filter_map(|t| t.parse().ok()).collect();
            let work = Work {
                name: format!("tags {tags:?}"),
                kind,
                tags,
                per_run: config.defaults.per_run,
                cap: config.defaults.cap,
            };
            show(&work, &config, &mut api)
        }
        Some("pack") if args.len() == 2 => {
            let Some(pack) = packs::all().into_iter().find(|p| p.id == args[1]) else {
                eprintln!("no pack {}", args[1]);
                return ExitCode::from(2);
            };
            let mut code = ExitCode::SUCCESS;
            for work in pack.works_in("en", &config.defaults) {
                if show(&work, &config, &mut api) != ExitCode::SUCCESS {
                    code = ExitCode::FAILURE;
                }
            }
            code
        }
        _ => {
            eprintln!(
                "usage: preview find <name> | work <anime|game|theme> <tag id>... | pack <pack id>"
            );
            ExitCode::from(2)
        }
    }
}

fn show(
    work: &Work,
    config: &kabegami_core::settings::EngineConfig,
    api: &mut WallhavenClient<
        kabegami_core::wallhaven::HttpTransport,
        kabegami_core::wallhaven::SystemClock,
    >,
) -> ExitCode {
    println!("{} ({:?}, tags {:?})", work.name, work.kind, work.tags);
    let mut accepted = 0;
    let mut total = 0;
    let result = preview(
        work,
        config,
        api,
        None,
        PREVIEW_SIZE,
        &CancelFlag::new(),
        &mut |item| {
            total += 1;
            let verdict = match &item.verdict {
                Verdict::Accepted => {
                    accepted += 1;
                    "would come".to_string()
                }
                Verdict::InCollection => "already in the collection".into(),
                Verdict::Banned => "banned".into(),
                Verdict::Refused { reason } => format!("refused: {reason}"),
            };
            println!(
                "  https://wallhaven.cc/w/{}  {}x{}  {:>5} fav  {verdict}",
                item.id, item.width, item.height, item.favorites
            );
        },
    );
    match result {
        Ok(_) => {
            println!("  {accepted} of {total} would come\n");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("  {err}\n");
            ExitCode::FAILURE
        }
    }
}
