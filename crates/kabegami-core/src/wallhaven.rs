//! Wallhaven API client: throttling, retries and response parsing.
//! Ported from `legacy/wallfetch/wallhaven.py`.
//!
//! Content is always requested with `purity=100` (SFW only): Kabegami never shows NSFW content,
//! even on request.

use std::time::Instant;

use crate::settings::Ratio;

pub const API_URL: &str = "https://wallhaven.cc/api/v1";
pub const USER_AGENT: &str = concat!("Kabegami/", env!("CARGO_PKG_VERSION"), " (desktop wallpaper app)");

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct WallhavenError(pub String);

/// One result of a search listing. Listings carry no tags; `/w/{id}` does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchItem {
    pub id: String,
    /// Full-size image URL.
    pub url: String,
    pub favorites: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchPage {
    pub items: Vec<SearchItem>,
    pub current_page: u32,
    pub last_page: u32,
}

/// A wallpaper's details, with its tags (names lowercased and trimmed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WallpaperInfo {
    pub id: String,
    pub url: String,
    pub favorites: u32,
    pub tag_names: Vec<String>,
    pub tag_ids: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sorting {
    Toplist,
    Favorites,
}

impl Sorting {
    pub fn as_str(self) -> &'static str {
        match self {
            Sorting::Toplist => "toplist",
            Sorting::Favorites => "favorites",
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
    fn get(&mut self, url: &str, params: &[(&'static str, String)]) -> Result<HttpResponse, TransportError>;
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
        Self { transport, clock, options, last_call: None, api_calls: 0 }
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    pub fn clock(&self) -> &C {
        &self.clock
    }
}

impl WallhavenClient<HttpTransport, SystemClock> {
    pub fn new(options: ClientOptions) -> Self {
        Self::with_parts(HttpTransport::new(), SystemClock::new(), options)
    }
}

impl<T: Transport, C: Clock> WallhavenApi for WallhavenClient<T, C> {
    fn search(&mut self, _search: &Search<'_>) -> Result<SearchPage, WallhavenError> {
        todo!("step 2: port WallhavenClient.search")
    }

    fn wallpaper(&mut self, _id: &str) -> Result<Option<WallpaperInfo>, WallhavenError> {
        todo!("step 2: port WallhavenClient.wallpaper")
    }

    fn download(&mut self, _url: &str) -> Option<Vec<u8>> {
        todo!("step 2: port WallhavenClient.download")
    }

    fn api_calls(&self) -> u32 {
        self.api_calls
    }
}

/// The real network, over HTTPS.
pub struct HttpTransport {
    _private: (),
}

impl HttpTransport {
    pub fn new() -> Self {
        Self { _private: () }
    }
}

impl Default for HttpTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for HttpTransport {
    fn get(&mut self, _url: &str, _params: &[(&'static str, String)]) -> Result<HttpResponse, TransportError> {
        todo!("step 2: GET with ureq, 30 s timeout, USER_AGENT")
    }
}

/// The real clock.
pub struct SystemClock {
    start: Instant,
}

impl SystemClock {
    pub fn new() -> Self {
        Self { start: Instant::now() }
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
        std::thread::sleep(std::time::Duration::from_secs_f64(seconds.max(0.0)));
    }
}
