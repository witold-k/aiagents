// SPDX-License-Identifier: Apache-2.0

//! Publish source-keyed comparisons without the protocol text or raw provider traffic.

use super::{
    fixtures::{Result, read, sha, write},
    metrics::{entries, text, values},
};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
};

pub(super) fn select(v: &Value, keys: &[&str]) -> Value {
    keys.iter()
        .filter_map(|&k| v.get(k).map(|item| (k.into(), item.clone())))
        .collect::<Map<_, _>>()
        .into()
}

// Each history keeps its own index even when its observations compare equal.
pub(super) fn groups(rows: impl Iterator<Item = Value>) -> Value {
    let mut distinct = Vec::new();
    let mut indices = Vec::new();
    for row in rows {
        let index = distinct.iter().position(|v| v == &row).unwrap_or_else(|| {
            distinct.push(row);
            distinct.len() - 1
        });
        indices.push(index);
    }
    json!({"variants":distinct,"history_variant":indices})
}

fn record(writer: &mut BufWriter<File>, v: &Value) -> Result<()> {
    serde_json::to_writer(&mut *writer, v)?;
    writer.write_all(b"\n")?;
    Ok(())
}

fn properties(v: &Value, sidecars: bool, receipts: bool) -> Value {
    let mut row = select(
        v,
        &[
            "outcome",
            "joined",
            "graph_evidence",
            "owned_graph_assertions_for_reading",
            "validated_ir",
            "component_equal",
        ],
    );
    if v["master"] != v["validated_ir"] {
        row["master_delta"] = v["master"].clone();
    }
    row["source_stages"] = if sidecars {
        select(
            v,
            &[
                "in_physical_cell",
                "in_source_plan",
                "in_owner_plan",
                "in_owned_continuation",
            ],
        )
    } else {
        Value::Null
    };
    row["delivery"] = if receipts {
        select(
            &v["delivery"],
            &[
                "broad",
                "catalogue",
                "proposal",
                "review",
                "matching_binding_proposed",
                "matching_binding_reviewed",
                "proposed_facet",
                "reviewed_facet",
            ],
        )
    } else {
        Value::Null
    };
    row["persisted_position_reviews"] = values(&v["persisted_position_reviews"])
        .map(|r| {
            select(
                r,
                &[
                    "position",
                    "binding",
                    "profile",
                    "cited",
                    "decision",
                    "covers_property_witness",
                    "compatible_review_turns",
                    "unresolved_evidence_numbers",
                    "provenance",
                ],
            )
        })
        .collect();
    row
}

fn next_step(outcome: &str) -> &'static str {
    match outcome {
        "retained in typed master" => {
            "compare the field to its independently exercised consumer cases"
        }
        "catalogue owner missing" | "catalogue owner ambiguous" => {
            "check the original declaration and peer-row assessment"
        }
        "typed value differs at cited occurrence" => {
            "resolve the recorded value against the cited source and expose the conflict"
        }
        "property requires independent interpretation" => {
            "grade the specific meaning and its prerequisites independently"
        }
        "unobservable acquisition to typed IR" => "locate the original acquisition receipts",
        "broad context to owner-specific claim unresolved" => {
            "supply independently attributable evidence in owner acquisition"
        }
        _ => "inspect the first unresolved interval and its cited turns",
    }
}

fn owner_view(row: &Value, history: &Value, ids: &[usize]) -> Value {
    let mut outcomes = BTreeMap::<&str, Vec<usize>>::new();
    for &i in ids {
        if let Some(key) = history["properties"][i]["outcome"].as_str() {
            outcomes.entry(key).or_default().push(i);
        }
    }
    let owners: Vec<_> = values(&row["owners"]).map(|o| {
        let mut blockers: BTreeMap<&str,Vec<&str>> = BTreeMap::new();
        for (s,v) in entries(&o["scopes"]) {
            if let Some(reason)=v["primary_blocker"].as_str() {
                blockers.entry(reason).or_default().push(s);
            }
        }
        let verified: Vec<_> = values(&history["verified_scope_artifacts"]).filter(|s|s["owner"]==o["id"]).map(|s| &s["scope"]).collect();
        json!({"id":o["id"],"operative":o["operative"],"gaps":o["gaps"],"scope_blockers":blockers,"verified":verified})
    }).collect();
    let unresolved: BTreeSet<_> = outcomes
        .keys()
        .filter(|&&key| key != "retained in typed master")
        .map(|key| next_step(key))
        .collect();
    json!({"owners":owners,"outcome_properties":outcomes,"next_prerequisites":unresolved})
}

fn totals(history: &Value) -> Value {
    let mut row = select(
        history,
        &[
            "master_manifest_sha256",
            "generated_manifest_sha256",
            "audit_sidecars_observed",
            "receipts_observed",
            "production_counts",
            "scope_status_counts",
            "outcomes",
            "observed_grid_cells",
            "plan_region_union",
            "plan_with_continuation_union",
            "output_only_joins",
            "verified_scope_artifacts",
            "shared_contract_consumers",
        ],
    );
    let mut stages = BTreeMap::<&str, usize>::new();
    let mut tokens = BTreeMap::<&str, u64>::new();
    for (_, turn) in entries(&history["turns"]) {
        *stages
            .entry(turn["stage"].as_str().unwrap_or("other"))
            .or_default() += 1;
        for key in ["prompt_tokens", "completion_tokens", "total_tokens"] {
            if let Some(n) = turn["usage"][key].as_u64() {
                *tokens.entry(key).or_default() += n;
            }
        }
    }
    row["requests_by_observed_stage"] = json!(stages);
    row["tokens_in_reported_usage"] = json!(tokens);
    let count = |predicate: &dyn Fn(&Value) -> bool| {
        values(&history["properties"])
            .filter(|r| predicate(r))
            .count()
    };
    let exposed = |r: &Value, k: &str| values(&r["delivery"][k]).next().is_some();
    let side = history["audit_sidecars_observed"] == true;
    let traffic = history["receipts_observed"] == true;
    row["stage_observations"] = json!({
        "reference_entering":count(&|_|true), "owner_joined":count(&|r|values(&r["joined"]).next().is_some()),
        "grid":side.then(||count(&|r| r["in_physical_cell"]==true)), "plan":side.then(||count(&|r| r["in_source_plan"]==true)),
        "graph_contains":count(&|r|values(&r["graph_evidence"]).next().is_some()),"owner_plan":side.then(||count(&|r|r["in_owner_plan"]==true)),
        "broad":traffic.then(||count(&|r|exposed(r,"broad"))),"owner_proposal":traffic.then(||count(&|r|exposed(r,"proposal"))),
        "owner_review":traffic.then(||count(&|r|exposed(r,"review"))),"component_equal":count(&|r|r["component_equal"]==true),
        "matched_records":entries(&history["reverse_records"]).filter(|(_,r)|values(&r["matched_reference_properties"]).next().is_some()).count(),
        "ungraded_records":entries(&history["reverse_records"]).filter(|(_,r)|values(&r["matched_reference_properties"]).next().is_none()).count(),
    });
    row
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [reference, coverage, directory, inputs @ ..] = args else {
        return Err("Usage: loss-publish REFERENCE COVERAGE DIRECTORY NAME=HISTORY...".into());
    };
    if inputs.is_empty() {
        return Err("Expected at least one history".into());
    }
    let reference_hash = sha(Path::new(reference))?;
    let reference = read(Path::new(reference))?;
    let coverage = read(Path::new(coverage))?;
    if coverage["source_sha256"] != reference["source_sha256"] {
        return Err("Coverage source differs".into());
    }
    let mut histories = BTreeMap::new();
    for input in inputs {
        let (name, path) = input.split_once('=').ok_or("Expected NAME=HISTORY")?;
        let history = read(Path::new(path))?;
        if history["reference_sha256"] != reference_hash
            || history["source_sha256"] != reference["source_sha256"]
            || values(&history["properties"]).count() != values(&reference["properties"]).count()
        {
            return Err(format!("Different source or property reference for {name}").into());
        }
        if histories.insert(name, history).is_some() {
            return Err(format!("Duplicate history {name}").into());
        }
    }
    let dir = Path::new(directory);
    fs::create_dir_all(dir)?;
    let names: Vec<_> = histories.keys().collect();
    let mut file = BufWriter::new(File::create(dir.join("properties.jsonl"))?);
    let mut by_owner = BTreeMap::<String, Vec<usize>>::new();
    for (i, p) in values(&reference["properties"]).enumerate() {
        by_owner
            .entry(p["declaration"].to_string())
            .or_default()
            .push(i);
        for h in histories.values() {
            if h["properties"][i]["property"].as_u64() != Some(i as u64) {
                return Err("Property order differs".into());
            }
        }
        let obs = groups(histories.values().map(|h| {
            properties(
                &h["properties"][i],
                h["audit_sidecars_observed"] == true,
                h["receipts_observed"] == true,
            )
        }));
        record(&mut file, &json!({"id":i,"source":p,"observations":obs}))?;
    }
    file.flush()?;
    let mut file = BufWriter::new(File::create(dir.join("owners.jsonl"))?);
    let first = histories.values().next().ok_or("Missing history")?;
    for (i, owner) in values(&first["owners"]).enumerate() {
        let src = &owner["source"];
        let ids = by_owner
            .get(&src["span"].to_string())
            .map_or(&[][..], Vec::as_slice);
        for h in histories.values() {
            if h["owners"][i]["source"] != *src {
                return Err("Owner occurrence order differs".into());
            }
        }
        record(
            &mut file,
            &json!({"source":src,"observations":groups(histories.values().map(|h|owner_view(&h["owners"][i],h,ids)))}),
        )?;
    }
    file.flush()?;
    let summaries: BTreeMap<_, _> = histories
        .iter()
        .map(|(name, h)| (*name, totals(h)))
        .collect();
    write(
        &dir.join("summary.json"),
        &json!({"source_sha256":text(&reference["source_sha256"])?,"reference_sha256":reference_hash,"history_order":names,"histories":summaries,
        "reference":select(&reference,&["source_bytes","physical_counts","witness_union","candidates","branch_occurrences"]),
        "coverage":select(&coverage,&["disjoint_byte_counts","physical","nonclaims","fields","sections"])}),
    )
}

/// Transpose the full physical inventory across histories. Unlike a count of
/// graphed bytes this also records original empty cells and absent receipts.
pub(super) fn material(args: &[String]) -> Result<()> {
    let [directory, inputs @ ..] = args else {
        return Err("Usage: loss-material DIRECTORY NAME=GRID...".into());
    };
    let mut grids = BTreeMap::new();
    for input in inputs {
        let (name, path) = input.split_once('=').ok_or("Expected NAME=GRID")?;
        if grids.insert(name, read(Path::new(path))?).is_some() {
            return Err("Duplicate history".into());
        }
    }
    let first = grids.values().next().ok_or("Provide at least one grid")?;
    let atoms = values(&first["atoms"]).count();
    if grids.values().any(|g| {
        g["reference_sha256"] != first["reference_sha256"]
            || g["source_sha256"] != first["source_sha256"]
            || values(&g["atoms"]).count() != atoms
    }) {
        return Err("Physical inventories differ".into());
    }
    let dir = Path::new(directory);
    fs::create_dir_all(dir)?;
    let mut output = BufWriter::new(File::create(dir.join("source-atoms.jsonl"))?);
    for (i, a) in values(&first["atoms"]).enumerate() {
        let base = select(
            a,
            &["span", "origin", "empty", "properties_witnessed_inside"],
        );
        if grids.values().any(|g| {
            select(
                &g["atoms"][i],
                &["span", "origin", "empty", "properties_witnessed_inside"],
            ) != base
        }) {
            return Err("Original atom order differs".into());
        }
        let observations = groups(grids.values().map(|g| {
            select(
                &g["atoms"][i],
                &["graph", "plan_overlap_bytes", "whole_atom_turns"],
            )
        }));
        record(
            &mut output,
            &json!({"source":base,"observations":observations}),
        )?;
    }
    output.flush()?;
    let counts: BTreeMap<_, _> = grids.iter().map(|(&k, g)| (k, &g["counts"])).collect();
    write(
        &dir.join("source-stages.json"),
        &json!({"source_sha256":first["source_sha256"],"reference_sha256":first["reference_sha256"],"atoms":atoms,
        "history_order":grids.keys().collect::<Vec<_>>(),"whole_atom_stage_counts":counts}),
    )
}

pub(super) fn named_inputs(inputs: &[String]) -> Result<BTreeMap<&str, Value>> {
    let mut reports = BTreeMap::new();
    for spec in inputs {
        let (name, path) = spec.split_once('=').ok_or("Expected NAME=INPUT")?;
        if reports.insert(name, read(Path::new(path))?).is_some() {
            return Err("Duplicate input name".into());
        }
    }
    if reports.is_empty() {
        return Err("Missing input reports".into());
    }
    Ok(reports)
}

pub(super) fn evidence(args: &[String]) -> Result<()> {
    let [kind, out, inputs @ ..] = args else {
        return Err(
            "Usage: loss-evidence wire|controls|examples|passage OUTPUT NAME=INPUT...".into(),
        );
    };
    let reports = named_inputs(inputs)?;
    let first = reports.values().next().ok_or("Empty report")?;
    if reports
        .values()
        .any(|r| r["source_sha256"] != first["source_sha256"])
    {
        return Err("Reports concern different documents".into());
    }
    let mut result = json!({"source_sha256":first["source_sha256"],"history_order":reports.keys().collect::<Vec<_>>()});
    match kind.as_str() {
        "controls" => {
            for section in [
                "catalogue",
                "advisory_dictionary",
                "reviewed_negative_controls",
            ] {
                let n = values(&first[section]).count();
                if reports.values().any(|r| {
                    r["reference_sha256"] != first["reference_sha256"]
                        || values(&r[section]).count() != n
                }) {
                    return Err("Control inventory changed".into());
                }
                let rows: Vec<_> = (0..n)
                    .map(|i| groups(reports.values().map(|r| r[section][i].clone())))
                    .collect();
                result[section] = json!(rows);
            }
            result["reference_sha256"] = first["reference_sha256"].clone();
            result["persisted_explicit_position_denials"] = groups(
                reports
                    .values()
                    .map(|r| r["persisted_explicit_position_denials"].clone()),
            );
        }
        "wire" | "examples" => {
            let (section, cost) = if kind == "wire" {
                ("owners", "failures")
            } else {
                ("examples", "counts")
            };
            let ids: BTreeSet<_> = reports
                .values()
                .flat_map(|r| entries(&r[section]).map(|(k, _)| k))
                .collect();
            for id in ids {
                result[section][id] = groups(reports.values().map(|r| r[section][id].clone()));
            }
            result[cost] = groups(reports.values().map(|r| r[cost].clone()));
        }
        "passage" => {
            if reports.values().any(|r| r["interval"] != first["interval"]) {
                return Err("Passage boundaries differ".into());
            }
            result["interval"] = first["interval"].clone();
            for key in [
                "enclosing_verified_original_nodes",
                "directly_citing_records",
                "transitive_dependents_only",
                "direct_plan_overlap",
                "including_continuations",
                "independent_properties",
            ] {
                result[key] = groups(reports.values().map(|r| r[key].clone()));
            }
        }
        _ => return Err("Expected wire, examples, passage or controls".into()),
    }
    write(Path::new(out), &result)
}

pub(super) fn supplement(args: &[String]) -> Result<()> {
    let [primary, extended, out, inputs @ ..] = args else {
        return Err("Usage: loss-supplement PRIMARY EXTENDED OUTPUT NAME=HISTORY...".into());
    };
    let hash = sha(Path::new(extended))?;
    let base = read(Path::new(primary))?;
    let ext = read(Path::new(extended))?;
    let reports = named_inputs(inputs)?;
    if base["source_sha256"] != ext["source_sha256"]
        || reports
            .values()
            .any(|r| r["reference_sha256"] != hash || r["source_sha256"] != ext["source_sha256"])
    {
        return Err("Supplement or history source differs".into());
    }
    let subject =
        |v: &Value| select(v, &["owner", "branch", "binding", "property", "expected"]).to_string();
    let mut original: BTreeMap<_, _> = values(&base["properties"])
        .enumerate()
        .map(|(i, p)| (subject(p), (i, p)))
        .collect();
    let mut rows = Vec::new();
    for (i, p) in values(&ext["properties"]).enumerate() {
        let old = original.remove(&subject(p));
        if old.is_some_and(|(_, q)| p == q) {
            continue;
        }
        let observations = groups(reports.values().map(|h| {
            properties(
                &h["properties"][i],
                h["audit_sidecars_observed"] == true,
                h["receipts_observed"] == true,
            )
        }));
        rows.push(json!({"supplement_index":i,"primary_index":old.map(|(i,_)|i),"source":p,"observations":observations}));
    }
    if !original.is_empty() {
        return Err("Supplement removed primary reference claims".into());
    }
    write(
        Path::new(out),
        &json!({"source_sha256":ext["source_sha256"],"reference_sha256":hash,"history_order":reports.keys().collect::<Vec<_>>(),
        "primary_properties":values(&base["properties"]).count(),"extended_properties":values(&ext["properties"]).count(),"new_or_extended_witnesses":rows}),
    )
}
