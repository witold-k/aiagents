// SPDX-License-Identifier: Apache-2.0

//! Verify frozen review rows against their source and independent saved traces.

use super::{
    fixtures::{Result, read, sha, write},
    loss_publish::select,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{BufRead, BufReader},
    path::Path,
};

fn rows(path: &Path) -> Result<Vec<Value>> {
    BufReader::new(fs::File::open(path)?)
        .lines()
        .map(|line| Ok(serde_json::from_str(&line?)?))
        .collect()
}

fn array(value: &Value) -> Result<&[Value]> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or("Expected array".into())
}

fn object(value: &Value) -> Result<&serde_json::Map<String, Value>> {
    value.as_object().ok_or("Expected object".into())
}

fn number(value: &Value) -> Result<usize> {
    Ok(value
        .as_u64()
        .ok_or("Expected natural number")
        .and_then(|n| usize::try_from(n).map_err(|_| "Natural number out of range"))?)
}

fn span(value: &Value, source: &str) -> Result<(usize, usize)> {
    let [start, end] = array(value)? else {
        return Err("Expected two span endpoints".into());
    };
    let (start, end) = (number(start)?, number(end)?);
    source.get(start..end).ok_or("Invalid UTF-8 byte span")?;
    Ok((start, end))
}

fn observations(row: &Value, histories: usize) -> Result<Vec<&Value>> {
    let group = &row["observations"];
    let variants = array(&group["variants"])?;
    let positions = array(&group["history_variant"])?;
    let indices: BTreeSet<_> = positions.iter().map(number).collect::<Result<_>>()?;
    if positions.len() != histories || !indices.into_iter().eq(0..variants.len()) {
        return Err("Observation variants do not cover the history order".into());
    }
    positions
        .iter()
        .map(|pos| Ok(&variants[number(pos)?]))
        .collect()
}

fn verify_coverage(coverage: &Value, source: &str) -> Result<()> {
    let mut previous = 0;
    let mut counts = BTreeMap::<&str, usize>::new();
    for row in array(&coverage["disjoint_original_intervals"])? {
        let [bounds, role] = array(row)? else {
            return Err("Invalid coverage entry".into());
        };
        let (start, end) = span(bounds, source)?;
        let role = role
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("Invalid coverage role")?;
        if start != previous || end == start {
            return Err("Coverage is not a disjoint source partition".into());
        }
        *counts.entry(role).or_default() += end - start;
        previous = end;
    }
    if previous != source.len() || json!(counts) != coverage["disjoint_byte_counts"] {
        return Err("Coverage counts differ from source partition".into());
    }
    Ok(())
}

fn matches_projection(public: &Value, full: &Value) -> Result<bool> {
    if public.is_null() {
        return Ok(true);
    }
    Ok(object(public)?
        .iter()
        .all(|(key, value)| full.get(key) == Some(value)))
}

fn verify_properties(
    public: &[Value],
    observed: &[Vec<&Value>],
    full: &[Value],
    index: usize,
) -> Result<Value> {
    if public.len() != full.len() {
        return Err("Property denominator changed".into());
    }
    let mut counts = BTreeMap::<&str, usize>::new();
    let keys = [
        "outcome",
        "joined",
        "graph_evidence",
        "owned_graph_assertions_for_reading",
        "validated_ir",
        "component_equal",
    ];
    for (id, (public, full)) in observed.iter().zip(full).enumerate() {
        let public = public[index];
        let master = public
            .get("master_delta")
            .unwrap_or(&public["validated_ir"]);
        if number(&full["property"])? != id
            || select(public, &keys) != select(full, &keys)
            || master != &full["master"]
            || !matches_projection(&public["delivery"], &full["delivery"])?
            || !matches_projection(&public["source_stages"], full)?
        {
            return Err(format!("Property observation differs at {id}").into());
        }
        let outcome = full["outcome"].as_str().ok_or("Missing property outcome")?;
        *counts.entry(outcome).or_default() += 1;
    }
    Ok(json!(counts))
}

fn verify_owner(
    source: &Value,
    public: &Value,
    full: &Value,
    properties: &[Value],
    outcomes: &[Value],
    scopes: &[Value],
) -> Result<()> {
    let rows = array(&full["owners"])?;
    let shown = array(&public["owners"])?;
    if source != &full["source"] || rows.len() != shown.len() {
        return Err("Owner join differs".into());
    }
    for (full, public) in rows.iter().zip(shown) {
        let mut blockers = BTreeMap::<&str, Vec<&str>>::new();
        for (scope, detail) in object(&full["scopes"])? {
            if let Some(reason) = detail["primary_blocker"].as_str() {
                blockers.entry(reason).or_default().push(scope);
            }
        }
        let verified: Vec<_> = scopes
            .iter()
            .filter(|r| r["owner"] == full["id"])
            .map(|r| &r["scope"])
            .collect();
        let keys = ["id", "operative", "gaps"];
        if select(public, &keys) != select(full, &keys)
            || public["scope_blockers"] != json!(blockers)
            || public["verified"] != json!(verified)
        {
            return Err("Owner identity, gaps or scope observations differ".into());
        }
    }
    let expected: BTreeMap<_, _> = properties
        .iter()
        .enumerate()
        .filter(|(_, row)| {
            row["source"]["owner"] == source["token"]
                && row["source"]["declaration"] == source["span"]
        })
        .map(|(id, _)| (id, &outcomes[id]["outcome"]))
        .collect();
    let mut actual = BTreeMap::new();
    for (key, ids) in object(&public["outcome_properties"])? {
        for id in array(ids)? {
            if actual
                .insert(number(id)?, Value::String(key.clone()))
                .is_some()
            {
                return Err("Duplicate property in owner observations".into());
            }
        }
    }
    if !expected
        .into_iter()
        .eq(actual.iter().map(|(id, term)| (*id, term)))
    {
        return Err("Owner outcome joins differ".into());
    }
    Ok(())
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [source, reference, coverage, published, traces, output] = args else {
        return Err(
            "Usage: verify-loss-material SOURCE REFERENCE COVERAGE PUBLISHED TRACES OUTPUT".into(),
        );
    };
    let source_path = Path::new(source);
    let source = fs::read_to_string(source_path)?;
    let source_hash = json!(sha(source_path)?);
    let reference_hash = json!(sha(Path::new(reference))?);
    let reference = read(Path::new(reference))?;
    let coverage = read(Path::new(coverage))?;
    let published = Path::new(published);
    let traces = Path::new(traces);
    let summary = read(&published.join("summary.json"))?;
    if [&summary, &reference, &coverage]
        .iter()
        .any(|r| r["source_sha256"] != source_hash)
        || summary["reference_sha256"] != reference_hash
    {
        return Err("Source or reference hash mismatch".into());
    }
    verify_coverage(&coverage, &source)?;
    let order = array(&summary["history_order"])?;
    if order.is_empty()
        || object(&summary["histories"])?.len() != order.len()
        || order
            .iter()
            .map(Value::to_string)
            .collect::<BTreeSet<_>>()
            .len()
            != order.len()
    {
        return Err("Missing or repeated histories".into());
    }
    for name in [
        "source-stages",
        "controls",
        "wire",
        "paragraph",
        "polar",
        "vendor",
        "epoch",
        "examples",
        "illustrations",
        "supplement",
    ] {
        if read(&published.join(format!("{name}.json")))?["history_order"]
            != summary["history_order"]
        {
            return Err(format!("History order differs in {name}").into());
        }
    }
    let properties = rows(&published.join("properties.jsonl"))?;
    let owners = rows(&published.join("owners.jsonl"))?;
    let atoms = rows(&published.join("source-atoms.jsonl"))?;
    let reference_properties = array(&reference["properties"])?;
    if properties.len() != reference_properties.len() {
        return Err("Reference and publication property denominators differ".into());
    }
    for (id, (row, reference)) in properties.iter().zip(reference_properties).enumerate() {
        if number(&row["id"])? != id || &row["source"] != reference {
            return Err(format!("Reference property differs at {id}").into());
        }
        for witness in array(&reference["witnesses"])? {
            span(witness, &source)?;
        }
    }
    for row in owners.iter().chain(&atoms) {
        span(&row["source"]["span"], &source)?;
    }
    let observations_for = |rows: &[Value]| -> Result<()> {
        for row in rows {
            observations(row, order.len())?;
        }
        Ok(())
    };
    // Index the complete variant maps once before checking independent histories.
    let prop_observed: Vec<_> = properties
        .iter()
        .map(|row| observations(row, order.len()))
        .collect::<Result<_>>()?;
    observations_for(&owners)?;
    observations_for(&atoms)?;
    for (index, name) in order.iter().enumerate() {
        let name = name
            .as_str()
            .filter(|name| {
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            })
            .ok_or("Unsafe history name")?;
        let verify = || -> Result<()> {
            let history = read(&traces.join(format!("final-{name}.json")))?;
            let grid = read(&traces.join(format!("grid-{name}.json")))?;
            for input in [&history, &grid] {
                if input["source_sha256"] != source_hash
                    || input["reference_sha256"] != reference_hash
                {
                    return Err("Trace source or reference hash mismatch".into());
                }
            }
            let full = array(&history["properties"])?;
            let outcomes = verify_properties(&properties, &prop_observed, full, index)?;
            if outcomes != history["outcomes"] || outcomes != summary["histories"][name]["outcomes"]
            {
                return Err("Outcome totals differ".into());
            }
            let full_owners = array(&history["owners"])?;
            let full_atoms = array(&grid["atoms"])?;
            if owners.len() != full_owners.len() || atoms.len() != full_atoms.len() {
                return Err("Owner or atom denominators differ".into());
            }
            let scopes = array(&history["verified_scope_artifacts"])?;
            for (row, owner) in owners.iter().zip(full_owners) {
                verify_owner(
                    &row["source"],
                    observations(row, order.len())?[index],
                    owner,
                    &properties,
                    full,
                    scopes,
                )?;
            }
            for (id, (row, full)) in atoms.iter().zip(full_atoms).enumerate() {
                let mut merged = object(&row["source"])?.clone();
                merged.extend(object(observations(row, order.len())?[index])?.clone());
                if &Value::Object(merged) != full {
                    return Err(format!("Source atom differs at {id}").into());
                }
            }
            Ok(())
        };
        verify().map_err(|err| format!("{name}: {err}"))?;
    }
    write(
        Path::new(output),
        &json!({
            "boundaries": order.len(),
            "property_outcomes_crosschecked": order.len() * properties.len(),
            "owner_joins_crosschecked": order.len() * owners.len(),
            "whole_original_atom_observations_crosschecked": order.len() * atoms.len(),
            "source_bytes_in_verified_partition": source.len(),
            "primary_reference_sha256": reference_hash,
        }),
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/material_verification_test.rs"]
mod tests;
