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
        "Historical command: python3 oracle.py",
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
