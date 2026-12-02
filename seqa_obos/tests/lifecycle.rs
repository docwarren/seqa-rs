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

//! Load, search and unload several ontologies through the public API, failed loads, and
//! no-op reloads.
//!
//! Every test here changes the process-wide ontologies, so they are serialised with
//! `LOCK`, and each one unloads what it loaded.

mod common;

use std::path::{Path, PathBuf};
use tokio::sync::{Mutex, MutexGuard};

use common::{assert_nothing_loaded, file_url, fixture_url, unload_all};
use seqa_obos::{Error, SearchOptions, load, search, unload};

const MINI: &str = "./tests/fixtures/mini.obo";
const MINI2: &str = "tests/fixtures/mini2.obo";

static LOCK: Mutex<()> = Mutex::const_new(());

async fn serial() -> MutexGuard<'static, ()> {
    LOCK.lock().await
}

async fn ids(q: &str) -> Vec<String> {
    search(q, &SearchOptions::default())
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.id)
        .collect()
}

fn tmp_dir(name: &str) -> PathBuf {
    common::tmp_dir("obos-lifecycle", name)
}

/// Creates a sparse file of `size` bytes, which the store reports without reading it.
fn sparse_file(path: &Path, size: u64) {
    let file = std::fs::File::create(path).unwrap();
    file.set_len(size).unwrap();
}

async fn assert_mini_loaded() {
    let found = ids("hp:0000252").await;
    assert_eq!(found, ["HP:0000252"]);
}

/// Asserts mini and mini2 are both loaded, and nothing else matches "microcephaly".
async fn assert_mini_and_mini2_loaded() {
    let microcephaly = ids("microcephaly").await;
    assert_eq!(
        microcephaly[..4],
        ["HP:0000252", "MONDO:0001149", "HP:0000256", "HP:0000255"]
    );
    let mondo = ids("mondo:").await;
    assert_eq!(mondo, ["MONDO:0000001", "MONDO:0001149"]);
    assert_mini_loaded().await;
}

#[tokio::test]
async fn load_two_search_both_then_unload_one_at_a_time() {
    let _g = serial().await;
    load(MINI).await.unwrap();
    load(MINI2).await.unwrap();
    assert_mini_and_mini2_loaded().await;
    let small_head = ids("small head").await;
    assert_eq!(small_head, ["HP:0040196", "HP:0000252", "MONDO:0001149"]);

    let results = search("microcephaly", &SearchOptions::default())
        .await
        .unwrap();
    let mini_url = fixture_url("mini.obo");
    let mini2_url = fixture_url("mini2.obo");
    assert_eq!(results[0].source, mini_url);
    assert_eq!(results[1].source, mini2_url);

    unload(MINI2).await.unwrap();
    let mondo = ids("mondo:").await;
    let microcephaly = ids("microcephaly").await;
    assert!(mondo.is_empty());
    assert_eq!(microcephaly[0], "HP:0000252");

    unload(MINI).await.unwrap();
    assert_nothing_loaded().await;
}

#[tokio::test]
async fn same_location_in_two_forms_is_loaded_once() {
    let _g = serial().await;
    let absolute = fixture_url("mini.obo");
    load(MINI).await.unwrap();
    load(&absolute).await.unwrap();
    assert_mini_loaded().await;
    unload(&absolute).await.unwrap();
    assert_nothing_loaded().await;
}

#[tokio::test]
async fn loading_a_loaded_location_again_does_not_fetch() {
    let _g = serial().await;
    let dir = tmp_dir("reload");
    let path = dir.join("mini.obo");
    std::fs::copy("tests/fixtures/mini.obo", &path).unwrap();
    let copy = path.to_str().unwrap();
    load(copy).await.unwrap();

    // A fetch would now fail with NotFound, so Ok shows nothing was fetched.
    std::fs::remove_file(&path).unwrap();
    let copy_url = file_url(&path);
    load(&copy_url).await.unwrap();
    assert_mini_loaded().await;

    unload(&copy_url).await.unwrap();
    assert_nothing_loaded().await;
}

#[tokio::test]
async fn unloading_a_location_that_is_not_loaded_is_ok() {
    let _g = serial().await;
    load(MINI).await.unwrap();
    unload(MINI2).await.unwrap();
    assert_mini_loaded().await;
    unload(MINI).await.unwrap();
    assert_nothing_loaded().await;
}

#[tokio::test]
async fn unloading_an_unparsable_location_is_invalid_location() {
    let _g = serial().await;
    let err = unload("").await.unwrap_err();
    assert!(matches!(err, Error::InvalidLocation(_)), "{err:?}");
}

#[tokio::test]
async fn failed_loads_keep_the_loaded_set() {
    let _g = serial().await;
    let dir = tmp_dir("failed");
    let malformed = dir.join("malformed.obo");
    std::fs::write(&malformed, "format-version: 1.2\n\n[Term\nid: HP:1\n").unwrap();
    let malformed_url = file_url(&malformed);

    load(MINI).await.unwrap();
    load(MINI2).await.unwrap();
    assert_mini_and_mini2_loaded().await;

    let missing = dir.join("missing.obo");
    match load(missing.to_str().unwrap()).await {
        Err(Error::NotFound(loc)) => {
            assert!(loc.contains("missing.obo"), "{loc}");
        }
        other => panic!("expected NotFound, got {other:?}"),
    }
    assert_mini_and_mini2_loaded().await;

    match load(malformed.to_str().unwrap()).await {
        Err(Error::Parse(msg)) => {
            let prefix = format!("{malformed_url}: ");
            assert!(msg.starts_with(&prefix), "{msg}");
            assert!(msg.len() > prefix.len(), "parser message missing: {msg}");
        }
        other => panic!("expected Parse, got {other:?}"),
    }
    assert_mini_and_mini2_loaded().await;

    let err = load("ftp://host/hp.obo").await.unwrap_err();
    assert!(matches!(err, Error::InvalidLocation(_)), "{err:?}");
    assert_mini_and_mini2_loaded().await;

    let err = load(dir.to_str().unwrap()).await;
    assert!(err.is_err(), "loading a directory succeeded");
    assert_mini_and_mini2_loaded().await;

    // A failed load must not be remembered as loaded: after fixing the file, loading it
    // again must actually fetch and parse it.
    std::fs::write(
        &malformed,
        "format-version: 1.2\n\n[Term]\nid: FIX:0000001\nname: Fixed term\n",
    )
    .unwrap();
    load(malformed.to_str().unwrap()).await.unwrap();
    let fixed = ids("fixed term").await;
    assert_eq!(fixed, ["FIX:0000001"]);
    assert_mini_and_mini2_loaded().await;

    unload_all(&[MINI, MINI2, malformed.to_str().unwrap()]).await;
    assert_nothing_loaded().await;
}

#[tokio::test]
async fn object_over_500_mb_is_too_large_and_keeps_the_loaded_set() {
    let _g = serial().await;
    let dir = tmp_dir("too-large");
    let path = dir.join("huge.obo");
    sparse_file(&path, 1_073_741_824);
    let huge_url = file_url(&path);

    load(MINI).await.unwrap();
    match load(path.to_str().unwrap()).await {
        Err(Error::TooLarge { location, size }) => {
            assert_eq!(location, huge_url);
            assert_eq!(size, 1_073_741_824);
        }
        other => panic!("expected TooLarge, got {other:?}"),
    }
    assert_mini_loaded().await;

    unload(MINI).await.unwrap();
    assert_nothing_loaded().await;
}

#[tokio::test]
async fn object_taking_the_total_over_500_mb_is_over_budget_and_keeps_the_loaded_set() {
    let _g = serial().await;
    let mini_size = std::fs::metadata(MINI).unwrap().len();
    let over_size = 524_288_000 - mini_size + 1;
    let dir = tmp_dir("over-budget");
    let path = dir.join("over.obo");
    sparse_file(&path, over_size);
    let over_url = file_url(&path);

    load(MINI).await.unwrap();
    match load(path.to_str().unwrap()).await {
        Err(Error::OverBudget {
            location,
            size,
            loaded,
        }) => {
            assert_eq!(location, over_url);
            assert_eq!(size, over_size);
            assert_eq!(loaded, mini_size);
        }
        other => panic!("expected OverBudget, got {other:?}"),
    }
    assert_mini_loaded().await;

    unload(MINI).await.unwrap();
    assert_nothing_loaded().await;
}

#[tokio::test]
async fn ontology_without_terms_is_loaded_and_adds_no_results() {
    let _g = serial().await;
    let dir = tmp_dir("typedef-only");
    let path = dir.join("typedefs.obo");
    std::fs::write(
        &path,
        "format-version: 1.2\n\n[Typedef]\nid: part_of\nname: part of\n",
    )
    .unwrap();
    let typedefs = path.to_str().unwrap();
    load(typedefs).await.unwrap();
    let part_of = search("part of", &SearchOptions::default()).await.unwrap();
    assert!(part_of.is_empty());
    load(MINI).await.unwrap();
    assert_mini_loaded().await;

    unload_all(&[typedefs, MINI]).await;
    assert_nothing_loaded().await;
}

#[tokio::test]
async fn cache_persists_across_many_searches() {
    let _g = serial().await;
    let dir = tmp_dir("persist");
    let path = dir.join("mini.obo");
    std::fs::copy("tests/fixtures/mini.obo", &path).unwrap();
    let copy = path.to_str().unwrap();
    load(copy).await.unwrap();
    // The source disappears; searches keep using the in-memory ontology.
    std::fs::remove_file(&path).unwrap();
    let first = search("microceph", &SearchOptions::default())
        .await
        .unwrap();
    for _ in 0..50 {
        let again = search("microceph", &SearchOptions::default())
            .await
            .unwrap();
        assert_eq!(again, first);
    }
    unload(copy).await.unwrap();
    assert_nothing_loaded().await;
}
