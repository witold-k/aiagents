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
