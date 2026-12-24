// SPDX-License-Identifier: Apache-2.0

use super::{
    field_history::verified_scopes,
    fixtures::{Result, inventory, read, sha},
    metrics::{sha_bytes, text},
    typed_codegen::{audit_package, semantic_summary, source_vectors},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

fn definitions(source: &str, pattern: &str, boundary: bool) -> usize {
    source
        .match_indices(pattern)
        .filter(|(index, _)| {
            if !boundary {
                return true;
            }
            let end = index + pattern.len();
            source
                .as_bytes()
                .get(end)
                .is_none_or(|byte| !byte.is_ascii_alphanumeric() && *byte != b'_')
        })
        .count()
}

fn api_metrics(batch: &Path, report: &Value) -> Result<Value> {
    let entry = &report["cargo_crate"];
    let Some(path) = entry["path"].as_str() else {
        return Ok(json!({"source_bytes":0,"test_bytes":0,"status":entry["status"]}));
    };
    let library = batch.join(path);
    let mut source = String::new();
    let mut source_bytes = 0;
    for name in inventory(&library.join("src"))?
        .keys()
        .filter(|name| name.ends_with(".rs"))
    {
        let text = fs::read_to_string(library.join("src").join(name))?;
        source_bytes += text.len();
        source.push_str(&text);
        source.push('\n');
    }
    let test_bytes = inventory(&library.join("tests"))?
        .keys()
        .try_fold(0_u64, |size, name| {
            Ok::<_, std::io::Error>(size + fs::metadata(library.join("tests").join(name))?.len())
        })?;
    let mut counts = BTreeMap::new();
    for (name, pattern, boundary) in [
        ("integer", "pub struct Integer(", false),
        ("decimal", "pub struct Decimal(", false),
        ("unsigned_integer", "pub struct UnsignedInteger(", false),
        ("text_ending", "const ENDING:", false),
        ("directional_request", "pub struct Request", true),
        ("directional_response", "pub struct Response", true),
        ("packet_header", "struct Header", true),
    ] {
        counts.insert(name, definitions(&source, pattern, boundary));
    }
    counts.insert(
        "header_insertions",
        source
            .match_indices("insert(&mut ")
            .filter(|(index, _)| {
                index
                    .checked_sub(1)
                    .and_then(|offset| source.as_bytes().get(offset))
                    .is_none_or(|byte| !byte.is_ascii_alphanumeric() && *byte != b'_')
            })
            .count(),
    );
    Ok(
        json!({"status":entry["status"],"source_bytes":source_bytes,"test_bytes":test_bytes,"definition_counts":counts,
        "source_vector_uses":source_vectors(report)?.len(),"verified_scopes":verified_scopes(report).len(),"package":entry["path"]}),
    )
}

pub(super) fn summarize(case: &Path, mut reports: Vec<Value>) -> Result<Value> {
    let master = case.join("master/manifest.json");
    let mut summary = json!({"master_sha256":sha(&master)?,"input_inventory_sha256":sha(&case.join("input-hashes.json"))?});
    let mut manifests = Vec::new();
    for (index, side) in ["baseline", "candidate"].into_iter().enumerate() {
        let report = &mut reports[index];
        report["output_inventory_sha256"] =
            json!(sha(&case.join(format!("{side}-output-hashes.json")))?);
        if let Some(seconds) = report["seconds"].as_f64() {
            report["seconds"] = json!((seconds * 1000.0).round() / 1000.0);
        }
        report
            .as_object_mut()
            .ok_or("Missing matrix report object")?
            .remove("counts");
        if report["exit"] == 0 {
            let folder = case.join(side);
            let manifest = read(&folder.join("manifest.json"))?;
            let metrics = api_metrics(&folder, &manifest)?;
            report
                .as_object_mut()
                .unwrap()
                .extend(metrics.as_object().unwrap().clone());
            manifests.push(manifest);
        }
        summary[side] = report.clone();
    }
    if reports[0]["exit"] != 0 {
        return Ok(summary);
    }
    let [old, new] = manifests.as_slice() else {
        return Err("Both saved-master generation runs are required".into());
    };
    let original = semantic_summary(old)?;
    let scopes = verified_scopes(new);
    if original != semantic_summary(new)?
        || verified_scopes(old) != scopes
        || !source_vectors(old)?.is_subset(&source_vectors(new)?)
    {
        return Err("Semantic readiness, verified scope or original source vector changed".into());
    }
    if let Some(package) = reports[1]["package"].as_str() {
        summary["source_provenance_audit"] =
            audit_package(&case.join("candidate").join(package), &master, new)?;
    }
    summary["counts"] = new["counts"].clone();
    summary["semantic_projection_sha256"] = json!(sha_bytes(&serde_json::to_vec(&original)?)?);
    let mut verified = Vec::new();
    for (entity, scope) in scopes {
        let selector = if let Some(entity) = entity.as_ref() {
            new["messages"][entity]["wire_selector"].clone()
        } else {
            Value::Null
        };
        verified.push(json!({"entity":entity,"selector":selector,"scope":scope}));
    }
    summary["verified"] = json!(verified);
    Ok(summary)
}

pub(super) fn archived(args: &[String]) -> Result<()> {
    let [cases, previous] = args else {
        return Err("Usage: historical-corpus CASES ARCHIVED_SUMMARY".into());
    };
    let archived = read(Path::new(previous))?;
    let cases = Path::new(cases);
    let mut results = BTreeMap::new();
    let known = archived["cases"]
        .as_object()
        .ok_or("Missing original matrix cases")?;
    for (name, entry) in known {
        let case = cases.join(name);
        let saved = read(&case.join("input-hashes.json"))?;
        if saved != json!(inventory(&case.join("master"))?) {
            return Err(format!("Master files changed for {name}").into());
        }
        let mut reports = Vec::new();
        for side in ["baseline", "candidate"] {
            let folder = case.join(side);
            let output = if folder.is_dir() {
                inventory(&folder)?
            } else {
                BTreeMap::new()
            };
            if json!(output) != read(&case.join(format!("{side}-output-hashes.json")))? {
                return Err(format!("Published output inventory differs at {name}/{side}").into());
            }
            let mut stats = json!({"exit":entry[side]["exit"],"seconds":entry[side]["seconds"],"output_files":output.len()});
            if entry[side]["exit"] != 0 {
                let log = fs::read_to_string(case.join(format!("{side}.log")))?;
                stats["diagnostic"] = json!(log.trim_end().lines().last().unwrap_or_default());
                if text(&stats["diagnostic"])? != entry[side]["diagnostic"] {
                    return Err(
                        format!("Original rejected input diagnostic differs for {name}").into(),
                    );
                }
            }
            reports.push(stats);
        }
        if reports[0]["exit"] != reports[1]["exit"] {
            return Err(format!("Generation exits differ for {name}").into());
        }
        results.insert(name, summarize(&case, reports)?);
    }
    println!(
        "{}",
        serde_json::to_string_pretty(
            &json!({"executables_sha256":archived["executables_sha256"],"cases":results})
        )?
    );
    Ok(())
}
