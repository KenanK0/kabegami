//! `kabegami://` serves the collection's pictures to the window: `/thumb/<id>` (made on first
//! use, kept in the app's data folder) and `/image/<id>` (the file itself). Only wallpapers the
//! library knows are served, by id, never a path.
//!
//! On Windows the pages reach it as `http://kabegami.localhost/...`.

use std::borrow::Cow;

use kabegami_core::thumbs;
use tauri::http::{Response, StatusCode, header};
use tauri::{AppHandle, Manager, Runtime, UriSchemeContext, UriSchemeResponder};

use crate::palette::LibraryPaths;

pub const SCHEME: &str = "kabegami";

pub fn handle<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: tauri::http::Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = context.app_handle().clone();
    let path = request.uri().path().to_string();
    // Making a thumbnail reads a big image: not on the webview's thread.
    let spawned = std::thread::Builder::new()
        .name("kabegami-picture".into())
        .spawn(move || responder.respond(serve(&app, &path)));
    if let Err(err) = spawned {
        tracing::warn!("Cannot serve a picture: {err}");
    }
}

fn serve<R: Runtime>(app: &AppHandle<R>, path: &str) -> Response<Cow<'static, [u8]>> {
    let mut parts = path.trim_start_matches('/').splitn(2, '/');
    let (kind, id) = (
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
    );
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return status(StatusCode::BAD_REQUEST);
    }
    let paths = app.state::<LibraryPaths>();
    let found = match kind {
        "thumb" => thumb(&paths, id),
        "image" => image(&paths, id),
        _ => return status(StatusCode::NOT_FOUND),
    };
    match found {
        Ok(Some((bytes, mime))) => Response::builder()
            .header(header::CONTENT_TYPE, mime)
            .header(header::CACHE_CONTROL, "max-age=86400")
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .body(Cow::Owned(bytes))
            .unwrap_or_else(|_| status(StatusCode::INTERNAL_SERVER_ERROR)),
        Ok(None) => status(StatusCode::NOT_FOUND),
        Err(err) => {
            tracing::warn!("Cannot serve {path}: {err}");
            status(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

type Found = Result<Option<(Vec<u8>, &'static str)>, String>;

fn thumb(paths: &LibraryPaths, id: &str) -> Found {
    let dest = paths.thumbs.join(format!("{id}.jpg"));
    if !dest.is_file() {
        let mut library = paths.open()?;
        let Some(record) = library.file(id).map_err(|e| e.to_string())? else {
            return Ok(None);
        };
        let swatch = thumbs::make(&paths.images_dir().join(&record.filename), &dest)?;
        let _ = library.set_swatch(id, &swatch);
    }
    std::fs::read(&dest)
        .map(|bytes| Some((bytes, "image/jpeg")))
        .map_err(|e| e.to_string())
}

fn image(paths: &LibraryPaths, id: &str) -> Found {
    let library = paths.open()?;
    let Some(record) = library.file(id).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let mime = match record
        .filename
        .rsplit_once('.')
        .map(|(_, e)| e.to_lowercase())
    {
        Some(ext) if ext == "png" => "image/png",
        Some(ext) if ext == "webp" => "image/webp",
        _ => "image/jpeg",
    };
    std::fs::read(paths.images_dir().join(&record.filename))
        .map(|bytes| Some((bytes, mime)))
        .map_err(|e| e.to_string())
}

fn status(code: StatusCode) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(code)
        .body(Cow::Borrowed(&[][..]))
        .expect("a bare response")
}
