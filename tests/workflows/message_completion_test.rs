// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;
use crate::workflows::message_semantics::Finding;

fn options(args: &[&str]) -> Result<Option<DocumentMessageOptions>, String> {
    DocumentMessageOptions::parse(&args.iter().copied().map(str::to_owned).collect::<Vec<_>>())
}

#[test]
fn document_workflow_has_explicit_assurance_policy_and_bounded_defaults() {
    assert!(options(&["--extract-only"]).unwrap().is_none());
    let defaults = options(&[]).unwrap().unwrap();
    assert_eq!(defaults.destination, std::path::PathBuf::from("generated"));
    assert!(defaults.allow_model_supported);
    assert!(defaults.generate);
    let restricted = options(&["--reviewed-only", "--no-codegen"])
        .unwrap()
        .unwrap();
    assert!(!restricted.allow_model_supported);
    assert!(!restricted.generate);
    assert!(defaults.request_status.is_none());
    assert!(defaults.max_calls > 0);
    assert!(defaults.max_passes > 0);
    let offline = options(&[
        "--document-wide",
        "out",
        "--message-calls",
        "0",
        "--allow-model-supported",
        "--request-status-policy",
        "0",
        "Compatibility with the worked example",
    ])
    .unwrap()
    .unwrap();
    assert_eq!(offline.max_calls, 0);
    assert!(offline.allow_model_supported);
    assert_eq!(offline.request_status.unwrap().value, 0);
}

#[test]
fn document_workflow_rejects_an_implicit_or_ambiguous_request_policy() {
    for args in [
        vec!["--document-wide"],
        vec!["--extract-only", "--no-codegen"],
        vec!["--reviewed-only", "--allow-model-supported"],
        vec!["--document-wide", "out", "--request-status-policy", "0"],
        vec![
            "--document-wide",
            "out",
            "--request-status-policy",
            "0",
            " ",
        ],
        vec!["--document-wide", "out", "--message-calls", "-1"],
        vec![
            "--document-wide",
            "out",
            "--message-calls",
            "1",
            "--message-calls",
            "2",
        ],
    ] {
        assert!(options(&args).is_err());
    }
}

#[test]
fn completed_refinement_markers_and_interrupted_attempts_have_distinct_retry_rules() {
    let legacy = FormalizationReview {
        position_reviews: Vec::new(),
        fingerprint: "inputs".into(),
        records: BTreeMap::new(),
    };
    assert!(refinement_finished(None, Some(&legacy), "inputs", "model"));
    let admitted = CompletionAttempt {
        fingerprint: "inputs".into(),
        inference_profile: Some("model".into()),
        invocations: 1,
        provider_calls: 2,
        issues: Vec::new(),
        pending_framing: None,
        previous_decisions: BTreeMap::new(),
        outcome: AttemptOutcome::Admitted { binding: None },
    };
    let stored = serde_json::to_string(&admitted).unwrap();
    let mut admitted: CompletionAttempt = serde_json::from_str(&stored).unwrap();
    assert!(refinement_finished(
        Some(&admitted),
        Some(&legacy),
        "inputs",
        "different model"
    ));
    assert!(!refinement_finished(
        Some(&admitted),
        Some(&legacy),
        "changed",
        "model"
    ));
    admitted.outcome = AttemptOutcome::Interrupted {
        reason: "inference_budget_exhausted:elapsed_time".into(),
    };
    assert!(!refinement_finished(
        Some(&admitted),
        Some(&legacy),
        "inputs",
        "model"
    ));
    admitted.outcome = AttemptOutcome::Exhausted {
        reason: "invalid_response_schema".into(),
    };
    assert!(refinement_finished(
        Some(&admitted),
        Some(&legacy),
        "inputs",
        "model"
    ));
    assert!(!refinement_finished(
        Some(&admitted),
        Some(&legacy),
        "inputs",
        "different model"
    ));
}

#[test]
fn progress_recognizes_changes_in_finding_content_with_an_unchanged_count() {
    let make_progress = |finding| CompletionProgress {
        records: BTreeMap::from([(
            "shared".into(),
            Record {
                evidence: BTreeSet::from(["evidence:0:1".into()]),
                requires: BTreeSet::new(),
                finding,
            },
        )]),
        attempts: BTreeMap::new(),
        discriminators: BTreeMap::new(),
    };
    let initial = make_progress(Finding::Unknown {
        issue: "missing framing".into(),
    });
    let resolved = make_progress(Finding::ModelSupported {
        fact: Fact::Framing {
            encoding: "ASCII".into(),
            delimiters: vec!["\n".into()],
            field_separators: vec![" ".into()],
            comment_prefix: None,
        },
    });
    assert_eq!(initial.records.len(), resolved.records.len());
    assert!(initial != resolved);
}

#[test]
fn refinement_invalidates_only_consumers_of_changed_records() {
    let record = |requires: &[&str]| Record {
        evidence: BTreeSet::new(),
        requires: requires.iter().copied().map(str::to_owned).collect(),
        finding: Finding::Unknown {
            issue: "test".into(),
        },
    };
    let graph = BTreeMap::from([
        ("subject_a".into(), record(&[])),
        ("contract_a".into(), record(&["subject_a"])),
        ("wire_a".into(), record(&["contract_a"])),
        ("scope_a".into(), record(&["wire_a"])),
        ("subject_b".into(), record(&[])),
        ("contract_b".into(), record(&["subject_b"])),
        ("wire_b".into(), record(&["contract_b"])),
    ]);
    assert_eq!(
        dependent_records(&graph, ["contract_a"].into_iter()),
        BTreeSet::from(["contract_a".into(), "wire_a".into(), "scope_a".into()])
    );
}

#[test]
fn finishing_an_indexed_review_counts_as_progress_before_trying_other_layouts() {
    let before = CompletionProgress {
        records: BTreeMap::new(),
        discriminators: BTreeMap::new(),
        attempts: BTreeMap::new(),
    };
    let after = CompletionProgress {
        records: before.records.clone(),
        discriminators: before.discriminators.clone(),
        attempts: BTreeMap::from([(
            "indexed_payload_review:entity:23".into(),
            (
                "evidence-fingerprint".into(),
                AttemptOutcome::Exhausted {
                    reason: "no_complete_compatible_refinement".into(),
                },
            ),
        )]),
    };
    assert!(before != after);
}

#[test]
fn live_withdrawal_of_changed_review_context_rechecks_wire_dependents() {
    let prior: FormalizationReview = serde_json::from_str(include_str!(
        "fixtures/disputed-selector/operative-row.json"
    ))
    .unwrap();
    let wire: FormalizationReview = serde_json::from_str(include_str!(
        "fixtures/disputed-selector/dependent-wire.json"
    ))
    .unwrap();
    let mut records = prior.records.clone();
    records.extend(wire.records.clone());
    let unrelated = "unrelated".to_owned();
    records.insert(
        unrelated.clone(),
        Record {
            requires: BTreeSet::new(),
            evidence: BTreeSet::new(),
            finding: Finding::Unknown {
                issue: "still unresolved".into(),
            },
        },
    );
    let affected = stale_automatic_records(&records, &prior).unwrap();
    assert!(wire.records.keys().all(|key| affected.contains(key)));
    assert!(prior.records.keys().all(|key| affected.contains(key)));
    assert!(!affected.contains(&unrelated));
    let entry = wire.records.keys().next().unwrap();
    let fact = records[entry].finding.supported_fact().unwrap().clone();
    records.get_mut(entry).unwrap().finding = Finding::Reviewed { fact };
    assert!(stale_automatic_records(&records, &prior).is_err());
}

#[test]
fn role_only_crosscheck_is_limited_to_a_misbound_descriptive_label() {
    let reply: Value = serde_json::from_str(include_str!(
        "fixtures/disputed-selector/comparison.reply.json"
    ))
    .unwrap();
    let data: Value =
        serde_json::from_str(reply["choices"][0]["message"]["content"].as_str().unwrap()).unwrap();
    let actual = data["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["row"].as_u64().unwrap() as usize,
                r["name"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let expected = BTreeMap::from([(2, "B".into()), (7, "E".into())]);
    assert!(descriptive_allocation_labels(&actual, &expected));
    for rejected in [
        BTreeMap::from([(7, "e expected power".to_owned())]),
        BTreeMap::from([(6, "D reserved".into())]),
        BTreeMap::new(),
    ] {
        assert!(!descriptive_allocation_labels(&rejected, &expected));
    }
}

#[test]
fn legacy_model_receipts_remain_usable_and_new_negative_reviews_track_the_provider() {
    assert!(compatible_profile(
        "model_limits",
        "v2/model_limits/provider-one"
    ));
    assert!(!compatible_profile(
        "other_limits",
        "v2/model_limits/provider-one"
    ));
    assert!(!compatible_profile(
        "v2/model_limits/provider-one",
        "v2/model_limits/provider-two"
    ));
    assert!(compatible_profile(
        "v2/model_limits/provider-one",
        "v2/model_limits/provider-one"
    ));
}
