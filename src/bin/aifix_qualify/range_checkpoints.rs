// SPDX-License-Identifier: Apache-2.0

//! Reconcile exact checkpoint comparisons after a new documented property.
// All earlier IR members and generated Rust and tests must still agree.
use super::{
    field_history::{master_folder, verified_scopes},
    fixtures::{Result, read, sha, write},
    loss_records::Records,
    loss_reference::Reference,
    metrics::{entries, load_master, sha_bytes, values},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

fn check(dir: &Path, reference: &Reference, field_properties: bool) -> Result<Value> {
    let baseline = dir.join("baseline");
    let candidate = dir.join("candidate");
    let a = read(&baseline.join("audit.json.semantic-ir.json"))?;
    let b = read(&candidate.join("audit.json.semantic-ir.json"))?;
    let collection = load_master(&master_folder(&candidate)?)?;
    if collection.ir != b || load_master(&master_folder(&baseline)?)?.ir != a {
        return Err("Saved IR differs from master".into());
    }
    let mut rebuilt = b.clone();
    let mut added = BTreeMap::new();
    let mut admitted_evidence = BTreeSet::new();
    let typed = Records::new(&b, &collection.source);
    if sha_bytes(collection.source.as_bytes())? != reference.source_sha256 {
        return Err("Checkpoint source differs from the reference".into());
    }
    for (id, new) in entries(&b["message_semantics"]) {
        if a["message_semantics"].get(id).is_some() {
            continue;
        }
        let fact = &new["finding"]["fact"];
        let is_property = fact["kind"] == "documented_field_property";
        if (fact["kind"] != "documented_integer_interval" && !(field_properties && is_property))
            || new["finding"]["status"] != "structural"
        {
            return Err(format!("Unreviewed addition {id}").into());
        }
        let mut supported = Vec::new();
        for (i, p) in reference
            .properties
            .iter()
            .enumerate()
            .filter(|(_, p)| is_property || p.subject.property == "range")
        {
            let Some(d) = p.declaration else {
                continue;
            };
            let owners = typed.owners(d, &p.subject.owner);
            if typed.matches(p, &owners).supported.contains(id) {
                supported.push(i);
            }
        }
        if supported.is_empty() || (!is_property && supported.len() != 1) {
            return Err(format!("Missing or ambiguous independent source witness for {id}").into());
        }
        admitted_evidence.extend(values(&new["evidence"]).filter_map(Value::as_str));
        let mut delta = json!({"reference_property":supported[0],"fact":fact,"evidence":new["evidence"],"requires":new["requires"]});
        if is_property {
            delta["all_supported_reference_properties"] = json!(supported);
        }
        added.insert(id, delta);
        rebuilt["message_semantics"]
            .as_object_mut()
            .ok_or("Missing semantics")?
            .remove(id);
    }
    if !added.is_empty() {
        let required = if added
            .values()
            .any(|a| a["fact"]["kind"] == "documented_field_property")
        {
            24
        } else {
            23
        };
        if b["schema_version"] != required {
            return Err("Wrong documented property schema".into());
        }
        rebuilt["schema_version"] = a["schema_version"].clone();
    }
    let mut removed_evidence = Vec::new();
    if field_properties {
        let original: BTreeSet<_> = values(&a["graph"]["nodes"])
            .filter_map(|n| n["id"].as_str())
            .collect();
        rebuilt["graph"]["nodes"]
            .as_array_mut()
            .ok_or("Missing source graph")?
            .retain(|n| {
                let id = n["id"].as_str().unwrap_or_default();
                if !original.contains(id)
                    && n["kind"] == "evidence"
                    && admitted_evidence.contains(id)
                    && typed.evidence.contains_key(id)
                {
                    removed_evidence.push(id.to_owned());
                    false
                } else {
                    true
                }
            });
    }
    if a != rebuilt {
        return Err("An earlier IR fact, dependency, review or graph node changed".into());
    }
    let before = read(&baseline.join("generated/manifest.json"))?;
    let after = read(&candidate.join("generated/manifest.json"))?;
    if verified_scopes(&before) != verified_scopes(&after) {
        return Err("Verified scope set changed".into());
    }
    let mut counts = before["counts"].clone();
    for key in ["typed_semantic_records", "structural_facts"] {
        if !added.is_empty() {
            counts[key] =
                json!(counts[key].as_u64().ok_or("Missing record count")? + added.len() as u64);
        }
    }
    if counts != after["counts"] {
        return Err("Unexpected downstream count change".into());
    }
    let files = |root: &Path, report: &Value| -> Result<BTreeMap<String, String>> {
        let Some(_) = report["cargo_crate"]["path"].as_str() else {
            return Ok(BTreeMap::new());
        };
        super::production_history::crate_files(&root.join("generated").canonicalize()?, report)
    };
    let old_files = files(&baseline, &before)?;
    let new_files = files(&candidate, &after)?;
    let changed: Vec<_> = old_files
        .keys()
        .chain(new_files.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|k| old_files.get(*k) != new_files.get(*k))
        .collect();
    if changed
        .iter()
        .any(|k| !matches!(k.as_str(), "README.md" | "generation.json"))
    {
        return Err(format!("Unexpected generated file difference {changed:?}").into());
    }
    let sidecars = |root: &Path| -> Result<_> {
        let mut out = BTreeMap::new();
        for file in std::fs::read_dir(root)? {
            let file = file?;
            if file.file_name().to_string_lossy().contains(".checkpoint.") {
                out.insert(file.file_name(), sha(&file.path())?);
            }
        }
        Ok(out)
    };
    let inputs = sidecars(&baseline)?;
    if inputs.is_empty() || inputs != sidecars(&candidate)? {
        return Err("Checkpoint sidecars differ".into());
    }
    let mut result = json!({"added":added,"old_schema":a["schema_version"],"new_schema":b["schema_version"],"matching_input_sidecars":inputs.len(),
    "verified_scopes":verified_scopes(&after),"identical_rust_members":new_files.keys().filter(|k|k.ends_with(".rs")).count(),"changed_package_metadata":changed
    });
    if field_properties {
        result["added_original_evidence"] = json!(removed_evidence);
    }
    Ok(result)
}
pub(super) fn execute(args: &[String]) -> Result<()> {
    let [matrix, reference, out, flags @ ..] = args else {
        return Err(
            "Usage: range-checkpoints MATRIX_DIRECTORY REFERENCE OUTPUT [--field-properties]"
                .into(),
        );
    };
    let field_properties = match flags {
        [] => false,
        [flag] if flag == "--field-properties" => true,
        _ => return Err("Expected optional --field-properties".into()),
    };
    let root = Path::new(matrix);
    let meta = read(&root.join("results.json"))?;
    let reference: Reference = serde_json::from_value(read(Path::new(reference))?)?;
    let mut cases = BTreeMap::new();
    let mut errors = BTreeMap::new();
    for (id, result) in entries(&meta) {
        if !id.bytes().all(|b| b.is_ascii_hexdigit()) || id.len() != 64 {
            return Err("Malformed checkpoint id".into());
        }
        match check(&root.join(id), &reference, field_properties) {
            Ok(mut v) => {
                v["strict_comparison"] = if result["error"].is_null() {
                    json!("identical")
                } else {
                    result["error"].clone()
                };
                cases.insert(id, v);
            }
            Err(e) => {
                errors.insert(id, e.to_string());
            }
        }
    }
    if cases.is_empty() && errors.is_empty() {
        return Err("No checkpoints".into());
    }
    write(Path::new(out), &json!({"cases":cases,"errors":errors}))?;
    if !errors.is_empty() {
        return Err(format!("{} unqualified checkpoint differences", errors.len()).into());
    }
    Ok(())
}
