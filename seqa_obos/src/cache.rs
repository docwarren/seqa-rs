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

//! The process-wide cache of loaded ontologies.

use std::sync::{LazyLock, RwLock, RwLockReadGuard, RwLockWriteGuard};

use tokio::sync::Mutex;

use crate::Error;
use crate::index::Ontology;
use crate::loader::{MAX_OBO_BYTES, fetch_ontology, object_size};
use crate::location;

/// An ontology together with the normalised location it was loaded from and the size of
/// its source object.
#[derive(Debug)]
pub(crate) struct LoadedOntology {
    pub(crate) key: String,
    pub(crate) size: u64,
    pub(crate) ontology: Ontology,
}

/// Holds the loaded ontologies in load order. `load_lock` lets one load run at a time.
#[derive(Debug, Default)]
pub(crate) struct OntologyCache {
    inner: RwLock<Vec<LoadedOntology>>,
    load_lock: Mutex<()>,
}

/// The cache used by the public API.
pub(crate) static GLOBAL: LazyLock<OntologyCache> = LazyLock::new(OntologyCache::new);

impl OntologyCache {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    fn loaded(&self) -> RwLockReadGuard<'_, Vec<LoadedOntology>> {
        self.inner.read().unwrap_or_else(|e| e.into_inner())
    }

    /// The loaded ontologies, read-locked until the guard is dropped, or `NotLoaded` if
    /// there are none.
    pub(crate) fn require_loaded(&self) -> Result<RwLockReadGuard<'_, Vec<LoadedOntology>>, Error> {
        let loaded = self.loaded();
        if loaded.is_empty() {
            return Err(Error::NotLoaded);
        }
        Ok(loaded)
    }

    fn loaded_for_update(&self) -> RwLockWriteGuard<'_, Vec<LoadedOntology>> {
        self.inner.write().unwrap_or_else(|e| e.into_inner())
    }

    fn is_loaded(&self, key: &str) -> bool {
        let loaded = self.loaded();
        loaded.iter().any(|entry| entry.key == key)
    }

    fn loaded_bytes(&self) -> u64 {
        let loaded = self.loaded();
        loaded.iter().map(|entry| entry.size).sum()
    }

    fn add(&self, entry: LoadedOntology) {
        let mut loaded = self.loaded_for_update();
        loaded.push(entry);
    }

    /// Normalises `location` and, unless it is already loaded, fetches it from its object
    /// store and adds it. Loads run one at a time, and an object that would take the
    /// loaded total over the limit is rejected before download. On failure the loaded set
    /// is unchanged.
    pub(crate) async fn load(&self, location: &str) -> Result<(), Error> {
        let _one_load_at_a_time = self.load_lock.lock().await;
        let url = location::normalise(location)?;
        let key = url.to_string();
        if self.is_loaded(&key) {
            return Ok(());
        }
        let (store, path) = location::open(&url)?;
        let size = object_size(store.as_ref(), &path, &key, MAX_OBO_BYTES).await?;
        let loaded_bytes = self.loaded_bytes();
        check_budget(&key, loaded_bytes, size)?;
        let (ontology, fetched_size) =
            fetch_ontology(store.as_ref(), &path, &key, MAX_OBO_BYTES).await?;
        check_budget(&key, loaded_bytes, fetched_size)?;
        self.add(LoadedOntology {
            key,
            size: fetched_size,
            ontology,
        });
        Ok(())
    }

    /// Normalises `location` and removes its ontology if it is loaded.
    pub(crate) fn unload(&self, location: &str) -> Result<(), Error> {
        let url = location::normalise(location)?;
        let key = url.to_string();
        let mut loaded = self.loaded_for_update();
        loaded.retain(|entry| entry.key != key);
        Ok(())
    }
}

/// Rejects an object of `size` bytes with `OverBudget` if it would take the
/// `loaded_bytes` already loaded over the limit.
fn check_budget(location: &str, loaded_bytes: u64, size: u64) -> Result<(), Error> {
    if loaded_bytes + size > MAX_OBO_BYTES {
        return Err(Error::OverBudget {
            location: location.to_string(),
            size,
            loaded: loaded_bytes,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;

    const MINI: &str = "./tests/fixtures/mini.obo";
    const MINI2: &str = "tests/fixtures/mini2.obo";

    fn keys(cache: &OntologyCache) -> Vec<String> {
        let loaded = cache.loaded();
        loaded.iter().map(|entry| entry.key.clone()).collect()
    }

    fn ontology_has(entry: &LoadedOntology, id: &str) -> bool {
        entry.ontology.terms.iter().any(|t| t.term.id == id)
    }

    fn has(cache: &OntologyCache, id: &str) -> bool {
        let loaded = cache.loaded();
        loaded.iter().any(|entry| ontology_has(entry, id))
    }

    fn file_url(relative: &str) -> String {
        let current = std::env::current_dir().unwrap();
        let path = current.join(relative);
        url::Url::from_file_path(path).unwrap().to_string()
    }

    fn assert_only_mini_loaded(cache: &OntologyCache) {
        let loaded_keys = keys(cache);
        let mini_url = file_url("tests/fixtures/mini.obo");
        assert_eq!(loaded_keys, [mini_url]);
    }

    #[test]
    fn empty_cache_has_nothing_loaded() {
        assert!(OntologyCache::new().loaded().is_empty());
    }

    #[tokio::test]
    async fn loading_the_same_location_twice_lists_it_once() {
        let cache = OntologyCache::new();
        cache.load(MINI).await.unwrap();
        cache.load(MINI).await.unwrap();
        assert_only_mini_loaded(&cache);
    }

    #[tokio::test]
    async fn relative_and_file_url_forms_are_the_same_location() {
        let cache = OntologyCache::new();
        let absolute = file_url("tests/fixtures/mini.obo");
        cache.load(MINI).await.unwrap();
        cache.load(&absolute).await.unwrap();
        let loaded_keys = keys(&cache);
        assert_eq!(loaded_keys, [absolute]);
    }

    #[tokio::test]
    async fn loaded_entry_records_the_object_size() {
        let cache = OntologyCache::new();
        cache.load(MINI).await.unwrap();
        let expected = std::fs::metadata(MINI).unwrap().len();
        let recorded = cache.loaded()[0].size;
        assert_eq!(recorded, expected);
    }

    #[tokio::test]
    async fn second_location_is_added_not_replaced() {
        let cache = OntologyCache::new();
        cache.load(MINI).await.unwrap();
        cache.load(MINI2).await.unwrap();
        let loaded_keys = keys(&cache);
        let mini_url = file_url("tests/fixtures/mini.obo");
        let mini2_url = file_url("tests/fixtures/mini2.obo");
        assert_eq!(loaded_keys, [mini_url, mini2_url]);
        assert!(has(&cache, "HP:0000252"));
        assert!(has(&cache, "MONDO:0001149"));
    }

    const MEGABYTE: u64 = 1_048_576;

    #[test]
    fn budget_within_the_limit_is_accepted() {
        check_budget("s3://b/k", 200 * MEGABYTE, 150 * MEGABYTE).unwrap();
    }

    #[test]
    fn budget_exactly_at_the_limit_is_accepted() {
        check_budget("s3://b/k", 300_000_000, 224_288_000).unwrap();
    }

    #[test]
    fn budget_over_the_limit_is_over_budget() {
        let err = check_budget("s3://b/k", 400 * MEGABYTE, 150 * MEGABYTE).unwrap_err();
        match err {
            Error::OverBudget {
                location,
                size,
                loaded,
            } => {
                assert_eq!(location, "s3://b/k");
                assert_eq!(size, 150 * MEGABYTE);
                assert_eq!(loaded, 400 * MEGABYTE);
            }
            e => panic!("unexpected {e:?}"),
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn concurrent_loads_of_the_same_location_list_it_once() {
        let cache = OntologyCache::new();
        let (first, second) = tokio::join!(cache.load(MINI), cache.load(MINI));
        first.unwrap();
        second.unwrap();
        assert_only_mini_loaded(&cache);
    }

    #[tokio::test]
    async fn unloading_one_of_two_keeps_the_other() {
        let cache = OntologyCache::new();
        cache.load(MINI).await.unwrap();
        cache.load(MINI2).await.unwrap();
        cache.unload(MINI2).unwrap();
        assert_only_mini_loaded(&cache);
        assert!(has(&cache, "HP:0000252"));
        assert!(!has(&cache, "MONDO:0001149"));
    }

    #[tokio::test]
    async fn unloading_frees_its_share_of_the_budget() {
        let cache = OntologyCache::new();
        cache.load(MINI).await.unwrap();
        cache.load(MINI2).await.unwrap();
        cache.unload(MINI).unwrap();
        let mini2_size = std::fs::metadata(MINI2).unwrap().len();
        let loaded_bytes = cache.loaded_bytes();
        assert_eq!(loaded_bytes, mini2_size);
    }

    #[tokio::test]
    async fn unloading_a_location_that_is_not_loaded_is_ok() {
        let cache = OntologyCache::new();
        cache.load(MINI).await.unwrap();
        cache.unload(MINI2).unwrap();
        assert_only_mini_loaded(&cache);
    }

    #[test]
    fn unloading_an_invalid_location_is_invalid_location() {
        let err = OntologyCache::new().unload("").unwrap_err();
        assert!(matches!(err, Error::InvalidLocation(_)), "{err:?}");
    }

    #[tokio::test]
    async fn unloading_by_file_url_removes_a_relative_load() {
        let cache = OntologyCache::new();
        cache.load(MINI).await.unwrap();
        let absolute = file_url("tests/fixtures/mini.obo");
        cache.unload(&absolute).unwrap();
        assert!(cache.loaded().is_empty());
    }

    #[tokio::test]
    async fn failed_load_keeps_the_loaded_set() {
        let cache = OntologyCache::new();
        cache.load(MINI).await.unwrap();
        let err = cache
            .load("./tests/fixtures/missing.obo")
            .await
            .unwrap_err();
        assert!(matches!(err, Error::NotFound(_)), "{err:?}");
        let err = cache.load("ftp://h/x.obo").await.unwrap_err();
        assert!(matches!(err, Error::InvalidLocation(_)), "{err:?}");
        assert_only_mini_loaded(&cache);
        assert!(has(&cache, "HP:0000252"));
    }
}
