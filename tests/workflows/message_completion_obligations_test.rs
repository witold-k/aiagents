// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

#[test]
fn non_named_field_obligations_keep_positions_and_case_sensitive_family_identity() {
    let gaps = message_catalogue::PayloadGaps {
        numeric_positions: [0, 4].into(),
        positional_defaults: [4].into(),
        indexed: ["rx".into(), "Rx".into()].into(),
        open_key_extensions: ["vendor".into()].into(),
        ..Default::default()
    };
    let tasks = from_gaps(&gaps);
    assert_eq!(tasks.len(), 3);
    assert_eq!(tasks[&Strategy::Positions], ["0".into(), "4".into()].into());
    assert_eq!(tasks[&Strategy::Defaults], ["4".into()].into());
    assert_eq!(tasks[&Strategy::Indexed], ["rx".into(), "Rx".into()].into());
}

#[test]
fn a_remote_property_change_invalidates_only_work_with_that_dependency() {
    let owner = "message_semantic:owner";
    let make = |requires| Record {
        requires,
        evidence: BTreeSet::new(),
        finding: Finding::Missing {
            issue: "unresolved".into(),
        },
    };
    let mut records = BTreeMap::from([
        (
            format!("{owner}:condition"),
            make(["remote-field".into()].into()),
        ),
        ("remote-field".into(), make(["remote-domain".into()].into())),
        ("remote-domain".into(), make(BTreeSet::new())),
        ("unrelated".into(), make(BTreeSet::new())),
    ]);
    let material = |r: &BTreeMap<String, Record>| {
        json!(dependency_records(r, [owner, "response"])).to_string()
    };
    let before = material(&records);
    records
        .get_mut("unrelated")
        .unwrap()
        .evidence
        .insert("later".into());
    assert_eq!(material(&records), before);
    records
        .get_mut("remote-domain")
        .unwrap()
        .evidence
        .insert("new-source".into());
    assert_ne!(material(&records), before);
}

#[test]
fn termination_distinguishes_evidence_representation_interruptions_and_limits() {
    let coverage = json!({"unresolved_source_obligations":{}});
    let none = BTreeMap::new();
    assert_eq!(
        stop_class("pass_budget_exhausted", 0, &none, &coverage),
        "explicit_resource_exhaustion"
    );
    assert_eq!(
        stop_class("provider_interrupted", 0, &none, &coverage),
        "provider_interruption"
    );
    assert_eq!(
        stop_class("scheduled_strategies_at_fixed_point", 0, &none, &coverage),
        "all_actionable_requirements_resolved"
    );
    for (state, expected) in [
        (
            "missing",
            "remaining_obligations_depend_on_unavailable_evidence",
        ),
        (
            "unsupported_representation",
            "unsupported_semantic_representation",
        ),
        (
            "contradictory_source_clauses",
            "contradictory_source_evidence",
        ),
        ("unresolved", "strategy_fixed_point"),
    ] {
        assert_eq!(
            stop_class(
                "scheduled_strategies_at_fixed_point",
                1,
                &[(state, 1)].into(),
                &coverage
            ),
            expected
        );
    }
}

#[test]
fn each_indexed_family_and_positional_binding_owns_its_scan_receipt() {
    let properties = [
        (Strategy::Indexed, ["A".into(), "a".into()].into()),
        (
            Strategy::PositionQualifications,
            [
                "1:unit".into(),
                "1:outgoing_presence".into(),
                "3:value_domain".into(),
            ]
            .into(),
        ),
        (Strategy::Positions, ["4".into()].into()),
    ]
    .into();
    let work = Work::from_properties(properties);
    let targets: BTreeSet<_> = work.iter().map(|w| w.target("entity:12")).collect();
    assert_eq!(targets.len(), 5);
    assert!(targets.contains("obligation_review:entity:12:indexed:A"));
    assert!(targets.contains("obligation_review:entity:12:indexed:a"));
    assert!(
        work.iter()
            .any(|w| w.binding.as_deref() == Some("1") && w.properties.len() == 2)
    );
}

#[test]
fn source_ordinals_map_to_the_reviewed_position_and_do_not_claim_sibling_attempts() {
    let task = Work {
        strategy: Strategy::Positions,
        binding: Some("position 5".into()),
        properties: ["position 5".into()].into(),
    };
    assert_eq!(task.position(), Some(4));
    assert!(task.includes_attempt("entity:9", "positional_field_audit:entity:9:4"));
    assert!(!task.includes_attempt("entity:9", "positional_field_audit:entity:9:5"));
    assert!(!task.includes_attempt("entity:9", "positional_field_audit:entity:90:4"));
}

#[test]
fn scans_do_not_exhaust_requirements_and_changed_prerequisites_reopen_work() {
    let mut scans = Scans::default();
    let target = "indexed:owner:prefix";
    scans.observe(target.into(), "missing-peer".into(), false);
    assert_eq!(
        scans.get(target, "missing-peer"),
        Some(ScanDisposition::WaitingForSourceOrPrerequisite)
    );
    assert_eq!(scans.get(target, "admitted-peer"), None);
    scans.observe(target.into(), "admitted-peer".into(), true);
    assert_eq!(
        scans.get(target, "admitted-peer"),
        Some(ScanDisposition::PriorScopedDecisionsAvailable)
    );
    assert_eq!(scans.get("indexed:other:prefix", "admitted-peer"), None);
}

#[test]
fn unchanged_fields_reopen_when_their_current_review_changes_but_not_when_siblings_are_polled() {
    let task = Work {
        strategy: Strategy::Indexed,
        binding: Some("rx".into()),
        properties: ["rx".into()].into(),
    };
    let presence = Work {
        strategy: Strategy::NamedPresence,
        binding: Some("phase".into()),
        properties: ["phase".into()].into(),
    };
    assert!(presence.includes_attempt("entity:20", "source_named_presence_review:entity:20:phase"));
    assert!(!presence.includes_attempt("entity:20", "source_named_presence_review:entity:20:mode"));
    let attempt = |reason| {
        serde_json::from_value::<CompletionAttempt>(json!({
        "fingerprint":"scope","invocations":1,"provider_calls":0,"outcome":{"status":"exhausted","reason":reason}
    })).unwrap()
    };
    let mut reviews = BTreeMap::new();
    let initial = task.decision_material("entity:20", &reviews);
    reviews.insert("indexed_binding:entity:20:tx".into(), attempt("rejected"));
    assert_eq!(task.decision_material("entity:20", &reviews), initial);
    reviews.insert("indexed_binding:entity:20:rx".into(), attempt("rejected"));
    let rejected = task.decision_material("entity:20", &reviews);
    assert_ne!(rejected, initial);
    reviews
        .get_mut("indexed_binding:entity:20:rx")
        .unwrap()
        .invocations += 1;
    assert_eq!(task.decision_material("entity:20", &reviews), rejected);
    reviews
        .get_mut("indexed_binding:entity:20:rx")
        .unwrap()
        .outcome = AttemptOutcome::Admitted { binding: None };
    assert_ne!(task.decision_material("entity:20", &reviews), rejected);
}

#[test]
fn waiting_untried_and_budget_limited_work_have_distinct_stop_classes() {
    let rows = json!({"entity:5":{"focused_property_work":{"keys":{"disposition":"waiting_for_source_or_prerequisite","properties":["low","high"]}}}});
    let dispositions = remaining_dispositions(&rows);
    assert_eq!(dispositions["waiting_for_source_or_prerequisite"], 2);
    assert_eq!(
        scoped_stop_class("strategy_fixed_point", 0, &dispositions),
        "waiting_for_semantic_prerequisites"
    );
    assert_eq!(
        scoped_stop_class("strategy_fixed_point", 1, &dispositions),
        "actionable_strategies_remaining"
    );
    assert_eq!(
        scoped_stop_class("explicit_resource_exhaustion", 1, &dispositions),
        "explicit_resource_exhaustion"
    );
}
