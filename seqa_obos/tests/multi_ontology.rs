// Copyright 2026 Seqa23
//
// Author: Andrew Warren
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Several ontologies from different sources loaded together: merged ranking, equivalent
//! location forms, size limits enforced from what an HTTP server reports, and unloads
//! during a running load.
//!
//! Every test changes the process-wide ontologies, so they are serialised with `LOCK`,
//! and each one unloads what it loaded. The HTTP server binds 127.0.0.1 on an ephemeral
//! port.

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, MutexGuard};

use common::{assert_nothing_loaded, file_url, fixture_url, tmp_dir, unload_all};
use seqa_obos::{Error, SearchOptions, Term, load, search, search_obo_text, unload};

const MINI: &str = "./tests/fixtures/mini.obo";
const MINI2: &str = "tests/fixtures/mini2.obo";
const HP: &str = "./tests/fixtures/hp.obo";
const LIMIT_BYTES: u64 = 524_288_000;
const ONE_GIGABYTE: u64 = 1_073_741_824;

static LOCK: Mutex<()> = Mutex::const_new(());

async fn serial() -> MutexGuard<'static, ()> {
    LOCK.lock().await
}

fn blocking_serial() -> MutexGuard<'static, ()> {
    LOCK.blocking_lock()
}

/// What the test server answers for one path: the `Content-Length` of a HEAD response,
/// the `Content-Length` of a GET response, and the GET body. A body shorter than its
/// length is sent and the connection closed.
#[derive(Clone)]
struct Route {
    head_size: u64,
    get_size: u64,
    body: Vec<u8>,
}

impl Route {
    fn file(path: &str) -> Route {
        let body = std::fs::read(path).unwrap();
        let size = body.len() as u64;
        Route {
            head_size: size,
            get_size: size,
            body,
        }
    }

    fn reported(head_size: u64, get_size: u64) -> Route {
        Route {
            head_size,
            get_size,
            body: Vec::new(),
        }
    }

    fn with_head_size(self, head_size: u64) -> Route {
        Route { head_size, ..self }
    }

    fn response(&self, method: &str) -> Vec<u8> {
        if method != "GET" {
            return headers("200 OK", self.head_size);
        }
        let mut response = headers("200 OK", self.get_size);
        response.extend_from_slice(&self.body);
        response
    }
}

fn headers(status: &str, content_length: u64) -> Vec<u8> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {content_length}\r\nConnection: close\r\n\r\n"
    );
    head.into_bytes()
}

/// A local HTTP server and the request lines (`METHOD /path`) it has received.
struct Server {
    base: String,
    requests: Arc<StdMutex<Vec<String>>>,
}

impl Server {
    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    fn gets(&self, path: &str) -> usize {
        let wanted = format!("GET {path}");
        let requests = self.requests.lock().unwrap();
        requests.iter().filter(|line| **line == wanted).count()
    }
}

async fn read_request_line(socket: &mut tokio::net::TcpStream) -> Option<String> {
    let mut request = Vec::new();
    let mut buffer = [0u8; 1024];
    while !request.windows(4).any(|window| window == b"\r\n\r\n") {
        let read = socket.read(&mut buffer).await.ok()?;
        if read == 0 {
            return None;
        }
        request.extend_from_slice(&buffer[..read]);
    }
    let text = String::from_utf8_lossy(&request);
    let mut parts = text.split_whitespace();
    let method = parts.next()?;
    let path = parts.next()?;
    Some(format!("{method} {path}"))
}

async fn answer(
    mut socket: tokio::net::TcpStream,
    routes: Arc<HashMap<String, Route>>,
    requests: Arc<StdMutex<Vec<String>>>,
) {
    let Some(line) = read_request_line(&mut socket).await else {
        return;
    };
    requests.lock().unwrap().push(line.clone());
    let (method, path) = line.split_once(' ').unwrap();
    let response = match routes.get(path) {
        Some(route) => route.response(method),
        None => headers("404 Not Found", 0),
    };
    let _ = socket.write_all(&response).await;
    let _ = socket.shutdown().await;
}

/// Serves `routes` (path to route) for HEAD and GET; 404 for anything else.
async fn serve(routes: HashMap<String, Route>) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let routes = Arc::new(routes);
    let requests = Arc::new(StdMutex::new(Vec::new()));
    let recorded = Arc::clone(&requests);
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let connection = answer(socket, Arc::clone(&routes), Arc::clone(&recorded));
            tokio::spawn(connection);
        }
    });
    Server {
        base: format!("http://{address}"),
        requests,
    }
}

async fn search_with_limit(query: &str, limit: usize) -> Vec<Term> {
    let options = SearchOptions {
        limit,
        ..Default::default()
    };
    search(query, &options).await.unwrap()
}

fn ids_of(results: &[Term]) -> Vec<String> {
    results.iter().map(|term| term.id.clone()).collect()
}

async fn ids(query: &str) -> Vec<String> {
    let results = search_with_limit(query, 100).await;
    ids_of(&results)
}

fn ids_and_sources(results: &[Term]) -> Vec<(String, String)> {
    results
        .iter()
        .map(|term| (term.id.clone(), term.source.clone()))
        .collect()
}

fn pair(id: &str, source: &str) -> (String, String) {
    (id.to_string(), source.to_string())
}

fn file_size(path: &str) -> u64 {
    std::fs::metadata(path).unwrap().len()
}

fn stanza_id(stanza: &str) -> String {
    let id_line = stanza
        .lines()
        .find(|line| line.starts_with("id: "))
        .unwrap();
    id_line["id: ".len()..].to_string()
}

/// Every ID paired with every source, IDs in the given order and sources sorted: the
/// order merged search gives a term that is in each of `sources`.
fn each_id_once_per_source(ids: &[String], sources: &[String]) -> Vec<(String, String)> {
    let mut sorted_sources = sources.to_vec();
    sorted_sources.sort();
    let mut pairs = Vec::new();
    for id in ids {
        for source in &sorted_sources {
            pairs.push(pair(id, source));
        }
    }
    pairs
}

/// Asserts the local mini.obo and mini2.obo served at `mini2_url` are both loaded, and
/// nothing else matches "microcephaly" first.
async fn assert_local_mini_and_served_mini2_loaded(mini2_url: &str) {
    let results = search_with_limit("microcephaly", 2).await;
    let mini_url = fixture_url("mini.obo");
    let expected = [
        pair("HP:0000252", &mini_url),
        pair("MONDO:0001149", mini2_url),
    ];
    assert_eq!(ids_and_sources(&results), expected);
}

fn mini2_route() -> (String, Route) {
    let route = Route::file(MINI2);
    ("/mini2.obo".to_string(), route)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn http_and_local_ontologies_are_searched_together_and_unloaded_by_url() {
    let _guard = serial().await;
    let routes = HashMap::from([mini2_route()]);
    let server = serve(routes).await;
    let mini2_url = server.url("/mini2.obo");
    let mini2_with_dot_segment = server.url("/./mini2.obo");

    load(MINI).await.unwrap();
    load(&mini2_with_dot_segment).await.unwrap();
    assert_local_mini_and_served_mini2_loaded(&mini2_url).await;

    unload(&mini2_url).await.unwrap();
    let mondo = ids("mondo:").await;
    assert!(mondo.is_empty(), "{mondo:?}");
    let remaining = search_with_limit("microcephaly", 100).await;
    let mini_url = fixture_url("mini.obo");
    assert!(!remaining.is_empty());
    assert!(remaining.iter().all(|term| term.source == mini_url));

    unload(MINI).await.unwrap();
    assert_nothing_loaded().await;
}

#[tokio::test]
async fn unloading_by_relative_path_removes_a_file_url_load() {
    let _guard = serial().await;
    let mini_url = fixture_url("mini.obo");
    load(&mini_url).await.unwrap();
    unload(MINI).await.unwrap();
    assert_nothing_loaded().await;
}

#[tokio::test]
async fn unloading_by_percent_encoded_file_url_removes_a_path_with_spaces() {
    let _guard = serial().await;
    let dir = tmp_dir("obos-multi-ontology", "with space");
    let path = dir.join("mini copy.obo");
    std::fs::copy(MINI, &path).unwrap();
    let plain_path = path.to_str().unwrap();
    let encoded_url = file_url(&path);
    assert!(encoded_url.contains("%20"), "{encoded_url}");

    load(plain_path).await.unwrap();
    let results = search_with_limit("hp:0000252", 100).await;
    unload(&encoded_url).await.unwrap();
    let after_unload = search("hp:0000252", &SearchOptions::default()).await;
    unload(plain_path).await.unwrap();

    assert_eq!(
        ids_and_sources(&results),
        [pair("HP:0000252", &encoded_url)]
    );
    assert!(
        matches!(after_unload, Err(Error::NotLoaded)),
        "{after_unload:?}"
    );
    assert_nothing_loaded().await;
}

/// A relative path with a `..` segment and the `file://` URL it resolves to name the
/// same file, so the second load is a no-op and the term is listed once.
#[tokio::test]
async fn dot_dot_path_and_its_file_url_are_one_location() {
    let _guard = serial().await;
    let dot_dot_path = "tests/fixtures/../fixtures/mini.obo";
    let mini_url = fixture_url("mini.obo");

    load(dot_dot_path).await.unwrap();
    load(&mini_url).await.unwrap();
    let results = search_with_limit("hp:0000252", 100).await;
    unload_all(&[dot_dot_path, &mini_url]).await;

    assert_eq!(ids_and_sources(&results), [pair("HP:0000252", &mini_url)]);
    assert_nothing_loaded().await;
}

#[tokio::test]
async fn merged_ranking_is_by_tier_then_name_not_load_order() {
    let _guard = serial().await;
    load(MINI2).await.unwrap();
    load(MINI).await.unwrap();

    let small_head = ids("small head").await;
    assert_eq!(small_head, ["HP:0040196", "HP:0000252", "MONDO:0001149"]);
    let first_two = search_with_limit("small head", 2).await;
    assert_eq!(ids_of(&first_two), ["HP:0040196", "HP:0000252"]);
    let first_one = search_with_limit("small head", 1).await;
    assert_eq!(ids_of(&first_one), ["HP:0040196"]);

    let microcephaly = search_with_limit("microcephaly", 2).await;
    let mini_url = fixture_url("mini.obo");
    let mini2_url = fixture_url("mini2.obo");
    let expected = [
        pair("HP:0000252", &mini_url),
        pair("MONDO:0001149", &mini2_url),
    ];
    assert_eq!(ids_and_sources(&microcephaly), expected);

    unload_all(&[MINI, MINI2]).await;
    assert_nothing_loaded().await;
}

/// mini.obo and a copy of it at another path: every term appears once per ontology,
/// adjacent and ordered by source, and the limit counts the merged list.
#[tokio::test]
async fn same_term_in_two_ontologies_is_listed_once_per_ontology_and_limit_counts_both() {
    let _guard = serial().await;
    let dir = tmp_dir("obos-multi-ontology", "copy");
    let copy_path = dir.join("mini.obo");
    std::fs::copy(MINI, &copy_path).unwrap();
    let copy = copy_path.to_str().unwrap();
    let sources = [fixture_url("mini.obo"), file_url(&copy_path)];

    load(MINI).await.unwrap();
    let single = ids("microceph").await;
    load(copy).await.unwrap();
    let merged = search_with_limit("microceph", 100).await;
    let first_five = search_with_limit("microceph", 5).await;
    unload_all(&[MINI, copy]).await;

    assert!(single.len() >= 3, "{single:?}");
    let expected = each_id_once_per_source(&single, &sources);
    assert_eq!(ids_and_sources(&merged), expected);
    assert_eq!(ids_and_sources(&first_five), expected[..5]);
    assert_nothing_loaded().await;
}

#[tokio::test]
async fn obo_text_search_covers_every_loaded_ontology_in_search_order() {
    let _guard = serial().await;
    load(MINI).await.unwrap();
    load(MINI2).await.unwrap();

    let options = SearchOptions::default();
    let stanzas = search_obo_text("microcephaly", &options).await.unwrap();
    let stanza_ids: Vec<String> = stanzas.iter().map(|stanza| stanza_id(stanza)).collect();
    let search_ids = ids("microcephaly").await;
    let two = SearchOptions {
        limit: 2,
        ..Default::default()
    };
    let first_two = search_obo_text("microcephaly", &two).await.unwrap();
    unload_all(&[MINI, MINI2]).await;

    assert_eq!(stanza_ids, search_ids);
    assert_eq!(first_two.len(), 2);
    assert!(
        first_two[0].starts_with("[Term]\nid: HP:0000252\n"),
        "{}",
        first_two[0]
    );
    assert!(
        first_two[1].starts_with("[Term]\nid: MONDO:0001149\n"),
        "{}",
        first_two[1]
    );
    assert_nothing_loaded().await;
}

/// Sizes are taken from the HTTP server's headers. Objects rejected after HEAD are
/// never requested with GET; an object whose GET reports a size over 500 MB is rejected
/// before its body is read. Each failure leaves the two loaded ontologies in place.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn http_size_failures_skip_the_download_and_keep_both_ontologies() {
    let _guard = serial().await;
    let mini2_size = file_size(MINI2);
    let loaded_bytes = file_size(MINI) + mini2_size;
    let over_budget_size = LIMIT_BYTES - loaded_bytes + 1;
    let routes = HashMap::from([
        mini2_route(),
        (
            "/huge.obo".to_string(),
            Route::reported(ONE_GIGABYTE, ONE_GIGABYTE),
        ),
        (
            "/over.obo".to_string(),
            Route::reported(over_budget_size, over_budget_size),
        ),
        (
            "/grows.obo".to_string(),
            Route::reported(mini2_size, ONE_GIGABYTE),
        ),
    ]);
    let server = serve(routes).await;
    let mini2_url = server.url("/mini2.obo");
    load(MINI).await.unwrap();
    load(&mini2_url).await.unwrap();
    assert_local_mini_and_served_mini2_loaded(&mini2_url).await;

    let huge_url = server.url("/huge.obo");
    match load(&huge_url).await {
        Err(Error::TooLarge { location, size }) => {
            assert_eq!(location, huge_url);
            assert_eq!(size, ONE_GIGABYTE);
        }
        other => panic!("expected TooLarge, got {other:?}"),
    }
    assert_eq!(
        server.gets("/huge.obo"),
        0,
        "body of a too-large object requested"
    );
    assert_local_mini_and_served_mini2_loaded(&mini2_url).await;

    let over_url = server.url("/over.obo");
    match load(&over_url).await {
        Err(Error::OverBudget {
            location,
            size,
            loaded,
        }) => {
            assert_eq!(location, over_url);
            assert_eq!(size, over_budget_size);
            assert_eq!(loaded, loaded_bytes);
        }
        other => panic!("expected OverBudget, got {other:?}"),
    }
    assert_eq!(
        server.gets("/over.obo"),
        0,
        "body of an over-budget object requested"
    );
    assert_local_mini_and_served_mini2_loaded(&mini2_url).await;

    let grows_url = server.url("/grows.obo");
    match load(&grows_url).await {
        Err(Error::TooLarge { location, size }) => {
            assert_eq!(location, grows_url);
            assert_eq!(size, ONE_GIGABYTE);
        }
        other => panic!("expected TooLarge from the GET size, got {other:?}"),
    }
    assert_local_mini_and_served_mini2_loaded(&mini2_url).await;

    unload_all(&[MINI, &mini2_url]).await;
    assert_nothing_loaded().await;
}

/// An object that only fits once mini2 is unloaded: rejected while mini and mini2 are
/// loaded, accepted after mini2 is unloaded.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unloading_frees_room_for_an_object_that_did_not_fit() {
    let _guard = serial().await;
    let mini_size = file_size(MINI);
    let fits_without_mini2 = LIMIT_BYTES - mini_size;
    let mini2_body = Route::file(MINI2);
    let routes = HashMap::from([
        mini2_route(),
        (
            "/fits-alone.obo".to_string(),
            mini2_body.with_head_size(fits_without_mini2),
        ),
    ]);
    let server = serve(routes).await;
    let mini2_url = server.url("/mini2.obo");
    let fits_alone_url = server.url("/fits-alone.obo");
    load(MINI).await.unwrap();
    load(&mini2_url).await.unwrap();

    let rejected = load(&fits_alone_url).await;
    assert!(
        matches!(rejected, Err(Error::OverBudget { .. })),
        "{rejected:?}"
    );
    unload(&mini2_url).await.unwrap();
    load(&fits_alone_url).await.unwrap();
    let results = search_with_limit("microcephaly", 2).await;

    unload_all(&[MINI, &fits_alone_url]).await;
    let mini_url = fixture_url("mini.obo");
    let expected = [
        pair("HP:0000252", &mini_url),
        pair("MONDO:0001149", &fits_alone_url),
    ];
    assert_eq!(ids_and_sources(&results), expected);
    assert_nothing_loaded().await;
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .unwrap()
}

/// An unload sent while hp.obo is still loading waits for the load to finish and then
/// removes it, so hp.obo ends up not loaded and only mini.obo is searched.
#[test]
fn an_unload_during_a_slow_load_waits_for_it_and_then_removes_it() {
    let _guard = blocking_serial();
    let runtime = runtime();
    runtime.block_on(load(MINI)).unwrap();

    let loading = runtime.spawn(load(HP));
    std::thread::sleep(Duration::from_millis(100));
    runtime.block_on(unload(HP)).unwrap();
    let load_finished_first = loading.is_finished();
    runtime.block_on(loading).unwrap().unwrap();
    let results = runtime.block_on(search_with_limit("microcephaly", 100));
    runtime.block_on(unload_all(&[MINI]));

    assert!(
        load_finished_first,
        "unload returned before the running load finished"
    );
    let mini_url = fixture_url("mini.obo");
    assert!(!results.is_empty());
    assert!(
        results.iter().all(|term| term.source == mini_url),
        "{results:?}"
    );
    runtime.block_on(assert_nothing_loaded());
}
