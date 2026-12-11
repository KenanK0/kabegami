//! Ported from `legacy/tests/test_wallhaven.py`: the real client over a scripted transport.

use std::collections::VecDeque;

use kabegami_core::wallhaven::{
    ClientOptions, Clock, HttpResponse, Search, Sorting, Transport, TransportError, WallhavenApi,
    WallhavenClient,
};

#[derive(Default)]
struct FakeTransport {
    responses: VecDeque<Result<HttpResponse, TransportError>>,
    calls: Vec<(String, Vec<(&'static str, String)>)>,
}

impl Transport for FakeTransport {
    fn get(
        &mut self,
        url: &str,
        params: &[(&'static str, String)],
    ) -> Result<HttpResponse, TransportError> {
        self.calls.push((url.into(), params.to_vec()));
        self.responses
            .pop_front()
            .expect("no scripted response left")
    }
}

/// Time stands still; sleeps are only recorded.
#[derive(Default)]
struct FakeClock {
    sleeps: Vec<f64>,
}

impl Clock for FakeClock {
    fn now(&self) -> f64 {
        0.0
    }

    fn sleep(&mut self, seconds: f64) {
        self.sleeps.push(seconds);
    }
}

type Client = WallhavenClient<FakeTransport, FakeClock>;

fn status(code: u16) -> Result<HttpResponse, TransportError> {
    Ok(HttpResponse {
        status: code,
        body: b"bytes".to_vec(),
    })
}

fn json(code: u16, body: serde_json::Value) -> Result<HttpResponse, TransportError> {
    Ok(HttpResponse {
        status: code,
        body: body.to_string().into_bytes(),
    })
}

fn search_ok() -> Result<HttpResponse, TransportError> {
    json(
        200,
        serde_json::json!({
            "data": [{"id": "abc", "path": "https://w/abc.jpg", "favorites": 12}],
            "meta": {"current_page": 1, "last_page": 4}
        }),
    )
}

fn make_client(responses: Vec<Result<HttpResponse, TransportError>>) -> Client {
    let transport = FakeTransport {
        responses: responses.into(),
        calls: Vec::new(),
    };
    WallhavenClient::with_parts(
        transport,
        FakeClock::default(),
        ClientOptions {
            min_interval: 0.0,
            ..ClientOptions::default()
        },
    )
}

fn discovery_search() -> Search<'static> {
    Search {
        query: None,
        categories: "010",
        sorting: Sorting::Favorites,
        page: 1,
        top_range: None,
    }
}

fn param<'a>(params: &'a [(&'static str, String)], name: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.as_str())
}

#[test]
fn search_builds_an_exact_tag_query() {
    let mut client = make_client(vec![search_ok()]);
    let page = client
        .search(&Search {
            query: Some("id:1394"),
            categories: "110",
            sorting: Sorting::Toplist,
            page: 1,
            top_range: Some("1M"),
        })
        .unwrap();

    let params = &client.transport().calls[0].1;
    assert_eq!(param(params, "q"), Some("id:1394"));
    assert_eq!(param(params, "purity"), Some("100"));
    assert_eq!(param(params, "topRange"), Some("1M"));
    assert_eq!(param(params, "atleast"), Some("1920x1080"));
    assert_eq!(param(params, "ratios"), Some("16x9"));
    assert_eq!(page.items[0].id, "abc");
    assert_eq!(page.items[0].favorites, 12);
    assert_eq!(page.last_page, 4);
}

#[test]
fn rate_limit_pauses_then_retries() {
    let mut client = make_client(vec![status(429), search_ok()]);
    let page = client.search(&discovery_search()).unwrap();
    assert!(!page.items.is_empty());
    assert_eq!(client.clock().sleeps, vec![60.0]);
}

#[test]
fn server_errors_and_timeouts_are_retried_with_backoff() {
    let mut client = make_client(vec![
        status(503),
        Err(TransportError::Timeout("slow".into())),
        search_ok(),
    ]);
    assert!(!client.search(&discovery_search()).unwrap().items.is_empty());
    assert_eq!(client.clock().sleeps, vec![5.0, 15.0]);
}

#[test]
fn gives_up_after_the_last_retry() {
    let mut client = make_client(vec![status(500), status(500), status(500), status(500)]);
    assert!(client.search(&discovery_search()).is_err());
}

#[test]
fn missing_wallpaper_returns_none() {
    let mut client = make_client(vec![status(404)]);
    assert_eq!(client.wallpaper("gone").unwrap(), None);
}

#[test]
fn wallpaper_tags_are_lowercased_with_ids() {
    let payload = serde_json::json!({"data": {"id": "abc", "path": "p", "favorites": 3,
        "uploader": {"username": "someone", "group": "User"}, "source": " https://www.pixiv.net/artworks/1 ",
        "tags": [{"id": 1394, "name": "One Piece"}, {"id": 5, "name": "Ocean "}]}});
    let mut client = make_client(vec![json(200, payload)]);
    let info = client.wallpaper("abc").unwrap().unwrap();
    assert_eq!(info.tag_names, vec!["one piece", "ocean"]);
    assert_eq!(info.tag_ids, vec![1394, 5]);
    assert_eq!(info.favorites, 3);
    assert_eq!(info.credits.uploader.as_deref(), Some("someone"));
    let source = info.credits.source.as_deref();
    assert_eq!(source, Some("https://www.pixiv.net/artworks/1"));
}

#[test]
fn download_failure_returns_none_instead_of_raising() {
    let mut client = make_client(vec![status(403)]);
    assert_eq!(client.download("https://w/abc.jpg"), None);
}

// -- Behaviour the Python tests never covered -------------------------------------------------

#[test]
fn a_429_on_the_last_attempt_gives_up_without_pausing_again() {
    let mut client = make_client(vec![status(429), status(429), status(429), status(429)]);
    let err = client.search(&discovery_search()).unwrap_err();
    assert!(err.0.contains("HTTP 429"), "{err}");
    assert_eq!(client.clock().sleeps, vec![60.0, 60.0, 60.0]);
}

#[test]
fn another_client_error_fails_at_once() {
    let mut client = make_client(vec![status(403)]);
    let err = client.search(&discovery_search()).unwrap_err();
    assert!(err.0.contains("HTTP 403"), "{err}");
    assert_eq!(client.transport().calls.len(), 1);
    assert!(client.clock().sleeps.is_empty());
}

#[test]
fn api_calls_are_spaced_out() {
    let transport = FakeTransport {
        responses: vec![search_ok(), search_ok()].into(),
        calls: Vec::new(),
    };
    // The fake clock never moves, so the second call waits the whole interval.
    let mut client =
        WallhavenClient::with_parts(transport, FakeClock::default(), ClientOptions::default());
    client.search(&discovery_search()).unwrap();
    client.search(&discovery_search()).unwrap();
    assert_eq!(client.clock().sleeps, vec![1.4]);
}

#[test]
fn only_api_calls_are_counted_not_downloads() {
    let tags = serde_json::json!({"data": {"id": "abc", "path": "https://w/abc.jpg", "favorites": 3, "tags": []}});
    let mut client = make_client(vec![search_ok(), json(200, tags), status(200)]);
    client.search(&discovery_search()).unwrap();
    client.wallpaper("abc").unwrap();
    client.download("https://w/abc.jpg").unwrap();
    assert_eq!(client.api_calls(), 2);
}

#[test]
fn search_results_carry_their_preview_and_size() {
    let mut client = make_client(vec![json(
        200,
        serde_json::json!({
            "data": [{
                "id": "abc", "path": "https://w/abc.jpg", "favorites": 12,
                "dimension_x": 3840, "dimension_y": 2160,
                "thumbs": {"large": "https://th/lg/abc.jpg", "small": "https://th/small/abc.jpg"}
            }],
            "meta": {"current_page": 1, "last_page": 1}
        }),
    )]);
    let page = client.search(&discovery_search()).unwrap();
    let item = &page.items[0];
    assert_eq!(item.thumb.as_deref(), Some("https://th/small/abc.jpg"));
    assert_eq!((item.width, item.height), (3840, 2160));
}

#[test]
fn the_tag_search_page_is_fetched_from_the_website_and_throttled() {
    let mut client = make_client(vec![Ok(HttpResponse {
        status: 200,
        body: b"<div id=\"taglist\"></div>".to_vec(),
    })]);
    let html = client.tag_search_page("frieren").unwrap().unwrap();
    assert!(html.contains("taglist"));
    let (url, params) = &client.transport().calls[0];
    assert_eq!(url, "https://wallhaven.cc/tag/search");
    assert_eq!(param(params, "q"), Some("frieren"));
    assert_eq!(client.api_calls(), 1);
}
