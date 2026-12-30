// SPDX-License-Identifier: Apache-2.0

#[path = "../src/bin/aifix_qualify/provider.rs"]
mod provider;

use provider::{Provider, Response};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    net::TcpStream,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let directory = std::env::temp_dir().join(format!(
            "aifix-qualification-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        Self(directory)
    }

    fn put(&self, name: &str, value: Value) {
        fs::write(self.0.join(name), serde_json::to_vec(&value).unwrap()).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn exchange(provider: &Provider, request: &str) -> String {
    let endpoint = provider.endpoint();
    let address = endpoint
        .strip_prefix("http://")
        .unwrap()
        .split('/')
        .next()
        .unwrap();
    let mut stream = TcpStream::connect(address).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

#[test]
fn loopback_provider_counts_requests_and_preserves_exact_bodies() {
    let provider = Provider::start(|request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/v1/chat/completions");
        Response {
            status: 200,
            body: request.body,
        }
    })
    .unwrap();
    let response = exchange(
        &provider,
        "POST /v1/chat/completions HTTP/1.1\r\ncontent-length: 9\r\n\r\n{ \"x\":1 }",
    );
    assert!(response.starts_with("HTTP/1.1 200"));
    assert!(response.ends_with("\r\n\r\n{ \"x\":1 }"));
    assert_eq!(provider.requests(), 1);
}

#[test]
fn loopback_provider_rejects_malformed_and_oversized_requests() {
    let provider =
        Provider::start(|_| panic!("Malformed requests must not reach the handler")).unwrap();
    for header in [
        "Content-Length: 1\r\nContent-Length: 1",
        "Transfer-Encoding: chunked",
        "Content-Length: 99999999",
    ] {
        let response = exchange(&provider, &format!("POST / HTTP/1.1\r\n{header}\r\n\r\n"));
        assert!(response.starts_with("HTTP/1.1 400"), "{response}");
    }
    assert_eq!(provider.requests(), 0);
}

#[test]
fn recorded_call_cost_preserves_usage_failures_and_unicode_prompt_families() {
    let fixture = Fixture::new();
    for i in [1, 2, 4] {
        fixture.put(
            &format!("{i:05}.request.json"),
            json!({"messages":[{"content":"  Åudit fields\nAdditional context"}]}),
        );
    }
    fixture.put("00001.reply.json", json!({
        "choices": [{"message":{"content":"yes"}}],
        "usage": {"prompt_tokens": 23, "completion_tokens": 7, "prompt_tokens_details":{"cached_tokens": 3}},
        "timings": {"prompt_ms": 1.5, "predicted_ms": 2.0},
    }));
    fs::write(fixture.0.join("00002.reply.json"), b"{").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_aifix_qualify"))
        .env("PATH", &fixture.0)
        .arg("call-cost")
        .arg(&fixture.0)
        .args(["--turns", "1", "2"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        value["totals"],
        json!({
            "requests":2, "usage_receipts":1, "prompt_tokens":23, "completion_tokens":7,
            "cached_tokens":3, "no_completion":1, "timed_receipts":1, "model_ms":3.5,
        })
    );
    assert_eq!(value["prompt_families"]["Åudit fields"], value["totals"]);
    let failure = Command::new(env!("CARGO_BIN_EXE_aifix_qualify"))
        .arg("call-cost")
        .arg(&fixture.0)
        .args(["--turns", "1", "4"])
        .output()
        .unwrap();
    assert!(!failure.status.success());
    assert!(String::from_utf8_lossy(&failure.stderr).contains("Incomplete receipts"));
}

#[test]
fn repository_guard_reports_active_interpreters_and_accepts_historical_mentions() {
    let fixture = Fixture::new();
    let run_git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .current_dir(&fixture.0)
                .args(args)
                .output()
                .unwrap()
                .status
                .success()
        );
    };
    run_git(&["init", "-q"]);
    fs::create_dir(fixture.0.join("docs")).unwrap();
    fs::write(
        fixture.0.join("docs/review.md"),
        "Historical command: python3 oracle.py\n\n```text\npython3 oracle.py\n```\n",
    )
    .unwrap();
    fs::write(
        fixture.0.join("consumer.rs"),
        r#"let supported_extension = ".py";"#,
    )
    .unwrap();
    run_git(&["add", "docs/review.md", "consumer.rs"]);
    let guard = || {
        Command::new(env!("CARGO_BIN_EXE_aifix_qualify"))
            .arg("guard")
            .arg(&fixture.0)
            .output()
            .unwrap()
    };
    assert!(guard().status.success());
    fs::write(
        fixture.0.join("hidden-helper"),
        "#!/usr/bin/env python3\npass\n",
    )
    .unwrap();
    fs::write(fixture.0.join("oracle.py"), "pass\n").unwrap();
    fs::write(
        fixture.0.join("Justfile"),
        "build:\n    python3 oracle.py\n",
    )
    .unwrap();
    fs::write(
        fixture.0.join("child.rs"),
        "let mut child = Command::new(\n    \"python3\"\n);\n",
    )
    .unwrap();
    fs::write(
        fixture.0.join("helper.inc"),
        "#!/usr/bin/env python3\npass\n",
    )
    .unwrap();
    run_git(&[
        "add",
        "hidden-helper",
        "oracle.py",
        "Justfile",
        "child.rs",
        "helper.inc",
    ]);
    let rejected = guard();
    assert!(!rejected.status.success());
    let report: Value = serde_json::from_slice(&rejected.stdout).unwrap();
    assert_eq!(report["interpreter_sources"], json!(["oracle.py"]));
    assert_eq!(
        report["interpreter_dependencies"].as_array().unwrap().len(),
        4
    );
}

#[test]
fn interpreter_guard_scans_untracked_and_explicit_ignored_helpers() {
    let fixture = Fixture::new();
    assert!(
        Command::new("git")
            .current_dir(&fixture.0)
            .args(["init", "-q"])
            .status()
            .unwrap()
            .success()
    );
    fs::create_dir(fixture.0.join("scratch")).unwrap();
    fs::write(fixture.0.join(".gitignore"), "scratch/\n").unwrap();
    fs::write(
        fixture.0.join("scratch/launcher"),
        "#!/usr/bin/env -S python3 -I\npass\n",
    )
    .unwrap();
    fs::write(fixture.0.join("scratch/notebook.ipynb"), "{}").unwrap();
    fs::write(
        fixture.0.join("wrapper.sh"),
        "#!/bin/sh\nexec env python3 -c 'pass'\n",
    )
    .unwrap();
    fs::write(
        fixture.0.join("recipe.md"),
        "~~~bash\nexec env python3 - <<'DATA'\npass\nDATA\n~~~\n",
    )
    .unwrap();
    fs::write(
        fixture.0.join("launch.rs"),
        "let engine = \"/usr/bin/python3\";\nCommand::new(engine).status();\n",
    )
    .unwrap();
    let guard = |scope: Option<&PathBuf>| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_aifix_qualify"));
        command.arg("guard").arg(&fixture.0);
        if let Some(scope) = scope {
            command.arg("--scope").arg(scope);
        }
        let output = command.output().unwrap();
        assert!(!output.status.success());
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    let ordinary = guard(None);
    assert_eq!(ordinary["interpreter_sources"], json!([]));
    let findings = ordinary["interpreter_dependencies"].as_array().unwrap();
    assert_eq!(
        findings
            .iter()
            .map(|row| row["path"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["launch.rs", "recipe.md", "wrapper.sh"]
    );
    assert!(
        findings
            .iter()
            .all(|row| row["discovered_by"] == "untracked")
    );
    assert_eq!(findings[0]["line"], 2);
    let scoped = guard(Some(&fixture.0.join("scratch")));
    assert_eq!(
        scoped["interpreter_sources"],
        json!(["scratch/notebook.ipynb"])
    );
    assert!(
        scoped["interpreter_dependencies"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["path"] == "scratch/launcher"
                && entry["discovered_by"] == "explicit_scope")
    );
}

#[cfg(unix)]
#[test]
fn timing_proxy_preserves_child_arguments_status_and_jsonl_rows() {
    let fixture = Fixture::new();
    let log = fixture.0.join("timing.jsonl");
    let proxy = |tool: &str, program: &str, extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_aifix_qualify"))
            .args(["time-tool", tool])
            .args(extra)
            .env("QUAL_REAL_PATH", "/usr/bin:/bin")
            .env("QUAL_TOOL_LOG", &log)
            .env(format!("QUAL_REAL_{}", tool.to_uppercase()), program)
            .output()
            .unwrap()
    };
    let first = proxy(
        "cargo",
        "/bin/sh",
        &["-c", "printf '%s' \"$1\"; exit 7", "_", "one value"],
    );
    assert_eq!(first.status.code(), Some(7));
    assert_eq!(first.stdout, b"one value");
    assert!(proxy("rustfmt", "/bin/true", &[]).status.success());
    assert!(!proxy("other", "/bin/true", &[]).status.success());
    assert!(!proxy("cargo", "/bin/true", &[]).status.success());
    let rows: Vec<Value> = fs::read_to_string(log)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["tool"], "cargo");
    assert_eq!(rows[0]["operation"], "-c");
    assert_eq!(rows[0]["exit"], 7);
    assert!(rows[0]["seconds"].as_f64().unwrap() >= 0.0);
    assert_eq!(rows[1]["operation"], "rustfmt");
    assert_eq!(rows[1]["exit"], 0);
}

const ANCHOR: &str = "<gap>::=<unit>|<gap><unit>";
const DAMAGED: &str = r"<unit>::=' '|'\t'|\r'";
const PUBLISHER: &str = r"<unit>::=' '|'\t'|'\r'";

fn convert(fixture: &Fixture, markdown: &str, publisher: &str) -> std::process::Output {
    let source = fixture.0.join("original.md");
    let pdf = fixture.0.join("publisher.pdf");
    let pages = fixture.0.join("pages.txt");
    fs::write(&source, markdown).unwrap();
    // The test supplies extracted page text and exercises the byte mapping.
    fs::write(&pdf, "%PDF-1.0\n").unwrap();
    fs::write(&pages, publisher).unwrap();
    Command::new(env!("CARGO_BIN_EXE_aifix_qualify"))
        .arg("recover-bnf")
        .args([&source, &pdf, &fixture.0.join("recovered")])
        .arg("--publisher-text")
        .arg(pages)
        .output()
        .unwrap()
}

#[test]
fn exact_publisher_mapping_retains_unicode_and_crlf() {
    let fixture = Fixture::new();
    let markdown = format!("Résumé\r\n```bnf\r\n{ANCHOR}\r\n  {DAMAGED}\r\n```\r\n");
    let result = convert(
        &fixture,
        &markdown,
        &format!("Cover\x0c{ANCHOR}\n{PUBLISHER}"),
    );
    assert!(result.status.success(), "{:?}", result.stderr);
    let recovered = fs::read(fixture.0.join("recovered/original.md")).unwrap();
    assert_eq!(recovered, markdown.replace(DAMAGED, PUBLISHER).as_bytes());
    let provenance: Value = serde_json::from_slice(
        &fs::read(fixture.0.join("recovered/conversion-provenance.json")).unwrap(),
    )
    .unwrap();
    let edits = provenance["edits"].as_array().unwrap();
    assert_eq!(edits.len(), 1);
    let edit = &edits[0];
    assert_eq!(edit["pdf_page"], 2);
    assert_eq!(edit["pdf_extracted_line"], 2);
    assert_eq!(edit["markdown_line"], 4);
    let offset = edit["original_byte_offset"].as_u64().unwrap() as usize;
    let mut expected = markdown.as_bytes().to_vec();
    expected.insert(offset, b'\'');
    assert_eq!(recovered, expected);
    assert_eq!(
        fs::read(fixture.0.join("original.md")).unwrap(),
        markdown.as_bytes()
    );
}

#[test]
fn unmatched_ambiguous_and_different_publisher_text_never_writes_a_conversion() {
    let markdown = format!("```\n{ANCHOR}\n{DAMAGED}\n```\n");
    let exact = format!("{ANCHOR}\n{PUBLISHER}");
    for (input, publisher) in [
        (markdown.clone(), PUBLISHER.into()),
        (markdown.clone(), format!("{exact}\x0c{exact}")),
        (markdown.clone(), exact.replace(r"\r", r"\n")),
        (markdown.repeat(2), exact.clone()),
        (DAMAGED.into(), exact),
    ] {
        let fixture = Fixture::new();
        let result = convert(&fixture, &input, &publisher);
        assert!(!result.status.success());
        assert!(!fixture.0.join("recovered").exists());
        assert_eq!(
            fs::read_to_string(fixture.0.join("original.md")).unwrap(),
            input
        );
    }
}

#[test]
fn original_workshop_rows_survive_publication_and_reject_borrowed_authority() {
    let fixture = Fixture::new();
    let guide = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/qualification/fixtures/catalogue-authority");
    let source = fixture.0.join("field-directory.md");
    fs::copy(guide.join("field-directory.md"), &source).unwrap();
    let unpack = Command::new("xz")
        .arg("-dc")
        .arg(guide.join("field-directory-control-ir.json.xz"))
        .output()
        .unwrap();
    assert!(unpack.status.success());
    let ir = fixture.0.join("original.json");
    fs::write(&ir, unpack.stdout).unwrap();
    let reader = env!("CARGO_BIN_EXE_aifix_message_context");
    let qualify = env!("CARGO_BIN_EXE_aifix_qualify");
    let command = |cmd: &mut Command| {
        let output = cmd.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    let master = fixture.0.join("field-directory_messages-json-ir");
    command(
        Command::new(reader)
            .arg("--batch-json")
            .args([&source, &ir, &master]),
    );
    command(
        Command::new(reader)
            .arg("--generate-from-json")
            .arg(master.join("manifest.json"))
            .arg("--output")
            .arg(fixture.0.join("generated")),
    );
    let reference = fixture.0.join("reference.json");
    command(
        Command::new(qualify)
            .arg("loss-reference")
            .arg(&source)
            .arg(guide.join("field-directory"))
            .arg(&reference),
    );
    let result = fixture.0.join("occurrences.json");
    command(
        Command::new(qualify)
            .arg("catalogue-occurrences")
            .arg(&fixture.0)
            .arg(&reference)
            .arg("-")
            .arg(&result),
    );
    let observed: Value = serde_json::from_slice(&fs::read(result).unwrap()).unwrap();
    assert_eq!(observed["totals"]["true operative"], 3);
    assert_eq!(observed["totals"]["false operative"], 2);
    assert_eq!(observed["ungraded_operative_owners"], json!([]));
    let rows = observed["occurrences"].as_array().unwrap();
    let state: Vec<_> = rows.iter().filter(|v| v["spelling"] == "STATE").collect();
    assert_eq!(state.len(), 2);
    assert_ne!(state[0]["owners"], state[1]["owners"]);
    assert_ne!(
        state[0]["exact_graph_evidence"],
        state[1]["exact_graph_evidence"]
    );
    let checks = fixture.0.join("checks");
    command(
        Command::new(qualify)
            .arg("catalogue-readers")
            .arg(&fixture.0)
            .arg(&ir)
            .args([reader, reader, "965", "526"])
            .arg(&checks),
    );
    let checked: Value =
        serde_json::from_slice(&fs::read(checks.join("results.json")).unwrap()).unwrap();
    assert_eq!(checked["original_candidate_exits"], json!([0, 0]));
    assert_eq!(checked["moved_candidate_exits"], json!([1, 1]));
    assert_eq!(checked["stale_candidate_exits"], json!([1, 1]));
}

#[test]
fn archived_replay_matches_each_receipt_once_and_forwards_only_the_new_request() {
    let fixture = Fixture::new();
    let archive = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/qualification/fixtures/wire-applicability-continuation.tar.xz");
    assert!(
        Command::new("tar")
            .arg("-xJf")
            .arg(archive)
            .arg("-C")
            .arg(&fixture.0)
            .status()
            .unwrap()
            .success()
    );
    let receipts = fixture.0.join("continuation/receipts");
    let source = fs::read_dir(fixture.0.join("document"))
        .unwrap()
        .filter_map(|entry| {
            let path = entry.unwrap().path();
            path.extension()
                .is_some_and(|ext| ext == "md")
                .then_some(path)
        })
        .next()
        .unwrap();
    let expected: Value =
        serde_json::from_slice(&fs::read(receipts.join("00049.request.json")).unwrap()).unwrap();
    let response = fs::read(receipts.join("00049.reply.json")).unwrap();
    let provider = Provider::start(move |request| {
        let Ok(request) = serde_json::from_slice::<Value>(&request.body) else {
            return Response::error(400, "Invalid native request");
        };
        if request != expected {
            return Response::error(409, "Unexpected native request");
        }
        Response {
            status: 200,
            body: response.clone(),
        }
    })
    .unwrap();
    let endpoint = provider.endpoint();
    let port = endpoint
        .strip_prefix("http://127.0.0.1:")
        .unwrap()
        .split('/')
        .next()
        .unwrap();
    let result_dir = fixture.0.join("comparison");
    let result = Command::new(env!("CARGO_BIN_EXE_aifix_qualify"))
        .arg("replay")
        .arg(env!("CARGO_BIN_EXE_aifix"))
        .args([&source, &receipts, &result_dir])
        .args([
            "1",
            "48",
            "--cache-model",
            "Qwen3-4B-Instruct-2507-Q4_K_M-aiagents14",
            "--audit-cache-from",
        ])
        .arg(&fixture.0)
        .args(["--local-comparison-port", port])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(provider.requests(), 1);
    let summary: Value =
        serde_json::from_slice(&fs::read(result_dir.join("result.json")).unwrap()).unwrap();
    assert_eq!(summary["replayed"], 48);
    assert_eq!(summary["inference_calls"], 1);
    assert_eq!(summary["provider_errors"], 0);
    let report: Value = serde_json::from_slice(
        &fs::read(result_dir.join("document/generated/manifest.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(report["counts"]["independently_verified_scopes"], 13);
    assert_eq!(report["counts"]["failed_verification_scopes"], 0);
}

#[test]
fn field_publication_counts_absent_and_populated_record_maps() {
    let dir = Fixture::new();
    let inputs = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/qualification/fixtures/measure-selector");
    let context = env!("CARGO_BIN_EXE_aifix_message_context");
    let qualifier = env!("CARGO_BIN_EXE_aifix_qualify");
    for (name, records) in [("source-only", 0), ("conditional", 6)] {
        let master = dir.0.join(format!("{name}-master"));
        let generated = dir.0.join(format!("{name}-generated"));
        let results = dir.0.join(format!("{name}-comparison"));
        assert!(
            Command::new(context)
                .arg("--batch-json")
                .arg(inputs.join("source.md"))
                .arg(inputs.join(format!("{name}-ir.json")))
                .arg(&master)
                .status()
                .unwrap()
                .success()
        );
        assert!(
            Command::new(context)
                .arg("--generate-from-json")
                .arg(master.join("manifest.json"))
                .arg("--output")
                .arg(&generated)
                .status()
                .unwrap()
                .success()
        );
        assert!(
            Command::new(qualifier)
                .args(["field-publication", "pair"])
                .args([&master, &generated, &master, &generated, &results])
                .status()
                .unwrap()
                .success()
        );
        let report: Value =
            serde_json::from_slice(&fs::read(results.join("results.json")).unwrap()).unwrap();
        assert_eq!(report["old_records"], records);
        assert_eq!(report["new_records"], records);
        assert_eq!(report["verified_scopes"], 0);
        assert_eq!(report["gains"], json!([]));
    }
}

#[test]
fn live_trace_comparison_locates_the_first_changed_acquisition_boundary() {
    let fixture = Fixture::new();
    let source = b"abc";
    let digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    for (arm, messages) in [
        (
            "control",
            vec![("Question A", "one"), ("Question B", "two")],
        ),
        (
            "candidate",
            vec![
                ("Question A", "different"),
                ("Question C", "two"),
                ("Question D", "three"),
            ],
        ),
    ] {
        let run = fixture.0.join(arm);
        fs::create_dir_all(run.join("receipts")).unwrap();
        fs::create_dir(run.join("document")).unwrap();
        fs::write(run.join("document/leaf.md"), source).unwrap();
        fixture.put(&format!("{arm}/results.json"),json!({"child_exit":0,"http_failures":0,"source_copy_equal":true,
            "source_sha256":digest,"mode":"fresh_native","model":"Local","cache_identity":"Local-seed1",
            "binary_sha256":arm,"requests":messages.len()}));
        for (index, (input, answer)) in messages.iter().enumerate() {
            let turn = index + 1;
            fixture.put(
                &format!("{arm}/receipts/{turn:05}.request.json"),
                json!({"model":"Local","messages":[{"role":"user","content":input}]}),
            );
            fixture.put(&format!("{arm}/receipts/{turn:05}.reply.json"),json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":answer}}]}));
        }
    }
    let request = fixture.0.join("candidate/receipts/00001.request.json");
    let mut raw = fs::read(&request).unwrap();
    raw.push(b' ');
    fs::write(request, raw).unwrap();
    let run = |out: &str| {
        Command::new(env!("CARGO_BIN_EXE_aifix_qualify"))
            .current_dir(&fixture.0)
            .args(["compare-recordings", "control", "candidate", out])
            .output()
            .unwrap()
    };
    let valid = run("compared");
    assert!(
        valid.status.success(),
        "{}",
        String::from_utf8_lossy(&valid.stderr)
    );
    let report: Value =
        serde_json::from_slice(&fs::read(fixture.0.join("compared/results.json")).unwrap())
            .unwrap();
    assert_eq!(report["common_ordinals"], 2);
    assert_eq!(report["identical_requests"], 1);
    assert_eq!(report["identical_request_bytes"], 0);
    assert_eq!(report["identical_choices"], 1);
    assert_eq!(report["identical_full_choice_arrays"], 1);
    assert_eq!(
        report["candidate_request_temperatures"]["server_default"],
        2
    );
    assert_eq!(report["changed_choices_on_identical_requests"], 1);
    assert_eq!(report["first_changed_choice"]["turn"], 1);
    assert_eq!(report["first_changed_request"]["turn"], 2);

    let result = fixture.0.join("candidate/results.json");
    let mut profile: Value = serde_json::from_slice(&fs::read(result).unwrap()).unwrap();
    profile["cache_identity"] = json!("unrelated");
    fixture.put("candidate/results.json", profile);
    let mismatch = run("different-profile");
    assert!(!mismatch.status.success());
    assert!(String::from_utf8_lossy(&mismatch.stderr).contains("cache_identity"));
    fs::remove_file(fixture.0.join("candidate/receipts/00002.request.json")).unwrap();
    let missing = run("missing-request");
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("missing expected requests"));
    assert!(!fixture.0.join("missing-request").exists());
}

#[test]
fn neutral_source_audit_keeps_reservations_out_of_operative_properties() {
    let fixture = Fixture::new();
    let inputs = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/qualification/fixtures/document-loss");
    let source = inputs.join("weighbridge.md");
    let guide = inputs.join("weighbridge");
    let reference = fixture.0.join("reference.json");
    let coverage = fixture.0.join("coverage.json");
    let qualifier = env!("CARGO_BIN_EXE_aifix_qualify");
    let generated = Command::new(qualifier)
        .arg("loss-reference")
        .args([&source, &guide, &reference])
        .output()
        .unwrap();
    assert!(generated.status.success(), "{:?}", generated.stderr);
    let parsed: Value = serde_json::from_slice(&fs::read(&reference).unwrap()).unwrap();
    let candidates = parsed["candidates"].as_array().unwrap();
    let spare = candidates.iter().find(|c| c["token"] == "SPARE").unwrap();
    assert_eq!(spare["role"], "reserved");
    let properties = parsed["properties"].as_array().unwrap();
    assert!(!properties.iter().any(|p| p["owner"] == "SPARE"));
    assert!(properties.iter().any(|p| p["owner"] == "CHECK"
        && p["binding"] == "offset"
        && p["property"] == "range"
        && p["expected"] == "-4..7"));
    let graded = Command::new(qualifier)
        .arg("loss-coverage")
        .args([&source, &reference, &guide, &coverage])
        .output()
        .unwrap();
    assert!(graded.status.success(), "{:?}", graded.stderr);
    let ledger: Value = serde_json::from_slice(&fs::read(coverage).unwrap()).unwrap();
    let total: u64 = ledger["disjoint_byte_counts"]
        .as_object()
        .unwrap()
        .values()
        .map(|n| n.as_u64().unwrap())
        .sum();
    assert_eq!(total, fs::metadata(&source).unwrap().len());
    assert!(
        ledger["nonclaims"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["owner"] == "READ" && p["scope"] == "service" && p["property"] == "gross")
    );
}
