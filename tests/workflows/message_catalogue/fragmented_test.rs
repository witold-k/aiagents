// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;
use crate::workflows::chunked_transform::message_fragments::{Cell as Original, joined_entry};
use serde_json::json;

#[test]
fn matching_one_property_does_not_discharge_other_properties_in_the_same_cell() {
    let source = "Λ5 Tuning result|2 int rate kHz\nRate is in kHz.|text Side: red,\nUse inlet (red) or|or blue (example \"Λ5 49 blue\")\noutlet (blue)|";
    let mut offset = 0;
    let entry = joined_entry(source.lines().map(|line| {
        let start = offset;
        offset += line.len() + 1;
        let (left, right) = line.split_once('|').unwrap();
        [
            Original {
                span: start..start + left.len(),
                quote: left,
            },
            Original {
                span: start + left.len() + 1..start + line.len(),
                quote: right,
            },
        ]
    }))
    .unwrap();
    let subject = "message_semantic:entity:0";
    let record = |fact: serde_json::Value, evidence: Vec<String>| {
        serde_json::from_value::<Record>(
            json!({"finding":{"status":"model_supported","fact":fact},"evidence":evidence}),
        )
        .unwrap()
    };
    let parameter = |index, value: serde_json::Value, unit, evidence| {
        record(
            json!({"kind":"parameter","message":subject,"binding":{"kind":"position","index":index},"value":value,"unit":unit,"presence":{"kind":"required"}}),
            evidence,
        )
    };
    let mut records = BTreeMap::new();
    records.insert(
        "field0".into(),
        parameter(
            0,
            json!({"kind":"logical_integer"}),
            Some("Hz"),
            vec!["evidence:0:1".to_string()],
        ),
    );
    records.insert(
        "field1".into(),
        parameter(
            1,
            json!({"kind":"logical_text"}),
            None,
            vec![message_formalization::evidence_id(
                &entry.fields[1].declaration,
            )],
        ),
    );
    records.insert("contract".into(),record(json!({"kind":"payload_contract","message":subject,"parameters":["field0"],"cardinality":"card"}),vec![]));
    records.insert(
        "card".into(),
        record(
            json!({"kind":"cardinality","message":subject,"minimum":1,"maximum":1}),
            vec![],
        ),
    );
    let coverage = properties(&entry, subject, &records);
    assert_eq!(coverage["position:0:binding"], Match::Represented);
    assert_eq!(coverage["position:0:type"], Match::Represented);
    assert_eq!(coverage["position:0:unit"], Match::Conflicting);
    assert_eq!(coverage["position:0:source_binding"], Match::Uncorroborated);
    assert_eq!(coverage["fixed_outgoing_count"], Match::Conflicting);
    assert_eq!(coverage["position:1:in_contract"], Match::Conflicting);
    assert_eq!(coverage["position:1:closed_domain"], Match::Conflicting);
    assert_eq!(
        coverage["position:1:domain_evidence"],
        Match::Uncorroborated
    );
    assert_eq!(needed_positions(&entry, subject, &records), [0, 1].into());
    records.remove("field1");
    assert_eq!(
        properties(&entry, subject, &records)["position:1:type"],
        Match::Missing
    );
}
