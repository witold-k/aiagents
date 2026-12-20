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
