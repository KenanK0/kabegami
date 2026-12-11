//! Shared test helpers, ported from `legacy/tests/conftest.py`.
#![allow(dead_code)] // each test file uses a different subset

use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use kabegami_core::fetch::{CancelFlag, FetchError, Fetcher, WorkReport};
use kabegami_core::library::{Credits, DB_FILENAME, Library};
use kabegami_core::settings::{Defaults, EngineConfig, Kind, Work};
use kabegami_core::wallhaven::{
    Search, SearchItem, SearchPage, Sorting, WallhavenApi, WallhavenError, WallpaperInfo,
};

/// A solid-colour PNG whose colour depends only on `seed`, so two calls with the same seed give
/// identical bytes (and the same md5). Cached: encoding 4K images in every test is slow.
pub fn png(seed: &str, width: u32, height: u32) -> Vec<u8> {
    type Cache = Mutex<HashMap<(String, u32, u32), Vec<u8>>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(bytes) = cache
        .lock()
        .unwrap()
        .get(&(seed.to_string(), width, height))
    {
        return bytes.clone();
    }
    // FNV-1a: stable across runs, unlike Python's hash().
    let h = seed.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    let colour = image::Rgb([h as u8, (h >> 8) as u8, (h >> 16) as u8]);
    let img = image::RgbImage::from_pixel(width, height, colour);
    let mut bytes = Vec::new();
    img.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap();
    cache
        .lock()
        .unwrap()
        .insert((seed.to_string(), width, height), bytes.clone());
    bytes
}

pub fn full_hd(seed: &str) -> Vec<u8> {
    png(seed, 1920, 1080)
}

pub fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// Options for [`FakeSource::add`], with the same defaults as the Python fake.
pub struct Wall<'a> {
    pub query: Option<&'a str>,
    pub tags: &'a [&'a str],
    pub tag_ids: &'a [u32],
    pub favorites: u32,
    pub toplist: bool,
    pub size: (u32, u32),
    pub image_seed: Option<&'a str>,
}

impl Default for Wall<'_> {
    fn default() -> Self {
        Self {
            query: None,
            tags: &["anime"],
            tag_ids: &[],
            favorites: 50,
            toplist: false,
            size: (1920, 1080),
            image_seed: None,
        }
    }
}

/// In-memory stand-in for Wallhaven, ported from `FakeClient`.
#[derive(Default)]
pub struct FakeSource {
    pub page_size: usize,
    pub favorites: HashMap<Option<String>, Vec<SearchItem>>,
    pub toplist: HashMap<Option<String>, Vec<SearchItem>>,
    pub infos: HashMap<String, WallpaperInfo>,
    pub images: HashMap<String, Vec<u8>>,
    /// `(query, sorting, page)` of every search.
    pub search_calls: Vec<(Option<String>, Sorting, u32)>,
    /// `(query, categories)` of every search.
    pub category_calls: Vec<(Option<String>, String)>,
    pub wallpaper_calls: Vec<String>,
    pub download_calls: Vec<String>,
    pub failing_queries: Vec<String>,
    /// Cancels the run during the n-th download (1-based), like Ctrl+C did in Python.
    pub cancel_on_download: Option<(usize, CancelFlag)>,
    pub calls: u32,
    /// What the website's tag search page shows, for every query.
    pub tag_page: Option<String>,
}

impl FakeSource {
    pub fn new() -> Self {
        Self {
            page_size: 3,
            ..Default::default()
        }
    }

    pub fn add(&mut self, id: &str, wall: Wall<'_>) -> SearchItem {
        let item = SearchItem {
            id: id.into(),
            url: format!("https://w.example/full/{id}.png"),
            favorites: wall.favorites,
            ..SearchItem::default()
        };
        let key = wall.query.map(String::from);
        let list = self.favorites.entry(key.clone()).or_default();
        list.push(item.clone());
        list.sort_by_key(|i| std::cmp::Reverse(i.favorites)); // stable, like Python's sort
        if wall.toplist {
            self.toplist.entry(key).or_default().push(item.clone());
        }
        if !self.infos.contains_key(id) {
            self.infos.insert(
                id.into(),
                WallpaperInfo {
                    id: id.into(),
                    url: item.url.clone(),
                    favorites: wall.favorites,
                    tag_names: strings(wall.tags),
                    tag_ids: wall.tag_ids.to_vec(),
                    credits: Credits {
                        uploader: Some(format!("by-{id}")),
                        source: None,
                    },
                },
            );
            self.images.insert(
                item.url.clone(),
                png(wall.image_seed.unwrap_or(id), wall.size.0, wall.size.1),
            );
        }
        item
    }

    /// The pages of favourites searches, in the order they were requested.
    pub fn favourite_pages(&self) -> Vec<u32> {
        self.search_calls
            .iter()
            .filter(|(_, sorting, _)| *sorting == Sorting::Favorites)
            .map(|(_, _, page)| *page)
            .collect()
    }
}

impl WallhavenApi for FakeSource {
    fn search(&mut self, search: &Search<'_>) -> Result<SearchPage, WallhavenError> {
        let query = search.query.map(String::from);
        self.search_calls
            .push((query.clone(), search.sorting, search.page));
        self.category_calls
            .push((query.clone(), search.categories.to_string()));
        self.calls += 1;
        if query
            .as_ref()
            .is_some_and(|q| self.failing_queries.contains(q))
        {
            return Err(WallhavenError("boom".into()));
        }
        let all = match search.sorting {
            Sorting::Toplist => &self.toplist,
            Sorting::Favorites | Sorting::Relevance => &self.favorites,
        };
        let items = all.get(&query).cloned().unwrap_or_default();
        let last_page = items.len().div_ceil(self.page_size).max(1) as u32;
        let start = (search.page as usize - 1) * self.page_size;
        let chunk = items.into_iter().skip(start).take(self.page_size).collect();
        Ok(SearchPage {
            items: chunk,
            current_page: search.page,
            last_page,
        })
    }

    fn wallpaper(&mut self, id: &str) -> Result<Option<WallpaperInfo>, WallhavenError> {
        self.wallpaper_calls.push(id.into());
        self.calls += 1;
        Ok(self.infos.get(id).cloned())
    }

    fn download(&mut self, url: &str) -> Option<Vec<u8>> {
        self.download_calls.push(url.into());
        if let Some((n, flag)) = &self.cancel_on_download
            && self.download_calls.len() >= *n
        {
            flag.cancel();
        }
        self.images.get(url).cloned()
    }

    fn api_calls(&self) -> u32 {
        self.calls
    }

    fn tag_search_page(&mut self, _query: &str) -> Result<Option<String>, WallhavenError> {
        Ok(self.tag_page.clone())
    }
}

pub fn work(name: &str, kind: Kind, tags: &[u32], per_run: u32, cap: u32) -> Work {
    Work {
        name: name.into(),
        kind,
        tags: tags.to_vec(),
        per_run,
        cap,
    }
}

/// An anime work with the Python helper's defaults: per_run 2, cap 3.
pub fn anime(name: &str, tags: &[u32]) -> Work {
    work(name, Kind::Anime, tags, 2, 3)
}

/// A temporary wallpaper folder plus its database, removed after the test.
pub struct Env {
    _dir: tempfile::TempDir,
    pub root: PathBuf,
    pub images_dir: PathBuf,
    pub db_path: PathBuf,
}

impl Env {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let images_dir = root.join("out").join("all");
        std::fs::create_dir_all(&images_dir).unwrap();
        let db_path = root.join("appdata").join(DB_FILENAME);
        std::fs::create_dir_all(db_path.parent().unwrap()).unwrap();
        Self {
            _dir: dir,
            root,
            images_dir,
            db_path,
        }
    }

    pub fn open(&self, work_names: &[&str]) -> Library {
        Library::open(&self.db_path, &self.images_dir, &strings(work_names)).unwrap()
    }

    pub fn on_disk(&self) -> Vec<String> {
        list_dir(&self.images_dir)
    }
}

pub fn list_dir(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The Python tests' config: per_run 2, cap 3, min_favorites 5, blocklist bikini + thighs.
pub fn config(works: Vec<Work>) -> EngineConfig {
    EngineConfig {
        defaults: Defaults {
            per_run: 2,
            cap: 3,
            min_favorites: 5,
            ..Defaults::default()
        },
        blocklist: strings(&["bikini", "thighs"]),
        works,
    }
}

/// Opens the library and runs one fetch, like the Python `run()` helper.
pub fn run(
    env: &Env,
    cfg: &EngineConfig,
    api: &mut FakeSource,
) -> (BTreeMap<String, WorkReport>, Library) {
    let (reports, lib) = try_run(env, cfg, api, CancelFlag::new());
    (reports.expect("the run failed"), lib)
}

pub fn try_run(
    env: &Env,
    cfg: &EngineConfig,
    api: &mut FakeSource,
    cancel: CancelFlag,
) -> (Result<BTreeMap<String, WorkReport>, FetchError>, Library) {
    let names = cfg.work_names();
    let mut lib = Library::open(&env.db_path, &env.images_dir, &names).unwrap();
    let result = Fetcher::new(cfg, api, &mut lib, cancel).run();
    let reports = result.map(|reports| reports.into_iter().map(|r| (r.name.clone(), r)).collect());
    (reports, lib)
}
