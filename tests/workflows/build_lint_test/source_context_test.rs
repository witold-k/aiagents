// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

#[path = "../../../src/bin/aifix_qualify/provider.rs"]
mod provider;

use aiagents::config::{AIProvider, Config};
use provider::{Provider, Request, Response};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const AIFIX: &str = env!("CARGO_BIN_EXE_aifix");
const WRONG: &str = "pub fn default_limit() -> &'static str { \"12\" }";
const FIXED: &str = "pub fn default_limit() -> usize { 12 }";
const DOCUMENT: &str = "# Color

The indicator label is blue.
";

struct Project {
    root: PathBuf,
    cargo_color: Option<&'static str>,
}

impl Project {
    fn new(name: &str) -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/source-context-fixtures")
            .join(format!("{}-{name}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        Self {
            root,
            cargo_color: None,
        }
    }

    fn put(&self, name: &str, data: impl AsRef<[u8]>) {
        let path = self.root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }

    fn add_irrelevant_files(&self) {
        for index in 0..1000 {
            self.put(
                &format!("irrelevant/never_requested_{index:04}.rs"),
                "pub const IRRELEVANT_FILE_CONTENT: usize = 9;",
            );
        }
    }

    fn run(
        &self,
        bin: &Path,
        args: &[&str],
        mut answer: impl FnMut(&Value) -> Option<String> + Send + 'static,
    ) -> Capture {
        let capture = Arc::new(Mutex::new(Vec::new()));
        let requests = capture.clone();
        let server = Provider::start(move |request: Request| {
            assert_eq!(request.method, "POST");
            assert_eq!(request.path, "/v1/chat/completions");
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            let reply = answer(&body);
            requests.lock().unwrap().push(request.body);
            match reply {
                Some(content) => Response {
                    status: 200,
                    body: json!({"choices":[{"message":{"content":content}}]})
                        .to_string()
                        .into_bytes(),
                },
                None => Response::error(400, "Unexpected test request"),
            }
        })
        .unwrap();
        let config = Config {
            provider: "source-context-fixture".into(),
            providerlist: vec![AIProvider {
                name: "source-context-fixture".into(),
                active: true,
                endpoint: server.endpoint(),
                model: "scripted-fixture".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        self.put("aifix-fixture.json", serde_json::to_vec(&config).unwrap());
        let started = Instant::now();
        let output = Command::new(bin)
            .current_dir(&self.root)
            .env("GIT_CEILING_DIRECTORIES", self.root.parent().unwrap())
            // These projects have no dependencies. A separate Cargo home keeps
            // concurrent test runs from adding shared-cache lock output.
            .env("CARGO_HOME", self.root.join("cargo-home"))
            .envs(self.cargo_color.map(|color| ("CARGO_TERM_COLOR", color)))
            .args(["-c", "aifix-fixture.json", "-f", "."])
            .args(args)
            .output()
            .unwrap();
        let elapsed = started.elapsed();
        assert_eq!(server.requests(), capture.lock().unwrap().len());
        drop(server);
        let requests = Arc::try_unwrap(capture).unwrap().into_inner().unwrap();
        let log = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.status.success(), "{log}");
        Capture {
            requests,
            elapsed,
            log,
        }
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

struct Capture {
    requests: Vec<Vec<u8>>,
    elapsed: Duration,
    log: String,
}

impl Capture {
    fn report(&self, name: &str) {
        let lengths: Vec<_> = self.requests.iter().map(Vec::len).collect();
        let bytes: usize = lengths.iter().sum();
        println!(
            "{name}: {} requests, {bytes} body bytes {lengths:?}, {:.3}s",
            lengths.len(),
            self.elapsed.as_secs_f64()
        );
        if let Some(directory) = std::env::var_os("AIFIX_CONTEXT_CAPTURE_DIR") {
            let directory = PathBuf::from(directory).join(name);
            fs::create_dir_all(&directory).unwrap();
            for (index, request) in self.requests.iter().enumerate() {
                fs::write(
                    directory.join(format!("{:02}.request.json", index + 1)),
                    request,
                )
                .unwrap();
            }
            fs::write(directory.join("run.log"), &self.log).unwrap();
            fs::write(
                directory.join("metrics.json"),
                json!({
                    "provider": "scripted-fixture",
                    "requests": self.requests.len(),
                    "request_bytes": lengths,
                    "total_request_bytes": bytes,
                    "elapsed_ms": self.elapsed.as_millis(),
                    "prompt_tokens": null,
                    "completion_tokens": null,
                })
                .to_string(),
            )
            .unwrap();
        }
    }

    fn assert_no_inventory(&self) {
        for request in &self.requests {
            let wire = String::from_utf8_lossy(request);
            for marker in [
                "=== FILE LIST ===",
                "SOURCE NAVIGATION",
                "never_requested_",
                "IRRELEVANT_FILE_CONTENT",
            ] {
                assert!(!wire.contains(marker), "Unexpected {marker}: {wire}");
            }
        }
    }

    fn contents(&self, index: usize) -> String {
        prompt(&serde_json::from_slice(&self.requests[index]).unwrap())
    }
}

fn prompt(body: &Value) -> String {
    body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|message| message["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn baseline_binary() -> Option<PathBuf> {
    std::env::var_os("AIFIX_CONTEXT_BASELINE").map(PathBuf::from)
}

fn repair(project: &Project, bin: &Path, lookup_before_design: bool) -> Capture {
    project.put(
        "Cargo.toml",
        "[package]\nname = \"context-fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    project.put(
        "src/lib.rs",
        concat!(
            "mod settings;\n",
            "pub fn limit() -> usize { settings::default_limit() }\n",
            "#[cfg(test)]\nmod tests {\n",
            "    #[test]\n    fn expected_limit() { assert_eq!(super::limit(), 12); }\n",
            "}\n",
        ),
    );
    project.put("src/settings.rs", format!("{WRONG}\n"));
    let mut apply_turn = 0;
    let capture = project.run(bin, &["-t", "fix_code"], move |request| {
        let request = prompt(request);
        let response = if request.starts_with("# Code Fix Source Selection") {
            if lookup_before_design {
                "src/lib.rs\nSYMBOL: settings::default_limit"
            } else {
                "src/lib.rs"
            }
        } else if request.starts_with("# Code Fix Diagnosis") {
            if lookup_before_design && request.contains("return one line in the form SYMBOL:") {
                "SYMBOL: settings::default_limit"
            } else {
                "The settings function returns the wrong type for the usize result."
            }
        } else if request.starts_with("# Code Fix Design") {
            "Make default_limit in the settings module return the usize value 12."
        } else if request.starts_with("# Code Fix Critique") {
            "ACCEPT"
        } else if request.starts_with("# Code Fix Synthesis") {
            "1"
        } else if request.starts_with("# Code-Fixing Agent") {
            apply_turn += 1;
            return match apply_turn {
                1 | 2 => Some(json!({"action":"load_file_by_symbol","symbol":"settings::default_limit"}).to_string()),
                3 => Some(json!({"action":"save_file_part","file":"src/settings.rs","index":0,"original":WRONG,"content":FIXED}).to_string()),
                4 => Some(json!({"action":"done"}).to_string()),
                _ => None,
            };
        } else {
            return None;
        };
        Some(response.into())
    });
    assert_eq!(
        fs::read_to_string(project.root.join("src/settings.rs")).unwrap(),
        format!("{FIXED}\n")
    );
    assert!(capture.log.contains("## [BLT] LINT"), "{}", capture.log);
    assert!(capture.log.contains("## [BLT] TEST"), "{}", capture.log);
    capture
}

#[test]
fn repair_requests_use_actual_diagnostics_and_bounded_symbol_results() {
    let project = Project::new("repair");
    let bin = Path::new(AIFIX);
    let baseline = baseline_binary();
    let baseline_small = baseline.as_ref().map(|bin| repair(&project, bin, false));
    let small = repair(&project, bin, false);
    let dependent = repair(&project, bin, true);
    project.add_irrelevant_files();
    let baseline_large = baseline.as_ref().map(|bin| repair(&project, bin, false));
    let large = repair(&project, bin, false);

    small.report("repair-candidate-small");
    large.report("repair-candidate-large");
    dependent.report("repair-candidate-dependency-diagnosis");
    for candidate in [&small, &dependent, &large] {
        candidate.assert_no_inventory();
        assert!(candidate.contents(0).contains("SOURCE EXCERPT: src/lib.rs"));
        assert!(candidate.contents(0).contains("settings::default_limit"));
        let last_before_edit = candidate.contents(candidate.requests.len() - 2);
        assert!(last_before_edit.contains("src/settings.rs"));
        assert_eq!(last_before_edit.matches(WRONG).count(), 1);
        assert!(last_before_edit.contains("Repeated result. See tool response"));
        assert!(
            !candidate
                .contents(candidate.requests.len() - 1)
                .contains("SOURCE EXCERPT: src/settings.rs")
        );
    }
    assert_eq!(dependent.requests.len(), small.requests.len() + 1);
    assert!(
        dependent
            .contents(1)
            .contains("SOURCE EXCERPT: src/settings.rs")
    );
    assert_eq!(small.requests.len(), 8);
    assert_eq!(small.requests.len(), large.requests.len());
    assert_eq!(small.requests, large.requests);

    if let (Some(small), Some(large)) = (baseline_small, baseline_large) {
        assert!(small.contents(0).contains("=== FILE LIST ==="));
        assert!(large.contents(0).contains("never_requested_0999.rs"));
        assert!(large.contents(0).len() > small.contents(0).len() + 10_000);
        small.report("repair-baseline-small");
        large.report("repair-baseline-large");
        repair(&project, baseline.as_ref().unwrap(), true)
            .report("repair-baseline-dependency-diagnosis");
    }
}

#[test]
fn repair_context_is_identical_with_and_without_cargo_color() {
    let mut project = Project::new("repair-color");
    let bin = Path::new(AIFIX);
    project.cargo_color = Some("never");
    let plain = repair(&project, bin, true);
    project.cargo_color = Some("always");
    let colored = repair(&project, bin, true);
    plain.report("repair-plain");
    colored.report("repair-colored");

    for candidate in [&plain, &colored] {
        candidate.assert_no_inventory();
        let first = candidate.contents(0);
        assert!(first.contains("error[E0308]: mismatched types"));
        assert!(first.contains("--> src/lib.rs:2:"));
        assert!(first.contains("SOURCE EXCERPT: src/lib.rs"));
        assert!(
            candidate
                .contents(1)
                .contains("SOURCE EXCERPT: src/settings.rs")
        );
    }
    assert_eq!(plain.requests.len(), 9);
    for index in 0..plain.requests.len() {
        assert_eq!(
            plain.requests[index],
            colored.requests[index],
            "turn {}",
            index + 1
        );
    }
    assert_eq!(plain.requests.len(), colored.requests.len());
}

#[test]
fn document_review_keeps_explicit_input_and_scoped_tool_history() {
    let project = Project::new("review");
    project.put(
        "Cargo.toml",
        "[package]\nname = \"review-fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    project.put("src/lib.rs", "// Review fixture target.\n");
    project.put("notes/selected.md", DOCUMENT);
    project.put("AGENTS.md", "Use the supplied review criteria.");
    project.add_irrelevant_files();

    let run = |bin: &Path| {
        let mut turn = 0;
        project.run(bin, &["-t", "review_doc", "-l", "rust", "-s", "notes/selected.md"], move |request| {
            turn += 1;
            match turn {
                1 if prompt(request).contains(DOCUMENT) => Some(json!({"action":"list_dir","path":"notes","prefix":"selected"}).to_string()),
                1 => Some(json!({"action":"load_file","file":"notes/selected.md"}).to_string()),
                2 if prompt(request).contains(DOCUMENT) => Some(json!({"action":"save_file","file":"notes/selected.md.review.md","note":"Record review finding.","content":"# Completeness & Omissions\nThe indication has no timing requirement.\n"}).to_string()),
                _ => None,
            }
        })
    };
    if let Some(bin) = baseline_binary() {
        let baseline = run(&bin);
        baseline.report("review-baseline-large");
        fs::remove_file(project.root.join("notes/selected.md.review.md")).unwrap();
    }
    let candidate = run(Path::new(AIFIX));
    candidate.assert_no_inventory();
    assert!(candidate.contents(0).contains(DOCUMENT));
    assert!(
        candidate
            .contents(0)
            .contains("Use the supplied review criteria.")
    );
    assert_eq!(candidate.contents(1).matches(DOCUMENT).count(), 1);
    assert!(candidate.contents(1).contains("selected.md"));
    assert!(project.root.join("notes/selected.md.review.md").is_file());
    assert_eq!(
        fs::read_to_string(project.root.join("notes/selected.md")).unwrap(),
        DOCUMENT
    );
    candidate.report("review-candidate-large");
}

#[test]
fn document_extraction_preserves_original_input_without_an_inventory() {
    let extract = |bin: &Path, name| {
        let project = Project::new(name);
        project.put("source.md", DOCUMENT);
        project.add_irrelevant_files();
        let capture = project.run(
            bin,
            &[
                "-t",
                "extract_message_tables",
                "-a",
                "source.md",
                "--no-codegen",
            ],
            |request| {
                let request = prompt(request);
                if request.contains("Extract the relevant atomic assertions")
                    || request.contains("Find relevant atomic assertions missing")
                {
                    Some(r#"{"facts":[]}"#.into())
                } else {
                    None
                }
            },
        );
        assert_eq!(
            fs::read_to_string(project.root.join("source.md")).unwrap(),
            DOCUMENT
        );
        capture
    };
    let candidate = extract(Path::new(AIFIX), "extract-candidate");
    candidate.assert_no_inventory();
    assert!(
        candidate
            .contents(0)
            .contains("The indicator label is blue.")
    );
    candidate.report("extraction-candidate-large");
    if let Some(bin) = baseline_binary() {
        let baseline = extract(&bin, "extract-baseline");
        assert_eq!(baseline.requests, candidate.requests);
        baseline.report("extraction-baseline-large");
    }
}

#[test]
fn module_documentation_preserves_the_explicit_source() {
    let project = Project::new("module-doc");
    project.put(
        "Cargo.toml",
        "[package]\nname = \"module-doc-fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    const SOURCE: &str = "pub fn hours_in_week() -> u32 { 7 * 24 }\n";
    const OVERVIEW: &str = "//! Calendar units used for weekly scheduling.\n\n";
    let documented = format!("{OVERVIEW}{SOURCE}");
    project.add_irrelevant_files();
    let run = |bin: &Path| {
        project.put("src/lib.rs", SOURCE);
        let mut saved = false;
        let documented = documented.clone();
        let capture = project.run(
            bin,
            &["-t", "write_module_doc", "-s", "src/lib.rs"],
            move |request| {
                if saved {
                    return Some(
                        json!({"action":"done", "note":"Module overview added."}).to_string(),
                    );
                }
                if !prompt(request).contains(SOURCE) {
                    return Some(json!({"action":"load_file","file":"src/lib.rs"}).to_string());
                }
                saved = true;
                Some(
                    json!({
                        "action":"save_file", "file":"src/lib.rs",
                        "note":"Describe the module", "content":documented,
                    })
                    .to_string(),
                )
            },
        );
        assert_eq!(
            fs::read_to_string(project.root.join("src/lib.rs")).unwrap(),
            format!("{OVERVIEW}{SOURCE}")
        );
        capture
    };
    let candidate = run(Path::new(AIFIX));
    candidate.assert_no_inventory();
    assert_eq!(candidate.contents(0).matches(SOURCE).count(), 1);
    candidate.report("module-doc-candidate-large");
    if let Some(bin) = baseline_binary() {
        let baseline = run(&bin);
        baseline.report("module-doc-baseline-large");
    }
}
