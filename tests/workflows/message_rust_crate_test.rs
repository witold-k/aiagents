// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::super::RuntimePart;
use super::*;

fn body(source: &str) -> RustModule {
    RustModule {
        body: source.to_owned(),
        ..Default::default()
    }
}

fn origin() -> Origin<'static> {
    Origin {
        document: "Example.md",
        source: "source",
        snapshot: "test_snapshot",
        policy: json!({}),
    }
}

fn scope(module: &str) -> Scope<'_> {
    Scope {
        public_name: None,
        prepared: &Value::Null,
        examples: &[],
        module,
        entity: module,
        name: None,
        selector: None,
        scope: "codec",
        transport: false,
        contract: "contract",
        rejections: Vec::new(),
    }
}

#[test]
fn shared_runtime_is_emitted_once_and_integration_modules_are_discovered() {
    let source = RustModule {
        body: String::new(),
        runtime: [RuntimePart::Integer, RuntimePart::ParseError].into(),
        ..Default::default()
    };
    let mut krate = Crate::default();
    for module in ["first", "second"] {
        krate.add(
            scope(module),
            &source,
            "assert_eq!(Integer::parse(\"004\").unwrap().as_str(), \"4\");".into(),
        );
    }
    let files = krate.render(&origin(), "example_messages");
    assert_eq!(
        files
            .values()
            .map(|rust| rust.matches("pub struct Integer(").count())
            .sum::<usize>(),
        1
    );
    assert_eq!(
        files
            .keys()
            .filter(|file| file.starts_with("tests/scopes/"))
            .count(),
        2
    );
    assert!(files["src/messages/first.rs"].contains("pub use crate::runtime::{Integer}"));
    assert!(files["src/messages/second.rs"].contains("pub use crate::runtime::{Integer}"));
}

#[test]
fn crate_manifest_identifies_master_policy_and_scope_evidence() {
    let contract = json!({
        "records": {"record:a": {}, "record:b": {}},
        "nodes": [{"kind": "evidence", "id": "evidence:4:8", "span": {"start": 4, "end": 8}},
                  {"kind": "declaration", "id": "declaration:2"}]
    });
    let mut krate = Crate::default();
    let mut scope = scope("alpha");
    scope.prepared = &contract;
    let spans = vec![2..6, 8..9];
    scope.examples = &spans;
    krate.add(
        scope,
        &body("pub struct Message;"),
        "let _ = Message;".into(),
    );
    let files = krate.render(&origin(), "alpha");
    let manifest: Value = serde_json::from_str(&files["generation.json"]).unwrap();
    assert_eq!(manifest["master_snapshot"], "test_snapshot");
    let alpha = &manifest["scopes"]["messages::alpha"];
    assert_eq!(alpha["semantic_records"], json!(["record:a", "record:b"]));
    assert_eq!(
        alpha["source_evidence"],
        json!({"evidence:4:8": {"start":4,"end":8}})
    );
    assert_eq!(alpha["source_example_spans"], json!(spans));
    assert_eq!(
        alpha["source_example_coverage"],
        "original_source_examples_executed"
    );
}

#[test]
fn long_document_names_with_a_shared_prefix_identify_distinct_packages() {
    let prefix = "Long document name with a common stem ".repeat(3);
    assert_ne!(
        package_name(&format!("{prefix}A.md")),
        package_name(&format!("{prefix}B.md"))
    );
}

#[test]
fn cargo_integration_failure_keeps_the_crate_out_of_publication() {
    let scratch =
        std::env::temp_dir().join(format!("aiagents-failed-cargo-{}", std::process::id()));
    fs::create_dir(&scratch).unwrap();
    let mut krate = Crate::default();
    krate.add(
        scope("example"),
        &body("pub fn encode() -> u8 { 1 }"),
        "assert_eq!(encode(), 2);".into(),
    );
    let report = krate.publish(&scratch, &origin());
    let empty = fs::read_dir(&scratch).unwrap().next().is_none();
    fs::remove_dir(&scratch).unwrap();
    assert_eq!(
        report.outcomes["example"],
        CodecVerification::BehaviorFailed
    );
    assert_eq!(report.report["status"], "qualification_failed");
    assert!(report.report.get("path").is_none());
    assert!(empty);
}

#[test]
fn existing_publication_rejects_unqualified_cargo_inputs_and_preserves_them() {
    let scratch =
        std::env::temp_dir().join(format!("aiagents-crate-inventory-{}", std::process::id()));
    fs::create_dir(&scratch).unwrap();
    let staged = scratch.join("stage");
    let published = scratch.join("published");
    for path in [&staged, &published] {
        fs::create_dir(path).unwrap();
        fs::write(path.join("Cargo.toml"), "[workspace]").unwrap();
    }
    fs::create_dir(published.join("target")).unwrap();
    assert!(verify_existing(&staged, &published).is_ok());
    fs::write(published.join("build.rs"), "fn main() {}").unwrap();
    assert!(verify_existing(&staged, &published).is_err());
    assert!(published.join("build.rs").is_file());
    fs::remove_dir_all(scratch).unwrap();
}

#[test]
fn shared_cargo_build_isolates_failed_scopes_and_requalifies_the_survivors() {
    let scratch = std::env::temp_dir().join(format!("aiagents-mixed-cargo-{}", std::process::id()));
    fs::create_dir(&scratch).unwrap();
    let mut krate = Crate::default();
    for (module, code, test) in [
        (
            "passing",
            "pub fn encode() -> u8 { 1 }",
            "assert_eq!(encode(), 1);",
        ),
        (
            "wrong_bytes",
            "pub fn encode() -> u8 { 1 }",
            "assert_eq!(encode(), 3);",
        ),
        (
            "invalid_code",
            "pub fn encode() -> u8 { true }",
            "assert_eq!(encode(), 1);",
        ),
    ] {
        krate.add(scope(module), &body(code), test.into());
    }
    let result = krate.publish(&scratch, &origin());
    assert_eq!(
        result.outcomes["invalid_code"],
        CodecVerification::CompilationFailed
    );
    assert_eq!(
        result.outcomes["wrong_bytes"],
        CodecVerification::BehaviorFailed
    );
    assert_eq!(result.outcomes["passing"], CodecVerification::Verified);
    assert_eq!(result.report["verified_modules"], 1);
    let path = scratch.join(result.report["path"].as_str().unwrap());
    assert_eq!(fs::read_dir(&scratch).unwrap().count(), 1);
    assert!(path.join("tests/scopes/passing.rs").is_file());
    assert!(!path.join("src/messages/invalid_code.rs").exists());
    assert!(!path.join("src/messages/wrong_bytes.rs").exists());
    fs::remove_dir_all(scratch).unwrap();
}

#[test]
fn public_names_disambiguate_case_keywords_and_reserved_scope_modules() {
    let labels = [
        ("one", "X"),
        ("two", "x"),
        ("three", "type"),
        ("four", "GET-Time"),
        ("five", "Get Time"),
        ("six", "Internal"),
    ]
    .into();
    let names = public_names(&labels, ["internal".into()].into());
    assert_eq!(names["one"], "x_upper");
    assert_eq!(names["two"], "x_lower");
    assert_eq!(names["three"], "type_");
    assert_eq!(names["four"], "get_time_four");
    assert_eq!(names["five"], "get_time_five");
    assert_eq!(names["six"], "internal_2");
}

#[test]
fn unavailable_cargo_tools_and_failed_contracts_have_distinct_status() {
    assert_eq!(
        cargo_failure("clippy", "the clippy component is not installed"),
        CodecVerification::CompilerUnavailable
    );
    assert_eq!(
        cargo_failure("check", "could not compile example due to a type error"),
        CodecVerification::CompilationFailed
    );
    assert_eq!(
        cargo_failure("test", "could not execute process"),
        CodecVerification::ExecutionUnavailable
    );
    assert_eq!(
        cargo_failure("test", "error: test failed"),
        CodecVerification::BehaviorFailed
    );
}

#[test]
fn failing_relationship_with_passing_scopes_is_reported_as_a_collection_conflict() {
    let path = std::env::temp_dir().join(format!("aiagents-pair-conflict-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let mut library = Crate::default();
    for (name, role, args) in [
        ("queries", "application_request_codec", "_input: &[u8]"),
        (
            "answers",
            "application_success_response_codec",
            "_input: &[u8], _sequence: u8",
        ),
    ] {
        let mut scope = scope(name);
        scope.entity = "same-message";
        scope.scope = role;
        let rust = format!(
            "pub struct Message; impl Message {{ pub fn sequence(&self) -> u8 {{ 1 }} }} pub fn decode({args}) -> Result<Message, std::io::Error> {{ Ok(Message) }}"
        );
        let mut cases: ContractTests = "assert_eq!(Message.sequence(), 1);".into();
        cases.packet = Some(vec![1]);
        library.add(scope, &body(&rust), cases);
    }
    let result = library.publish(&path, &origin());
    assert_eq!(
        result.report["reason"], "behavior_failed",
        "{}",
        result.report
    );
    assert_eq!(
        result.outcomes.values().copied().collect::<BTreeSet<_>>(),
        [CodecVerification::CollectionConflict].into()
    );
    assert!(fs::read_dir(&path).unwrap().next().is_none());
    fs::remove_dir(path).unwrap();
}

#[test]
fn configured_runtime_is_shared_and_requalified_when_its_contents_change() {
    use super::super::message_rust_module::{Component, ComponentUse, Fragment};
    let scratch = std::env::temp_dir().join(format!(
        "aiagents-configured-runtime-{}",
        std::process::id()
    ));
    fs::create_dir(&scratch).unwrap();
    let publish = |byte: u8, expected: u8| {
        let mut library = Crate::default();
        for name in ["alpha", "beta"] {
            let code = RustModule {
                body: "pub fn ending() -> u8 { END }".into(),
                components: vec![ComponentUse {
                    definition: Component {
                        module: "syntax",
                        record: "syntax:shared".into(),
                        common: Fragment {
                            source: format!("pub(crate) const END: u8 = {byte};"),
                            ..Default::default()
                        },
                        decode: Fragment::default(),
                    },
                    receive: false,
                    alias: None,
                    used_outside_type: false,
                }],
                ..Default::default()
            };
            library.add(
                scope(name),
                &code,
                format!("assert_eq!(ending(), {expected});").as_str().into(),
            );
        }
        library.publish(&scratch, &origin())
    };
    let first = publish(10, 10);
    let first_path = first.report["path"].as_str().unwrap();
    let directory = scratch.join(first_path);
    assert_eq!(
        fs::read_dir(directory.join("src/runtime")).unwrap().count(),
        2
    );
    assert_eq!(first.qualified_scopes.len(), 2);
    let mismatched = publish(11, 10);
    assert!(mismatched.report.get("path").is_none());
    assert!(mismatched.qualified_scopes.is_empty());
    assert_eq!(fs::read_dir(&scratch).unwrap().count(), 1);
    let changed = publish(11, 11);
    assert_ne!(first_path, changed.report["path"].as_str().unwrap());
    // User-edited content at a previously verified name must never be silently replaced or trusted.
    let runtime = directory.join("src/runtime/syntax.rs");
    fs::write(&runtime, "// local change\n").unwrap();
    let existing = publish(10, 10);
    assert!(existing.report.get("path").is_none());
    assert!(existing.qualified_scopes.is_empty());
    assert_eq!(fs::read_to_string(runtime).unwrap(), "// local change\n");
    fs::remove_dir_all(scratch).unwrap();
}

#[test]
fn a_successful_cargo_exit_still_requires_each_named_scope_test_to_run() {
    let mut product = Crate::default();
    product.add(scope("first"), &body(""), "".into());
    product.add(scope("second"), &body(""), "".into());
    for listing in [
        "test first::contract ... ok\n",
        "test first::contract ... ok\ntest second::contract ... ignored\n",
        "test first::contract ... ok\ntest other_second::contract ... ok\n",
    ] {
        let error = product.require_executed(listing.as_bytes()).unwrap_err();
        assert_eq!(error.status, CodecVerification::CasesUnavailable);
        assert!(error.detail.contains("second::contract"));
    }
    assert!(
        product
            .require_executed(b"test second::contract ... ok\ntest first::contract ... ok\n")
            .is_ok()
    );
}
