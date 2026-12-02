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

//! Concurrent searches, loads and unloads against the process-wide ontologies.
//!
//! Tests are serialised with `LOCK` because they all change the global ontologies, and
//! each one unloads what it loaded.

mod common;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use common::{assert_nothing_loaded, unload_all};
use seqa_obos::{SearchOptions, load, search, unload};

const MINI: &str = "./tests/fixtures/mini.obo";
const MINI2: &str = "./tests/fixtures/mini2.obo";
const HP: &str = "./tests/fixtures/hp.obo";

static LOCK: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .unwrap()
}

fn ids(rt: &tokio::runtime::Runtime, q: &str) -> Vec<String> {
    rt.block_on(search(q, &SearchOptions::default()))
        .unwrap()
        .into_iter()
        .map(|t| t.id)
        .collect()
}

fn unload_all_and_check(rt: &tokio::runtime::Runtime, locations: &[&str]) {
    rt.block_on(unload_all(locations));
    rt.block_on(assert_nothing_loaded());
}

/// Many threads search while the main thread keeps loading and unloading mini2 with mini
/// loaded. Every result list must be exactly the result for mini alone or for both, never
/// a partial list, an error or a panic.
#[test]
fn searches_during_load_and_unload_see_one_whole_set() {
    let _g = serial();
    let rt = runtime();
    const Q: &str = "microcephaly";

    rt.block_on(load(MINI)).unwrap();
    let mini_alone = ids(&rt, Q);
    rt.block_on(load(MINI2)).unwrap();
    let both = ids(&rt, Q);
    rt.block_on(unload(MINI2)).unwrap();
    assert!(
        mini_alone.len() > 1 && mini_alone.iter().all(|i| i.starts_with("HP:")),
        "{mini_alone:?}"
    );
    assert!(both.contains(&"MONDO:0001149".to_string()), "{both:?}");
    assert_eq!(both.len(), mini_alone.len() + 1);

    let stop = AtomicBool::new(false);
    let seen_mini_alone = AtomicUsize::new(0);
    let seen_both = AtomicUsize::new(0);
    std::thread::scope(|s| {
        let mut handles = Vec::new();
        for _ in 0..8 {
            handles.push(s.spawn(|| {
                let mut n = 0usize;
                while !stop.load(Ordering::Relaxed) || n == 0 {
                    let got = ids(&rt, Q);
                    if got == mini_alone {
                        seen_mini_alone.fetch_add(1, Ordering::Relaxed);
                    } else if got == both {
                        seen_both.fetch_add(1, Ordering::Relaxed);
                    } else {
                        panic!("partial result: {got:?}");
                    }
                    n += 1;
                }
                n
            }));
        }
        for _ in 0..50 {
            rt.block_on(load(MINI2)).unwrap();
            rt.block_on(unload(MINI2)).unwrap();
        }
        stop.store(true, Ordering::Relaxed);
        for h in handles {
            assert!(h.join().expect("search thread panicked") > 0);
        }
    });
    assert_eq!(ids(&rt, Q), mini_alone);
    assert!(seen_mini_alone.load(Ordering::Relaxed) + seen_both.load(Ordering::Relaxed) > 0);
    unload_all_and_check(&rt, &[MINI]);
}

/// Many tasks load the same location at once: all succeed and it is loaded once.
#[test]
fn concurrent_loads_of_same_location_all_succeed_and_load_it_once() {
    let _g = serial();
    let rt = runtime();
    rt.block_on(async {
        let tasks: Vec<_> = (0..32).map(|_| tokio::spawn(load(MINI))).collect();
        for t in tasks {
            t.await.unwrap().unwrap();
        }
    });
    assert_eq!(ids(&rt, "hp:0000252"), ["HP:0000252"]);
    unload_all_and_check(&rt, &[MINI]);
}

/// Concurrent loads of two different locations: all succeed and both are loaded once.
#[test]
fn concurrent_loads_of_different_locations_load_both() {
    let _g = serial();
    let rt = runtime();
    rt.block_on(async {
        let tasks: Vec<_> = (0..32)
            .map(|i| tokio::spawn(load(if i % 2 == 0 { MINI } else { MINI2 })))
            .collect();
        for t in tasks {
            t.await.unwrap().unwrap();
        }
    });
    assert_eq!(ids(&rt, "hp:0000252"), ["HP:0000252"]);
    assert_eq!(ids(&rt, "mondo:"), ["MONDO:0000001", "MONDO:0001149"]);
    unload_all_and_check(&rt, &[MINI, MINI2]);
}

/// While a slow load (hp.obo) is in flight, a search answers from mini alone if it ran
/// before the load took the lock, and otherwise waits and answers from both. Once it has
/// answered from both, it never goes back.
#[test]
fn searches_during_slow_load_use_the_previous_set() {
    let _g = serial();
    let rt = runtime();
    rt.block_on(load(MINI)).unwrap();
    let old = ids(&rt, "microcephaly");

    let handle = rt.spawn(load(HP));
    let mut switched: Option<Vec<String>> = None;
    let mut during = 0usize;
    while !handle.is_finished() {
        let got = rt
            .block_on(search("microcephaly", &SearchOptions::default()))
            .unwrap();
        let got_ids: Vec<String> = got.iter().map(|t| t.id.clone()).collect();
        if got_ids == old {
            assert!(
                switched.is_none(),
                "went back to the old set after the load"
            );
            during += 1;
        } else {
            // Must be the whole new set's answer (checked against the final answer
            // below); HP:0005484 is in hp.obo but not in mini.obo.
            assert!(got_ids.contains(&"HP:0005484".to_string()), "{got_ids:?}");
            if let Some(prev) = &switched {
                assert_eq!(prev, &got_ids);
            }
            switched = Some(got_ids);
        }
    }
    rt.block_on(handle).unwrap().unwrap();
    let after = ids(&rt, "microcephaly");
    assert_eq!(after[0], "HP:0000252");
    assert_ne!(after, old);
    if let Some(seen) = switched {
        assert_eq!(
            seen, after,
            "result seen mid-load differs from the final set"
        );
    }
    println!("{during} searches answered from the old set before the load took the lock");
    unload_all_and_check(&rt, &[MINI, HP]);
}
