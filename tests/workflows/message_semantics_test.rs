// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;
use serde_json::{Value, json};

const SOURCE: &str = "F accepts an optional time tag. If absent, execute immediately.";
const PARAMETER: &str = "message_semantic:F.time";
const RULE: &str = "message_semantic:F.execution";
const MESSAGE: &str = "message_semantic:F";

fn fixture() -> Value {
    let proof = format!("evidence:0:{}", SOURCE.len());
    let mut value = json!({
        "schema_version": 1,
        "source_fingerprint": extraction_fingerprint(SOURCE, &[]),
        "evidence": {
            (&proof): {"span": {"start": 0, "end": SOURCE.len()}, "quote": SOURCE}
        },
        "records": {
            (MESSAGE): {"evidence": [&proof], "finding": {"status":"reviewed", "fact": {
                "kind":"message", "identifier":{"kind":"text","value":"F"},
                "sender":"modem", "receiver":"antenna"
            }}},
            (PARAMETER): {"evidence": [&proof], "requires": [MESSAGE], "finding": {
                "status":"reviewed", "fact": {
                    "kind":"parameter","message":MESSAGE,
                    "binding":{"kind":"key","name":"time","separator":"="},
                    "presence":{"kind":"optional"},"unit":"GPS seconds",
                    "value":{"kind":"decimal","allow_exponent":false,"allow_plus":false}
                }
            }},
            (RULE): {"evidence": [&proof], "requires": [PARAMETER], "finding": {
                "status":"reviewed", "fact": {
                    "kind":"requirement","modality":"must","effect":{"kind":"execute_immediately"},
                    "applicability":{"kind":"when","predicate":{"op":"absent","parameter":PARAMETER}}
                }
            }}
        }
    });
    value["records"]["message_semantic:other"] = json!({
        "evidence": [], "finding": {"status":"unknown", "issue":"Other message unresolved"}
    });
    value
}

#[test]
fn task_closure_retains_dependencies_and_evidence_ids_deterministically() {
    let review = MessageReview::from_source(&fixture().to_string(), SOURCE).unwrap();
    let roots = [RULE.to_owned(), MESSAGE.to_owned()];
    let result = review.prepare(&roots).unwrap();
    let reordered = [MESSAGE.to_owned(), RULE.to_owned()];
    assert_eq!(review.prepare(&reordered).unwrap(), result);
    let parsed: Value = serde_json::from_str(&result).unwrap();
    assert_eq!(parsed.as_object().unwrap().len(), 3);
    assert_eq!(
        parsed[RULE]["finding"]["fact"]["applicability"]["kind"],
        "when"
    );
    assert_eq!(
        parsed[PARAMETER]["evidence"][0],
        format!("evidence:0:{}", SOURCE.len())
    );
    assert!(!result.contains(SOURCE));
}

#[test]
fn rejects_missing_applicability_and_stale_or_fabricated_evidence() {
    let mut data = fixture();
    assert!(MessageReview::from_source(&data.to_string(), "a different source").is_err());
    let clean = data.clone();
    data["evidence"][format!("evidence:0:{}", SOURCE.len())]["quote"] = json!("wrong");
    assert!(MessageReview::from_source(&data.to_string(), SOURCE).is_err());
    data = clean;
    data["records"][RULE]["finding"]["fact"]
        .as_object_mut()
        .unwrap()
        .remove("applicability");
    assert!(MessageReview::from_source(&data.to_string(), SOURCE).is_err());
}

#[test]
fn unresolved_dependency_blocks_task_and_missing_or_cyclic_links_are_errors() {
    let mut data = fixture();
    data["records"][PARAMETER]["finding"] =
        json!({"status":"unknown","issue":"Parameter unresolved"});
    let model = MessageReview::from_source(&data.to_string(), SOURCE).unwrap();
    assert!(
        model
            .prepare(&[RULE.into()])
            .unwrap_err()
            .contains("Parameter unresolved")
    );
    data["records"][PARAMETER]["requires"] = json!([RULE]);
    assert!(
        MessageReview::from_source(&data.to_string(), SOURCE)
            .unwrap_err()
            .contains("Cyclic")
    );
    data["records"][PARAMETER]["requires"] = json!(["message_semantic:missing"]);
    assert!(MessageReview::from_source(&data.to_string(), SOURCE).is_err());
}

#[test]
fn rejects_duplicate_semantic_ids_before_a_finding_can_be_replaced() {
    let document = fixture().to_string();
    let repeated = format!(
        "\"records\":{{\"{RULE}\":{{\"evidence\":[],\"finding\":{{\"status\":\"unknown\",\"issue\":\"First decision\"}}}},"
    );
    let repeated = document.replacen("\"records\":{", &repeated, 1);
    let error = MessageReview::from_source(&repeated, SOURCE).unwrap_err();
    assert!(error.contains("duplicate ID"));
}

#[test]
fn rejects_a_parameter_reference_to_a_message_or_a_verified_absence() {
    let mut data = fixture();
    data["records"][RULE]["requires"] = json!([MESSAGE]);
    data["records"][RULE]["finding"]["fact"]["applicability"]["predicate"]["parameter"] =
        json!(MESSAGE);
    assert!(MessageReview::from_source(&data.to_string(), SOURCE).is_err());

    let mut data = fixture();
    data["records"][PARAMETER]["finding"] = json!({"status":"absent"});
    assert!(MessageReview::from_source(&data.to_string(), SOURCE).is_err());
}

#[test]
fn variant_selectors_preserve_separate_contracts_and_withhold_overlapping_dispatch() {
    let source = "Read uses mode=R and no body. Write uses mode=W and a second value.";
    let mut records = BTreeMap::new();
    let proof = format!("evidence:0:{}", source.len());
    let record = |fact: Fact| Record {
        evidence: BTreeSet::from([proof.clone()]),
        requires: fact.dependencies(),
        finding: Finding::Reviewed { fact },
    };
    records.insert(
        MESSAGE.into(),
        record(Fact::Message {
            identifier: Literal::Text("Q".into()),
            sender: "client".into(),
            receiver: "device".into(),
        }),
    );
    records.insert(
        PARAMETER.into(),
        record(Fact::Parameter {
            message: MESSAGE.into(),
            binding: Binding::Key {
                name: "mode".into(),
                separator: "=".into(),
            },
            value: ValueType::CanonicalEnumeration {
                values: BTreeSet::from(["R".into(), "W".into()]),
            },
            presence: Presence::Required {},
            unit: None,
            default: None,
        }),
    );
    let body = "message_semantic:body";
    records.insert(
        body.into(),
        record(Fact::Parameter {
            message: MESSAGE.into(),
            binding: Binding::Position { index: 0 },
            value: ValueType::LogicalInteger {},
            presence: Presence::Required {},
            unit: None,
            default: None,
        }),
    );
    let mut variants = Vec::new();
    for (selector, parameters) in [
        ("R", BTreeSet::from([PARAMETER.into()])),
        ("W", BTreeSet::from([PARAMETER.into(), body.into()])),
    ] {
        let count = format!("message_semantic:count:{selector}");
        records.insert(
            count.clone(),
            record(Fact::Cardinality {
                message: MESSAGE.into(),
                minimum: parameters.len(),
                maximum: parameters.len(),
            }),
        );
        let contract = format!("message_semantic:contract:{selector}");
        records.insert(
            contract.clone(),
            record(Fact::PayloadContract {
                message: MESSAGE.into(),
                parameters,
                cardinality: count,
            }),
        );
        variants.push(PayloadVariant {
            id: selector.into(),
            selector: VariantSelector::Value {
                parameter: PARAMETER.into(),
                equals: Literal::Text(selector.into()),
            },
            contract: Some(contract),
            evidence: BTreeSet::from([proof.clone()]),
        });
    }
    let alternatives = "message_semantic:alternatives";
    records.insert(
        alternatives.into(),
        record(Fact::PayloadAlternatives {
            message: MESSAGE.into(),
            complete: true,
            variants: variants.clone(),
        }),
    );
    validate_records(&records, |id| id == proof).unwrap();
    assert_eq!(
        variant_resolution(&variants, true, &records),
        VariantResolution::Disjoint
    );
    assert_eq!(
        variant_resolution(&variants, false, &records),
        VariantResolution::Incomplete
    );
    variants[1].selector = variants[0].selector.clone();
    assert_eq!(
        variant_resolution(&variants, true, &records),
        VariantResolution::Ambiguous
    );
    variants[1].selector = VariantSelector::Value {
        parameter: body.into(),
        equals: Literal::Text("W".into()),
    };
    records.insert(
        alternatives.into(),
        record(Fact::PayloadAlternatives {
            message: MESSAGE.into(),
            complete: true,
            variants,
        }),
    );
    assert!(validate_records(&records, |id| id == proof).is_err());
}

#[test]
fn decimal_index_bounds_apply_to_the_numeric_suffix() {
    let finite = IndexDomain {
        minimum: 2,
        maximum: Some(12),
    };
    for token in ["2", "12", "002"] {
        assert!(finite.contains(token), "{token}");
    }
    for token in [
        "",
        "0",
        "1",
        "13",
        "99999999999999999999999",
        "2x",
        "٢",
        "+2",
    ] {
        assert!(!finite.contains(token), "{token}");
    }
    let open = IndexDomain {
        minimum: 2,
        maximum: None,
    };
    assert!(open.contains("99999999999999999999999"));
    assert!(!open.contains("1"));
}
