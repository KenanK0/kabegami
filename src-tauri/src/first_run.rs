//! Loads the settings, or makes the first ones on the first launch.

use std::path::PathBuf;

use kabegami_core::library::{Library, utc_now_iso};
use kabegami_core::settings::AppSettings;

use crate::paths::Paths;

/// Meta keys shared with the engine.
pub const INSTALLED_AT: &str = "installed_at";
pub const LAST_FETCH_AT: &str = "last_fetch_at";

pub struct Startup {
    pub settings: AppSettings,
    /// The settings file was damaged: the last good ones were used, or the defaults.
    pub recovered: bool,
}

pub fn load_or_create(paths: &Paths) -> Result<Startup, String> {
    let loaded = AppSettings::load_or_recover(&paths.settings).map_err(|e| e.to_string())?;
    if let Some((settings, recovered)) = loaded {
        return Ok(Startup {
            settings,
            recovered,
        });
    }

    tracing::info!("First launch: the window offers the starter packs");
    let settings = AppSettings {
        setup_pending: true,
        ..AppSettings::default()
    };

    let mut library = Library::open(
        &paths.db,
        &images_dir(&settings, paths),
        &settings.engine.work_names(),
    )
    .map_err(|e| e.to_string())?;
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
        recovered: false,
    })
}

pub fn images_dir(settings: &AppSettings, paths: &Paths) -> PathBuf {
    settings
        .images_dir
        .clone()
        .unwrap_or_else(|| paths.default_images.clone())
}
