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

mod common;

use assert_cmd::Command;
use predicates::prelude::*;
use std::time::Duration;

use serde_json::json;

use common::{FakeOllama, delayed_reply, mini_obo_path, reply, tool_calls};

const UNREACHABLE_OLLAMA: &str = "http://127.0.0.1:9";

fn seqa_agent() -> Command {
    assert_cmd::cargo::cargo_bin_cmd!("seqa-agent")
}

fn repl(stdin: &str) -> assert_cmd::assert::Assert {
    seqa_agent()
        .args(["--model", "llama3.1", "--ollama-url", UNREACHABLE_OLLAMA])
        .write_stdin(stdin)
        .assert()
}

#[test]
fn tool_events_print_before_the_reply() {
    let cytobands_call = tool_calls(&[(
        "cytobands",
        json!({ "genome": "hg38", "chromosome": "chr17" }),
    )]);
    let fake_ollama = FakeOllama::start(vec![cytobands_call, reply("chr17 has 24 bands.")]);
    let assert = seqa_agent()
        .args(["--model", "fake", "--ollama-url", &fake_ollama.url])
        .write_stdin("what cytobands are on chr17?\n/quit\n")
        .assert()
        .success();
    let stdout = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    let event_position = stdout.find("[cytobands r1] 24 items\n").expect(&stdout);
    let reply_position = stdout.find("chr17 has 24 bands.").expect(&stdout);
    assert!(event_position < reply_position, "{stdout}");
}

#[test]
fn waiting_indicator_is_cleared_before_the_reply() {
    let fake_ollama = FakeOllama::start(vec![reply("Hello! How can I help?")]);
    let assert = seqa_agent()
        .args(["--model", "fake", "--ollama-url", &fake_ollama.url])
        .write_stdin("hello\n/quit\n")
        .assert()
        .success();
    let stdout = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    assert!(
        stdout.contains("Thinking...\r\x1b[KHello! How can I help?\n"),
        "{stdout:?}"
    );
}

#[test]
#[ignore = "waits out the 10 second request timeout"]
fn timed_out_turn_prints_the_error_and_prompts_again() {
    let slow_reply = delayed_reply("too late", Duration::from_secs(11));
    let fake_ollama = FakeOllama::start(vec![slow_reply]);
    let assert = seqa_agent()
        .args(["--model", "fake", "--ollama-url", &fake_ollama.url])
        .write_stdin("hello\n/quit\n")
        .assert()
        .success()
        .stderr(predicate::str::contains("error:"));
    let stdout = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    assert!(stdout.ends_with("\r\x1b[K> "), "{stdout:?}");
}

#[test]
fn missing_model_is_a_usage_error() {
    seqa_agent()
        .assert()
        .failure()
        .stderr(predicate::str::contains("--model"));
}

#[test]
fn missing_ontology_reports_the_load_error() {
    seqa_agent()
        .args(["--model", "llama3.1", "--ontology", "/missing/hp.obo"])
        .write_stdin("/quit\n")
        .assert()
        .failure()
        .stderr(predicate::str::contains("/missing/hp.obo"));
}

#[test]
fn ontology_loads_before_the_prompt() {
    let ontology = mini_obo_path();
    seqa_agent()
        .args(["--model", "llama3.1", "--ontology", &ontology])
        .write_stdin("/quit\n")
        .assert()
        .success();
}

#[test]
fn quit_exits_zero() {
    repl("/quit\n").success();
}

#[test]
fn end_of_input_exits_zero() {
    repl("").success();
}

#[test]
fn reset_is_confirmed() {
    repl("/reset\n/quit\n")
        .success()
        .stdout(predicate::str::contains("History cleared."));
}

#[test]
fn unreachable_ollama_prints_an_error_and_keeps_prompting() {
    let assert = repl("hello\n/quit\n")
        .success()
        .stderr(predicate::str::contains("error"));
    let stdout = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    assert_eq!(stdout.matches("> ").count(), 2, "{stdout}");
}
