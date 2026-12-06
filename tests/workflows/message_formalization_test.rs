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
    let behavior = format!("{}:suppress", subject(ENTITY));
    assert!(prepare_records_with_policy(&review.records, &[payload.clone()], false).is_err());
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
            .contains_key(&format!("{}:suppress", subject(ENTITY)))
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
