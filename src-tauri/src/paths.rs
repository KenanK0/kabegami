//! Where Kabegami keeps its files.

use std::path::PathBuf;

use tauri::{AppHandle, Manager};

#[derive(Debug, Clone)]
pub struct Paths {
    /// `%APPDATA%\Kabegami`.
    pub data: PathBuf,
    pub settings: PathBuf,
    pub db: PathBuf,
    pub logs: PathBuf,
    /// Small copies of the wallpapers, for the interface.
    pub thumbs: PathBuf,
    /// The wallpaper folder of a new install: `Pictures\Kabegami`.
    pub default_images: PathBuf,
}

impl Paths {
    pub fn new(app: &AppHandle) -> Self {
        let resolver = app.path();
        let data = resolver
            .data_dir()
            .expect("no application data folder")
            .join("Kabegami");
        let pictures = resolver.picture_dir().unwrap_or_else(|_| data.clone());
        Self {
            settings: data.join("settings.json"),
            db: data.join(kabegami_core::library::DB_FILENAME),
            logs: data.join("logs"),
            thumbs: data.join("thumbs"),
            default_images: pictures.join("Kabegami"),
            data,
        }
    }
}
