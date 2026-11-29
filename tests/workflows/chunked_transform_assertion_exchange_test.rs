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

const SOURCE: &str = concat!(
    "# Mixer link\n",
    "Type: ReadV2\n",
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

fn scope_review(role: &str, supports_scope: bool) -> String {
    json!({"role":role,"supports_scope":supports_scope}).to_string()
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
    let calls = if ownerless {
        4
    } else if misplaced {
        3
    } else {
        2
    };
    let name = format!("{scenario:?}");
    let (dir, mut command, output) =
        run_fixture(&name, SOURCE, calls, move |call, request_text| match call {
            0 => {
                assert!(request_text.contains("Extract the relevant atomic assertions"));
                assert!(!request_text.contains("source_anchor"));
                match scenario {
                    Scenario::OwnerlessAndScopeReview => json!({"facts":[
                        {"statement": COUNTER, "segment_id": "S3"},
                        {"statement": "fabricated", "segment_id": "S999"}
                    ]}),
                    Scenario::MisplacedCitation => json!({"facts":[
                        {"statement": LOCAL, "segment_id": "S3"}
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
                        {"statement": COUNTER, "segment_id": "S3"},
                        {"statement": CONDITION, "segment_id": "S4"},
                        {"statement": OWNERLESS, "segment_id": "S6"},
                        {"statement": LOCAL, "segment_id": "S8", "scope":"document"}
                    ]}),
                    Scenario::MisplacedCitation => json!({"facts":[]}),
                    Scenario::CoverageOnly => {
                        json!({"facts":[{"statement": CONDITION, "segment_id": "S4"}]})
                    }
                }
                .to_string()
            }
            _ if misplaced => {
                let (_, cited) = request_text.split_once("=== CITED SEGMENT ===").unwrap();
                let (cited, context) = cited.split_once("=== END CITED SEGMENT ===").unwrap();
                assert_eq!(cited.trim(), COUNTER);
                assert!(context.contains(LOCAL));
                json!({"evidence_quote": LOCAL}).to_string()
            }
            2 => {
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
        assert_eq!(state["version"], 25);
        if ownerless {
            assert_eq!(state["candidates"].as_array().unwrap().len(), 4);
            assert_eq!(state["candidates"][2]["facts"][0]["statement"], OWNERLESS);
            assert_eq!(
                state["candidates"][2]["facts"][0]["source_byte_offset"],
                SOURCE.find(OWNERLESS).unwrap()
            );
        } else {
            assert_eq!(state["candidates"].as_array().unwrap().len(), 1);
        }
        let bytes = fs::read(&checkpoint).unwrap();
        let replay = command
            .env("AIFIX_IDENTITY_REPLAY", "1")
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
    let typed = &facts["messages/id_ReadV2_526561645632.md"];
    let last = typed.as_array().unwrap().last().unwrap();
    if misplaced {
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

fn run_fixture_with_analysis_mode(
    name: &str,
    source: &str,
    calls: usize,
    analysis_only: bool,
    mut reply: impl FnMut(usize, &str) -> String + Send + 'static,
) -> (PathBuf, Command, Output) {
    let dir = std::env::temp_dir().join(format!(
        "aifix-assertion-exchange-{}-{name}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap();
    fs::create_dir(dir.join("config")).unwrap();
    fs::write(dir.join("source.md"), source).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let config = Config {
        provider: "fixture".into(),
        providerlist: vec![AIProvider {
            name: "fixture".into(),
            active: true,
            endpoint: format!(
                "http://{}/v1/chat/completions",
                listener.local_addr().unwrap()
            ),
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
            let request_text = payload["messages"][0]["content"].as_str().unwrap();
            let content = reply(call, request_text);
            let body = json!({"choices": [{"message": {"content": content}}]}).to_string();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });

    let mut command = Command::new(env!("CARGO_BIN_EXE_aifix"));
    command.current_dir(&dir).args([
        "-c",
        "config/config.json",
        "-f",
        ".",
        "-t",
        "extract_message_tables",
        "-a",
        "source.md",
    ]);
    for flag in [
        "AIFIX_IDENTITY_REPLAY",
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
    command.env("AIFIX_COVERAGE_AUDIT_JSON", "audit.json");
    command.env("AIFIX_ANALYSIS_ONLY", if analysis_only { "1" } else { "0" });
    let output = command.output().unwrap();
    server.join().unwrap();
    (dir, command, output)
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
    let (dir, _, output) = run_fixture(&name, SOURCE, 5, move |call, request| match call {
        0 => " \n\t ".to_owned(),
        1 => {
            assert!(request.contains("Previous response did not follow the contract"));
            json!({"facts": [{"statement": PARAPHRASE, "segment_id": "S3"}]}).to_string()
        }
        2 => {
            assert!(request.contains("Find relevant atomic assertions missing"));
            assert!(request.contains(PARAPHRASE));
            json!({"facts":[]}).to_string()
        }
        3 => {
            assert!(request.contains("CITED SEGMENT"));
            "\n\n".to_owned()
        }
        _ => {
            assert!(request.contains("The previous completion was blank"));
            if review_succeeds {
                json!({"evidence_quote": COUNTER}).to_string()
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
    let fact = &facts["messages/id_ReadV2_526561645632.md"][0];
    assert_eq!(fact["statement"], PARAPHRASE);
    assert_eq!(fact["review"], expected_review);
    if review_succeeds {
        assert_eq!(fact["review_evidence_quote"], COUNTER);
    } else {
        assert!(fact.get("review_evidence_quote").is_none());
    }
    assert_eq!(fs::read_to_string(dir.join("source.md")).unwrap(), SOURCE);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn review_can_use_a_second_staged_occurrence_and_keep_both_citations() {
    let source = concat!(
        "Type: ReadV2\n",
        "The gate opens only when powered.\n",
        "The gate opens only when cooled.\n",
    );
    let wrong = "The gate opens only when powered.";
    let statement = "The gate opens only when cooled.";
    let (dir, _, output) = run_fixture("alternate-citation", source, 2, move |call, _| {
        if call == 0 {
            json!({"facts": [
                {"statement": statement, "segment_id": "S2"},
                {"statement": statement, "segment_id": "S3"}
            ]})
        } else {
            json!({"facts": []})
        }
        .to_string()
    });
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let facts = read_json(&dir.join("source_messages-json/facts.json"));
    let fact = &facts["messages/id_ReadV2_526561645632.md"][0];
    assert_eq!(fact["review"], "supported");
    assert_eq!(fact["evidence_quote"], format!("{wrong}\n"));
    assert_eq!(fact["source_byte_offset"], source.find(wrong).unwrap());
    assert_eq!(fact["review_evidence_occurrence"], 1);
    assert_eq!(fact["review_evidence_quote"], statement);
    let occurrences = fact["evidence_occurrences"].as_array().unwrap();
    assert_eq!(occurrences.len(), 2);
    assert_eq!(
        occurrences[1]["source_byte_offset"],
        source.find(statement).unwrap()
    );
    assert!(!dir.join("source_messages-json-unverified").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn verbatim_fragment_cannot_bypass_review_of_a_condition() {
    let source = "Type: ReadV2\nThe gate opens when warm unless it is locked.\n";
    let statement = "The gate opens when warm";
    let (dir, _, output) =
        run_fixture(
            "missing-qualification",
            source,
            3,
            move |call, text| match call {
                0 => json!({"facts":[{"statement":statement,"segment_id":"S2"}]}).to_string(),
                1 => json!({"facts":[]}).to_string(),
                _ => {
                    assert!(text.contains("drops a qualifier"));
                    assert!(text.contains("The gate opens when warm unless it is locked."));
                    "UNSUPPORTED".to_owned()
                }
            },
        );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!dir.join("source_messages-json").exists());
    let facts = read_json(&dir.join("source_messages-json-unverified/facts.json"));
    let fact = &facts["messages/id_ReadV2_526561645632.md"][0];
    assert_eq!(fact["statement"], statement);
    assert_eq!(fact["review"], "unresolved");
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
            let cited = request
                .split_once("=== LITERAL EXCERPT C1 ===\n")
                .unwrap()
                .1
                .split_once("\n=== END LITERAL EXCERPT C1 ===")
                .unwrap()
                .0
                .trim();
            match cited {
                cited if cited == shared => {
                    assert!(request.contains("(interpretation only): ## Atelier β"));
                    scope_review("current_rule", true)
                }
                cited if cited == local => {
                    assert!(request.contains("(interpretation only): ## Atelier Β"));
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
    let resumed = command.env("AIFIX_IDENTITY_REPLAY", "0").output().unwrap();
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
                assert!(request.contains("The latter is a boolean"));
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
            let (_, excerpt) = request.split_once("=== LITERAL EXCERPT C1 ===\n").unwrap();
            let (excerpt, _) = excerpt
                .split_once("\n=== END LITERAL EXCERPT C1 ===")
                .unwrap();
            match excerpt.trim() {
                excerpt if excerpt == root => {
                    assert!(request.contains("applicability is document-wide"));
                    scope_review("current_rule", true)
                }
                excerpt if excerpt == local => {
                    assert!(request.contains("(interpretation only): ## Dispatch δ"));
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
