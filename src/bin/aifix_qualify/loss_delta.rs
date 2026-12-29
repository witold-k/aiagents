// SPDX-License-Identifier: Apache-2.0

//! Compare two measured histories by source occurrence. Keep changes in a
//! typed record separate from independently graded changes in its meaning.

use super::{
    fixtures::{Result, read, write},
    metrics::{entries, values},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

fn fields(v: &Value, keys: &[&str]) -> Value {
    keys.iter()
        .filter_map(|&k| v.get(k).map(|t| (k.into(), t.clone())))
        .collect::<serde_json::Map<_, _>>()
        .into()
}
fn owner_map(h: &Value) -> BTreeMap<&str, &Value> {
    values(&h["owners"])
        .flat_map(|o| values(&o["owners"]).filter_map(|v| Some((v["id"].as_str()?, &o["source"]))))
        .collect()
}
fn scope_map(h: &Value) -> BTreeMap<(String, String), &Value> {
    let owners = owner_map(h);
    values(&h["verified_scope_artifacts"])
        .filter_map(|r| {
            let subject = r["owner"].as_str().map_or_else(
                || "shared".into(),
                |id| {
                    owners.get(id).map_or_else(
                        || id.into(),
                        |src| {
                            format!(
                                "{}@{}",
                                src["token"].as_str().unwrap_or("?"),
                                src["span"][0]
                            )
                        },
                    )
                },
            );
            Some(((subject, r["scope"].as_str()?.into()), &r["files"]))
        })
        .collect()
}
fn compared(a: &Value, b: &Value) -> Result<Value> {
    if a["source_sha256"] != b["source_sha256"]
        || a["reference_sha256"] != b["reference_sha256"]
        || values(&a["properties"]).count() != values(&b["properties"]).count()
    {
        return Err("History denominators differ".into());
    }
    let mut changes = Vec::new();
    let mut transitions = BTreeMap::<String, usize>::new();
    for (p, q) in values(&a["properties"]).zip(values(&b["properties"])) {
        if p["property"] != q["property"] {
            return Err("Property identities differ".into());
        }
        if p["outcome"] != q["outcome"]
            || p["master"] != q["master"]
            || p["component_equal"] != q["component_equal"]
        {
            changes.push(json!({"property":p["property"],"before":fields(p,&["outcome","master","component_equal"]),"after":fields(q,&["outcome","master","component_equal"])}));
        }
        let route = format!(
            "{} -> {}",
            p["outcome"].as_str().ok_or("Missing outcome")?,
            q["outcome"].as_str().ok_or("Missing outcome")?
        );
        *transitions.entry(route).or_default() += 1;
    }
    let owners_a = owner_map(a);
    let owners_b = owner_map(b);
    let keys = |v: &Value| entries(v).map(|(k, _)| k.clone()).collect::<BTreeSet<_>>();
    let records_a = &a["reverse_records"];
    let records_b = &b["reverse_records"];
    let mut records = BTreeMap::<String, Vec<Value>>::new();
    for id in keys(records_a).union(&keys(records_b)) {
        let (old, new) = (&records_a[id], &records_b[id]);
        if old == new {
            continue;
        }
        let owner = owners_a.iter().chain(owners_b.iter()).find_map(|(&k, &v)| {
            id.strip_prefix("message_semantic:")?
                .strip_prefix(k)?
                .starts_with(':')
                .then_some(v)
        });
        let label = owner
            .and_then(|v| v["token"].as_str())
            .unwrap_or("shared or unresolved");
        records
            .entry(label.into())
            .or_default()
            .push(json!({"id":id,"old":old,"new":new}));
    }
    let aa = scope_map(a);
    let bb = scope_map(b);
    let scopes: Vec<_> = aa
        .keys()
        .chain(bb.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|k| aa.get(*k) != bb.get(*k))
        .map(|k| json!({"subject":k.0,"scope":k.1,"before":aa.get(k),"after":bb.get(k)}))
        .collect();
    Ok(
        json!({"source_sha256":a["source_sha256"],"reference_sha256":a["reference_sha256"],
        "before_manifest":a["master_manifest_sha256"],"after_manifest":b["master_manifest_sha256"],
        "outcome_transitions":transitions,"changed_properties":changes,"changed_records_by_owner":records,"changed_verified_artifacts":scopes}),
    )
}
pub(super) fn execute(args: &[String]) -> Result<()> {
    let [a, b, o] = args else {
        return Err("Usage: loss-delta BEFORE_HISTORY AFTER_HISTORY OUTPUT".into());
    };
    write(
        Path::new(o),
        &compared(&read(Path::new(a))?, &read(Path::new(b))?)?,
    )
}

fn review_groups(h: &Value) -> BTreeMap<(u64, String), Vec<Value>> {
    let mut groups = BTreeMap::new();
    for (number, t) in entries(&h["turns"]) {
        if t["stage"] != "review" || !t["proposal_under_review"].is_object() {
            continue;
        }
        let owners: Vec<_> = values(&t["owners"]).filter_map(Value::as_u64).collect();
        let [owner] = owners.as_slice() else {
            continue;
        };
        let explicit = fields(
            &t["proposal_under_review"],
            &[
                "at",
                "key",
                "type",
                "unit",
                "optional",
                "default",
                "values",
                "condition",
            ],
        );
        if explicit["at"].is_null() && explicit["key"].is_null() {
            continue;
        }
        groups.entry((*owner,explicit.to_string())).or_insert_with(Vec::new).push(json!({
            "turn":number,"outcome":t["outcome"],"request":t["request_sha256"],"reply":t["reply_sha256"],
            "witnesses":t["exposed"],"evidence_numbers":t["proposal_under_review"]["evidence"]
        }));
    }
    groups
}

pub(super) fn reviews(args: &[String]) -> Result<()> {
    let [a, b, out] = args else {
        return Err("Usage: loss-review-pairs CONTROL HISTORY OUTPUT".into());
    };
    let (a, b) = (read(Path::new(a))?, read(Path::new(b))?);
    if a["reference_sha256"] != b["reference_sha256"]
        || a["receipts_observed"] != true
        || b["receipts_observed"] != true
    {
        return Err("Need separate receipts graded against the same source reference".into());
    }
    let group_a = review_groups(&a);
    let group_b = review_groups(&b);
    let mut pairs = Vec::new();
    let mut counts = BTreeMap::<_, usize>::new();
    for k in group_a
        .keys()
        .chain(group_b.keys())
        .collect::<BTreeSet<_>>()
    {
        let old = group_a.get(k).map_or(&[][..], Vec::as_slice);
        let new = group_b.get(k).map_or(&[][..], Vec::as_slice);
        let class = match (old, new) {
            ([], _) => "after only",
            (_, []) => "before only",
            ([x], [y]) if x["outcome"] != y["outcome"] => {
                "changed answer for same field proposition"
            }
            ([_], [_]) => "same answer for same field proposition",
            _ => "multiple possible matches",
        };
        *counts.entry(class).or_default() += 1;
        pairs.push(json!({"owner_occurrence":k.0,"proposition":serde_json::from_str::<Value>(&k.1)?,"comparison":class,"before":old,"after":new}));
    }
    write(
        Path::new(out),
        &json!({"source_sha256":a["source_sha256"],"reference_sha256":a["reference_sha256"],"counts":counts,"reviews":pairs}),
    )
}
