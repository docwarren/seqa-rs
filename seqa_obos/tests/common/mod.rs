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

//! Helpers shared by the integration tests. Each test binary uses only some of them.

#![allow(dead_code)]

use std::path::{Path, PathBuf};

use seqa_obos::{Error, SearchOptions, search, unload};

/// The `file://` URL of an absolute path.
pub fn file_url(path: &Path) -> String {
    url::Url::from_file_path(path).unwrap().to_string()
}

/// The normalised location of `tests/fixtures/<name>`, as results name it in `source`.
pub fn fixture_url(name: &str) -> String {
    let current = std::env::current_dir().unwrap();
    let path = current.join("tests/fixtures").join(name);
    file_url(&path)
}

/// A fresh, empty directory `<group>/<name>` under cargo's per-test-target temp dir.
pub fn tmp_dir(group: &str, name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(group)
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Unloads every location, failing the test if one can't be unloaded.
pub async fn unload_all(locations: &[&str]) {
    for location in locations {
        unload(location).await.unwrap();
    }
}

/// Runs `future` to completion on a fresh single-threaded runtime, for sync tests.
pub fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

/// Asserts that no ontology is loaded.
pub async fn assert_nothing_loaded() {
    let err = search("microcephaly", &SearchOptions::default())
        .await
        .unwrap_err();
    assert!(matches!(err, Error::NotLoaded), "{err:?}");
}
