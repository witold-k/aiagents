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
        fragment_contexts: BTreeMap::new(),
        selector_anchors: BTreeSet::new(),
        names: BTreeSet::from(["Readings".into()]),
        empty_rows: Vec::new(),
        counted_positions: None,
        named_cells: BTreeMap::new(),
        named_contexts: BTreeMap::new(),
        fixed_values: BTreeMap::new(),
        named_defaults: BTreeMap::new(),
        occurrences: BTreeMap::from([(evidence, proof.clone())]),
        prose_passages: BTreeMap::new(),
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
        position_reviews: Vec::new(),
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
        fragment_contexts: BTreeMap::new(),
        selector_anchors: BTreeSet::new(),
        names: BTreeSet::from([name.into()]),
        empty_rows: Vec::new(),
        counted_positions: None,
        named_cells: BTreeMap::new(),
        named_contexts: BTreeMap::new(),
        fixed_values: BTreeMap::new(),
        named_defaults: BTreeMap::new(),
        occurrences: BTreeMap::from([(evidence, proof.clone())]),
        prose_passages: BTreeMap::new(),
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
        position_reviews: Vec::new(),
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
        let (partial, context) = offer
            .family_draft(&prior, "rx", &answer)
            .unwrap()
            .reconcile::<()>(|_| panic!("identical member qualifications need no adjudication"))
            .unwrap()
            .unwrap();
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
            // The degraded production history had a finite envelope over
            // concrete keys. Withdrawing it must create a valid subject issue.
            let previous =
                super::super::super::message_payload_composition::compose(&prior, &subject)
                    .unwrap();
            let previously_bounded = offer
                .family_draft(&previous, "rx", &answer)
                .unwrap()
                .reconcile::<()>(|_| panic!("identical member"))
                .unwrap()
                .unwrap()
                .0;
            let issue = &previously_bounded.records[&format!("{subject}:payload_issue")];
            assert_eq!(issue.requires, [subject.clone()].into());
            assert!(base.supports_subject_evidence(issue));
            // Simulate a misqualified concrete member, keeping the original
            // source cell. Reconciliation is separate from the final family audit.
            let mut disputed = prior.clone();
            let member = format!("{subject}:rx2");
            let original = disputed.records.get_mut(&member).unwrap();
            let Finding::ModelSupported {
                fact: Fact::Parameter { unit, .. },
            } = &mut original.finding
            else {
                panic!("concrete member required")
            };
            *unit = Some("Hz".into());
            let proof = original.evidence.clone();
            let make = || offer.family_draft(&disputed, "rx", &answer).unwrap();
            let external = Record {
                requires: [member.clone()].into(),
                evidence: proof.clone(),
                finding: Finding::Missing {
                    issue: "uses a particular indexed member".into(),
                },
            };
            let records = [("other:rule".into(), external)].into();
            assert!(make().has_external_dependents(&records, &disputed));
            // Broad payload proposals are subject to the same guard as single-family drafts.
            assert_eq!(
                external_member_reference(&records, &disputed, &partial),
                Some(("other:rule", member.as_str()))
            );
            assert_eq!(
                external_member_reference(&records, &disputed, &disputed),
                None
            );
            for invalid in [
                r#"{"decision":"covered","member_evidence":[],"family_evidence":[1]}"#,
                r#"{"decision":"covered","member_evidence":[1],"family_evidence":[781]}"#,
            ] {
                assert_eq!(
                    make()
                        .reconcile::<()>(|_| Ok(invalid.into()))
                        .unwrap()
                        .unwrap_err(),
                    "invalid_indexed_member_citation"
                );
            }
            let (recovered, context) = make()
                .reconcile::<()>(|ctx| {
                    assert!(
                        ctx.contains("original_member")
                            && ctx.contains("MHz")
                            && ctx.contains("Hz")
                    );
                    Ok(
                        r#"{"decision":"covered","member_evidence":[1],"family_evidence":[1]}"#
                            .into(),
                    )
                })
                .unwrap()
                .unwrap();
            let family = &recovered.records[&format!("{subject}:indexed_layout:key:rx")];
            assert!(proof.is_subset(&family.evidence));
            assert!(
                matches!(family.finding.supported_fact(), Some(Fact::Parameter { unit:Some(unit), .. }) if unit=="MHz")
            );
            assert!(
                disputed.records.contains_key(&member) && !recovered.records.contains_key(&member)
            );
            assert!(context.contains("Exact cited passages"));
            let mut replies = [
                r#"{"decision":"covered","member_evidence":[1],"family_evidence":[1]"#,
                r#"{"decision":"covered","member_evidence":[1],"family_evidence":[1]}"#,
            ]
            .into_iter();
            let mut calls = 0;
            assert!(
                make()
                    .reconcile::<()>(|context| {
                        if calls == 1 {
                            assert!(context.contains("failed validation: invalid_json"));
                        }
                        calls += 1;
                        Ok(replies.next().unwrap().into())
                    })
                    .unwrap()
                    .is_ok()
            );
            assert_eq!(calls, 2);
            let mut calls = 0;
            assert_eq!(
                make()
                    .reconcile::<()>(|_| {
                        calls += 1;
                        Ok(r#"{"decision":"covered","member_evidence":["#.into())
                    })
                    .unwrap()
                    .unwrap_err(),
                INCOMPLETE_MEMBER_JSON
            );
            assert_eq!(calls, 2);
            let mut calls = 0;
            let changed = serde_json::json!({"value":value,"unit":"invented_unit","evidence":[1]})
                .to_string();
            assert_eq!(
                offer.family_draft(&prior, "rx", &changed).err(),
                Some("unwitnessed_indexed_value_qualification")
            );
            assert_eq!(
                make()
                    .reconcile::<()>(|context| {
                        calls += 1;
                        assert!(context.contains("MHz") && context.contains("Hz"));
                        Ok(r#"{"decision":"special_case"}"#.into())
                    })
                    .unwrap()
                    .unwrap_err(),
                "operative_indexed_member_exception"
            );
            assert_eq!(calls, 1);
        }
        let invalid = serde_json::json!({"value":value,"unit":unit,"evidence":[888]}).to_string();
        assert_eq!(
            offer.family_draft(&prior, "tx", &invalid).err().unwrap(),
            "invalid_family_source_citation"
        );
    }
}

#[test]
fn an_exact_owned_numeric_declaration_can_recover_the_first_missing_field() {
    let source = "pulse 1 int repeat interval, seconds";
    let (base, prior) = source_offer(source, "pulse");
    let offset = source.find("int").unwrap();
    let count = 6..7;
    let field = offset..source.len();
    let prefix =
        super::super::CountedPrefix::read("Count", "1", &count, &source[field.clone()], &field)
            .unwrap();
    let (draft, context) = base.counted_position_candidate(&prior, &prefix).unwrap();
    let id = format!("{}:repeat_interval", base.subject());
    assert!(matches!(draft.records[&id].finding.supported_fact(),
        Some(Fact::Parameter { binding:Binding::Position{index:0}, value:ValueType::LogicalInteger{}, presence:Presence::Required{}, unit:Some(unit),default:None,..}) if unit=="seconds"));
    assert!(context.contains(source));
    assert!(
        !draft
            .records
            .contains_key(&format!("{}:payload_contract", base.subject()))
    );
    assert!(!prior.records.contains_key(&id));
}

#[test]
fn one_counted_field_keeps_its_identity_while_the_remaining_payload_stays_open() {
    let source = "INFO 2 string: maker and string: series";
    let (base, prior) = source_offer(source, "INFO");
    let column = source.find("string").unwrap()..source.len();
    let task = base.position_task(&prior, 1, 2, &(5..6), &column).unwrap();
    let candidate = task.source_proposal.as_ref().unwrap();
    let (review, audit_context) = base.positional_field(&task, &prior, candidate).unwrap();
    let subject = base.subject();
    let field = &review.records[&format!("{subject}:series")];
    assert!(matches!(
        field.finding.supported_fact(),
        Some(Fact::Parameter {
            binding: Binding::Position { index: 1 },
            value: ValueType::LogicalText {},
            ..
        })
    ));
    assert_eq!(
        field.evidence,
        prior.records[&format!("{subject}:operative")].evidence
    );
    assert_eq!(base.missing_positions(&review, 2), [0].into());
    assert!(
        !review
            .records
            .contains_key(&format!("{subject}:payload_contract"))
    );
    assert!(audit_context.contains(source));

    let mut invalid: serde_json::Value = serde_json::from_str(candidate).unwrap();
    invalid["at"] = 0.into();
    assert_eq!(
        base.positional_field(&task, &prior, &invalid.to_string())
            .unwrap_err(),
        "unbound_positional_proposal"
    );
    invalid["at"] = 1.into();
    invalid["evidence"] = serde_json::json!([900]);
    assert_eq!(
        base.positional_field(&task, &prior, &invalid.to_string())
            .unwrap_err(),
        "invalid_positional_source_locator"
    );
    invalid["evidence"] = serde_json::json!([1]);
    invalid["unit"] = "degrees".into();
    assert_eq!(
        base.positional_field(&task, &prior, &invalid.to_string())
            .unwrap_err(),
        "positional_qualification_without_source_witness"
    );
    assert_eq!(base.missing_positions(&prior, 2), [0, 1].into());
}

#[test]
fn the_final_rate_is_recoverable_without_assembling_the_partial_time_tuple() {
    // The extracted fixture retains the actual normative type and default cells.
    let original = include_str!("fixtures/rejected-catalogue/sender-table.html");
    let start = original.find("float1 -AZ").unwrap();
    let end = start + original[start..].find("</td>").unwrap();
    let count_start = original[..start].rfind(">5</td>").unwrap() + 1;
    let default_start = original
        .find("The antenna may request periodic carrier-to-noise estimates")
        .unwrap();
    let default_end = default_start + original[default_start..].find("</td>").unwrap();
    let count = count_start..count_start + 1;
    let column = start..end;
    let definition = default_start..default_end;
    let (mut offer, mut prior) = source_offer(original, "c");
    let original_anchor = prior.records[&format!("{}:operative", offer.subject())]
        .evidence
        .first()
        .unwrap()
        .clone();
    offer.excerpts = [count.clone(), column.clone(), definition.clone()]
        .into_iter()
        .map(|span| (evidence_id(&span), span))
        .collect();
    let proof: BTreeSet<_> = offer.excerpts.keys().cloned().collect();
    let anchor = evidence_id(&column);
    offer.occurrences.remove(&original_anchor);
    offer.occurrences.insert(anchor.clone(), proof);
    offer.declaration_proof = [anchor.clone()].into();
    prior
        .records
        .get_mut(&format!("{}:operative", offer.subject()))
        .unwrap()
        .evidence = [anchor].into();
    let task = offer.position_task(&prior, 4, 5, &count, &column).unwrap();
    let (candidate, ctx) = offer
        .positional_field(&task, &prior, task.source_proposal.as_ref().unwrap())
        .unwrap();
    let field = &candidate.records[&format!("{}:reporting_rate", offer.subject())];
    assert!(
        matches!(field.finding.supported_fact(), Some(Fact::Parameter {binding:Binding::Position{index:4},
        value:ValueType::LogicalInteger{},unit:Some(unit), presence:Presence::Optional{},default:Some(Literal::Integer(0)),..}) if unit=="Hertz")
    );
    assert!(field.evidence.contains(&evidence_id(&definition)));
    assert!(ctx.contains("fifth parameter"));
    assert_eq!(offer.missing_positions(&candidate, 5), [0, 1, 2, 3].into());
    assert!(
        !candidate
            .records
            .contains_key(&format!("{}:payload_contract", offer.subject()))
    );
}

#[test]
fn existing_optional_angular_operands_retain_their_ids_through_independent_property_repair() {
    let source = include_str!("fixtures/rejected-catalogue/sender-table.html");
    let start = source.find("conical scan setup (optional)").unwrap();
    let end = source[start..].find("<img").unwrap() + start;
    let source = &source[start..end];
    let col = source.find("float1 -AZ").unwrap();
    let col = col..col + source[col..].find("</td>").unwrap();
    let count = source.find(">5</td>").unwrap() + 1;
    let count = count..count + 1;
    let (base, mut prior) = source_offer(source, "c");
    let subject = base.subject();
    let proof = base.declaration_proof.clone();
    let names = [
        "azimuth_negative",
        "elevation_positive",
        "azimuth_positive",
        "elevation_negative",
    ];
    let ids = names.map(|n| format!("{subject}:{n}"));
    for (index, id) in ids.iter().enumerate() {
        prior.records.insert(
            id.clone(),
            Record {
                requires: [subject.clone(), format!("{subject}:operative")].into(),
                evidence: proof.clone(),
                finding: Finding::ModelSupported {
                    fact: Fact::Parameter {
                        message: subject.clone(),
                        binding: Binding::Position { index },
                        value: ValueType::LogicalDecimal {},
                        presence: Presence::Optional {},
                        unit: Some("degrees".into()),
                        default: None,
                    },
                },
            },
        );
    }
    assert_eq!(base.missing_positions(&prior, 5), [4].into());
    let units = super::super::message_payload_quality::UnitConflict {
        fields: ids.iter().map(String::as_str).collect(),
        documented_unit: None,
        epoch_based: true,
        evidence: proof.clone(),
    };
    let corrections = base.position_corrections(&prior, &count, &col, Some(&units), |_| false);
    assert_eq!(corrections.len(), 4);
    let mut repaired = prior.clone();
    for change in corrections {
        assert_eq!(change.id, ids[change.index]);
        assert_eq!(change.properties, ["unit", "outgoing_presence"]);
        let previous = &prior.records[&change.id];
        let (unit_only, unit_context) = change.single_property(previous, "unit").unwrap();
        assert!(matches!(
            unit_only.finding.supported_fact(),
            Some(Fact::Parameter {
                unit: None,
                presence: Presence::Optional {},
                ..
            })
        ));
        assert!(proof.is_subset(&unit_only.evidence));
        let (presence_only, presence_context) = change
            .single_property(previous, "outgoing_presence")
            .unwrap();
        assert!(
            matches!(presence_only.finding.supported_fact(), Some(Fact::Parameter { unit: Some(u), presence: Presence::Required{}, .. }) if u == "degrees")
        );
        assert_ne!(unit_context, presence_context);
        assert!(change.single_property(previous, "default").is_none());
        assert!(proof.is_subset(&change.field.evidence));
        assert!(matches!(
            change.field.finding.supported_fact(),
            Some(Fact::Parameter {
                presence: Presence::Required {},
                unit: None,
                ..
            })
        ));
        repaired.records.insert(change.id, change.field);
    }
    assert!(
        base.position_corrections(&repaired, &count, &col, None, |_| false)
            .is_empty()
    );
    assert_eq!(base.missing_positions(&repaired, 5), [4].into());
    assert!(
        !repaired
            .records
            .contains_key(&format!("{subject}:payload_contract"))
    );
    let preserved =
        base.position_corrections(&prior, &count, &col, Some(&units), |index| index == 1);
    assert_eq!(preserved[1].properties, ["unit"]);
    assert!(matches!(
        preserved[1].field.finding.supported_fact(),
        Some(Fact::Parameter {
            presence: Presence::Optional {},
            ..
        })
    ));
}

#[test]
fn rejected_combined_binding_can_be_reviewed_from_two_declared_properties() {
    for (name, source) in [
        (
            "B",
            include_str!("fixtures/archived-indexed/frequency.html"),
        ),
        (
            "P",
            include_str!("fixtures/archived-indexed/polarization.html"),
        ),
    ] {
        let (base, mut prior) = source_offer(source, name);
        if name == "B" {
            let subject = base.subject();
            for key in ["rx2", "rx3", "tx2", "tx3"] {
                prior.records.insert(
                    format!("{subject}:{key}"),
                    Record {
                        requires: [subject.clone(), format!("{subject}:operative")].into(),
                        evidence: base.declaration_proof.clone(),
                        finding: Finding::ModelSupported {
                            fact: Fact::Parameter {
                                message: subject.clone(),
                                binding: Binding::Key {
                                    name: key.into(),
                                    separator: "=".into(),
                                },
                                value: ValueType::LogicalDecimal {},
                                unit: Some("MHz".into()),
                                presence: Presence::Optional {},
                                default: None,
                            },
                        },
                    },
                );
            }
        }
        let offer = base.indexed_offer(&prior).unwrap();
        for prefix in ["rx", "tx"] {
            let (key, extent) = offer.binding_witnesses(prefix).unwrap();
            assert!(key.contains(&format!(r#""key_prefix":"{prefix}""#)));
            assert!(key.contains(r#""first_index":2"#));
            assert!(extent.contains(r#""upper_bound":null"#));
            assert_ne!(key, extent);
            let source_domain = offer.source_family_value(&prior, prefix).unwrap();
            let proposal: serde_json::Value = serde_json::from_str(&source_domain).unwrap();
            assert!(!proposal["evidence"].as_array().unwrap().is_empty());
            if name == "B" {
                assert_eq!(proposal["value"]["kind"], "logical_decimal");
                assert_eq!(proposal["unit"], "MHz");
            } else {
                let unrelated = serde_json::json!({"value":{"kind":"logical_decimal"},"unit":null,"evidence":[1]});
                assert_eq!(
                    offer
                        .family_draft(&prior, prefix, &unrelated.to_string())
                        .err(),
                    Some("indexed_value_conflicts_with_declared_literals")
                );

                let mut whole = offer.draft_from_enum().unwrap();
                whole
                    .groups
                    .iter_mut()
                    .find(|g| g.prefix == prefix)
                    .unwrap()
                    .value = ValueType::LogicalDecimal {};
                offer.attach_open_evidence(&mut whole);
                assert!(
                    offer.admit(&prior, &whole).is_none(),
                    "a complete proposal must obey the same literal evidence"
                );

                assert_eq!(
                    proposal["value"]["values"],
                    serde_json::json!(["H", "L", "R", "V"])
                );
                assert!(proposal["unit"].is_null());
            }
        }
        assert!(offer.binding_witnesses("RX").is_none());
    }
    let source = "Example: tray2=red tray3=blue (...). No maximum index for tray.";
    let (base, prior) = source_offer(source, "inventory");
    if let Some(offer) = base.indexed_offer(&prior) {
        assert!(offer.binding_witnesses("tray").is_none());
    }
}
