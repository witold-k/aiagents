// SPDX-License-Identifier: Apache-2.0

//! Independent standalone checks for original field property records, using
//! a consistently changed IR and component rather than a stale component hash.

use super::{
    field_history::master_folder,
    fixtures::{Result, document, inventory, output_directory, read, run, sha, write},
    loss_records::Records,
    loss_reference::Reference,
    metrics::{entries, load_master, values},
    range_publication::forge_collection,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

fn partials(ir: &Value) -> BTreeMap<&str, &Value> {
    entries(&ir["message_semantics"])
        .filter(|(_, r)| r["finding"]["fact"]["kind"] == "documented_field_property")
        .map(|(id, r)| (id.as_str(), r))
        .collect()
}

fn generate(reader: &str, master: &Path, output: &Path, log: &Path) -> Result<i32> {
    run(
        Command::new(reader)
            .arg("--generate-from-json")
            .arg(master.join("manifest.json"))
            .arg("--output")
            .arg(output),
        log,
    )
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [reference, folder, ir_path, reader, out] = args else {
        return Err("Usage: field-property-readers REFERENCE DOCUMENT IR READER OUTPUT".into());
    };
    let folder = Path::new(folder);
    let source = document(folder)?;
    let dir = output_directory(Path::new(out))?;
    let reference: Reference = serde_json::from_value(read(Path::new(reference))?)?;
    let root = master_folder(folder)?;
    let master = load_master(&root)?;
    let raw = read(Path::new(ir_path))?;
    if raw != master.ir || sha(&source)? != reference.source_sha256 {
        return Err("Mismatched original source, raw IR or JSON master".into());
    }
    let typed = Records::new(&raw, &master.source);
    let published = partials(&raw);
    if published.is_empty() {
        return Err("No independent field properties reached this master".into());
    }
    let from_ir = dir.join("from-ir");
    if run(
        Command::new(reader)
            .arg("--batch-json")
            .arg(&source)
            .arg(ir_path)
            .arg(&from_ir),
        &dir.join("from-ir.log"),
    )? != 0
        || load_master(&from_ir)?.ir != raw
    {
        return Err("Standalone IR reader lost or changed independent properties".into());
    }
    for (name, parent) in [("raw", &root), ("republished", &from_ir)] {
        if generate(
            reader,
            parent,
            &dir.join(name),
            &dir.join(format!("{name}.log")),
        )? != 0
        {
            return Err(format!("Standalone JSON reader rejected {name}").into());
        }
    }
    if inventory(&dir.join("raw"))? != inventory(&dir.join("republished"))? {
        return Err("Standalone readers produced different packages".into());
    }
    let mut matched = BTreeMap::new();
    for (id, property) in &published {
        let ids = reference
            .properties
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let owners = p
                    .declaration
                    .map_or_else(Vec::new, |s| typed.owners(s, &p.subject.owner));
                typed
                    .matches(p, &owners)
                    .supported
                    .iter()
                    .any(|r| r == id)
                    .then_some(i)
            })
            .collect::<Vec<_>>();
        matched.insert(*id, json!({"reference_properties":ids,"record":property}));
    }
    let mut cases = BTreeMap::new();
    for (id, r) in published {
        let fact = &r["finding"]["fact"];
        let property = fact["property"]["kind"]
            .as_str()
            .ok_or("Missing property kind")?;
        let owner = fact["message"].as_str().ok_or("Missing property owner")?;
        let label = format!("{property}-{}", cases.len());
        let target = dir.join(&label);
        fs::create_dir(&target)?;
        let other_proof = typed
            .evidence
            .keys()
            .find(|e| !values(&r["evidence"]).any(|p| p.as_str() == Some(**e)))
            .ok_or("Missing distinct original proof")?;
        let mut changes = vec![
            ("foreign-evidence", "/evidence", json!([other_proof])),
            ("dropped-authority", "/requires", json!([owner])),
            (
                "changed-assurance",
                "/finding/status",
                json!("model_supported"),
            ),
        ];
        if let Some(other_owner) = entries(&raw["message_semantics"])
            .filter_map(|(_, record)| {
                let fact = &record["finding"]["fact"];
                (fact["kind"] == "operative_definition")
                    .then(|| fact["message"].as_str())
                    .flatten()
            })
            .find(|other| *other != owner)
        {
            changes.push(("changed-owner", "/finding/fact/message", json!(other_owner)));
        }
        let binding = match fact["binding"]["kind"].as_str() {
            Some("position") => {
                json!({"kind":"position","index": fact["binding"]["index"].as_u64().unwrap_or(0)+1})
            }
            Some("key") => {
                json!({"kind":"key","name":format!("{}Peer",fact["binding"]["name"].as_str().unwrap_or("")),"separator":"="})
            }
            Some("indexed_key") => {
                let mut next = fact["binding"].clone();
                let prefix = next["prefix"].as_str().ok_or("Missing indexed prefix")?;
                next["prefix"] = json!(format!("{prefix}Peer"));
                changes.push((
                    "changed-first-index",
                    "/finding/fact/binding/domain/minimum",
                    json!(
                        fact["binding"]["domain"]["minimum"]
                            .as_u64()
                            .ok_or("Missing indexed lower bound")?
                            .saturating_add(1)
                    ),
                ));
                next
            }
            Some("payload") => json!({"kind":"position","index":0}),
            _ => return Err(format!("Unrecognized field binding for {id}").into()),
        };
        changes.push(("changed-binding", "/finding/fact/binding", binding));
        if fact["when"].is_string() {
            changes.push(("dropped-condition", "/finding/fact/when", Value::Null));
            changes.push((
                "transplanted-condition",
                "/finding/fact/when",
                json!(other_proof),
            ));
        }
        match property {
            "unit" => changes.push((
                "changed-unit",
                "/finding/fact/property/unit",
                json!("unrelated unit"),
            )),
            "value_type" => {
                let other = if fact["property"]["value"]["kind"] == "logical_text" {
                    "logical_integer"
                } else {
                    "logical_text"
                };
                changes.push((
                    "changed-type",
                    "/finding/fact/property/value",
                    json!({"kind":other}),
                ));
            }
            "primitive_type" => {
                let other = if fact["property"]["value"] == "text" {
                    "integer"
                } else {
                    "text"
                };
                changes.push(("changed-type", "/finding/fact/property/value", json!(other)));
            }
            "integer_interval" => {
                changes.push((
                    "changed-bound",
                    "/finding/fact/property/minimum",
                    json!(
                        fact["property"]["minimum"]
                            .as_i64()
                            .unwrap_or(0)
                            .saturating_sub(1)
                    ),
                ));
            }
            "literal_domain" => changes.push((
                "changed-literals",
                "/finding/fact/property/values",
                json!(["unrelatedLiteral"]),
            )),
            "binding" => {}
            _ => return Err(format!("Unrecognized field property for {id}").into()),
        }
        let mut negative = BTreeMap::new();
        for (name, path, value) in changes {
            let mut mutated = raw.clone();
            *mutated["message_semantics"][id]
                .pointer_mut(path)
                .ok_or("Missing selected mutation location")? = value;
            let file = target.join(format!("{name}.json"));
            write(&file, &mutated)?;
            let raw_log = target.join(format!("{name}-ir.log"));
            let ir_exit = run(
                Command::new(reader)
                    .arg("--batch-json")
                    .arg(&source)
                    .arg(&file)
                    .arg(target.join(format!("{name}-ir"))),
                &raw_log,
            )?;
            let collection = target.join(format!("{name}-master"));
            forge_collection(&root, &collection, &mutated, id)?;
            let master_log = target.join(format!("{name}-master.log"));
            let master_exit = generate(
                reader,
                &collection,
                &target.join(format!("{name}-generated")),
                &master_log,
            )?;
            if ir_exit == 0 || master_exit == 0 || fs::read(&raw_log)? != fs::read(&master_log)? {
                return Err(format!(
                    "Readers unexpectedly accepted or disagreed about {id}/{name}"
                )
                .into());
            }
            negative.insert(
                name,
                json!({"raw_ir_exit":ir_exit,"json_master_exit":master_exit}),
            );
        }
        cases.insert(id, negative);
    }
    write(
        &dir.join("results.json"),
        &json!({"source_sha256":reference.source_sha256,
            "reader_sha256":sha(Path::new(reader))?,
            "matching_publication_sha256":sha(&dir.join("raw/manifest.json"))?,
            "component_independent_properties":matched,"negative_reader_cases":cases
        }),
    )
}
