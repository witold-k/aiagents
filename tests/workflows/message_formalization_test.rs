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
        excerpts: BTreeMap::from([(proof.clone(), span)]),
        declaration_proof: BTreeSet::from([proof.clone()]),
        occurrences: BTreeMap::from([(proof.clone(), BTreeSet::from([proof]))]),
        prior_authority_conflict: false,
        source: SOURCE,
    }
}

fn model(prompt: &str, _: &str) -> Result<String, ()> {
    Ok(if prompt == PROPOSE { PROPOSAL } else { "1" }.into())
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

fn ir_fixture() -> SemanticIr {
    let mut builder = Builder::default();
    builder.node(DOCUMENT, NodeData::DocumentScope).unwrap();
    let name_evidence = builder.fragment(0..1, SOURCE).unwrap();
    let declaration_evidence = builder.fragment(0..SOURCE.len(), SOURCE).unwrap();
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
        schema_version: PROJECTED_MESSAGE_SCHEMA_VERSION,
        document: Document {
            name: "sample.md".into(),
            source_fingerprint: extraction_fingerprint(SOURCE, &[]),
            source_bytes: SOURCE.len(),
        },
        message_index: Some(message_projection::project(&graph)),
        graph,
        message_semantics: BTreeMap::new(),
    }
}

#[test]
fn readiness_is_functional_through_the_serialized_ir() {
    let mut ir = ir_fixture();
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
