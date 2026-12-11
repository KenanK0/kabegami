//! Loads the settings, or sets Kabegami up on its first launch: either from the Python fetcher's
//! data (imported in place, without downloading anything) or from scratch.

use std::path::{Path, PathBuf};

use kabegami_core::legacy_import::{self, ImportError, LegacyConfig};
use kabegami_core::library::{Library, utc_now_iso};
use kabegami_core::settings::AppSettings;

use crate::paths::Paths;

/// Meta keys shared with the engine.
pub const INSTALLED_AT: &str = "installed_at";
pub const LAST_FETCH_AT: &str = "last_fetch_at";

pub struct Startup {
    pub settings: AppSettings,
    /// Set when this launch imported the Python fetcher's data: `(files, works)`.
    pub imported: Option<(usize, usize)>,
    /// The settings file was damaged: the last good ones were used, or the defaults.
    pub recovered: bool,
}

/// `legacy_config`: the Python fetcher's `config.yaml`, from `--import-legacy <path>`. Debug
/// builds also look for the one in this repository.
pub fn load_or_create(paths: &Paths, legacy_config: Option<PathBuf>) -> Result<Startup, String> {
    let loaded = AppSettings::load_or_recover(&paths.settings).map_err(|e| e.to_string())?;
    if let Some((settings, recovered)) = loaded {
        return Ok(Startup {
            settings,
            imported: None,
            recovered,
        });
    }

    let legacy_config = legacy_config.or_else(repo_legacy_config);
    let (settings, imported) = match legacy_config {
        Some(path) => import_legacy(paths, &path)?,
        None => {
            tracing::info!("First launch: the window offers the starter packs");
            let settings = AppSettings {
                setup_pending: true,
                ..AppSettings::default()
            };
            (settings, None)
        }
    };

    let library = Library::open(
        &paths.db,
        &images_dir(&settings, paths),
        &settings.engine.work_names(),
    )
    .map_err(|e| e.to_string())?;
    let mut library = library;
    if library
        .meta(INSTALLED_AT)
        .map_err(|e| e.to_string())?
        .is_none()
    {
        library
            .set_meta(INSTALLED_AT, &utc_now_iso())
            .map_err(|e| e.to_string())?;
    }
    settings
        .save(&paths.settings)
        .map_err(|e| format!("cannot save {}: {e}", paths.settings.display()))?;
    Ok(Startup {
        settings,
        imported,
        recovered: false,
    })
}

pub fn images_dir(settings: &AppSettings, paths: &Paths) -> PathBuf {
    settings
        .images_dir
        .clone()
        .unwrap_or_else(|| paths.default_images.clone())
}

/// In a debug build, the `legacy/config.yaml` of this repository, if its `state.json` was not
/// imported yet.
fn repo_legacy_config() -> Option<PathBuf> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../legacy/config.yaml");
    let legacy = LegacyConfig::load(&path).ok()?;
    legacy.state_path().is_file().then_some(path)
}

fn import_legacy(
    paths: &Paths,
    config_path: &Path,
) -> Result<(AppSettings, Option<(usize, usize)>), String> {
    let legacy = LegacyConfig::load(config_path).map_err(|e| e.to_string())?;
    let settings = AppSettings {
        engine: legacy.config.clone(),
        images_dir: Some(legacy.images_dir.clone()),
        ..AppSettings::default()
    };
    let state_path = legacy.state_path();
    // The last time the Python fetcher saved its state is when it last downloaded.
    let last_run = std::fs::metadata(&state_path)
        .and_then(|m| m.modified())
        .ok();

    let (mut library, report) = match legacy_import::import(&legacy, &paths.db) {
        Ok(done) => done,
        Err(ImportError::AlreadyImported) => {
            tracing::warn!(
                "The library already has data: keeping it, and only taking the works from config.yaml"
            );
            return Ok((settings, None));
        }
        Err(err) => return Err(format!("import from {}: {err}", config_path.display())),
    };
    let files: usize = report.files.values().sum();
    tracing::info!(
        "Imported {files} files of {} works, {} refusals, {} seen ids, {} cursors ({} forgotten, {} adopted)",
        report.files.len(),
        report.rejections,
        report.seen,
        report.cursors,
        report.forgotten,
        report.adopted
    );
    if let Some(time) = last_run {
        let at = chrono::DateTime::<chrono::Utc>::from(time)
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
        library
            .set_meta(LAST_FETCH_AT, &at)
            .map_err(|e| e.to_string())?;
    }

    // Kabegami owns the folder from now on: keep a copy of state.json, then rename it so the
    // Python script cannot write there any more.
    if state_path.is_file() {
        let backup = paths.data.join("legacy-backup");
        std::fs::create_dir_all(&backup).map_err(|e| e.to_string())?;
        std::fs::copy(&state_path, backup.join("state.json")).map_err(|e| e.to_string())?;
        std::fs::rename(&state_path, state_path.with_extension("json.imported"))
            .map_err(|e| e.to_string())?;
    }
    Ok((settings, Some((files, report.files.len()))))
}
