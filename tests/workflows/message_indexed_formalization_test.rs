// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

#[test]
fn finds_case_sensitive_index_patterns_without_an_inventory() {
    let source = "input2= input3= (...) Output5= Output6= (...)";
    assert_eq!(
        open_patterns(std::iter::once(source)),
        BTreeMap::from([("Output".into(), 5), ("input".into(), 2)])
    );
    for excerpt in [
        "input2= input3=",
        "input2= Input3= ...",
        "ready2= ready4= ...",
    ] {
        assert!(open_patterns(std::iter::once(excerpt)).is_empty());
    }
}

#[test]
fn extracts_count_and_exact_literals_for_focused_review() {
    assert_eq!(
        minimum_count_hint(["contains a minimum of 2 parameters", "2(minimum)"].into_iter()),
        Some(2)
    );
    assert_eq!(
        minimum_count_hint(["2(minimum)", "3(minimum)"].into_iter()),
        None
    );
    assert_eq!(
        comma_enumerations("A, B, or Ctype Second:A, B, or C(optional)"),
        vec![BTreeSet::from(["A".into(), "B".into(), "C".into()])]
    );
}

#[test]
fn an_existing_indexed_family_does_not_block_completion_of_another_family() {
    let source = "Readings has optional input2= input3= (...) and Output5= Output6= (...).         Both sequences may continue without an upper limit.";
    let span = 0..source.len();
    let evidence = evidence_id(&span);
    let proof = BTreeSet::from([evidence.clone()]);
    let base = super::super::Offer {
        entity: "entity:0",
        direction: PayloadDirection::Outgoing,
        excerpts: BTreeMap::from([(evidence.clone(), span)]),
        declaration_proof: proof.clone(),
        catalogue_proof: BTreeSet::new(),
        selector_anchors: BTreeSet::new(),
        names: BTreeSet::from(["Readings".into()]),
        empty_rows: Vec::new(),
        occurrences: BTreeMap::from([(evidence, proof.clone())]),
        section_paths: BTreeMap::new(),
        prior_authority_conflict: false,
        rejected_authority_anchors: BTreeSet::new(),
        source,
    };
    let subject = base.subject();
    let operative = format!("{subject}:operative");
    let existing = format!("{subject}:input");
    let record = |finding, requires| Record {
        finding,
        requires,
        evidence: proof.clone(),
    };
    let mut prior = Review {
        fingerprint: base.fingerprint(),
        records: BTreeMap::from([
            (
                subject.clone(),
                record(
                    Finding::Structural {
                        fact: Fact::Subject {
                            entity: base.entity.into(),
                            direction: base.direction,
                        },
                    },
                    BTreeSet::new(),
                ),
            ),
            (
                operative.clone(),
                record(
                    Finding::ModelSupported {
                        fact: Fact::OperativeDefinition {
                            message: subject.clone(),
                        },
                    },
                    BTreeSet::from([subject.clone()]),
                ),
            ),
            (
                existing.clone(),
                record(
                    Finding::ModelSupported {
                        fact: Fact::Parameter {
                            message: subject.clone(),
                            binding: Binding::IndexedKey {
                                prefix: "input".into(),
                                separator: "=".into(),
                                domain: IndexDomain {
                                    minimum: 2,
                                    maximum: None,
                                },
                            },
                            value: ValueType::LogicalInteger {},
                            presence: Presence::Optional {},
                            unit: None,
                            default: None,
                        },
                    },
                    BTreeSet::from([subject.clone(), operative]),
                ),
            ),
        ]),
    };
    let proposal = Proposal {
        positions: vec![],
        groups: [("input", 2), ("Output", 5)]
            .into_iter()
            .map(|(prefix, minimum_index)| Group {
                prefix: prefix.into(),
                minimum_index,
                value: ValueType::LogicalInteger {},
                unit: None,
                evidence: BTreeSet::from([1]),
            })
            .collect(),
        cardinality_evidence: BTreeSet::from([1]),
    };
    let offer = Offer::new(&base, &prior).unwrap();
    // Admission here constructs the candidate that production still sends for review.
    let candidate = offer.admit(&prior, &proposal).unwrap();
    assert_eq!(candidate.records[&existing], prior.records[&existing]);
    assert!(matches!(
        candidate.records[&format!("{subject}:indexed_layout:key:Output")].finding.supported_fact(),
        Some(Fact::Parameter { binding: Binding::IndexedKey { domain, .. }, .. })
            if domain.minimum == 5 && domain.maximum.is_none()
    ));
    assert!(Offer::new(&base, &candidate).is_none());
    let Some(Fact::Parameter {
        binding: Binding::IndexedKey { domain, .. },
        ..
    }) = prior.records[&existing].finding.supported_fact().cloned()
    else {
        panic!("expected index domain");
    };
    let mut fact = prior.records[&existing]
        .finding
        .supported_fact()
        .unwrap()
        .clone();
    let Fact::Parameter {
        binding: Binding::IndexedKey {
            domain: bounded, ..
        },
        ..
    } = &mut fact
    else {
        panic!("expected index domain");
    };
    bounded.maximum = Some(domain.minimum + 1);
    prior.records.get_mut(&existing).unwrap().finding = Finding::Reviewed { fact };
    let offer = Offer::new(&base, &prior).unwrap();
    assert!(offer.admit(&prior, &proposal).is_none());
}

#[test]
fn observed_indexes_preserve_all_example_extremes_without_declaring_a_bound() {
    let source = [
        "input2= input3= input7= (...)",
        "input5= input6= input12= (...)",
    ];
    assert_eq!(
        observed_indexed_ranges(source.into_iter()),
        BTreeMap::from([("input".into(), 2..=12)])
    );
    assert_eq!(
        open_patterns(source.into_iter()),
        BTreeMap::from([("input".into(), 2)])
    );
}
