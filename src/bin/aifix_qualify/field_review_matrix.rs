// SPDX-License-Identifier: Apache-2.0

//! A field-first view of the existing source-keyed loss histories. Preserve
//! the shared reference while making absent bindings and actual independent
//! publications readily distinguishable from refused whole-field proposals.

use super::{
    fixtures::{Result, read, sha, write},
    loss_publish::{groups, named_inputs, select},
    loss_reference::Reference,
    metrics::{entries, text, values},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

fn field_key(row: &Value) -> Result<(&str, &str, &str)> {
    Ok((
        text(&row["owner"])?,
        text(&row["branch"])?,
        text(&row["binding"])?,
    ))
}

fn binding_label(value: &Value) -> Option<String> {
    match value["kind"].as_str()? {
        "payload" => Some("@payload".into()),
        "position" => Some(format!("#{}", value["index"].as_u64()?)),
        "key" => Some(value["name"].as_str()?.into()),
        "indexed_key" => Some(format!("{}*", value["prefix"].as_str()?)),
        _ => None,
    }
}

fn proof_records(history: &Value, observation: &Value) -> Value {
    json!(
        values(&observation["master"]["supported"])
            .filter_map(|id| {
                let id = id.as_str()?;
                let record = history["reverse_records"].get(id)?;
                record.get("source_checked_property")?;
                Some((
                    id,
                    select(
                        record,
                        &[
                            "source_checked_property",
                            "source_condition",
                            "evidence",
                            "requires",
                            "assurance",
                        ],
                    ),
                ))
            })
            .collect::<BTreeMap<_, _>>()
    )
}

fn row_for(history: &Value, index: usize) -> Value {
    let source = &history["properties"][index];
    let mut observation = select(
        source,
        &[
            "outcome",
            "joined",
            "graph_evidence",
            "owned_graph_assertions_for_reading",
            "validated_ir",
            "master",
            "component_equal",
            "persisted_position_reviews",
        ],
    );
    observation["delivery"] = if history["receipts_observed"] == true {
        source["delivery"].clone()
    } else {
        Value::Null
    };
    observation["independent_property_records"] = proof_records(history, source);
    observation
}

#[derive(Default, Serialize)]
struct Acquisition {
    owner_proposal_observed: usize,
    matching_value_proposed: usize,
    matching_value_in_affirmed_review: usize,
    matching_value_in_denied_review: usize,
}

#[derive(Default, Serialize)]
struct StageCounts {
    source_properties: usize,
    joined_owner: usize,
    acquisition: Option<Acquisition>,
    supported_in_validated_ir: usize,
    supported_in_master: usize,
    supported_in_equal_component: usize,
    competing_master_value: usize,
}

impl StageCounts {
    fn observe(&mut self, row: &Value, receipts_observed: bool) {
        let has = |value: &Value| values(value).next().is_some();
        self.source_properties += 1;
        self.joined_owner += usize::from(has(&row["joined"]));
        if receipts_observed {
            let counts = self.acquisition.get_or_insert_with(Acquisition::default);
            let delivery = &row["delivery"];
            let reviewed = |status| {
                entries(&delivery["reviewed_facet"])
                    .any(|(_, decision)| decision[1] == true && decision[2] == status)
            };
            counts.owner_proposal_observed += usize::from(has(&delivery["proposal"]));
            counts.matching_value_proposed += usize::from(
                entries(&delivery["proposed_facet"])
                    .flat_map(|(_, fields)| values(fields))
                    .any(|field| field[1] == true),
            );
            counts.matching_value_in_affirmed_review += usize::from(reviewed("affirmed"));
            counts.matching_value_in_denied_review += usize::from(reviewed("denied"));
        }
        let supported = has(&row["master"]["supported"]);
        self.supported_in_validated_ir += usize::from(has(&row["validated_ir"]["supported"]));
        self.supported_in_master += usize::from(supported);
        self.supported_in_equal_component +=
            usize::from(supported && row["component_equal"] == true);
        self.competing_master_value += usize::from(supported && has(&row["master"]["different"]));
    }
}

fn output_only(history: &Value, members: &BTreeMap<String, BTreeSet<String>>) -> Value {
    json!(entries(&history["reverse_records"]).filter_map(|(id, record)| {
        let binding = binding_label(&record["binding"])?;
        let owner = id.split(':').take(3).collect::<Vec<_>>().join(":");
        // A sole payload may correspond to the first logical field. This
        // does not imply a tokenized codec or identical framing behavior.
        let known = members.get(&owner).is_some_and(|fields|
            fields.contains(&binding) || (binding == "@payload" && fields.contains("#0")));
        (!known).then(|| json!({"id":id,"binding":record["binding"],"kind":record["kind"],"evidence":record["evidence"],"assurance":record["assurance"]}))
    }).collect::<Vec<_>>())
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [reference, coverage, out, histories @ ..] = args else {
        return Err("Usage: field-review-matrix REFERENCE COVERAGE OUTPUT NAME=HISTORY...".into());
    };
    let hash = sha(Path::new(reference))?;
    let reference: Reference = serde_json::from_value(read(Path::new(reference))?)?;
    let coverage = read(Path::new(coverage))?;
    if coverage["source_sha256"] != reference.source_sha256 {
        return Err("Coverage and reference source differ".into());
    }
    let histories = named_inputs(histories)?;
    for (name, h) in &histories {
        if h["source_sha256"] != reference.source_sha256
            || h["reference_sha256"] != hash
            || h["properties"].as_array().is_none_or(|rows| {
                rows.len() != reference.properties.len()
                    || rows
                        .iter()
                        .enumerate()
                        .any(|(i, r)| r["property"].as_u64() != Some(i as u64))
            })
        {
            return Err(
                format!("Missing, duplicate or nonmatching field observations for {name}").into(),
            );
        }
    }
    let mut binding_indices = BTreeMap::<_, Vec<usize>>::new();
    for field in values(&coverage["fields"]) {
        let key = field_key(field)?;
        if binding_indices.insert(key, Vec::new()).is_some() {
            return Err(format!("Duplicate field binding {key:?}").into());
        }
    }
    for (id, p) in reference.properties.iter().enumerate() {
        let s = &p.subject;
        if matches!(
            s.property.as_str(),
            "dictionary_role" | "description_at" | "domain_at"
        ) || s.owner == "shared"
            || s.binding == "@"
        {
            continue;
        }
        let key = (s.owner.as_str(), s.branch.as_str(), s.binding.as_str());
        binding_indices
            .get_mut(&key)
            .ok_or_else(|| format!("Missing reference field {key:?}"))?
            .push(id);
    }
    let mut rows = Vec::new();
    let mut property_counts = BTreeMap::<_, BTreeMap<String, usize>>::new();
    let mut stages_by_property = BTreeMap::<_, BTreeMap<&str, StageCounts>>::new();
    let mut matched_owners = BTreeMap::<_, BTreeMap<String, BTreeSet<String>>>::new();
    for field in values(&coverage["fields"]) {
        let key = field_key(field)?;
        let indices = &binding_indices[&key];
        if indices.is_empty() {
            return Err(format!("No independent properties for {key:?}").into());
        }
        let mut occurrences = BTreeMap::<_, Vec<usize>>::new();
        for &id in indices {
            let p = &reference.properties[id];
            occurrences
                .entry((p.declaration, p.direction.as_str()))
                .or_default()
                .push(id);
        }
        let mut grouped = Vec::new();
        for ((anchor, direction), inds) in occurrences {
            let mut props = Vec::new();
            for index in inds {
                for (name, history) in &histories {
                    let profile = &history["properties"][index];
                    stages_by_property
                        .entry(*name)
                        .or_default()
                        .entry(reference.properties[index].subject.property.as_str())
                        .or_default()
                        .observe(profile, history["receipts_observed"] == true);
                    let outcome = text(&profile["outcome"])?;
                    *property_counts
                        .entry(*name)
                        .or_default()
                        .entry(outcome.to_owned())
                        .or_default() += 1;
                    for owner in values(&profile["joined"]).filter_map(Value::as_str) {
                        matched_owners
                            .entry(*name)
                            .or_default()
                            .entry(format!("message_semantic:{owner}"))
                            .or_default()
                            .insert(key.2.into());
                    }
                }
                props.push(json!({"id":index,"source":reference.properties[index],
                    "observations":groups(histories.values().map(|h|row_for(h,index)))}));
            }
            grouped.push(json!({"declaration":anchor,"direction":direction,"properties":props}));
        }
        rows.push(json!({"field":field,"occurrences":grouped}));
    }
    let unmatched: BTreeMap<_, _> = histories
        .iter()
        .map(|(&name, history)| {
            let empty = BTreeMap::new();
            (
                name,
                output_only(history, matched_owners.get(name).unwrap_or(&empty)),
            )
        })
        .collect();
    let counters = histories
        .iter()
        .map(|(&name, h)| {
            (
                name,
                json!({
                    "receipts_observed":h["receipts_observed"],
                    "production_counts":h["production_counts"],
                    "field_property_outcomes":property_counts.get(name),
                    "stages_by_property":stages_by_property.get(name),
                    "owner_scope_results":h["owners"],
                    "verified_scope_artifacts":h["verified_scope_artifacts"]
                }),
            )
        })
        .collect::<BTreeMap<_, _>>();
    write(
        Path::new(out),
        &json!({
            "source_sha256":reference.source_sha256,"reference_sha256":hash,
            "reference_bindings":rows.len(),"reference_field_properties":binding_indices.values().map(Vec::len).sum::<usize>(),
            "history_order":histories.keys().collect::<Vec<_>>(),
            "summary":counters,"bindings":rows,"output_only_bindings":unmatched
        }),
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/field_review_matrix_test.rs"]
mod tests;
