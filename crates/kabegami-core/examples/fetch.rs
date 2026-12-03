//! One real download run against Wallhaven, without the app: the engine's end-to-end check.
//!
//! ```text
//! cargo run -p kabegami-core --example fetch -- <folder> [--config <config.yaml>] [work...]
//! ```
//!
//! Reads the works, blocklist and defaults from a legacy `config.yaml` (by default
//! `legacy/config.yaml`), keeps only the works named (all of them if none is), and downloads into
//! `<folder>/all` with the database at `<folder>/library.db`. The config's own `output_dir` is
//! ignored, so the real wallpaper folder is never touched. Run it twice to see the cycle go on.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use kabegami_core::fetch::{CancelFlag, FetchEvent, Fetcher};
use kabegami_core::legacy_import::LegacyConfig;
use kabegami_core::library::{DB_FILENAME, Library};
use kabegami_core::wallhaven::{ClientOptions, WallhavenApi, WallhavenClient};

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .without_time()
        .with_target(false)
        .init();

    let mut args = std::env::args().skip(1);
    let Some(folder) = args.next().map(PathBuf::from) else {
        eprintln!("usage: fetch <folder> [--config <config.yaml>] [work...]");
        return ExitCode::from(2);
    };
    let mut config_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../legacy/config.yaml");
    let mut only: Vec<String> = Vec::new();
    while let Some(arg) = args.next() {
        if arg == "--config" {
            config_path = args
                .next()
                .map(PathBuf::from)
                .expect("--config needs a path");
        } else {
            only.push(arg);
        }
    }

    let mut config = match LegacyConfig::load(&config_path) {
        Ok(legacy) => legacy.config,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::FAILURE;
        }
    };
    if !only.is_empty() {
        config.works.retain(|w| only.contains(&w.name));
        let missing: Vec<&String> = only
            .iter()
            .filter(|name| config.work(name).is_none())
            .collect();
        if !missing.is_empty() {
            eprintln!("not in {}: {missing:?}", config_path.display());
            return ExitCode::FAILURE;
        }
    }

    let images_dir = folder.join("all");
    std::fs::create_dir_all(&images_dir).expect("cannot create the folder");
    let mut library = Library::open(&folder.join(DB_FILENAME), &images_dir, &config.work_names())
        .expect("cannot open the library");
    let options = ClientOptions {
        atleast: config.defaults.atleast(),
        ratios: config.defaults.ratios.clone(),
        ..ClientOptions::default()
    };
    let mut client = WallhavenClient::new(options);

    let started = Instant::now();
    let reports = Fetcher::new(&config, &mut client, &mut library, CancelFlag::new())
        .on_event(|event| {
            if let FetchEvent::Refused { work, id, reason } = event {
                println!("  refused  {work}: {id} ({reason})");
            }
        })
        .run();
    let reports = match reports {
        Ok(reports) => reports,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::FAILURE;
        }
    };

    println!("---");
    for r in &reports {
        let mut notes = Vec::new();
        if r.exhausted {
            notes.push("catalogue exhausted".to_string());
        }
        if r.new_cycle {
            notes.push("new cycle".to_string());
        }
        if let Some(err) = &r.error {
            notes.push(format!("ERROR: {err}"));
        }
        let notes = if notes.is_empty() {
            String::new()
        } else {
            format!("  ({})", notes.join("; "))
        };
        println!(
            "{}: +{} -{}, {} refused{notes}",
            r.name, r.downloaded, r.removed, r.rejected
        );
    }
    println!(
        "{} API calls, {:.1} min",
        client.api_calls(),
        started.elapsed().as_secs_f64() / 60.0
    );
    ExitCode::SUCCESS
}
