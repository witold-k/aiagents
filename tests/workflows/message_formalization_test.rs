// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;
use crate::workflows::message_semantics::prepare_records_with_policy;

const SOURCE: &str = "R takes one interval in seconds. 0 suppresses repeats.";
const ENTITY: &str = "entity:0";
const PROPOSAL: &str = r#"{"payload":"complete","fields":[{"id":"interval","at":0,"type":"integer","unit":"seconds","optional":false,"evidence":[1]}],"rule":{"id":"suppress","parameter":"interval","equals":0,"modality":"must","effect":"disable_periodic_sending","witness":"0 suppresses repeats","evidence":[1]}}"#;

fn offer() -> Offer<'static> {
    let span = 0..SOURCE.len();
    let proof = evidence_id(&span);
    Offer {
        entity: ENTITY,
        direction: PayloadDirection::Outgoing,
        excerpts: BTreeMap::from([(proof.clone(), span)]),
        declaration_proof: BTreeSet::from([proof.clone()]),
        catalogue_proof: BTreeSet::new(),
        fragment_contexts: BTreeMap::new(),
        selector_anchors: BTreeSet::new(),
        names: BTreeSet::from(["R".into()]),
        empty_rows: Vec::new(),
        counted_positions: None,
        named_cells: BTreeMap::new(),
        named_contexts: BTreeMap::new(),
        fixed_values: BTreeMap::new(),
        named_defaults: BTreeMap::new(),
        occurrences: BTreeMap::from([(proof.clone(), BTreeSet::from([proof]))]),
        prose_passages: BTreeMap::new(),
        focused_occurrences: BTreeMap::new(),
        focused_excerpts: BTreeSet::new(),
        section_paths: BTreeMap::new(),
        prior_authority_conflict: false,
        authority_challenge: None,
        rejected_authority_anchors: BTreeSet::new(),
        source: SOURCE,
    }
}

fn model(prompt: &str, _: &str) -> Result<String, ()> {
    Ok(if prompt == PROPOSE { PROPOSAL } else { "1" }.into())
}

#[test]
fn a_continued_unit_needs_the_accepted_position_and_its_own_review() {
    let source = "| R reports a depth. | 1 int depth metres |\n| Depth is in metres. | |\n";
    let end = source.find('\n').unwrap() + 1;
    let start = source.find("1 int").unwrap();
    let declaration = start..start + "1 int depth metres".len();
    let supporting = end..source.len();
    let anchor = evidence_id(&(0..end));
    let mut offer = offer();
    offer.source = source;
    offer.excerpts = BTreeMap::from([
        (anchor.clone(), 0..end),
        (evidence_id(&declaration), declaration.clone()),
        (evidence_id(&supporting), supporting.clone()),
    ]);
    offer.declaration_proof = [anchor.clone()].into();
    offer.occurrences =
        BTreeMap::from([(anchor.clone(), offer.excerpts.keys().cloned().collect())]);
    offer.fragment_contexts.insert(
        anchor,
        FragmentContext {
            authority: serde_json::json!({"fixture":true}),
            headings: Vec::new(),
            operand_declarations: vec![declaration.clone()],
            units: BTreeMap::from([(
                0,
                FragmentUnit {
                    unit: "metres".into(),
                    kind: FieldValue::Integer,
                    declaration: declaration.clone(),
                    evidence: vec![declaration.clone(), supporting.clone()],
                },
            )]),
        },
    );
    let field: Field = serde_json::from_value(serde_json::json!({
        "id":"depth","at":0,"type":"integer","optional":false,"evidence":[1]
    }))
    .unwrap();
    let selected = offer.excerpts.keys().cloned().collect();
    assert!(
        offer
            .fragment_unit_review(&field, &offer.ordered(), &selected, &BTreeSet::from([1, 2]))
            .is_none()
    );
    for (position, citation, answer, expected_reviews) in [
        (0, 1, "1", 1),
        (0, 1, "2", 1),
        (1, 1, "1", 0),
        (0, 3, "1", 0),
    ] {
        let mut reviews = 0;
        let review = offer
            .interpret_with(|prompt, data| {
                if prompt == PROPOSE {
                    assert!(data.contains("Depth is in metres."));
                    return Ok::<_, ()>(
                        serde_json::json!({"payload":"partial", "fields":[{
                            "id":"depth","at":position,"type":"integer","optional":false,
                            "evidence":[citation],
                        }]})
                        .to_string(),
                    );
                }
                if prompt == FRAGMENT_UNIT_REVIEW {
                    reviews += 1;
                    assert!(data.contains("Depth is in metres."));
                    assert!(data.contains("1 int depth metres"));
                    let context: serde_json::Value = serde_json::from_str(data).unwrap();
                    assert_eq!(
                        context["ordered_operand_declarations"],
                        serde_json::json!([
                            {"n": 2, "text": "1 int depth metres"}
                        ])
                    );
                    return Ok(answer.into());
                }
                Ok("1".into())
            })
            .unwrap();
        assert_eq!(reviews, expected_reviews);
        let field = &review.records[&format!("{}:depth", offer.subject())];
        let Some(Fact::Parameter { unit, .. }) = field.finding.supported_fact() else {
            panic!("expected a supported base field")
        };
        let promoted = expected_reviews == 1 && answer == "1";
        assert_eq!(unit.as_deref(), promoted.then_some("metres"));
        if promoted {
            assert!(field.evidence.contains(&evidence_id(&declaration)));
            assert!(field.evidence.contains(&evidence_id(&supporting)));
        }
    }
}

#[test]
fn malformed_payload_proposal_gets_one_focused_request() {
    let mut issues = Vec::new();
    let accepted =
        recover_payload_proposal("{".into(), &mut issues, || Ok::<_, ()>(PROPOSAL.into())).unwrap();
    assert_eq!(accepted, PROPOSAL);
    assert_eq!(issues, ["payload_proposal/1/invalid_json"]);

    let mut issues = Vec::new();
    let result = recover_payload_proposal("".into(), &mut issues, || Ok::<_, ()>("{}".into()));
    assert_eq!(result, Ok("{}".into()));
    assert_eq!(
        issues,
        [
            "payload_proposal/1/empty_model_response",
            "payload_proposal/2/invalid_response_schema",
        ]
    );
}

#[test]
fn authority_review_uses_original_rowspan_grid_coordinates() {
    let source = concat!(
        "# Controller catalogue\n\n",
        "<table>\n",
        "<tr><th>Family</th><th>Wire label</th><th>Payload</th></tr>\n",
        "<tr><td rowspan=\"2\">ordinary</td><td>Acknowledge</td><td>None</td></tr>\n",
        "<tr><td>Sample starts a read</td><td>A counter</td></tr>\n",
        "<tr><td>special</td><td rowspan=\"2\">Stream</td><td>Channel</td></tr>\n",
        "<tr><td>extended</td><td>Threshold</td></tr>\n",
        "</table>\n",
    );
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let layout = crate::workflows::chunked_transform::logical_rows::reconstruct(&analysis);
    for (name, row_marker, includes_continuation) in [
        ("Sample", "<tr><td>Sample", false),
        ("Stream", "<tr><td>special", true),
    ] {
        let (_, row) = analysis
            .source_row_at(source.find(row_marker).unwrap())
            .unwrap();
        let span = row.span.start..row.span.end;
        let proof = evidence_id(&span);
        let offer = Offer {
            source,
            excerpts: BTreeMap::from([(proof.clone(), span)]),
            declaration_proof: BTreeSet::from([proof.clone()]),
            names: BTreeSet::from([name.into()]),
            ..offer()
        };
        let rows = offer.authority_rows(&analysis, &layout);
        let review = &rows[&proof];
        assert_eq!(review.column, 1);
        let context: serde_json::Value = serde_json::from_str(&review.row_context).unwrap();
        assert!(context["selected_cell"].as_str().unwrap().starts_with(name));
        if includes_continuation {
            let continuation = context["source_rows_covered_by_selected_cell"][0]
                .as_str()
                .unwrap();
            assert!(source.contains(continuation));
            assert!(continuation.contains("Threshold"));
        } else {
            assert!(context["source_rows_covered_by_selected_cell"].is_null());
        }
    }
}

#[test]
fn continued_authority_recovery_uses_the_owned_catalogue_rows_and_keeps_payload_open() {
    let source = concat!(
        "# Controller catalogue\n\n<table>\n",
        "<tr><th>Family</th><th>Wire label</th><th>Meaning</th></tr>\n",
        "<tr><td>report</td><td rowspan=\"5\">Measure</td><td>Current reading</td></tr>\n",
        "<tr><td></td><td>First condition</td></tr>\n",
        "<tr><td></td><td>Second condition</td></tr>\n",
        "<tr><td></td><td>Separate field</td></tr>\n",
        "<tr><td></td><td>Normative operation</td></tr>\n",
        "<tr><td>reserved</td><td>measure</td><td>Other owner</td></tr>\n",
        "</table>\n",
    );
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let layout = crate::workflows::chunked_transform::logical_rows::reconstruct(&analysis);
    let (_, row) = analysis
        .source_row_at(source.find("<tr><td>report").unwrap())
        .unwrap();
    let span = row.span.start..row.span.end;
    let proof = evidence_id(&span);
    let mut offer = Offer {
        source,
        excerpts: BTreeMap::from([(proof.clone(), span)]),
        declaration_proof: BTreeSet::from([proof.clone()]),
        occurrences: BTreeMap::from([(proof.clone(), BTreeSet::from([proof.clone()]))]),
        names: BTreeSet::from(["Measure".into()]),
        ..offer()
    };
    let prior = offer
        .interpret_with_authority(true, None, |_, _| Ok::<_, ()>("2".into()))
        .unwrap();
    let rows = offer.authority_rows(&analysis, &layout);
    assert!(rows[&proof].continued_catalogue_context.is_none());
    offer.catalogue_proof.insert(proof.clone());
    let rows = offer.authority_rows(&analysis, &layout);
    let row = &rows[&proof];
    assert!(!row.row_context.contains("Normative operation"));
    let complete = row.continued_catalogue_context.as_ref().unwrap();
    assert!(complete.contains("Normative operation"));
    assert!(!complete.contains("Other owner"));
    let (review, _) = offer.unresolved_declaration(&prior, &rows).unwrap();
    assert!(
        review
            .records
            .contains_key(&format!("{}:operative", offer.subject()))
    );
    assert!(
        !review
            .records
            .contains_key(&format!("{}:payload_contract", offer.subject()))
    );
    offer.prior_authority_conflict = true;
    assert!(offer.unresolved_declaration(&prior, &rows).is_none());
}

#[test]
fn authority_refinement_restricts_review_to_the_bound_source_row() {
    let source = "# Motor commands\n\n| Id | Payload |\n| --- | --- |\n| S | one integer |\n| s | example |\n";
    let start = source.find("| S |").unwrap();
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let (_, row) = analysis.source_row_at(start).unwrap();
    let span = row.span.start..row.span.end;
    let proof = evidence_id(&span);
    let mut offer = Offer {
        source,
        excerpts: BTreeMap::from([(proof.clone(), span)]),
        declaration_proof: BTreeSet::from([proof.clone()]),
        occurrences: BTreeMap::from([(proof.clone(), BTreeSet::from([proof]))]),
        names: BTreeSet::from(["S".into()]),
        ..offer()
    };
    let layout = crate::workflows::chunked_transform::logical_rows::reconstruct(&analysis);
    let rows = offer.authority_rows(&analysis, &layout);
    assert_eq!(rows.len(), 1);
    let rows = rows
        .into_iter()
        .map(|(anchor, row)| (anchor, row.row_context))
        .collect();
    let review = offer
        .interpret_with_authority(true, Some(&rows), |prompt, context| {
            if prompt == TABLE_ROW_AUTHORITY {
                let input: serde_json::Value = serde_json::from_str(context).unwrap();
                assert_eq!(input["selected_cell"], "S");
                assert_eq!(input["first_row"][0], "Id");
                assert!(!context.contains("example"));
            }
            model(prompt, context)
        })
        .unwrap();
    assert!(
        review
            .records
            .contains_key(&format!("{}:operative", subject(ENTITY)))
    );
    let rejected = offer
        .interpret_with_authority(true, Some(&rows), |prompt, context| {
            assert_eq!(prompt, TABLE_ROW_AUTHORITY, "{context}");
            Ok::<_, ()>("2".into())
        })
        .unwrap();
    assert!(
        rejected
            .records
            .contains_key(&format!("{}:authority_issue", subject(ENTITY)))
    );
    offer.names = BTreeSet::from(["s".into()]);
    assert!(offer.authority_rows(&analysis, &layout).is_empty());
}

#[test]
fn complete_semantics_require_an_explicit_policy_and_all_dependencies() {
    let mut review = offer().interpret_with(model).unwrap();
    let payload = format!("{}:payload_contract", subject(ENTITY));
    let behavior = format!("{}:rule:suppress", subject(ENTITY));
    assert!(
        prepare_records_with_policy(&review.records, std::slice::from_ref(&payload), false)
            .is_err()
    );
    let ready =
        prepare_records_with_policy(&review.records, &[payload.clone(), behavior.clone()], true)
            .unwrap();
    assert!(ready.contains("model_supported"));
    assert!(ready.contains("logical_integer"));
    assert!(ready.contains("parameter_equals"));
    assert_eq!(offer().bind(&review).unwrap().len(), 1);
    review
        .records
        .remove(&format!("{}:interval", subject(ENTITY)));
    assert!(prepare_records_with_policy(&review.records, &[payload, behavior], true).is_err());
}

#[test]
fn a_special_numeric_value_does_not_make_an_open_integer_an_enumeration() {
    let response = PROPOSAL.replace(r#""type":"integer""#, r#""type":"integer","values":[0]"#);
    let review = offer()
        .interpret_with(|prompt, _| {
            Ok::<_, ()>(
                match prompt {
                    PROPOSE => response.as_str(),
                    FIELD_REVIEW => "2",
                    _ => "1",
                }
                .into(),
            )
        })
        .unwrap();
    let root = subject(ENTITY);
    assert!(matches!(
        review.records[&format!("{root}:interval")].finding,
        Finding::ModelSupported {
            fact: Fact::Parameter {
                value: ValueType::LogicalInteger {},
                ..
            }
        }
    ));
    assert!(
        review
            .records
            .contains_key(&format!("{root}:rule:suppress"))
    );
}

#[test]
fn an_empty_payload_witness_binds_the_outgoing_label_to_the_same_original_row() {
    let source =
        "<tr><td>Request body</td><td>{ }</td></tr><tr><td>Reply body</td><td>{answer}</td></tr>";
    let span = 0..source.len();
    let first = 0..source.find("</tr>").unwrap() + "</tr>".len();
    assert!(contains_empty_braces(&source[first.clone()]));
    let proof = evidence_id(&span);
    let row_id = evidence_id(&first);
    let start = source.find("Request body").unwrap();
    let offer = Offer {
        source,
        excerpts: BTreeMap::from([(proof.clone(), span), (row_id.clone(), first.clone())]),
        declaration_proof: BTreeSet::from([proof.clone()]),
        occurrences: BTreeMap::from([(proof.clone(), BTreeSet::from([proof, row_id.clone()]))]),
        empty_rows: vec![EmptyPayloadRow {
            span: first,
            label: Some(start..start + "Request body".len()),
            excludes: Some(PayloadDirection::Response),
        }],
        ..offer()
    };
    for accepted in [true, false] {
        let review = offer
            .interpret_with(|prompt, input| {
                Ok::<_, ()>(
                    match prompt {
                        PROPOSE => r#"{"payload":"partial","fields":[]}"#,
                        EMPTY_SLOT_REVIEW => {
                            assert!(input.contains("Exact row label: Request body"));
                            assert!(input.contains("Selected direction: outgoing request"));
                            assert!(!input.contains("Reply body"));
                            if accepted { "1" } else { "2" }
                        }
                        _ => "1",
                    }
                    .into(),
                )
            })
            .unwrap();
        assert_eq!(
            review
                .records
                .contains_key(&format!("{}:payload_contract", subject(ENTITY))),
            accepted
        );
        if accepted {
            assert!(
                review.records[&format!("{}:cardinality", subject(ENTITY))]
                    .evidence
                    .contains(&row_id)
            );
        }
    }
    let response = Offer {
        direction: PayloadDirection::Response,
        ..offer
    };
    let reviewed = response
        .interpret_with(|prompt, _| {
            Ok::<_, ()>(
                match prompt {
                    RESPONSE_PROPOSE => r#"{"payload":"empty","fields":[]}"#,
                    EMPTY_SLOT_REVIEW => {
                        panic!("the request row cannot serve as response evidence")
                    }
                    _ => "1",
                }
                .into(),
            )
        })
        .unwrap();
    assert!(
        !reviewed
            .records
            .contains_key(&format!("{}:payload_contract", response.subject()))
    );
}

#[test]
fn an_empty_alternative_cannot_satisfy_an_empty_contract() {
    let source = "| Return | {one} or {} |";
    let span = 0..source.len();
    let id = evidence_id(&span);
    let offer = Offer {
        source,
        excerpts: BTreeMap::from([(id.clone(), span.clone())]),
        declaration_proof: BTreeSet::from([id.clone()]),
        occurrences: BTreeMap::from([(id.clone(), BTreeSet::from([id]))]),
        empty_rows: vec![EmptyPayloadRow {
            span,
            label: None,
            excludes: None,
        }],
        ..offer()
    };
    let review = offer
        .interpret_with(|prompt, _| {
            Ok::<_, ()>(
                match prompt {
                    PROPOSE => r#"{"payload":"empty","fields":[]}"#,
                    EMPTY_SLOT_REVIEW => panic!("an alternative is ineligible"),
                    _ => "1",
                }
                .into(),
            )
        })
        .unwrap();
    assert!(
        !review
            .records
            .contains_key(&format!("{}:payload_contract", subject(ENTITY)))
    );
    assert!(
        review
            .records
            .contains_key(&format!("{}:payload_issue", subject(ENTITY)))
    );
    assert!(!is_empty_braces("{one} or {}"));
    assert!(is_empty_braces(" { } "));
}

#[test]
fn several_accepted_empty_rows_do_not_define_one_payload_slot() {
    let source = "| Intake | {} |\n| Dispatch | {} |";
    let first = 0..source.find('\n').unwrap();
    let second = first.end + 1..source.len();
    let first_id = evidence_id(&first);
    let second_id = evidence_id(&second);
    let offer = Offer {
        source,
        excerpts: BTreeMap::from([
            (first_id.clone(), first.clone()),
            (second_id.clone(), second.clone()),
        ]),
        declaration_proof: BTreeSet::from([first_id.clone()]),
        occurrences: BTreeMap::from([(first_id.clone(), BTreeSet::from([first_id, second_id]))]),
        empty_rows: vec![
            EmptyPayloadRow {
                span: first,
                label: Some(2..8),
                excludes: None,
            },
            EmptyPayloadRow {
                span: second.clone(),
                label: Some(second.start + 2..second.start + 10),
                excludes: None,
            },
        ],
        ..offer()
    };
    let review = offer
        .interpret_with(|prompt, _| {
            Ok::<_, ()>(
                if prompt == PROPOSE {
                    r#"{"payload":"empty","fields":[]}"#
                } else {
                    "1"
                }
                .into(),
            )
        })
        .unwrap();
    assert!(
        !review
            .records
            .contains_key(&format!("{}:payload_contract", subject(ENTITY)))
    );
}

#[test]
fn an_optional_terminator_requires_a_complete_empty_payload_and_its_own_evidence() {
    const SOURCE: &str = "R has no outgoing arguments. If the payload is blank, the NULL terminator may be included or omitted.";
    let span = 0..SOURCE.len();
    let proof = evidence_id(&span);
    let offer = Offer {
        source: SOURCE,
        excerpts: BTreeMap::from([(proof.clone(), span)]),
        declaration_proof: BTreeSet::from([proof.clone()]),
        occurrences: BTreeMap::from([(proof.clone(), BTreeSet::from([proof]))]),
        ..offer()
    };
    let get_review = |confirm_encoding: bool| {
        offer
            .interpret_with(|prompt, _| {
                Ok::<_, ()>(
                    match prompt {
                        PROPOSE => r#"{"payload":"empty","fields":[]}"#,
                        BLANK_TERMINATOR_REVIEW if !confirm_encoding => "2",
                        _ => "1",
                    }
                    .into(),
                )
            })
            .unwrap()
    };
    let root = subject(ENTITY);
    let rule = format!("{root}:rule:blank_terminator");
    let payload = format!("{root}:payload_contract");
    let mut review = get_review(true);
    assert!(matches!(
        review.records[&rule].finding,
        Finding::ModelSupported {
            fact: Fact::BehaviorRule {
                effect: Effect::RequireEmptyPayload { nul_optional: true },
                ..
            },
        }
    ));
    assert!(review.records[&rule].requires.contains(&payload));
    assert!(offer.supports_evidence(&review.records[&rule]));
    assert!(!get_review(false).records.contains_key(&rule));
    review.records.remove(&payload);
    assert!(prepare_records_with_policy(&review.records, &[rule], true).is_err());
}

#[test]
fn prior_catalogue_authority_is_reused_and_preserves_assurance() {
    let mut offer = offer();
    offer.catalogue_proof.clone_from(&offer.declaration_proof);
    let review = offer
        .interpret_with(|prompt, data| {
            assert_ne!(prompt, AUTHORITY);
            model(prompt, data)
        })
        .unwrap();
    let root = subject(ENTITY);
    assert!(matches!(
        review.records[&root].finding,
        Finding::Structural {
            fact: Fact::Subject { .. }
        }
    ));
    assert!(matches!(
        review.records[&format!("{root}:operative")].finding,
        Finding::ModelSupported {
            fact: Fact::OperativeDefinition { .. }
        }
    ));
}

#[test]
fn a_sending_gate_can_be_ready_independently_of_the_payload_layout() {
    let source = "Send this report only after the supervisor has approved it and the preceding response contains no error.";
    let span = 0..source.len();
    let proof = evidence_id(&span);
    let offer = Offer {
        source,
        excerpts: BTreeMap::from([(proof.clone(), span)]),
        declaration_proof: BTreeSet::from([proof.clone()]),
        occurrences: BTreeMap::from([(proof.clone(), BTreeSet::from([proof]))]),
        ..offer()
    };
    let base = r#"{"modality":"must","conditions":[{"input":"approved","enabled":true,"witness":"the supervisor has approved it"},{"input":"response_error","enabled":false,"witness":"the preceding response contains no error"}],"evidence":[1]}"#;
    let root = subject(ENTITY);
    let gate_id = format!("{root}:rule:sending_gate");
    for (reply, accepted) in [
        (base.into(), true),
        (base.replace("contains no error", "has an error"), false),
    ] {
        let review = offer
            .interpret_with(|prompt, _| {
                Ok::<_, ()>(match prompt {
                    PROPOSE => r#"{"payload":"partial","fields":[]}"#.into(),
                    SEND_GATE_PROPOSE => reply.clone(),
                    _ => "1".into(),
                })
            })
            .unwrap();
        assert_eq!(review.records.contains_key(&gate_id), accepted);
        assert!(
            !review
                .records
                .contains_key(&format!("{root}:payload_contract"))
        );
        if accepted {
            let context =
                prepare_records_with_policy(&review.records, std::slice::from_ref(&gate_id), true)
                    .unwrap();
            assert!(context.contains("require_for_sending"));
            assert!(context.contains("response_error"));
        }
    }
}

#[test]
fn an_explicit_sending_modality_is_preserved_instead_of_being_softened() {
    const SOURCE: &str = "The event will be sent when the controller approves it and after the preceding reply reports no error.";
    let span = 0..SOURCE.len();
    let proof = evidence_id(&span);
    let offer = Offer {
        source: SOURCE,
        excerpts: BTreeMap::from([(proof.clone(), span)]),
        declaration_proof: BTreeSet::from([proof.clone()]),
        occurrences: BTreeMap::from([(proof.clone(), BTreeSet::from([proof]))]),
        ..offer()
    };
    let review = offer.interpret_with(|prompt, data| {
        Ok::<_, ()>(match prompt {
            PROPOSE => r#"{"payload":"partial","fields":[]}"#,
            SEND_GATE_PROPOSE => r#"{"modality":"should","conditions":[{"input":"authorized","enabled":true,"witness":"The event will be sent when the controller approves it"},{"input":"reply_error","enabled":false,"witness":"the preceding reply reports no error"}],"evidence":[1]}"#,
            EXPLICIT_SEND_MODAL_REVIEW => {
                assert!(data.contains("Proposed sending gate (Will)"));
                "1"
            },
            SEND_GATE_REVIEW => panic!("the exact asserted modality was lost"),
            _ => "1",
        }.into())
    }).unwrap();
    let id = format!("{}:rule:sending_gate", subject(ENTITY));
    assert!(matches!(
        review.records[&id].finding,
        Finding::ModelSupported {
            fact: Fact::BehaviorRule {
                modality: Modality::Will,
                ..
            },
        }
    ));
}

#[test]
fn a_closed_integer_domain_is_typed_and_mixed_literals_stay_unresolved() {
    let source = "Two fields: code is one of 1, 2, or 3. Label is free text.";
    let span = 0..source.len();
    let proof = evidence_id(&span);
    let offer = Offer {
        source,
        excerpts: BTreeMap::from([(proof.clone(), span)]),
        declaration_proof: BTreeSet::from([proof.clone()]),
        occurrences: BTreeMap::from([(proof.clone(), BTreeSet::from([proof]))]),
        ..offer()
    };
    let base = r#"{"payload":"complete","fields":[{"id":"code","at":0,"type":"enumeration","values":[1,2,3],"optional":false,"evidence":[1]},{"id":"label","at":1,"type":"text","optional":false,"evidence":[1]}]}"#;
    let root = subject(ENTITY);
    for (spec, ready) in [
        (base.into(), true),
        (base.replace("[1,2,3]", r#"[1,2,"3"]"#), false),
    ] {
        let review = offer
            .interpret_with(|prompt, _| {
                Ok::<_, ()>(if prompt == PROPOSE {
                    spec.clone()
                } else {
                    "1".into()
                })
            })
            .unwrap();
        assert_eq!(
            review
                .records
                .contains_key(&format!("{root}:payload_contract")),
            ready
        );
        if ready {
            assert!(matches!(&review.records[&format!("{root}:code")].finding,
                Finding::ModelSupported { fact: Fact::Parameter { value: ValueType::IntegerEnumeration { values }, .. } } if *values == BTreeSet::from([1, 2, 3])));
        }
    }
}

#[test]
fn exact_behavior_quote_can_recover_one_wrong_pointer_but_cannot_choose_between_occurrences() {
    let text = "Declares an action. Unrelated text. Declares an action.";
    let first = 0..19;
    let noise = 20..35;
    let repeated = 36..text.len();
    let excerpts = [first, noise, repeated].map(|span| (evidence_id(&span), span));
    let offer = Offer {
        source: text,
        excerpts: excerpts.clone().into_iter().collect(),
        ..offer()
    };
    let ordered = offer.ordered();
    let mut selected = excerpts
        .iter()
        .map(|(id, _)| id.clone())
        .collect::<BTreeSet<_>>();
    let quote = "Declares an action";
    let wrong = BTreeSet::from([2]);
    assert_eq!(
        offer.bind_rule_quote(&ordered, &selected, &wrong, quote),
        None
    );
    assert_eq!(
        offer.bind_rule_quote(&ordered, &selected, &BTreeSet::from([3]), quote),
        Some(3)
    );
    selected.remove(&excerpts[2].0);
    assert_eq!(
        offer.bind_rule_quote(&ordered, &selected, &wrong, quote),
        Some(1)
    );
}

#[test]
fn exact_key_placeholder_corrects_a_positional_proposal() {
    let source = "No positional values. The optional key is limit=&lt;integer limit&gt;.";
    let span = 0..source.len();
    let proof = evidence_id(&span);
    let offer = Offer {
        source,
        excerpts: BTreeMap::from([(proof.clone(), span)]),
        declaration_proof: BTreeSet::from([proof.clone()]),
        occurrences: BTreeMap::from([(proof.clone(), BTreeSet::from([proof]))]),
        ..offer()
    };
    let review = offer.interpret_with(|prompt, data| {
        Ok::<_, ()>(match prompt {
            PROPOSE => r#"{"payload":"complete","fields":[{"id":"limit","at":0,"type":"integer","optional":true,"evidence":[1]}]}"#.into(),
            FIELD_REVIEW | COVERAGE_REVIEW => {
                assert!(data.contains(r#""name":"limit","separator":"="#));
                "1".into()
            }
            _ => "1".into(),
        })
    }).unwrap();
    let field = &review.records[&format!("{}:limit", subject(ENTITY))];
    assert!(
        matches!(&field.finding, Finding::ModelSupported { fact: Fact::Parameter { binding: Binding::Key { name, separator }, .. } } if name == "limit" && separator == "=")
    );
    assert!(explicit_keys("mode=auto or <td colspan=\"2\"> and 0=<reserved>").is_empty());
}

#[test]
fn numeric_runtime_comparison_preserves_units_and_the_optional_field_branch() {
    let rule = r#"{"id":"execute","parameter":"time","absent":true,"before_context":"now","modality":"must","effect":"execute_immediately","witness":"If no time is given, or the time is past, execute immediately.","evidence":[1]}"#;
    let source = "The optional time is a decimal in epoch seconds. If no time is given, or the time is past, execute immediately.";
    let span = 0..source.len();
    let proof = evidence_id(&span);
    let offer = Offer {
        source,
        excerpts: BTreeMap::from([(proof.clone(), span)]),
        declaration_proof: BTreeSet::from([proof.clone()]),
        occurrences: BTreeMap::from([(proof.clone(), BTreeSet::from([proof]))]),
        ..offer()
    };
    let mut review = offer.interpret_with(|prompt, _| {
        Ok::<_, ()>(match prompt {
            PROPOSE => r#"{"payload":"complete","fields":[{"id":"time","at":{"name":"time","separator":"="},"type":"decimal","unit":"epoch seconds","optional":true,"evidence":[1]}]}"#.into(),
            RULE_PROPOSE => rule.into(),
            _ => "1".into(),
        })
    }).unwrap();
    let id = format!("{}:rule:execute", subject(ENTITY));
    let context =
        prepare_records_with_policy(&review.records, std::slice::from_ref(&id), true).unwrap();
    assert!(context.contains("less_than"));
    assert!(context.contains("absent"));
    assert!(context.contains("epoch seconds"));
    let Finding::ModelSupported {
        fact:
            Fact::BehaviorRule {
                applicability:
                    Applicability::When {
                        predicate: Predicate::Any { terms },
                    },
                ..
            },
    } = &mut review.records.get_mut(&id).unwrap().finding
    else {
        panic!("expected a disjunction")
    };
    let Predicate::LessThan { unit, .. } = &mut terms[1] else {
        panic!("expected a typed numeric comparison")
    };
    *unit = Some("wrong clock scale".into());
    assert!(offer.bind(&review).is_err());
}

#[test]
fn a_runtime_guard_can_control_an_effect_using_the_decoded_value() {
    let source = "Set advisory category to the selected value. Only use with switching enabled.";
    let span = 0..source.len();
    let proof = evidence_id(&span);
    let offer = Offer {
        source,
        excerpts: BTreeMap::from([(proof.clone(), span)]),
        declaration_proof: BTreeSet::from([proof.clone()]),
        occurrences: BTreeMap::from([(proof.clone(), BTreeSet::from([proof]))]),
        ..offer()
    };
    let complete = r#"{"id":"change","parameter":"interval","context_flag":"switching_enabled","scope_witness":"Only use with switching enabled.","modality":"must","effect":"request_value_change","state":"category","witness":"Set advisory category to the selected value.","evidence":[1]}"#;
    let behavior = format!("{}:rule:change", subject(ENTITY));
    for (witness, accepted) in [
        ("Only use with switching enabled.", true),
        ("fabricated capability", false),
    ] {
        let rule = complete.replace("Only use with switching enabled.", witness);
        let review = offer.interpret_with(|prompt, _| {
            Ok::<_, ()>(match prompt {
                PROPOSE => r#"{"payload":"complete","fields":[{"id":"interval","at":0,"type":"integer","optional":false,"evidence":[1]}]}"#.into(),
                RULE_PROPOSE => rule.clone(),
                _ => "1".into(),
            })
        }).unwrap();
        assert_eq!(review.records.contains_key(&behavior), accepted);
        if accepted {
            let result =
                prepare_records_with_policy(&review.records, std::slice::from_ref(&behavior), true)
                    .unwrap();
            assert!(result.contains("request_value_change"));
            assert!(result.contains("switching_enabled"));
        }
    }
}

#[test]
fn unknown_authority_or_incomplete_coverage_withholds_the_payload() {
    for declined in [AUTHORITY, FIELD_REVIEW, COVERAGE_REVIEW] {
        let review = offer()
            .interpret_with(|prompt, data| {
                if prompt == declined {
                    Ok("2".into())
                } else {
                    model(prompt, data)
                }
            })
            .unwrap();
        assert!(
            !review
                .records
                .contains_key(&format!("{}:payload_contract", subject(ENTITY)))
        );
        let scope = if declined == AUTHORITY {
            "authority"
        } else {
            "payload"
        };
        assert!(matches!(
            review.records[&format!("{}:{scope}_issue", subject(ENTITY))].finding,
            Finding::Unknown { .. }
        ));
    }
}

#[test]
fn a_payload_zero_requires_explicit_empty_review() {
    let proposal = r#"{"payload":"empty","fields":[]}"#;
    let review = offer()
        .interpret_with(|prompt, _| {
            Ok::<_, ()>(if prompt == PROPOSE { proposal } else { "1" }.into())
        })
        .unwrap();
    assert!(matches!(
        review.records[&format!("{}:cardinality", subject(ENTITY))].finding,
        Finding::ModelSupported {
            fact: Fact::Cardinality {
                minimum: 0,
                maximum: 0,
                ..
            }
        }
    ));
    let review = offer()
        .interpret_with(|prompt, _| {
            Ok::<_, ()>(
                if prompt == PROPOSE {
                    proposal
                } else if prompt == COVERAGE_REVIEW {
                    "2"
                } else {
                    "1"
                }
                .into(),
            )
        })
        .unwrap();
    assert!(
        !review
            .records
            .contains_key(&format!("{}:cardinality", subject(ENTITY)))
    );
}

#[test]
fn fabricated_evidence_and_mistyped_rules_are_withheld() {
    let fake = PROPOSAL.replace("\"equals\":0", "\"equals\":\"zero\"");
    let review = offer()
        .interpret_with(|prompt, _| Ok::<_, ()>(if prompt == PROPOSE { &fake } else { "1" }.into()))
        .unwrap();
    assert!(
        !review
            .records
            .contains_key(&format!("{}:rule:suppress", subject(ENTITY)))
    );
    let fake = PROPOSAL.replace("\"evidence\":[1]", "\"evidence\":[9]");
    let review = offer()
        .interpret_with(|prompt, _| Ok::<_, ()>(if prompt == PROPOSE { &fake } else { "1" }.into()))
        .unwrap();
    assert!(
        !review
            .records
            .contains_key(&format!("{}:payload_contract", subject(ENTITY)))
    );
}

fn ir_fixture(source: &str) -> SemanticIr {
    ir_fixture_at(source, 0)
}

#[test]
fn staged_prose_continuation_reaches_proposal_and_independent_field_review() {
    let source = include_str!("../qualification/fixtures/extraction-matrix-synthetic.md");
    let mut builder = Builder::default();
    let mut start = 0;
    for (n, paragraph) in source.split_inclusive("\n\n").enumerate() {
        let body = paragraph.trim_end_matches('\n');
        if !body.starts_with('#') {
            builder
                .node(
                    &format!("block:{n}"),
                    NodeData::Block {
                        block_kind: StructuralBlock::Prose,
                        span: start..start + body.len(),
                    },
                )
                .unwrap();
        }
        start += paragraph.len();
    }
    for (n, (name, witness)) in [
        ("Sample.X", "The reading is expressed in millikelvin."),
        ("sample.X", "Its only valid values are `low` and `high`."),
    ]
    .into_iter()
    .enumerate()
    {
        let start = source.find(&format!("The probe sends `{name}`")).unwrap();
        let end = start + source[start..].find('\n').unwrap() + 1;
        let name_start = start + source[start..end].find(name).unwrap();
        let name_evidence = builder
            .fragment(name_start..name_start + name.len(), source)
            .unwrap();
        let declaration_evidence = builder.fragment(start..end, source).unwrap();
        let owner = format!("entity:{n}");
        let declaration = format!("declaration:{n}");
        builder.node(&owner, NodeData::Entity).unwrap();
        builder
            .node(
                &declaration,
                NodeData::Declaration {
                    alternatives: vec![DeclarationAlternative {
                        category: "command".into(),
                        origin: DeclarationOrigin::ExtractedAssertion,
                        name: name.into(),
                        name_evidence,
                        declaration_evidence,
                        aliases: vec![],
                    }],
                    identity_conflict: false,
                    category_disagreement: false,
                },
            )
            .unwrap();
        builder.edge(&owner, &declaration, EdgeKind::EntityDeclaration);
        let start = source.find(witness).unwrap();
        let end = start + source[start..].find('\n').unwrap() + 1;
        let evidence = builder.fragment(start..end, source).unwrap();
        let staged = format!("staged:{n}");
        builder
            .node(
                &staged,
                NodeData::StagedAssertion {
                    statement: source[start..end].trim().into(),
                proposed_scope: crate::workflows::chunked_transform::assertion_staging::AssertionScope::Entity,
                    status: CandidateStatus::Unresolved,
                    applicability_issue: None,
                    retrieval: None,
                    applicability_review: None,
                },
            )
            .unwrap();
        builder.edge(
            &staged,
            &evidence,
            EdgeKind::Evidence {
                role: EvidenceRole::Occurrence,
                declaration: None,
            },
        );
    }
    let graph = builder.finish();
    let mut ir = ir_fixture(source);
    ir.message_index = Some(message_projection::project(&graph));
    ir.graph = graph;
    for (owner, expected, other) in [
        ("entity:0", "millikelvin", "low` and `high"),
        ("entity:1", "low` and `high", "millikelvin"),
    ] {
        let offer = Offer::new(&ir, owner, source).unwrap();
        let mut field_reviewed = false;
        let review = offer
            .interpret_with(|prompt, data| {
                if prompt == PROPOSE {
                    let context: serde_json::Value = serde_json::from_str(data).unwrap();
                    assert!(data.contains(expected), "{data}");
                    assert!(!data.contains(other), "{data}");
                    assert!(!data.contains("Example:"), "{data}");
                    let number = context["numbered_excerpts"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|row| row["text"].as_str().unwrap().contains(expected))
                        .unwrap()["n"]
                        .as_u64()
                        .unwrap();
                    let (kind, unit, values) = if owner == "entity:0" {
                        ("integer", Some("millikelvin"), vec![])
                    } else {
                        ("enumeration", None, vec!["low", "high"])
                    };
                    return Ok::<_, ()>(
                        serde_json::json!({"payload":"complete", "fields":[{
                            "id":"value", "at":0, "type":kind, "unit":unit,
                            "values":values, "optional":false, "evidence":[number]
                        }]})
                        .to_string(),
                    );
                }
                if prompt == FIELD_REVIEW {
                    field_reviewed = true;
                    assert!(data.contains(expected), "{data}");
                    assert!(!data.contains(other), "{data}");
                }
                Ok("1".into())
            })
            .unwrap();
        assert!(field_reviewed);
        let subject = offer.subject();
        assert!(
            review
                .records
                .contains_key(&format!("{subject}:payload_contract"))
        );
        let field = &review.records[&format!("{subject}:value")];
        assert!(
            field
                .evidence
                .iter()
                .any(|id| source[offer.excerpts[id].clone()].contains(expected))
        );
    }
}

fn ir_fixture_at(source: &str, start: usize) -> SemanticIr {
    let mut builder = Builder::default();
    builder.node(DOCUMENT, NodeData::DocumentScope).unwrap();
    let name_evidence = builder.fragment(start..start + 1, source).unwrap();
    let declaration_evidence = builder.fragment(start..source.len(), source).unwrap();
    builder.node("entity:0", NodeData::Entity).unwrap();
    builder
        .node(
            "declaration:0",
            NodeData::Declaration {
                alternatives: vec![DeclarationAlternative {
                    category: "message".into(),
                    origin: DeclarationOrigin::ExtractedAssertion,
                    name: "R".into(),
                    name_evidence,
                    declaration_evidence: declaration_evidence.clone(),
                    aliases: vec![],
                }],
                identity_conflict: false,
                category_disagreement: false,
            },
        )
        .unwrap();
    builder.edge("entity:0", "declaration:0", EdgeKind::EntityDeclaration);
    builder.edge(
        "declaration:0",
        &declaration_evidence,
        EdgeKind::Evidence {
            role: EvidenceRole::Declaration,
            declaration: Some(DeclarationId(0)),
        },
    );
    let graph = builder.finish();
    SemanticIr {
        position_reviews: None,
        schema_version: PROJECTED_MESSAGE_SCHEMA_VERSION,
        document: Document {
            name: "sample.md".into(),
            source_fingerprint: extraction_fingerprint(source, &[]),
            source_bytes: source.len(),
        },
        message_index: Some(message_projection::project(&graph)),
        graph,
        message_semantics: BTreeMap::new(),
    }
}

#[test]
fn response_proposal_can_slice_a_table_without_losing_source_indices() {
    const SOURCE: &str = "| Field | Data |\n| Request body | {irrelevant} |\n| Response body | {accept/deny} |\nThe response value is optional.";
    let split = SOURCE.find("The response").unwrap();
    let span = 0..split;
    let proof = evidence_id(&span);
    let prose = split..SOURCE.len();
    let prose_id = evidence_id(&prose);
    let response = Offer {
        source: SOURCE,
        direction: PayloadDirection::Response,
        excerpts: BTreeMap::from([(proof.clone(), span), (prose_id.clone(), prose)]),
        ..offer()
    };
    let view = response.response_context(&BTreeSet::from([proof, prose_id]));
    assert!(view.contains(r#""n":1"#));
    assert!(view.contains("| Response body | {accept/deny} |"));
    assert!(view.contains(r#""n":2"#));
    assert!(view.contains("The response value is optional."));
    assert!(!view.contains("irrelevant"));
}

#[test]
fn independently_reviewed_parameters_require_a_canonical_owner_and_complete_contract() {
    let scope = "R takes one interval in seconds. 0 suppresses repeats.";
    let source = format!("{scope}\nAn unrelated timer also has an interval.");
    let mut ir = ir_fixture(scope);
    ir.document.source_bytes = source.len();
    ir.document.source_fingerprint = extraction_fingerprint(&source, &[]);
    let mut records = Offer::new(&ir, ENTITY, &source)
        .unwrap()
        .interpret_with(model)
        .unwrap()
        .records;
    for record in records.values_mut() {
        if let Finding::ModelSupported { fact } = &record.finding {
            record.finding = Finding::Reviewed { fact: fact.clone() };
        }
    }
    let root = subject(ENTITY);
    let parameter = format!("{root}:interval");
    let contract = format!("{root}:payload_contract");
    let evidence = evidence_id(&(0..scope.len()));
    let review = serde_json::json!({
        "schema_version": 2,
        "source_fingerprint": ir.document.source_fingerprint,
        "evidence": {evidence: {"span": {"start": 0, "end": scope.len()}, "quote": scope}},
        "records": records
    });
    let review = MessageReview::from_source(&review.to_string(), &source).unwrap();
    assert!(review.prepare(std::slice::from_ref(&contract)).is_err());
    ir.message_semantics = review.into_graph_parts().0;
    ir.schema_version = FORMALIZED_MESSAGE_SCHEMA_VERSION;
    ir.validate_graph(&source, None).unwrap();
    let check = |ir: &SemanticIr, profile| {
        projected_message_task_with_policy(
            &serde_json::to_string(ir).unwrap(),
            &source,
            profile,
            &[ENTITY.into()],
            false,
            false,
        )
    };
    assert!(check(&ir, "payload").unwrap().contains("\"reviewed\""));
    assert!(check(&ir, "wire").is_err());

    let complete = ir.message_semantics.remove(&contract).unwrap();
    assert!(check(&ir, "payload").is_err());
    ir.message_semantics.insert(contract, complete);

    let unrelated = scope.len() + 1..source.len();
    let unrelated_id = evidence_id(&unrelated);
    ir.graph.nodes.push(Node {
        id: unrelated_id.clone(),
        data: NodeData::Evidence {
            span: unrelated.clone(),
            quote: source[unrelated].into(),
        },
    });
    let owned = ir.message_semantics.get_mut(&parameter).unwrap();
    owned.evidence = BTreeSet::from([unrelated_id]);
    assert!(ir.validate_graph(&source, None).is_err());
}

const CONDITIONAL_SOURCE: &str =
    "R mode is auto or manual. timeout=<int> is required in manual mode and forbidden otherwise.";

fn conditional_ir() -> SemanticIr {
    let mut ir = ir_fixture(CONDITIONAL_SOURCE);
    let proposal = r#"{"payload":"complete","fields":[
        {"id":"mode","at":0,"type":"enumeration","values":["auto","manual"],"optional":false,"evidence":[1]},
        {"id":"timeout","at":{"name":"timeout","separator":"="},"type":"integer",
         "optional":true,"condition":{"parameter":"mode","equals":"manual","otherwise":"forbidden"},"evidence":[1]}
    ]}"#;
    ir.message_semantics = Offer::new(&ir, ENTITY, CONDITIONAL_SOURCE)
        .unwrap()
        .interpret_with(|prompt, _| {
            Ok::<_, ()>(if prompt == PROPOSE { proposal } else { "1" }.into())
        })
        .unwrap()
        .records;
    ir.schema_version = FORMALIZED_MESSAGE_SCHEMA_VERSION;
    ir
}

#[test]
fn a_reviewed_conditional_key_depends_on_a_valid_selector_value() {
    let mut records = conditional_ir().message_semantics;
    for record in records.values_mut() {
        if let Finding::ModelSupported { fact } = &record.finding {
            record.finding = Finding::Reviewed { fact: fact.clone() };
        }
    }
    validate_records(&records, |_| true).unwrap();
    assert!(payload_parts(&records).is_some());

    let timeout = records
        .get_mut(&format!("{}:timeout", subject(ENTITY)))
        .unwrap();
    let Finding::Reviewed {
        fact:
            Fact::Parameter {
                presence:
                    Presence::Conditional {
                        when: Predicate::ParameterEquals { value, .. },
                        ..
                    },
                ..
            },
    } = &mut timeout.finding
    else {
        panic!("conditional binding was lost");
    };
    *value = Literal::Text("scheduled".into());
    assert!(validate_records(&records, |_| true).is_err());
    assert!(payload_parts(&records).is_none());
}

#[test]
fn response_fields_cannot_satisfy_an_outgoing_payload_task() {
    const TRANSACTION: &str = "R request DATA: {integer}. Successful response DATA: {accept/deny}. Response values are case-insensitive.";
    let mut ir = ir_fixture(TRANSACTION);
    let response_target = format!("{ENTITY}@response");
    let review = Offer::new(&ir, &response_target, TRANSACTION)
        .unwrap()
        .interpret_with(|prompt, _| {
            Ok::<_, ()>(match prompt {
                RESPONSE_PROPOSE => r#"{"payload":"complete","fields":[{"id":"decision","at":"whole","type":"enumeration","values":["accept","deny"],"optional":false,"evidence":[1]}]}"#,
                AUTHORITY | RESPONSE_FIELD_REVIEW | RESPONSE_COVERAGE_REVIEW | RESPONSE_CASE_REVIEW => "1",
                _ => panic!("unexpected response prompt {prompt}"),
            }.into())
        })
        .unwrap();
    ir.apply_formalization(&BTreeMap::from([(response_target, review)]), TRANSACTION)
        .unwrap();
    let json = serde_json::to_string(&ir).unwrap();
    let select = |scope, allow| {
        projected_message_task_with_policy(
            &json,
            TRANSACTION,
            scope,
            &[ENTITY.into()],
            false,
            allow,
        )
    };
    let response = select("response_payload", true).unwrap();
    assert!(response.contains("accept"));
    assert!(response.contains("deny"));
    assert!(response.contains(r#""case_sensitive": false"#));
    assert!(response.contains(r#""direction": "response""#));
    assert!(select("response_payload", false).is_err());
    assert!(select("payload", true).is_err());
    assert!(select("behavior", true).is_err());
}

#[test]
fn readiness_is_functional_through_the_serialized_ir() {
    let mut ir = ir_fixture(SOURCE);
    let review = Offer::new(&ir, ENTITY, SOURCE)
        .unwrap()
        .interpret_with(model)
        .unwrap();
    ir.apply_formalization(&BTreeMap::from([(ENTITY.to_owned(), review)]), SOURCE)
        .unwrap();
    let select = |ir: &SemanticIr, profile, assess, allow| {
        projected_message_task_with_policy(
            &serde_json::to_string(ir).unwrap(),
            SOURCE,
            profile,
            &[ENTITY.into()],
            assess,
            allow,
        )
    };
    assert!(select(&ir, "payload", false, false).is_err());
    assert!(select(&ir, "payload", false, true).is_ok());
    assert!(select(&ir, "behavior", false, true).is_ok());
    ir.message_semantics
        .remove(&format!("{}:payload_contract", subject(ENTITY)));
    assert!(select(&ir, "payload", false, true).is_err());
    let assessment = select(&ir, "payload", true, true).unwrap();
    assert!(assessment.contains("logical_integer"));
    ir.message_semantics
        .get_mut(&format!("{}:interval", subject(ENTITY)))
        .unwrap()
        .evidence = BTreeSet::from(["evidence:0:1".into()]);
    assert!(
        select(&ir, "behavior", false, true)
            .unwrap_err()
            .contains("Bad fact evidence")
    );
}

#[test]
fn a_count_is_not_a_literal_rule_witness() {
    let wrong = PROPOSAL.replace("\"equals\":0", "\"equals\":1");
    let review = offer()
        .interpret_with(|prompt, data| {
            if prompt == PROPOSE {
                Ok(wrong.clone())
            } else {
                model(prompt, data)
            }
        })
        .unwrap();
    assert!(
        !review
            .records
            .contains_key(&format!("{}:rule:suppress", subject(ENTITY)))
    );
}

#[test]
fn the_complete_payload_review_can_withhold_a_plausible_wrong_unit() {
    const SOURCE: &str = "R carries one required decimal specifying the start time in seconds of an excursion measured in degrees.";
    let ir = ir_fixture(SOURCE);
    let offer = Offer::new(&ir, ENTITY, SOURCE).unwrap();
    for unit in ["degrees", "seconds"] {
        let review = offer
            .interpret_with(|prompt, data| {
                Ok::<_, ()>(match prompt {
                    PROPOSE => {
                        serde_json::json!({"payload":"complete","fields":[{"id":"start_time",
                    "at":0,"type":"decimal","unit":unit,"optional":false,"evidence":[1]}]})
                        .to_string()
                    }
                    COVERAGE_REVIEW => {
                        assert!(data.contains("start time in seconds"));
                        assert!(data.contains(r#""id":"start_time""#));
                        assert!(data.contains(&format!(r#""unit":"{unit}""#)));
                        if unit == "seconds" {
                            "1".into()
                        } else {
                            "2".into()
                        }
                    }
                    RULE_PROPOSE | TIMING_PROPOSE => "null".into(),
                    _ => "1".into(),
                })
            })
            .unwrap();
        let contract = format!("{}:payload_contract", offer.subject());
        assert_eq!(review.records.contains_key(&contract), unit == "seconds");
        assert_eq!(
            review
                .records
                .contains_key(&format!("{}:payload_issue", offer.subject())),
            unit == "degrees"
        );
    }
}

#[test]
fn decimal_default_requires_the_explicit_value_and_preserves_a_fraction() {
    let zero = Scalar::Integer(0);
    assert!(decimal_default_witness(
        "The second field defaults to zero if absent.",
        &zero
    ));
    assert!(decimal_default_witness("The default is 0.", &zero));
    assert!(!decimal_default_witness("The default is 0.5.", &zero));
    assert!(!decimal_default_witness(
        "For example, the field is 0.",
        &zero
    ));
}

#[test]
fn packed_decimal_ids_preserve_the_written_position_and_ignore_prose() {
    assert_eq!(
        packed_decimal_ids("float upper anglefloat lower angle"),
        Some(vec!["upper_angle".into(), "lower_angle".into()])
    );
    assert_eq!(packed_decimal_ids("float upper angle"), None);
    assert_eq!(
        packed_decimal_ids("examples include float anglefloat angle"),
        None
    );
    assert_eq!(packed_decimal_ids("float anglefloat angle"), None);
}

#[test]
fn source_bound_decimal_positions_survive_model_aliases_and_a_bad_omission_default() {
    let source = concat!(
        "# Commands\n\n",
        "| Type | Description | Count | Fields |\n| --- | --- | --- | --- |\n",
        "| S | Lower angle defaults to zero if absent. | 2 | float upper anglefloat lower angle |\n",
    );
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let (_, row) = analysis
        .source_row_at(source.find("| S |").unwrap())
        .unwrap();
    let span = row.span.start..row.span.end;
    let proof = evidence_id(&span);
    let offer = Offer {
        source,
        excerpts: BTreeMap::from([(proof.clone(), span)]),
        declaration_proof: BTreeSet::from([proof.clone()]),
        occurrences: BTreeMap::from([(proof.clone(), BTreeSet::from([proof]))]),
        names: BTreeSet::from(["S".into()]),
        ..offer()
    };
    for correct_default in [false, true] {
        let review = offer.interpret_with(|prompt, _| Ok::<_, ()>(if prompt == PROPOSE {
            serde_json::json!({"payload":"complete","fields":[
                {"id":"high","at":0,"type":"decimal","unit":"degrees","optional":false,"evidence":[1]},
                {"id":"low","at":1,"type":"decimal","unit":"degrees","optional":correct_default,"default":correct_default.then_some(0),"evidence":[1]},
            ]}).to_string()
        } else {
            "1".into()
        })).unwrap();
        let subject = offer.subject();
        assert!(review.records.contains_key(&format!("{subject}:operative")));
        assert!(
            review
                .records
                .contains_key(&format!("{subject}:upper_angle"))
        );
        assert_eq!(
            review
                .records
                .contains_key(&format!("{subject}:lower_angle")),
            correct_default
        );
        assert_eq!(
            review
                .records
                .contains_key(&format!("{subject}:payload_contract")),
            correct_default
        );
    }
}

#[test]
fn explicit_numbered_numeric_fields_recover_a_mixed_tuple_in_source_order() {
    let fields = indexed_numeric_fields("float1 axis east, decimal2 axis north, and int interval");
    let fields = fields.unwrap();
    assert!(matches!(
        fields.as_slice(),
        [
            FieldValue::Decimal,
            FieldValue::Decimal,
            FieldValue::Integer
        ]
    ));
    for ambiguous in [
        "float1 axis east, decimal3 axis north, and int interval",
        "float1 axis east, int interval, decimal2 axis north",
        "float axis east, float axis north, and int interval",
        "Notes mention float1 or float2",
    ] {
        assert!(indexed_numeric_fields(ambiguous).is_none());
    }
}

#[test]
fn numeric_omission_defaults_require_an_original_omission_clause() {
    assert!(witnessed_numeric_default(
        "Default is zero when the value is absent.",
        0
    ));
    assert!(witnessed_numeric_default(
        r#"Default "MeasureV2" sample rate is zero (if the sample rate is not present)."#,
        0
    ));
    assert!(witnessed_numeric_default("Default: 4 if not supplied.", 4));
    assert!(!witnessed_numeric_default(
        "Value 0 toggles the controller.",
        0
    ));
    assert!(!witnessed_numeric_default("Default: 40 if absent.", 4));
}

#[test]
fn a_defaulted_final_position_is_proposed_from_an_exact_omission_clause() {
    let passage = "Select the fourth parameter. Default interval is zero if not supplied.";
    let qualification = explicit_final_omission(
        4,
        1,
        "float1 X, float2 Y, float3 Z, int interval in cycles",
        [(2, passage)].into_iter(),
    )
    .unwrap();
    assert_eq!(qualification.minimum, 3);
    assert_eq!(
        qualification.units,
        vec![None, None, None, Some("cycles".into())]
    );
    assert_eq!(qualification.defaults, vec![None, None, None, Some(0)]);
    assert!(
        explicit_final_omission(
            3,
            1,
            "float1 X, float2 Y, int cycles",
            [(2, passage)].into_iter()
        )
        .is_none()
    );
}

#[test]
fn an_integer_default_must_not_be_inferred_from_the_integer_part_of_a_fraction() {
    let source = "The third parameter is optional. Default interval is 0.5 if absent.";
    assert!(!witnessed_numeric_default(source, 0));
    assert!(
        explicit_final_omission(
            3,
            1,
            "float1 X, float2 Y, int interval in cycles",
            [(2, source)].into_iter(),
        )
        .is_none()
    );
}

#[test]
fn keyed_variant_retrieval_requires_exact_explicit_enum_literals() {
    let text = "method=, where request is one of {Read, read, Get-Info}; extra= example";
    assert_eq!(
        keyed_enumerations(text),
        vec![("method", BTreeSet::from(["Read", "read", "Get-Info"]))]
    );
    assert_eq!(
        keyed_enumerations(r#"method={'Read' | "read"}"#),
        vec![("method", BTreeSet::from(["Read", "read"]))]
    );
    for text in [
        "method=example",
        "method= one of {Foo,Foo}",
        "method= one of {Good, has spaces}",
    ] {
        assert!(keyed_enumerations(text).is_empty());
    }
}

#[test]
fn variant_only_fields_require_branch_and_exhaustiveness_reviews() {
    use crate::workflows::message_semantics::{VariantResolution, variant_resolution};
    let source = concat!(
        "Survey is the current message.\n",
        "Its selector is mode={'Read' | 'read'}.\n",
        "mode=Read is the complete payload for the single-sample reply request.\n",
        "mode=read is the complete payload for the cached-sample reply request.\n",
    );
    let mut offset = 0;
    let excerpts: BTreeMap<_, _> = source
        .split_inclusive('\n')
        .map(|line| {
            let span = offset..offset + line.len();
            offset += line.len();
            (evidence_id(&span), span)
        })
        .collect();
    let declaration = evidence_id(&(0..source.lines().next().unwrap().len() + 1));
    let selected = excerpts.keys().cloned().collect();
    let base = Offer {
        source,
        excerpts,
        declaration_proof: BTreeSet::from([declaration.clone()]),
        occurrences: BTreeMap::from([(declaration, selected)]),
        names: BTreeSet::from(["Survey".into()]),
        ..offer()
    };
    let mut proposed = Proposal::parse(r#"{"payload":"partial","fields":[]}"#);
    proposed.operative.insert(1);
    let prior = Review {
        position_reviews: Vec::new(),
        fingerprint: base.fingerprint(),
        records: base.finish(
            proposed,
            Decision {
                operative: true,
                ..Default::default()
            },
        ),
    };
    let offer = base.variant_offer(&prior).unwrap();
    let subject = base.subject();
    let alternatives_id = format!("{subject}:payload_alternatives");
    for (reject_branch, reject_coverage) in [(true, false), (false, true), (false, false)] {
        let mut issues = Vec::new();
        let completed = offer
            .interpret_with(&prior, &mut issues, |prompt, context| {
                let entailed = match prompt {
                    VARIANT_SELECTOR_REVIEW => true,
                    VARIANT_PAYLOAD_REVIEW => {
                        if context.contains(r#""selector_value":"Read""#) {
                            assert!(context.contains("single-sample"));
                            assert!(!context.contains("cached-sample"));
                            true
                        } else {
                            assert!(context.contains(r#""selector_value":"read""#));
                            assert!(context.contains("cached-sample"));
                            !reject_branch
                        }
                    }
                    VARIANT_COVERAGE_REVIEW => {
                        assert!(!reject_branch);
                        !reject_coverage
                    }
                    _ => panic!("unexpected variant review"),
                };
                Ok::<_, ()>(serde_json::json!({"entailed":entailed}).to_string())
            })
            .unwrap()
            .unwrap();
        assert!(base.bind(&completed).is_ok());
        let Some(Fact::PayloadAlternatives {
            variants, complete, ..
        }) = completed.records[&alternatives_id].finding.supported_fact()
        else {
            panic!("expected alternatives");
        };
        assert_eq!(
            variants
                .iter()
                .filter(|variant| variant.contract.is_some())
                .count(),
            if reject_branch { 1 } else { 2 }
        );
        assert_eq!(
            variant_resolution(variants, *complete, &completed.records),
            if reject_branch || reject_coverage {
                VariantResolution::Incomplete
            } else {
                VariantResolution::Disjoint
            }
        );
        for variant in variants {
            if let Some(contract) = &variant.contract {
                assert!(base.supports_variant_binding(contract, &completed.records[contract]));
                assert!(
                    prepare_records_with_policy(
                        &completed.records,
                        std::slice::from_ref(contract),
                        true
                    )
                    .is_ok()
                );
            }
        }
    }
}

#[test]
fn current_message_authority_is_required_before_proposing_an_empty_payload() {
    for (source, answer, operative) in [
        (
            "Probe is sent to check the connection and carries no parameters.",
            "1",
            true,
        ),
        (
            "Probe is assigned for a later revision. Parameter count: 0.",
            "2",
            false,
        ),
        ("Probe, 0.", "uncertain", false),
        (
            "<tr><td>D</td><td>Reserved</td><td></td><td></td></tr>",
            "2",
            false,
        ),
    ] {
        let span = 0..source.len();
        let proof = evidence_id(&span);
        let offer = Offer {
            source,
            excerpts: BTreeMap::from([(proof.clone(), span)]),
            declaration_proof: BTreeSet::from([proof.clone()]),
            occurrences: BTreeMap::from([(proof.clone(), BTreeSet::from([proof.clone()]))]),
            ..offer()
        };
        let mut asked_for_payload = false;
        let review = offer
            .interpret_with_authority(true, None, |prompt, context| {
                Ok::<_, ()>(match prompt {
                    DOCUMENT_AUTHORITY => {
                        assert!(context.contains(source));
                        assert!(prompt.contains("empty parameter list establishes no authority"));
                        answer.into()
                    }
                    PROPOSE => {
                        asked_for_payload = true;
                        r#"{"payload":"empty","fields":[]}"#.into()
                    }
                    COVERAGE_REVIEW => "1".into(),
                    _ => "2".into(),
                })
            })
            .unwrap();
        let subject = offer.subject();
        assert_eq!(asked_for_payload, operative);
        assert!(review.records[&subject].evidence.contains(&proof));
        assert_eq!(
            review.records.contains_key(&format!("{subject}:operative")),
            operative
        );
        assert_eq!(
            review
                .records
                .contains_key(&format!("{subject}:payload_contract")),
            operative
        );
    }
}

#[test]
fn an_exact_reviewed_catalogue_occurrence_can_challenge_negative_authority() {
    use super::super::message_identifier::{IdentifierAssessment, IdentifierIssue, SourceRole};

    for (source, origin, answer, expected) in [
        (
            "R is a current report with no parameters.",
            DeclarationOrigin::ReviewedOriginalCatalogue,
            "1",
            true,
        ),
        (
            "R is reserved for a future revision.",
            DeclarationOrigin::ReviewedOriginalCatalogue,
            "2",
            false,
        ),
        (
            "R is an unassigned selector.",
            DeclarationOrigin::ExtractedAssertion,
            "1",
            false,
        ),
    ] {
        let mut ir = ir_fixture(source);
        let declaration = ir
            .graph
            .nodes
            .iter_mut()
            .find_map(|node| match &mut node.data {
                NodeData::Declaration { alternatives, .. } => alternatives.first_mut(),
                _ => None,
            })
            .unwrap();
        declaration.origin = origin;
        let negative = IdentifierAssessment::Unresolved {
            issue: IdentifierIssue::SourceAuthority {
                role: SourceRole::Reserved,
                evidence: Some(declaration.declaration_evidence.clone()),
            },
        };
        ir.message_index
            .as_mut()
            .unwrap()
            .get_mut(ENTITY)
            .unwrap()
            .wire_discriminator = Some(negative.clone());
        let offer = Offer::new(&ir, ENTITY, source).unwrap();
        let mut adjudicated = false;
        let review = offer
            .interpret_with(|prompt, input| {
                Ok::<_, ()>(match prompt {
                    CONTRADICTED_AUTHORITY => {
                        adjudicated = true;
                        assert!(input.contains(source));
                        assert!(input.contains("previous negative authority finding"));
                        answer.into()
                    }
                    PROPOSE => r#"{"payload":"empty","fields":[]}"#.into(),
                    _ => "1".into(),
                })
            })
            .unwrap();
        assert_eq!(adjudicated, origin.is_reviewed_catalogue());
        assert_eq!(
            review
                .records
                .contains_key(&format!("{}:operative", offer.subject())),
            expected
        );
        assert_eq!(
            ir.message_index.as_ref().unwrap()[ENTITY].wire_discriminator,
            Some(negative)
        );
    }
}

#[test]
fn document_authority_receives_the_ancestor_of_a_nested_example() {
    let source = format!(
        "# Worked scenarios\n{}\n## Probe response\nR carries no parameters.",
        "Context. ".repeat(120)
    );
    let declaration = source.find("R carries").unwrap();
    let inner = source.find("## Probe").unwrap();
    let mut ir = ir_fixture_at(&source, declaration);
    for (offset, level, heading_line) in [(0, 1, 1), (inner, 2, 3)] {
        ir.graph.nodes.push(Node {
            id: format!("section:{offset}"),
            data: NodeData::Section {
                heading_line,
                level,
                span: offset..source.len(),
            },
        });
    }
    let offer = Offer::new(&ir, ENTITY, &source).unwrap();
    let review = offer
        .interpret_with_authority(true, None, |prompt, context| {
            assert_eq!(prompt, DOCUMENT_AUTHORITY);
            assert!(context.ends_with("# Worked scenarios\n## Probe response"));
            Ok::<_, ()>("2".into())
        })
        .unwrap();
    assert!(
        !review
            .records
            .contains_key(&format!("{}:operative", offer.subject()))
    );
    assert!(
        !review
            .records
            .contains_key(&format!("{}:payload_contract", offer.subject()))
    );
}

#[test]
fn authoritative_heading_context_survives_flattened_numbered_section_levels() {
    let source = format!(
        "# Front matter\n## 2 Service protocol\n## 2.8 Worked scenarios\n{}\n## 2.8.1 Probe response\nR carries no parameters.",
        "Context. ".repeat(120)
    );
    let declaration = source.find("R carries").unwrap();
    let protocol = source.find("## 2 Service").unwrap();
    let scenarios = source.find("## 2.8 Worked").unwrap();
    let probe = source.find("## 2.8.1 Probe").unwrap();
    let mut ir = ir_fixture_at(&source, declaration);
    for (heading_line, level, start, end) in [
        (1, 1, 0, source.len()),
        (2, 2, protocol, scenarios),
        (3, 2, scenarios, probe),
        (5, 2, probe, source.len()),
    ] {
        ir.graph.nodes.push(Node {
            id: format!("section:{start}"),
            data: NodeData::Section {
                heading_line,
                level,
                span: start..end,
            },
        });
    }
    let offer = Offer::new(&ir, ENTITY, &source).unwrap();
    let review = offer
        .interpret_with_authority(true, None, |prompt, context| {
            assert_eq!(prompt, DOCUMENT_AUTHORITY);
            assert!(context.ends_with(
                "## 2 Service protocol\n## 2.8 Worked scenarios\n## 2.8.1 Probe response"
            ));
            Ok::<_, ()>("2".into())
        })
        .unwrap();
    assert!(
        !review
            .records
            .contains_key(&format!("{}:operative", offer.subject()))
    );
}

#[test]
fn rejected_example_does_not_veto_an_independent_declaration_of_the_same_entity() {
    use super::super::message_identifier::{IdentifierAssessment, IdentifierIssue, SourceRole};
    const SOURCE: &str = "R is a probe request with no payload.\nR is used in this worked example.";
    let sample = SOURCE.find("\nR").unwrap() + 1;
    let mut ir = ir_fixture(SOURCE);
    let primary = evidence_id(&(0..sample - 1));
    let example = evidence_id(&(sample..SOURCE.len()));
    let example_name = evidence_id(&(sample..sample + 1));
    let alternative =
        |name_evidence: String, declaration_evidence: String| DeclarationAlternative {
            category: "message".into(),
            origin: DeclarationOrigin::ExtractedAssertion,
            name: "R".into(),
            name_evidence,
            declaration_evidence,
            aliases: vec![],
        };
    for node in &mut ir.graph.nodes {
        if let NodeData::Declaration { alternatives, .. } = &mut node.data {
            *alternatives = vec![
                alternative(evidence_id(&(0..1)), primary.clone()),
                alternative(example_name.clone(), example.clone()),
            ];
        }
    }
    for span in [0..sample - 1, sample..SOURCE.len(), sample..sample + 1] {
        ir.graph.nodes.push(Node {
            id: evidence_id(&span),
            data: NodeData::Evidence {
                quote: SOURCE[span.clone()].into(),
                span,
            },
        });
    }
    ir.graph.nodes.sort_by(|left, right| left.id.cmp(&right.id));
    ir.message_index = Some(message_projection::project(&ir.graph));
    ir.message_index
        .as_mut()
        .unwrap()
        .get_mut(ENTITY)
        .unwrap()
        .wire_discriminator = Some(IdentifierAssessment::Unresolved {
        issue: IdentifierIssue::SourceAuthority {
            role: SourceRole::Example,
            evidence: Some(example_name),
        },
    });
    let offer = Offer::new(&ir, ENTITY, SOURCE).unwrap();
    assert_eq!(offer.rejected_authority_anchors, BTreeSet::from([example]));
    let review = offer
        .interpret_with_authority(true, None, |prompt, context| {
            Ok::<_, ()>(match prompt {
                DOCUMENT_AUTHORITY => {
                    assert!(context.contains("R is a probe request with no payload."));
                    assert!(!context.contains("worked example"));
                    "1".into()
                }
                PROPOSE => r#"{"payload":"empty","fields":[]}"#.into(),
                COVERAGE_REVIEW => "1".into(),
                _ => "2".into(),
            })
        })
        .unwrap();
    assert_eq!(
        review.records[&format!("{}:operative", offer.subject())].evidence,
        BTreeSet::from([primary])
    );
}

#[test]
fn focused_field_schema_can_reuse_the_exact_requested_wire_binding() {
    let parsed = parse_named_field(
        r#"{"id":"enable","type":"enumeration","values":[1],"optional":true,"evidence":[1]}"#,
        "enabled",
    )
    .unwrap();
    assert!(
        matches!(parsed.at, FieldBinding::Key { name, separator } if name == "enabled" && separator == "=")
    );
    assert!(matches!(
        parsed.values.iter().next(),
        Some(Scalar::Integer(1))
    ));
    let explicit = parse_named_field(
        r#"{"id":"enable","at":{"name":"Enabled","separator":"="},"type":"integer","optional":true,"evidence":[1]}"#,
        "enabled",
    ).unwrap();
    assert!(matches!(explicit.at, FieldBinding::Key { name, .. } if name == "Enabled"));
    assert!(parse_named_field("{", "enabled").is_none());
}

#[test]
fn an_embedded_image_cannot_hide_a_nearby_omission_clause_from_formalization() {
    let source = format!(
        "R uses one field. Default rate is zero if not present. <img src=\"data:image/png;base64,{}\">",
        "B".repeat(32_000)
    );
    let ir = ir_fixture(&source);
    let offer = Offer::new(&ir, ENTITY, &source).unwrap();
    let context = offer.context(None);
    assert!(context.contains("Default rate is zero if not present."));
    assert!(context.contains("[embedded image omitted]"));
    assert!(context.len() < 500);
    assert_eq!(offer.ordered()[0].1, &(0..source.len()));
}

#[test]
fn a_unique_reviewed_definition_reopens_a_negative_finding_from_another_occurrence() {
    use super::super::message_identifier::{IdentifierAssessment, IdentifierIssue, SourceRole};

    let earlier = "R was reserved in an obsolete edition.";
    let current = "R is a current report with no parameters.";
    let source = format!("{earlier}\n\n{current}");
    let mut ir = ir_fixture_at(&source, earlier.len() + 2);
    let alternative = ir
        .graph
        .nodes
        .iter_mut()
        .find_map(|node| match &mut node.data {
            NodeData::Declaration { alternatives, .. } => alternatives.first_mut(),
            _ => None,
        })
        .unwrap();
    alternative.origin = DeclarationOrigin::ReviewedOriginalCatalogue;
    let negative_span = 0..earlier.len();
    let negative_id = evidence_id(&negative_span);
    ir.graph.nodes.push(Node {
        id: negative_id.clone(),
        data: NodeData::Evidence {
            span: negative_span,
            quote: earlier.into(),
        },
    });
    let assessment = IdentifierAssessment::Unresolved {
        issue: IdentifierIssue::SourceAuthority {
            role: SourceRole::Reserved,
            evidence: Some(negative_id),
        },
    };
    ir.message_index
        .as_mut()
        .unwrap()
        .get_mut(ENTITY)
        .unwrap()
        .wire_discriminator = Some(assessment.clone());
    let offer = Offer::new(&ir, ENTITY, &source).unwrap();
    let review = offer
        .interpret_with(|prompt, input| {
            Ok::<_, ()>(match prompt {
                CONTRADICTED_AUTHORITY => {
                    assert!(input.contains(current) && input.contains(earlier));
                    "1".into()
                }
                PROPOSE => r#"{"payload":"empty","fields":[]}"#.into(),
                _ => "1".into(),
            })
        })
        .unwrap();
    assert!(
        review
            .records
            .contains_key(&format!("{}:operative", offer.subject()))
    );
    assert_eq!(
        ir.message_index.as_ref().unwrap()[ENTITY].wire_discriminator,
        Some(assessment)
    );
}

#[test]
fn an_exact_fixed_value_yields_a_source_bound_repair_for_an_existing_key() {
    const LOCAL: &str =
        "R uses an optional key retain=1. If this key is used, the value is always ‘1’.";
    let span = 0..LOCAL.len();
    let proof = evidence_id(&span);
    let known = BTreeSet::from([proof.clone()]);
    let offer = Offer {
        source: LOCAL,
        excerpts: BTreeMap::from([(proof.clone(), span.clone())]),
        declaration_proof: known.clone(),
        named_cells: BTreeMap::from([("retain".into(), vec![span.clone()])]),
        fixed_values: BTreeMap::from([(
            "retain".into(),
            vec![message_catalogue::LiteralWitness {
                value: Literal::Integer(1),
                evidence: vec![span],
            }],
        )]),
        occurrences: BTreeMap::from([(proof, known.clone())]),
        ..offer()
    };
    let prior = offer.interpret_with(|prompt, _| {
        Ok::<_, ()>(match prompt {
            PROPOSE => r#"{"payload":"complete","fields":[{"id":"keep","at":{"name":"retain","separator":"="},"type":"integer","optional":true,"evidence":[1]}]}"#,
            RULE_PROPOSE | TIMING_PROPOSE => "null",
            _ => "1",
        }.into())
    }).unwrap();
    let (id, candidate) = offer.qualify_named_field(&prior, "retain", &known).unwrap();
    assert!(matches!(candidate.records[&id].finding.supported_fact(),
        Some(Fact::Parameter { value: ValueType::IntegerEnumeration { values }, presence: Presence::Optional {}, default: None, .. })
            if values == &BTreeSet::from([1])
    ));
    assert!(matches!(
        prior.records[&id].finding.supported_fact(),
        Some(Fact::Parameter {
            value: ValueType::LogicalInteger {},
            ..
        })
    ));
    assert_eq!(candidate.records[&id].evidence, known);
}

#[test]
fn focused_optional_constant_witnesses_keep_supplied_value_distinct_from_omission() {
    let source = "Optional arguments\nretain=1\nIf this key is used, the value is always ‘1’.";
    let header = 0.."Optional arguments".len();
    let start = source.find("retain=1").unwrap();
    let assignment = start..start + "retain=1".len();
    let fixed = source.find("If this key").unwrap()..source.len();
    let mut offer = Offer {
        source,
        excerpts: [header.clone(), assignment.clone(), fixed.clone()]
            .into_iter()
            .map(|span| (evidence_id(&span), span))
            .collect(),
        named_contexts: BTreeMap::from([(
            "retain".into(),
            message_catalogue::NamedContext {
                optional_headers: std::iter::once(header.clone()).collect(),
                ..Default::default()
            },
        )]),
        fixed_values: BTreeMap::from([(
            "retain".into(),
            vec![message_catalogue::LiteralWitness {
                value: Literal::Integer(1),
                evidence: vec![assignment.clone(), fixed.clone()],
            }],
        )]),
        ..offer()
    };
    let selection = offer.excerpts.keys().cloned().collect();
    let field = offer.optional_constant_field("retain", &selection).unwrap();
    assert!(field.optional && field.default.is_none());
    assert_eq!(
        field.values,
        BTreeSet::from([Scalar::from(&Literal::Integer(1))])
    );
    let (context, _) = offer
        .optional_constant_context("retain", &selection, "Scoped original")
        .unwrap();
    for witness in [header, assignment, fixed.clone()] {
        assert!(context.contains(&source[witness]));
    }
    let other = "other";
    assert!(
        offer
            .optional_constant_context(other, &selection, "")
            .is_none()
    );
    offer.named_defaults.insert(
        "retain".into(),
        vec![message_catalogue::LiteralWitness {
            value: Literal::Integer(2),
            evidence: vec![fixed],
        }],
    );
    assert!(
        offer
            .optional_constant_context("retain", &selection, "")
            .is_none()
    );
}

#[test]
fn archived_other_table_reply_does_not_veto_independent_review_of_an_admitted_row() {
    const ORIGINAL: &str = include_str!("fixtures/archived-authority/continued-row.md");
    let reply: serde_json::Value = serde_json::from_str(include_str!(
        "fixtures/archived-authority/table-role-reply.json"
    ))
    .unwrap();
    let role: serde_json::Value =
        serde_json::from_str(reply["choices"][0]["message"]["content"].as_str().unwrap()).unwrap();
    assert_eq!(role, serde_json::json!({"role":"other"}));
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(ORIGINAL);
    let layout = crate::workflows::chunked_transform::logical_rows::reconstruct(&analysis);
    let (_, row) = analysis
        .source_row_at(ORIGINAL.find("| q |").unwrap())
        .unwrap();
    let span = row.span.start..row.span.end;
    let proof = evidence_id(&span);
    let mut offer = Offer {
        source: ORIGINAL,
        excerpts: BTreeMap::from([(proof.clone(), span)]),
        declaration_proof: BTreeSet::from([proof.clone()]),
        occurrences: BTreeMap::from([(proof.clone(), BTreeSet::from([proof.clone()]))]),
        names: BTreeSet::from(["q".into()]),
        ..offer()
    };
    let rows = offer.authority_rows(&analysis, &layout);
    assert_eq!(rows.len(), 1);
    let denied = AuthorityRow::select(&rows, |_| {
        Ok::<_, ()>(role["identifier_column"].as_u64().map(|n| n as usize))
    })
    .unwrap();
    assert!(denied.is_empty());
    offer.catalogue_proof.insert(proof.clone());
    let rows = offer.authority_rows(&analysis, &layout);
    let selected = AuthorityRow::select::<()>(&rows, |_| {
        panic!("the catalogue cell was already independently reviewed")
    })
    .unwrap();
    let context: serde_json::Value = serde_json::from_str(&selected[&proof]).unwrap();
    let caption = &context["attached_caption"];
    assert_eq!(
        &ORIGINAL[caption["start"].as_u64().unwrap() as usize
            ..caption["end"].as_u64().unwrap() as usize],
        caption["text"].as_str().unwrap()
    );
    assert_eq!(context["selected_cell"], "q");
    assert!(context["sections"].to_string().contains("Reserved"));
    for accepted in [false, true] {
        let review = offer
            .interpret_with_authority(true, Some(&selected), |prompt, _| {
                Ok::<_, ()>(
                    if prompt == TABLE_ROW_AUTHORITY && accepted {
                        "1"
                    } else if prompt == TABLE_ROW_AUTHORITY {
                        "2"
                    } else {
                        "null"
                    }
                    .into(),
                )
            })
            .unwrap();
        assert_eq!(
            review
                .records
                .contains_key(&format!("{}:operative", offer.subject())),
            accepted
        );
    }
}

#[test]
fn isolated_position_and_named_slot_must_share_an_exact_owned_wire_cell() {
    // Keep the original receipt's document coordinates while using only its owned rows.
    let source = format!(
        "{}{}",
        " ".repeat(70764),
        include_str!("fixtures/rejected-named/duplicate-rows.html")
    );
    let prior: Review = serde_json::from_str(include_str!(
        "fixtures/rejected-named/duplicate-receipt.json"
    ))
    .unwrap();
    let mut offer = Offer {
        source: &source,
        entity: "entity:70784",
        ..offer()
    };
    offer.excerpts = prior
        .records
        .values()
        .flat_map(|record| &record.evidence)
        .map(|id| {
            let coords: Vec<_> = id
                .split(':')
                .skip(1)
                .map(|p| p.parse::<usize>().unwrap())
                .collect();
            (id.clone(), coords[0]..coords[1])
        })
        .collect();
    let scope: BTreeSet<_> = offer.excerpts.keys().cloned().collect();
    let subject = offer.subject();
    let anchor = prior.records[&format!("{subject}:operative")]
        .evidence
        .first()
        .unwrap()
        .clone();
    offer.declaration_proof = BTreeSet::from([anchor.clone()]);
    offer.occurrences = BTreeMap::from([(anchor, scope)]);
    let slot = 71500..71537;
    assert!(source[slot.clone()].starts_with("time="));
    offer.named_cells.insert("time".into(), vec![slot]);
    offer.named_contexts.insert(
        "time".into(),
        message_catalogue::NamedContext {
            optional_headers: std::iter::once(71377..71415).collect(),
            ..Default::default()
        },
    );
    let changes = offer.misplaced_named_positions(&prior);
    assert_eq!(changes.len(), 1);
    let (old_id, context, corrected) = &changes[0];
    assert!(context.contains("seconds since the GPS epoch"));
    assert!(prior.records.contains_key(old_id));
    assert!(!corrected.records.contains_key(old_id));
    assert!(matches!(
        corrected.records[&format!("{subject}:time")]
            .finding
            .supported_fact(),
        Some(Fact::Parameter {
            presence: Presence::Optional {},
            ..
        })
    ));
    assert!(message_payload_composition::compose(corrected, &subject).is_some());
    offer
        .named_cells
        .insert("time".into(), std::iter::once(72054..72070).collect());
    assert!(offer.misplaced_named_positions(&prior).is_empty());
}

#[test]
fn counted_columns_restore_a_required_numeric_prefix_without_completing_named_extensions() {
    let source = format!(
        "{}{}",
        " ".repeat(84137),
        include_str!("fixtures/rejected-named/device-row.html")
    );
    let prior: Review = serde_json::from_str(include_str!(
        "fixtures/rejected-named/partial-positions.json"
    ))
    .unwrap();
    let mut offer = Offer {
        entity: "entity:84157",
        source: &source,
        ..offer()
    };
    let span = |text: &str| {
        let at = source.find(text).unwrap();
        at..at + text.len()
    };
    let types = span("float Tx frequency, MHz and float Tx bandwidth, MHz(Optional)");
    let count = span("2(minimum)");
    let anchor_span = 84137..84568;
    let anchor = evidence_id(&anchor_span);
    offer.excerpts = BTreeMap::from([
        (anchor.clone(), anchor_span),
        (evidence_id(&count), count.clone()),
        (evidence_id(&types), types.clone()),
    ]);
    offer.declaration_proof = BTreeSet::from([anchor.clone()]);
    offer.occurrences = BTreeMap::from([(anchor, offer.excerpts.keys().cloned().collect())]);
    offer
        .named_cells
        .insert("txDevice".into(), vec![span("txDevice=")]);
    let read = |field_text| {
        CountedPrefix::read("Count", &source[count.clone()], &count, field_text, &types)
    };
    let prefix = read(&source[types.clone()]).unwrap();
    assert!(!prefix.exact);
    let (candidate, context) = offer.counted_position_candidate(&prior, &prefix).unwrap();
    assert!(context.contains("Transmit frequency"));
    let subject = offer.subject();
    for (index, id) in ["tx_frequency_mhz", "tx_bandwidth"].into_iter().enumerate() {
        let field = &candidate.records[&format!("{subject}:{id}")];
        assert!(field.evidence.contains(&evidence_id(&count)));
        assert!(field.evidence.contains(&evidence_id(&types)));
        assert!(
            matches!(field.finding.supported_fact(),Some(Fact::Parameter {binding:Binding::Position{index:pos},presence:Presence::Required{},unit:Some(unit),..}) if *pos==index && unit=="MHz")
        );
    }
    assert!(
        candidate
            .records
            .contains_key(&format!("{subject}:payload_issue"))
    );
    assert!(
        !candidate
            .records
            .contains_key(&format!("{subject}:payload_contract"))
    );
    assert!(read("float signal, MHz or float bandwidth, MHz").is_none());
    assert!(read("float signal, MHz").is_none());
    assert!(read("float signal, MHz and float signal, MHz").is_none());
}

#[test]
fn rebuilt_checkpoint_withholds_only_dependents_of_the_withdrawn_operative_definition() {
    let local: Review = serde_json::from_str(include_str!(
        "fixtures/disputed-selector/withdrawn-row.json"
    ))
    .unwrap();
    let wire: Review = serde_json::from_str(include_str!(
        "fixtures/disputed-selector/dependent-wire.json"
    ))
    .unwrap();
    let missing = local.withheld_prerequisites();
    assert_eq!(
        missing,
        BTreeSet::from(["message_semantic:entity:69913:operative".to_owned()])
    );
    assert!(
        wire.records
            .values()
            .all(|r| !r.requires.is_disjoint(&missing))
    );
    let mut unrelated = local;
    unrelated
        .records
        .remove("message_semantic:entity:69913:authority_issue");
    assert!(unrelated.withheld_prerequisites().is_empty());
}

#[test]
fn the_text_key_is_not_a_one_value_enumeration() {
    let source = include_str!("fixtures/rejected-named/text-rows.html");
    let response: serde_json::Value = serde_json::from_str(include_str!(
        "fixtures/rejected-named/text-domain-reply.json"
    ))
    .unwrap();
    let properties: serde_json::Value = serde_json::from_str(
        response["choices"][0]["message"]["content"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(properties["values"], serde_json::json!(["name"]));
    let span = |text: &str| {
        let at = source.find(text).unwrap();
        at..at + text.len()
    };
    let binding = span("name=");
    let desc = span("Name (name)String defining the name of the GEO satellite.");
    let header = span("(Optional key value pairs)");
    let mut offer = Offer { source, ..offer() };
    offer.excerpts = [binding.clone(), desc.clone(), header.clone()]
        .into_iter()
        .map(|s| (evidence_id(&s), s))
        .collect();
    offer.named_contexts.insert(
        "name".into(),
        message_catalogue::NamedContext {
            cells: vec![desc, binding.clone()],
            optional_headers: vec![header],
            required_header: false,
            ..Default::default()
        },
    );
    offer.named_cells.insert("name".into(), vec![binding]);
    let selected = offer.excerpts.keys().cloned().collect();
    let field = offer.source_text_field("name", &selected).unwrap();
    assert!(matches!(field.value, FieldValue::Text) && field.values.is_empty() && field.optional);
    assert_eq!(field.evidence.len(), 3);
    offer
        .named_contexts
        .get_mut("name")
        .unwrap()
        .optional_headers
        .clear();
    assert!(offer.source_text_field("name", &selected).is_none());
}

#[test]
fn a_wide_sender_draft_can_retain_only_separately_reviewed_counted_positions() {
    let source = "Sampler emits readings.\n3 (minimum)\nint count; decimal length in metres; decimal delay in seconds.\nDelay may be omitted when paused.\nDelay may be omitted when paused.\nIn its third position the sender always supplies a decimal delay in seconds.\n";
    let parts: Vec<_> = source
        .split_inclusive('\n')
        .scan(0usize, |start, text| {
            let span = *start..*start + text.trim_end().len();
            *start += text.len();
            Some(span)
        })
        .collect();
    let evidence: Vec<_> = parts.iter().map(evidence_id).collect();
    let all: BTreeSet<_> = evidence[..4]
        .iter()
        .chain([&evidence[5]])
        .cloned()
        .collect();
    let offer = Offer {
        source,
        names: BTreeSet::from(["Sampler".into()]),
        excerpts: evidence
            .iter()
            .cloned()
            .zip(parts.iter().cloned())
            .collect(),
        counted_positions: Some((3, parts[1].clone(), parts[2].clone())),
        declaration_proof: BTreeSet::from([evidence[0].clone()]),
        occurrences: BTreeMap::from([(evidence[0].clone(), BTreeSet::from([evidence[0].clone()]))]),
        focused_occurrences: BTreeMap::from([(evidence[0].clone(), all)]),
        ..offer()
    };
    assert!(offer.counted_positions.is_some());
    let number = offer
        .ordered()
        .iter()
        .position(|(id, _)| *id == evidence[2])
        .unwrap()
        + 1;
    let payload: Vec<_> = (0..10).map(|i| serde_json::json!({
        "id":format!("field_{i}"), "at":i, "type":"decimal", "unit": if i==1 {"metres"} else {"seconds"},
        "optional":false, "evidence":[number]
    })).collect();
    let rows = BTreeMap::from([(evidence[0].clone(), source.to_owned())]);
    let mut assessed = 0;
    let review = offer
        .interpret_with_authority(true, Some(&rows), |prompt, context| {
            Ok::<_, ()>(match prompt {
                TABLE_ROW_AUTHORITY => "1".into(),
                PROPOSE => serde_json::json!({"payload":"complete","fields":payload}).to_string(),
                _ => {
                    assert!(context.contains("Delay may be omitted when paused."));
                    assessed += 1;
                    if context.contains("\"unit\":\"metres\"") {
                        r#"{"entailed":true}"#.into()
                    } else if context.contains("\"position\":2") {
                        r#"{"entailed":false}"#.into()
                    } else {
                        "incomplete response".into()
                    }
                }
            })
        })
        .unwrap();
    let positions: Vec<_> = review
        .records
        .values()
        .filter_map(|record| match record.finding.supported_fact()? {
            Fact::Parameter {
                binding: Binding::Position { index },
                unit,
                ..
            } => Some((*index, unit.as_deref())),
            _ => None,
        })
        .collect();
    assert_eq!(assessed, 3);
    assert_eq!(positions, [(1, Some("metres"))]);
    assert_eq!(review.position_reviews.len(), 2);
    offer
        .validate_position_reviews(&review.position_reviews, &review.records)
        .unwrap();
    let subject = offer.subject();
    let accepted = review
        .records
        .iter()
        .find(|(_, r)| {
            matches!(
                r.finding.supported_fact(),
                Some(Fact::Parameter {
                    binding: Binding::Position { index: 1 },
                    ..
                })
            )
        })
        .unwrap();
    let mut changed = review.records.clone();
    changed.remove(accepted.0);
    assert!(
        offer
            .validate_position_reviews(&review.position_reviews, &changed)
            .is_err()
    );
    let mut rejected = accepted.1.clone();
    let Finding::ModelSupported {
        fact: Fact::Parameter { binding, unit, .. },
    } = &mut rejected.finding
    else {
        panic!("expected a model-supported field")
    };
    *binding = Binding::Position { index: 2 };
    *unit = Some("seconds".into());
    let mut copied = review.records.clone();
    // Another dependency on an accepted field does not change the proposal
    // that was rejected on these same original occurrences.
    rejected.requires.insert(accepted.0.clone());
    copied.insert(format!("{subject}:another_label"), rejected);
    assert!(
        offer
            .validate_position_reviews(&review.position_reviews, &copied)
            .unwrap_err()
            .contains("Rejected positional proposal")
    );
    let mut later = review.clone();
    later.position_reviews.clear();
    later.retain_position_reviews(&review);
    assert_eq!(later.position_reviews.len(), 2);
    later.records = copied;
    later.retain_position_reviews(&review);
    assert_eq!(later.position_reviews.len(), 1);
    offer
        .validate_position_reviews(&later.position_reviews, &later.records)
        .unwrap();
    // Appending background already offered in the review does not give a
    // revised proposal an affirmative decision. The consequence alone also
    // lacks the concrete unit required by ordinary positional grounding.
    let other = later
        .records
        .get_mut(&format!("{subject}:another_label"))
        .unwrap();
    let original_proof = other.evidence.clone();
    other.evidence.insert(evidence[3].clone());
    assert!(
        offer
            .validate_position_reviews(&review.position_reviews, &later.records)
            .is_err()
    );
    let other = later
        .records
        .get_mut(&format!("{subject}:another_label"))
        .unwrap();
    other.evidence = [evidence[3].clone()].into();
    assert!(
        offer
            .validate_position_reviews(&review.position_reviews, &later.records)
            .is_err()
    );
    // A distinct source occurrence can independently state the same type,
    // binding, unit and presence, even inside the offered context.
    let other = later
        .records
        .get_mut(&format!("{subject}:another_label"))
        .unwrap();
    other.evidence = [evidence[5].clone()].into();
    assert!(other.evidence.is_disjoint(&original_proof));
    offer
        .validate_position_reviews(&review.position_reviews, &later.records)
        .unwrap();
    // Keep the original witnesses as well when the amended proposal actually
    // receives its own affirmative assessment. Other positions keep their
    // independent dispositions.
    let another = offer
        .ordered()
        .iter()
        .position(|(id, _)| *id == evidence[5])
        .unwrap()
        + 1;
    let mut extended = payload.clone();
    extended[2]["evidence"] = serde_json::json!([number, another]);
    let updated = offer
        .interpret_with_authority(true, Some(&rows), |prompt, context| {
            Ok::<_, ()>(match prompt {
                TABLE_ROW_AUTHORITY => "1".into(),
                PROPOSE => serde_json::json!({"payload":"complete","fields":extended}).to_string(),
                _ if context.contains("\"position\":0") => "incomplete response".into(),
                _ => r#"{"entailed":true}"#.into(),
            })
        })
        .unwrap();
    offer
        .validate_position_reviews(&updated.position_reviews, &updated.records)
        .unwrap();
    let independent = &later.records[&format!("{subject}:another_label")];
    let renewed = updated
        .records
        .values()
        .find(|r| r.finding == independent.finding)
        .unwrap();
    assert!(renewed.evidence.contains(&evidence[2]));
    assert!(renewed.evidence.contains(&evidence[5]));
    assert_eq!(updated.records.get(accepted.0), Some(accepted.1));
    later
        .records
        .get_mut(&format!("{subject}:operative"))
        .unwrap()
        .evidence
        .clear();
    later.retain_position_reviews(&review);
    assert!(later.position_reviews.is_empty());
    let original = serde_json::to_value(&review.position_reviews).unwrap();
    assert_eq!(source[parts[3].clone()], source[parts[4].clone()]);
    let mut relocated = original.clone();
    let reference = relocated[0]["numbered_evidence"]
        .as_object_mut()
        .unwrap()
        .values_mut()
        .find(|value| value.as_str() == Some(&evidence[3]))
        .unwrap();
    *reference = serde_json::json!(evidence[4]);
    let relocated: Vec<_> = serde_json::from_value(relocated).unwrap();
    assert!(
        offer
            .validate_position_reviews(&relocated, &review.records)
            .is_err()
    );
    for (pointer, replacement) in [
        ("/0/numbered_evidence/1", serde_json::json!("evidence:0:1")),
        ("/0/position", serde_json::json!(0)),
        ("/0/inference_profile", serde_json::json!("another model")),
        ("/0/reply", serde_json::json!(r#"{"entailed":false}"#)),
        ("/0/proposal/optional", serde_json::json!(true)),
    ] {
        let mut modified = original.clone();
        *modified.pointer_mut(pointer).unwrap() = replacement;
        let modified: Vec<_> = serde_json::from_value(modified).unwrap();
        assert!(
            offer
                .validate_position_reviews(&modified, &review.records)
                .is_err(),
            "{pointer}"
        );
    }
    assert!(
        !review
            .records
            .contains_key(&format!("{}:payload_contract", offer.subject()))
    );
}

#[test]
fn an_oversized_live_payload_does_not_revoke_independent_row_authority() {
    let source = include_str!("fixtures/archived-authority/platform-location-row.html");
    let payload = include_str!("fixtures/archived-authority/platform-payload.reply");
    let verdict = include_str!("fixtures/archived-authority/platform-authority.reply");
    let span = 0..source.len();
    let proof = evidence_id(&span);
    let offer = Offer {
        source,
        names: BTreeSet::from(["w".into()]),
        excerpts: BTreeMap::from([(proof.clone(), span)]),
        declaration_proof: BTreeSet::from([proof.clone()]),
        occurrences: BTreeMap::from([(proof.clone(), BTreeSet::from([proof.clone()]))]),
        ..offer()
    };
    let rows = BTreeMap::from([(proof.clone(), source.to_owned())]);
    for accepted in [true, false] {
        let review = offer
            .interpret_with_authority(true, Some(&rows), |prompt, context| {
                let answer = match prompt {
                    TABLE_ROW_AUTHORITY => {
                        assert_eq!(context, source);
                        if accepted { verdict } else { "2" }
                    }
                    PROPOSE if accepted => payload,
                    _ => panic!("unexpected request: {prompt}"),
                };
                Ok::<_, ()>(answer.to_owned())
            })
            .unwrap();
        let root = offer.subject();
        assert_eq!(
            review.records.contains_key(&format!("{root}:operative")),
            accepted
        );
        assert!(
            !review
                .records
                .contains_key(&format!("{root}:payload_contract"))
        );
        assert!(
            !review
                .records
                .values()
                .any(|r| matches!(r.finding.supported_fact(), Some(Fact::Parameter { .. })))
        );
        if accepted {
            assert_eq!(
                review.records[&format!("{root}:operative")].evidence,
                BTreeSet::from([proof.clone()])
            );
            assert!(
                matches!(&review.records[&format!("{root}:payload_issue")].finding, Finding::Unknown { issue } if issue.contains("10") && issue.contains("8"))
            );
        }
    }
}

#[test]
fn the_live_worked_example_receipt_keeps_its_original_subject_without_operative_facts() {
    let review: Review = serde_json::from_str(include_str!(
        "fixtures/archived-authority/scenario-receipt.json"
    ))
    .unwrap();
    let subject = "message_semantic:entity:146069";
    let records = review.without_example_authority(subject).unwrap();
    assert_eq!(review.records[subject], records[subject]);
    assert_eq!(records.len(), 2);
    assert!(
        matches!(&records[&format!("{subject}:authority_issue")].finding, Finding::Unknown { issue } if issue.contains("illustrative"))
    );
    assert!(review.records.contains_key(&format!("{subject}:operative")));
    assert!(
        review
            .without_example_authority("different subject")
            .is_none()
    );
}

#[test]
fn duplicate_properties_do_not_overwrite_a_domain_or_ground_an_exhaustive_proposal() {
    let valid = r#"{"id":"other","at":1,"type":"integer","optional":false,"evidence":[1]}"#;
    for invalid in [
        r#"{"id":"x","at":0,"type":"integer","type":"decimal","optional":false,"evidence":[1]}"#,
        r#"{"id":"x","at":{"name":"x","name":"y","separator":"="},"type":"integer","optional":false,"evidence":[1]}"#,
    ] {
        assert!(parse_named_field(invalid, "x").is_none());
        let reply = format!(r#"{{"payload":"complete","fields":[{valid},{invalid}]}}"#);
        let proposal = Proposal::parse(&reply);
        assert!(!proposal.fields_well_formed);
        assert_eq!(proposal.fields.len(), 1);
        assert_eq!(proposal.fields[0].id, "other");
    }
}

#[test]
fn a_field_locator_repair_cannot_replace_the_value_or_guess_an_original_excerpt() {
    let proposal = r#"{"id":"amount","at":0,"type":"integer","optional":false,"evidence":[89]}"#;
    let mut field = parse_stage_response::<Field>(proposal).unwrap();
    for invalid in [
        r#"{"evidence":[]}"#,
        r#"{"evidence":[1,89]}"#,
        r#"{"evidence":[1],"type":"text"}"#,
        r#"{"evidence":[89],"evidence":[1]}"#,
        "null",
    ] {
        assert!(!field.replace_citations(invalid, |n| n == 1));
        assert_eq!(field.evidence, [89].into());
    }
    assert!(field.replace_citations(r#"{"evidence":[1]}"#, |n| n == 1));
    assert_eq!(field.evidence, [1].into());
    assert!(matches!(field.value, FieldValue::Integer));
}

#[test]
fn a_newly_bound_scalar_reopens_only_its_source_witnessed_behavior() {
    let source = offer();
    let mut payload: serde_json::Value = serde_json::from_str(PROPOSAL).unwrap();
    let rule = payload.as_object_mut().unwrap().remove("rule").unwrap();
    let prior = source
        .interpret_with(|prompt, _| {
            Ok::<_, ()>(match prompt {
                PROPOSE => payload.to_string(),
                RULE_PROPOSE | TIMING_PROPOSE => "null".to_owned(),
                _ => "1".to_owned(),
            })
        })
        .unwrap();
    assert!(source.scalar_condition(&prior).is_some());
    let (operand, context) = source
        .scalar_behavior_context(&prior)
        .expect("existing field with a conditional source clause");
    let run = |proposal: &serde_json::Value, decision: bool| {
        source
            .scalar_behavior_with(&prior, &operand, &context, |prompt, _, _, review| {
                Ok::<_, ()>(if review {
                    assert_eq!(prompt, RULE_REVIEW);
                    serde_json::json!({"entailed":decision}).to_string()
                } else {
                    assert_eq!(prompt, RULE_PROPOSE);
                    proposal.to_string()
                })
            })
            .unwrap()
    };
    let recovered = run(&rule, true).unwrap();
    assert!(source.scalar_behavior_context(&recovered).is_none());
    let root = source.subject();
    assert!(
        recovered.records[&format!("{root}:rule:suppress")]
            .requires
            .contains(&format!("{root}:interval"))
    );
    for (id, field) in &prior.records {
        if id != &format!("{root}:behavior_issue") {
            assert_eq!(recovered.records.get(id), Some(field));
        }
    }
    assert_eq!(
        run(&rule, false).unwrap_err(),
        "independent_behavior_review_rejected"
    );
    for (property, wrong) in [
        ("parameter", serde_json::json!("unbound")),
        ("witness", serde_json::json!("0 means keep reporting")),
        ("evidence", serde_json::json!([999])),
    ] {
        let mut disputed = rule.clone();
        disputed[property] = wrong;
        assert_eq!(
            run(&disputed, true).unwrap_err(),
            "scalar_behavior_condition_or_binding_unwitnessed"
        );
    }
}

#[test]
fn saved_model_conditional_fields_require_a_key_and_bound_selector() {
    let partial = || {
        let mut ir = conditional_ir();
        ir.message_semantics
            .remove(&format!("{}:payload_contract", subject(ENTITY)));
        ir
    };
    partial().validate_graph(CONDITIONAL_SOURCE, None).unwrap();
    let id = format!("{}:timeout", subject(ENTITY));
    let selector = Predicate::ParameterEquals {
        parameter: format!("{}:mode", subject(ENTITY)),
        value: Literal::Text("manual".into()),
    };
    let flag = Predicate::RuntimeFlag {
        input: "manual_mode".into(),
        enabled: true,
        source_condition: Some("in manual mode".into()),
    };
    let context = Predicate::Equals {
        context: "manual_mode".into(),
        value: Literal::Text("manual".into()),
    };
    let keyed = Binding::Key {
        name: "timeout".into(),
        separator: "=".into(),
    };
    for (binding, condition) in [
        (Binding::Position { index: 1 }, selector.clone()),
        (keyed.clone(), flag.clone()),
        (
            keyed.clone(),
            Predicate::All {
                terms: vec![selector, flag],
            },
        ),
        (keyed, context),
    ] {
        let mut candidate = partial();
        let record = candidate.message_semantics.get_mut(&id).unwrap();
        let Finding::ModelSupported {
            fact:
                Fact::Parameter {
                    binding: target,
                    presence: Presence::Conditional { when, .. },
                    ..
                },
        } = &mut record.finding
        else {
            panic!("missing conditional field")
        };
        *target = binding;
        *when = condition;
        assert_eq!(
            candidate
                .validate_graph(CONDITIONAL_SOURCE, None)
                .unwrap_err(),
            format!("Bad fact evidence for {id}")
        );
    }
}
