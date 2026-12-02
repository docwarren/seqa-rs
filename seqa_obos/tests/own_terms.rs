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

//! Only a file's own terms, those whose ID prefix matches its `ontology:` header, are
//! searchable. Every test changes the process-wide ontologies, so they are serialised
//! with `LOCK`, and each one unloads what it loaded.

mod common;

use tokio::sync::{Mutex, MutexGuard};

use common::{assert_nothing_loaded, fixture_url, unload_all};
use seqa_obos::{SearchOptions, Term, load, search};

const MINI: &str = "./tests/fixtures/mini.obo";
const HP: &str = "./tests/fixtures/hp.obo";
const IMPORTS: &str = "./tests/fixtures/imports.obo";
const NO_HEADER: &str = "./tests/fixtures/no_header.obo";
const UNMATCHED_HEADER: &str = "./tests/fixtures/unmatched_header.obo";
const UPPER_CASE_HEADER: &str = "./tests/fixtures/upper_case_header.obo";

static LOCK: Mutex<()> = Mutex::const_new(());

async fn serial() -> MutexGuard<'static, ()> {
    LOCK.lock().await
}

async fn found(query: &str) -> Vec<Term> {
    search(query, &SearchOptions::default()).await.unwrap()
}

async fn found_ids(query: &str) -> Vec<String> {
    let terms = found(query).await;
    terms.into_iter().map(|term| term.id).collect()
}

#[tokio::test]
async fn imported_stubs_and_url_ids_are_not_searchable() {
    let _guard = serial().await;
    load(IMPORTS).await.unwrap();

    assert_eq!(found_ids("microcephaly").await, ["MONDO:0001149"]);
    assert!(found_ids("heart").await.is_empty());
    assert!(found_ids("homo sapiens").await.is_empty());

    unload_all(&[IMPORTS]).await;
    assert_nothing_loaded().await;
}

#[tokio::test]
async fn a_header_with_an_obo_extension_keeps_its_own_terms() {
    let _guard = serial().await;
    load(HP).await.unwrap();

    assert_eq!(found_ids("HP:0000252").await, ["HP:0000252"]);

    unload_all(&[HP]).await;
    assert_nothing_loaded().await;
}

#[tokio::test]
async fn a_header_in_upper_case_keeps_its_own_terms() {
    let _guard = serial().await;
    load(UPPER_CASE_HEADER).await.unwrap();

    assert_eq!(found_ids("myocardial infarction").await, ["MONDO:0005068"]);

    unload_all(&[UPPER_CASE_HEADER]).await;
    assert_nothing_loaded().await;
}

#[tokio::test]
async fn a_term_imported_by_another_file_comes_back_once_from_its_own_file() {
    let _guard = serial().await;
    load(MINI).await.unwrap();
    load(IMPORTS).await.unwrap();

    let microcephaly: Vec<Term> = found("microcephaly")
        .await
        .into_iter()
        .filter(|term| term.id == "HP:0000252")
        .collect();

    assert_eq!(microcephaly.len(), 1);
    assert_eq!(microcephaly[0].source, fixture_url("mini.obo"));
    unload_all(&[MINI, IMPORTS]).await;
    assert_nothing_loaded().await;
}

#[tokio::test]
async fn a_file_without_a_header_ontology_keeps_every_term() {
    let _guard = serial().await;
    load(NO_HEADER).await.unwrap();

    let mut ids = found_ids("myocardial infarction").await;
    ids.sort();

    assert_eq!(ids, ["HP:0001658", "MONDO:0005068"]);
    unload_all(&[NO_HEADER]).await;
    assert_nothing_loaded().await;
}

#[tokio::test]
async fn a_header_that_matches_no_term_keeps_every_term() {
    let _guard = serial().await;
    load(UNMATCHED_HEADER).await.unwrap();

    let mut ids = found_ids("myocardial").await;
    ids.sort();

    assert_eq!(ids, ["HP:0001658", "HP:0006690"]);
    unload_all(&[UNMATCHED_HEADER]).await;
    assert_nothing_loaded().await;
}
