// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::chunked_transform_table_role_failure_test::read_request;
use aiagents::config::{AIProvider, Config};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, Output},
    thread,
    time::{Duration, Instant},
};

#[path = "../../src/bin/aifix_qualify/provider.rs"]
mod qualification_provider;

const SOURCE: &str = concat!(
    "# Mixer link\n",
    "ReadV2 is the studio's request form.\n",
    "A read request carries a counter.\n",
    "A read request shall not start while the sensor is locked.\n",
    "\n# States\n",
    "Hold stays active until warm unless the mixer is locked.\n",
    "\n# Local implementation note\n",
    "The mixer test harness uses a warm-start fixture.\n",
);
const COUNTER: &str = "A read request carries a counter.";
const CONDITION: &str = "A read request shall not start while the sensor is locked.";
const OWNERLESS: &str = "Hold stays active until warm unless the mixer is locked.";
const LOCAL: &str = "The mixer test harness uses a warm-start fixture.";

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn primary_review_excerpt(request: &str) -> &str {
    let (_, fragments) = request
        .split_once("=== NUMBERED ORIGINAL EVIDENCE ===")
        .unwrap();
    let (_, excerpt) = fragments.trim_start().split_once('\n').unwrap();
    excerpt.split("\nFragment 1,").next().unwrap().trim()
}

fn scope_review(role: &str, supports_scope: bool) -> String {
    json!({"role":role,"supports_target":supports_scope,"semantics":{"verdict":if supports_scope {"fully_supported"} else {"unsupported"},"qualifications":"none"}}).to_string()
}

fn entity_review(quote: &str, role: &str) -> String {
    json!({"evidence_quote": quote, "role": role, "supports_all_entities": true, "semantics":{"verdict":"fully_supported","qualifications":[],"qualification_completeness":"verified_absence","evidence":[]}}).to_string()
}

const DECLARATION: &str = "ReadV2 is the studio's request form.";

fn read_v2_declaration(segment_id: &str) -> Value {
    json!({"statement": DECLARATION, "segment_id": segment_id,
        "declaration": {"name":"ReadV2", "category":"request form"}})
}

fn read_v2_fact(statement: &str, segment_id: &str, declaration: &str) -> Value {
    json!({"statement": statement, "segment_id": segment_id,
        "owners":[{"name":"ReadV2","segment_id":declaration}]})
}

fn read_v2_path(source: &str) -> String {
    format!("entities/{}.md", source.find("ReadV2").unwrap())
}

fn held_group<'a>(checkpoint: &'a Value, target: &Value) -> &'a Value {
    &checkpoint["assertion_groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|group| group["target"] == *target)
        .unwrap()["facts"]
}

#[test]
fn coverage_alone_can_yield_a_reviewed_message() {
    run_pipeline(Scenario::CoverageOnly);
}

#[test]
fn coverage_retains_ownerless_facts_and_scope_requires_review() {
    run_pipeline(Scenario::OwnerlessAndScopeReview);
}

#[test]
fn publication_review_rejects_a_quote_from_a_different_segment() {
    run_pipeline(Scenario::MisplacedCitation);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scenario {
    CoverageOnly,
    OwnerlessAndScopeReview,
    MisplacedCitation,
}

fn run_pipeline(scenario: Scenario) {
    let unresolved = scenario != Scenario::CoverageOnly;
    let ownerless = scenario == Scenario::OwnerlessAndScopeReview;
    let misplaced = scenario == Scenario::MisplacedCitation;
    let calls = if ownerless { 7 } else { 4 };
    let name = format!("{scenario:?}");
    let (dir, mut command, output) =
        run_fixture(&name, SOURCE, calls, move |call, request_text| match call {
            0 => {
                assert!(request_text.contains("Extract the relevant atomic assertions"));
                assert!(!request_text.contains("source_anchor"));
                match scenario {
                    Scenario::OwnerlessAndScopeReview => json!({"facts":[
                        read_v2_declaration("S2"),
                        read_v2_fact(COUNTER, "S3", "S2"),
                        {"statement": "fabricated", "segment_id": "S999"}
                    ]}),
                    Scenario::MisplacedCitation => json!({"facts":[
                        read_v2_declaration("S2"), read_v2_fact(LOCAL, "S3", "S2")
                    ]}),
                    Scenario::CoverageOnly => json!({"facts":[]}),
                }
                .to_string()
            }
            1 => {
                assert!(request_text.contains("Find relevant atomic assertions missing"));
                let (_, inventory) = request_text.split_once("=== PRIMARY ASSERTIONS ").unwrap();
                let (inventory, _) = inventory
                    .split_once("=== END PRIMARY ASSERTIONS ===")
                    .unwrap();
                assert_eq!(inventory.contains(COUNTER), ownerless);
                assert_eq!(inventory.contains(LOCAL), misplaced);
                assert!(!inventory.contains(CONDITION));
                match scenario {
                    Scenario::OwnerlessAndScopeReview => json!({"facts":[
                        read_v2_fact(COUNTER, "S3", "S2"),
                        read_v2_fact(CONDITION, "S4", "S2"),
                        {"statement": OWNERLESS, "segment_id": "S6"},
                        {"statement": LOCAL, "segment_id": "S8", "scope":"document"}
                    ]}),
                    Scenario::MisplacedCitation => json!({"facts":[]}),
                    Scenario::CoverageOnly => json!({"facts":[
                        read_v2_declaration("S2"), read_v2_fact(CONDITION, "S4", "S2")
                    ]}),
                }
                .to_string()
            }
            2 => entity_review(DECLARATION, "definition"),
            3 if misplaced => {
                assert_eq!(primary_review_excerpt(request_text), COUNTER);
                assert!(request_text.contains(LOCAL));
                entity_review(LOCAL, "current_rule")
            }
            3 if ownerless => entity_review(COUNTER, "current_rule"),
            3 | 4 => {
                assert!(request_text.contains("PROPOSED ENTITY DECLARATIONS"));
                entity_review(CONDITION, "current_rule")
            }
            5 => {
                assert!(request_text.contains("applicability is document-wide"));
                assert!(request_text.contains(LOCAL));
                "UNSUPPORTED".to_owned()
            }
            _ => {
                assert!(request_text.contains("Classify the single source excerpt"));
                assert!(request_text.contains(OWNERLESS));
                assert!(request_text.contains("interpretation only): # States"));
                scope_review("current_rule", true)
            }
        });
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let checkpoint = dir.join("source_messages.v10.checkpoint.json");
    let normal = dir.join("source_messages-json");
    let destination = if unresolved {
        assert!(!normal.exists());
        let state = read_json(&checkpoint);
        assert_eq!(state["version"], 36);
        if ownerless {
            assert_eq!(state["candidates"].as_array().unwrap().len(), 5);
            assert_eq!(state["candidates"][3]["facts"][0]["statement"], OWNERLESS);
            assert_eq!(
                state["candidates"][3]["facts"][0]["source_byte_offset"],
                SOURCE.find(OWNERLESS).unwrap()
            );
        } else {
            assert_eq!(state["candidates"].as_array().unwrap().len(), 2);
        }
        let bytes = fs::read(&checkpoint).unwrap();
        let replay = command
            .env("AIFIX_IDENTITY_REPLAY", "1")
            .env("AIFIX_OFFLINE_REPLAY", "1")
            .env("AIFIX_COVERAGE_AUDIT_JSON", "replay.json")
            .output()
            .unwrap();
        assert!(
            replay.status.success(),
            "{}",
            String::from_utf8_lossy(&replay.stderr)
        );
        assert_eq!(fs::read(&checkpoint).unwrap(), bytes);
        assert!(dir.join("replay.json.protocol-model.json").exists());
        dir.join("source_messages-json-unverified")
    } else {
        assert!(!checkpoint.exists());
        normal
    };
    let manifest = read_json(&destination.join("manifest.json"));
    assert_eq!(
        manifest["verification"],
        if unresolved { "unverified" } else { "reviewed" }
    );
    let facts = read_json(&destination.join("facts.json"));
    let typed = &facts[read_v2_path(SOURCE)];
    let last = typed.as_array().unwrap().last().unwrap();
    if misplaced {
        assert_eq!(last["statement"], DECLARATION);
        let state = read_json(&checkpoint);
        let target = json!({"entity":[SOURCE.find("ReadV2").unwrap()]});
        let last = &held_group(&state, &target)[1];
        assert_eq!(last["statement"], LOCAL);
        assert_eq!(last["review"], "unresolved");
        assert_eq!(last["evidence_quote"], format!("{COUNTER}\n"));
        assert_eq!(last["source_byte_offset"], SOURCE.find(COUNTER).unwrap());
        assert!(last.get("review_evidence_quote").is_none());
        assert!(String::from_utf8_lossy(&output.stdout).contains("absent from the cited segment"));
    } else {
        assert_eq!(last["statement"], CONDITION);
        assert_eq!(last["review"], "supported");
        assert_eq!(last["evidence_quote"], format!("{CONDITION}\n"));
        assert_eq!(last["review_evidence_quote"], CONDITION);
        assert_eq!(last["source_byte_offset"], SOURCE.find(CONDITION).unwrap());
        assert!(facts.get("general.md").is_none());
        if ownerless {
            let section = &facts["sections/line-6.md"][0];
            assert_eq!(section["statement"], OWNERLESS);
            assert_eq!(section["review"], "supported");
            assert_eq!(section["review_evidence_quote"], OWNERLESS);
            assert_eq!(
                held_group(&read_json(&checkpoint), &json!("document_claim"))[0]["review"],
                "unresolved"
            );
            assert!(destination.join("sections/line-6.json").exists());
        }
    }
    assert_eq!(fs::read_to_string(dir.join("source.md")).unwrap(), SOURCE);
    fs::remove_dir_all(dir).unwrap();
}

fn run_fixture(
    name: &str,
    source: &str,
    calls: usize,
    reply: impl FnMut(usize, &str) -> String + Send + 'static,
) -> (PathBuf, Command, Output) {
    run_fixture_with_analysis_mode(name, source, calls, false, reply)
}

pub(super) fn run_fixture_with_analysis_mode(
    name: &str,
    source: &str,
    calls: usize,
    analysis_only: bool,
    reply: impl FnMut(usize, &str) -> String + Send + 'static,
) -> (PathBuf, Command, Output) {
    run_fixture_with_flags(name, source, calls, analysis_only, &[], reply)
}

fn run_fixture_with_flags(
    name: &str,
    source: &str,
    calls: usize,
    analysis_only: bool,
    flags: &[(&str, &str)],
    reply: impl FnMut(usize, &str) -> String + Send + 'static,
) -> (PathBuf, Command, Output) {
    run_fixture_with_options(
        name,
        source,
        calls,
        analysis_only,
        flags,
        &["--extract-only"],
        reply,
    )
}

fn run_fixture_with_options(
    name: &str,
    source: &str,
    calls: usize,
    analysis_only: bool,
    flags: &[(&str, &str)],
    options: &[&str],
    reply: impl FnMut(usize, &str) -> String + Send + 'static,
) -> (PathBuf, Command, Output) {
    let dir = std::env::temp_dir().join(format!(
        "aifix-assertion-exchange-{}-{name}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap();
    fs::create_dir(dir.join("config")).unwrap();
    fs::write(dir.join("source.md"), source).unwrap();
    let (endpoint, server) = serve_fixture(calls, reply);
    let config = Config {
        provider: "fixture".into(),
        providerlist: vec![AIProvider {
            name: "fixture".into(),
            active: true,
            endpoint,
            model: "fixture".into(),
            ..Default::default()
        }],
        taskproviderlist: vec![],
        ..Default::default()
    };
    fs::write(
        dir.join("config/config.json"),
        serde_json::to_vec(&config).unwrap(),
    )
    .unwrap();

    let mut command = Command::new(env!("CARGO_BIN_EXE_aifix"));
    command
        .current_dir(&dir)
        .args([
            "-c",
            "config/config.json",
            "-f",
            ".",
            "-t",
            "extract_message_tables",
            "-a",
            "source.md",
        ])
        .args(options);
    for flag in [
        "AIFIX_IDENTITY_REPLAY",
        "AIFIX_OFFLINE_REPLAY",
        "AIFIX_LLM_TABLE_ROLES",
        "AIFIX_LLM_STRUCTURE",
        "AIFIX_SEMANTIC_VERIFY",
        "AIFIX_ASSERTION_VERIFY",
        "AIFIX_RELATION_EXTRACT",
        "AIFIX_STRUCTURE_LLM_REPLAY",
        "AIFIX_EXPORT_PARAMETER_INVENTORY",
    ] {
        command.env(flag, "0");
    }
    command.env_remove("AIFIX_MESSAGE_DISCOVERY_TABLE_LIMIT");
    command.env("AIFIX_COVERAGE_AUDIT_JSON", "audit.json");
    command.env("AIFIX_ANALYSIS_ONLY", if analysis_only { "1" } else { "0" });
    command.envs(flags.iter().copied());
    let output = command.output().unwrap();
    server.join().unwrap();
    (dir, command, output)
}

fn serve_fixture(
    calls: usize,
    mut reply: impl FnMut(usize, &str) -> String + Send + 'static,
) -> (String, thread::JoinHandle<()>) {
    serve_fixture_requests(calls, move |call, payload| {
        reply(call, payload["messages"][0]["content"].as_str().unwrap())
    })
}

fn serve_fixture_requests(
    calls: usize,
    mut reply: impl FnMut(usize, &Value) -> String + Send + 'static,
) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let endpoint = format!(
        "http://{}/v1/chat/completions",
        listener.local_addr().unwrap()
    );
    let server = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        for call in 0..calls {
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(Instant::now() < deadline, "missing request {call}");
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(err) => panic!("cannot accept request: {err}"),
                }
            };
            let request = read_request(&mut stream);
            let payload: Value = serde_json::from_str(&request).unwrap();
            let content = reply(call, &payload);
            let body = json!({"choices": [{"message": {"content": content}}]}).to_string();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    (endpoint, server)
}

const FRAMING_SOURCE: &str = concat!(
    "## Transport\nASCII messages end in LF. Comments are prohibited.\n\n",
    "## Grammar\n```\n",
    "<message>::=<a><separator><b>\n<a>::='r'\n<b>::='x'\n<separator>::=' '|'\\t'\n",
    "```\n",
);

#[test]
fn document_wide_framing_can_complete_with_an_empty_message_index() {
    let (dir, mut command, output) = run_fixture_with_options(
        "framing-without-identities",
        FRAMING_SOURCE,
        10,
        false,
        &[],
        &["--document-wide", "artifacts", "--message-calls", "8"],
        |call, prompt| match call {
            0 | 1 => r#"{"facts":[]}"#.into(),
            2 => {
                assert!(prompt.contains("Read the original prose for shared text message framing"));
                r#"{"encoding":"ASCII","delimiters":["\n"],"comment_prefix":null,"evidence":[99]}"#
                    .into()
            }
            3 => {
                assert!(prompt.contains("Extract shared text framing from the numbered"));
                "{".into()
            }
            4 => {
                assert!(prompt.contains("Identify only the complete text frame endings"));
                r#"{"delimiters":["\n"],"evidence":[1]}"#.into()
            }
            5 => {
                assert!(prompt.contains("Identify only the trailing comment rule"));
                r#"{"status":"absent","evidence":[1]}"#.into()
            }
            6 => {
                assert!(prompt.contains("Extract only the explicitly named text encoding"));
                r#"{"encoding":"ASCII","evidence":[1]}"#.into()
            }
            7 => {
                assert!(prompt.contains("Find the permitted whitespace or delimiters"));
                r#"{"rule":"<separator>","tokens":[],"evidence":[2]}"#.into()
            }
            8 => {
                assert!(prompt.contains("Audit the shared framing"));
                r#"{"entailed":"yes"}"#.into()
            }
            9 => {
                assert!(prompt.contains("Do the cited original passages establish all four"));
                r#"{"entailed":true}"#.into()
            }
            _ => unreachable!(),
        },
    );
    assert!(output.status.success(), "{output:?}");
    let report = read_json(&dir.join("audit.json.semantic-ir.json"));
    let manifest = read_json(&dir.join("artifacts/manifest.json"));
    assert_eq!(manifest["completion"]["stop"], "inference_calls");
    assert_eq!(
        manifest["completion"]["formalization"]["evidence_review_calls"],
        2
    );
    assert_eq!(
        manifest["completion"]["attempts"]["document"]["issues"],
        json!([
            "proposal/1/invalid_evidence_reference",
            "proposal/2/invalid_json",
            "review/1/invalid_response_schema"
        ])
    );
    assert_eq!(
        manifest["completion"]["attempts"]["wire:document"]["outcome"]["status"],
        "interrupted"
    );
    let key = "message_semantic:document_framing";
    assert_eq!(report["message_index"], json!({}));
    assert_eq!(
        report["message_semantics"][key]["finding"]["status"],
        "model_supported"
    );
    let evidence = report["message_semantics"][key]["evidence"]
        .as_array()
        .unwrap();
    assert_eq!(evidence.len(), 2);

    let replay = command
        .env("AIFIX_IDENTITY_REPLAY", "1")
        .env("AIFIX_OFFLINE_REPLAY", "1")
        .output()
        .unwrap();
    assert!(replay.status.success(), "{replay:?}");
    assert_eq!(read_json(&dir.join("audit.json.semantic-ir.json")), report);

    // Exercise a compatible checkpoint lacking attempt telemetry.
    // The fingerprint is the real offer fingerprint from the preceding run.
    let path = dir.join("source_messages.v10.checkpoint.json");
    let mut legacy = read_json(&path);
    legacy["message_formalization_reviews"]["document"]["records"] = json!({});
    legacy
        .as_object_mut()
        .unwrap()
        .remove("message_completion_attempts");
    legacy
        .as_object_mut()
        .unwrap()
        .remove("pending_message_completion");
    fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();

    let (endpoint, server) = serve_fixture(3, |call, prompt| {
        let expected = [
            "Read the original prose for shared text message framing",
            "Extract shared text framing from the numbered",
            "Identify only the complete text frame endings",
        ];
        assert!(prompt.contains(expected[call]));
        "{".into()
    });
    let config_path = dir.join("config/config.json");
    let mut config = read_json(&config_path);
    config["providerlist"][0]["endpoint"] = json!(endpoint);
    fs::write(config_path, serde_json::to_vec(&config).unwrap()).unwrap();
    command
        .env("AIFIX_IDENTITY_REPLAY", "0")
        .env_remove("AIFIX_OFFLINE_REPLAY");
    let retry = command.output().unwrap();
    server.join().unwrap();
    assert!(retry.status.success(), "{retry:?}");
    let exhausted = read_json(&dir.join("artifacts/manifest.json"));
    let completion = &exhausted["completion"];
    assert_eq!(completion["stop"], "no_progress");
    assert_eq!(
        completion["termination"]["kind"],
        "scheduled_strategies_at_fixed_point"
    );
    assert_eq!(completion["formalization"]["calls"], 3);
    assert_eq!(completion["formalization"]["cache_hits"], 0);
    assert_eq!(
        completion["unavailable_stages"]["document"],
        "proposal/1/invalid_json,proposal/2/invalid_json,terminators/1/invalid_json"
    );
    assert_eq!(
        completion["unavailable_stages"]["wire:document"],
        "prerequisite_missing:document_framing"
    );
    assert_eq!(exhausted["counts"]["generated_artifacts"], 0);

    // The fixture endpoint has closed. Resumption must reuse the exhausted
    // outcome, without repeating an invalid request.
    let resumed = command.output().unwrap();
    assert!(resumed.status.success(), "{resumed:?}");
    let resumed = read_json(&dir.join("artifacts/manifest.json"));
    assert_eq!(resumed["completion"]["formalization"]["calls"], 0);
    assert_eq!(
        resumed["completion"]["attempts"]["document"],
        completion["attempts"]["document"]
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn budget_resumption_reuses_pending_framing_and_preserves_attempt_counts() {
    let (dir, mut command, output) = run_fixture_with_options(
        "framing-substeps-after-budget",
        FRAMING_SOURCE,
        6,
        false,
        &[],
        &["--message-calls", "4"],
        |call, prompt| match call {
            0 | 1 => r#"{"facts":[]}"#.into(),
            2 | 3 => "{".into(),
            4 => {
                assert!(prompt.contains("Identify only the complete text frame endings"));
                r#"{"delimiters":["\n"],"evidence":[1]}"#.into()
            }
            5 => {
                assert!(prompt.contains("Identify only the trailing comment rule"));
                r#"{"status":"absent","evidence":[1]}"#.into()
            }
            _ => unreachable!(),
        },
    );
    assert!(output.status.success(), "{output:?}");
    let checkpoint = dir.join("source_messages.v10.checkpoint.json");
    let interrupted = read_json(&checkpoint);
    let attempt = &interrupted["message_completion_attempts"]["document"];
    assert_eq!(attempt["outcome"]["status"], "interrupted");
    assert_eq!(attempt["pending_framing"]["failed_joint_proposals"], 2);
    assert_eq!(
        attempt["pending_framing"]["terminators"]["value"],
        json!(["\n"])
    );
    assert_eq!(attempt["provider_calls"], 4);
    assert!(interrupted["message_formalization_reviews"]["document"].is_null());

    let (endpoint, server) = serve_fixture_requests(4, |call, payload| {
        let prompt = payload["messages"][0]["content"].as_str().unwrap();
        match call {
            0 => {
                assert!(prompt.contains("Extract only the explicitly named text encoding"));
                let grammar = payload["grammar"].as_str().unwrap();
                assert!(grammar.starts_with("root ::= ws (\"null\" | encoding) ws"));
                assert!(grammar.ends_with("reference ::= \"1\" | \"2\"\n"));
                r#"{"encoding":"ASCII","evidence":[1]}"#.into()
            }
            1 => {
                assert!(prompt.contains("Find the permitted whitespace or delimiters"));
                let grammar = payload["grammar"].as_str().unwrap();
                assert!(grammar.starts_with("root ::= ws (\"null\" | separator-selection) ws"));
                assert!(grammar.ends_with("reference ::= \"1\" | \"2\"\n"));
                r#"{"rule":"separator","tokens":[],"evidence":[2]}"#.into()
            }
            2 => {
                assert!(prompt.contains("Audit the shared framing"));
                r#"{"entailed":true}"#.into()
            }
            3 => {
                assert!(
                    prompt.contains("Read the ordinary text message body and comment productions")
                );
                "null".into()
            }
            _ => unreachable!(),
        }
    });
    let config_file = dir.join("config/config.json");
    let mut config = read_json(&config_file);
    config["providerlist"][0]["endpoint"] = json!(endpoint);
    fs::write(config_file, serde_json::to_vec(&config).unwrap()).unwrap();

    let resumed = command.output().unwrap();
    server.join().unwrap();
    assert!(resumed.status.success(), "{resumed:?}");
    let saved = read_json(&checkpoint);
    let attempt = &saved["message_completion_attempts"]["document"];
    assert_eq!(attempt["provider_calls"], 7);
    assert_eq!(attempt["invocations"], 2);
    assert_eq!(attempt["outcome"]["status"], "admitted");
    assert_eq!(
        attempt["issues"],
        json!(["proposal/1/invalid_json", "proposal/2/invalid_json"])
    );
    assert!(attempt["pending_framing"].is_null());
    assert!(saved["message_formalization_reviews"]["document"]["records"]
        ["message_semantic:document_framing"]
        .is_object());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn fresh_document_fixture_generates_a_case_sensitive_text_codec() {
    exercise_automatic_text_codec(false, false, false, false, false);
}

#[test]
fn failed_joint_framing_can_recover_through_discriminator_and_codec_generation() {
    exercise_automatic_text_codec(true, false, false, false, false);
}

#[test]
fn damaged_receive_grammar_generates_only_the_verified_empty_frame_encoder() {
    exercise_automatic_text_codec(false, true, false, false, false);
}

#[test]
fn fresh_partial_receive_contract_generates_and_replays_a_text_encoder() {
    exercise_automatic_text_codec(false, false, true, false, false);
}

#[test]
fn an_unresolved_selector_proposal_can_recover_from_an_exact_operative_occurrence() {
    exercise_automatic_text_codec(false, false, false, true, false);
}

#[test]
fn rejected_receive_bundle_recovers_through_separate_source_reviews() {
    exercise_automatic_text_codec(false, false, false, false, true);
}

fn exercise_automatic_text_codec(
    recover_framing: bool,
    outbound_only: bool,
    partial_receive: bool,
    recover_selector: bool,
    recover_receive: bool,
) {
    const DEFINITION: &str =
        "ReadV2 is the case-sensitive wire selector for an empty gauge-read request.";
    const SOURCE: &str = concat!(
        "## Transport\nASCII messages terminate in LF. Comments are prohibited. The selector is the first field. One or more separators delimit fields. Trailing separators are optional.\n\n",
        "## Grammar\n```\n",
        "<message>::=<selector><fields><optional_spacing>\n",
        "<fields>::=''|<spacing><integer><fields>\n<optional_spacing>::=''|<spacing>\n",
        "<spacing>::=<separator>|<separator><spacing>\n<separator>::=' '|'\\t'\n",
        "<integer>::='-'<digits>|<digits>\n",
        "<digits>::=<digit>|<digit><digits>\n",
        "<digit>::='0'|'1'|'2'|'3'|'4'|'5'|'6'|'7'|'8'|'9'\n```\n\n",
        "## Receive rules\nThe receiver must reject unexpected trailing fields and messages with missing required fields.\n\n",
        "## Gauge commands\nReadV2 is the case-sensitive wire selector for an empty gauge-read request.\n",
    );
    let modified;
    let source = if outbound_only {
        modified = SOURCE.replace(r#"<separator>::=' '|'\t'"#, r#"<separator>::=' '|'\t'|\r'"#);
        &modified
    } else if partial_receive {
        modified = SOURCE.replace(" and messages with missing required fields", "");
        &modified
    } else {
        SOURCE
    };
    let segments = aiagents::workflows::chunked_transform::evidence_segments(source);
    let declaration = segments
        .iter()
        .find(|segment| segment.text.trim() == DEFINITION)
        .unwrap();
    let evidence = format!(
        "evidence:{}:{}",
        declaration.byte_offset,
        declaration.byte_offset + declaration.text.len()
    );
    let fact = json!({
        "statement": DEFINITION, "segment_id": declaration.id,
        "declaration": {"name": "ReadV2", "category": "request message"},
    });
    let (dir, mut command, output) = run_fixture_with_options(
        &format!(
            "generate-synthetic-text-codec-{recover_framing}-{outbound_only}-{partial_receive}-{recover_selector}-{recover_receive}"
        ),
        source,
        if recover_framing {
            22
        } else if outbound_only {
            20
        } else if recover_receive {
            23
        } else if partial_receive {
            17
        } else {
            16
        },
        false,
        &[],
        &[],
        move |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions") {
                json!({"facts":[fact]}).to_string()
            } else if prompt.contains("Find relevant atomic assertions missing") {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("PROPOSED ENTITY DECLARATIONS") {
                entity_review(DEFINITION, "definition")
            } else if prompt.contains("Read the original prose for shared text message framing") {
                if recover_framing {
                    r#"{"encoding":"ASCII","delimiters":["\n"],"comment_prefix":null,"evidence":[99]}"#
                } else {
                    r#"{"encoding":"ASCII","delimiters":["\n"],"comment_prefix":null,"evidence":[1,2]}"#
                }
                .into()
            } else if prompt.contains("Extract shared text framing from the numbered") {
                r#"{"encoding":"ASCII","delimiters":["\n"],"comment_prefix":null,"evidence":[1,2]}"#
                    .into()
            } else if prompt.contains("Identify only the trailing comment rule") {
                r#"{"status":"absent","evidence":[1]}"#.into()
            } else if prompt.contains("Find the permitted whitespace or delimiters") {
                if recover_framing {
                    r#"{"rule":"separator","tokens":[],"evidence":[99]}"#
                } else if outbound_only {
                    r#"{"tokens":[" "],"evidence":[2]}"#
                } else {
                    r#"{"rule":"separator","tokens":[],"evidence":[2]}"#
                }
                .into()
            } else if outbound_only
                && prompt.contains("Review the bounded reconstruction candidates")
            {
                "null".into()
            } else if prompt.contains("Identify only the exact field separators") {
                r##"{"tokens":[" ","\n","#"],"rule":null,"evidence":[1,2]}"##.into()
            } else if prompt.contains("Read only the original rule for whitespace or delimiters") {
                r#"{"tokens":[" ","\t"],"rule":null,"evidence":[2]}"#.into()
            } else if prompt.contains("Read the ordinary text message body and comment productions")
            {
                r#"{"layout":"selector_then_delimited_fields","comment":"no_comment","evidence":[1,2]}"#
                    .into()
            } else if prompt.contains("What is the lexical form of an integer field") {
                "signed_decimal".into()
            } else if prompt.contains("Only classify the receive policy") {
                if partial_receive {
                    r#"{"tail":"reject","short":null,"evidence":[3]}"#.into()
                } else {
                    r#"{"tail":"reject","short":"reject","evidence":[3]}"#.into()
                }
            } else if partial_receive && prompt.contains("with too few fields") {
                "null".into()
            } else if prompt.contains(
                "determine whether the document explicitly defines one unconditional token",
            ) {
                if recover_selector {
                    "null".into()
                } else {
                    json!({"encoding":"text","token":"ReadV2","evidence":evidence}).to_string()
                }
            } else if recover_selector
                && prompt.contains("Resolve only the syntax of encoding and decoding one frame")
            {
                r#"{"selector":"readV2","evidence":[1]}"#.into()
            } else if prompt.contains("Independently audit the proposed wire discriminator") {
                r#"{"source_role":"current_definition","literal_role":"message_discriminator"}"#
                    .into()
            } else if prompt
                .contains("Audit only the role of the passage linked to the selected evidence ID")
            {
                "current_definition".into()
            } else if prompt.contains("Check this original occurrence itself") {
                "1".into()
            } else if prompt.contains("Extract only outgoing logical payload values") {
                r#"{"payload":"empty","fields":[]}"#.into()
            } else if recover_receive
                && ((prompt.starts_with("Audit every non-null proposed fact")
                    && prompt.contains("The receiver must reject unexpected trailing fields"))
                    || prompt
                        .starts_with("Independently verify the proposed grammar and the single"))
            {
                r#"{"entailed":false}"#.into()
            } else if recover_receive
                && prompt.starts_with("Read the original prose for the specified receive condition")
            {
                assert!(prompt.contains("The receiver must reject unexpected trailing fields"));
                assert!(!prompt.contains("<message>::="));
                if prompt.contains("extra fields appended after") {
                    r#"{"tail":"reject","short":null,"evidence":[3]}"#.into()
                } else {
                    r#"{"tail":null,"short":"reject","evidence":[3]}"#.into()
                }
            } else if recover_receive
                && prompt.starts_with("Independently verify only the proposed recipient action")
            {
                assert!(prompt.contains("The receiver must reject unexpected trailing fields"));
                r#"{"entailed":true}"#.into()
            } else if recover_framing && prompt.contains("Audit the shared framing") {
                "{".into()
            } else if recover_framing && prompt.starts_with("Audit every non-null proposed fact") {
                "null".into()
            } else if [
                "Independently audit the proposed wire syntax",
                "Independently review this limited outgoing frame",
                "Independently verify the proposed encoding",
                "Independently verify the proposed framing property",
                "Audit the shared framing",
                "Do the cited original passages establish all four",
                "Audit every non-null proposed fact",
                "Check the complete logical payload",
                "Check that the exact declared selector",
            ]
            .iter()
            .any(|part| prompt.contains(part))
            {
                r#"{"entailed":true}"#.into()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let publication = dir.join("source_messages-json-ir");
    let json_manifest = read_json(&publication.join("manifest.json"));
    let (identity, message_path) = json_manifest["messages"]
        .as_object()
        .unwrap()
        .iter()
        .next()
        .unwrap();
    let message_path = message_path.as_str().unwrap();
    let snapshot = Path::new(message_path).parent().unwrap().to_str().unwrap();
    assert_eq!(
        fs::read(publication.join(format!("{snapshot}.manifest.json"))).unwrap(),
        fs::read(publication.join("manifest.json")).unwrap(),
    );
    let encoded_id: String = identity.bytes().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(
        Path::new(message_path).file_name().unwrap(),
        format!("ReadV2_{encoded_id}.json").as_str()
    );
    let message = read_json(&publication.join(message_path));
    let ir = read_json(&dir.join("audit.json.semantic-ir.json"));
    assert_eq!(
        read_json(&publication.join(json_manifest["semantic_ir"].as_str().unwrap())),
        ir
    );
    assert_eq!(
        Path::new(message_path)
            .parent()
            .unwrap()
            .join(message["shared_ir"].as_str().unwrap()),
        Path::new(json_manifest["semantic_ir"].as_str().unwrap()),
    );
    assert_eq!(message["schema_version"], 1);
    assert_eq!(message["id"], identity.as_str());
    assert_eq!(message["projection"], ir["message_index"][identity]);
    let nodes = message["graph"]["nodes"].as_array().unwrap();
    assert!(
        nodes
            .iter()
            .any(|node| node["statement"] == DEFINITION && node["status"] == "supported")
    );
    assert!(nodes.iter().any(|node| node["quote"] == declaration.text));
    let records = message["message_semantics"].as_object().unwrap();
    for (id, record) in records {
        assert_eq!(*record, ir["message_semantics"][id]);
        for required in record["requires"].as_array().into_iter().flatten() {
            assert!(
                ir["message_semantics"]
                    .get(required.as_str().unwrap())
                    .is_some()
            );
        }
    }
    let manifest = read_json(&dir.join("generated/manifest.json"));
    if recover_framing {
        assert_eq!(
            manifest["completion"]["attempts"]["wire:document"]["issues"],
            json!(["semantic_review/1/incomplete_response"])
        );
        assert_eq!(
            manifest["completion"]["attempts"]["document"]["issues"],
            json!([
                "proposal/1/invalid_evidence_reference",
                "separators/1/invalid_evidence_reference",
                "separators/2/overlapping_framing_roles",
                "review/1/invalid_json"
            ])
        );
    }
    if recover_selector {
        let outcome = &manifest["completion"]["message_outcomes"][identity];
        assert_eq!(outcome["outgoing"]["effective_text_selector"], "ReadV2");
        assert!(outcome["primary_blocker"].is_null());
        assert_eq!(outcome["discriminator"]["status"], "unresolved");
        let attempt = &manifest["completion"]["attempts"][format!("wire:codec:{identity}")];
        assert_eq!(
            attempt["issues"],
            json!(["selector/1/unbound_case_sensitive_selector"])
        );
    }
    assert_eq!(manifest["catalogue"]["canonical_wire_identities"], 1);
    assert_eq!(manifest["counts"]["typed_wire_discriminators"], 1);
    assert_eq!(
        manifest["counts"]["generated_artifacts"], 1,
        "{}",
        manifest["completion"],
    );
    let collection = manifest["rust_collection"].as_str().unwrap();
    let scopes = &manifest["messages"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap()["scopes"];
    let receive = &manifest["completion"]["termination"]["shared_text_framing"]["receive_policies"];
    if recover_receive {
        assert_eq!(receive["short_message"], "reject");
        assert_eq!(receive["trailing_fields"], "reject");
        for property in ["short_message", "trailing_fields"] {
            let attempt = &manifest["completion"]["attempts"][format!("receive_rule:{property}")];
            assert_eq!(attempt["outcome"]["status"], "admitted");
            assert_eq!(attempt["provider_calls"], 2);
        }
        let evidence = receive["syntax_evidence"].as_array().unwrap();
        assert!(ir["graph"]["nodes"].as_array().unwrap().iter().any(|node| {
            evidence.contains(&node["id"])
                && node["quote"].as_str().is_some_and(|quote| {
                    quote.contains("The receiver must reject unexpected trailing fields")
                })
        }));
    }
    let profile = if outbound_only {
        assert_eq!(
            manifest["completion"]["attempts"]["document"]["pending_framing"]["encoding"]["value"],
            "ASCII"
        );
        assert_eq!(scopes["text_frame_codec"]["ready"], false);
        assert!(scopes["text_frame_codec"]["artifact"].is_null());
        "text_empty_frame_encoder"
    } else if partial_receive {
        assert_eq!(
            manifest["completion"]["termination"]["shared_text_framing"]["complete"],
            true
        );
        assert_eq!(receive["complete"], false);
        assert!(receive["short_message"].is_null());
        assert!(!receive["trailing_fields"].is_null());
        assert!(!receive["comment_body"].is_null());
        assert_eq!(
            receive["shared_syntax_attempt"]["outcome"]["status"],
            "admitted"
        );
        assert_eq!(
            scopes["text_frame_codec"]["requirements"]["framing"],
            "unresolved"
        );
        assert_eq!(scopes["text_frame_codec"]["ready"], false);
        assert!(scopes["text_frame_codec"]["artifact"].is_null());
        assert_eq!(scopes["text_frame_encoder"]["ready"], true);
        "text_frame_encoder"
    } else {
        assert_eq!(receive["complete"], true);
        assert!(scopes["text_frame_encoder"]["artifact"].is_null());
        "text_frame_codec"
    };
    assert_eq!(manifest["counts"]["independently_verified_scopes"], 1);
    assert_eq!(
        manifest["counts"]["independently_verified_message_identities"],
        1
    );
    assert_eq!(scopes[profile]["independent_verification"], "verified");
    let text_scope = &scopes[profile]["artifact"];
    let module = text_scope["module"].as_str().unwrap();
    let file = text_scope["file"].as_str().unwrap();
    let acceptance = if outbound_only {
        let rust = fs::read_to_string(dir.join("generated").join(file)).unwrap();
        assert!(!rust.contains("fn parse"));
        format!(
            r#"
#[path = "generated/{collection}"]
pub mod generated;
fn main() {{
    assert_eq!(generated::{module}::encode(), b"ReadV2\n");
}}
"#,
        )
    } else if partial_receive {
        let rust = fs::read_to_string(dir.join("generated").join(file)).unwrap();
        assert!(!rust.contains("fn parse(input:"));
        format!(
            r#"
#[path = "generated/{collection}"]
pub mod generated;
use generated::{module}::{{Message, GENERATION_SCOPE}};

fn main() {{
    assert_eq!(GENERATION_SCOPE, "text_frame_encoder");
    let request = Message::new().unwrap();
    assert_eq!(request.canonical_wire().as_deref(), Some("ReadV2\n"));
}}
"#,
        )
    } else {
        format!(
            r#"
#[path = "generated/{collection}"]
pub mod generated;
use generated::{module}::Message;

fn main() {{
    let request = Message::parse(b"ReadV2\n").unwrap();
    assert_eq!(request.canonical_wire().as_deref(), Some("ReadV2\n"));
    let padded = Message::parse(b"ReadV2 \t\n").unwrap();
    assert_eq!(padded.canonical_wire().as_deref(), Some("ReadV2\n"));
    for rejected in [
        b"readV2\n".as_slice(),
        b"Unknown\n",
        b"ReadV2",
        b"ReadV2 1\n",
        b"ReadV2 1 1\n",
        b"ReadV2 \xff\n",
    ] {{
        assert!(Message::parse(rejected).is_err(), "{{rejected:?}}");
    }}
}}
"#
        )
    };
    fs::write(dir.join("acceptance.rs"), acceptance).unwrap();
    let compiled = Command::new("rustc")
        .current_dir(&dir)
        .args(["--edition=2024", "-D", "warnings", "acceptance.rs"])
        .output()
        .unwrap();
    assert!(compiled.status.success(), "{compiled:?}");
    let tested = Command::new(dir.join("acceptance")).output().unwrap();
    assert!(tested.status.success(), "{tested:?}");

    if !outbound_only {
        let independent = dir.join("independent");
        fs::create_dir(&independent).unwrap();
        let manifest_file = independent.join("manifest.json");
        fs::copy(publication.join("manifest.json"), &manifest_file).unwrap();
        for path in [
            message_path,
            json_manifest["semantic_ir"].as_str().unwrap(),
            json_manifest["source"].as_str().unwrap(),
        ] {
            let destination = independent.join(path);
            fs::create_dir_all(destination.parent().unwrap()).unwrap();
            fs::copy(publication.join(path), destination).unwrap();
        }
        let generate = |output: &str, message: Option<&str>| {
            let mut cli = Command::new(env!("CARGO_BIN_EXE_aifix_message_context"));
            cli.current_dir(&independent).args([
                "--generate-from-json",
                "manifest.json",
                "--output",
                output,
            ]);
            if let Some(identity) = message {
                cli.args(["--message", identity]);
            }
            cli.output().unwrap()
        };
        for (output, message) in [
            ("all", None),
            ("exact-name", Some("ReadV2")),
            ("stable-id", Some(identity.as_str())),
        ] {
            for _ in 0..2 {
                let result = generate(output, message);
                assert!(result.status.success(), "{result:?}");
                let generated = independent.join(output);
                for artifact in [collection, file] {
                    assert_eq!(
                        fs::read(generated.join(artifact)).unwrap(),
                        fs::read(dir.join("generated").join(artifact)).unwrap()
                    );
                }
                let report = read_json(&generated.join("manifest.json"));
                assert_eq!(report["messages"], manifest["messages"]);
                assert_eq!(report["counts"]["independently_verified_scopes"], 1);
            }
        }
        let miss = generate("wrong-case", Some("readv2"));
        assert!(!miss.status.success(), "{miss:?}");
        assert!(!independent.join("wrong-case").exists());

        // A separate original file is needed only for the historical direct-IR comparison.
        let embedded = read_json(&independent.join(json_manifest["source"].as_str().unwrap()));
        assert_eq!(embedded, source);
        fs::write(
            independent.join("direct-source.txt"),
            embedded.as_str().unwrap(),
        )
        .unwrap();
        let direct = Command::new(env!("CARGO_BIN_EXE_aifix_message_context"))
            .current_dir(&independent)
            .args([
                "--batch-rust",
                "direct-source.txt",
                json_manifest["semantic_ir"].as_str().unwrap(),
                "direct",
                "--allow-model-supported",
            ])
            .output()
            .unwrap();
        assert!(direct.status.success(), "{direct:?}");
        for artifact in [collection, file] {
            assert_eq!(
                fs::read(independent.join("direct").join(artifact)).unwrap(),
                fs::read(independent.join("all").join(artifact)).unwrap()
            );
        }

        for (path, replacement) in [
            (message_path, None),
            (message_path, Some(b"{}".as_slice())),
            (
                json_manifest["source"].as_str().unwrap(),
                Some(b"\"changed\"\n".as_slice()),
            ),
            (
                json_manifest["semantic_ir"].as_str().unwrap(),
                Some(b"{}".as_slice()),
            ),
            (
                "manifest.json",
                Some(
                    br#"{"kind":"aiagents_message_ir_collection","schema_version":99}"#.as_slice(),
                ),
            ),
        ] {
            let path = independent.join(path);
            let original = fs::read(&path).unwrap();
            if let Some(bytes) = replacement {
                fs::write(&path, bytes).unwrap();
            } else {
                fs::remove_file(&path).unwrap();
            }
            let rejected = generate("invalid", None);
            assert!(!rejected.status.success(), "{rejected:?}");
            assert!(!independent.join("invalid").exists());
            fs::write(&path, original).unwrap();
        }

        for field in ["messages", "generation_policy"] {
            let mut edited = json_manifest.clone();
            if field == "messages" {
                edited[field][identity] = json!("../different.json");
            } else {
                edited[field]["allow_model_supported"] = json!(false);
            }
            fs::write(&manifest_file, serde_json::to_vec_pretty(&edited).unwrap()).unwrap();
            let rejected = generate("invalid-manifest", None);
            assert!(!rejected.status.success(), "{rejected:?}");
            assert!(!independent.join("invalid-manifest").exists());
            fs::copy(publication.join("manifest.json"), &manifest_file).unwrap();
        }

        let mut conflicting = read_json(&independent.join(message_path));
        conflicting["id"] = json!("entity:0");
        fs::write(
            independent.join(message_path),
            serde_json::to_vec_pretty(&conflicting).unwrap(),
        )
        .unwrap();
        let rejected = generate("conflicting", None);
        assert!(
            String::from_utf8_lossy(&rejected.stderr).contains("differs from the authoritative IR")
        );
        assert!(!independent.join("conflicting").exists());
    }
    let rust = fs::read(dir.join("generated").join(collection)).unwrap();
    let checkpoint = dir.join("source_messages.v10.checkpoint.json");
    let checkpoint_bytes = fs::read(&checkpoint).unwrap();
    let saved_publication = dir.join("original-json");
    fs::rename(&publication, &saved_publication).unwrap();
    let legacy = dir.join("source_messages-json");
    fs::create_dir(&legacy).unwrap();
    fs::write(legacy.join("keep.txt"), "legacy").unwrap();
    if partial_receive {
        let offline = |args: &[&str]| {
            let mut replay = Command::new(command.get_program());
            replay
                .current_dir(&dir)
                .args(command.get_args())
                .envs(
                    command
                        .get_envs()
                        .filter_map(|(key, value)| Some((key, value?))),
                )
                .env("AIFIX_IDENTITY_REPLAY", "1")
                .env("AIFIX_OFFLINE_REPLAY", "1")
                .env("AIFIX_COVERAGE_AUDIT_JSON", "diagnostic.json")
                .envs([
                    ("AIFIX_LLM_STRUCTURE", "1"),
                    ("AIFIX_LLM_TABLE_ROLES", "1"),
                    ("AIFIX_SEMANTIC_VERIFY", "1"),
                    ("AIFIX_ASSERTION_VERIFY", "1"),
                    ("AIFIX_RELATION_EXTRACT", "1"),
                    ("AIFIX_STRUCTURE_LLM_REPLAY", "1"),
                ])
                .args(args)
                .output()
                .unwrap()
        };
        let graph = offline(&["--graph-only"]);
        assert!(graph.status.success(), "{graph:?}");
        assert!(dir.join("diagnostic.json.semantic-ir.json").is_file());
        assert!(!publication.exists());
        // Recreate the prior ID-only layout for the exact same IR.
        let old_snapshot = Path::new(message_path)
            .parent()
            .unwrap()
            .to_str()
            .unwrap()
            .replacen("snapshot_master_v2_", "snapshot_", 1);
        let old_message = format!("{old_snapshot}/{encoded_id}.json");
        let old_ir = format!("{old_snapshot}/semantic-ir.json");
        fs::create_dir_all(publication.join(&old_snapshot)).unwrap();
        fs::copy(
            saved_publication.join(message_path),
            publication.join(&old_message),
        )
        .unwrap();
        fs::copy(
            saved_publication.join(json_manifest["semantic_ir"].as_str().unwrap()),
            publication.join(&old_ir),
        )
        .unwrap();
        let mut old_manifest = json_manifest.clone();
        old_manifest["schema_version"] = json!(1);
        old_manifest.as_object_mut().unwrap().remove("source");
        old_manifest
            .as_object_mut()
            .unwrap()
            .remove("generation_policy");
        old_manifest["messages"][identity] = json!(old_message);
        old_manifest["semantic_ir"] = json!(old_ir);
        fs::write(
            publication.join("manifest.json"),
            serde_json::to_vec(&old_manifest).unwrap(),
        )
        .unwrap();
        // A Rust destination failure must still activate the new JSON master.
        fs::write(dir.join("blocked-rust"), b"keep").unwrap();
        let blocked = offline(&["--document-wide", "blocked-rust"]);
        assert!(!blocked.status.success(), "{blocked:?}");
        assert_eq!(read_json(&publication.join("manifest.json")), json_manifest);
        assert!(publication.join(message_path).is_file());
        assert_eq!(fs::read(dir.join("blocked-rust")).unwrap(), b"keep");
        assert_eq!(fs::read(&checkpoint).unwrap(), checkpoint_bytes);
        let no_codegen = offline(&["--no-codegen", "--document-wide", "no-codegen"]);
        assert_eq!(
            fs::read(publication.join(&old_message)).unwrap(),
            fs::read(saved_publication.join(message_path)).unwrap(),
        );
        assert_eq!(read_json(&publication.join(&old_ir)), ir);

        assert!(no_codegen.status.success(), "{no_codegen:?}");
        assert!(publication.join(message_path).is_file());
        assert!(!dir.join("no-codegen").exists());
    }
    let replay = command
        .env("AIFIX_IDENTITY_REPLAY", "1")
        .env("AIFIX_OFFLINE_REPLAY", "1")
        .args(["--document-wide", "replayed"])
        .output()
        .unwrap();
    assert!(replay.status.success(), "{replay:?}");
    assert_eq!(
        fs::read(dir.join("replayed").join(collection)).unwrap(),
        rust
    );
    assert_eq!(
        fs::read(dir.join("generated").join(file)).unwrap(),
        fs::read(dir.join("replayed").join(file)).unwrap()
    );
    let replay_manifest = read_json(&dir.join("replayed/manifest.json"));
    assert_eq!(
        replay_manifest["counts"]["independently_verified_scopes"],
        manifest["counts"]["independently_verified_scopes"]
    );
    assert_eq!(replay_manifest["messages"], manifest["messages"]);
    assert_eq!(fs::read(&checkpoint).unwrap(), checkpoint_bytes);
    for path in [
        "manifest.json",
        message_path,
        json_manifest["semantic_ir"].as_str().unwrap(),
    ] {
        assert_eq!(
            fs::read(publication.join(path)).unwrap(),
            fs::read(saved_publication.join(path)).unwrap(),
            "{path}"
        );
    }
    assert_eq!(
        fs::read_to_string(legacy.join("keep.txt")).unwrap(),
        "legacy"
    );
    #[cfg(unix)]
    if partial_receive {
        use std::os::unix::fs::PermissionsExt;
        // Force a compiler error through the real workflow, without changing protocol data.
        let tools = dir.join("failing-toolchain");
        fs::create_dir(&tools).unwrap();
        let rustc = tools.join("rustc");
        fs::write(&rustc, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(&rustc, fs::Permissions::from_mode(0o700)).unwrap();
        let failed = Command::new(command.get_program())
            .current_dir(&dir)
            .args([
                "-c",
                "config/config.json",
                "-f",
                ".",
                "-t",
                "extract_message_tables",
                "-a",
                "source.md",
                "--document-wide",
                "failed-verification",
            ])
            .env("AIFIX_IDENTITY_REPLAY", "1")
            .env("AIFIX_OFFLINE_REPLAY", "1")
            .env("RUSTC", &rustc)
            .output()
            .unwrap();
        assert!(failed.status.success(), "{failed:?}");
        let directory = dir.join("failed-verification");
        let failure = read_json(&directory.join("manifest.json"));
        let scope = &failure["messages"][identity]["scopes"]["text_frame_encoder"];
        assert_eq!(scope["contract_ready"], true);
        assert_eq!(scope["ready"], false);
        assert_eq!(scope["status"], "blocked");
        assert_eq!(scope["primary_blocker"], "executable_verification");
        assert!(scope["artifact"].is_null());
        assert_eq!(scope["independent_verification"], "compilation_failed");
        let diagnostic = scope["diagnostic_artifact"]["file"].as_str().unwrap();
        assert!(directory.join(diagnostic).is_file());
        assert_eq!(failure["counts"]["generated_artifacts"], 0);
        assert_eq!(failure["counts"]["failed_verification_scopes"], 1);
        assert!(
            !fs::read_to_string(directory.join(failure["rust_collection"].as_str().unwrap()))
                .unwrap()
                .contains(diagnostic)
        );
    }
    let mut stale_checkpoint = read_json(&checkpoint);
    stale_checkpoint["message_completion_attempts"]["wire:document"]["outcome"]["binding"] =
        json!("changed prerequisite");
    let stale_bytes = serde_json::to_vec(&stale_checkpoint).unwrap();
    fs::write(&checkpoint, &stale_bytes).unwrap();
    let stale_replay = command.output().unwrap();
    assert!(stale_replay.status.success(), "{stale_replay:?}");
    let replayed_manifest = read_json(&dir.join("replayed/manifest.json"));
    assert_eq!(replayed_manifest["counts"]["generated_artifacts"], 0);
    assert_eq!(
        replayed_manifest["counts"]["complete_directional_payload_contracts"],
        1
    );
    assert!(dir.join("replayed").join(file).exists());
    assert_eq!(fs::read(&checkpoint).unwrap(), stale_bytes);
    if partial_receive {
        let pinned = Command::new(env!("CARGO_BIN_EXE_aifix_message_context"))
            .args(["--generate-from-json"])
            .arg(publication.join(format!("{snapshot}.manifest.json")))
            .arg("--output")
            .arg(dir.join("pinned-rust"))
            .output()
            .unwrap();
        assert!(pinned.status.success(), "{pinned:?}");
        assert_eq!(
            fs::read(dir.join("pinned-rust").join(file)).unwrap(),
            fs::read(dir.join("generated").join(file)).unwrap()
        );
    }
    let stale_manifest = read_json(&publication.join("manifest.json"));
    let message_path = stale_manifest["messages"][identity].as_str().unwrap();
    fs::write(publication.join(message_path), b"{}").unwrap();
    let conflict = command.output().unwrap();
    assert!(!conflict.status.success(), "{conflict:?}");
    assert!(
        String::from_utf8_lossy(&conflict.stdout)
            .contains("conflicts with existing artifact bytes")
            || String::from_utf8_lossy(&conflict.stderr)
                .contains("conflicts with existing artifact bytes")
    );
    assert_eq!(fs::read(publication.join(message_path)).unwrap(), b"{}");
    assert_eq!(fs::read(&checkpoint).unwrap(), stale_bytes);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn blank_extraction_and_audit_replies_are_retried() {
    exercise_blank_review(true);
}

#[test]
fn repeated_blank_audit_keeps_the_assertion_unresolved() {
    exercise_blank_review(false);
}

fn exercise_blank_review(review_succeeds: bool) {
    const PARAPHRASE: &str = "Read requests contain a counter.";
    let name = format!("blank-{review_succeeds}");
    let (dir, command, output) = run_fixture(&name, SOURCE, 6, move |call, request| match call {
        0 => " \n\t ".to_owned(),
        1 => {
            assert!(request.contains("Previous response did not follow the contract"));
            let mut declaration = read_v2_declaration("S2");
            declaration["declaration"]["category"] = json!("request message");
            json!({"facts": [declaration, read_v2_fact(PARAPHRASE, "S3", "S2")]}).to_string()
        }
        2 => {
            assert!(request.contains("Find relevant atomic assertions missing"));
            assert!(request.contains(PARAPHRASE));
            json!({"facts":[]}).to_string()
        }
        3 => entity_review(DECLARATION, "definition"),
        4 => {
            assert!(request.contains("NUMBERED ORIGINAL EVIDENCE"));
            "\n\n".to_owned()
        }
        _ => {
            assert!(request.contains("blank completion"));
            if review_succeeds {
                entity_review(COUNTER, "current_rule")
            } else {
                "  \n  ".to_owned()
            }
        }
    });
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("FACT AUDIT RETRY: blank completion"));
    let normal = dir.join("source_messages-json");
    let unverified = dir.join("source_messages-json-unverified");
    let checkpoint = dir.join("source_messages.v10.checkpoint.json");
    let (destination, expected_review) = if review_succeeds {
        assert!(!unverified.exists());
        assert!(!checkpoint.exists());
        (normal, "supported")
    } else {
        assert!(!normal.exists());
        assert!(checkpoint.exists());
        assert!(stdout.contains("Model returned two blank support reviews"));
        (unverified, "unresolved")
    };
    let facts = read_json(&destination.join("facts.json"));
    let state;
    let target = json!({"entity":[SOURCE.find("ReadV2").unwrap()]});
    let fact = if review_succeeds {
        &facts[read_v2_path(SOURCE)][1]
    } else {
        assert_eq!(facts[read_v2_path(SOURCE)].as_array().unwrap().len(), 1);
        state = read_json(&checkpoint);
        &held_group(&state, &target)[1]
    };
    assert_eq!(fact["statement"], PARAPHRASE);
    assert_eq!(fact["review"], expected_review);
    if review_succeeds {
        assert_eq!(fact["review_evidence_quote"], COUNTER);
    } else {
        assert!(fact.get("review_evidence_quote").is_none());
    }
    assert_eq!(fs::read_to_string(dir.join("source.md")).unwrap(), SOURCE);
    if !review_succeeds {
        let legacy_bytes = fs::read(destination.join("manifest.json")).unwrap();
        let checkpoint_bytes = fs::read(&checkpoint).unwrap();
        let replay = Command::new(command.get_program())
            .current_dir(&dir)
            .args(command.get_args().filter(|arg| *arg != "--extract-only"))
            .envs(
                command
                    .get_envs()
                    .filter_map(|(key, value)| Some((key, value?))),
            )
            .env("AIFIX_IDENTITY_REPLAY", "1")
            .env("AIFIX_OFFLINE_REPLAY", "1")
            .output()
            .unwrap();
        assert!(replay.status.success(), "{replay:?}");
        let collection = dir.join("source_messages-json-ir");
        let indexed = read_json(&collection.join("manifest.json"));
        let message = indexed["messages"]
            .as_object()
            .unwrap()
            .values()
            .next()
            .unwrap();
        let draft = read_json(&collection.join(message.as_str().unwrap()));
        let nodes = draft["graph"]["nodes"].as_array().unwrap();
        assert!(
            nodes
                .iter()
                .any(|node| node["statement"] == PARAPHRASE && node["status"] == "unresolved")
        );
        assert!(
            nodes
                .iter()
                .any(|node| node["quote"] == fact["evidence_quote"])
        );
        let mut contradicted = read_json(&dir.join("audit.json.semantic-ir.json"));
        let nodes = contradicted["graph"]["nodes"].as_array_mut().unwrap();
        let assertion = nodes
            .iter_mut()
            .find(|node| node["kind"] == "assertion" && node["statement"] == PARAPHRASE)
            .unwrap();
        assertion["status"] = json!("contradicted");
        assertion["assessed_verdict"] = json!("contradicted");
        fs::write(
            dir.join("conflict.json"),
            serde_json::to_vec(&contradicted).unwrap(),
        )
        .unwrap();
        let export = Command::new(env!("CARGO_BIN_EXE_aifix_message_context"))
            .current_dir(&dir)
            .args([
                "--batch-json",
                "source.md",
                "conflict.json",
                "conflict-export",
            ])
            .output()
            .unwrap();
        assert!(export.status.success(), "{export:?}");
        let directory = dir.join("conflict-export");
        let index = read_json(&directory.join("manifest.json"));
        let message = index["messages"]
            .as_object()
            .unwrap()
            .values()
            .next()
            .unwrap();
        let published = read_json(&directory.join(message.as_str().unwrap()));
        assert!(
            published["graph"]["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|node| {
                    node["statement"] == PARAPHRASE && node["status"] == "contradicted"
                })
        );
        assert_eq!(
            fs::read(destination.join("manifest.json")).unwrap(),
            legacy_bytes
        );
        assert_eq!(fs::read(&checkpoint).unwrap(), checkpoint_bytes);
        assert!(!dir.join("source_messages-json").exists());
        assert_eq!(
            read_json(&dir.join("generated/manifest.json"))["counts"]["generated_artifacts"],
            0
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn different_occurrences_receive_independent_entity_reviews() {
    let source = concat!(
        "ReadV2 is the studio's request form.\n",
        "The gate opens only when powered.\n",
        "The gate opens only when cooled.\n",
    );
    let wrong = "The gate opens only when powered.";
    let statement = "The gate opens only when cooled.";
    let (dir, _, output) =
        run_fixture("alternate-citation", source, 5, move |call, _| match call {
            0 => json!({"facts": [
                read_v2_declaration("S1"), read_v2_fact(statement, "S2", "S1"),
                read_v2_fact(statement, "S3", "S1")
            ]})
            .to_string(),
            1 => json!({"facts": []}).to_string(),
            2 => entity_review(DECLARATION, "definition"),
            3 => "UNSUPPORTED".into(),
            _ => entity_review(statement, "current_rule"),
        });
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let facts = read_json(&dir.join("source_messages-json-unverified/facts.json"));
    let published = &facts[read_v2_path(source)];
    assert_eq!(published.as_array().unwrap().len(), 2);
    assert_eq!(published[1]["review_evidence_quote"], statement);
    assert_eq!(
        published[1]["source_byte_offset"],
        source.find(statement).unwrap()
    );
    let state = read_json(&dir.join("source_messages.v10.checkpoint.json"));
    let group = held_group(&state, &json!({"entity":[0]}));
    assert_eq!(group[1]["evidence_quote"], format!("{wrong}\n"));
    assert_eq!(group[1]["review"], "unresolved");
    assert_eq!(group[2]["review"], "supported");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn verbatim_fragment_cannot_bypass_review_of_a_condition() {
    let source =
        "ReadV2 is the studio's request form.\nThe gate opens when warm unless it is locked.\n";
    let statement = "The gate opens when warm";
    let (dir, _, output) = run_fixture("missing-qualification", source, 4, move |call, text| {
        match call {
            0 => json!({"facts":[read_v2_declaration("S1"),read_v2_fact(statement,"S2","S1")]})
                .to_string(),
            1 => json!({"facts":[]}).to_string(),
            2 => entity_review(DECLARATION, "definition"),
            _ => {
                assert!(text.contains("Use partially_supported if the claim omits a restriction"));
                assert!(text.contains("The gate opens when warm unless it is locked."));
                json!({
                        "role":"current_rule", "supports_all_entities":true,
                        "evidence_quote":"The gate opens when warm",
                        "semantics":{"verdict":"partially_supported","evidence":[],
                            "qualifications":[
                                {"kind":"condition","interpretation":"Temperature permits opening","fragment":0,"quote":"when warm"},
                                {"kind":"exception","interpretation":null,"fragment":0,"quote":"unless it is locked"}
                            ]}
                    }).to_string()
            }
        }
    });
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(!dir.join("source_messages-json").exists());
    let facts = read_json(&dir.join("source_messages-json-unverified/facts.json"));
    assert_eq!(facts[read_v2_path(source)].as_array().unwrap().len(), 1);
    let state = read_json(&dir.join("source_messages.v10.checkpoint.json"));
    let fact = &held_group(&state, &json!({"entity":[0]}))[1];
    assert_eq!(fact["statement"], statement);
    assert_eq!(fact["review"], "unresolved");
    assert_eq!(
        fact["semantic_assessment"]["verdict"],
        "partially_supported"
    );
    assert_eq!(
        fact["semantic_assessment"]["qualifications"][1]["kind"],
        "exception"
    );
    assert_eq!(
        fact["semantic_assessment"]["qualifications"][1]["status"],
        "unresolved"
    );
    assert!(fact.get("review_evidence_quote").is_none());
    assert!(fact.get("review_evidence_occurrence").is_none());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reviews_local_and_shared_rules_in_an_unrelated_document() {
    let source = include_str!("fixtures/ceramic-studio-policy.md");
    let shared = "Both Atelier β and Atelier Β require gloves unless the clay is dry.";
    let local = "Only this bench requires an attendant while the kiln is open.";
    let historical = "In 2020 the studio required dust masks outdoors.";
    let illustrative = "For illustration, the teacher pretends the kiln can run unattended.";
    let fenced = "Atelier Β can skip every inspection.";
    let unknown = "Someone might change the policy next year.";
    let incorrect_table = "Glaze Δ belongs to batch 72.";
    let (dir, mut command, output) =
        run_fixture("ceramic-policy", source, 6, move |call, request| {
            if call == 0 {
                let candidate = |statement, source_line| {
                    let id = request
                        .lines()
                        .filter_map(|line| line.strip_prefix('[')?.split_once("] "))
                        .find_map(|(id, text)| (text == source_line).then_some(id))
                        .unwrap();
                    json!({"statement": statement, "segment_id": id})
                };
                return json!({"facts": [
                    candidate(shared, shared),
                    candidate(local, local),
                    candidate(historical, historical),
                    candidate(illustrative, illustrative),
                    candidate(fenced, fenced),
                    candidate(unknown, unknown),
                    candidate(incorrect_table, "| Δ | 27 | ψ |")
                ]})
                .to_string();
            }
            if call == 1 {
                return json!({"facts": []}).to_string();
            }
            assert!(request.contains("Classify the single source excerpt"));
            assert!(!request.contains("DESTINATION:"));
            let cited = primary_review_excerpt(request);
            match cited {
                cited if cited == shared => {
                    assert!(request.contains("## Atelier β"));
                    scope_review("current_rule", true)
                }
                cited if cited == local => {
                    assert!(request.contains("## Atelier Β"));
                    scope_review("current_rule", true)
                }
                cited if cited == historical => scope_review("historical", false),
                cited if cited == illustrative => scope_review("illustrative", false),
                _ => panic!("unexpected review citation {cited:?}"),
            }
        });
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let destination = dir.join("source_messages-json-unverified");
    let facts = read_json(&destination.join("facts.json"));
    assert_eq!(facts.as_object().unwrap().len(), 2);
    assert_eq!(facts["sections/line-4.md"][0]["statement"], shared);
    assert_eq!(facts["sections/line-8.md"][0]["statement"], local);
    for absent in [historical, illustrative, fenced, unknown, incorrect_table] {
        assert!(!facts.to_string().contains(absent));
    }
    let checkpoint = dir.join("source_messages.v10.checkpoint.json");
    let before = fs::read(&checkpoint).unwrap();
    let held = read_json(&checkpoint);
    assert_eq!(held["candidates"].as_array().unwrap().len(), 7);
    assert_eq!(
        held_group(&held, &json!({"section_claim": {"heading_line": 12}}))[0]["review"],
        "unresolved"
    );
    assert_eq!(
        held_group(&held, &json!({"section_claim": {"heading_line": 15}}))[0]["review"],
        "unresolved"
    );
    assert_eq!(
        held_group(&held, &json!({"section_claim": {"heading_line": 12}}))[0]["scope_review"]["role"],
        "historical"
    );
    assert_eq!(
        held_group(&held, &json!({"section_claim": {"heading_line": 15}}))[0]["scope_review"]["role"],
        "illustrative"
    );
    let replay = command
        .env("AIFIX_IDENTITY_REPLAY", "1")
        .env("AIFIX_OFFLINE_REPLAY", "1")
        .env("AIFIX_COVERAGE_AUDIT_JSON", "scope-replay.json")
        .output()
        .unwrap();
    assert!(
        replay.status.success(),
        "{}",
        String::from_utf8_lossy(&replay.stdout)
    );
    assert_eq!(fs::read(&checkpoint).unwrap(), before);
    assert_eq!(read_json(&destination.join("facts.json")), facts);
    let resumed = command
        .env("AIFIX_IDENTITY_REPLAY", "0")
        .env_remove("AIFIX_OFFLINE_REPLAY")
        .output()
        .unwrap();
    assert!(
        resumed.status.success(),
        "{}",
        String::from_utf8_lossy(&resumed.stdout)
    );
    assert!(String::from_utf8_lossy(&resumed.stdout).contains("OUTPUT ALREADY PUBLISHED"));
    assert_eq!(fs::read(&checkpoint).unwrap(), before);
    assert_eq!(read_json(&destination.join("facts.json")), facts);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rejects_publication_when_every_shared_scope_claim_is_unsupported() {
    let source = "The old workshop once had a single restricted entry.";
    let (dir, _, output) =
        run_fixture(
            "unsupported-shared",
            source,
            3,
            move |call, request| match call {
                0 => json!({"facts":[{"statement":source,"segment_id":"S1","scope":"document"}]})
                    .to_string(),
                1 => json!({"facts":[]}).to_string(),
                _ => {
                    assert!(request.contains("applicability is document-wide"));
                    "UNSUPPORTED".into()
                }
            },
        );
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("No assertions passed publication scope review")
    );
    for path in ["source_messages-json", "source_messages-json-unverified"] {
        assert!(!dir.join(path).exists());
    }
    let held = read_json(&dir.join("source_messages.v10.checkpoint.json"));
    assert_eq!(
        held_group(&held, &json!("document_claim"))[0]["review"],
        "unresolved"
    );
    assert_eq!(held["candidates"][0]["facts"][0]["statement"], source);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn shared_publication_uses_complete_source_literal_instead_of_model_transcription() {
    let literal = format!(
        "The batch for glaze Δ is 27. {}Keep the kiln closed unless the guard unlocks it.",
        "The studio owns this kiln and uses the stated batch number. ".repeat(6)
    );
    assert!(literal.find("unless").unwrap() > 320);
    let source = format!("## Workshop rules\n{literal}\n");
    let incorrect = "Glaze Δ uses batch 72 and the kiln must always remain closed.";
    let reviewed = literal.clone();
    let (dir, _, output) =
        run_fixture(
            "literal-scope-proof",
            &source,
            3,
            move |call, request| match call {
                0 => json!({"facts":[{"statement":incorrect,"segment_id":"S2"}]}).to_string(),
                1 => json!({"facts":[]}).to_string(),
                _ => {
                    assert!(request.contains(&reviewed));
                    assert!(!request.contains(incorrect));
                    scope_review("current_rule", true)
                }
            },
        );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let held = read_json(&dir.join("source_messages.v10.checkpoint.json"));
    assert_eq!(held["candidates"][0]["facts"][0]["statement"], incorrect);
    let output = dir.join("source_messages-json-unverified");
    let facts = read_json(&output.join("facts.json"));
    let assertion = &facts["sections/line-1.md"][0];
    assert_eq!(assertion["statement"], literal);
    assert_eq!(assertion["evidence_quote"], literal);
    assert_eq!(assertion["review_evidence_quote"], literal);
    assert_eq!(assertion["origin"], "literal_source");
    assert_eq!(assertion["scope_review"]["role"], "current_rule");
    assert!(!facts.to_string().contains(incorrect));
    assert_eq!(fs::read_to_string(dir.join("source.md")).unwrap(), source);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn malformed_scope_reply_gets_one_constrained_retry() {
    let source = "# Testing intervals\nIf the cover opens, pause until it is locked again.\n";
    let statement = "If the cover opens, pause until it is locked again.";
    let (dir, _, output) = run_fixture(
        "malformed-scope",
        source,
        4,
        move |call, request| match call {
            0 => json!({"facts":[{"statement":statement,"segment_id":"S2"}]}).to_string(),
            1 => json!({"facts":[]}).to_string(),
            2 => json!({"role":"current_rule","supports_scope":"true"}).to_string(),
            _ => {
                assert!(request.contains("boolean supports_target"));
                assert!(request.contains(statement));
                scope_review("current_rule", true)
            }
        },
    );
    assert!(output.status.success());
    let facts = read_json(&dir.join("source_messages-json/facts.json"));
    assert_eq!(facts["sections/line-1.md"][0]["statement"], statement);
    assert_eq!(
        facts["sections/line-1.md"][0]["scope_review"]["applicability"],
        "section"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn typed_analysis_completes_without_creating_protocol_files_and_can_resume_publication() {
    let statement = "Keep the valve shut unless the chamber is empty.";
    let source = format!("# Workshop procedure\n{statement}\n");
    let (dir, mut command, output) =
        run_fixture_with_analysis_mode("analysis-mode", &source, 3, true, move |call, request| {
            match call {
                0 => json!({"facts":[{"statement":statement,"segment_id":"S2"}]}).to_string(),
                1 => json!({"facts":[]}).to_string(),
                _ => {
                    assert!(request.contains(statement));
                    scope_review("current_rule", true)
                }
            }
        });
    assert!(output.status.success());
    let checkpoint_path = dir.join("source_messages.v10.checkpoint.json");
    let state = read_json(&checkpoint_path);
    let evidence = &held_group(&state, &json!({"section_claim":{"heading_line":1}}))[0];
    assert_eq!(evidence["review"], "supported");
    assert_eq!(evidence["review_evidence_quote"], statement);
    assert!(state.get("files").is_none());
    assert!(!dir.join("source_messages-json").exists());
    assert!(!dir.join("source_messages-json-unverified").exists());

    let resumed = command.env("AIFIX_ANALYSIS_ONLY", "0").output().unwrap();
    assert!(resumed.status.success());
    assert!(
        dir.join("source_messages-json/sections/line-1.json")
            .exists()
    );
    assert!(!checkpoint_path.exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn analysis_only_preserves_an_unscoped_root_assertion() {
    let statement = "The author may reconsider this policy.";
    let (dir, _, output) =
        run_fixture_with_analysis_mode("ownerless-analysis", statement, 2, true, move |call, _| {
            if call == 0 {
                json!({"facts":[{"statement":statement,"segment_id":"S1"}]}).to_string()
            } else {
                json!({"facts":[]}).to_string()
            }
        });
    assert!(output.status.success());
    let state = read_json(&dir.join("source_messages.v10.checkpoint.json"));
    assert!(state["assertion_groups"].as_array().unwrap().is_empty());
    assert_eq!(state["candidates"][0]["facts"][0]["statement"], statement);
    assert!(!dir.join("source_messages-json").exists());
    assert!(!dir.join("source_messages-json-unverified").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn observatory_review_preserves_document_and_section_applicability() {
    let source = include_str!("fixtures/observatory-policy.md");
    let root = source.lines().next().unwrap();
    let local =
        "When the indicator is amber, do not dispatch a case unless the duty engineer approves it.";
    let history = "In the original edition, staff were required to log an open case at daybreak.";
    let (dir, _, output) = run_fixture_with_analysis_mode(
        "observatory-policy",
        source,
        5,
        true,
        move |call, request| {
            if call == 0 {
                let segment = |source_line| {
                    request
                        .lines()
                        .filter_map(|line| line.strip_prefix('[')?.split_once("] "))
                        .find_map(|(id, text)| (text == source_line).then_some(id))
                        .unwrap()
                };
                return json!({"facts": [
                    {"statement": root, "segment_id": segment(root), "scope": "document"},
                    {"statement": local, "segment_id": segment(local)},
                    {"statement": history, "segment_id": segment(history)}
                ]})
                .to_string();
            }
            if call == 1 {
                return json!({"facts": []}).to_string();
            }
            let excerpt = primary_review_excerpt(request);
            match excerpt.trim() {
                excerpt if excerpt == root => {
                    assert!(request.contains("applicability is document-wide"));
                    scope_review("current_rule", true)
                }
                excerpt if excerpt == local => {
                    assert!(request.contains("## Dispatch δ"));
                    scope_review("current_rule", true)
                }
                excerpt if excerpt == history => scope_review("historical", false),
                _ => panic!("unexpected scope excerpt {excerpt:?}"),
            }
        },
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let state = read_json(&dir.join("source_messages.v10.checkpoint.json"));
    let facts = held_group(&state, &json!("document_claim"));
    assert_eq!(facts[0]["review_evidence_quote"], root);
    assert_eq!(facts[0]["scope_review"]["applicability"], "document");
    let facts = held_group(&state, &json!({"section_claim":{"heading_line":15}}));
    assert_eq!(facts[0]["review_evidence_quote"], local);
    assert_eq!(facts[0]["scope_review"]["applicability"], "section");
    let span = &facts[0]["scope_review"]["original_span"];
    let start = source.find(local).unwrap();
    assert_eq!(
        span,
        &json!({"start_byte":start,"end_byte":start+local.len(),"line":19})
    );
    let facts = held_group(&state, &json!({"section_claim":{"heading_line":26}}));
    assert_eq!(facts[0]["statement"], history);
    assert_eq!(facts[0]["review"], "unresolved");
    assert_eq!(facts[0]["scope_review"]["role"], "historical");
    assert!(!dir.join("source_messages-json").exists());
    assert!(!dir.join("source_messages-json-unverified").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn resumed_review_cannot_publish_with_changed_original_proof_coordinates() {
    let source = "# Atelier β\nKeep the valve shut unless the chamber is empty.\n";
    let statement = source.lines().last().unwrap();
    let (dir, mut command, output) = run_fixture_with_analysis_mode(
        "original-proof",
        source,
        3,
        true,
        move |call, _| match call {
            0 => json!({"facts":[{"statement":statement,"segment_id":"S2"}]}).to_string(),
            1 => json!({"facts":[]}).to_string(),
            _ => scope_review("current_rule", true),
        },
    );
    assert!(output.status.success());
    let path = dir.join("source_messages.v10.checkpoint.json");
    let mut state = read_json(&path);
    let proof = &mut state["assertion_groups"][0]["facts"][0]["scope_review"];
    let start = source.find(statement).unwrap();
    assert_eq!(proof["original_span"]["start_byte"], start);
    proof["original_span"]["start_byte"] = json!(start + 1);
    fs::write(&path, serde_json::to_vec(&state).unwrap()).unwrap();
    let resumed = command.env("AIFIX_ANALYSIS_ONLY", "0").output().unwrap();
    assert!(!resumed.status.success());
    assert!(!dir.join("source_messages-json").exists());
    assert!(!dir.join("source_messages-json-unverified").exists());
    let state = read_json(&path);
    assert_eq!(
        state["assertion_groups"][0]["facts"][0]["review"],
        "unresolved"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn identical_prose_in_distinct_sections_keeps_distinct_original_spans() {
    let statement = "The valve must remain closed during the test.";
    let source = format!("# Bench β\n{statement}\n\n# Bench Β\n{statement}\n");
    let (dir, _, output) = run_fixture_with_analysis_mode(
        "repeated-proof",
        &source,
        4,
        true,
        move |call, _| match call {
            0 => json!({"facts":[
                {"statement":statement,"segment_id":"S2"},
                {"statement":statement,"segment_id":"S4"}
            ]})
            .to_string(),
            1 => json!({"facts":[]}).to_string(),
            _ => scope_review("current_rule", true),
        },
    );
    assert!(output.status.success());
    let state = read_json(&dir.join("source_messages.v10.checkpoint.json"));
    let mut offsets = source.match_indices(statement).map(|(at, _)| at);
    for (heading, line) in [(1, 2), (4, 5)] {
        let facts = held_group(&state, &json!({"section_claim":{"heading_line":heading}}));
        let start = offsets.next().unwrap();
        assert_eq!(facts[0]["review"], "supported");
        assert_eq!(
            facts[0]["scope_review"]["original_span"],
            json!({"start_byte":start,"end_byte":start+statement.len(),"line":line})
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unrelated_entity_ledger_reviews_equivalence_aliases_and_wrong_applicability() {
    let source = include_str!("fixtures/generic-entity-ledger.md");
    let northern = "Atelier Élan is the archive's registered ceramic collection.";
    let southern =
        "Depot-β, also called Violet Reserve, records the same ceramic collection as Atelier Élan.";
    let rule = "Violet Reserve may move only after a humidity check unless evacuation is required.";
    let unrelated = "The Blue Repository is a separate travelling collection.";
    let courier = "The Blue Repository may move when its courier arrives.";
    let name = "entity-ledger";
    let (dir, mut command, output) = run_fixture_with_analysis_mode(
        name,
        source,
        8,
        true,
        move |call, request| {
            match call {
            0 => json!({"facts":[
                {"statement":northern,"segment_id":"S2","scope":"document",
                    "declaration":{"name":"Atelier Élan","category":"ceramic collection"}},
                {"statement":southern,"segment_id":"S4",
                    "declaration":{"name":"Depot-β","category":"ceramic collection"},"aliases":["Violet Reserve"],
                    "references":[{"name":"Atelier Élan","segment_id":"S2","relation":"same_entity"}]},
                {"statement":rule,"segment_id":"S5",
                    "owners":[{"name":"Violet Reserve","segment_id":"S4"}]},
                {"statement":unrelated,"segment_id":"S7",
                    "declaration":{"name":"The Blue Repository","category":"travelling collection"}},
                {"statement":courier,"segment_id":"S8",
                    "owners":[{"name":"Depot-β","segment_id":"S4"}]}
            ]}).to_string(),
            1 => json!({"facts":[]}).to_string(),
            2 => {
                assert!(request.contains("RELATION EXCERPT"));
                json!({"evidence_quote":southern}).to_string()
            }
            3 => entity_review(northern, "definition"),
            4 => entity_review(southern, "definition"),
            5 => {
                assert!(request.contains("Proposed aliases: [\\\"Violet Reserve\\\"]") || request.contains("Proposed aliases: [\"Violet Reserve\"]"));
                entity_review(rule, "current_rule")
            }
            6 => {
                assert!(request.contains(courier));
                json!({"evidence_quote":courier, "role":"current_rule", "supports_all_entities":false}).to_string()
            }
            _ => entity_review(unrelated, "definition"),
        }
        },
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(!dir.join("source_messages-json").exists());
    assert!(!dir.join("source_messages-json-unverified").exists());
    let checkpoint = dir.join("source_messages.v10.checkpoint.json");
    let state = read_json(&checkpoint);
    let north_id = source.find("Atelier Élan").unwrap();
    let south_id = source.find("Depot-β").unwrap();
    let group = held_group(&state, &json!({"entity":[north_id]}));
    assert_eq!(group[2]["statement"], rule);
    assert_eq!(group[2]["review"], "supported");
    assert_eq!(group[3]["statement"], courier);
    assert_eq!(group[3]["review"], "unresolved");
    assert_eq!(
        state["equivalence_reviews"][0]["supporting_quote"],
        southern
    );

    let ir = read_json(&dir.join("audit.json.semantic-ir.json"));
    let edges = ir["graph"]["edges"].as_array().unwrap();
    let entity = format!("entity:{north_id}");
    for offset in [north_id, south_id] {
        assert!(edges.iter().any(|edge| edge["from"] == entity
            && edge["kind"] == "entity_declaration"
            && edge["to"] == format!("declaration:{offset}")));
    }
    assert!(
        ir["graph"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|node| { node["kind"] == "equivalence" && node["status"] == "supported" })
    );

    let bytes = fs::read(&checkpoint).unwrap();
    let replay = command
        .env("AIFIX_ANALYSIS_ONLY", "0")
        .env("AIFIX_IDENTITY_REPLAY", "1")
        .env("AIFIX_OFFLINE_REPLAY", "1")
        .output()
        .unwrap();
    assert!(
        replay.status.success(),
        "{}",
        String::from_utf8_lossy(&replay.stdout)
    );
    assert_eq!(fs::read(&checkpoint).unwrap(), bytes);
    let registry = read_json(&dir.join("audit.json.entity-registry.json"));
    assert_eq!(
        registry["registry"]["entities"][north_id.to_string()]["declarations"],
        json!([north_id, south_id])
    );
    assert_eq!(
        registry["reference_hypotheses"][0]["target_entity"],
        north_id
    );

    let publish = command
        .env("AIFIX_IDENTITY_REPLAY", "0")
        .env_remove("AIFIX_OFFLINE_REPLAY")
        .output()
        .unwrap();
    assert!(
        publish.status.success(),
        "{}",
        String::from_utf8_lossy(&publish.stdout)
    );
    let draft = dir.join("source_messages-json-unverified");
    let facts = read_json(&draft.join("facts.json"));
    let entities = read_json(&draft.join("entities.json"));
    assert_eq!(
        facts[format!("entities/{north_id}.md")]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        entities["declarations"][south_id.to_string()][0]["aliases"][0]["name"],
        "Violet Reserve"
    );
    assert!(!draft.join("messages").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn agreed_arbitrary_table_columns_supply_source_backed_declarations() {
    let source = include_str!("fixtures/generic-table-collections.md");
    let assertion = "Élan-β stays on the lower shelf unless humidity exceeds 60 percent.";
    let table_start = source.find("| Where").unwrap();
    let row_start = source.find("| Lower shelf").unwrap();
    let (dir, _, output) = run_fixture_with_flags(
        "collection-table",
        source,
        5,
        true,
        &[("AIFIX_LLM_TABLE_ROLES", "1")],
        move |call, request| match call {
            0 => json!({"facts":[{
                "statement":assertion,"segment_id":"S4",
                "owners":[{"name":"Élan-β","segment_id":"S4"}]
            }]})
            .to_string(),
            1 => json!({"facts":[]}).to_string(),
            2 | 3 => {
                assert!(request.contains("Interpret the supplied table"));
                json!({
                    "table_start":table_start, "role":"entity_declarations",
                    "row_structure":"independent", "entity_kind":"ceramic collection",
                    "functions":["declaration"], "columns":[],
                    "identifier_column":1, "evidence_row":row_start,
                    "evidence_column":1, "evidence_text":"Élan-β"
                })
                .to_string()
            }
            _ => {
                assert!(request.contains("=== NUMBERED ORIGINAL EVIDENCE ==="));
                assert!(request.contains("Markings"));
                json!({
                    "evidence_quote":"Keep there unless humidity exceeds 60 percent.",
                    "role":"current_rule",
                    "supports_all_entities":true,
                    "semantics":{"verdict":"fully_supported","qualification_completeness":"verified_explicit","evidence":[],"qualifications":[
                        {"kind":"exception","interpretation":"High humidity suspends lower-shelf storage","fragment":0,"quote":"unless humidity exceeds 60 percent"}
                    ]}
                }).to_string()
            }
        },
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let report = read_json(&dir.join("audit.json.entity-registry.json"));
    let first = source.find("Élan-β").unwrap();
    let second = source.find("舞-02").unwrap();
    let decls = &report["registry"]["declarations"];
    assert_eq!(decls[first.to_string()][0]["name"], "Élan-β");
    assert_eq!(decls[second.to_string()][0]["name"], "舞-02");
    assert_eq!(decls[first.to_string()][0]["origin"], "classified_table");
    assert_eq!(
        report["entity_associations"][0]["facts"][0]["statement"],
        assertion
    );
    assert_eq!(
        report["entity_associations"][0]["facts"][0]["review"],
        "supported"
    );
    let assessment = &report["entity_associations"][0]["facts"][0]["semantic_assessment"];
    assert_eq!(assessment["verdict"], "fully_supported");
    let qualification = &assessment["qualifications"][0];
    assert_eq!(qualification["kind"], "exception");
    let start = qualification["evidence"]["span"]["start"].as_u64().unwrap() as usize;
    let end = qualification["evidence"]["span"]["end"].as_u64().unwrap() as usize;
    assert_eq!(&source[start..end], "unless humidity exceeds 60 percent");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn later_windows_review_against_absolute_original_entity_spans() {
    use aiagents::workflows::chunked_transform::{chunks, evidence_segments};
    let declaration = "Reservat-夜 is a temporary exhibition in the western gallery.";
    let rule = "The temporary exhibition opens only when the gallery guide is present.";
    let padding = "This exhibit caption provides background for a different part of the archive.\n"
        .repeat(115);
    let source = format!("{padding}\n# Gallery policy\n{declaration}\n{rule}\n");
    let windows = chunks(&source, 8_000);
    assert_eq!(windows.len(), 2);
    let segments = evidence_segments(&windows[1].text);
    let locator = |text: &str| {
        segments
            .iter()
            .find(|segment| segment.text.trim() == text)
            .unwrap()
            .id
            .clone()
    };
    let declaration_id = locator(declaration);
    let rule_id = locator(rule);
    let (dir, _, output) =
        run_fixture_with_analysis_mode("later-window", &source, 6, true, move |call, request| {
            match call {
                1 => json!({"facts":[
                    {"statement":declaration,"segment_id":declaration_id,
                        "declaration":{"name":"Reservat-夜","category":"exhibition"}},
                    {"statement":rule,"segment_id":rule_id,
                        "owners":[{"name":"Reservat-夜","segment_id":declaration_id}]}
                ]})
                .to_string(),
                4 => entity_review(declaration, "definition"),
                5 => {
                    assert!(request.contains("Gallery policy"));
                    assert!(request.contains(declaration));
                    entity_review(rule, "current_rule")
                }
                _ => json!({"facts":[]}).to_string(),
            }
        });
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let id = source.find("Reservat-夜").unwrap();
    let state = read_json(&dir.join("source_messages.v10.checkpoint.json"));
    let facts = held_group(&state, &json!({"entity":[id]}));
    assert_eq!(facts[1]["review"], "supported");
    assert_eq!(
        facts[1]["scope_review"]["original_span"]["start_byte"],
        source.find(rule).unwrap()
    );
    assert_eq!(facts[1]["source_chunk"], 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn jointly_applicable_rule_has_one_fact_and_all_reviewed_target_ids() {
    let east = "Kammer-É, also called Vault-É, is the eastern conservation cabinet.";
    let west = "Kammer-é, also called Vault-é, is the western conservation cabinet.";
    let rule = "Both cabinets must stay closed until their humidity alarms stop.";
    let source = format!("# Conservation cabinets\n{east}\n{west}\n{rule}\n");
    let (dir, _, output) = run_fixture("joint-rule", &source, 5, move |call, request| {
        match call {
        0 => json!({"facts":[
            {"statement":east,"segment_id":"S2",
                "declaration":{"name":"Kammer-É","category":"conservation cabinet","aliases":["Vault-É"]}},
            {"statement":west,"segment_id":"S3",
                "declaration":{"name":"Kammer-é","category":"conservation cabinet","aliases":["Vault-é"]}},
            {"statement":rule,"segment_id":"S4","owners":[
                {"name":"Kammer-é","segment_id":"S3"},{"name":"Kammer-É","segment_id":"S2"}
            ]}
        ]})
        .to_string(),
        1 => json!({"facts":[]}).to_string(),
        2 => entity_review(east, "definition"),
        3 => {
            assert!(request.contains(east));
            assert!(request.contains(west));
            json!({"role":"current_rule","supports_all_entities":true,"evidence_quote":rule,
                "semantics":{"verdict":"fully_supported","qualification_completeness":"verified_explicit",
                    "qualifications":[{"kind":"condition","fragment":0,"quote":"until their humidity alarms stop",
                        "interpretation":"Closure is required while an alarm persists"}],"evidence":[]}
            }).to_string()
        }
        _ => entity_review(west, "definition"),
    }
    });
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let first = source.find("Kammer-É").unwrap();
    let second = source.find("Kammer-é").unwrap();
    let ir = read_json(&dir.join("audit.json.semantic-ir.json"));
    let nodes = ir["graph"]["nodes"].as_array().unwrap();
    let edges = ir["graph"]["edges"].as_array().unwrap();
    let claim = nodes
        .iter()
        .find(|node| node["kind"] == "assertion" && node["statement"] == rule)
        .unwrap();
    for (offset, alias) in [(first, "Vault-É"), (second, "Vault-é")] {
        assert!(
            nodes
                .iter()
                .any(|node| node["id"] == json!(format!("declaration:{offset}"))
                    && node["alternatives"][0]["aliases"][0]["name"] == alias)
        );
        assert!(edges.iter().any(|edge| edge["from"] == claim["id"]
            && edge["kind"] == "applicability"
            && edge["verified"] == true
            && edge["to"] == json!(format!("entity:{offset}"))));
    }
    let output = dir.join("source_messages-json");
    let facts = read_json(&output.join("facts.json"));
    let joint = &facts[format!("entities/{first}-{second}.md")];
    assert_eq!(joint.as_array().unwrap().len(), 1);
    assert_eq!(joint[0]["statement"], rule);
    assert_eq!(joint[0]["review"], "supported");
    let manifest = read_json(&output.join("manifest.json"));
    assert_eq!(manifest["schema_version"], 3);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn document_wide_review_resolves_a_forward_alias_and_withholds_ambiguous_homonyms() {
    use aiagents::workflows::chunked_transform::{chunks, evidence_segments};

    let rule = "The northern dye bath Lueur-β must cool before draining, unless the alarm sounds.";
    let ambiguous = "Silk must cool before draining.";
    let north = "Silk, also called Lueur-β, is the dye bath in the northern workshop.";
    let south = "Silk is the dye bath in the southern workshop.";
    let padding =
        "An archive caption describes the history of a separate embroidery workshop.\n".repeat(115);
    let source = format!(
        "# Care instructions\n{rule}\n{ambiguous}\n\n{padding}\n# North\n{north}\n# South\n{south}\n"
    );
    let windows = chunks(&source, 8_000);
    assert_eq!(windows.len(), 2);
    assert!(!windows[0].text.contains(north));
    assert!(!windows[1].text.contains(rule));
    let locator = |window: usize, text: &str| {
        evidence_segments(&windows[window].text)
            .into_iter()
            .find(|segment| segment.text.trim() == text)
            .unwrap()
            .id
    };
    let rule_segment = locator(0, rule);
    let ambiguous_segment = locator(0, ambiguous);
    let north_segment = locator(1, north);
    let south_segment = locator(1, south);
    let north_id = source.find(north).unwrap();
    let south_id = source.find(south).unwrap();
    let (dir, mut command, output) =
        run_fixture_with_analysis_mode("document-wide", &source, 8, true, move |call, context| {
            match call {
                0 => json!({"facts":[
                    {"statement":rule,"segment_id":rule_segment,"scope":"entity",
                        "owner_mentions":["Lueur-β"],
                        "references":[{"name":"Lueur-β","relation":"applies_to"}]},
                    {"statement":ambiguous,"segment_id":ambiguous_segment,"owner_mentions":["Silk"],
                    "references":[{"name":"Silk","relation":"applies_to"}]}
                ]})
                .to_string(),
                1 => json!({"facts":[
                    {"statement":north,"segment_id":north_segment,
                        "declaration":{"name":"Silk","category":"dye bath","aliases":["Lueur-β"]}},
                    {"statement":south,"segment_id":south_segment,
                        "declaration":{"name":"Silk","category":"dye bath"}}
                ]})
                .to_string(),
                2 | 3 => json!({"facts":[]}).to_string(),
                4 => {
                    assert!(context.contains(rule));
                    assert!(context.contains(north));
                    assert!(!context.contains(south));
                    assert!(!context.contains("separate embroidery workshop"));
                    json!({"declarations":[north_id],"evidence_quote":rule}).to_string()
                }
                5 => entity_review(rule, "current_rule"),
                6 => entity_review(north, "definition"),
                _ => entity_review(south, "definition"),
            }
        });
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let checkpoint = dir.join("source_messages.v10.checkpoint.json");
    let state = read_json(&checkpoint);
    let group = held_group(&state, &json!({"entity":[north_id]}));
    assert_eq!(group[0]["statement"], rule);
    assert_eq!(group[0]["review"], "supported");
    assert_eq!(
        group[0]["scope_review"]["original_span"]["start_byte"],
        source.find(rule).unwrap()
    );
    assert_eq!(
        state["applicability_reviews"][0]["support"]["declarations"],
        json!([north_id])
    );
    assert_eq!(state["applicability_reviews"][1]["support"], Value::Null);
    assert_eq!(
        state["applicability_reviews"][1]["request"]["mentions"][0]["declarations"],
        json!([north_id, south_id])
    );
    let registry = read_json(&dir.join("audit.json.entity-registry.json"));
    assert_eq!(
        registry["reference_hypotheses"][1]["retrieved_declarations"],
        json!([north_id, south_id])
    );
    assert_eq!(
        registry["reference_hypotheses"][0]["target_entity"],
        Value::Null
    );
    assert_eq!(
        registry["unresolved_associations"][0]["reason"],
        "unresolved_document_applicability"
    );

    let bytes = fs::read(&checkpoint).unwrap();
    let replay = command
        .env("AIFIX_ANALYSIS_ONLY", "0")
        .env("AIFIX_IDENTITY_REPLAY", "1")
        .env("AIFIX_OFFLINE_REPLAY", "1")
        .output()
        .unwrap();
    assert!(
        replay.status.success(),
        "{}",
        String::from_utf8_lossy(&replay.stdout)
    );
    assert_eq!(fs::read(&checkpoint).unwrap(), bytes);
    assert_eq!(fs::read_to_string(dir.join("source.md")).unwrap(), source);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn later_owner_mention_retrieves_an_earlier_classified_table_occurrence() {
    use aiagents::workflows::chunked_transform::{chunks, evidence_segments};

    let table = "| Location | Holding |\n| --- | --- |\n| West shelf | Élan-β |\n";
    let rule = "Keep the west-shelf holding Élan-β covered during the cleaning cycle.";
    let different_case = "Keep the separate holding élan-β covered during cleaning.";
    let padding =
        "A catalog note lists acquisitions of an unrelated collection in another building.\n"
            .repeat(110);
    let source =
        format!("# Holdings\n{table}\n{padding}\n# Housekeeping\n{rule}\n{different_case}\n");
    let windows = chunks(&source, 8_000);
    assert_eq!(windows.len(), 2);
    assert!(!windows[1].text.contains(table));
    let segments = evidence_segments(&windows[1].text);
    let locator = |text: &str| {
        segments
            .iter()
            .find(|segment| segment.text.trim() == text)
            .unwrap()
            .id
            .clone()
    };
    let rule_segment = locator(rule);
    let other_segment = locator(different_case);
    let table_start = source.find(table).unwrap();
    let row_start = source.find("| West shelf").unwrap();
    let expected = source.find("Élan-β").unwrap();

    let (dir, _, output) = run_fixture_with_flags(
        "earlier-classified-table",
        &source,
        8,
        true,
        &[("AIFIX_LLM_TABLE_ROLES", "1")],
        move |call, context| match call {
            1 => json!({"facts":[
                {"statement":rule,"segment_id":rule_segment,"scope":"entity"},
                {"statement":different_case,"segment_id":other_segment,"scope":"entity"}
            ]})
            .to_string(),
            4 | 5 => {
                assert!(context.contains("Interpret the supplied table"));
                json!({
                    "table_start":table_start, "role":"entity_declarations",
                    "row_structure":"independent", "entity_kind":"archival holding",
                    "functions":["declaration"], "columns":[], "identifier_column":1,
                    "evidence_row":row_start, "evidence_column":1, "evidence_text":"Élan-β"
                })
                .to_string()
            }
            6 => {
                assert!(context.contains("| West shelf | Élan-β |"));
                assert!(context.contains(rule));
                assert!(!context.contains("catalog note"));
                json!({"declarations":[expected], "evidence_quote":rule}).to_string()
            }
            7 => entity_review(rule, "current_rule"),
            _ => json!({"facts":[]}).to_string(),
        },
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let state = read_json(&dir.join("source_messages.v10.checkpoint.json"));
    let group = held_group(&state, &json!({"entity":[expected]}));
    assert_eq!(group[0]["statement"], rule);
    assert_eq!(group[0]["source_chunk"], 1);
    assert_eq!(group[0]["review"], "supported");
    assert_eq!(state["applicability_reviews"].as_array().unwrap().len(), 1);
    let registry = read_json(&dir.join("audit.json.entity-registry.json"));
    assert_eq!(
        registry["registry"]["declarations"][expected.to_string()][0]["origin"],
        "classified_table"
    );
    assert_eq!(
        registry["unresolved_associations"][0]["reason"],
        "unbound_entity_applicability"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn relationship_review_is_checkpointed_and_replayed_with_original_evidence() {
    let source_declaration = "Café is the conservation studio.";
    let rule = "Café uses the cold cabinet unless the alarm sounds.";
    let target_declaration = "Élan is the conservation studio's cold cabinet.";
    let source = format!("# Care\n{source_declaration}\n{rule}\n{target_declaration}\n");
    let from = source.find(source_declaration).unwrap();
    let to = source.find(target_declaration).unwrap();
    let rule_start = source.find(rule).unwrap();
    let (dir, mut command, output) = run_fixture_with_analysis_mode(
        "reviewed-relationship",
        &source,
        6,
        true,
        move |call, request| {
            match call {
            0 => json!({"facts":[
                {"statement":source_declaration,"segment_id":"S2","declaration":{"name":"Café","category":"studio"}},
                {"statement":rule,"segment_id":"S3","owners":[{"name":"Café","segment_id":"S2"}],
                 "references":[{"name":"cold cabinet","target_name":"Élan","relation":"uses if no alarm"}]},
                {"statement":target_declaration,"segment_id":"S4","declaration":{"name":"Élan","category":"cabinet"}}
            ]}).to_string(),
            1 => json!({"facts":[]}).to_string(),
            2 => {
                assert!(request.contains("Independently decide if the operative source establishes"));
                assert!(request.contains(source_declaration));
                assert!(request.contains(target_declaration));
                assert!(request.contains(rule));
                json!({"status":"supported","source":from,"target":to,"relation":"uses unless the alarm sounds","evidence":[
                    {"fragment":0,"quote":rule,"role":"operative"},
                    {"fragment":0,"quote":"unless the alarm sounds","role":"exception"}
                ],"qualifications":[{"fragment":0,"quote":"unless the alarm sounds","kind":"exception","interpretation":"An alarm suspends cabinet use"}]}).to_string()
            }
            3 => entity_review(source_declaration, "definition"),
            4 => entity_review(rule, "current_rule"),
            _ => entity_review(target_declaration, "definition"),
        }
        },
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let checkpoint = dir.join("source_messages.v10.checkpoint.json");
    let bytes = fs::read(&checkpoint).unwrap();
    let audit = dir.join("audit.json.entity-registry.json");
    let report = read_json(&audit);
    let ir_path = dir.join("audit.json.semantic-ir.json");
    let ir_bytes = fs::read(&ir_path).unwrap();
    let ir = read_json(&ir_path);
    assert_eq!(ir["schema_version"], 1);
    let nodes = ir["graph"]["nodes"].as_array().unwrap();
    let edges = ir["graph"]["edges"].as_array().unwrap();
    let relationship = nodes
        .iter()
        .find(|node| node["kind"] == "relationship")
        .unwrap();
    assert_eq!(relationship["status"], "supported");
    let edge_to = |kind: &str| {
        &edges
            .iter()
            .find(|edge| edge["from"] == relationship["id"] && edge["kind"] == kind)
            .unwrap()["to"]
    };
    assert_eq!(
        edge_to("relationship_source"),
        &json!(format!("entity:{from}"))
    );
    assert_eq!(
        edge_to("relationship_target"),
        &json!(format!("entity:{to}"))
    );
    let qualification_id = edge_to("qualification");
    let qualifier = nodes
        .iter()
        .find(|node| &node["id"] == qualification_id)
        .unwrap();
    assert_eq!(qualifier["qualification_kind"], "exception");
    let proofs: Vec<_> = edges
        .iter()
        .filter(|edge| edge["from"] == relationship["id"] && edge["kind"] == "evidence")
        .map(|edge| nodes.iter().find(|node| node["id"] == edge["to"]).unwrap())
        .collect();
    for passage in [rule, source_declaration, target_declaration] {
        assert!(
            proofs
                .iter()
                .any(|proof| proof["quote"].as_str().unwrap().trim() == passage),
            "{passage}"
        );
    }
    assert!(proofs.iter().all(|proof| {
        let span = &proof["span"];
        let start = span["start"].as_u64().unwrap() as usize;
        let end = span["end"].as_u64().unwrap() as usize;
        source.get(start..end) == proof["quote"].as_str()
    }));
    assert!(!dir.join("source_messages-json").exists());
    let review = &report["relationship_reviews"][0];
    assert_eq!(review["result"]["status"], "supported");
    assert_eq!(review["result"]["source_entity"], from);
    assert_eq!(review["result"]["target_entity"], to);
    assert_eq!(review["result"]["evidence"][0]["span"]["start"], rule_start);
    assert_eq!(
        review["result"]["evidence"][1]["quote"],
        "unless the alarm sounds"
    );
    assert_eq!(report["registry"]["entities"].as_object().unwrap().len(), 2);

    let replay = command
        .env("AIFIX_ANALYSIS_ONLY", "0")
        .env("AIFIX_IDENTITY_REPLAY", "1")
        .env("AIFIX_OFFLINE_REPLAY", "1")
        .output()
        .unwrap();
    assert!(
        replay.status.success(),
        "{}",
        String::from_utf8_lossy(&replay.stdout)
    );
    assert_eq!(fs::read(&ir_path).unwrap(), ir_bytes);
    assert_eq!(fs::read(&checkpoint).unwrap(), bytes);
    assert_eq!(fs::read_to_string(dir.join("source.md")).unwrap(), source);
    assert_eq!(
        read_json(&audit)["relationship_reviews"],
        report["relationship_reviews"]
    );

    let mut tampered_fact: Value = serde_json::from_slice(&bytes).unwrap();
    tampered_fact["assertion_groups"][0]["facts"][0]["semantic_assessment"]["evidence"][0]["quote"] =
        json!("fabricated fact evidence");
    let tampered_fact = serde_json::to_vec(&tampered_fact).unwrap();
    fs::write(&checkpoint, &tampered_fact).unwrap();
    let refused = command.output().unwrap();
    assert!(!refused.status.success());
    let output = format!(
        "{}\n{}",
        String::from_utf8_lossy(&refused.stdout),
        String::from_utf8_lossy(&refused.stderr)
    );
    assert!(output.contains("invalid semantic evidence"), "{output}");
    assert_eq!(fs::read(&checkpoint).unwrap(), tampered_fact);

    let mut tampered: Value = serde_json::from_slice(&bytes).unwrap();
    tampered["relationship_reviews"][0]["result"]["evidence"][0]["quote"] = json!("fabricated");
    let tampered = serde_json::to_vec(&tampered).unwrap();
    fs::write(&checkpoint, &tampered).unwrap();
    let refused = command.output().unwrap();
    assert!(!refused.status.success());
    assert_eq!(fs::read(&checkpoint).unwrap(), tampered);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cooling_equipment_ir_retains_competing_targets_and_non_operating_source_roles() {
    use aiagents::workflows::chunked_transform::evidence_segments;

    let source = include_str!("fixtures/cooling-rack.md");
    let rack = "Rack-A, also called Chiller, is a cooling assembly.";
    let capacity = "Rack-A has a tank capacity of 12 L.";
    let false_capacity = "Rack-A has a tank capacity of 30 L.";
    let rule = "Rack-A shall not open the drain until the sensor cools.";
    let uses = "Rack-A uses Valve.";
    let bypass = "An unnamed bypass remains available.";
    let intake = "Valve is the intake component.";
    let discharge = "Valve is the discharge component.";
    let example = "Figure 1 depicts Rack-A being operated remotely.";
    let license = "Rack-A documents are distributed under a permissive license.";
    let history = "In the prior revision, Rack-A accepted remote resets.";
    let pressure = "Rack-A reports the pressure only while the sensor is connected.";
    let conflicting_limits = "Rack-A operates at 2 bar. Rack-A operates at 4 bar.";
    let lower_limit = "Rack-A operates at 2 bar.";
    let upper_limit = "Rack-A operates at 4 bar.";
    let position = |passage| source.find(passage).unwrap();
    let segment = |text| {
        evidence_segments(source)
            .into_iter()
            .find(|candidate| candidate.text.trim() == text)
            .unwrap()
            .id
    };
    let rack_id = position(rack);
    let intake_id = position(intake);
    let discharge_id = position(discharge);
    let rack_segment = segment(rack);
    let owner = |statement, evidence| {
        json!({"statement":statement,"segment_id":segment(evidence),
        "owners":[{"name":"Rack-A","segment_id":rack_segment}]})
    };
    let staged = json!({"facts":[
        {"statement":rack,"segment_id":rack_segment,
            "declaration":{"name":"Rack-A","category":"assembly","aliases":["Chiller"]}},
        owner(capacity, capacity),
        owner(false_capacity, capacity),
        owner(rule, rule),
        owner(pressure, pressure),
        owner(lower_limit, conflicting_limits),
        owner(upper_limit, conflicting_limits),
        {"statement":uses,"segment_id":segment(uses),"owners":[{"name":"Rack-A","segment_id":rack_segment}],
            "references":[{"name":"Valve","relation":"uses component"}]},
        {"statement":bypass,"segment_id":segment(bypass),"scope":"entity"},
        {"statement":intake,"segment_id":segment(intake),"declaration":{"name":"Valve","category":"component"}},
        {"statement":discharge,"segment_id":segment(discharge),"declaration":{"name":"Valve","category":"component"}},
        owner(example, example),
        owner(license, license),
        owner(history, history)
    ]});
    let (dir, _, output) = run_fixture_with_analysis_mode(
        "cooling-rack-ir",
        source,
        15,
        true,
        move |call, request| {
            if call == 0 {
                return staged.to_string();
            }
            if call == 1 {
                return json!({"facts":[]}).to_string();
            }
            let fact = request
                .split_once("=== FACT ===\n")
                .unwrap_or_else(|| panic!("Unexpected request {call}: {request}"))
                .1
                .split_once("\n\n=== CITED SEGMENT ===")
                .unwrap()
                .0
                .trim();
            match fact {
            fact if fact == rule => json!({
                "role":"current_rule","supports_all_entities":true,"evidence_quote":rule,
                "semantics":{"verdict":"fully_supported","qualification_completeness":"verified_explicit",
                    "qualifications":[
                        {"kind":"negation","fragment":0,"quote":"shall not open","interpretation":"Opening the drain is prohibited"},
                        {"kind":"condition","fragment":0,"quote":"until the sensor cools","interpretation":"Cooling ends the prohibition"}
                    ],"evidence":[]}
            }).to_string(),
            fact if fact == false_capacity => json!({
                "role":"definition","supports_all_entities":true,"evidence_quote":capacity,
                "semantics":{"verdict":"contradicted","qualification_completeness":"verified_absence","qualifications":[],
                    "evidence":[{"fragment":0,"quote":capacity,"role":"definition"}]}
            }).to_string(),
            fact if fact == uses => "UNSUPPORTED".into(),
            fact if fact == example => entity_review(example, "illustrative"),
            fact if fact == license => entity_review(license, "legal"),
            fact if fact == history => json!({
                "role":"historical", "supports_target":true,
                "semantics":{"verdict":"fully_supported","qualifications":"none"}
            }).to_string(),
            fact if fact == lower_limit || fact == upper_limit => json!({
                "role":"current_rule", "supports_target":true,
                "semantics":{"verdict":"ambiguous","qualifications":null,
                    "evidence":[{"fragment":0,"role":"operative","quote":conflicting_limits}]}
            }).to_string(),
            fact if fact == pressure => json!({
                "role":"current_rule", "supports_target":true,
                "semantics":{"verdict":"fully_supported","qualifications":[]}
            }).to_string(),
            fact if fact == capacity => format!("[{}]", entity_review(capacity, "definition")),
            fact => entity_review(fact, "definition"),
        }
        },
    );
    let log = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{log}");
    let file = dir.join("audit.json.semantic-ir.json");
    let ir = read_json(&file);
    let nodes = ir["graph"]["nodes"].as_array().unwrap();
    let edges = ir["graph"]["edges"].as_array().unwrap();
    let assertion = |statement| {
        nodes
            .iter()
            .find(|node| node["kind"] == "assertion" && node["statement"] == statement)
            .unwrap()
    };
    assert_eq!(assertion(capacity)["status"], "supported");
    assert_eq!(assertion(false_capacity)["status"], "contradicted");
    assert_eq!(
        assertion(rule)["qualification_completeness"],
        "verified_explicit"
    );
    assert_eq!(assertion(rule)["status"], "supported");
    for statement in [lower_limit, upper_limit] {
        let conflict = assertion(statement);
        assert_eq!(conflict["status"], "unresolved");
        assert_eq!(conflict["assessed_verdict"], "ambiguous");
        assert!(edges.iter().any(|edge| {
            edge["from"] == conflict["id"]
                && edge["kind"] == "evidence"
                && nodes
                    .iter()
                    .any(|node| node["id"] == edge["to"] && node["quote"] == conflicting_limits)
        }));
    }
    assert_eq!(assertion(pressure)["status"], "partially_supported");
    assert_eq!(assertion(pressure)["assessed_verdict"], "fully_supported");
    assert_eq!(
        assertion(pressure)["qualification_completeness"],
        "unresolved"
    );
    for (statement, role) in [
        (example, "illustrative"),
        (license, "legal"),
        (history, "historical"),
    ] {
        assert_eq!(assertion(statement)["content_role"], role);
        assert_eq!(assertion(statement)["status"], "unresolved");
        assert_eq!(assertion(statement)["assessed_verdict"], "fully_supported");
        assert_eq!(assertion(statement)["reviewed_scope"], "entity");
        assert!(
            !edges
                .iter()
                .any(|edge| edge["from"] == assertion(statement)["id"] && edge["verified"] == true)
        );
    }
    assert!(nodes.iter().any(|node| node["kind"] == "staged_assertion"
        && node["statement"] == bypass
        && node["status"] == "unresolved"));
    assert!(
        nodes
            .iter()
            .any(|node| node["kind"] == "evidence" && node["quote"] == "8 mm")
    );
    let find = |id| {
        nodes
            .iter()
            .find(|node| node["id"] == json!(format!("declaration:{id}")))
            .unwrap()
    };
    assert_eq!(
        find(rack_id)["alternatives"][0]["aliases"][0]["name"],
        "Chiller"
    );
    assert_eq!(find(intake_id)["alternatives"][0]["name"], "Valve");
    assert_eq!(find(discharge_id)["alternatives"][0]["name"], "Valve");
    let relationship = nodes
        .iter()
        .find(|node| node["kind"] == "relationship")
        .unwrap();
    assert_eq!(relationship["status"], "ineligible");
    let outgoing: Vec<_> = edges
        .iter()
        .filter(|edge| edge["from"] == relationship["id"])
        .collect();
    for target in [intake_id, discharge_id] {
        assert!(
            outgoing
                .iter()
                .any(|edge| edge["kind"] == "target_candidate"
                    && edge["to"] == json!(format!("declaration:{target}")))
        );
    }
    assert!(
        !outgoing
            .iter()
            .any(|edge| edge["kind"] == "relationship_target")
    );
    let check = read_json(&dir.join("source_messages.v10.checkpoint.json"));
    let facts = held_group(&check, &json!({"entity":[rack_id]}));
    let fact = facts
        .as_array()
        .unwrap()
        .iter()
        .find(|fact| fact["statement"] == capacity)
        .unwrap();
    assert!(
        fact["review_responses"][0]
            .as_str()
            .unwrap()
            .starts_with('[')
    );
    assert!(!dir.join("source_messages-json").exists());
    if let Some(destination) = std::env::var_os("AIFIX_IR_FIXTURE_ARTIFACT") {
        fs::copy(&file, destination).unwrap();
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn projects_a_model_supported_discriminator_and_replays_without_a_server() {
    const DEFINITION: &str = "The sampler request has wire discriminator READ_8.";
    let source = format!("# Sampler protocol\n{DEFINITION}\n");
    let offset = source.find("sampler request").unwrap();
    let (dir, mut command, output) = run_fixture_with_flags(
        "message-discriminator",
        &source,
        5,
        true,
        &[("AIFIX_MESSAGE_IDENTIFIER_LIMIT", "1")],
        |call, request| match call {
            0 => json!({"facts":[{"statement":DEFINITION,"segment_id":"S2",
                "declaration":{"name":"sampler request","category":"request message"}}]})
            .to_string(),
            1 => json!({"facts":[]}).to_string(),
            2 => entity_review(DEFINITION, "definition"),
            3 => {
                let (_, after) = request.split_once("evidence:").unwrap();
                let (coordinates, _) = after.split_once('"').unwrap();
                assert!(request.contains("structural_headings_by_excerpt"));
                assert!(request.contains("# Sampler protocol"));
                json!({"encoding":"text","token":"READ_8","evidence":format!("evidence:{coordinates}")}).to_string()
            }
            4 => {
                assert!(request.contains("PROPOSED DISCRIMINATOR"));
                assert!(request.contains("READ_8"));
                json!({"source_role":"current_definition","literal_role":"message_discriminator"})
                    .to_string()
            }
            _ => unreachable!(),
        },
    );
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let id = format!("entity:{offset}");
    let ir_path = dir.join("audit.json.semantic-ir.json");
    let checkpoint = dir.join("source_messages.v10.checkpoint.json");
    let checkpoint_bytes = fs::read(&checkpoint).unwrap();
    let ir_bytes = fs::read(&ir_path).unwrap();
    let ir = read_json(&ir_path);
    assert_eq!(ir["schema_version"], 3);
    assert_eq!(
        ir["message_index"][&id]["wire_discriminator"]["value"]["value"],
        "READ_8"
    );
    let prepared = aiagents::workflows::chunked_transform::projected_message_task(
        std::str::from_utf8(&ir_bytes).unwrap(),
        &source,
        "discriminator",
        std::slice::from_ref(&id),
        false,
    )
    .unwrap();
    assert!(prepared.contains(DEFINITION));
    let restricted = aiagents::workflows::chunked_transform::projected_message_task_with_policy(
        std::str::from_utf8(&ir_bytes).unwrap(),
        &source,
        "discriminator",
        std::slice::from_ref(&id),
        false,
        false,
    )
    .unwrap_err();
    assert!(restricted.contains("explicit model-supported policy required"));
    let replay = command
        .env("AIFIX_IDENTITY_REPLAY", "1")
        .env("AIFIX_OFFLINE_REPLAY", "1")
        .env_remove("AIFIX_ANALYSIS_ONLY")
        .env_remove("AIFIX_MESSAGE_IDENTIFIER_LIMIT")
        .env("AIFIX_COVERAGE_AUDIT_JSON", "replay.json")
        .output()
        .unwrap();
    assert!(
        replay.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&replay.stdout),
        String::from_utf8_lossy(&replay.stderr)
    );
    assert_eq!(fs::read(&checkpoint).unwrap(), checkpoint_bytes);
    assert_eq!(
        fs::read(dir.join("replay.json.semantic-ir.json")).unwrap(),
        ir_bytes
    );

    let mut incompatible: Value = serde_json::from_slice(&checkpoint_bytes).unwrap();
    incompatible["version"] = json!(35);
    let incompatible_bytes = serde_json::to_vec(&incompatible).unwrap();
    fs::write(&checkpoint, &incompatible_bytes).unwrap();
    let refused = command.output().unwrap();
    assert!(!refused.status.success());
    let output = format!(
        "{}\n{}",
        String::from_utf8_lossy(&refused.stdout),
        String::from_utf8_lossy(&refused.stderr)
    );
    assert!(output.contains("has schema 35; expected 36"), "{output}");
    assert_eq!(fs::read(&checkpoint).unwrap(), incompatible_bytes);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn catalogue_selector_can_be_acquired_without_shared_framing() {
    exercise_catalogue_precedence(true);
}

#[test]
fn document_catalogue_limit_zero_from_environment_disables_discovery() {
    exercise_catalogue_precedence(false);
}

fn exercise_catalogue_precedence(cli_limit: bool) {
    const SOURCE: &str = concat!(
        "# Instrument control catalogue\n\n",
        "| Message identifier | Purpose |\n",
        "| --- | --- |\n",
        "| GET-V2 | Request a reading from the sensor. |\n",
        "| get-v2 | Request calibration metadata. |\n",
    );
    let (dir, _, output) = run_fixture_with_options(
        &format!("catalogue-selector-without-framing-{cli_limit}"),
        SOURCE,
        if cli_limit { 6 } else { 2 },
        false,
        &[("AIFIX_MESSAGE_DISCOVERY_TABLE_LIMIT", "0")],
        if cli_limit {
            &["--message-calls", "1", "--catalogue-tables", "1"]
        } else {
            &["--message-calls", "1"]
        },
        |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("Classify the purpose of this exact table")
                || prompt.contains("Verify the proposed current message catalogue")
            {
                r#"{"role":"catalogue","identifier_column":0}"#.into()
            } else if prompt.contains("Independently classify each candidate in this admitted") {
                r#"{"role":"row_declarations","rows":[{"row":2,"name":"GET-V2"},{"row":3,"name":"get-v2"}]}"#.into()
            } else if prompt.contains("identify which one column defines the unconditional on-wire")
            {
                r#"{"column":0,"encoding":"text"}"#.into()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let manifest = read_json(&dir.join("generated/manifest.json"));
    assert_eq!(
        manifest["counts"]["typed_wire_discriminators"],
        2 * usize::from(cli_limit)
    );
    let json_root = dir.join("source_messages-json-ir");
    let index = read_json(&json_root.join("manifest.json"));
    assert_eq!(
        index["messages"].as_object().unwrap().len(),
        2 * usize::from(cli_limit)
    );
    assert_eq!(
        manifest["counts"]["complete_directional_payload_contracts"],
        0
    );
    assert_eq!(manifest["counts"]["generated_artifacts"], 0);
    assert_eq!(
        manifest["completion"]["unavailable_stages"]["wire:document"],
        "prerequisite_missing:document_framing"
    );
    if cli_limit {
        let ir = read_json(&dir.join("audit.json.semantic-ir.json"));
        let ids = index["messages"].as_object().unwrap();
        let mut names = Vec::new();
        for (id, path) in ids {
            let spec = read_json(&json_root.join(path.as_str().unwrap()));
            assert_eq!(spec["projection"], ir["message_index"][id]);
            let declaration = spec["graph"]["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|node| node["kind"] == "declaration")
                .unwrap();
            let name = declaration["alternatives"][0]["name"].as_str().unwrap();
            let encoded_id: String = id.bytes().map(|byte| format!("{byte:02x}")).collect();
            assert_eq!(
                Path::new(path.as_str().unwrap()).file_name().unwrap(),
                format!("{name}_{encoded_id}.json").as_str()
            );
            let output = dir.join(format!("selection-{encoded_id}"));
            let selected = Command::new(env!("CARGO_BIN_EXE_aifix_message_context"))
                .args(["--generate-from-json"])
                .arg(json_root.join("manifest.json"))
                .args(["--message", name, "--output"])
                .arg(&output)
                .output()
                .unwrap();
            assert!(selected.status.success(), "{selected:?}");
            let selection = read_json(&output.join("manifest.json"));
            let selected_ids = selection["messages"].as_object().unwrap();
            assert_eq!(selected_ids.len(), 1);
            assert!(selected_ids.contains_key(id));
            names.push(name.to_owned());
        }
        names.sort();
        assert_eq!(names, ["GET-V2", "get-v2"]);
        assert_ne!(ids.values().next(), ids.values().next_back());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_open_indexed_payload_is_completed_without_shared_framing() {
    const DEFINITION: &str = "Sample is a current reading report with a minimum of 1 parameters: the base integer reading appears first, followed by optional integer probe2= probe3= (...) values whose indexes start at 2 and have no upper limit.";
    let source = format!("{DEFINITION}\n");
    let segments = aiagents::workflows::chunked_transform::evidence_segments(&source);
    let segment = segments
        .iter()
        .find(|segment| segment.text.trim() == DEFINITION)
        .unwrap();
    let fact = json!({
        "statement": DEFINITION, "segment_id": segment.id,
        "declaration": {"name": "Sample", "category": "message"}
    });
    let (dir, _, output) = run_fixture_with_options(
        "indexed-payload-without-framing",
        &source,
        7,
        false,
        &[],
        &[],
        move |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions") {
                json!({"facts":[fact]}).to_string()
            } else if prompt.contains("Find relevant atomic assertions missing") {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("PROPOSED ENTITY DECLARATIONS") {
                entity_review(DEFINITION, "definition")
            } else if prompt.contains("Check this original occurrence itself") {
                "1".into()
            } else if prompt.contains("Extract only outgoing logical payload values") {
                r#"{"payload":"partial","fields":[]}"#.into()
            } else if prompt
                .contains("The supplied indexed_patterns maps each exact literal prefix")
            {
                json!({
                    "positions":[{"index":0,"value":{"kind":"logical_integer"},"unit":null,"evidence":[1]}],
                    "groups":[{"prefix":"probe","minimum_index":2,"value":{"kind":"logical_integer"},"unit":null,"evidence":[1]}],
                    "cardinality_evidence":[1]
                }).to_string()
            } else if prompt
                .contains("Independently verify all of the proposed indexed payload contract")
            {
                r#"{"entailed":true}"#.into()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let manifest = read_json(&dir.join("generated/manifest.json"));
    assert_eq!(
        manifest["counts"]["complete_directional_payload_contracts"],
        1
    );
    assert_eq!(manifest["counts"]["generated_artifacts"], 0);
    let ir = read_json(&dir.join("audit.json.semantic-ir.json"));
    let records = ir["message_semantics"].as_object().unwrap();
    assert!(records.values().any(|record| {
        let binding = &record["finding"]["fact"]["binding"];
        binding["kind"] == "indexed_key"
            && binding["prefix"] == "probe"
            && binding["domain"] == json!({"minimum":2,"maximum":null})
    }));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_owned_numeric_family_can_complete_without_an_indexed_proposal_call() {
    const SOURCE: &str = concat!(
        "# Commands\n\n",
        "<table><tr><th>Type</th><th>Description</th><th>Count</th><th>Fields</th></tr>",
        "<tr><td rowspan=\"2\">Sample</td><td>Report input and output readings.</td><td>2(minimum)</td>",
        "<td>float input frequency, MHzfloat output frequency, MHz(Optional)</td></tr>",
        "<tr><td colspan=\"2\">Each additional input is identified by an index, starting at index 2 (input2, input3, and so on.) ",
        "There is no maximum number of input channels. Each additional output is identified by an index, starting at index 2 (output2, output3, and so on.) ",
        "There is no maximum number of output channels. These extra readings are optional.</td>",
        "<td>input2=&lt;float input frequency&gt;input3=&lt;float input frequency&gt;(...)output2=output3=(...)</td></tr>",
        "</table>\n",
    );
    let (dir, _, output) = run_fixture_with_options(
        "indexed-numeric-continued-table",
        SOURCE,
        10,
        false,
        &[],
        &[],
        |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("Classify the candidate cell") {
                r#"{"role":"declaration"}"#.into()
            } else if prompt.contains("identifier_column")
                && prompt.contains("catalogue")
                && !prompt.contains("Interpret the supplied table")
            {
                r#"{"role":"catalogue","identifier_column":0}"#.into()
            } else if prompt.contains("defines the unconditional on-wire message selector") {
                r#"{"column":0,"encoding":"text"}"#.into()
            } else if prompt.contains("Check this original occurrence itself")
                || prompt.contains("Does the candidate source passage define the selected message")
            {
                "1".into()
            } else if prompt
                .contains("Independently verify all of the proposed indexed payload contract")
            {
                assert!(prompt.contains("no maximum number of input channels"));
                assert!(prompt.contains("no maximum number of output channels"));
                assert!(prompt.contains(r#""minimum_index":2,"prefix":"input""#));
                assert!(prompt.contains(r#""minimum_index":2,"prefix":"output""#));
                r#"{"entailed":true}"#.into()
            } else if prompt.contains("Extract only outgoing logical payload values") {
                r#"{"payload":"partial","fields":[]}"#.into()
            } else if [
                "Interpret the supplied table",
                "Compare a technical source excerpt",
                "Find one explicitly supported conditional behavioral rule",
                "Look only for when a numeric payload value requires immediate execution",
            ]
            .iter()
            .any(|part| prompt.contains(part))
            {
                "null".into()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let batch = read_json(&dir.join("generated/manifest.json"));
    let entity = format!("entity:{}", SOURCE.find("Sample").unwrap());
    assert_eq!(
        batch["completion"]["attempts"][format!("indexed_payload_review:{entity}")]["provider_calls"],
        1
    );
    assert_eq!(batch["counts"]["complete_directional_payload_contracts"], 1);
    assert_eq!(batch["counts"]["indexed_parameter_families"], 2);
    assert_eq!(batch["counts"]["unresolved_source_indexed_families"], 0);
    let ir = read_json(&dir.join("audit.json.semantic-ir.json"));
    for prefix in ["input", "output"] {
        let fact = &ir["message_semantics"]
            [format!("message_semantic:{entity}:indexed_layout:key:{prefix}")]["finding"]["fact"];
        assert_eq!(fact["binding"]["prefix"], prefix);
        assert_eq!(
            fact["binding"]["domain"],
            json!({"minimum":2,"maximum":null})
        );
        assert_eq!(fact["unit"], "MHz");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ordinary_payload_refinement_does_not_require_shared_framing() {
    exercise_incomplete_message_publication(false, false);
}

#[test]
fn explicit_document_analysis_does_not_publish_messages_or_rust() {
    exercise_incomplete_message_publication(true, false);
}

#[test]
fn no_codegen_still_publishes_the_json_master() {
    exercise_incomplete_message_publication(false, true);
}

fn exercise_incomplete_message_publication(analysis_only: bool, no_codegen: bool) {
    const DEFINITION: &str =
        "Measure is a current report whose sole outgoing payload value is an integer reading.";
    let source = format!("{DEFINITION}\n");
    let segments = aiagents::workflows::chunked_transform::evidence_segments(&source);
    let segment = segments
        .iter()
        .find(|segment| segment.text.trim() == DEFINITION)
        .unwrap();
    let fact = json!({
        "statement": DEFINITION, "segment_id": segment.id,
        "declaration": {"name": "Measure", "category": "message"}
    });
    let (dir, _, output) = run_fixture_with_options(
        &format!("ordinary-payload-without-framing-{analysis_only}-{no_codegen}"),
        &source,
        10,
        analysis_only,
        &[],
        if no_codegen { &["--no-codegen"] } else { &[] },
        move |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions") {
                json!({"facts":[fact]}).to_string()
            } else if prompt.contains("Find relevant atomic assertions missing") {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("PROPOSED ENTITY DECLARATIONS") {
                entity_review(DEFINITION, "definition")
            } else if prompt.contains("Check this original occurrence itself")
                || prompt
                    .contains("Does the cited specification support the proposed logical field")
            {
                "1".into()
            } else if prompt.contains("Reconcile the current outgoing payload") {
                r#"{"payload":"complete","fields":[{"id":"reading","at":"whole","type":"integer","values":[],"optional":false,"evidence":[1]}]}"#.into()
            } else if prompt.contains("Extract only outgoing logical payload values") {
                r#"{"payload":"partial","fields":[]}"#.into()
            } else if prompt.contains("Find one explicitly supported conditional behavioral rule")
                || prompt.contains(
                    "Look only for when a numeric payload value requires immediate execution",
                )
            {
                "null".into()
            } else if prompt.contains("Audit every non-null proposed fact")
                || prompt.contains("Check the complete logical payload")
            {
                r#"{"entailed":true}"#.into()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let publication = dir.join("source_messages-json-ir");
    assert!(dir.join("audit.json.semantic-ir.json").is_file());
    assert!(dir.join("source_messages.v10.checkpoint.json").is_file());
    if analysis_only || no_codegen {
        let report = read_json(&dir.join("audit.json.message-completion.json"));
        assert_eq!(
            report["message_outcomes"]["entity:0"]["locally_resolved"],
            true
        );
        assert_eq!(
            report["message_outcomes"]["entity:0"]["identity_status"],
            "resolved"
        );
        assert!(
            report["checkpointed_attempts_by_status"]["admitted"]
                .as_u64()
                .unwrap()
                > 0
        );
        assert_eq!(
            report["semantic_coverage"]["after"]["typed_payload_contracts"],
            1
        );
        assert_eq!(
            report["unavailable_stages"]["wire:document"],
            "prerequisite_missing:document_framing"
        );
    }
    if analysis_only {
        assert!(!publication.exists());
        assert!(!dir.join("source_messages-json-unverified").exists());
        assert!(!dir.join("generated").exists());
        fs::remove_dir_all(dir).unwrap();
        return;
    }
    let index = read_json(&publication.join("manifest.json"));
    let spec = read_json(&publication.join(index["messages"]["entity:0"].as_str().unwrap()));
    assert!(
        spec["graph"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|node| node["statement"] == DEFINITION && node["status"] == "supported")
    );
    if no_codegen {
        assert!(!dir.join("generated").exists());
        assert_eq!(
            read_json(&publication.join(index["source"].as_str().unwrap())),
            source
        );
        fs::remove_dir_all(dir).unwrap();
        return;
    }
    let manifest = read_json(&dir.join("generated/manifest.json"));
    assert_eq!(
        manifest["counts"]["complete_directional_payload_contracts"],
        1
    );
    assert_eq!(manifest["counts"]["generated_artifacts"], 0);
    assert_eq!(
        manifest["completion"]["unavailable_stages"]["wire:document"],
        "prerequisite_missing:document_framing"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn partial_field_progress_reopens_a_broad_payload_requirement() {
    const SOURCE: &str = "Measure is a current report whose outgoing payload contains two ordered integer readings, a current value and a reference value.";
    let mut refinements = 0;
    let (dir, _, output) = run_fixture_with_options(
        "retain-partial-field",
        SOURCE,
        15,
        false,
        &[],
        &[],
        move |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions") {
                json!({"facts":[{"statement": SOURCE, "segment_id": "S1",
                    "declaration":{"name":"Measure","category":"message"}}]})
                .to_string()
            } else if prompt.contains("Find relevant atomic assertions missing") {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("PROPOSED ENTITY DECLARATIONS") {
                entity_review(SOURCE, "definition")
            } else if prompt.contains("Check this original occurrence itself")
                || prompt
                    .contains("Does the cited specification support the proposed logical field")
            {
                "1".into()
            } else if prompt.contains("Reconcile the current outgoing payload") {
                refinements += 1;
                let mut fields = vec![json!({"id":"current","at":0,"type":"integer",
                    "optional":false,"evidence":[1]})];
                if refinements == 2 {
                    assert!(
                        prompt.contains("message_semantic:entity:0:current"),
                        "{prompt}"
                    );
                    fields.push(json!({"id":"reference","at":1,"type":"integer",
                        "optional":false,"evidence":[1]}));
                }
                json!({"payload":if refinements == 1 {"partial"} else {"complete"},"fields":fields})
                    .to_string()
            } else if prompt.contains("Extract only outgoing logical payload values") {
                r#"{"payload":"partial","fields":[]}"#.into()
            } else if prompt.contains("Find one explicitly supported conditional behavioral rule")
                || prompt.contains(
                    "Look only for when a numeric payload value requires immediate execution",
                )
            {
                "null".into()
            } else if prompt.contains("Check the complete logical payload") {
                json!({"entailed":refinements == 2}).to_string()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let batch = read_json(&dir.join("generated/manifest.json"));
    assert_eq!(batch["counts"]["complete_directional_payload_contracts"], 1);
    let publication = dir.join("source_messages-json-ir");
    let master = read_json(&publication.join("manifest.json"));
    let message = read_json(&publication.join(master["messages"]["entity:0"].as_str().unwrap()));
    assert_eq!(
        message["message_semantics"]["message_semantic:entity:0:payload_contract"]["finding"]["fact"]
            ["parameters"],
        json!([
            "message_semantic:entity:0:current",
            "message_semantic:entity:0:reference"
        ])
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn source_key_evidence_reopens_an_apparently_complete_positional_contract() {
    const SOURCE: &str = "Measure is a current report that carries an optional integer sample time using when=<integer>.";
    let (dir, _, output) = run_fixture_with_options(
        "repair-complete-named-layout",
        SOURCE,
        14,
        false,
        &[],
        &[],
        |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions") {
                json!({"facts":[{"statement": SOURCE, "segment_id": "S1",
                    "declaration":{"name":"Measure","category":"message"}}]})
                .to_string()
            } else if prompt.contains("Find relevant atomic assertions missing") {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("PROPOSED ENTITY DECLARATIONS") {
                entity_review(SOURCE, "definition")
            } else if prompt.contains("Check this original occurrence itself")
                || prompt
                    .contains("Does the cited specification support the proposed logical field")
            {
                "1".into()
            } else if prompt.contains("Extract only outgoing logical payload values") {
                let binding = if prompt.contains("Reconcile the current outgoing payload") {
                    assert!(prompt.contains("Exact key candidates for review"));
                    json!({"name":"when","separator":"="})
                } else {
                    json!(0)
                };
                json!({"payload":"complete","fields":[{"id":"sample_time","at":binding,
                    "type":"integer","optional":true,"evidence":[1]}]})
                .to_string()
            } else if prompt.contains("Find one explicitly supported conditional behavioral rule")
                || prompt.contains(
                    "Look only for when a numeric payload value requires immediate execution",
                )
            {
                "null".into()
            } else if prompt.contains("Check the complete logical payload") {
                r#"{"entailed":true}"#.into()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let batch = read_json(&dir.join("generated/manifest.json"));
    assert_eq!(batch["counts"]["complete_directional_payload_contracts"], 1);
    let publication = dir.join("source_messages-json-ir");
    let master = read_json(&publication.join("manifest.json"));
    let message = read_json(&publication.join(master["messages"]["entity:0"].as_str().unwrap()));
    let record = "message_semantic:entity:0:sample_time";
    assert_eq!(
        message["message_semantics"][record]["finding"]["fact"]["binding"],
        json!({"kind":"key","name":"when","separator":"="})
    );
    let checkpoint = read_json(&dir.join("source_messages.v10.checkpoint.json"));
    assert!(
        checkpoint["message_formalization_reviews"]
            .as_object()
            .unwrap()
            .iter()
            .any(|(id, review)| {
                id.starts_with("superseded_automatic_review:entity:0:")
                    && review["records"][record]["finding"]["fact"]["binding"]["kind"] == "position"
            })
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn exhausted_broad_payload_review_decomposes_an_exact_named_parameter() {
    exercise_decomposed_named_parameter(true);
}

#[test]
fn a_focused_named_parameter_stays_unresolved_when_independent_review_rejects_it() {
    exercise_decomposed_named_parameter(false);
}

fn exercise_decomposed_named_parameter(affirmed: bool) {
    const SOURCE: &str = "Measure is a current report that carries the optional integer sample time as when=<integer>.";
    const FIELD: &str = r#"{"id":"sample_time","at":{"name":"when","separator":"="},"type":"integer","optional":true,"evidence":[1]}"#;
    let (dir, _, output) = run_fixture_with_options(
        &format!("decompose-named-parameter-{affirmed}"),
        SOURCE,
        if affirmed { 9 } else { 8 },
        false,
        &[],
        &[],
        move |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions") {
                json!({"facts":[{"statement": SOURCE, "segment_id": "S1",
                    "declaration":{"name":"Measure","category":"message"}}]})
                .to_string()
            } else if prompt.contains("Find relevant atomic assertions missing") {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("PROPOSED ENTITY DECLARATIONS") {
                entity_review(SOURCE, "definition")
            } else if prompt.contains("Check this original occurrence itself")
                || prompt
                    .contains("Does the cited specification support the proposed logical field")
            {
                "1".into()
            } else if prompt.contains("Extract only the supplied exact case-sensitive key") {
                FIELD.into()
            } else if prompt.contains("Independently verify the proposed single named field") {
                json!({"entailed":affirmed}).to_string()
            } else if prompt
                .contains("Independently verify that the supplied already reviewed fields exhaust")
            {
                assert!(prompt.contains("message_semantic:entity:0:sample_time"));
                r#"{"entailed":true}"#.into()
            } else if prompt.contains("Extract only outgoing logical payload values") {
                if prompt.contains("message_semantic:entity:0:sample_time") {
                    format!(r#"{{"payload":"complete","fields":[{FIELD}]}}"#)
                } else {
                    r#"{"payload":"partial","fields":[]}"#.into()
                }
            } else if prompt.contains("Find one explicitly supported conditional behavioral rule")
                || prompt.contains(
                    "Look only for when a numeric payload value requires immediate execution",
                )
            {
                "null".into()
            } else if prompt.contains("Check the complete logical payload") {
                r#"{"entailed":true}"#.into()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let batch = read_json(&dir.join("generated/manifest.json"));
    assert_eq!(
        batch["counts"]["complete_directional_payload_contracts"],
        usize::from(affirmed)
    );
    let attempt = &batch["completion"]["attempts"]["named_parameter_refinement:entity:0:when"];
    assert_eq!(
        attempt["outcome"]["status"],
        if affirmed { "admitted" } else { "exhausted" }
    );
    assert_eq!(attempt["provider_calls"], 2);
    assert_eq!(attempt["invocations"], 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn independently_recovered_named_fields_can_replace_a_falsely_complete_payload() {
    check_recovered_field_composition(true, true);
}

#[test]
fn field_composition_requires_independent_confirmation_of_exhaustiveness() {
    check_recovered_field_composition(false, false);
}

fn check_recovered_field_composition(affirmed: bool, accepted_initial_field: bool) {
    const SOURCE: &str = "Measure is a current report that carries the optional integer sample time as when=<integer> and the optional integer sample count as count=<integer>.";
    let (dir, _, output) = run_fixture_with_options(
        &format!("compose-recovered-named-fields-{affirmed}"),
        SOURCE,
        if affirmed { 13 } else { 14 },
        false,
        &[],
        &[],
        move |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions") {
                json!({"facts":[{"statement": SOURCE, "segment_id": "S1",
                    "declaration":{"name":"Measure","category":"message"}}]})
                .to_string()
            } else if prompt.contains("Find relevant atomic assertions missing") {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("PROPOSED ENTITY DECLARATIONS") {
                entity_review(SOURCE, "definition")
            } else if prompt.contains("Check this original occurrence itself")
                || prompt
                    .contains("Does the cited specification support the proposed logical field")
            {
                "1".into()
            } else if prompt.contains("Extract only the supplied exact case-sensitive key") {
                let key = if prompt.contains(r#"Exact requested key: "count""#) {
                    "count"
                } else {
                    assert!(prompt.contains(r#"Exact requested key: "when""#));
                    "when"
                };
                json!({"id": key, "at":{"name":key,"separator":"="},
                    "type":"integer","optional":true,"evidence":[1]})
                .to_string()
            } else if prompt
                .contains("Independently verify that the supplied already reviewed fields exhaust")
            {
                assert!(prompt.contains("message_semantic:entity:0:count"));
                assert!(prompt.contains("message_semantic:entity:0:when"));
                json!({"entailed":affirmed}).to_string()
            } else if prompt.contains("Extract only outgoing logical payload values") {
                let fields = if accepted_initial_field {
                    json!([{"id":"count","at":{"name":"count","separator":"="},
                        "type":"integer","optional":true,"evidence":[1]}])
                } else {
                    json!([])
                };
                json!({"payload":"complete","fields":fields}).to_string()
            } else if prompt.contains("Find one explicitly supported conditional behavioral rule")
                || prompt.contains(
                    "Look only for when a numeric payload value requires immediate execution",
                )
            {
                "null".into()
            } else if prompt.contains("Independently verify the proposed single named field")
                || prompt.contains("Check the complete logical payload")
            {
                r#"{"entailed":true}"#.into()
            } else if prompt.contains("Independently audit only outgoing layout and exhaustiveness")
            {
                assert!(!affirmed);
                r#"{"entailed":false}"#.into()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let batch = read_json(&dir.join("generated/manifest.json"));
    assert_eq!(
        batch["counts"]["complete_directional_payload_contracts"],
        usize::from(affirmed)
    );
    assert_eq!(batch["counts"]["typed_parameter_records"], 2);
    let attempts = &batch["completion"]["attempts"];
    for key in if accepted_initial_field {
        &["when"][..]
    } else {
        &["count", "when"][..]
    } {
        assert_eq!(
            attempts[format!("named_parameter_refinement:entity:0:{key}")]["outcome"]["status"],
            "admitted"
        );
    }
    let composition = &attempts["payload_composition:entity:0"];
    assert_eq!(composition["provider_calls"], 1);
    assert_eq!(
        composition["outcome"]["status"],
        if affirmed { "admitted" } else { "exhausted" }
    );
    if accepted_initial_field {
        let checkpoint = read_json(&dir.join("source_messages.v10.checkpoint.json"));
        assert!(checkpoint["message_formalization_reviews"]
            .as_object().unwrap().iter().any(|(id, review)| {
                id.starts_with("superseded_automatic_review:entity:0:")
                    && review["records"]["message_semantic:entity:0:payload_contract"]
                        ["finding"]["fact"]["parameters"] == json!(["message_semantic:entity:0:count"])
            }));
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_fixed_named_slot_uses_its_owned_html_continuation_without_a_proposal_call() {
    check_fixed_named_html_slot(false, false, false);
}

#[test]
fn an_admitted_field_can_acquire_a_fixed_domain_before_its_payload_is_complete() {
    check_fixed_named_html_slot(true, false, false);
}

#[test]
fn composition_can_use_qualified_fields_from_the_broad_partial_contract() {
    check_fixed_named_html_slot(false, true, false);
}

#[test]
fn rejected_composition_can_pass_separate_layout_and_domain_reviews() {
    check_fixed_named_html_slot(false, true, true);
}

fn check_fixed_named_html_slot(
    admitted_without_constraint: bool,
    already_qualified: bool,
    split_audit: bool,
) {
    const SOURCE: &str = concat!(
        "# Commands\n\n",
        "<table><tr><th>Type</th><th>Description</th><th>Count</th><th>Fields</th></tr>",
        "<tr><td rowspan=\"4\">Measure</td><td>Report measurement</td><td>0(minimum)</td><td></td></tr>",
        "<tr><td>(Optional key-value format parameters)</td><td></td><td></td></tr>",
        "<tr><td>Output flag (flag)</td><td></td><td>flag=1</td></tr>",
        "<tr><td>This key requests a flag. If this key is used, the value is always ‘1’.</td><td></td><td></td></tr>",
        "</table>\n",
    );
    let (dir, _, output) = run_fixture_with_options(
        &format!(
            "fixed-named-html-slot-{admitted_without_constraint}-{already_qualified}-{split_audit}"
        ),
        SOURCE,
        if admitted_without_constraint {
            15
        } else if split_audit {
            16
        } else if already_qualified {
            14
        } else {
            12
        },
        false,
        &[],
        &[],
        move |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("Classify the candidate cell") {
                r#"{"role":"declaration"}"#.into()
            } else if prompt.contains("identifier_column")
                && prompt.contains("catalogue")
                && !prompt.contains("Interpret the supplied table")
            {
                r#"{"role":"catalogue","identifier_column":0}"#.into()
            } else if prompt.contains("defines the unconditional on-wire message selector") {
                r#"{"column":0,"encoding":"text"}"#.into()
            } else if prompt.contains("Check this original occurrence itself")
                || prompt.contains("Does the candidate source passage define the selected message")
                || prompt
                    .contains("Does the cited specification support the proposed logical field")
            {
                "1".into()
            } else if prompt.contains("Independently verify the proposed single named field")
                || prompt.contains(
                    "Independently verify the proposed change to this exact named wire field",
                )
            {
                assert!(!already_qualified);
                assert!(prompt.contains("flag=1"));
                assert!(prompt.contains("Optional key-value format parameters"));
                assert!(prompt.contains("the value is always ‘1’"));
                assert_eq!(
                    prompt.contains("change to this exact named wire field"),
                    admitted_without_constraint
                );
                r#"{"entailed":true}"#.into()
            } else if prompt
                .contains("Independently verify that the supplied already reviewed fields exhaust")
            {
                assert!(prompt.contains("integer_enumeration"));
                json!({"entailed":!split_audit}).to_string()
            } else if prompt.contains("Independently audit only outgoing layout and exhaustiveness")
                || prompt.contains("Independently audit only the proposed outgoing field domains")
            {
                assert!(split_audit);
                assert!(prompt.contains("the value is always ‘1’"));
                assert!(prompt.contains("flag=1"));
                r#"{"entailed":true}"#.into()
            } else if prompt.contains("Check the complete logical payload") {
                assert!(admitted_without_constraint || already_qualified);
                r#"{"entailed":false}"#.into()
            } else if prompt.contains("Extract only outgoing logical payload values") {
                let fields = if already_qualified {
                    json!([{"id":"flag","at":{"name":"flag","separator":"="},
                        "type":"enumeration","values":[1],"optional":true,"evidence":[2]}])
                } else if admitted_without_constraint && !prompt.contains("Previously accepted") {
                    json!([{"id":"flag","at":{"name":"flag","separator":"="},
                        "type":"integer","optional":true,"evidence":[2]}])
                } else {
                    json!([])
                };
                json!({"payload":"partial","fields":fields}).to_string()
            } else if [
                "Interpret the supplied table",
                "Compare a technical source excerpt",
                "Find one explicitly supported conditional behavioral rule",
                "Look for a request whose outgoing field selects a new setting",
                "Look only for when a numeric payload value requires immediate execution",
            ]
            .iter()
            .any(|part| prompt.contains(part))
            {
                "null".into()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let report = read_json(&dir.join("generated/manifest.json"));
    let entity = format!("entity:{}", SOURCE.find("Measure").unwrap());
    let task = if admitted_without_constraint {
        "qualification"
    } else {
        "refinement"
    };
    let target = format!("named_parameter_{task}:{entity}:flag");
    let attempt = &report["completion"]["attempts"][target];
    if already_qualified {
        assert!(attempt.is_null());
        assert_eq!(
            report["completion"]["attempts"][format!("payload_composition:{entity}")]["outcome"]["status"],
            if split_audit { "exhausted" } else { "admitted" }
        );
        if split_audit {
            assert_eq!(
                report["completion"]["attempts"][format!("payload_composition_layout:{entity}")]["outcome"]
                    ["status"],
                "admitted"
            );
            assert_eq!(
                report["completion"]["attempts"][format!("payload_composition_domains:{entity}")]["outcome"]
                    ["status"],
                "admitted"
            );
        }
    } else {
        assert_eq!(attempt["provider_calls"], 1);
        assert_eq!(attempt["outcome"]["status"], "admitted");
    }
    assert_eq!(
        report["counts"]["complete_directional_payload_contracts"],
        1
    );
    let publication = dir.join("source_messages-json-ir");
    let master = read_json(&publication.join("manifest.json"));
    let message = read_json(&publication.join(master["messages"][&entity].as_str().unwrap()));
    let fact =
        &message["message_semantics"][format!("message_semantic:{entity}:flag")]["finding"]["fact"];
    assert_eq!(fact["presence"]["kind"], "optional");
    assert_eq!(
        fact["value"],
        json!({"kind":"integer_enumeration", "values":[1]})
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_focused_condition_is_reconsidered_after_its_trigger_is_independently_admitted() {
    check_conditional_composition(None);
}

#[test]
fn rejected_joint_domain_review_preserves_supported_fields_and_checks_each_citation() {
    check_conditional_composition(Some(true));
    check_conditional_composition(Some(false));
}

fn check_conditional_composition(field_supported: Option<bool>) {
    const SOURCE: &str = "Measure has a required mode field mode=<text> with exactly active or idle. The integer field detail=<integer> is required when mode is active and forbidden otherwise.";
    let (dir, _, output) = run_fixture_with_options(
        &format!("focused-condition-dependency-{field_supported:?}"),
        SOURCE,
        match field_supported {
            Some(false) => 19,
            Some(true) => 18,
            None => 14,
        },
        false,
        &[],
        &[],
        move |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions") {
                json!({"facts":[{"statement": SOURCE, "segment_id": "S1",
                    "declaration":{"name":"Measure","category":"message"}}]})
                .to_string()
            } else if prompt.contains("Find relevant atomic assertions missing") {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("PROPOSED ENTITY DECLARATIONS") {
                entity_review(SOURCE, "definition")
            } else if prompt.contains("Check this original occurrence itself") {
                "1".into()
            } else if prompt.contains("Extract only the supplied exact case-sensitive key") {
                if prompt.contains(r#"Exact requested key: "detail""#) {
                    json!({"id":"detail","at":{"name":"detail","separator":"="},
                        "type":"integer","optional":true,"evidence":[1],
                        "condition":{"parameter":"mode","equals":"active","otherwise":"forbidden"}})
                    .to_string()
                } else {
                    assert!(prompt.contains(r#"Exact requested key: "mode""#));
                    if prompt.contains("Reissue the field") {
                        json!({"id":"mode","at":{"name":"mode","separator":"="},
                            "type":"enumeration","values":["active","idle"],"optional":false,"evidence":[1]})
                            .to_string()
                    } else {
                        "malformed".into()
                    }
                }
            } else if prompt.contains("Extract only outgoing logical payload values") {
                r#"{"payload":"partial","fields":[]}"#.into()
            } else if prompt
                .contains("Independently verify that the supplied already reviewed fields exhaust")
                || prompt.contains("Independently verify the proposed single named field")
            {
                if prompt.contains(r#"Exact requested key: "detail""#) {
                    assert!(
                        prompt
                            .contains("Previously accepted parameters mentioned in these clauses")
                    );
                }
                json!({"entailed": field_supported.is_none() || prompt.contains("verify the proposed single named field")}).to_string()
            } else if prompt.contains("Independently audit only outgoing layout and exhaustiveness")
            {
                r#"{"entailed":true}"#.into()
            } else if prompt
                .contains("Independently audit only the proposed outgoing field domains")
            {
                r#"{"entailed":false}"#.into()
            } else if prompt
                .contains("Independently verify one field against its original citations")
            {
                assert!(prompt.contains("field_source_evidence"));
                assert!(prompt.contains(SOURCE));
                json!({"entailed":field_supported.unwrap() || !prompt.contains(r#""field_id":"message_semantic:entity:0:detail""#)}).to_string()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let batch = read_json(&dir.join("generated/manifest.json"));
    let attempts = &batch["completion"]["attempts"];
    let mode = &attempts["named_parameter_refinement:entity:0:mode"];
    let detail = &attempts["named_parameter_refinement:entity:0:detail"];
    assert_eq!(mode["provider_calls"], 3);
    assert_eq!(mode["issues"][0], "named_parameter_response_schema");
    assert_eq!(detail["provider_calls"], 2);
    assert_eq!(
        batch["completion"]["calls_by_stage"]["named_parameter_refinement:entity:0:detail"],
        3
    );
    assert_eq!(detail["outcome"]["status"], "admitted");
    let complete = usize::from(field_supported != Some(false));
    assert_eq!(
        batch["counts"]["complete_directional_payload_contracts"],
        complete
    );
    if let Some(supported) = field_supported {
        for (field, admitted) in [("detail", supported), ("mode", true)] {
            let task = format!("composed_field_domain:message_semantic:entity:0:{field}");
            assert_eq!(attempts[&task]["provider_calls"], 1);
            assert_eq!(
                attempts[&task]["outcome"]["status"],
                if admitted { "admitted" } else { "exhausted" }
            );
        }
    }
    assert_eq!(batch["counts"]["conditional_payload_contracts"], complete);
    let ir = read_json(&dir.join("audit.json.semantic-ir.json"));
    let detail = &ir["message_semantics"]["message_semantic:entity:0:detail"];
    assert_eq!(
        detail["finding"]["fact"]["presence"],
        json!({
            "kind":"conditional","when":{
            "op":"parameter_equals","parameter":"message_semantic:entity:0:mode",
                "value":{"kind":"text","value":"active"}
            },"otherwise":"forbidden"
        })
    );
    assert!(
        detail["requires"]
            .as_array()
            .unwrap()
            .contains(&json!("message_semantic:entity:0:mode"))
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn focused_recovery_continues_when_the_broad_pass_budget_is_spent() {
    check_focused_passes(false);
}

#[test]
fn an_explicit_message_pass_limit_caps_focused_recovery() {
    check_focused_passes(true);
}

fn check_focused_passes(explicit_limit: bool) {
    const SOURCE: &str = "Measure has five optional integer fields: alpha=<integer>, beta=<integer>, delta=<integer>, epsilon=<integer> and gamma=<integer>.";
    let options = if explicit_limit {
        &["--message-passes", "3"][..]
    } else {
        &[][..]
    };
    let (dir, _, output) = run_fixture_with_options(
        &format!("focused-pass-budget-{explicit_limit}"),
        SOURCE,
        if explicit_limit { 14 } else { 19 },
        false,
        &[],
        options,
        |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions") {
                json!({"facts":[{"statement": SOURCE, "segment_id": "S1",
                    "declaration":{"name":"Measure","category":"message"}}]})
                .to_string()
            } else if prompt.contains("Find relevant atomic assertions missing") {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("PROPOSED ENTITY DECLARATIONS") {
                entity_review(SOURCE, "definition")
            } else if prompt.contains("Check this original occurrence itself") {
                "1".into()
            } else if prompt.contains("Extract only the supplied exact case-sensitive key") {
                let key = ["alpha", "beta", "delta", "epsilon", "gamma"]
                    .into_iter()
                    .find(|key| prompt.contains(&format!("Exact requested key: {key:?}")))
                    .unwrap();
                json!({"id": key, "at":{"name":key,"separator":"="},
                    "type":"integer","optional":true,"evidence":[1]})
                .to_string()
            } else if prompt.contains("Extract only outgoing logical payload values") {
                r#"{"payload":"partial","fields":[]}"#.into()
            } else if prompt
                .contains("Independently verify that the supplied already reviewed fields exhaust")
                || prompt.contains("Independently verify the proposed single named field")
            {
                r#"{"entailed":true}"#.into()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let report = read_json(&dir.join("generated/manifest.json"));
    let termination = &report["completion"]["termination"];
    assert_eq!(
        termination["focused_continuation_passes"],
        // Each focused turn now spends at most one inference strategy on this entity.
        if explicit_limit { 0 } else { 4 }
    );
    assert_eq!(
        termination["local_dependency_rescan_passes"],
        usize::from(!explicit_limit)
    );
    assert_eq!(
        termination["kind"],
        if explicit_limit {
            "pass_budget_exhausted"
        } else {
            "focused_strategies_at_fixed_point"
        }
    );
    assert_eq!(
        report["counts"]["typed_parameter_records"],
        if explicit_limit { 3 } else { 5 }
    );
    assert_eq!(
        report["counts"]["complete_directional_payload_contracts"],
        usize::from(!explicit_limit)
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_explicit_closed_domain_repairs_an_incomplete_enum() {
    check_named_enum_review(true);
}

#[test]
fn a_rejected_enum_review_publishes_all_original_values_as_an_obligation() {
    check_named_enum_review(false);
}

fn check_named_enum_review(affirmed: bool) {
    const SOURCE: &str = concat!(
        "# Commands\n\n| Type | Definition | Fields |\n| --- | --- | --- |\n",
        "| SET | Set an optional mode. | mode=must be one of {one,two,three} |\n",
    );
    let (dir, _, output) = run_fixture_with_options(
        &format!("recover-complete-named-enumeration-{affirmed}"),
        SOURCE,
        14,
        false,
        &[],
        &[],
        move |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("Classify the candidate cell") {
                r#"{"role":"declaration"}"#.into()
            } else if prompt.contains("identifier_column")
                && prompt.contains("catalogue")
                && !prompt.contains("Interpret the supplied table")
            {
                r#"{"role":"catalogue","identifier_column":0}"#.into()
            } else if prompt.contains("defines the unconditional on-wire message selector") {
                r#"{"column":0,"encoding":"text"}"#.into()
            } else if prompt.contains("Check this original occurrence itself")
                || prompt.contains("Does the candidate source passage define the selected message")
                || prompt
                    .contains("Does the cited specification support the proposed logical field")
            {
                "1".into()
            } else if prompt.contains(
                "Independently verify the proposed exact enumeration for this one named field",
            ) {
                assert!(prompt.contains("mode=must be one of {one,two,three}"));
                assert!(prompt.contains(r#"["one","three","two"]"#));
                json!({"entailed":affirmed}).to_string()
            } else if prompt.contains("Check the complete logical payload") {
                r#"{"entailed":true}"#.into()
            } else if prompt.contains("Extract only outgoing logical payload values") {
                json!({"payload":"complete","fields":[
                    {"id":"mode","at":{"name":"mode","separator":"="},"type":"enumeration",
                     "values":["one","two"],"optional":true,"evidence":[3]},
                ]})
                .to_string()
            } else if [
                "Look for a request whose outgoing field selects a new setting",
                "Interpret the supplied table",
                "Compare a technical source excerpt",
                "Find one explicitly supported conditional behavioral rule",
                "Look only for when a numeric payload value requires immediate execution",
            ]
            .iter()
            .any(|part| prompt.contains(part))
            {
                "null".into()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let batch = read_json(&dir.join("generated/manifest.json"));
    let entity = format!("entity:{}", SOURCE.find("SET").unwrap());
    assert_eq!(
        batch["completion"]["attempts"][format!("named_enumeration_review:{entity}:mode")]["outcome"]
            ["status"],
        if affirmed { "admitted" } else { "exhausted" }
    );
    assert_eq!(
        batch["counts"]["complete_directional_payload_contracts"],
        usize::from(affirmed)
    );
    assert_eq!(
        batch["counts"]["unresolved_source_named_enumerations"],
        usize::from(!affirmed)
    );
    let publication = dir.join("source_messages-json-ir");
    let master = read_json(&publication.join("manifest.json"));
    let message = read_json(&publication.join(master["messages"][&entity].as_str().unwrap()));
    let records = &message["message_semantics"];
    let field = &records[format!("message_semantic:{entity}:mode")]["finding"]["fact"];
    assert_eq!(
        field["value"]["values"],
        if affirmed {
            json!(["one", "three", "two"])
        } else {
            json!(["one", "two"])
        }
    );
    if !affirmed {
        let issue = &records[format!("message_semantic:{entity}:source_payload_issue")];
        assert!(
            issue["finding"]["issue"]
                .as_str()
                .unwrap()
                .contains("Missing or incompatible named enumerations")
        );
        let evidence = issue["evidence"][0].as_str().unwrap();
        assert!(
            message["graph"]["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|node| {
                    node["id"] == evidence && node["quote"] == "mode=must be one of {one,two,three}"
                })
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_positional_omission_default_is_recovered_by_the_original_label() {
    const SOURCE: &str = concat!(
        "# Commands\n\n",
        "<table><tr><th>Type</th><th>Definition</th><th>Count</th><th>Fields</th></tr>",
        "<tr><td rowspan=\"2\">SET</td><td>Set the limits in volts.</td>",
        "<td>2</td><td>float max voltagefloat min voltage</td></tr>",
        "<tr><td>Minimum voltage defaults to zero if absent.</td><td></td><td></td></tr>",
        "</table>\n",
    );
    let (dir, _, output) = run_fixture_with_options(
        "positional-default-by-label",
        SOURCE,
        15,
        false,
        &[],
        &[],
        |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("Classify the candidate cell") {
                r#"{"role":"declaration"}"#.into()
            } else if prompt.contains("identifier_column")
                && prompt.contains("catalogue")
                && !prompt.contains("Interpret the supplied table")
            {
                r#"{"role":"catalogue","identifier_column":0}"#.into()
            } else if prompt.contains("defines the unconditional on-wire message selector") {
                r#"{"column":0,"encoding":"text"}"#.into()
            } else if prompt.contains("Check this original occurrence itself")
                || prompt.contains("Does the candidate source passage define the selected message")
                || prompt.contains("Audit this individual logical numeric field")
            {
                "1".into()
            } else if prompt
                .contains("Independently verify the proposed default on this one positional field")
            {
                assert!(prompt.contains("Minimum voltage defaults to zero if absent."));
                assert!(prompt.contains("float max voltagefloat min voltage"));
                r#"{"entailed":true}"#.into()
            } else if prompt.contains("Check the complete logical payload") {
                r#"{"entailed":true}"#.into()
            } else if prompt.contains("Extract only outgoing logical payload values") {
                json!({"payload":"complete","fields":[
                    {"id":"max_voltage","at":0,"type":"decimal","unit":"volts","optional":false,"evidence":[3]},
                    {"id":"min_voltage","at":1,"type":"decimal","unit":"volts","optional":false,"evidence":[3]},
                ]}).to_string()
            } else if [
                "Interpret the supplied table",
                "Compare a technical source excerpt",
                "Find one explicitly supported conditional behavioral rule",
                "Look only for when a numeric payload value requires immediate execution",
            ]
            .iter()
            .any(|part| prompt.contains(part))
            {
                "null".into()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let batch = read_json(&dir.join("generated/manifest.json"));
    let entity = format!("entity:{}", SOURCE.find("SET").unwrap());
    assert_eq!(
        batch["completion"]["attempts"][format!("positional_default_review:{entity}:1")]["outcome"]
            ["status"],
        "admitted"
    );
    assert_eq!(batch["counts"]["complete_directional_payload_contracts"], 1);
    let ir = read_json(&dir.join("audit.json.semantic-ir.json"));
    let records = &ir["message_semantics"];
    let field = &records[format!("message_semantic:{entity}:min_voltage")]["finding"]["fact"];
    assert_eq!(field["default"], json!({"kind":"integer","value":0}));
    assert_eq!(field["presence"]["kind"], "optional");
    assert_eq!(field["unit"], "volts");
    let count = &records[format!("message_semantic:{entity}:cardinality")]["finding"]["fact"];
    assert_eq!(count["minimum"], 1);
    assert_eq!(count["maximum"], 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_counted_type_list_reopens_an_exhaustive_contract_with_an_omitted_position() {
    const SOURCE: &str = concat!(
        "# Commands\n\n| Type | Definition | Count | Fields |\n| --- | --- | --- | --- |\n",
        "| SET | Set the measurement and sample count. | 2 | float1 measurement, int2 samples |\n",
    );
    let (dir, _, output) = run_fixture_with_options(
        "recover-counted-numeric-position",
        SOURCE,
        15,
        false,
        &[],
        &[],
        |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("Classify the candidate cell") {
                r#"{"role":"declaration"}"#.into()
            } else if prompt.contains("identifier_column")
                && prompt.contains("catalogue")
                && !prompt.contains("Interpret the supplied table")
            {
                r#"{"role":"catalogue","identifier_column":0}"#.into()
            } else if prompt.contains("defines the unconditional on-wire message selector") {
                r#"{"column":0,"encoding":"text"}"#.into()
            } else if prompt.contains("Check this original occurrence itself")
                || prompt.contains("Does the candidate source passage define the selected message")
                || prompt.contains("Audit this individual logical numeric field")
            {
                "1".into()
            } else if prompt.contains("The exact declaration contains a count") {
                assert!(prompt.contains("float1 measurement, int2 samples"));
                r#"{"minimum":2,"units":[null,null],"defaults":[null,null],"evidence":[3]}"#.into()
            } else if prompt.contains("Compare this exact positional tuple") {
                "1".into()
            } else if prompt.contains("Check the complete logical payload") {
                r#"{"entailed":true}"#.into()
            } else if prompt.contains("Extract only outgoing logical payload values") {
                json!({"payload":"complete","fields":[
                    {"id":"field_1","at":0,"type":"decimal","optional":false,"evidence":[3]},
                ]})
                .to_string()
            } else if [
                "Interpret the supplied table",
                "Compare a technical source excerpt",
                "Find one explicitly supported conditional behavioral rule",
                "Look only for when a numeric payload value requires immediate execution",
            ]
            .iter()
            .any(|part| prompt.contains(part))
            {
                "null".into()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let batch = read_json(&dir.join("generated/manifest.json"));
    let entity = format!("entity:{}", SOURCE.find("SET").unwrap());
    assert_eq!(
        batch["completion"]["attempts"][format!("refinement:{entity}")]["outcome"]["status"],
        "admitted"
    );
    assert_eq!(batch["counts"]["complete_directional_payload_contracts"], 1);
    assert_eq!(batch["counts"]["typed_parameter_records"], 2);
    let ir = read_json(&dir.join("audit.json.semantic-ir.json"));
    let second =
        &ir["message_semantics"][format!("message_semantic:{entity}:field_2")]["finding"]["fact"];
    assert_eq!(second["binding"], json!({"kind":"position","index":1}));
    assert_eq!(second["value"]["kind"], "logical_integer");
    let checkpoint = read_json(&dir.join("source_messages.v10.checkpoint.json"));
    assert!(
        checkpoint["message_formalization_reviews"]
            .as_object().unwrap().iter().any(|(id, review)| {
                id.starts_with(&format!("superseded_automatic_review:{entity}:"))
                    && review["records"][format!("message_semantic:{entity}:payload_contract")]
                        ["finding"]["fact"]["parameters"].as_array().is_some_and(|fields| fields.len() == 1)
            })
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn default_workflow_publishes_valid_partial_json_when_completion_provider_disconnects() {
    check_partial_publication_after_provider_disconnect(false);
}

#[test]
fn default_workflow_publishes_and_resumes_partial_catalogue_after_provider_disconnects() {
    check_partial_publication_after_provider_disconnect(true);
}

fn check_partial_publication_after_provider_disconnect(during_catalogue: bool) {
    const SOURCE: &str = "# Valve commands\n\n| Token | Meaning |\n| --- | --- |\n| SetValve | Change the valve position. |\n";
    let source = if during_catalogue {
        format!(
            "{SOURCE}\n# Gauge commands\n\n| Identifier | Function |\n| --- | --- |\n| CheckGauge | Read the gauge. |\n"
        )
    } else {
        SOURCE.to_owned()
    };
    let options = ["--message-calls", if during_catalogue { "0" } else { "4" }];
    let (dir, mut command, output) = run_fixture_with_options(
        &format!("interruption-publishes-json-{during_catalogue}"),
        &source,
        5,
        false,
        &[],
        &options,
        |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("Classify the purpose of this exact table")
                || prompt.contains("Verify the proposed current message catalogue")
            {
                r#"{"role":"catalogue","identifier_column":0}"#.into()
            } else {
                assert!(prompt.contains("Classify the candidate cell"));
                r#"{"role":"declaration"}"#.into()
            }
        },
    );
    // The fixture provider closes after the first catalogue. The next review
    // fails at the HTTP layer, during catalogue or semantic completion.
    assert!(!output.status.success(), "{output:?}");
    let master = read_json(&dir.join("source_messages-json-ir/manifest.json"));
    assert_eq!(master["messages"].as_object().unwrap().len(), 1);
    let batch = read_json(&dir.join("generated/manifest.json"));
    if during_catalogue {
        assert_eq!(batch["completion"]["stop"], "catalogue_interrupted");
        let progress = &batch["completion"]["catalogue_progress"];
        assert_eq!(progress["stop"], "interrupted");
        assert_eq!(progress["saved_reviews"], 3);
        assert!(progress["pending_review"]["table_span"].is_object());

        let config_file = dir.join("config/config.json");
        let (endpoint, server) = serve_fixture(3, |call, prompt| {
            assert!(!prompt.contains("Valve commands"));
            if call == 2 {
                assert!(prompt.contains("CheckGauge"));
                r#"{"role":"declaration"}"#.into()
            } else {
                assert!(prompt.contains("Gauge commands"));
                r#"{"role":"catalogue","identifier_column":0}"#.into()
            }
        });
        let mut config = read_json(&config_file);
        config["providerlist"][0]["endpoint"] = json!(endpoint);
        fs::write(&config_file, serde_json::to_vec(&config).unwrap()).unwrap();
        let resumed = command.output().unwrap();
        server.join().unwrap();
        assert!(resumed.status.success(), "{resumed:?}");
        let master = read_json(&dir.join("source_messages-json-ir/manifest.json"));
        assert_eq!(master["messages"].as_object().unwrap().len(), 2);
    } else {
        assert_eq!(batch["completion"]["stop"], "inference_interrupted");
    }
    assert_eq!(batch["counts"]["independently_verified_scopes"], 0);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn catalogue_resumes_a_malformed_review_without_classifying_it_as_negative() {
    const SOURCE: &str = "# Valve commands\n\n| Token | Meaning |\n| --- | --- |\n| SetValve | Change the valve position. |\n";
    let (dir, mut command, initial) = run_fixture_with_options(
        "resume-catalogue-json-repair",
        SOURCE,
        3,
        false,
        &[],
        &["--message-calls", "0", "--catalogue-calls", "1"],
        |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                r#"{"facts":[]}"#.into()
            } else {
                assert!(prompt.contains("Classify the purpose of this exact table"));
                "malformed".into()
            }
        },
    );
    assert!(initial.status.success(), "{initial:?}");
    let progress = || {
        read_json(&dir.join("generated/manifest.json"))["completion"]["catalogue_progress"].clone()
    };
    assert_eq!(progress()["stop"], "inference_budget");
    assert_eq!(progress()["invalid_replies"], 1);
    assert_eq!(progress()["negative_reviews"], 0);

    let config_file = dir.join("config/config.json");
    let mut config = read_json(&config_file);
    for (expected, answer) in [
        (
            "Return a single valid JSON object",
            r#"{"role":"catalogue","identifier_column":0}"#,
        ),
        (
            "Verify the proposed current message catalogue",
            r#"{"role":"catalogue","identifier_column":0}"#,
        ),
        ("Classify the candidate cell", r#"{"role":"declaration"}"#),
    ] {
        let (endpoint, server) = serve_fixture(1, move |_, prompt| {
            assert!(prompt.contains(expected), "{prompt}");
            answer.into()
        });
        config["providerlist"][0]["endpoint"] = json!(endpoint);
        fs::write(&config_file, serde_json::to_vec(&config).unwrap()).unwrap();
        let output = command.output().unwrap();
        server.join().unwrap();
        assert!(output.status.success(), "{output:?}");
    }
    assert_eq!(progress()["stop"], "complete");
    assert_eq!(progress()["invalid_replies"], 1);
    assert_eq!(progress()["exhausted_invalid_reviews"], 0);
    assert_eq!(progress()["negative_reviews"], 0);
    let master = read_json(&dir.join("source_messages-json-ir/manifest.json"));
    assert_eq!(master["messages"].as_object().unwrap().len(), 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn catalogue_resumes_after_budget_without_replaying_negative_or_completed_reviews() {
    const SOURCE: &str = concat!(
        "# Pressure commands\n\n| Token | Meaning |\n| --- | --- |\n| SetP | Apply a new pressure. |\n\n",
        "# Printer example\n\n| Flag | Value |\n| --- | --- |\n| demo | 3 |\n\n",
        "# Flow commands\n\n| Identifier | Function |\n| --- | --- |\n| GetFlow | Request the current flow. |\n",
    );
    let (dir, mut command, initial) = run_fixture_with_options(
        "resume-catalogue-evidence",
        SOURCE,
        5,
        false,
        &[],
        &["--message-calls", "0", "--catalogue-calls", "3"],
        |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("Classify the purpose of this exact table")
                || prompt.contains("Verify the proposed current message catalogue")
            {
                assert!(prompt.contains("Pressure commands"));
                r#"{"role":"catalogue","identifier_column":0}"#.into()
            } else {
                assert!(prompt.contains("Classify the candidate cell"));
                assert!(prompt.contains("SetP"));
                r#"{"role":"declaration"}"#.into()
            }
        },
    );
    assert!(initial.status.success(), "{initial:?}");
    let status = |stop: &str, negative: u64, messages: usize| {
        let rust = read_json(&dir.join("generated/manifest.json"));
        assert_eq!(rust["completion"]["catalogue_progress"]["stop"], stop);
        assert_eq!(
            rust["completion"]["catalogue_progress"]["negative_reviews"],
            negative
        );
        let master = read_json(&dir.join("source_messages-json-ir/manifest.json"));
        assert_eq!(master["messages"].as_object().unwrap().len(), messages);
    };
    status("inference_budget", 0, 1);
    let checkpoint = dir.join("source_messages.v10.checkpoint.json");
    let before_offline = fs::read(&checkpoint).unwrap();
    let offline = command
        .env("AIFIX_IDENTITY_REPLAY", "1")
        .env("AIFIX_OFFLINE_REPLAY", "1")
        .env("AIFIX_LLM_STRUCTURE", "1")
        .env("AIFIX_LLM_TABLE_ROLES", "1")
        .output()
        .unwrap();
    assert!(offline.status.success(), "{offline:?}");
    assert_eq!(fs::read(&checkpoint).unwrap(), before_offline);
    status("inference_budget", 0, 1);
    command
        .env("AIFIX_IDENTITY_REPLAY", "0")
        .env_remove("AIFIX_OFFLINE_REPLAY")
        .env("AIFIX_LLM_STRUCTURE", "0")
        .env("AIFIX_LLM_TABLE_ROLES", "0");

    let config_file = dir.join("config/config.json");
    let (endpoint, server) = serve_fixture(3, |call, prompt| {
        assert!(!prompt.contains("Pressure commands"), "{prompt}");
        match call {
            0 => {
                assert!(prompt.contains("Printer example"));
                r#"{"role":"other"}"#.into()
            }
            _ => {
                assert!(prompt.contains("Flow commands"));
                r#"{"role":"catalogue","identifier_column":0}"#.into()
            }
        }
    });
    let mut config = read_json(&config_file);
    config["providerlist"][0]["endpoint"] = json!(endpoint);
    fs::write(&config_file, serde_json::to_vec(&config).unwrap()).unwrap();
    let partial = command.output().unwrap();
    server.join().unwrap();
    assert!(partial.status.success(), "{partial:?}");
    status("inference_budget", 1, 1);

    let (endpoint, server) = serve_fixture(1, |_, prompt| {
        assert!(prompt.contains("Classify the candidate cell"));
        assert!(prompt.contains("GetFlow"));
        r#"{"role":"declaration"}"#.into()
    });
    config["providerlist"][0]["endpoint"] = json!(endpoint);
    fs::write(&config_file, serde_json::to_vec(&config).unwrap()).unwrap();
    let completed = command.output().unwrap();
    server.join().unwrap();
    assert!(completed.status.success(), "{completed:?}");
    status("complete", 1, 2);
    let ir = read_json(&dir.join("audit.json.semantic-ir.json"));
    let checkpoint = dir.join("source_messages.v10.checkpoint.json");
    let saved = fs::read(&checkpoint).unwrap();
    let replay = command
        .env("AIFIX_IDENTITY_REPLAY", "1")
        .env("AIFIX_OFFLINE_REPLAY", "1")
        .env("AIFIX_LLM_STRUCTURE", "1")
        .output()
        .unwrap();
    assert!(replay.status.success(), "{replay:?}");
    assert_eq!(read_json(&dir.join("audit.json.semantic-ir.json")), ir);
    assert_eq!(fs::read(&checkpoint).unwrap(), saved);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn grounded_reference_prioritizes_an_exact_case_catalogue_without_admitting_the_mention() {
    const REFERENCE: &str = "Wait for ReadGauge before adjusting the controls.";
    let source = format!(
        "# Operating notes\n\n{REFERENCE}\n\n# Example\n\n| Label | Value |\n| --- | --- |\n| readgauge | 7 |\n\n# Commands\n\n| Token | Meaning |\n| --- | --- |\n| ReadGauge | Read the gauge. |\n"
    );
    let segment = aiagents::workflows::chunked_transform::evidence_segments(&source)
        .into_iter()
        .find(|segment| segment.text.trim() == REFERENCE)
        .unwrap()
        .id;
    let (dir, _, output) = run_fixture_with_options(
        "unanchored-reference-prioritizes-exact-case-table",
        &source,
        6,
        false,
        &[],
        &["--message-calls", "0", "--catalogue-calls", "3"],
        move |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions") {
                json!({"facts":[{"statement":REFERENCE,"segment_id":segment,
                    "references":[{"name":"ReadGauge","relation":"requires"}]}]})
                .to_string()
            } else if prompt.contains("Find relevant atomic assertions missing") {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("Classify the single source excerpt") {
                scope_review("current_rule", false)
            } else if prompt.contains("Classify the candidate cell") {
                assert!(prompt.contains("ReadGauge"));
                r#"{"role":"declaration"}"#.into()
            } else {
                assert!(
                    prompt.contains("# Commands") && !prompt.contains("readgauge"),
                    "{prompt}"
                );
                r#"{"role":"catalogue","identifier_column":0}"#.into()
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let root = dir.join("source_messages-json-ir");
    let manifest = read_json(&root.join("manifest.json"));
    let identity = format!("entity:{}", source.rfind("ReadGauge").unwrap());
    let messages = manifest["messages"].as_object().unwrap();
    assert_eq!(messages.len(), 1);
    assert!(messages.contains_key(&identity));
    let batch = read_json(&dir.join("generated/manifest.json"));
    assert_eq!(
        batch["completion"]["catalogue_progress"]["saved_reviews"],
        3
    );
    assert_eq!(
        batch["completion"]["catalogue_progress"]["stop"],
        "inference_budget"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn default_discovery_reaches_a_late_catalogue_within_the_inference_budget() {
    let mut source = String::new();
    for number in 0..8 {
        source.push_str(&format!(
            "# Example {number}\n\n| Label | Value |\n| --- | --- |\n| sample | {number} |\n\n"
        ));
    }
    source.push_str(
        "# Commands\n\n| Token | Meaning |\n| --- | --- |\n| ReadGauge | Read the gauge. |\n",
    );
    let (dir, _, output) = run_fixture_with_options(
        "late-default-catalogue",
        &source,
        13,
        false,
        &[],
        &["--message-calls", "0"],
        |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("Classify the purpose of this exact table")
                && !prompt.contains(r##""local_heading":"# Commands""##)
            {
                r#"{"role":"other"}"#.into()
            } else if prompt.contains("Classify the candidate cell") {
                assert!(prompt.contains("ReadGauge"));
                r#"{"role":"declaration"}"#.into()
            } else {
                assert!(prompt.contains("# Commands"), "{prompt}");
                r#"{"role":"catalogue","identifier_column":0}"#.into()
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let root = dir.join("source_messages-json-ir");
    let manifest = read_json(&root.join("manifest.json"));
    let message = manifest["messages"].as_object().unwrap();
    assert_eq!(message.len(), 1);
    assert!(
        message
            .values()
            .next()
            .unwrap()
            .as_str()
            .unwrap()
            .contains("ReadGauge_")
    );
    let batch = read_json(&dir.join("generated/manifest.json"));
    let progress = &batch["completion"]["catalogue_progress"];
    assert_eq!(progress["stop"], "complete");
    assert_eq!(progress["negative_reviews"], 8);
    assert_eq!(batch["completion"]["catalogue_admission"]["calls"], 11);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conflicting_resumed_catalogue_reviews_remain_source_backed_in_the_json_master() {
    const SOURCE: &str = concat!(
        "# Read commands\n\n| Token | Meaning |\n| --- | --- |\n| Read next | Read the next sample. |\n\n",
        "# Unrelated example\n\n| Flag | Value |\n| --- | --- |\n| demo | 7 |\n",
    );
    let catalogue = r#"{"role":"catalogue","identifier_column":0}"#;
    let (dir, mut command, initial) = run_fixture_with_options(
        "conflicting-resumed-catalogue",
        SOURCE,
        5,
        false,
        &[],
        &["--message-calls", "0", "--catalogue-calls", "3"],
        move |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("Classify the candidate cell") {
                r#"{"role":"named_declaration","name":"Read"}"#.into()
            } else {
                assert!(prompt.contains("Read commands"));
                catalogue.into()
            }
        },
    );
    assert!(initial.status.success(), "{initial:?}");
    let entity = format!("entity:{}", SOURCE.find("Read next").unwrap());
    let root = dir.join("source_messages-json-ir");
    let manifest = read_json(&root.join("manifest.json"));
    let original_file = root.join(manifest["messages"][&entity].as_str().unwrap());
    let original_message = fs::read(&original_file).unwrap();

    let config_file = dir.join("config/config.json");
    let (endpoint, server) = serve_fixture(3, move |_, prompt| {
        assert!(prompt.contains("Read commands"));
        if prompt.contains("Classify the candidate cell") {
            r#"{"role":"declaration"}"#.into()
        } else {
            catalogue.into()
        }
    });
    let mut config = read_json(&config_file);
    config["providerlist"][0]["endpoint"] = json!(endpoint);
    config["providerlist"][0]["model"] = json!("second-fixture-review");
    fs::write(&config_file, serde_json::to_vec(&config).unwrap()).unwrap();
    let resumed = command.output().unwrap();
    server.join().unwrap();
    assert!(resumed.status.success(), "{resumed:?}");

    let manifest = read_json(&root.join("manifest.json"));
    assert_eq!(manifest["messages"].as_object().unwrap().len(), 1);
    let message = read_json(&root.join(manifest["messages"][&entity].as_str().unwrap()));
    let nodes = message["graph"]["nodes"].as_array().unwrap();
    assert!(
        nodes
            .iter()
            .any(|node| { node["statement"] == "Read next" && node["status"] == "conflicting" })
    );
    assert_eq!(fs::read(&original_file).unwrap(), original_message);
    let batch = read_json(&dir.join("generated/manifest.json"));
    assert_eq!(
        batch["catalogue"]["entries_blocked_by_declaration_authority"],
        1
    );
    assert_eq!(batch["counts"]["generated_artifacts"], 0);

    let replay = command
        .env("AIFIX_IDENTITY_REPLAY", "1")
        .env("AIFIX_OFFLINE_REPLAY", "1")
        .output()
        .unwrap();
    assert!(replay.status.success(), "{replay:?}");
    assert_eq!(read_json(&root.join("manifest.json")), manifest);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn repeated_leading_row_requires_occurrence_specific_operative_review() {
    const SOURCE: &str = concat!(
        "# Current controls\n\n<table><tr><td>Run</td><td>Start device.</td></tr></table>\n\n",
        "# Worked example\n\n<table><tr><td>Run</td><td>Start device.</td></tr></table>\n",
    );
    let (dir, mut command, result) = run_fixture_with_options(
        "specific-repeated-row-authority",
        SOURCE,
        10,
        false,
        &[],
        &["--message-calls", "0"],
        |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("Classify the purpose of this exact table")
                || prompt.contains("Verify the proposed current message catalogue")
            {
                r#"{"role":"catalogue","identifier_column":0}"#.into()
            } else if prompt.contains("Independently review this repeated leading row") {
                assert!(prompt.contains("Current controls") && prompt.contains("Worked example"));
                if prompt.contains(r##""local_heading":"# Current controls""##) {
                    r#"{"role":"operative_row","name":"Run"}"#.into()
                } else {
                    r#"{"role":"other"}"#.into()
                }
            } else {
                assert!(prompt.contains("Classify the candidate cell"), "{prompt}");
                r#"{"role":"declaration"}"#.into()
            }
        },
    );
    assert!(result.status.success(), "{result:?}");
    let ir_path = dir.join("audit.json.semantic-ir.json");
    let ir = read_json(&ir_path);
    let id = format!("entity:{}", SOURCE.find("Run").unwrap());
    assert_eq!(ir["message_index"].as_object().unwrap().len(), 1);
    assert_eq!(ir["message_index"][&id]["identity"], "resolved");
    let rust = read_json(&dir.join("generated/manifest.json"));
    assert_eq!(
        rust["catalogue"]["entries_blocked_by_declaration_authority"],
        0
    );
    assert_eq!(
        rust["completion"]["catalogue_progress"]["negative_reviews"],
        1
    );
    let replay = command
        .env("AIFIX_IDENTITY_REPLAY", "1")
        .env("AIFIX_OFFLINE_REPLAY", "1")
        .output()
        .unwrap();
    assert!(replay.status.success(), "{replay:?}");
    assert_eq!(read_json(&ir_path), ir);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn semantic_turns_reach_later_messages_and_resume_saved_substeps() {
    const EARLY: &str = "PrimePump is a message carrying an integer sample count.";
    const LATE: &str = "DrainPump is a message carrying an integer remaining count.";
    const SOURCE: &str = concat!(
        "# Priming\n\nPrimePump is a message carrying an integer sample count.\n\n",
        "# Draining\n\nDrainPump is a message carrying an integer remaining count.\n",
    );
    let segments = aiagents::workflows::chunked_transform::evidence_segments(SOURCE);
    let declarations: Vec<_> = [(EARLY, "PrimePump"), (LATE, "DrainPump")]
        .into_iter()
        .map(|(statement, name)| {
            let segment = segments
                .iter()
                .find(|segment| segment.text.trim() == statement)
                .unwrap();
            json!({"statement":statement,"segment_id":segment.id,
                "declaration":{"name":name,"category":"message"}})
        })
        .collect();
    let (dir, mut command, first) = run_fixture_with_options(
        "fair-semantic-turns",
        SOURCE,
        5,
        false,
        &[],
        &["--message-calls", "1", "--message-passes", "1"],
        move |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions") {
                json!({"facts":declarations}).to_string()
            } else if prompt.contains("Find relevant atomic assertions missing") {
                r#"{"facts":[]}"#.into()
            } else if let Some((_, fact)) = prompt.split_once("=== FACT ===\n") {
                let statement = fact.lines().next().unwrap();
                assert!([EARLY, LATE].contains(&statement), "{statement}");
                entity_review(statement, "definition")
            } else {
                assert!(
                    prompt.contains("Check this original occurrence itself"),
                    "{prompt}"
                );
                assert!(prompt.contains(EARLY));
                "1".into()
            }
        },
    );
    assert!(first.status.success(), "{first:?}");
    let early_id = format!("entity:{}", SOURCE.find("PrimePump").unwrap());
    let late_id = format!("entity:{}", SOURCE.find("DrainPump").unwrap());
    let outcomes = || {
        read_json(&dir.join("generated/manifest.json"))["completion"]["message_outcomes"].clone()
    };
    assert_eq!(outcomes()[&early_id]["local_turns"], 1);
    assert_eq!(outcomes()[&late_id]["local_turns"], 0);

    let config_file = dir.join("config/config.json");
    let mut config = read_json(&config_file);
    let (endpoint, later) = serve_fixture(1, |_, prompt| {
        assert!(
            prompt.contains("Check this original occurrence itself"),
            "{prompt}"
        );
        assert!(prompt.contains(LATE), "{prompt}");
        "1".into()
    });
    config["providerlist"][0]["endpoint"] = json!(endpoint);
    fs::write(&config_file, serde_json::to_vec(&config).unwrap()).unwrap();
    let resumed = command.output().unwrap();
    later.join().unwrap();
    assert!(resumed.status.success(), "{resumed:?}");
    assert_eq!(outcomes()[&early_id]["local_turns"], 1);
    assert_eq!(outcomes()[&late_id]["local_turns"], 1);

    let (endpoint, continued) = serve_fixture(1, |_, prompt| {
        assert!(
            prompt.contains("Extract only outgoing logical payload values"),
            "{prompt}"
        );
        assert!(prompt.contains(EARLY), "{prompt}");
        r#"{"payload":"partial","fields":[]}"#.into()
    });
    config["providerlist"][0]["endpoint"] = json!(endpoint);
    fs::write(&config_file, serde_json::to_vec(&config).unwrap()).unwrap();
    let resumed = command.output().unwrap();
    continued.join().unwrap();
    assert!(resumed.status.success(), "{resumed:?}");
    let manifest = read_json(&dir.join("generated/manifest.json"));
    assert_eq!(manifest["completion"]["formalization"]["calls"], 1);
    assert!(
        manifest["completion"]["formalization"]["cache_hits"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert_eq!(outcomes()[&early_id]["local_turns"], 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn explicit_text_only_source_skips_binary_semantic_review() {
    const RULE: &str = "Only text application frames are supported.";
    let source = format!(
        "# Normative scope\n\n{RULE}\n\n# Historical example\n\nThe binary packet length includes the terminator byte of its payload.\n"
    );
    let (dir, _, output) = run_fixture_with_options(
        "source-exclusion-skips-binary-review",
        &source,
        6,
        false,
        &[],
        &[],
        |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions") {
                json!({"facts":[{"statement":RULE,"segment_id":"S2","scope":"document"}]})
                    .to_string()
            } else if prompt.contains("Find relevant atomic assertions missing") {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("applicability is document-wide") {
                scope_review("current_rule", true)
            } else {
                assert!(
                    prompt.contains("shared text message framing")
                        || prompt.contains("Extract shared text framing")
                        || prompt.contains("Identify only the complete text frame endings"),
                    "{prompt}"
                );
                "null".into()
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let batch = read_json(&dir.join("generated/manifest.json"));
    let completion = &batch["completion"];
    assert_eq!(
        completion["unavailable_stages"]["wire:packet:document"],
        "source_format_not_applicable"
    );
    assert_eq!(
        completion["unavailable_stages"]["wire:packet:header"],
        "source_format_not_applicable"
    );
    assert!(completion["calls_by_stage"]["wire:packet:document"].is_null());
    assert_eq!(completion["formalization"]["calls"], 3);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_exhausted_indexed_layout_leaves_distinct_variant_evidence_actionable() {
    const DEFINITION: &str = "Survey is the current message. Its selector is mode={'Read' | 'read'}. The Read form has optional integer probe2= probe3= (...) values whose indexes start at 2 and have no upper limit. The read form returns a cached sample.";
    let source = format!("{DEFINITION}\n");
    let (dir, _, output) = run_fixture_with_options(
        "indexed-exhaustion-leaves-variants-actionable",
        &source,
        8,
        false,
        &[],
        &[],
        |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions") {
                json!({"facts":[{"statement": DEFINITION, "segment_id": "S1",
                    "declaration":{"name":"Survey","category":"message"}}]})
                .to_string()
            } else if prompt.contains("Find relevant atomic assertions missing") {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("PROPOSED ENTITY DECLARATIONS") {
                entity_review(DEFINITION, "definition")
            } else if prompt.contains("Extract only outgoing logical payload values") {
                r#"{"payload":"partial","fields":[]}"#.into()
            } else if prompt.contains("Check this original occurrence itself") {
                "1".into()
            } else if prompt
                .contains("The supplied indexed_patterns maps each exact literal prefix")
            {
                "null".into()
            } else {
                assert!(
                    prompt.contains("Independently verify the proposed case-sensitive key"),
                    "{prompt}"
                );
                r#"{"entailed":true}"#.into()
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let batch = read_json(&dir.join("generated/manifest.json"));
    let attempts = &batch["completion"]["attempts"];
    assert_eq!(
        attempts["indexed_payload_review:entity:0"]["outcome"]["status"],
        "exhausted"
    );
    assert_eq!(
        attempts["variant_review:entity:0"]["outcome"]["status"],
        "admitted"
    );
    let root = dir.join("source_messages-json-ir");
    let master = read_json(&root.join("manifest.json"));
    let message = read_json(&root.join(master["messages"]["entity:0"].as_str().unwrap()));
    let fact = &message["message_semantics"]["message_semantic:entity:0:payload_alternatives"]["finding"]
        ["fact"];
    assert_eq!(fact["complete"], false);
    assert_eq!(fact["variants"].as_array().unwrap().len(), 2);
    assert_eq!(batch["counts"]["generated_artifacts"], 0);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn additive_case_sensitive_variants_survive_publication_and_replay() {
    const DEFINITION: &str = "Survey is the current message. Its selector is mode={'Read' | 'read'}. mode=Read is the complete payload for the single-sample request. mode=read is the complete payload for the cached-sample request.";
    let source = format!("{DEFINITION}\n");
    let (dir, mut command, output) = run_fixture_with_options(
        "additive-variant-publication",
        &source,
        9,
        false,
        &[],
        &[],
        |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions") {
                json!({"facts":[{"statement": DEFINITION, "segment_id": "S1",
                    "declaration":{"name":"Survey","category":"message"}}]})
                .to_string()
            } else if prompt.contains("Find relevant atomic assertions missing") {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("PROPOSED ENTITY DECLARATIONS") {
                entity_review(DEFINITION, "definition")
            } else if prompt.contains("Extract only outgoing logical payload values") {
                r#"{"payload":"partial","fields":[]}"#.into()
            } else if prompt.contains("Check this original occurrence itself") {
                "1".into()
            } else {
                assert!(
                    prompt.contains("Independently verify the proposed case-sensitive key")
                        || prompt.contains("Review only the original operative clause")
                        || prompt.contains("Verify that the complete set of listed forms"),
                    "{prompt}"
                );
                r#"{"entailed":true}"#.into()
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let publication = dir.join("source_messages-json-ir");
    let manifest = read_json(&publication.join("manifest.json"));
    let spec_path = publication.join(manifest["messages"]["entity:0"].as_str().unwrap());
    let spec = read_json(&spec_path);
    let alternatives = &spec["message_semantics"]["message_semantic:entity:0:payload_alternatives"]
        ["finding"]["fact"];
    assert_eq!(alternatives["complete"], true);
    let values: std::collections::BTreeSet<_> = alternatives["variants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|branch| branch["selector"]["equals"]["value"].as_str().unwrap())
        .collect();
    assert_eq!(values, ["Read", "read"].into_iter().collect());
    let replay = command
        .env("AIFIX_IDENTITY_REPLAY", "1")
        .env("AIFIX_OFFLINE_REPLAY", "1")
        .output()
        .unwrap();
    assert!(replay.status.success(), "{replay:?}");
    assert_eq!(read_json(&publication.join("manifest.json")), manifest);
    assert_eq!(read_json(&spec_path), spec);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn explicit_response_payload_completes_without_a_packet_envelope() {
    const DEFINITION: &str = "Gauge is a current command. Successful response DATA: {accept/deny}. Response values are case-insensitive.";
    let source = format!("{DEFINITION}\n");
    let (dir, _, output) = run_fixture_with_options(
        "directional-payload-without-envelope",
        &source,
        10,
        false,
        &[],
        &[],
        |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions") {
                json!({"facts":[{"statement": DEFINITION, "segment_id": "S1",
                    "declaration":{"name":"Gauge","category":"message"}}]})
                .to_string()
            } else if prompt.contains("Find relevant atomic assertions missing") {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("PROPOSED ENTITY DECLARATIONS") {
                entity_review(DEFINITION, "definition")
            } else if prompt.contains("Extract only outgoing logical payload values") {
                r#"{"payload":"partial","fields":[]}"#.into()
            } else if prompt.contains("Extract the logical return value of the selected transaction") {
                r#"{"payload":"complete","fields":[{"id":"decision","at":"whole","type":"enumeration","values":["accept","deny"],"optional":false,"evidence":[1]}]}"#.into()
            } else if prompt.contains("Check that the proposed fields cover the complete logical payload of a successful response") {
                r#"{"entailed":true}"#.into()
            } else {
                assert!(prompt.contains("Check this original occurrence itself")
                    || prompt.contains("logical field of a successful response")
                    || prompt.contains("make these returned values case insensitive"), "{prompt}");
                "1".into()
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let publication = dir.join("source_messages-json-ir");
    let master = read_json(&publication.join("manifest.json"));
    let spec = read_json(&publication.join(master["messages"]["entity:0"].as_str().unwrap()));
    let records = &spec["message_semantics"];
    assert_eq!(
        records["message_semantic:response:entity:0:decision"]["finding"]["fact"]["kind"],
        "parameter"
    );
    let batch = read_json(&dir.join("generated/manifest.json"));
    let scopes = &batch["messages"]["entity:0"]["scopes"];
    assert_eq!(scopes["response_payload"]["status"], "ready");
    assert_eq!(scopes["payload"]["status"], "blocked");
    assert_eq!(batch["counts"]["generated_artifacts"], 0);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn default_completion_publishes_named_conditional_payload_in_json_master() {
    const DEFINITION: &str = "Program is a current message. Its first field mode is auto or manual. timeout=<int> is required in manual mode and forbidden otherwise.";
    let source = format!("{DEFINITION}\n");
    let (dir, _, output) = run_fixture_with_options(
        "conditional-payload-master",
        &source,
        10,
        false,
        &[],
        &[],
        |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions") {
                json!({"facts":[{"statement": DEFINITION, "segment_id": "S1",
                    "declaration":{"name":"Program","category":"message"}}]})
                .to_string()
            } else if prompt.contains("Find relevant atomic assertions missing") {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("PROPOSED ENTITY DECLARATIONS") {
                entity_review(DEFINITION, "definition")
            } else if prompt.contains("Extract only outgoing logical payload values") {
                r#"{"payload":"complete","fields":[
                    {"id":"mode","at":0,"type":"enumeration","values":["auto","manual"],"optional":false,"evidence":[1]},
                    {"id":"timeout","at":{"name":"timeout","separator":"="},"type":"integer",
                     "optional":true,"condition":{"parameter":"mode","equals":"manual","otherwise":"forbidden"},"evidence":[1]}
                ]}"#.into()
            } else if prompt.contains("Check this original occurrence itself")
                || prompt
                    .contains("Does the cited specification support the proposed logical field")
            {
                "1".into()
            } else if prompt.contains("Check the complete logical payload") {
                r#"{"entailed":true}"#.into()
            } else if prompt.contains("Find one explicitly supported conditional behavioral rule")
                || prompt.contains(
                    "Look only for when a numeric payload value requires immediate execution",
                )
            {
                "null".into()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let root = dir.join("source_messages-json-ir");
    let manifest = read_json(&root.join("manifest.json"));
    let message = read_json(&root.join(manifest["messages"]["entity:0"].as_str().unwrap()));
    let typed = &message["message_semantics"];
    let timeout = &typed["message_semantic:entity:0:timeout"]["finding"];
    assert_eq!(timeout["status"], "model_supported");
    assert_eq!(
        timeout["fact"]["binding"],
        json!({"kind":"key","name":"timeout","separator":"="})
    );
    assert_eq!(
        timeout["fact"]["presence"],
        json!({"kind":"conditional","when":{
            "op":"parameter_equals","parameter":"message_semantic:entity:0:mode",
            "value":{"kind":"text","value":"manual"}
        },"otherwise":"forbidden"})
    );
    assert_eq!(
        typed["message_semantic:entity:0:payload_contract"]["finding"]["status"],
        "model_supported"
    );
    let rust = read_json(&dir.join("generated/manifest.json"));
    assert_eq!(rust["counts"]["generated_artifacts"], 0);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn default_catalogue_reviews_continuation_rows_independently() {
    const SOURCE: &str = concat!(
        "# Controller commands\n\nCommand catalogue\n\n",
        "| Name | Operation |\n| --- | --- |\n| Start | Start the pump. |\n\n",
        "# Controller commands continued\n\nCommand catalogue\n\n",
        "| Name | Operation |\n| --- | --- |\n| Stop | Stop the pump. |\n",
    );
    let (dir, _, output) = run_fixture_with_options(
        "independent-continuation-authority",
        SOURCE,
        7,
        false,
        &[],
        &["--message-calls", "0"],
        |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("Classify the purpose of this exact table")
                && prompt.contains("Controller commands continued")
            {
                r#"{"role":"other"}"#.into()
            } else if prompt.contains("Classify the purpose of this exact table")
                || prompt.contains("Verify the proposed current message catalogue")
            {
                r#"{"role":"catalogue","identifier_column":0}"#.into()
            } else if prompt.contains("matching heading layout or repeated caption elsewhere") {
                assert!(prompt.contains("Stop the pump."));
                r#"{"role":"declaration"}"#.into()
            } else {
                assert!(prompt.contains("Classify the candidate cell"), "{prompt}");
                assert!(prompt.contains("Start the pump."));
                r#"{"role":"declaration"}"#.into()
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let root = dir.join("source_messages-json-ir");
    let manifest = read_json(&root.join("manifest.json"));
    let messages = manifest["messages"].as_object().unwrap();
    assert_eq!(messages.len(), 2);
    for name in ["Start", "Stop"] {
        let entity = format!("entity:{}", SOURCE.find(name).unwrap());
        let message = read_json(&root.join(messages[&entity].as_str().unwrap()));
        assert!(
            message["graph"]["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|node| {
                    node["kind"] == "declaration" && node["alternatives"][0]["name"] == name
                })
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_default_workflow_reaudits_an_apparently_complete_tuple_with_an_omission_clause() {
    check_tuple_reaudit(true, false, false, false);
}

#[test]
fn a_rejected_tuple_correction_still_publishes_the_original_evidence_and_gap() {
    check_tuple_reaudit(false, false, false, false);
}

#[test]
fn the_default_workflow_reaudits_units_even_when_the_omission_default_is_already_correct() {
    check_tuple_reaudit(true, true, false, false);
}

#[test]
fn a_rejected_units_only_review_keeps_the_source_conflict_visible() {
    check_tuple_reaudit(false, true, false, false);
}

#[test]
fn an_epoch_without_an_explicit_scale_does_not_inherit_the_excursion_units() {
    check_tuple_reaudit(true, true, true, false);
}

#[test]
fn rejected_broad_epoch_review_can_recover_from_exact_quantity_and_binding_evidence() {
    check_tuple_reaudit(true, true, true, true);
}

fn check_tuple_reaudit(affirmed: bool, default_known: bool, epochal: bool, focused_epoch: bool) {
    const SOURCE: &str = concat!(
        "# Commands\n\n",
        "| Selector | Description | Count | Fields |\n| --- | --- | --- | --- |\n",
        "| SCAN | The third parameter sets reports. Default rate is zero if not present. ",
        "The first two fields are times in seconds of excursions measured in degrees. | ",
        "3 | float1 start, float2 end, int rate in Hertz |\n",
    );
    let source = if default_known {
        SOURCE
            .replace("Default rate is zero", "Default rate is 0")
            .replace(
                "The first two fields are times in seconds of excursions measured in degrees.",
                if epochal {
                    "The two floating point values represent the times (UTC or GPS epochal) of antenna steering excursions. The excursions are measured in degrees."
                } else {
                    "The two floating point values represent the times in seconds of excursions measured in degrees."
                },
            )
    } else {
        SOURCE.to_owned()
    };
    let (dir, _, output) = run_fixture_with_options(
        &format!("independent-tuple-reaudit-{affirmed}-{default_known}-{epochal}-{focused_epoch}"),
        &source,
        if !default_known {
            18
        } else if focused_epoch {
            17
        } else {
            16
        },
        false,
        &[],
        &[],
        move |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("Classify the candidate cell") {
                r#"{"role":"declaration"}"#.into()
            } else if prompt.contains("identifier_column")
                && prompt.contains("catalogue")
                && !prompt.contains("Interpret the supplied table")
            {
                r#"{"role":"catalogue","identifier_column":0}"#.into()
            } else if prompt.contains("defines the unconditional on-wire message selector") {
                r#"{"column":0,"encoding":"text"}"#.into()
            } else if prompt.contains("Extract only outgoing logical payload values") {
                json!({"payload":"complete","fields":[
                    {"id":"start","at":0,"type":"decimal","unit":"degrees","optional":false,"evidence":[3]},
                    {"id":"end","at":1,"type":"decimal","unit":"degrees","optional":false,"evidence":[3]},
                    {"id":"rate","at":2,"type":"integer","unit":"Hertz","optional":default_known,"default":default_known.then_some(0),"evidence":[3]},
                ]}).to_string()
            } else if prompt
                .contains("Independently verify the proposed default on this one positional field")
            {
                assert!(!default_known);
                assert!(prompt.contains("Default rate is zero if not present"));
                // Decline the isolated change so the existing joint tuple audit is exercised.
                r#"{"entailed":false}"#.into()
            } else if prompt.contains("Independently review these proposed changes to the units") {
                assert!(default_known);
                assert!(prompt.contains("float1 start, float2 end"));
                assert!(prompt.contains(if epochal {
                    "times (UTC or GPS epochal)"
                } else {
                    "times in seconds of excursions measured in degrees"
                }));
                json!({"entailed":affirmed && !focused_epoch}).to_string()
            } else if prompt
                .contains("Review only the dimension and unit of the listed outgoing fields")
            {
                assert!(focused_epoch);
                assert!(prompt.contains("float1 start, float2 end"));
                assert!(prompt.contains("times (UTC or GPS epochal)"));
                assert!(prompt.contains(r#""earlier_unit":"degrees""#));
                r#"{"entailed":true}"#.into()
            } else if prompt.contains("The exact declaration contains a count") {
                assert!(prompt.contains("Previously accepted parameters"));
                r#"{"minimum":2,"units":["seconds","seconds","Hertz"],"defaults":[null,null,0],"evidence":[3]}"#.into()
            } else if prompt.contains("Compare this exact positional tuple") {
                assert!(prompt.contains("Default rate is zero if not present"));
                if affirmed { "1".into() } else { "2".into() }
            } else if prompt.contains("Check this original occurrence itself")
                || prompt.contains("Does the candidate source passage define the selected message")
                || prompt
                    .contains("Does the cited specification support the proposed logical field")
                || prompt.contains("Audit this individual logical numeric field")
            {
                "1".into()
            } else if prompt.contains("Check the complete logical payload") {
                r#"{"entailed":true}"#.into()
            } else if [
                "Interpret the supplied table",
                "Compare a technical source excerpt",
                "Find one explicitly supported conditional behavioral rule",
                "Look only for when a numeric payload value requires immediate execution",
            ]
            .iter()
            .any(|part| prompt.contains(part))
            {
                "null".into()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let publication = dir.join("source_messages-json-ir");
    let master = read_json(&publication.join("manifest.json"));
    let files = master["messages"].as_object().unwrap();
    assert_eq!(files.len(), 1);
    let (entity, file) = files.iter().next().unwrap();
    let message = read_json(&publication.join(file.as_str().unwrap()));
    let fact = |field: &str| {
        &message["message_semantics"][format!("message_semantic:{entity}:{field}")]["finding"]["fact"]
    };
    for field in ["start", "end"] {
        assert_eq!(
            fact(field)["unit"],
            if affirmed {
                if epochal {
                    Value::Null
                } else {
                    json!("seconds")
                }
            } else {
                json!("degrees")
            }
        );
        if default_known {
            let id = format!("message_semantic:{entity}:{field}");
            let quantity = &message["message_semantics"][format!("{id}:source_time_quantity")];
            assert_eq!(quantity["finding"]["status"], "structural");
            let mut expected = json!({"kind":"time_quantity","parameter":id,"epoch_based":epochal});
            if epochal {
                expected["source_reference"] = json!("UTC or GPS epochal");
            }
            assert_eq!(quantity["finding"]["fact"], expected);
            assert_eq!(quantity["evidence"].as_array().unwrap().len(), 2);
        }
    }
    let report = read_json(&dir.join("generated/manifest.json"));
    assert_eq!(
        report["counts"]["complete_directional_payload_contracts"],
        usize::from(affirmed)
    );
    assert_eq!(
        report["counts"]["epoch_time_parameters_without_unit"],
        if epochal && affirmed { 2 } else { 0 }
    );
    if epochal && affirmed && !focused_epoch {
        let path = dir.join("archived-time-ir.json");
        let mut ir = read_json(&dir.join("audit.json.semantic-ir.json"));
        let quantity = format!("message_semantic:{entity}:start:source_time_quantity");
        for (reference, accepted) in [(None, true), (Some("invented reference"), false)] {
            let fact = ir["message_semantics"][&quantity]["finding"]["fact"]
                .as_object_mut()
                .unwrap();
            fact.remove("source_reference");
            if let Some(reference) = reference {
                fact.insert("source_reference".into(), json!(reference));
            }
            fs::write(&path, serde_json::to_vec(&ir).unwrap()).unwrap();
            let publish = Command::new(env!("CARGO_BIN_EXE_aifix_message_context"))
                .current_dir(&dir)
                .args([
                    "--batch-json",
                    "source.md",
                    "archived-time-ir.json",
                    if accepted {
                        "legacy-master"
                    } else {
                        "invalid-master"
                    },
                ])
                .output()
                .unwrap();
            assert_eq!(publish.status.success(), accepted, "{publish:?}");
        }
    }
    if affirmed {
        assert_eq!(fact("rate")["default"], json!({"kind":"integer","value":0}));
        assert_eq!(fact("rate")["presence"]["kind"], "optional");
        let checkpoint = read_json(&dir.join("source_messages.v10.checkpoint.json"));
        assert!(
            checkpoint["message_formalization_reviews"]
                .as_object()
                .unwrap()
                .keys()
                .any(|id| id.starts_with(&format!("superseded_automatic_review:{entity}:")))
        );
        if focused_epoch {
            let attempts = &checkpoint["message_completion_attempts"];
            assert_eq!(
                attempts[format!("source_unit_review:{entity}")]["outcome"]["status"],
                "exhausted"
            );
            assert_eq!(
                attempts[format!("source_epoch_unit_review:{entity}")]["outcome"]["status"],
                "admitted"
            );
        }
    } else if default_known {
        assert_eq!(fact("rate")["default"], json!({"kind":"integer","value":0}));
        let finding =
            &message["message_semantics"][format!("message_semantic:{entity}:source_unit_issue")];
        assert_eq!(finding["evidence"].as_array().unwrap().len(), 2);
        assert!(
            finding["finding"]["issue"]
                .as_str()
                .unwrap()
                .contains("angular units")
        );
    } else {
        assert!(fact("rate")["default"].is_null());
        let finding = &message["message_semantics"]
            [format!("message_semantic:{entity}:source_payload_issue")];
        assert!(!finding["evidence"].as_array().unwrap().is_empty());
        assert!(
            finding["finding"]["issue"]
                .as_str()
                .unwrap()
                .contains("positional default: {2}")
        );
        assert_eq!(report["counts"]["generated_artifacts"], 0);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_default_workflow_binds_an_exact_catalogue_role_without_a_per_message_wire_review() {
    check_catalogue_text_codec(false, false, false, CatalogueCase::Regular);
}

#[test]
fn a_recovered_packed_key_is_generated_and_verified_from_its_exact_cell_witnesses() {
    check_catalogue_text_codec(true, false, false, CatalogueCase::Regular);
}

#[test]
fn a_continued_catalogue_caption_preserves_the_abbreviated_selector_role() {
    check_catalogue_text_codec(false, true, false, CatalogueCase::Regular);
}

#[test]
fn a_named_field_proposal_can_cite_the_description_using_an_independent_wire_binding() {
    check_catalogue_text_codec(true, false, true, CatalogueCase::Regular);
}

#[test]
fn an_explicit_receive_rejection_example_withholds_a_source_inconsistent_codec() {
    check_catalogue_text_codec(true, false, false, CatalogueCase::RejectedExample);
}

#[test]
fn an_independent_inventory_recovers_a_message_from_a_rejected_table_through_publication() {
    check_catalogue_text_codec(false, false, false, CatalogueCase::RejectedTable);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CatalogueCase {
    Regular,
    RejectedExample,
    RejectedTable,
}

fn check_catalogue_text_codec(
    mixed: bool,
    continued: bool,
    description_only: bool,
    case: CatalogueCase,
) {
    let rejected_example = case == CatalogueCase::RejectedExample;
    const SOURCE: &str = concat!(
        "## Framing\nASCII messages terminate in LF. Comments are prohibited. The first field is a message type, a single alphabetic character. One or more separators delimit fields. Trailing separators are optional.\n\n",
        "## Grammar\n```\n",
        "<message>::=<selector><fields><optional_spacing>\n",
        "<fields>::=''|<spacing><integer><fields>\n<optional_spacing>::=''|<spacing>\n",
        "<spacing>::=<separator>|<separator><spacing>\n<separator>::=' '|'\\t'\n",
        "<integer>::='-'<digits>|<digits>\n<digits>::=<digit>|<digit><digits>\n",
        "<digit>::='0'|'1'|'2'|'3'|'4'|'5'|'6'|'7'|'8'|'9'\n```\n\n",
        "## Receive rules\nThe receiver must reject unexpected trailing fields and messages with missing required fields.\n\n",
        "## Message Types, Sender (Control)\n| Type | Definition |\n| --- | --- |\n",
        "| M | Measure report with no parameters |\n\n",
        "## Valid wire frame examples\n\n```text\nM\n```\n",
    );
    let source = if mixed {
        SOURCE
            .replace(
                "<fields>::=''|<spacing><integer><fields>",
                "<fields>::=''|<spacing><parameter><fields>\n<parameter>::=<integer>|<assignment>\n<assignment>::='gateTime='<integer>",
            )
            .replace(
                "| Type | Definition |\n| --- | --- |\n| M | Measure report with no parameters |",
                "| Type | Definition | Fields |\n| --- | --- | --- |\n| M | Measure report with required integer status flags and active channel index. Optional delay (gateTime). | int status_flagsint active_channel_indexgateTime=<int seconds> |",
            )
            .replace("\nM\n```", "\nM -1 4 gateTime=5\n```")
    } else {
        SOURCE.to_owned()
    };
    let source = if continued {
        source.replace(
            "## Message Types, Sender (Control)\n",
            "## Previously unassigned range\n\nTable 1-3. Message Types, Sender (Control) (continued)\n\n",
        )
    } else {
        source
    };
    let source = if rejected_example {
        source
            + "\n## Wire frame bodies rejected by the receiver\n\n```text\nM -1 4 gateTime=-5\n```\n"
    } else {
        source
    };
    let (dir, _, output) = run_fixture_with_options(
        &format!(
            "exact-catalogue-role-to-verified-codec-{mixed}-{continued}-{description_only}-{case:?}"
        ),
        &source,
        if mixed {
            24
        } else if case == CatalogueCase::RejectedTable {
            15
        } else {
            16
        },
        false,
        &[],
        &[],
        move |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("Independently review this original occurrence.") {
                assert_eq!(case, CatalogueCase::RejectedTable);
                assert!(prompt.contains("Measure report with no parameters"));
                assert!(prompt.contains(r#""proposed_name":"M""#));
                r#"{"role":"operative_row","name":"M"}"#.into()
            } else if prompt.contains("Classify the candidate cell") {
                r#"{"role":"declaration"}"#.into()
            } else if prompt.contains("identifier_column")
                && prompt.contains("catalogue")
                && !prompt.contains("Interpret the supplied table")
            {
                if case == CatalogueCase::RejectedTable {
                    r#"{"role":"other"}"#.into()
                } else {
                    r#"{"role":"catalogue","identifier_column":0}"#.into()
                }
            } else if prompt.contains("Extract only outgoing logical payload values") {
                if mixed {
                    let context = prompt
                        .lines()
                        .find(|line| line.starts_with("{\"numbered_excerpts\""))
                        .map(|line| serde_json::from_str::<Value>(line).unwrap())
                        .unwrap();
                    let number = context["numbered_excerpts"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|excerpt| {
                            excerpt["text"]
                                .as_str()
                                .is_some_and(|text| text.starts_with("| M |"))
                        })
                        .map(|excerpt| excerpt["n"].clone())
                        .unwrap();
                    json!({"payload":"complete","fields":[
                        {"id":"status_flags","at":0,"type":"integer","optional":false,"evidence":[number]},
                        {"id":"active_channel_index","at":1,"type":"integer","optional":false,"evidence":[number]},
                    ]}).to_string()
                } else {
                    r#"{"payload":"empty","fields":[]}"#.into()
                }
            } else if prompt.contains("Extract only the supplied exact case-sensitive key") {
                assert!(mixed);
                assert!(prompt.contains(r#"Exact requested key: "gateTime""#));
                let context = prompt
                    .lines()
                    .find(|line| line.starts_with("{\"numbered_excerpts\""))
                    .map(|line| serde_json::from_str::<Value>(line).unwrap())
                    .unwrap();
                let evidence = context["numbered_excerpts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|excerpt| {
                        excerpt["text"].as_str().is_some_and(|text| {
                            text.starts_with("Measure report")
                                || (!description_only && text.starts_with("int status_flagsint"))
                        })
                    })
                    .map(|excerpt| excerpt["n"].clone())
                    .collect::<Vec<_>>();
                assert_eq!(evidence.len(), if description_only { 1 } else { 2 });
                json!({"id":"delay","at":{"name":"gateTime","separator":"="},
                    "type":"integer","unit":"seconds","optional":true,"evidence":evidence})
                .to_string()
            } else if prompt.contains("Read the original prose for shared text message framing") {
                r#"{"encoding":"ASCII","delimiters":["\n"],"comment_prefix":null,"evidence":[1,2]}"#
                    .into()
            } else if prompt.contains("Find the permitted whitespace or delimiters") {
                r#"{"rule":"separator","tokens":[],"evidence":[2]}"#.into()
            } else if prompt.contains("Read the ordinary text message body and comment productions")
            {
                r#"{"layout":"selector_then_delimited_fields","comment":"no_comment","evidence":[1,2]}"#.into()
            } else if prompt.contains("What is the lexical form of an integer field") {
                "signed_decimal".into()
            } else if prompt.contains("Only classify the receive policy") {
                r#"{"tail":"reject","short":"reject","evidence":[3]}"#.into()
            } else if prompt.contains("Check this original occurrence itself")
                || prompt.contains("Does the candidate source passage define the selected message")
                || prompt
                    .contains("Does the cited specification support the proposed logical field")
            {
                "1".into()
            } else if [
                "Check the complete logical payload",
                "Audit the shared framing",
                "Audit every non-null proposed fact",
                "Independently verify the proposed framing property",
                "Independently verify the proposed encoding",
                "Independently verify the proposed single named field",
                "Independently verify that the supplied already reviewed fields exhaust",
            ]
            .iter()
            .any(|cue| prompt.contains(cue))
            {
                r#"{"entailed":true}"#.into()
            } else if [
                "Interpret the supplied table",
                "Compare a technical source excerpt",
                "defines the unconditional on-wire message selector",
                "Find one explicitly supported conditional behavioral rule",
                "Look only for when a numeric payload value requires immediate execution",
            ]
            .iter()
            .any(|cue| prompt.contains(cue))
            {
                "null".into()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let manifest = read_json(&dir.join("generated/manifest.json"));
    assert_eq!(
        manifest["counts"]["generated_artifacts"],
        usize::from(!rejected_example)
    );
    assert_eq!(
        manifest["counts"]["independently_verified_scopes"],
        usize::from(!rejected_example)
    );
    assert_eq!(
        manifest["completion"]["source_grounded_repairs"]["propagated_text_selectors"],
        1
    );
    let entry = manifest["messages"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap();
    let codec = &entry["scopes"]["text_frame_codec"];
    if rejected_example {
        assert_eq!(codec["independent_verification"], "behavior_failed");
        assert_eq!(manifest["counts"]["failed_verification_scopes"], 1);
        assert!(codec["artifact"].is_null());
        assert!(codec["diagnostic_artifact"]["file"].is_string());
        assert_eq!(codec["source_example_spans"].as_array().unwrap().len(), 2);
    } else {
        assert_eq!(codec["independent_verification"], "verified");
    }
    if case == CatalogueCase::RejectedTable {
        let plan = read_json(&dir.join("audit.json.source-plan.json"));
        let occurrence = plan["source_occurrences"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["source"]["token"] == "M" && r["outcome"] == "represented")
            .unwrap();
        assert_eq!(occurrence["focused_reviews"].as_array().unwrap().len(), 1);
        let id = occurrence["matched_entities"][0].as_str().unwrap();
        assert_eq!(manifest["messages"][id]["names"], json!(["M"]));
        let master = dir.join("source_messages-json-ir");
        let index = read_json(&master.join("manifest.json"));
        let global = read_json(&master.join(index["semantic_ir"].as_str().unwrap()));
        let component = read_json(&master.join(index["messages"][id].as_str().unwrap()));
        assert_eq!(component["id"], id);
        for property in ["operative", "payload_contract"] {
            let key = format!("message_semantic:{id}:{property}");
            let record = &component["message_semantics"][&key];
            assert_eq!(
                record["finding"]["fact"]["message"],
                format!("message_semantic:{id}")
            );
            assert_eq!(global["message_semantics"][&key], *record);
        }
    }
    let example = &codec["source_example_spans"][0];
    let span =
        example["start"].as_u64().unwrap() as usize..example["end"].as_u64().unwrap() as usize;
    assert_eq!(&source[span], if mixed { "M -1 4 gateTime=5" } else { "M" });
    if mixed {
        assert_eq!(manifest["counts"]["typed_parameter_records"], 3);
        assert_eq!(
            manifest["completion"]["source_grounded_repairs"]["composed_payloads"],
            1
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_source_minimum_blocks_an_independently_reviewed_all_optional_contract() {
    check_required_payload_count(PresenceCase::Rejected);
}

#[test]
fn the_default_workflow_repairs_required_presence_without_changing_incoming_tolerance() {
    check_required_payload_count(PresenceCase::Repaired);
}

#[test]
fn a_count_repair_cannot_make_an_explicitly_optional_key_required() {
    check_required_payload_count(PresenceCase::WrongKey);
}

#[test]
fn a_malformed_internal_id_proposal_can_recover_from_the_owned_field_partition() {
    check_required_payload_count(PresenceCase::Malformed);
}

#[test]
fn online_checkpoint_continuation_repairs_the_contract_after_a_call_limit() {
    check_required_payload_count(PresenceCase::Continuation);
}

#[test]
fn presence_can_be_repaired_before_the_independent_coverage_review() {
    check_required_payload_count(PresenceCase::Partial);
}

#[test]
fn rejected_internal_ids_on_partial_fields_do_not_bypass_the_whole_layout_review() {
    check_required_payload_count(PresenceCase::PartialMalformed);
}

#[test]
fn a_rejected_count_repair_can_recover_from_two_original_presence_columns() {
    check_required_payload_count(PresenceCase::PartitionAfterRejection);
}

#[test]
fn an_unclear_partition_after_rejection_keeps_the_codec_blocked() {
    check_required_payload_count(PresenceCase::PartitionUnclear);
}

#[test]
fn an_explicitly_optional_key_can_recover_correct_presence_and_count() {
    check_required_payload_count(PresenceCase::Optional);
}

#[test]
fn offline_replay_withholds_wire_reviews_when_their_local_semantic_context_is_stale() {
    check_required_payload_count(PresenceCase::StaleReplay);
}

#[test]
fn an_explicit_choice_group_is_published_and_a_flat_all_optional_codec_is_withheld() {
    check_required_payload_count(PresenceCase::ChoiceGroup);
}

#[test]
fn d9_partial_named_payload_keeps_the_timing_rule_when_its_operand_gains_a_unit() {
    check_epoch_recovery(false, true);
}

#[test]
fn d8_completed_named_payload_rechecks_its_unit_and_preserves_a_rejected_repair() {
    check_epoch_recovery(true, true);
    check_epoch_recovery(true, false);
}

fn check_epoch_recovery(complete: bool, accepted: bool) {
    const TIMING: &str =
        "If the time is omitted or earlier than the current clock, execute immediately.";
    let source = format!(
        concat!(
            "## Framing\nASCII messages terminate in LF. Comments are prohibited. The first field is a message type, a single alphabetic character. One or more separators delimit fields. Trailing separators are optional.\n\n",
            "## Grammar\n```\n<message>::=<selector><fields><optional_spacing>\n",
            "<fields>::=''|<spacing><parameter><fields>\n<parameter>::=<integer>|<assignment>\n",
            "<assignment>::='state='<integer>|'deadline='<integer>\n<optional_spacing>::=''|<spacing>\n",
            "<spacing>::=<separator>|<separator><spacing>\n<separator>::=' '|'\\t'\n",
            "<integer>::='-'<digits>|<digits>\n<digits>::=<digit>|<digit><digits>\n",
            "<digit>::='0'|'1'|'2'|'3'|'4'|'5'|'6'|'7'|'8'|'9'\n```\n\n",
            "## Receive rules\nThe receiver must reject unexpected trailing fields. It must continue operating when a message has too few fields, without a replacement value.\n\n",
            "## Message Types, Sender (Control)\n| Type | Definition | Parameter Count | Fields |\n| --- | --- | --- | --- |\n",
            "| U | Set output state. The state is required on transmission. 0 disables and 1 enables the output. (Optional key-value format parameters) Execution time (deadline) Time, in seconds since the Station epoch, at which this command is expected to complete. {} | 1(minimum) | state=where 0 disables or 1 enables (optional) deadline=<int Station seconds> |\n\n",
            "## Valid wire frame examples\n\n```text\nU state=1\n```\n",
        ),
        TIMING
    );
    let entity = format!("entity:{}", source.find("| U |").unwrap() + 2);
    let (dir, mut command, output) = run_fixture_with_options(
        &format!("paired-epoch-{complete}-{accepted}"),
        &source,
        21,
        false,
        &[],
        &[],
        move |_, prompt| {
            let citation = || {
                let context: Value = serde_json::from_str(
                    prompt
                        .lines()
                        .find(|line| line.starts_with("{\"numbered_excerpts\""))
                        .unwrap(),
                )
                .unwrap();
                context["numbered_excerpts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|item| item["text"].as_str().unwrap().starts_with("| U |"))
                    .unwrap()["n"]
                    .clone()
            };
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("Classify the candidate cell") {
                r#"{"role":"declaration"}"#.into()
            } else if prompt.contains("identifier_column")
                && prompt.contains("catalogue")
                && !prompt.contains("Interpret the supplied table")
            {
                r#"{"role":"catalogue","identifier_column":0}"#.into()
            } else if prompt.contains("Extract only outgoing logical payload values") {
                let n = citation();
                json!({"payload":if complete {"complete"} else {"partial"},"fields":[
                    {"id":"state","at":{"name":"state","separator":"="},"type":"enumeration","values":[0,1],"optional":false,"evidence":[n]},
                    {"id":"deadline","at":{"name":"deadline","separator":"="},"type":"integer","optional":true,"evidence":[n]},
                ]}).to_string()
            } else if prompt.contains("Find one explicitly supported conditional behavioral rule")
                || prompt.contains(
                    "Look only for when a numeric payload value requires immediate execution",
                )
            {
                json!({"id":"execute","parameter":"deadline","before_context":"clock","absent":true,
                    "modality":"must","effect":"execute_immediately","witness":TIMING,"evidence":[citation()]}).to_string()
            } else if prompt
                .contains("Independently verify the proposed unit of this one named wire operand")
            {
                assert!(prompt.contains("Existing comparison with its operand's scale"));
                assert!(prompt.contains("seconds since the Station epoch"));
                json!({"entailed":accepted}).to_string()
            } else if prompt.contains("Read the original prose for shared text message framing") {
                r#"{"encoding":"ASCII","delimiters":["\n"],"comment_prefix":null,"evidence":[1,2]}"#
                    .into()
            } else if prompt.contains("Find the permitted whitespace or delimiters") {
                r#"{"rule":"separator","tokens":[],"evidence":[2]}"#.into()
            } else if prompt.contains("Read the ordinary text message body and comment productions")
            {
                r#"{"layout":"selector_then_delimited_fields","comment":"no_comment","evidence":[1,2]}"#.into()
            } else if prompt.contains("What is the lexical form of an integer field") {
                "signed_decimal".into()
            } else if prompt.contains("Only classify the receive policy") {
                r#"{"tail":"reject","short":"continue_without_value","evidence":[3]}"#.into()
            } else if [
                "Check this original occurrence itself",
                "Does the candidate source passage define the selected message",
                "Does the cited specification support the proposed logical field",
            ]
            .iter()
            .any(|cue| prompt.contains(cue))
            {
                "1".into()
            } else if [
                "Check the complete logical payload",
                "Audit the shared framing",
                "Audit every non-null proposed fact",
                "Independently verify the proposed framing property",
                "Independently verify the proposed encoding",
                "Compare the proposed behavior to the original source",
                "Independently verify that the supplied already reviewed fields exhaust",
            ]
            .iter()
            .any(|cue| prompt.contains(cue))
            {
                r#"{"entailed":true}"#.into()
            } else {
                "null".into()
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    let generated = read_json(&dir.join("generated/manifest.json"));
    let attempts = &generated["completion"]["attempts"];
    let attempt = &attempts[format!("source_named_epoch_unit:message_semantic:{entity}:deadline")];
    assert_eq!(
        attempt["outcome"]["status"],
        if accepted { "admitted" } else { "exhausted" }
    );
    let published = dir.join("source_messages-json-ir");
    let index = read_json(&published.join("manifest.json"));
    let component = read_json(&published.join(index["messages"][&entity].as_str().unwrap()));
    let records = &component["message_semantics"];
    let unit = if accepted {
        json!("seconds since the Station epoch")
    } else {
        Value::Null
    };
    assert_eq!(
        records[format!("message_semantic:{entity}:deadline")]["finding"]["fact"]["unit"],
        unit
    );
    let condition = &records[format!("message_semantic:{entity}:rule:execute")]["finding"]["fact"]
        ["applicability"]["predicate"];
    assert_eq!(condition["terms"][0]["op"], "absent");
    assert_eq!(condition["terms"][1]["context"], "clock");
    assert_eq!(condition["terms"][1]["unit"], unit);
    let scope = &generated["messages"][&entity]["scopes"]["text_frame_codec"];
    assert_eq!(scope["independent_verification"], "verified");
    let artifact = dir
        .join("generated")
        .join(scope["artifact"]["file"].as_str().unwrap());
    let oracle = format!(
        r#"
#[path = {artifact:?}]
mod codec;
fn main() {{
    let omitted = codec::Message::parse(b"U state=1\n").unwrap();
    assert_eq!(omitted.canonical_wire().as_deref(), Some("U state=1\n"));
    let zero = codec::Message::from_fields(["state=1", "deadline=0"]).unwrap();
    assert_eq!(zero.canonical_wire().as_deref(), Some("U deadline=0 state=1\n"));
    assert!(codec::Message::from_fields(["deadline=0"]).is_err());
    assert!(codec::Message::parse(b"U state=1 deadline=invalid\n").is_err());
    assert!(codec::Message::parse(b"U\n").unwrap().canonical_wire().is_none());
}}"#
    );
    fs::write(dir.join("oracle.rs"), oracle).unwrap();
    let compiled = Command::new("rustc")
        .current_dir(&dir)
        .args(["--edition=2024", "oracle.rs", "-o", "source-oracle"])
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    assert!(
        Command::new(dir.join("source-oracle"))
            .status()
            .unwrap()
            .success()
    );

    let checkpoint = dir.join("source_messages.v10.checkpoint.json");
    let saved_checkpoint = fs::read(&checkpoint).unwrap();
    let message = published.join(index["messages"][&entity].as_str().unwrap());
    let saved_message = fs::read(&message).unwrap();
    let repeated = command
        .env("AIFIX_IDENTITY_REPLAY", "1")
        .env("AIFIX_OFFLINE_REPLAY", "1")
        .output()
        .unwrap();
    assert!(repeated.status.success(), "{repeated:?}");
    assert_eq!(fs::read(checkpoint).unwrap(), saved_checkpoint);
    assert_eq!(fs::read(message).unwrap(), saved_message);
    fs::remove_dir_all(dir).unwrap();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PresenceCase {
    ChoiceGroup,
    Rejected,
    Repaired,
    WrongKey,
    Malformed,
    PartialMalformed,
    PartitionAfterRejection,
    PartitionUnclear,
    Continuation,
    Partial,
    Optional,
    StaleReplay,
}

fn check_required_payload_count(case: PresenceCase) {
    const SOURCE: &str = concat!(
        "## Framing\nASCII messages terminate in LF. Comments are prohibited. The first field is a message type, a single alphabetic character. One or more separators delimit fields. Trailing separators are optional.\n\n",
        "## Grammar\n```\n<message>::=<selector><fields><optional_spacing>\n",
        "<fields>::=''|<spacing><parameter><fields>\n<parameter>::=<integer>|<assignment>\n",
        "<assignment>::='state='<integer>|'delay='<integer>\n<optional_spacing>::=''|<spacing>\n",
        "<spacing>::=<separator>|<separator><spacing>\n<separator>::=' '|'\\t'\n",
        "<integer>::='-'<digits>|<digits>\n<digits>::=<digit>|<digit><digits>\n",
        "<digit>::='0'|'1'|'2'|'3'|'4'|'5'|'6'|'7'|'8'|'9'\n```\n\n",
        "## Receive rules\nThe receiver must reject unexpected trailing fields. It must continue operating when a message has too few fields, without a replacement value.\n\n",
        "## Message Types, Sender (Control)\n| Type | Definition | Parameter Count | Fields |\n| --- | --- | --- | --- |\n",
        "| U | Set output state. The state is required on transmission. 0 disables and 1 enables the output. Delay is optional. | 1(minimum) | state=where 0 disables or 1 enables (optional) delay=<integer> |\n\n",
        "## Valid wire frame examples\n\n```text\nU state=1\n```\n",
    );
    let partition_review = matches!(
        case,
        PresenceCase::PartitionAfterRejection | PresenceCase::PartitionUnclear
    );
    let source = if case == PresenceCase::ChoiceGroup {
        SOURCE.replace("Set output state. The state is required on transmission. 0 disables and 1 enables the output. Delay is optional.","Exactly one of state or delay must be present.").replace(" (optional) delay="," delay=")
    } else if partition_review {
        SOURCE.replace(
            "Set output state. The state is required on transmission. 0 disables and 1 enables the output. Delay is optional.",
            "Output state (state) The state is required on transmission. 0 disables and 1 enables the output. (Optional key-value format parameters) Delay (delay) Set the delay if needed.",
        )
    } else {
        SOURCE.to_owned()
    };
    let entity = format!("entity:{}", source.find("| U |").unwrap() + 2);
    let field_id = format!("message_semantic:{entity}:state");
    let affirmed = !matches!(
        case,
        PresenceCase::Rejected
            | PresenceCase::WrongKey
            | PresenceCase::ChoiceGroup
            | PresenceCase::PartitionUnclear
    );
    let continue_online = case == PresenceCase::Continuation;
    let requested = if case == PresenceCase::WrongKey {
        format!("message_semantic:{entity}:delay")
    } else {
        field_id.clone()
    };
    let resume_requested = requested.clone();
    let (dir, mut first, output) = run_fixture_with_options(
        &format!("required-source-count-{case:?}"),
        &source,
        match case {
            PresenceCase::ChoiceGroup => 20,
            PresenceCase::Continuation => 20,
            PresenceCase::Optional => 21,
            PresenceCase::Partial => 22,
            PresenceCase::PartitionAfterRejection | PresenceCase::PartitionUnclear => 23,
            _ => 22,
        },
        false,
        &[],
        if continue_online {
            &["--message-calls", "15"]
        } else {
            &[]
        },
        move |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                r#"{"facts":[]}"#.into()
            } else if prompt.contains("Classify the candidate cell") {
                r#"{"role":"declaration"}"#.into()
            } else if prompt.contains("identifier_column")
                && prompt.contains("catalogue")
                && !prompt.contains("Interpret the supplied table")
            {
                r#"{"role":"catalogue","identifier_column":0}"#.into()
            } else if prompt.contains("Extract only outgoing logical payload values") {
                let context: Value = serde_json::from_str(
                    prompt
                        .lines()
                        .find(|line| line.starts_with("{\"numbered_excerpts\""))
                        .unwrap(),
                )
                .unwrap();
                let number = context["numbered_excerpts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|excerpt| {
                        excerpt["text"]
                            .as_str()
                            .is_some_and(|text| text.starts_with("| U |"))
                    })
                    .unwrap()["n"]
                    .clone();
                json!({"payload":if matches!(case,PresenceCase::Partial|PresenceCase::PartialMalformed) { "partial" } else { "complete" },"fields":[
                    {"id":"state","at":{"name":"state","separator":"="},"type":"enumeration","values":[0,1],"optional":case != PresenceCase::Optional,"evidence":[number]},
                    {"id":"delay","at":{"name":"delay","separator":"="},"type":"integer","optional":case != PresenceCase::Optional,"evidence":[number]},
                ]}).to_string()
            } else if prompt.contains("Independently verify the explicit presence marker for this exact named outgoing field") {
                assert_eq!(case, PresenceCase::Optional);
                assert!(prompt.contains("(optional) delay="));
                r#"{"entailed":true}"#.into()
            } else if prompt.contains("Independently verify that the supplied already reviewed fields exhaust") {
                assert!(matches!(case, PresenceCase::Partial|PresenceCase::PartialMalformed));
                assert!(prompt.contains(r#""minimum":1"#));
                r#"{"entailed":true}"#.into()
            } else if prompt.contains("The original document gives an outgoing payload count") {
                assert!(prompt.contains("1(minimum)"));
                if matches!(case,PresenceCase::Malformed|PresenceCase::PartialMalformed) {
                    return r#"{"required_keys":["state"]}"#.into();
                }
                json!({"required":[requested]}).to_string()
            } else if prompt.contains("Independently decide whether the original outgoing declaration requires the proposed literal keys") {
                assert!(matches!(case, PresenceCase::WrongKey | PresenceCase::Malformed | PresenceCase::PartialMalformed));
                assert!(prompt.contains(r#""proposed_required_keys":["state"]"#));
                assert!(prompt.contains(r#""explicit_optional_keys":["delay"]"#));
                json!({"entailed":matches!(case,PresenceCase::Malformed|PresenceCase::PartialMalformed)}).to_string()
            } else if prompt.contains(
                "Independently verify the proposed repair to outgoing required field presence",
            ) {
                assert!(prompt.contains("The state is required on transmission"));
                json!({"entailed":affirmed && !partition_review}).to_string()
            } else if prompt.contains("Classify the outgoing construction rule using the two original source columns") {
                assert!(partition_review);
                let columns: Value = serde_json::from_str(prompt.lines().find(|line| line.starts_with("{\"columns\":" )).unwrap()).unwrap();
                assert!(columns["columns"]["descriptions"]["before"].as_str().unwrap().contains("(state)"));
                assert!(columns["columns"]["wire_list"]["after"].as_str().unwrap().contains("delay="));
                if affirmed { "1" } else { "3" }.into()
            } else if prompt.contains("Read the original prose for shared text message framing") {
                r#"{"encoding":"ASCII","delimiters":["\n"],"comment_prefix":null,"evidence":[1,2]}"#
                    .into()
            } else if prompt.contains("Find the permitted whitespace or delimiters") {
                r#"{"rule":"separator","tokens":[],"evidence":[2]}"#.into()
            } else if prompt.contains("Read the ordinary text message body and comment productions")
            {
                r#"{"layout":"selector_then_delimited_fields","comment":"no_comment","evidence":[1,2]}"#.into()
            } else if prompt.contains("What is the lexical form of an integer field") {
                "signed_decimal".into()
            } else if prompt.contains("Only classify the receive policy") {
                r#"{"tail":"reject","short":"continue_without_value","evidence":[3]}"#.into()
            } else if [
                "Check this original occurrence itself",
                "Does the candidate source passage define the selected message",
                "Does the cited specification support the proposed logical field",
            ]
            .iter()
            .any(|cue| prompt.contains(cue))
            {
                "1".into()
            } else if [
                "Check the complete logical payload",
                "Audit the shared framing",
                "Audit every non-null proposed fact",
                "Independently verify the proposed framing property",
                "Independently verify the proposed encoding",
            ]
            .iter()
            .any(|cue| prompt.contains(cue))
            {
                r#"{"entailed":true}"#.into()
            } else if [
                "Interpret the supplied table",
                "Compare a technical source excerpt",
                "defines the unconditional on-wire message selector",
                "Find one explicitly supported conditional behavioral rule",
                "Look for a request whose outgoing field selects a new setting",
                "Look only for when a numeric payload value requires immediate execution",
            ]
            .iter()
            .any(|cue| prompt.contains(cue))
            {
                "null".into()
            } else {
                panic!("unexpected fixture request {prompt}");
            }
        },
    );
    assert!(output.status.success(), "{output:?}");
    if continue_online {
        let before = read_json(&dir.join("generated/manifest.json"));
        assert_eq!(before["counts"]["source_cardinality_conflicts"], 1);
        assert_eq!(before["counts"]["generated_artifacts"], 0);
        assert_eq!(
            before["completion"]["termination"]["kind"],
            "inference_budget_exhausted"
        );
        let (endpoint, worker) = serve_fixture(2, move |call, prompt| match call {
            0 => {
                assert!(prompt.contains("The original document gives an outgoing payload count"));
                json!({"required":[resume_requested]}).to_string()
            }
            1 => {
                assert!(prompt.contains(
                    "Independently verify the proposed repair to outgoing required field presence"
                ));
                r#"{"entailed":true}"#.into()
            }
            _ => panic!("unexpected continuation request"),
        });
        let config_path = dir.join("config/config.json");
        let mut config = read_json(&config_path);
        config["providerlist"][0]["endpoint"] = json!(endpoint);
        fs::write(config_path, serde_json::to_vec(&config).unwrap()).unwrap();
        let args = first.get_args().collect::<Vec<_>>();
        let mut resumed = Command::new(first.get_program());
        resumed.current_dir(&dir).args(&args[..args.len() - 2]);
        for (key, value) in first.get_envs() {
            if let Some(value) = value {
                resumed.env(key, value);
            } else {
                resumed.env_remove(key);
            }
        }
        let output = resumed.output().unwrap();
        worker.join().unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("RESUME at chunk"));
        assert_eq!(fs::read_to_string(dir.join("source.md")).unwrap(), SOURCE);
    }
    let batch = read_json(&dir.join("generated/manifest.json"));
    if partition_review {
        let attempts = &batch["completion"]["attempts"];
        assert_eq!(
            attempts[format!("source_cardinality_audit:{entity}")]["outcome"]["reason"],
            "independent_payload_review_rejected"
        );
        let partition = &attempts[format!("source_presence_marker_scope:{entity}")]["outcome"];
        if affirmed {
            assert_eq!(partition["status"], "admitted");
        } else {
            assert_eq!(partition["reason"], "source_primary_membership_unclear");
        }
    }
    assert_eq!(
        batch["counts"]["source_cardinality_conflicts"],
        usize::from(!affirmed)
    );
    let termination = &batch["completion"]["termination"];
    let requirements = &batch["completion"]["message_outcomes"][&entity]["operative_requirements"];
    assert_eq!(requirements["operative_declaration"], "resolved");
    assert_eq!(requirements["wire_selector"], "resolved");
    assert_eq!(
        requirements["outgoing_payload"],
        if affirmed { "resolved" } else { "conflicting" }
    );
    assert_eq!(
        termination["tracked_requirement_state"],
        if affirmed {
            "tracked_operative_requirements_resolved"
        } else {
            "open_requirements"
        }
    );
    assert_eq!(
        termination["message_findings_by_state"]["source_cardinality_disagreement"]
            .as_u64()
            .unwrap_or_default(),
        u64::from(!affirmed)
    );
    let scope = &batch["messages"][&entity]["scopes"]["text_frame_codec"];
    let publication = dir.join("source_messages-json-ir");
    let master = read_json(&publication.join("manifest.json"));
    let message = read_json(&publication.join(master["messages"][&entity].as_str().unwrap()));
    let facts = &message["message_semantics"];
    assert_eq!(
        facts[&field_id]["finding"]["fact"]["presence"]["kind"],
        if affirmed { "required" } else { "optional" }
    );
    assert_eq!(
        facts[format!("message_semantic:{entity}:delay")]["finding"]["fact"]["presence"]["kind"],
        "optional"
    );
    if case == PresenceCase::ChoiceGroup {
        let record = facts
            .as_object()
            .unwrap()
            .values()
            .find(|r| r["finding"]["fact"]["kind"] == "named_presence_group")
            .unwrap();
        assert_eq!(record["finding"]["fact"]["keys"], json!(["delay", "state"]));
        assert_eq!(record["finding"]["fact"]["exactly_one"], true);
        assert!(record["evidence"].as_array().unwrap().len() >= 2);
        assert!(
            scope["blockers"]
                .as_array()
                .unwrap()
                .iter()
                .any(|b| b["requirement"] == "source_named_presence_group")
        );
    }
    if affirmed {
        assert_eq!(scope["independent_verification"], "verified");
        let artifact = dir
            .join("generated")
            .join(scope["artifact"]["file"].as_str().unwrap());
        let oracle = format!(
            r#"
#[path = {artifact:?}]
mod codec;
fn main() {{
    for frame in ["U state=0\n", "U state=1\n"] {{
        assert_eq!(codec::Message::parse(frame.as_bytes()).unwrap().canonical_wire().as_deref(), Some(frame));
    }}
    let named = codec::Message::parse(b"U state=1 delay=3\n").unwrap();
    assert_eq!(named.canonical_wire().as_deref(), Some("U delay=3 state=1\n"));
    assert!(codec::Message::parse(b"U state=2\n").is_err());
    assert!(codec::Message::parse(b"U\n").unwrap().canonical_wire().is_none());
    assert!(codec::Message::from_fields(["delay=3"]).is_err());
}}"#
        );
        fs::write(dir.join("oracle.rs"), oracle).unwrap();
        let compile = Command::new("rustc")
            .current_dir(&dir)
            .args(["--edition=2024", "oracle.rs", "-o", "source-oracle"])
            .output()
            .unwrap();
        assert!(
            compile.status.success(),
            "{}",
            String::from_utf8_lossy(&compile.stderr)
        );
        assert!(
            Command::new(dir.join("source-oracle"))
                .status()
                .unwrap()
                .success()
        );
    } else {
        assert!(scope["artifact"].is_null());
        assert_eq!(
            facts[format!("message_semantic:{entity}:source_cardinality_issue")]["finding"]["status"],
            "conflicting"
        );
        assert!(
            scope["blockers"]
                .as_array()
                .unwrap()
                .iter()
                .any(|blocker| blocker["requirement"] == "source_payload_cardinality")
        );
    }
    if case == PresenceCase::StaleReplay {
        let path = dir.join("source_messages.v10.checkpoint.json");
        let mut checkpoint = read_json(&path);
        assert!(
            checkpoint["message_formalization_reviews"][&entity]["records"]
                [format!("message_semantic:{entity}:operative")]
            .is_object()
        );
        checkpoint["message_formalization_reviews"][&entity]["fingerprint"] =
            json!("different original authority context");
        let bytes = serde_json::to_vec(&checkpoint).unwrap();
        fs::write(&path, &bytes).unwrap();
        let output = first
            .env("AIFIX_IDENTITY_REPLAY", "1")
            .env("AIFIX_OFFLINE_REPLAY", "1")
            .env("AIFIX_LLM_STRUCTURE", "1")
            .args(["--document-wide", "stale"])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(fs::read(path).unwrap(), bytes);
        let stale = read_json(&dir.join("stale/manifest.json"));
        assert_eq!(stale["counts"]["generated_artifacts"], 0);
        assert_eq!(stale["messages"][&entity]["operative"]["outgoing"], false);
        assert!(read_json(&publication.join("manifest.json"))["messages"][&entity].is_string());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn archived_label_instead_of_key_and_flattened_binding_are_recoverable_without_weakening_review() {
    for (name, key, row, reply) in [
        (
            "M",
            "txMuteState",
            include_str!("fixtures/rejected-named/state-row.html"),
            include_str!("fixtures/rejected-named/state-reply.json"),
        ),
        (
            "T",
            "txDevice",
            include_str!("fixtures/rejected-named/device-row.html"),
            include_str!("fixtures/rejected-named/device-reply.json"),
        ),
    ] {
        let source = format!(
            "## Messages\n<table><tr><th>Type</th><th>Description</th><th>Count</th><th>Fields</th></tr>{row}</table>\n"
        );
        let (dir, _, output) = run_fixture_with_options(
            &format!("archived-bound-field-{name}"),
            &source,
            if name == "M" { 20 } else { 15 },
            false,
            &[],
            &[],
            move |_, prompt| {
                if prompt.contains("Extract the relevant atomic assertions")
                    || prompt.contains("Find relevant atomic assertions missing")
                {
                    return r#"{"facts":[]}"#.into();
                }
                if prompt.contains("Classify the candidate cell") {
                    return r#"{"role":"declaration"}"#.into();
                }
                if prompt.contains("identifier_column")
                    && prompt.contains("catalogue")
                    && !prompt.contains("Interpret the supplied table")
                {
                    return r#"{"role":"catalogue","identifier_column":0}"#.into();
                }
                if prompt.contains("Audit this individual logical numeric field")
                    || prompt.contains("Check this original occurrence itself")
                    || prompt.contains("Does the candidate source passage define")
                    || prompt
                        .contains("Does the cited specification support the proposed logical field")
                {
                    return "1".into();
                }
                if prompt.contains("Extract only outgoing logical payload values") {
                    let excerpts: Value = serde_json::from_str(
                        prompt
                            .lines()
                            .find(|line| line.starts_with("{\"numbered_excerpts\""))
                            .unwrap(),
                    )
                    .unwrap();
                    let n = &excerpts["numbered_excerpts"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|v| {
                            v["text"].as_str().unwrap().contains(if name == "M" {
                                "BUC Mute."
                            } else {
                                "Transmit frequency."
                            })
                        })
                        .unwrap()["n"];
                    let fields = if name == "M" {
                        json!([{"id":"delay","at":{"name":"muteTime","separator":"="},"type":"decimal","unit":"GPS seconds","optional":true,"evidence":[n]}])
                    } else {
                        json!([])
                    };
                    return json!({"payload":"partial","fields":fields}).to_string();
                }
                if prompt.contains("Extract only the supplied exact case-sensitive key") {
                    assert!(prompt.contains(&format!("Exact requested key: {key:?}")));
                    return serde_json::from_str::<Value>(reply).unwrap()["choices"][0]["message"]
                        ["content"]
                        .as_str()
                        .unwrap()
                        .into();
                }
                if prompt.contains("The proposed field cites an unavailable excerpt") {
                    assert!(prompt.contains("Proposed field:"));
                    // The original bad citation remains unresolved here. The
                    // independent binding-only strategy must still be tried.
                    return "null".into();
                }
                if prompt.contains("The exact on-wire name and equals separator are already bound")
                {
                    assert!(prompt.contains("Exact binding witnesses:"));
                    let ex: Value = serde_json::from_str(
                        prompt
                            .lines()
                            .find(|line| line.starts_with("{\"numbered_excerpts\""))
                            .unwrap(),
                    )
                    .unwrap();
                    let n = &ex["numbered_excerpts"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|v| v["text"].as_str().unwrap().contains(&format!("{key}=")))
                        .unwrap()["n"];
                    return json!({"type":"enumeration","values":if name=="M"{json!([0,1])}else{json!([1])},"unit":null,"optional":name=="T","default":(name=="T").then_some(1),"evidence":[n]}).to_string();
                }
                if prompt.contains("Independently verify the proposed single named field") {
                    assert!(prompt.contains(&format!(r#""name":"{key}""#)));
                    // For T the cited omission default does not establish a closed enumeration.
                    return json!({"entailed":name=="M"}).to_string();
                }
                if prompt.contains(
                    "Independently verify that the supplied already reviewed fields exhaust",
                ) {
                    return json!({"entailed":name=="M"}).to_string();
                }
                "null".into()
            },
        );
        assert!(output.status.success(), "{output:?}");
        let m = read_json(&dir.join("generated/manifest.json"));
        let entity = format!(
            "entity:{}",
            source.find(&format!(">{name}</td>")).unwrap() + 1
        );
        let attempt =
            &m["completion"]["attempts"][format!("bound_named_field_value:{entity}:{key}")];
        assert_eq!(attempt["provider_calls"], 2);
        assert_eq!(
            attempt["outcome"]["status"],
            if name == "M" { "admitted" } else { "exhausted" }
        );
        let ir = read_json(&dir.join("audit.json.semantic-ir.json"));
        let field =
            &ir["message_semantics"][format!("message_semantic:{entity}:{key}")]["finding"]["fact"];
        if name == "M" {
            assert_eq!(field["presence"]["kind"], "required");
            assert_eq!(field["value"]["values"], json!([0, 1]));
            assert_eq!(m["counts"]["complete_directional_payload_contracts"], 1);
        } else {
            assert!(field.is_null());
            assert_eq!(
                m["messages"][&entity]["scopes"]["payload"]["status"],
                "blocked"
            );
            let record = &ir["message_semantics"]
                [format!("message_semantic:{entity}:source_named_default:{key}")];
            assert_eq!(record["finding"]["status"], "structural");
            assert_eq!(record["finding"]["fact"]["spelling"], "1");
            assert!(record["evidence"].as_array().unwrap().len() >= 2);
            assert_eq!(m["counts"]["source_named_omission_defaults"], 1);
            let master = dir.join("source_messages-json-ir");
            let manifest = read_json(&master.join("manifest.json"));
            let published =
                read_json(&master.join(manifest["messages"][&entity].as_str().unwrap()));
            let id = format!("message_semantic:{entity}:source_named_default:{key}");
            assert_eq!(published["message_semantics"][&id], *record);
            review_partial_omission(&dir, &source, &ir, &id, record);
            let mut changed = ir.clone();
            changed["message_semantics"][&id]["finding"]["fact"]["spelling"] = json!("2");
            fs::write(
                dir.join("forged.json"),
                serde_json::to_vec(&changed).unwrap(),
            )
            .unwrap();
            let rejected = Command::new(env!("CARGO_BIN_EXE_aifix_message_context"))
                .current_dir(&dir)
                .args(["--batch-json", "source.md", "forged.json", "forged-master"])
                .output()
                .unwrap();
            assert!(!rejected.status.success());
            assert!(!dir.join("forged-master/manifest.json").exists());
        }
        fs::remove_dir_all(dir).unwrap();
    }
}

fn review_partial_omission(dir: &Path, source: &str, ir: &Value, id: &str, record: &Value) {
    use aiagents::workflows::chunked_transform::atomic_diagnostic::{
        Layout, OmissionReview, explicit_owner_request, plan, stage_explicit_owner,
    };

    let quote = "If the device is not specified, it is assumed to be ‘1’.";
    let region = &plan(source, 4096, Layout::Blocks).unwrap().regions[0];
    let request = explicit_owner_request(source, region, "fixture", 1, 2048);
    let response: Value =
        serde_json::from_str(request["messages"][1]["content"].as_str().unwrap()).unwrap();
    let segment = response["SOURCE"]
        .as_array()
        .unwrap()
        .iter()
        .find(|part| part["text"].as_str().unwrap().contains(quote))
        .unwrap();
    let reply = json!({"facts":[{
        "segment_id":segment["segment_id"], "owner":null, "scope":"document",
        "statement":"The transmit device defaults to 1 if omitted.",
        "quote":quote, "property":"field.default", "value":"1"
    }]});
    let attempts = stage_explicit_owner(source, region, &reply.to_string()).unwrap();
    let attempt = &attempts[0];
    assert_eq!(attempt["status"], "witnessed_without_entity_locator");
    let mut before = ir.clone();
    before["message_semantics"]
        .as_object_mut()
        .unwrap()
        .remove(id);
    let prepare = |attempt: &Value| OmissionReview::from_staged(source, before.clone(), attempt);
    let review = prepare(attempt).unwrap();
    assert!(
        review.request("fixture", 1).unwrap()["messages"][1]["content"]
            .as_str()
            .unwrap()
            .contains(quote)
    );
    let accepted = json!({
        "role":"current_rule", "supports_all_entities":true,
        "semantics":{"verdict":"fully_supported","qualifications":[{
            "kind":"condition","fragment":0,"quote":"If the device is not specified",
            "interpretation":"only if the outgoing transmit device was omitted"
        }]}
    });
    for (field, replacement) in [
        ("role", json!("illustrative")),
        ("supports_all_entities", json!(false)),
        (
            "semantics",
            json!({"verdict":"contradicted","qualifications":"none"}),
        ),
        (
            "semantics",
            json!({"verdict":"fully_supported","qualifications":"none"}),
        ),
    ] {
        let mut adverse = accepted.clone();
        adverse[field] = replacement;
        assert!(
            prepare(attempt)
                .unwrap()
                .admit(&adverse.to_string())
                .is_err()
        );
    }
    let mut wrong_condition = attempt.clone();
    wrong_condition["condition"] = json!("If the device is not calibrated");
    assert!(prepare(&wrong_condition).is_err());
    let mut explicit = attempt.clone();
    explicit["condition"] = json!("If the device is not specified");
    explicit["direction"] = json!("outgoing");
    explicit["modality"] = json!("default");
    let request = prepare(&explicit).unwrap().request("fixture", 1).unwrap();
    let context = request["messages"][1]["content"].as_str().unwrap();
    assert!(context.contains(
        r#"{"condition":"If the device is not specified","direction":"outgoing","modality":"default"}"#
    ));
    let mut wrong_segment = attempt.clone();
    wrong_segment["staged"][0]["facts"][0]["source_byte_offset"] = json!(0);
    assert!(prepare(&wrong_segment).is_err());
    let mut unrelated_witness = attempt.clone();
    let printed_binding = "txDevice=";
    let binding = source.rfind(printed_binding).unwrap();
    unrelated_witness["witnesses"][0]["span"] =
        json!({"start":binding,"end":binding+printed_binding.len()});
    unrelated_witness["witnesses"][0]["quote"] = json!(printed_binding);
    assert!(prepare(&unrelated_witness).is_err());
    let result = review.admit(&accepted.to_string()).unwrap();
    assert_eq!(result.record_id, id);
    assert_eq!(result.ir["message_semantics"][id], *record);
    assert!(
        matches!(OmissionReview::from_staged(source, result.ir.clone(), attempt),
        Err(error) if error.contains("already present"))
    );
    let offset = source.find(quote).unwrap();
    assert_eq!(
        result.report["live_witness"],
        json!({"start":offset,"end":offset+quote.len()})
    );
    assert_eq!(result.report["extracted_scope"], "document");
    assert_eq!(result.report["reviewed_scope"]["applicability"], "entity");

    let admitted = dir.join("independently-reviewed-ir.json");
    fs::write(&admitted, serde_json::to_vec(&result.ir).unwrap()).unwrap();
    let out = dir.join("independently-reviewed-master");
    let published = Command::new(env!("CARGO_BIN_EXE_aifix_message_context"))
        .current_dir(dir)
        .arg("--batch-json")
        .arg("source.md")
        .arg(admitted)
        .arg(&out)
        .output()
        .unwrap();
    assert!(published.status.success(), "{published:?}");
    let manifest = read_json(&out.join("manifest.json"));
    let owner = format!("entity:{}", source.find(">T</td>").unwrap() + 1);
    let message = read_json(&out.join(manifest["messages"][owner].as_str().unwrap()));
    assert_eq!(message["message_semantics"][id], *record);

    record_and_replay_omission(dir, source, &before, reply, accepted, id, record);
}

fn record_and_replay_omission(
    dir: &Path,
    source: &str,
    ir: &Value,
    extraction: Value,
    review: Value,
    id: &str,
    record: &Value,
) {
    use qualification_provider::{Provider, Response};

    let write = |path: &Path, value: &Value| {
        fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
    };
    let input = dir.join("pre-review-master");
    fs::create_dir(&input).unwrap();
    write(
        &input.join("manifest.json"),
        &json!({"source":"source.json","semantic_ir":"ir.json"}),
    );
    write(&input.join("source.json"), &json!(source));
    write(&input.join("ir.json"), ir);

    let provider = Provider::start(move |request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/v1/chat/completions");
        let body: Value = serde_json::from_slice(&request.body).unwrap();
        let content = if body["response_format"]["type"] == "json_schema" {
            &extraction
        } else {
            assert!(
                body["messages"][1]["content"]
                    .as_str()
                    .unwrap()
                    .contains("Proposed typed outgoing omission")
            );
            &review
        };
        Response {
            status: 200,
            body: json!({"choices":[{"finish_reason":"stop",
                "message":{"content":content.to_string()}}]})
            .to_string()
            .into_bytes(),
        }
    })
    .unwrap();
    let address = provider.endpoint();
    let port = address
        .strip_prefix("http://127.0.0.1:")
        .unwrap()
        .split('/')
        .next()
        .unwrap();
    let diagnostic = dir.join("atomic-extraction");
    let recorded = dir.join("atomic-reviewed");
    let replayed = dir.join("atomic-review-replay");
    let qualify = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_aifix_qualify"))
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    qualify(&[
        "atomic-extract",
        "source.md",
        diagnostic.to_str().unwrap(),
        "blocks",
        "4096",
        "--port",
        port,
        "fixture",
        "1",
        "2048",
        "--explicit-owner",
    ]);
    for (out, mode, location) in [
        (&recorded, "--port", port),
        (&replayed, "--replay", recorded.to_str().unwrap()),
    ] {
        qualify(&[
            "atomic-review-omission",
            input.to_str().unwrap(),
            diagnostic.to_str().unwrap(),
            "0",
            "0",
            env!("CARGO_BIN_EXE_aifix_message_context"),
            out.to_str().unwrap(),
            mode,
            location,
        ]);
    }
    assert_eq!(provider.requests(), 2);
    let live_results = read_json(&recorded.join("results.json"));
    let replay_results = read_json(&replayed.join("results.json"));
    assert_eq!(live_results["incremental_provider_calls"], 1);
    assert_eq!(replay_results["incremental_provider_calls"], 0);
    assert_eq!(replay_results["review"], live_results["review"]);
    assert_eq!(
        replay_results["negative_controls"]
            .as_object()
            .unwrap()
            .len(),
        8
    );
    assert_eq!(replay_results["publication"], live_results["publication"]);
    assert_eq!(
        replay_results["publication"]["candidate"]["retained_record"],
        *record
    );
    assert_eq!(replay_results["record_id"], id);
    assert_eq!(
        fs::read(recorded.join("admitted-ir.json")).unwrap(),
        fs::read(replayed.join("admitted-ir.json")).unwrap()
    );

    let altered = dir.join("altered-review-receipt");
    let rejected = dir.join("rejected-review");
    fs::create_dir(&altered).unwrap();
    for name in ["review.request.json", "review.receipt.json"] {
        fs::copy(recorded.join(name), altered.join(name)).unwrap();
    }
    fs::write(altered.join("review.response.json"), "{}").unwrap();
    let invalid = Command::new(env!("CARGO_BIN_EXE_aifix_qualify"))
        .current_dir(dir)
        .args([
            "atomic-review-omission",
            input.to_str().unwrap(),
            diagnostic.to_str().unwrap(),
            "0",
            "0",
            env!("CARGO_BIN_EXE_aifix_message_context"),
            rejected.to_str().unwrap(),
            "--replay",
            altered.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("archived response digest differs"));
    assert!(!rejected.join("published-candidate").exists());
    assert_eq!(provider.requests(), 2);
}

const COUNTED_SOURCE: &str = concat!(
    "# Garden recorder reports\n\n| Type | Definition | Count | Fields |\n| --- | --- | --- | --- |\n",
    "| Sample | The recorder sends three integer readings in the printed order. State is exactly 0 or 1. | 3 | int1 tray, int2 state, int3 samples |\n",
);

fn counted_catalogue_review(name: &str, accept_open: bool) -> (PathBuf, String, Value) {
    const FIELDS: &str = "int1 tray, int2 state, int3 samples";
    let (dir, _, output) = run_fixture_with_options(
        name,
        COUNTED_SOURCE,
        if accept_open { 14 } else { 16 },
        false,
        &[],
        &[],
        move |_, prompt| {
            if prompt.contains("Extract the relevant atomic assertions")
                || prompt.contains("Find relevant atomic assertions missing")
            {
                return r#"{"facts":[]}"#.into();
            }
            if prompt.contains("Classify the candidate cell") {
                return r#"{"role":"declaration"}"#.into();
            }
            if prompt.contains("identifier_column")
                && prompt.contains("catalogue")
                && !prompt.contains("Interpret the supplied table")
            {
                return r#"{"role":"catalogue","identifier_column":0}"#.into();
            }
            if prompt.contains("Check this original occurrence itself")
                || prompt.contains("Does the candidate source passage define the selected message")
            {
                return "1".into();
            }
            if prompt.contains("Extract only outgoing logical payload values") {
                let (_, context) = prompt.split_once("=== CONTEXT ===").unwrap();
                let data: Value = serde_json::from_str(context.trim()).unwrap();
                let n = data["numbered_excerpts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|e| e["text"].as_str().is_some_and(|s| s.contains(FIELDS)))
                    .unwrap()["n"]
                    .clone();
                let fields: Vec<_> = (0..9)
                    .map(|p| {
                        json!({
                            "id":format!("position_{}",p+1),"at":p,"type":"integer",
                            "optional":false,"evidence":[n]
                        })
                    })
                    .collect();
                return json!({"payload":"partial","fields":fields}).to_string();
            }
            if prompt.contains("Independently verify one proposed outgoing positional field") {
                let (_, field) = prompt.rsplit_once("Proposed field: ").unwrap();
                let proposed: Value = serde_json::from_str(field.trim()).unwrap();
                assert!(prompt.contains("State is exactly 0 or 1"));
                // An open integer misses state's closed domain. The other two operands are open.
                return json!({"entailed":accept_open && proposed["at"] != 1}).to_string();
            }
            "null".into()
        },
    );
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let root = dir.join("source_messages-json-ir");
    let index = read_json(&root.join("manifest.json"));
    let owner = format!("entity:{}", COUNTED_SOURCE.find("Sample").unwrap());
    (dir, owner, index)
}

fn check_counted_field_history(dir: &Path) {
    let qualify = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_aifix_qualify"))
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap()
    };
    let successful = |args: &[&str]| {
        let output = qualify(args);
        assert!(output.status.success(), "{args:?} {output:?}");
    };
    successful(&["source-atlas", "source.md", "atlas.json"]);
    let atlas = read_json(&dir.join("atlas.json"));
    let start = COUNTED_SOURCE.find("Sample").unwrap();
    let selector = [start, start + "Sample".len()];
    let witness = "int1 tray, int2 state, int3 samples";
    let start = COUNTED_SOURCE.find(witness).unwrap();
    let field_column = [start, start + witness.len()];
    let properties: Vec<_> = (0..3)
        .flat_map(|index| {
            [("binding", "present"), ("type", "integer")].map(move |(property, expected)| {
                json!({
                    "owner":"Sample","branch":"-","binding":format!("#{index}"),
                    "property":property,"expected":expected,"witnesses":[field_column],
                    "declaration":selector,"direction":"outgoing"
                })
            })
        })
        .collect();
    let fields: Vec<_> = (0..3)
        .map(|index| json!({"owner":"Sample","branch":"-","binding":format!("#{index}")}))
        .collect();
    let reference = json!({
        "source_sha256":atlas["source_sha256"],"source_bytes":COUNTED_SOURCE.len(),
        "candidates":[{"token":"Sample","span":selector,"direction":"outgoing","role":"declaration"}],
        "properties":properties,"section_bytes":[],"physical_counts":{},"witness_union":[field_column],
        "branch_occurrences":[]
    });
    let coverage = json!({"source_sha256":atlas["source_sha256"],"fields":fields});
    let write = |path, value: &Value| {
        fs::write(dir.join(path), serde_json::to_vec(value).unwrap()).unwrap();
    };
    write("reference.json", &reference);
    write("coverage.json", &coverage);
    successful(&[
        "loss-history",
        "reference.json",
        ".",
        "audit.json",
        "-",
        "field-history.json",
    ]);
    successful(&[
        "field-review-matrix",
        "reference.json",
        "coverage.json",
        "field-matrix.json",
        "ordinary=field-history.json",
    ]);
    let field_matrix = read_json(&dir.join("field-matrix.json"));
    assert_eq!(field_matrix["reference_bindings"], 3);
    assert_eq!(field_matrix["reference_field_properties"], 6);
    let types = &field_matrix["summary"]["ordinary"]["stages_by_property"]["type"];
    assert_eq!(types["supported_in_equal_component"], 3);
    assert!(types["acquisition"].is_null());

    let mut broken = read_json(&dir.join("field-history.json"));
    broken["properties"][2]["property"] = json!(1);
    write("misjoined-history.json", &broken);
    let rejected = qualify(&[
        "field-review-matrix",
        "reference.json",
        "coverage.json",
        "invalid-matrix.json",
        "ordinary=misjoined-history.json",
    ]);
    assert!(!rejected.status.success(), "{rejected:?}");
    assert!(!dir.join("invalid-matrix.json").exists());
    successful(&[
        "field-property-readers",
        "reference.json",
        ".",
        "audit.json.semantic-ir.json",
        env!("CARGO_BIN_EXE_aifix_message_context"),
        "field-readers",
    ]);
    let readers = read_json(&dir.join("field-readers/results.json"));
    let independent = readers["component_independent_properties"]
        .as_object()
        .unwrap();
    assert_eq!(independent.len(), 6);
    assert!(
        independent
            .values()
            .all(|record| record["reference_properties"].as_array().unwrap().len() == 1)
    );
    assert_eq!(
        readers["negative_reader_cases"].as_object().unwrap().len(),
        6
    );
}

#[test]
fn ordinary_counted_catalogue_preserves_opposite_reviews_on_shared_source_cells() {
    let (dir, owner, index) = counted_catalogue_review("counted-catalogue-field-reviews", true);
    let root = dir.join("source_messages-json-ir");
    let member = read_json(&root.join(index["messages"][&owner].as_str().unwrap()));
    let decisions = member["position_reviews"]["decisions"].as_array().unwrap();
    assert_eq!(decisions.len(), 3);
    for (p, decision) in decisions.iter().enumerate() {
        assert_eq!(decision["position"], p);
        assert_eq!(
            decision["proposal"]["evidence"],
            decisions[0]["proposal"]["evidence"]
        );
        assert_eq!(
            decision["numbered_evidence"],
            decisions[0]["numbered_evidence"]
        );
        assert_eq!(
            serde_json::from_str::<Value>(decision["reply"].as_str().unwrap()).unwrap(),
            json!({"entailed":p!=1})
        );
    }
    let positions: std::collections::BTreeSet<_> = member["message_semantics"]
        .as_object()
        .unwrap()
        .values()
        .filter(|record| record["finding"]["fact"]["kind"] == "parameter")
        .filter_map(|record| record["finding"]["fact"]["binding"]["index"].as_u64())
        .collect();
    assert_eq!(positions, [0, 2].into());
    assert!(
        member["message_semantics"]
            .as_object()
            .unwrap()
            .values()
            .any(|record| {
                let fact = &record["finding"]["fact"];
                fact["kind"] == "documented_field_property"
                    && fact["binding"]["index"] == 1
                    && fact["property"] == json!({"kind":"primitive_type","value":"integer"})
            })
    );
    let member_path = index["semantic_ir"].as_str().unwrap();
    let original_ir = root.join(member_path);
    let mut ir = read_json(&original_ir);
    assert_eq!(ir["position_reviews"]["owners"][&owner], json!(decisions));
    let run_reader = |flag: &str, input: &Path, destination: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_aifix_message_context"));
        command.current_dir(&dir).arg(flag);
        if flag == "--batch-json" {
            command.arg("source.md").arg(input).arg(destination);
        } else {
            command.arg(input).arg("--output").arg(destination);
        }
        command.output().unwrap()
    };
    assert!(
        run_reader("--batch-json", &original_ir, "republished")
            .status
            .success()
    );
    let copy = dir.join("republished");
    let manifest = copy.join("manifest.json");
    assert!(
        run_reader("--generate-from-json", &manifest, "generated-copy")
            .status
            .success()
    );
    let subject = format!("message_semantic:{owner}");
    let mut wrong = ir["message_semantics"]
        .as_object()
        .unwrap()
        .values()
        .find(|r| {
            r["finding"]["fact"]["kind"] == "parameter"
                && r["finding"]["fact"]["binding"]["index"] == 0
        })
        .unwrap()
        .clone();
    wrong["finding"]["fact"]["binding"]["index"] = json!(1);
    let mut copied_field = ir.clone();
    copied_field["message_semantics"][format!("{subject}:unchecked_state")] = wrong;
    let changed = copy.join(member_path);
    ir["position_reviews"]["owners"][&owner][1]["reply"] = json!(r#"{"entailed":true}"#);
    // A copied parameter conflicts with the independently derived partial field.
    // Changing only the reply isolates the positional review validation.
    for (modified, reason) in [
        (copied_field, "Invalid field property or original evidence"),
        (ir, "Invalid positional review"),
    ] {
        fs::write(&changed, serde_json::to_vec(&modified).unwrap()).unwrap();
        for (flag, input, destination) in [
            ("--batch-json", &changed, "invalid-field-master"),
            ("--generate-from-json", &manifest, "invalid-field-crate"),
        ] {
            let rejected = run_reader(flag, input, destination);
            assert!(!rejected.status.success());
            assert!(
                String::from_utf8_lossy(&rejected.stderr).contains(reason),
                "{flag}: {rejected:?}"
            );
            assert!(!dir.join(destination).exists());
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ordinary_counted_catalogue_preserves_reviews_when_every_proposal_is_denied() {
    let (dir, owner, index) = counted_catalogue_review("denied-counted-catalogue-fields", false);
    let root = dir.join("source_messages-json-ir");
    let member = read_json(&root.join(index["messages"][&owner].as_str().unwrap()));
    let decisions = member["position_reviews"]["decisions"].as_array().unwrap();
    assert_eq!(decisions.len(), 3);
    for (position, decision) in decisions.iter().enumerate() {
        assert_eq!(decision["position"], position);
        assert_eq!(
            serde_json::from_str::<Value>(decision["reply"].as_str().unwrap()).unwrap(),
            json!({"entailed": false})
        );
    }
    let findings = member["message_semantics"].as_object().unwrap().values();
    assert!(findings.clone().all(|record| !matches!(
        record["finding"]["fact"]["kind"].as_str(),
        Some("parameter" | "payload_contract")
    )));
    let documented: std::collections::BTreeSet<_> = findings
        .filter_map(|record| {
            let fact = &record["finding"]["fact"];
            (fact["kind"] == "documented_field_property"
                && fact["property"] == json!({"kind":"primitive_type","value":"integer"}))
            .then(|| fact["binding"]["index"].as_u64())
            .flatten()
        })
        .collect();
    assert_eq!(documented, [0, 1, 2].into());
    let ir = read_json(&root.join(index["semantic_ir"].as_str().unwrap()));
    assert_eq!(ir["position_reviews"]["owners"][&owner], json!(decisions));
    check_counted_field_history(&dir);
    fs::remove_dir_all(dir).unwrap();
}
