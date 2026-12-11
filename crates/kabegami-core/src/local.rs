//! The user's own folders of pictures: shown like any other wallpaper, never changed, moved or
//! deleted.

use std::path::{Path, PathBuf};

use crate::library::md5_hex;

/// Beyond this, the rest of a folder is left out.
const MAX_PICTURES: usize = 20_000;
/// How deep to look into subfolders.
const MAX_DEPTH: usize = 8;
/// Smaller pictures (icons, stickers, thumbnails) are not wallpapers. Long side, short side.
const MIN_SIZE: (u32, u32) = (1280, 720);

const ID_PREFIX: &str = "local";

/// A local picture's id, from its path: letters and digits only, like Wallhaven's.
pub fn id_of(path: &Path) -> String {
    let path = path.to_string_lossy().to_lowercase();
    format!("{ID_PREFIX}{}", md5_hex(path.as_bytes()))
}

/// Whether the id is a local picture's. Wallhaven's are six characters long.
pub fn is_local(id: &str) -> bool {
    id.len() == ID_PREFIX.len() + 32 && id.starts_with(ID_PREFIX)
}

/// Whether `path` is `folder` or inside it. Windows does not care about case.
pub fn inside(path: &Path, folder: &Path) -> bool {
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    lower(path).starts_with(lower(folder))
}

pub fn big_enough(width: u32, height: u32) -> bool {
    width.max(height) >= MIN_SIZE.0 && width.min(height) >= MIN_SIZE.1
}

/// The name each folder goes by: its own, with a number when it is already `taken`.
pub fn named(folders: &[PathBuf], taken: &[String]) -> Vec<(String, PathBuf)> {
    let mut used: Vec<String> = taken.iter().map(|n| n.to_lowercase()).collect();
    folders
        .iter()
        .map(|folder| {
            let base = folder.file_name().map_or_else(
                || folder.display().to_string(), // `D:\`
                |n| n.to_string_lossy().into_owned(),
            );
            let mut name = base.clone();
            let mut n = 2;
            while used.contains(&name.to_lowercase()) {
                name = format!("{base} ({n})");
                n += 1;
            }
            used.push(name.to_lowercase());
            (name, folder.clone())
        })
        .collect()
}

/// Every picture of `folder` and its subfolders, except those of `excluded` (Kabegami's own
/// folder may be inside). Subfolders that cannot be read are left out; links are not followed.
pub fn scan(folder: &Path, excluded: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    if inside(folder, excluded) {
        return Ok(found);
    }
    let mut todo = vec![(folder.to_path_buf(), 0)];
    while let Some((dir, depth)) = todo.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(err) if depth == 0 => return Err(err),
            Err(err) => {
                tracing::debug!("Cannot read {}: {err}", dir.display());
                continue;
            }
        };
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if depth < MAX_DEPTH && !inside(&path, excluded) && !is_hidden(&path) {
                    todo.push((path, depth + 1));
                }
            } else if kind.is_file() && is_picture(&path) {
                found.push(path);
                if found.len() >= MAX_PICTURES {
                    tracing::warn!(
                        "{}: only the first {MAX_PICTURES} pictures are used",
                        folder.display()
                    );
                    return Ok(found);
                }
            }
        }
    }
    found.sort();
    Ok(found)
}

fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with(['.', '$']))
}

fn is_picture(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        ["jpg", "jpeg", "png"]
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
    })
}
