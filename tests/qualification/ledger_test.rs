// SPDX-License-Identifier: Apache-2.0

use super::super::ledger_receipts::{Turn, source_passages};
use super::*;

fn archive(items: &[(&str, &str, &[&str])]) -> Archive {
    Archive {
        path: ".".into(),
        turns: items
            .iter()
            .enumerate()
            .map(|(index, (body, reply, passages))| {
                (
                    index as u64 + 1,
                    Turn {
                        request: (*body).into(),
                        reply: (*reply).into(),
                        passages: passages.iter().map(|text| (*text).into()).collect(),
                        reply_hash: String::new(),
                        model: "fixture".into(),
                        instruction: String::new(),
                        context: String::new(),
                        usage: Value::Null,
                        reply_id: Value::Null,
                    },
                )
            })
            .collect(),
    }
}

fn trace(key: Value, states: &[(&str, &str)]) -> Value {
    let stages = Value::Object(
        STAGES
            .into_iter()
            .map(|stage| {
                let state = states
                    .iter()
                    .find(|pair| pair.0 == stage)
                    .map(|pair| pair.1)
                    .unwrap_or("unknown");
                (stage.into(), json!({"state":state}))
            })
            .collect(),
    );
    let mut row = disposition(&stages);
    row["key"] = key;
    row["stages"] = stages;
    row
}

#[test]
fn original_numbered_passages_exclude_appended_proposals() {
    let context = "Review\n=== CONTEXT ===\n{\"numbered_excerpts\":[{\"n\":1,\"text\":\"The \\\"a\\\" field.\"}]}";
    let request =
        format!("{context}\n{{\"position\":0}}\nProposed field: {{\"unit\":\"invented\"}}");
    assert_eq!(source_passages(&request), ["The \"a\" field."]);
    assert_eq!(
        source_passages("Quoted source\nClaim\nOnly in the proposal"),
        ["Quoted source"]
    );
}

#[test]
fn reference_alignment_compares_answers_and_duplicate_counts() {
    let a = ("body-a", "accepted", [].as_slice());
    let b = ("body-b", "declined", [].as_slice());
    let original = archive(&[a, b, a]);
    let cited = BTreeSet::from([2, 3]);
    assert_eq!(
        align(
            &original,
            &archive(&[b, a, ("new", "true", &[]), a]),
            &cited
        )
        .unwrap(),
        BTreeMap::from([(2, 1), (3, 4)])
    );
    for adversary in [
        archive(&[a, a]),
        archive(&[a, ("body-b", "accepted", &[]), a]),
        archive(&[a, b]),
        archive(&[a, b, a, a]),
    ] {
        assert!(align(&original, &adversary, &cited).is_err());
    }
}

#[test]
fn counts_only_first_loss_and_preserves_a_separate_recovered_state() {
    let mut traces = vec![
        trace(
            json!(["set", "outgoing", 1, "key", "always"]),
            &[
                ("proposal_context", "lost"),
                ("raw_proposal", "lost"),
                ("json_master", "unresolved"),
            ],
        ),
        trace(
            json!(["Set", "outgoing", 1, "key", "always"]),
            &[
                ("raw_proposal", "divergent"),
                ("independent_review", "correct_rejection"),
                ("json_master", "retained"),
            ],
        ),
        trace(
            json!(["set", "outgoing", 2, "key", "always"]),
            &[("json_master", "correct_rejection")],
        ),
        trace(
            json!(["set", "response", 1, "key", "always"]),
            &[("json_master", "alternate")],
        ),
        trace(json!(["set", "response", 1, "key", "when enabled"]), &[]),
        trace(
            json!(["set", "outgoing", 3, "key", "always"]),
            &[("json_master", "lost")],
        ),
    ];
    let totals = summarize(&traces).unwrap();
    assert_eq!(totals["properties"], 6);
    assert_eq!(
        totals["first_losses"],
        json!({"proposal_context":1,"raw_proposal":1,"json_master":1})
    );
    assert_eq!(
        totals["final"],
        json!({"unresolved":1,"recovered":1,"correct_rejection":1,"alternate":1,"unknown":1,"lost":1})
    );
    traces.push(traces[0].clone());
    assert!(summarize(&traces).is_err());
}

#[test]
fn context_coverage_requires_all_witnesses_in_one_request() {
    let archive = archive(&[
        ("a", "none", &["exact key="]),
        ("b", "none", &["unit declaration"]),
        ("c", "{invalid", &["exact key= and unit declaration"]),
    ]);
    let witnesses = json!([{"quote":"exact key="},{"quote":"unit declaration"}]);
    let mut calls = BTreeMap::new();
    let mapping = BTreeMap::new();
    let split = observation(
        &json!({"state":"lost","turns":[1,2,1],"witnesses":[0,1]}),
        &archive,
        &witnesses,
        &mut calls,
        &mapping,
    )
    .unwrap();
    assert_eq!(split["context_coverage"], json!({"1":[0],"2":[1]}));
    assert_eq!(calls.len(), 2);
    assert!(
        observation(
            &json!({"state":"retained","turns":[1,2],"witnesses":[0,1]}),
            &archive,
            &witnesses,
            &mut calls,
            &mapping
        )
        .is_err()
    );
    let complete = observation(
        &json!({"state":"alternate","turns":[3],"witnesses":[0,1]}),
        &archive,
        &witnesses,
        &mut calls,
        &mapping,
    )
    .unwrap();
    assert_eq!(complete["context_coverage"], json!({"3":[0,1]}));
    let malformed = observation(
        &json!({"state":"lost","turns":[3],"reply_contains":"{invalid"}),
        &archive,
        &witnesses,
        &mut calls,
        &mapping,
    )
    .unwrap();
    assert_eq!(malformed["state"], "lost");
    assert_eq!(calls.len(), 3);
}

#[test]
fn comparison_rejects_case_or_reference_changes() {
    let key = json!(["set", "outgoing", 1, "unit", "always"]);
    let mut before = trace(key.clone(), &[("json_master", "unresolved")]);
    let mut after = trace(key, &[("json_master", "alternate")]);
    before["expected"] = json!("seconds");
    after["expected"] = json!("seconds");
    let old = json!({"source_sha256":"identical","properties":[before]});
    let mut new = json!({"source_sha256":"identical","properties":[after]});
    let changes = compare_ledgers(&old, &new).unwrap();
    assert_eq!(
        changes[0]["stage_changes"],
        json!({"json_master":["unresolved","alternate"]})
    );
    new["properties"][0]["key"][0] = json!("Set");
    assert!(compare_ledgers(&old, &new).is_err());
}

#[test]
fn comparison_tracks_same_state_value_changes_without_evidence_order_noise() {
    let mut before = trace(
        json!(["set", "outgoing", 1, "unit", "always"]),
        &[("json_master", "divergent")],
    );
    before["expected"] = json!("seconds");
    let mut after = before.clone();
    before["stages"]["json_master"]["finding"] = json!({"fact":{"unit":"hours"}});
    before["stages"]["json_master"]["evidence"] = json!(["e:1:4", "e:7:8"]);
    after["stages"]["json_master"]["finding"] = json!({"fact":{"unit":"minutes"}});
    after["stages"]["json_master"]["evidence"] = json!(["e:7:8", "e:1:4", "e:1:4"]);
    let changes = compare_ledgers(
        &json!({"source_sha256":"identical","properties":[before]}),
        &json!({"source_sha256":"identical","properties":[after]}),
    )
    .unwrap();
    assert_eq!(changes[0]["stage_changes"], json!({}));
    assert_eq!(
        changes[0]["record_changes"],
        json!({"json_master":{"finding":[{"fact":{"unit":"hours"}},{"fact":{"unit":"minutes"}}]}})
    );
}

#[test]
fn scoped_review_requires_matching_receipt_and_checkpoint_outcome() {
    let archive = archive(&[
        ("a", r#"{"entailed":false}"#, &[]),
        ("b", r#"{"entailed":true}"#, &[]),
    ]);
    let rejected = json!({"status":"exhausted","reason":"independent_payload_review_rejected"});
    for (turn, outcome, expected) in [
        (1, rejected.clone(), "lost"),
        (2, json!({"status":"admitted"}), "retained"),
        (2, rejected, "unknown"),
    ] {
        let mut stage = json!({"completion_target":"target","turns":[turn],"state":"unknown"});
        checkpoint_review(&mut stage, &archive, &json!({"target":{"outcome":outcome}})).unwrap();
        assert_eq!(stage["state"], expected);
    }
}

use super::super::field_history::{
    compare_publications, generation_fingerprint, snapshot_independent_metadata, verify_fixture,
};
use super::super::fixtures::{copy_tree, sha};
use crate::qualification_fixture::Directory;

#[test]
fn normalization_only_removes_the_validated_snapshot_reference() {
    fn publication(folder: &Path, snapshot: &str, instructions: &str, api_version: u32) -> Value {
        fs::create_dir_all(folder).unwrap();
        let master = folder.join("manifest.json");
        write(
            &master,
            &json!({"semantic_ir":format!("{snapshot}/semantic-ir.json")}),
        )
        .unwrap();
        let readme = format!("{instructions}. Validated JSON master snapshot `{snapshot}`.");
        fs::write(folder.join("README.md"), &readme).unwrap();
        write(
            &folder.join("generation.json"),
            &json!({"master_snapshot":snapshot,"runtime_api_version":api_version,
            "file_fingerprints":{"README.md":generation_fingerprint(readme.as_bytes())}}),
        )
        .unwrap();
        snapshot_independent_metadata(folder, &master).unwrap()
    }
    let root = Directory::new();
    let baseline = publication(&root.0.join("old"), "snapshot_a", "Use version one", 1);
    let latest = root.0.join("new");
    assert_eq!(
        publication(&latest, "snapshot_b", "Use version one", 1),
        baseline
    );
    assert_ne!(
        publication(&latest, "snapshot_b", "Changed instructions", 1),
        baseline
    );
    assert_ne!(
        publication(&latest, "snapshot_b", "Use version one", 2),
        baseline
    );
    fs::write(latest.join("README.md"), "stale snapshot reference").unwrap();
    assert!(snapshot_independent_metadata(&latest, &latest.join("manifest.json")).is_err());
}

#[test]
fn repeat_checks_source_and_package_bytes_and_excludes_only_completion() {
    let root = Directory::new();
    let before = root.0.join("fresh");
    let after = root.0.join("repeat");
    let master = before.join("document/protocol-json-ir");
    let generated = before.join("document/generated");
    fs::create_dir_all(&master).unwrap();
    fs::write(master.join("source.md"), "source").unwrap();
    fs::create_dir_all(generated.join("crate")).unwrap();
    fs::write(generated.join("crate/lib.rs"), "pub fn read() {}").unwrap();
    let mut manifest = json!({"completion":{},"cargo_crate":{"path":"crate"},
        "messages":{"x":{"scopes":{}}},"shared_transport_scopes":{}});
    write(&generated.join("manifest.json"), &manifest).unwrap();
    copy_tree(&before, &after).unwrap();
    manifest["completion"] = json!({"attempts":2});
    let repeat = after.join("document/generated/manifest.json");
    write(&repeat, &manifest).unwrap();
    assert_eq!(compare_publications(&before, &after).unwrap()["crate"], 1);
    for path in [
        after.join("document/protocol-json-ir/source.md"),
        after.join("document/generated/crate/lib.rs"),
    ] {
        let original = fs::read(&path).unwrap();
        let mut modified = original.clone();
        modified.extend_from_slice(b"changed");
        fs::write(&path, modified).unwrap();
        assert!(compare_publications(&before, &after).is_err());
        fs::write(&path, original).unwrap();
    }
    manifest["messages"]["x"]["scopes"]["wire"] = json!({"ready":true});
    write(&repeat, &manifest).unwrap();
    assert!(compare_publications(&before, &after).is_err());
}

#[test]
fn portable_streams_reject_changed_bytes_and_false_origins() {
    let root = Directory::new();
    let mut histories = Map::new();
    for (series, values) in [
        ("control", ["a"].as_slice()),
        ("candidate", ["a", "b"].as_slice()),
        ("repeat", ["c"].as_slice()),
        ("resumed", ["b", "c"].as_slice()),
    ] {
        let folder = root.0.join(series);
        fs::create_dir(&folder).unwrap();
        let mut hashes = BTreeMap::new();
        for (index, value) in (1..).zip(values) {
            for kind in ["request", "reply"] {
                let name = format!("{index:05}.{kind}.json");
                let path = folder.join(&name);
                write(&path, &json!([value, kind])).unwrap();
                hashes.insert(name, sha(&path).unwrap());
            }
        }
        histories.insert(
            series.into(),
            json!({"requests":values.len(),"receipt_bytes":hashes}),
        );
    }
    write(&root.0.join("histories.json"), &Value::Object(histories)).unwrap();
    let origins = |series: &str, indexes: &[Option<u64>]| {
        let lines: String = (1..)
            .zip(indexes)
            .map(|(i, j)| format!("{}\n", json!({"turn":i,"recorded_turn":j,"status":200})))
            .collect();
        fs::write(root.0.join(format!("{series}-origins.jsonl")), lines).unwrap();
    };
    origins("candidate", &[Some(1), None]);
    origins("resumed", &[Some(2), Some(3)]);
    assert_eq!(
        verify_fixture(&root.0).unwrap()["resumed"],
        json!({"matched":2,"new":0})
    );
    origins("resumed", &[Some(1), Some(3)]);
    assert!(verify_fixture(&root.0).is_err());
    origins("resumed", &[Some(2), Some(3)]);
    fs::write(root.0.join("control/00001.reply.json"), "altered").unwrap();
    assert!(verify_fixture(&root.0).is_err());
}
