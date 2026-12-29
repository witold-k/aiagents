// SPDX-License-Identifier: Apache-2.0

//! Reconcile each previously denied or unresolved field facet against a
//! comparable later publication. A receipt can affirm a field without
//! affirming an earlier proposed value for the same binding.

use super::{
    fixtures::{Result, read, sha, write},
    loss_publish::{named_inputs, select},
    loss_reference::Reference,
    metrics::{entries, text, values},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

fn equal_turns(row: &Value, status: &str) -> Vec<String> {
    entries(&row["delivery"]["reviewed_facet"])
        .filter(|(_, r)| r[1] == true && r[2] == status)
        .map(|(i, _)| i.clone())
        .collect()
}

pub(super) fn denial_ledger(args: &[String]) -> Result<()> {
    let [reference, out, histories @ ..] = args else {
        return Err("Usage: field-denial-ledger REFERENCE OUTPUT NAME=HISTORY...".into());
    };
    let hash = sha(Path::new(reference))?;
    let reference: Reference = serde_json::from_value(read(Path::new(reference))?)?;
    let mut ledger = BTreeMap::new();
    for (name, history) in named_inputs(histories)? {
        let rows = history["properties"]
            .as_array()
            .ok_or("Missing properties")?;
        if history["reference_sha256"] != hash
            || history["source_sha256"] != reference.source_sha256
            || rows.len() != reference.properties.len()
        {
            return Err(format!("Different independent property denominator for {name}").into());
        }
        if history["receipts_observed"] == false {
            ledger.insert(name, json!({"review_traffic":"unavailable"}));
            continue;
        }
        if history["receipts_observed"] != true {
            return Err("Missing receipt availability".into());
        }
        let mut cases = Vec::new();
        let mut bindings = BTreeSet::new();
        let mut owners = BTreeSet::new();
        let mut mixed = Vec::new();
        for (i, (record, row)) in reference.properties.iter().zip(rows).enumerate() {
            if row["property"] != i {
                return Err("Duplicate, absent or reordered source property".into());
            }
            if row["outcome"] != "matching facet in denied field; review to typed IR" {
                continue;
            }
            let turns = |status| {
                equal_turns(row, status)
                    .iter()
                    .map(|n| n.parse::<u64>())
                    .collect::<std::result::Result<BTreeSet<_>, _>>()
            };
            let affirmed = turns("affirmed")?;
            let denied = turns("denied")?;
            if denied.is_empty() {
                return Err(format!("Missing matching denial for {name}, property {i}").into());
            }
            let s = &record.subject;
            bindings.insert((&s.owner, &s.branch, &s.binding));
            owners.insert(&s.owner);
            if !affirmed.is_empty() {
                mixed.push(i);
            }
            cases.push(
                json!({"property":i,"owner":s.owner,"branch":s.branch,"binding":s.binding,
                "facet":s.property,"expected":s.expected,"witnesses":record.witnesses,
                "matching_facet_affirmed":affirmed,"matching_facet_denied":denied}),
            );
        }
        ledger.insert(
            name,
            json!({"observed_denied_facets":cases.len(),
            "distinct_owner_branch_bindings":bindings.len(),"owners":owners,
            "also_affirmed_property_ids":mixed,"cases":cases}),
        );
    }
    write(
        Path::new(out),
        &json!({
            "reference_sha256":hash,
            "eligibility":"The typed master lacks this graded facet. A whole-field review denied a proposal containing a source-matching facet. An affirmed or denied review is not an independent verdict on its individual facets.",
            "histories":ledger,
        }),
    )
}

fn typed_matches(value: &Value) -> bool {
    values(&value["supported"]).next().is_some()
}

fn published(row: &Value) -> bool {
    typed_matches(&row["master"]) && row["component_equal"] == true
}

fn named_id_collision(history: &Value, row: &Value, binding: &str) -> Option<Value> {
    let [owner] = row["joined"].as_array()?.as_slice() else {
        return None;
    };
    let owner = owner.as_str()?;
    let id = format!("message_semantic:{owner}:{binding}");
    let earlier = history["reverse_records"].get(&id)?;
    if earlier["kind"] != "parameter" || earlier["binding"]["kind"] != "position" {
        return None;
    }

    let turns = equal_turns(row, "affirmed")
        .into_iter()
        .filter(|turn| {
            let proposed = &history["turns"][turn]["proposal_under_review"];
            proposed["id"] == binding
                && proposed["at"]["name"] == binding
                && proposed["at"]["separator"] == "="
        })
        .collect::<Vec<_>>();
    (!turns.is_empty()).then(|| {
        json!({
            "record_id": id,
            "persisted_binding": earlier["binding"],
            "persisted_evidence": earlier["evidence"],
            "affirmative_named_review_turns": turns
        })
    })
}

fn next_boundary(before: &Value, branch: &str, collision: bool) -> &'static str {
    if before["component_equal"] == false || typed_matches(&before["validated_ir"]) {
        return "validated IR to published component";
    }
    if branch != "-" {
        return "bind the original branch before interpreting its operand";
    }
    if collision {
        return "affirmed named proposal shares an ID with a different validated binding";
    }
    if !equal_turns(before, "affirmed").is_empty() {
        return "matching affirmative whole-field decision to typed persistence";
    }
    if !equal_turns(before, "denied").is_empty() {
        return "matching facet in a denied whole field";
    }
    if entries(&before["delivery"]["matching_binding_reviewed"])
        .next()
        .is_some()
    {
        return "same binding reviewed, exact earlier facet not established";
    }
    "matching proposal to attributable review unavailable"
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [reference, before, after, out] = args else {
        return Err("Usage: field-review-queue REFERENCE BEFORE AFTER OUTPUT".into());
    };
    let hash = sha(Path::new(reference))?;
    let reference: Reference = serde_json::from_value(read(Path::new(reference))?)?;
    let before = read(Path::new(before))?;
    let after = read(Path::new(after))?;
    for report in [&before, &after] {
        if report["reference_sha256"] != hash
            || report["source_sha256"] != reference.source_sha256
            || report["properties"]
                .as_array()
                .is_none_or(|rows| rows.len() != reference.properties.len())
        {
            return Err("Different independent property denominator".into());
        }
    }
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    let mut transitions = BTreeMap::<_, usize>::new();
    for (i, p) in reference.properties.iter().enumerate() {
        let first = &before["properties"][i];
        let last = &after["properties"][i];
        if first["property"] != i || last["property"] != i {
            return Err("Duplicate, absent or reordered source property".into());
        }
        let origin = match text(&first["outcome"])? {
            "matching facet in denied field; review to typed IR" => "matching_prior_denial",
            "matching proposed facet to typed IR unresolved" => "matching_proposal_unresolved",
            _ => continue,
        };
        let collision = named_id_collision(&before, first, &p.subject.binding);
        let boundary = next_boundary(first, &p.subject.branch, collision.is_some());
        let observed = if published(last) {
            if values(&last["master"]["different"]).next().is_some() {
                "published with competing value"
            } else {
                "published with original witness"
            }
        } else {
            boundary
        };
        *transitions
            .entry(format!("{origin}: {observed}"))
            .or_default() += 1;
        let receipts: BTreeMap<_, _> = equal_turns(first, "affirmed")
            .into_iter()
            .chain(equal_turns(first, "denied"))
            .map(|turn| {
                let v = select(
                    &before["turns"][&turn],
                    &[
                        "request_sha256",
                        "reply_sha256",
                        "outcome",
                        "proposal_under_review",
                    ],
                );
                (turn, v)
            })
            .collect();
        let proofs: BTreeMap<_, _> = values(&last["master"]["supported"])
            .filter_map(|id| {
                let id = id.as_str()?;
                Some((
                    id,
                    select(
                        &after["reverse_records"][id],
                        &[
                            "source_checked_property",
                            "source_condition",
                            "assurance",
                            "requires",
                            "evidence",
                            "kind",
                        ],
                    ),
                ))
            })
            .collect();
        groups.entry(origin).or_default().push(json!({
            "property":i,"original":p,"classification":observed,
            "prior_first_boundary":boundary,
            "admission_id_collision":collision,
            "prior":select(first,&["outcome","delivery","validated_ir","persisted_position_reviews"]),
            "whole_field_receipts":receipts,
            "after":select(last,&["outcome","validated_ir","master","component_equal"]),
            "published_evidence":proofs
        }));
    }
    write(
        Path::new(out),
        &json!({"source_sha256":reference.source_sha256,"reference_sha256":hash,
            "baseline_master_manifest_sha256":before["master_manifest_sha256"],
            "candidate_master_manifest_sha256":after["master_manifest_sha256"],
            "transitions":transitions,"cases":groups,
        }),
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/field_review_queue_test.rs"]
mod tests;
