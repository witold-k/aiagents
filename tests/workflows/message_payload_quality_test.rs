// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

fn decimal(message: &str, position: usize, unit: &str) -> Record {
    Record {
        evidence: BTreeSet::from(["original-field".into()]),
        requires: BTreeSet::from([message.into()]),
        finding: Finding::ModelSupported {
            fact: Fact::Parameter {
                message: message.into(),
                binding: Binding::Position { index: position },
                value: ValueType::LogicalDecimal {},
                unit: Some(unit.into()),
                presence: Presence::Required {},
                default: None,
            },
        },
    }
}

#[test]
fn epoch_positions_and_unit_conflicts_survive_an_incomplete_payload() {
    let owner = "message_semantic:report";
    let mut records: BTreeMap<_, _> = (0..4)
        .map(|index| {
            (
                format!("{owner}:event{index}"),
                decimal(owner, index, "degrees"),
            )
        })
        .collect();
    records.insert("other:field".into(), decimal("other", 0, "degrees"));
    records.insert(format!("{owner}:amplitude"), decimal(owner, 5, "degrees"));
    let witness = TimeWitness {
        count: 4,
        epoch_based: true,
        source_reference: Some("UTC or GPS epochal".into()),
        unit: None,
        evidence: ["normative-type".into(), "normative-quantity".into()].into(),
    };
    let found = conflicting_fields(&records, owner, 4);
    assert_eq!(found.len(), 4);
    let prior = FormalizationReview {
        position_reviews: Vec::new(),
        fingerprint: "prior".into(),
        records: records.clone(),
    };
    let conflict = UnitConflict {
        fields: found,
        documented_unit: None,
        epoch_based: true,
        evidence: witness.evidence.clone(),
    };
    let corrected = conflict
        .correction(&prior)
        .expect("a correction does not require cardinality");
    assert_eq!(corrected.records.len(), records.len());
    assert_eq!(corrected.records["other:field"], records["other:field"]);
    assert_eq!(
        corrected.records[&format!("{owner}:amplitude")],
        records[&format!("{owner}:amplitude")]
    );
    let quantities = witness.records(&corrected.records, owner);
    assert_eq!(quantities.len(), 4);
    for id in conflict.fields {
        let field = &corrected.records[id];
        assert!(matches!(
            field.finding.supported_fact(),
            Some(Fact::Parameter { unit: None, .. })
        ));
        assert!(
            field.evidence.contains("original-field")
                && witness.evidence.is_subset(&field.evidence)
        );
        let fact = &quantities[&format!("{id}{TIME_QUANTITY}")];
        assert!(
            matches!(&fact.finding, Finding::Structural { fact: Fact::TimeQuantity { parameter, epoch_based: true, source_reference: Some(reference) }} if parameter == id && reference == "UTC or GPS epochal")
        );
    }
    assert!(message_formalization::payload_parts(&corrected.records).is_none());
}

#[test]
fn ambiguous_partial_positions_do_not_acquire_a_quantity_or_unit_repair() {
    let owner = "event";
    let records = BTreeMap::from([
        ("one".into(), decimal(owner, 0, "degrees")),
        ("two".into(), decimal(owner, 0, "radians")),
    ]);
    assert!(conflicting_fields(&records, owner, 1).is_empty());
}

#[test]
fn partial_integer_omission_default_preserves_other_facts_and_checks_domain() {
    let owner = "rate";
    let mut field = decimal(owner, 4, "Hertz");
    let Finding::ModelSupported {
        fact: Fact::Parameter { value, .. },
    } = &mut field.finding
    else {
        unreachable!()
    };
    *value = ValueType::LogicalInteger {};
    let prior = FormalizationReview {
        position_reviews: Vec::new(),
        fingerprint: "prior".into(),
        records: BTreeMap::from([("frequency".into(), field)]),
    };
    let evidence = BTreeSet::from(["explicit-omission".into()]);
    let (_, repaired) =
        restore_positional_default(&prior, owner, 4, &Literal::Integer(0), &evidence).unwrap();
    let record = &repaired.records["frequency"];
    assert_eq!(repaired.records.len(), 1);
    assert_eq!(record.evidence.len(), 2);
    assert!(
        matches!(record.finding.supported_fact(), Some(Fact::Parameter { binding:Binding::Position{index:4}, value:ValueType::LogicalInteger{}, presence:Presence::Optional{}, default: Some(Literal::Integer(0)),unit:Some(unit),..}) if unit=="Hertz")
    );
    assert!(
        restore_positional_default(&prior, owner, 4, &Literal::Text("off".into()), &evidence)
            .is_none()
    );
}

#[test]
fn an_interval_is_neither_a_pair_of_wire_literals_nor_a_neighboring_keys_domain() {
    let endpoints = ValueType::IntegerEnumeration {
        values: [-2, 5].into(),
    };
    assert_eq!(
        endpoint_only_domain("tier=&lt;int -2 to 5&gt;", "tier", &endpoints),
        Some((-2, 5))
    );
    for source in [
        "Example: tier=<int -2 to 5>",
        "Tier=<int -2 to 5>",
        "peer=<int -2 to 5>",
        "tier=<-2 or 5>",
        "tier=<int 5 to -2>",
    ] {
        assert_eq!(
            endpoint_only_domain(source, "tier", &endpoints),
            None,
            "{source}"
        );
    }
    assert_eq!(
        endpoint_only_domain(
            "flag=<int 0 to 1>",
            "flag",
            &ValueType::IntegerEnumeration {
                values: [0, 1].into()
            }
        ),
        None
    );
}

#[test]
fn an_inline_epoch_unit_needs_one_matching_label_and_unqualified_definition() {
    let claim = "float clock (Capture microseconds) clock in microseconds since the Capture epoch.";
    assert_eq!(
        column_epoch_units(claim),
        [("clock", "microseconds since the Capture epoch")]
    );
    for unbound in [
        claim.replace(") clock", ") CLOCK"),
        claim.replace("Capture microseconds", "Other microseconds"),
        claim.replace("in microseconds", "in seconds"),
        format!("Example: {claim}"),
        format!("{claim} Only for one vendor."),
        format!("{claim} {claim}"),
        format!("float optional if enabled; {claim}"),
    ] {
        assert!(column_epoch_units(&unbound).is_empty(), "{unbound}");
    }
}
