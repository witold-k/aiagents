// SPDX-License-Identifier: Apache-2.0
//! Summarize the frozen property grades without combining differently scoped
//! properties or moving a competing record into the uncontested count.
use super::{
    fixtures::{Result, read, sha, write},
    loss_publish::named_inputs,
    loss_reference::Reference,
    metrics::{text, values},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

fn totals(reference: &Reference, history: &Value) -> Result<Value> {
    let rows = history["properties"]
        .as_array()
        .ok_or("Missing graded properties")?;
    if rows.len() != reference.properties.len()
        || history["source_sha256"] != reference.source_sha256
    {
        return Err("Source or property inventory differs".into());
    }
    let mut groups = BTreeMap::<(&str, &str), BTreeMap<&str, usize>>::new();
    let mut all = BTreeMap::new();
    for (index, (row, prop)) in rows.iter().zip(&reference.properties).enumerate() {
        if row["property"] != index {
            return Err("Reordered property IDs".into());
        }
        let outcome = text(&row["outcome"])?;
        if outcome == "retained in typed master"
            && (row["component_equal"] != true
                || values(&row["master"]["supported"]).next().is_none())
        {
            return Err("Unbacked retained property grade".into());
        }
        *all.entry(outcome).or_insert(0usize) += 1;
        *groups
            .entry((&prop.subject.owner, &prop.subject.branch))
            .or_default()
            .entry(outcome)
            .or_default() += 1;
    }
    if json!(all) != history["outcomes"] {
        return Err("Per-property outcomes differ from history totals".into());
    }
    let groups = groups
        .into_iter()
        .map(|((owner, branch), grades)| {
            json!({
                "owner":owner,"branch":branch,"properties":grades.values().sum::<usize>(),
                "uncontested":grades.get("retained in typed master").unwrap_or(&0),"outcomes":grades
            })
        })
        .collect::<Vec<_>>();
    Ok(
        json!({"primary_outcomes":all,"owner_branches":groups,"production":history["production_counts"],"scope_status_counts":history["scope_status_counts"]}),
    )
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [reference, out, histories @ ..] = args else {
        return Err("Usage: loss-grade-totals REFERENCE OUTPUT NAME=HISTORY...".into());
    };
    let path = Path::new(reference);
    let digest = sha(path)?;
    let reference: Reference = serde_json::from_value(read(path)?)?;
    let mut results = BTreeMap::new();
    for (name, history) in named_inputs(histories)? {
        if history["reference_sha256"] != digest {
            return Err(format!("Different reference for {name}").into());
        }
        results.insert(name, totals(&reference, &history)?);
    }
    write(
        Path::new(out),
        &json!({"reference_sha256":digest,"source_sha256":reference.source_sha256,"properties":reference.properties.len(),"histories":results}),
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/grade_totals_test.rs"]
mod tests;
