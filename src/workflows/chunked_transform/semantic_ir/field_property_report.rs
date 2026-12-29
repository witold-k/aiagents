// SPDX-License-Identifier: Apache-2.0

//! A common accounting view for verified legacy fields and independently
//! retained facets. The ledger reports the scope of each judgment without
//! treating partial facts as a parameter or an exhaustive field review.

use super::{SemanticIr, message_batch, message_formalization};
use crate::workflows::message_semantics::{Binding, Fact, Finding};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

fn source(
    record: &str,
    evidence: &impl serde::Serialize,
    requires: &impl serde::Serialize,
    assurance: &str,
) -> Value {
    json!({"record":record,"evidence":evidence,"requires":requires,"assurance":assurance})
}

fn facet(value: Value, provenance: &Value) -> Value {
    json!({"value":value,"provenance":provenance})
}

fn status(finding: &Finding) -> Option<(&Fact, &'static str)> {
    match finding {
        Finding::Structural { fact } => Some((fact, "structural")),
        Finding::Reviewed { fact } => Some((fact, "reviewed")),
        Finding::ModelSupported { fact } => Some((fact, "model_supported")),
        _ => None,
    }
}

fn binding_key(message: &str, binding: &Binding) -> (String, String) {
    (message.into(), json!(binding).to_string())
}

pub(super) fn report(ir: &SemanticIr) -> Value {
    let records = &ir.message_semantics;
    let Some(index) = &ir.message_index else {
        return Value::Null;
    };
    let mut variants = BTreeMap::<_, Vec<_>>::new();
    let mut roles = BTreeMap::<_, Vec<_>>::new();
    for (id, row) in records {
        match status(&row.finding).map(|(fact, _)| fact) {
            Some(Fact::PayloadAlternatives {
                variants: options, ..
            }) => {
                for option in options {
                    let Some(contract) = &option.contract else {
                        continue;
                    };
                    if let Some((Fact::PayloadContract { parameters, .. }, _)) =
                        records.get(contract).and_then(|r| status(&r.finding))
                    {
                        for parameter in parameters {
                            variants.entry(parameter).or_default().push(json!({
                                "alternatives":id,"variant":option.id,"selector":option.selector,
                                "contract":contract,"evidence":option.evidence
                            }));
                        }
                    }
                }
            }
            Some(Fact::PacketHeaderRoles {
                header,
                roles: assigned,
            }) => {
                roles
                    .entry(header)
                    .or_default()
                    .extend(assigned.iter().map(|role| json!({"record":id,"role":role})));
            }
            _ => {}
        }
    }
    let mut bindings = BTreeMap::<_, Vec<Value>>::new();
    let mut structured = Vec::new();
    let mut explicit_facets = 0;
    let mut reused = 0;
    for (id, row) in records {
        let Some((fact, assurance)) = status(&row.finding) else {
            continue;
        };
        let proof = source(id, &row.evidence, &row.requires, assurance);
        match fact {
            Fact::Parameter {
                message,
                binding,
                value,
                presence,
                unit,
                default,
            } => {
                let scopes = variants.get(id).cloned().unwrap_or_default();
                let mut facts = BTreeMap::from([
                    ("binding", facet(json!(binding), &proof)),
                    ("value_domain", facet(json!(value), &proof)),
                    ("presence", facet(json!(presence), &proof)),
                ]);
                if let Some(unit) = unit {
                    facts.insert("unit", facet(json!(unit), &proof));
                }
                if let Some(default) = default {
                    facts.insert("omission_default", facet(json!(default), &proof));
                }
                reused += facts.len();
                let unresolved = ["unit", "omission_default"]
                    .into_iter()
                    .filter(|key| !facts.contains_key(key))
                    .collect::<Vec<_>>();
                bindings
                    .entry(binding_key(message, binding))
                    .or_default()
                    .push(json!({
                        "strategy":"existing_parameter_review","record":id,"branch_scopes":scopes,
                        "supported":facts,
                        "unresolved": unresolved,
                    }));
            }
            Fact::DocumentedFieldProperty {
                message,
                binding,
                property,
                when,
            } => {
                explicit_facets += 1;
                bindings.entry(binding_key(message,binding)).or_default().push(json!({
                    "strategy":"original_property_witness","record":id,"supported":facet(json!(property),&proof),
                    "original_condition":when
                }));
            }
            Fact::DocumentedIntegerInterval {
                parameter,
                minimum,
                maximum,
            } => {
                if let Some((
                    Fact::Parameter {
                        message, binding, ..
                    },
                    _,
                )) = records.get(parameter).and_then(|r| status(&r.finding))
                {
                    explicit_facets += 1;
                    bindings.entry(binding_key(message,binding)).or_default().push(json!({
                        "strategy":"original_integer_interval","record":id,
                        "supported":facet(json!({"minimum":minimum,"maximum":maximum,"inclusive":true}),&proof)
                    }));
                }
            }
            Fact::PacketHeader { fields, .. } => {
                let assigned = roles.get(id).cloned().unwrap_or_default();
                for field in fields {
                    let matching: Vec<_> = assigned
                        .iter()
                        .filter(|r| {
                            r["role"]["segments"].as_array().is_some_and(|spans| {
                                spans.iter().any(|span| span == &field.evidence)
                            })
                        })
                        .collect();
                    structured.push(json!({"coordinate":field,"header":proof,"roles":matching}));
                }
            }
            _ => {}
        }
    }
    let owners=index.iter().map(|(entity,entry)| {
        let outgoing=message_formalization::subject(entity);
        let response=message_formalization::subject_for(entity,crate::workflows::message_semantics::PayloadDirection::Response);
        let subjects=[outgoing,response].map(|subject| {
            let findings:Vec<_>=bindings.iter().filter(|((owner,_),_)| owner==&subject).map(|((_,binding),facts)|
                json!({"binding":serde_json::from_str::<Value>(binding).expect("serializable typed binding"),"observations":facts})
            ).collect();
            json!({"subject":subject,"operative":records.contains_key(&format!("{subject}:operative")),
                "bindings":findings,
                "payload_issue":records.get(&format!("{subject}:payload_issue"))})
        });
        (entity,json!({"declarations":entry.declarations,"subjects":subjects,
            "persisted_positional_reviews":ir.position_reviews.as_ref().and_then(|reviews|reviews.for_owner(entity))}))
    }).collect::<BTreeMap<_,_>>();
    json!({
        "source_fingerprint":ir.document.source_fingerprint,"schema_version":ir.schema_version,
        "distinct_typed_bindings":bindings.len(),"structured_fields":structured,"owners":owners,
        "decisions":{"reused_parameter_facets":reused,"independent_witness_facets":explicit_facets,
            "new_inference_calls":0},
    })
}

pub(super) fn write(ir: &SemanticIr, prefix: &str) -> Result<(), String> {
    let report = report(ir);
    if report.is_null() {
        return Ok(());
    }
    message_batch::write_if_changed(
        Path::new(&format!("{prefix}.field-property-review.json")),
        &format!("{report:#}\n"),
        true,
    )
}
