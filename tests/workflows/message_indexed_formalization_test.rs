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
        "input02= input03= ...",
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
fn open_index_clauses_need_a_family_witness_and_preserve_distinct_spellings() {
    let prefix = ["rx", "tx"];
    assert_eq!(
        explicit_open_prefixes(
            "Each additional Rx begins at index 2 (rx2, rx3, and so on.) There is no maximum number of receivers. No upper limit on the number of Tx ports is defined.",
            prefix
        ),
        BTreeSet::from(["rx", "tx"])
    );
    for source in [
        "Example: No upper limit on the number of Rx ports is defined.",
        "No upper limit on the number of devices is defined.",
        "The number of rx fields can be at most 5.",
    ] {
        assert!(explicit_open_prefixes(source, prefix).is_empty());
    }
    assert!(explicit_open_prefixes("No maximum number of Rx channels.", ["rx", "Rx"]).is_empty());
}

#[test]
fn split_index_cells_require_an_explicit_open_clause_for_the_exact_family() {
    let cells = ["input2=<integer>", "input3=<integer>"];
    assert!(open_patterns(cells.into_iter()).is_empty());
    assert!(open_patterns(cells.into_iter().chain(["No maximum index for output."])).is_empty());
    assert_eq!(
        open_patterns(cells.into_iter().chain(["No maximum index for input."])),
        BTreeMap::from([("input".into(), 2)])
    );
    assert!(
        open_patterns(
            cells
                .into_iter()
                .chain(["Example: No maximum index for input."])
        )
        .is_empty()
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
        named_cells: BTreeMap::new(),
        named_contexts: BTreeMap::new(),
        fixed_values: BTreeMap::new(),
        named_defaults: BTreeMap::new(),
        occurrences: BTreeMap::from([(evidence, proof.clone())]),
        focused_occurrences: BTreeMap::new(),
        focused_excerpts: BTreeSet::new(),
        section_paths: BTreeMap::new(),
        prior_authority_conflict: false,
        authority_challenge: None,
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

#[test]
fn an_independently_rejected_indexed_draft_can_use_a_distinct_source_review() {
    check_rejected_indexed_draft(false, false);
}

#[test]
fn malformed_indexed_proposals_get_one_focused_schema_retry() {
    check_rejected_indexed_draft(true, false);
}

#[test]
fn an_exhausted_indexed_layout_keeps_an_independently_supported_family() {
    check_rejected_indexed_draft(false, true);
}

fn check_rejected_indexed_draft(malformed: bool, fragment: bool) {
    let source = "Readings has at least one field. The first field is an integer. Optional probe2= probe3= ... have no upper limit. Values for a probe are A, B, or C.";
    let (base, prior) = source_offer(source, "Readings");
    let subject = base.subject();
    let offer = Offer::new(&base, &prior).unwrap();
    let mut calls = Vec::new();
    let mut issues = Vec::new();
    let candidate = offer.interpret_with(&prior, &mut issues, |prompt, context, _, _| {
        calls.push(prompt.to_owned());
        Ok::<_, ()>(match prompt {
            INTERPRET if malformed => r#"{"positions":{},"groups":[],"cardinality_evidence":[1]}"#.into(),
            INTERPRET if fragment => "null".into(),
            INTERPRET | RECOVER_PROPOSAL => serde_json::json!({
                "positions":[{"index":0,"value":{"kind":"logical_integer"},"unit":null,"evidence":[1]}],
                "groups":[{"prefix":"probe","minimum_index":2,"value":{"kind":"canonical_enumeration","values":["A","B","C"]},"unit":null,"evidence":[1]}],
                "cardinality_evidence":[1]
            }).to_string(),
            VERIFY if context.contains(r#""kind":"logical_integer""#) => r#"{"entailed":true}"#.into(),
            VERIFY_FRAGMENT => {
                assert!(fragment);
                assert!(context.contains(r#""prefix":"probe""#));
                assert!(context.contains("values"));
                r#"{"entailed":true}"#.into()
            }
            VERIFY | VERIFY_LAYOUT => r#"{"entailed":false}"#.into(),
            _ => panic!("unexpected indexed review: {prompt}"),
        })
    }).unwrap().unwrap();
    assert_eq!(
        calls,
        if malformed {
            vec![VERIFY, VERIFY_LAYOUT, INTERPRET, RECOVER_PROPOSAL, VERIFY]
        } else if fragment {
            vec![VERIFY, VERIFY_LAYOUT, INTERPRET, VERIFY_FRAGMENT]
        } else {
            vec![VERIFY, VERIFY_LAYOUT, INTERPRET, VERIFY]
        }
    );
    assert_eq!(issues[0], "indexed_draft_review_rejected");
    if fragment {
        assert_eq!(
            issues[1..],
            [
                "indexed_proposal/1/incomplete_response",
                "indexed_parameter_fragment_independently_reviewed"
            ]
        );
        assert!(
            !candidate
                .records
                .contains_key(&format!("{subject}:payload_contract"))
        );
        assert!(
            candidate
                .records
                .contains_key(&format!("{subject}:indexed_layout:key:probe"))
        );
        return;
    }
    assert_eq!(
        issues.get(1).map(String::as_str),
        malformed.then_some("indexed_proposal/1/invalid_response_schema")
    );
    assert!(matches!(
        candidate.records[&format!("{subject}:indexed_layout:position:0")]
            .finding
            .supported_fact(),
        Some(Fact::Parameter {
            value: ValueType::LogicalInteger {},
            ..
        })
    ));
}

fn source_offer<'a>(source: &'a str, name: &str) -> (super::super::Offer<'a>, Review) {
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
        names: BTreeSet::from([name.into()]),
        empty_rows: Vec::new(),
        named_cells: BTreeMap::new(),
        named_contexts: BTreeMap::new(),
        fixed_values: BTreeMap::new(),
        named_defaults: BTreeMap::new(),
        occurrences: BTreeMap::from([(evidence, proof.clone())]),
        focused_occurrences: BTreeMap::new(),
        focused_excerpts: BTreeSet::new(),
        section_paths: BTreeMap::new(),
        prior_authority_conflict: false,
        authority_challenge: None,
        rejected_authority_anchors: BTreeSet::new(),
        source,
    };
    let subject = base.subject();
    let prior = Review {
        fingerprint: base.fingerprint(),
        records: BTreeMap::from([
            (
                subject.clone(),
                Record {
                    evidence: proof.clone(),
                    requires: BTreeSet::new(),
                    finding: Finding::Structural {
                        fact: Fact::Subject {
                            entity: base.entity.into(),
                            direction: base.direction,
                        },
                    },
                },
            ),
            (
                format!("{subject}:operative"),
                Record {
                    evidence: proof,
                    requires: BTreeSet::from([subject.clone()]),
                    finding: Finding::ModelSupported {
                        fact: Fact::OperativeDefinition {
                            message: subject.clone(),
                        },
                    },
                },
            ),
        ]),
    };
    (base, prior)
}

#[test]
fn archived_broad_answers_lose_index_bindings_and_one_family_can_survive_an_incomplete_contract() {
    for (name, source, reply, value, unit) in [
        (
            "B",
            include_str!("fixtures/archived-indexed/frequency.html"),
            include_str!("fixtures/archived-indexed/frequency-reply.json"),
            ValueType::LogicalDecimal {},
            Some("MHz"),
        ),
        (
            "P",
            include_str!("fixtures/archived-indexed/polarization.html"),
            include_str!("fixtures/archived-indexed/polarization-reply.json"),
            ValueType::CanonicalEnumeration {
                values: ["L", "R", "V", "H"].map(str::to_owned).into(),
            },
            None,
        ),
    ] {
        let raw: serde_json::Value = serde_json::from_str(reply).unwrap();
        let broad: serde_json::Value =
            serde_json::from_str(raw["choices"][0]["message"]["content"].as_str().unwrap())
                .unwrap();
        let fields = broad["fields"].as_array().unwrap();
        assert_eq!(fields[1]["optional"], true);
        assert!(
            fields
                .iter()
                .all(|field| field["at"].get("prefix").is_none())
        );
        let (base, mut prior) = source_offer(source, name);
        let subject = base.subject();
        for field in fields {
            if let Some(key) = field["at"]["name"].as_str() {
                assert_eq!(field["type"], "decimal");
                assert_eq!(field["unit"], "MHz");
                assert_eq!(field["optional"], true);
                let mut record = prior.records[&format!("{subject}:operative")].clone();
                record.finding = Finding::ModelSupported {
                    fact: Fact::Parameter {
                        message: subject.clone(),
                        binding: Binding::Key {
                            name: key.into(),
                            separator: "=".into(),
                        },
                        value: ValueType::LogicalDecimal {},
                        presence: Presence::Optional {},
                        unit: Some("MHz".into()),
                        default: None,
                    },
                };
                prior.records.insert(format!("{subject}:{key}"), record);
            }
        }
        let offer = Offer::new(&base, &prior).unwrap();
        let bindings = offer.family_bindings(&prior);
        assert_eq!(
            bindings
                .iter()
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>(),
            ["rx", "tx"]
        );
        let answer = serde_json::json!({"value":value,"unit":unit,"evidence":[1]}).to_string();
        let (partial, context) = offer.family_value(&prior, "rx", &answer).unwrap();
        assert!(context.contains(&serde_json::to_string(source).unwrap()));
        assert!(matches!(
            partial.records[&format!("{subject}:indexed_layout:key:rx")]
                .finding
                .supported_fact(),
            Some(Fact::Parameter {
                binding: Binding::IndexedKey {
                    domain: IndexDomain {
                        minimum: 2,
                        maximum: None
                    },
                    ..
                },
                ..
            })
        ));
        assert!(
            !partial
                .records
                .contains_key(&format!("{subject}:payload_contract"))
        );
        assert!(!partial.records.contains_key(&format!("{subject}:rx2")));
        if name == "B" {
            assert!(partial.records.contains_key(&format!("{subject}:tx2")));
            let changed = serde_json::json!({"value":value,"unit":"Hz","evidence":[1]}).to_string();
            assert_eq!(
                offer.family_value(&prior, "rx", &changed).unwrap_err(),
                "concrete_indexed_key_needs_reconciliation"
            );
        }
        let invalid = serde_json::json!({"value":value,"unit":unit,"evidence":[888]}).to_string();
        assert_eq!(
            offer.family_value(&prior, "tx", &invalid).unwrap_err(),
            "invalid_family_source_citation"
        );
    }
}
