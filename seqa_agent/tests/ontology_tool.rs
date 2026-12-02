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

//! The `search_ontology` tool with two ontologies loaded through `seqa_obos`, driven
//! through `AgentSession` against a fake Ollama server. This binary has one test, so the
//! process-wide ontologies are not shared with other tests.

mod common;

use seqa_agent::{AgentConfig, AgentSession};
use serde_json::{Value, json};

use common::{FakeOllama, obo_fixture_path, reply, tool_calls};

fn file_url(path: &str) -> String {
    url::Url::from_file_path(path).unwrap().to_string()
}

fn id_and_source(item: &Value) -> (String, String) {
    let id = item["id"].as_str().unwrap().to_string();
    let source = item["source"].as_str().unwrap().to_string();
    (id, source)
}

#[tokio::test]
async fn search_ontology_returns_ranked_terms_from_both_ontologies_with_their_sources() {
    let mini = obo_fixture_path("mini.obo");
    let mini2 = obo_fixture_path("mini2.obo");
    seqa_obos::load(&mini).await.unwrap();
    seqa_obos::load(&mini2).await.unwrap();
    let call = (
        "search_ontology",
        json!({ "query": "microcephaly", "limit": 2 }),
    );
    let fake_ollama = FakeOllama::start(vec![tool_calls(&[call]), reply("done")]);
    let mut config = AgentConfig::new("fake");
    config.ollama_url = Some(fake_ollama.url.clone());
    let (mut session, mut event_receiver) = AgentSession::new(config).unwrap();

    let answer = session.chat("which terms mean microcephaly?").await;
    let event = event_receiver.try_recv();
    seqa_obos::unload(&mini).await.unwrap();
    seqa_obos::unload(&mini2).await.unwrap();

    assert_eq!(answer.unwrap(), "done");
    let event = event.unwrap();
    assert_eq!(event.tool, "search_ontology");
    let found: Vec<(String, String)> = event.items.iter().map(id_and_source).collect();
    let mini_url = file_url(&mini);
    let mini2_url = file_url(&mini2);
    assert_eq!(
        found,
        [
            ("HP:0000252".to_string(), mini_url),
            ("MONDO:0001149".to_string(), mini2_url)
        ]
    );
    let after_unload =
        seqa_obos::search("microcephaly", &seqa_obos::SearchOptions::default()).await;
    assert!(
        matches!(after_unload, Err(seqa_obos::Error::NotLoaded)),
        "{after_unload:?}"
    );
}
