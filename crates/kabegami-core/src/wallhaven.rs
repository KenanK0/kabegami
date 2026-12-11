//! Wallhaven API client: throttling, retries and response parsing.
//! Ported from `legacy/wallfetch/wallhaven.py`.
//!
//! Content is always requested with `purity=100` (SFW only): Kabegami never shows NSFW content,
//! even on request.

use std::time::{Duration, Instant};

use serde_json::Value;

use crate::library::Credits;
use crate::settings::Ratio;

pub const API_URL: &str = "https://wallhaven.cc/api/v1";
/// The website's tag search page (the API has no search of tags by name).
pub const TAG_SEARCH_URL: &str = "https://wallhaven.cc/tag/search";
pub const USER_AGENT: &str = concat!(
    "Kabegami/",
    env!("CARGO_PKG_VERSION"),
    " (desktop wallpaper app)"
);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct WallhavenError(pub String);

/// One result of a search listing. Listings carry no tags; `/w/{id}` does.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchItem {
    pub id: String,
    /// Full-size image URL.
    pub url: String,
    pub favorites: u32,
    /// A small preview (300 × 200), for showing what a search would bring.
    pub thumb: Option<String>,
    /// 0 when unknown.
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchPage {
    pub items: Vec<SearchItem>,
    pub current_page: u32,
    pub last_page: u32,
}

/// A wallpaper's details, with its tags (names lowercased and trimmed).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WallpaperInfo {
    pub id: String,
    pub url: String,
    pub favorites: u32,
    pub tag_names: Vec<String>,
    pub tag_ids: Vec<u32>,
    pub credits: Credits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sorting {
    Toplist,
    Favorites,
    /// For a free-text query.
    Relevance,
}

impl Sorting {
    pub fn as_str(self) -> &'static str {
        match self {
            Sorting::Toplist => "toplist",
            Sorting::Favorites => "favorites",
            Sorting::Relevance => "relevance",
        }
    }
}

/// One search request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Search<'a> {
    /// `id:<tag id>` for an exact tag, `None` for no query (discovery).
    pub query: Option<&'a str>,
    pub categories: &'a str,
    pub sorting: Sorting,
    pub page: u32,
    /// Only used with [`Sorting::Toplist`], e.g. `1M`.
    pub top_range: Option<&'a str>,
}

/// What the fetcher needs from Wallhaven. Tests replace it with an in-memory fake.
pub trait WallhavenApi {
    fn search(&mut self, search: &Search<'_>) -> Result<SearchPage, WallhavenError>;
    /// `Ok(None)` when the wallpaper no longer exists.
    fn wallpaper(&mut self, id: &str) -> Result<Option<WallpaperInfo>, WallhavenError>;
    /// `None` on any failure: a failed download is simply retried on a later run.
    fn download(&mut self, url: &str) -> Option<Vec<u8>>;
    /// API calls made so far (searches and wallpaper details, retries included).
    fn api_calls(&self) -> u32;
    /// The HTML of the website's tag search page for `query`, or `None` when there is none.
    /// Sources without such a page keep the default.
    fn tag_search_page(&mut self, _query: &str) -> Result<Option<String>, WallhavenError> {
        Ok(None)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TransportError {
    #[error("timed out: {0}")]
    Timeout(String),
    #[error("connection failed: {0}")]
    Connection(String),
}

/// A plain HTTP GET. Tests replace it with scripted responses.
pub trait Transport {
    fn get(
        &mut self,
        url: &str,
        params: &[(&'static str, String)],
    ) -> Result<HttpResponse, TransportError>;
}

/// Time, injectable so that tests never wait.
pub trait Clock {
    /// Monotonic time in seconds.
    fn now(&self) -> f64;
    fn sleep(&mut self, seconds: f64);
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClientOptions {
    pub atleast: String,
    pub ratios: Vec<Ratio>,
    /// Minimum seconds between two API calls: 1.4 s stays under Wallhaven's 45 calls a minute.
    pub min_interval: f64,
    /// Retries after the first attempt.
    pub max_retries: u32,
    /// Seconds to wait after a 429 "too many requests".
    pub rate_limit_pause: f64,
}

impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            atleast: "1920x1080".into(),
            ratios: vec![Ratio::new(16, 9)],
            min_interval: 1.4,
            max_retries: 3,
            rate_limit_pause: 60.0,
        }
    }
}

pub struct WallhavenClient<T: Transport, C: Clock> {
    transport: T,
    clock: C,
    options: ClientOptions,
    last_call: Option<f64>,
    api_calls: u32,
}

impl<T: Transport, C: Clock> WallhavenClient<T, C> {
    pub fn with_parts(transport: T, clock: C, options: ClientOptions) -> Self {
        Self {
            transport,
            clock,
            options,
            last_call: None,
            api_calls: 0,
        }
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    pub fn clock(&self) -> &C {
        &self.clock
    }

    /// Waits so that two API calls are at least `min_interval` apart.
    fn throttle(&mut self) {
        if let Some(last) = self.last_call {
            let wait = self.options.min_interval - (self.clock.now() - last);
            if wait > 0.0 {
                self.clock.sleep(wait);
            }
        }
        self.last_call = Some(self.clock.now());
    }

    /// GET with retries. `Ok(None)` on 404.
    ///
    /// - A 429 pauses `rate_limit_pause`, then retries.
    /// - A 5xx or a network error backs off 5, 15, then 45 s.
    /// - Any other 4xx fails at once.
    fn get(
        &mut self,
        url: &str,
        params: &[(&'static str, String)],
        api: bool,
    ) -> Result<Option<HttpResponse>, WallhavenError> {
        let max_retries = self.options.max_retries;
        let mut last_problem = String::new();
        for attempt in 0..=max_retries {
            if api {
                self.throttle();
                self.api_calls += 1;
            }
            match self.transport.get(url, params) {
                Err(err) => last_problem = err.to_string(),
                Ok(resp) => match resp.status {
                    200 => return Ok(Some(resp)),
                    404 => return Ok(None),
                    429 => {
                        last_problem = "HTTP 429".into();
                        if attempt < max_retries {
                            tracing::warn!(
                                "Wallhaven rate limit hit, pausing {:.0}s",
                                self.options.rate_limit_pause
                            );
                            self.clock.sleep(self.options.rate_limit_pause);
                        }
                        continue;
                    }
                    status if status < 500 => {
                        return Err(WallhavenError(format!("{url} -> HTTP {status}")));
                    }
                    status => last_problem = format!("HTTP {status}"),
                },
            }
            if attempt < max_retries {
                let delay = 5.0 * 3f64.powi(attempt as i32);
                tracing::warn!("{url} failed ({last_problem}), retrying in {delay}s");
                self.clock.sleep(delay);
            }
        }
        Err(WallhavenError(format!(
            "{url} -> {last_problem} (after {} attempts)",
            max_retries + 1
        )))
    }

    fn get_json(
        &mut self,
        url: &str,
        params: &[(&'static str, String)],
    ) -> Result<Option<Value>, WallhavenError> {
        match self.get(url, params, true)? {
            None => Ok(None),
            Some(resp) => serde_json::from_slice(&resp.body)
                .map(Some)
                .map_err(|e| WallhavenError(format!("{url} -> invalid JSON ({e})"))),
        }
    }
}

/// Wallhaven sends ids as strings but counts as numbers; accept either.
fn as_text(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn as_count(value: Option<&Value>) -> u32 {
    value
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        })
        .map_or(0, |n| n.min(u64::from(u32::MAX)) as u32)
}

impl WallhavenClient<HttpTransport, SystemClock> {
    pub fn new(options: ClientOptions) -> Self {
        Self::with_parts(HttpTransport::new(), SystemClock::new(), options)
    }
}

impl<T: Transport, C: Clock> WallhavenApi for WallhavenClient<T, C> {
    fn search(&mut self, search: &Search<'_>) -> Result<SearchPage, WallhavenError> {
        let mut params: Vec<(&'static str, String)> = vec![
            ("categories", search.categories.to_string()),
            ("purity", "100".into()), // SFW only, always
            ("sorting", search.sorting.as_str().into()),
            ("order", "desc".into()),
            ("atleast", self.options.atleast.clone()),
            (
                "ratios",
                self.options
                    .ratios
                    .iter()
                    .map(Ratio::as_param)
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            ("page", search.page.to_string()),
        ];
        if let Some(query) = search.query.filter(|q| !q.is_empty()) {
            params.push(("q", query.to_string()));
        }
        if let (Sorting::Toplist, Some(range)) = (search.sorting, search.top_range) {
            params.push(("topRange", range.to_string()));
        }

        let Some(payload) = self.get_json(&format!("{API_URL}/search"), &params)? else {
            return Ok(SearchPage {
                items: Vec::new(),
                current_page: search.page,
                last_page: search.page,
            });
        };
        let items = payload["data"]
            .as_array()
            .map(|data| {
                data.iter()
                    .filter_map(|d| {
                        Some(SearchItem {
                            id: as_text(&d["id"])?,
                            url: as_text(&d["path"])?,
                            favorites: as_count(d.get("favorites")),
                            thumb: as_text(&d["thumbs"]["small"]),
                            width: as_count(d.get("dimension_x")),
                            height: as_count(d.get("dimension_y")),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let page_or = |key: &str| match as_count(payload["meta"].get(key)) {
            0 => search.page,
            n => n,
        };
        Ok(SearchPage {
            items,
            current_page: page_or("current_page"),
            last_page: page_or("last_page"),
        })
    }

    fn wallpaper(&mut self, id: &str) -> Result<Option<WallpaperInfo>, WallhavenError> {
        let Some(payload) = self.get_json(&format!("{API_URL}/w/{id}"), &[])? else {
            return Ok(None);
        };
        let data = &payload["data"];
        let tags = data["tags"].as_array().cloned().unwrap_or_default();
        Ok(Some(WallpaperInfo {
            id: as_text(&data["id"]).unwrap_or_else(|| id.to_string()),
            url: as_text(&data["path"]).unwrap_or_default(),
            favorites: as_count(data.get("favorites")),
            tag_names: tags
                .iter()
                .map(|t| t["name"].as_str().unwrap_or_default().trim().to_lowercase())
                .collect(),
            tag_ids: tags
                .iter()
                .filter_map(|t| t["id"].as_u64().and_then(|n| u32::try_from(n).ok()))
                .collect(),
            credits: Credits {
                uploader: as_text(&data["uploader"]["username"]).filter(|u| !u.is_empty()),
                source: as_text(&data["source"])
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty()),
            },
        }))
    }

    fn download(&mut self, url: &str) -> Option<Vec<u8>> {
        match self.get(url, &[], false) {
            Ok(resp) => resp.map(|r| r.body),
            Err(err) => {
                tracing::warn!("Download failed: {err}");
                None
            }
        }
    }

    fn api_calls(&self) -> u32 {
        self.api_calls
    }

    fn tag_search_page(&mut self, query: &str) -> Result<Option<String>, WallhavenError> {
        // Throttled like the API: it is the same site.
        let page = self.get(TAG_SEARCH_URL, &[("q", query.to_string())], true)?;
        Ok(page.map(|resp| String::from_utf8_lossy(&resp.body).into_owned()))
    }
}

/// The real network, over HTTPS.
pub struct HttpTransport {
    agent: ureq::Agent,
}

impl HttpTransport {
    /// Largest body accepted: big 4K PNGs exceed ureq's default of 10 MB.
    const MAX_BODY: u64 = 100 * 1024 * 1024;

    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .user_agent(USER_AGENT)
            .http_status_as_error(false)
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
        }
    }
}

impl Default for HttpTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for HttpTransport {
    fn get(
        &mut self,
        url: &str,
        params: &[(&'static str, String)],
    ) -> Result<HttpResponse, TransportError> {
        let mut request = self.agent.get(url);
        for (key, value) in params {
            request = request.query(*key, value);
        }
        let mut response = request.call().map_err(transport_error)?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .with_config()
            .limit(Self::MAX_BODY)
            .read_to_vec()
            .map_err(transport_error)?;
        Ok(HttpResponse { status, body })
    }
}

fn transport_error(err: ureq::Error) -> TransportError {
    match err {
        ureq::Error::Timeout(_) => TransportError::Timeout(err.to_string()),
        _ => TransportError::Connection(err.to_string()),
    }
}

/// The real clock.
pub struct SystemClock {
    start: Instant,
}

impl SystemClock {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    fn sleep(&mut self, seconds: f64) {
        std::thread::sleep(Duration::from_secs_f64(seconds.max(0.0)));
    }
}
