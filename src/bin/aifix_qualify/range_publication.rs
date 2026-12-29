// SPDX-License-Identifier: Apache-2.0

//! Verify an original integer interval through both public readers. Test the
//! partial record separately from the independently inferred parameter domain.
use super::{
    field_history::master_folder,
    fixtures::{Result, copy_tree, document, output_directory, read, run, sha, write},
    loss_records::{Records, binding, covers},
    loss_reference::Reference,
    metrics::{entries, load_master, sha_bytes, text, values},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path, process::Command};

pub(super) fn forge_collection(
    master: &Path,
    destination: &Path,
    forged: &Value,
    id: &str,
) -> Result<()> {
    copy_tree(master, destination)?;
    let root = destination.canonicalize()?;
    let manifest = read(&root.join("manifest.json"))?;
    let member = |name: &Value| -> Result<std::path::PathBuf> {
        let path = root.join(text(name)?).canonicalize()?;
        if !path.starts_with(&root) {
            return Err("Snapshot member is outside the copied collection".into());
        }
        Ok(path)
    };
    write(&member(&manifest["semantic_ir"])?, forged)?;
    let mut mirrored = 0;
    for (_, name) in entries(&manifest["messages"]) {
        let path = member(name)?;
        let mut component = read(&path)?;
        if let Some(record) = component["message_semantics"].get_mut(id) {
            *record = forged["message_semantics"][id].clone();
            write(&path, &component)?;
            mirrored += 1;
        }
    }
    if mirrored == 0 {
        return Err("Interval absent from every copied component".into());
    }
    Ok(())
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [reference, folder, ir_path, reader, owner, key, out] = args else {
        return Err(
            "Usage: range-publication REFERENCE DOCUMENT IR READER OWNER KEY OUTPUT".into(),
        );
    };
    let folder = Path::new(folder);
    let source = document(folder)?;
    let dir = output_directory(Path::new(out))?;
    let reference: Reference = serde_json::from_value(read(Path::new(reference))?)?;
    let mut properties = reference.properties.iter().filter(|p| {
        p.subject.owner == *owner
            && p.subject.branch == "-"
            && p.subject.binding == *key
            && p.subject.property == "range"
    });
    let p = properties.next().ok_or("Missing source interval")?;
    if properties.next().is_some() {
        return Err("Ambiguous source interval".into());
    }
    let (a, b) = p
        .subject
        .expected
        .split_once("..")
        .ok_or("Expected integer interval")?;
    let (low, high) = (a.parse::<i64>()?, b.parse::<i64>()?);
    let master = master_folder(folder)?;
    let loaded = load_master(&master)?;
    let raw = read(Path::new(ir_path))?;
    if loaded.ir != raw
        || sha(&source)? != reference.source_sha256
        || sha_bytes(loaded.source.as_bytes())? != reference.source_sha256
    {
        return Err("Source or collection differs from original IR".into());
    }
    let typed = Records::new(&raw, &loaded.source);
    let owners = typed.owners(p.declaration.ok_or("Missing source declaration")?, owner);
    let [entity] = owners.as_slice() else {
        return Err("Expected one source-joined owner".into());
    };
    let subject = format!("message_semantic:{entity}");
    let candidates: Vec<_> = entries(typed.records)
        .filter(|(_, r)| {
            let f = &r["finding"]["fact"];
            let parameter =
                &typed.records[f["parameter"].as_str().unwrap_or("")]["finding"]["fact"];
            f["kind"] == "documented_integer_interval"
                && parameter["message"] == subject
                && binding(parameter).as_ref() == Some(key)
        })
        .collect();
    let [(id, rec)] = candidates.as_slice() else {
        return Err(format!(
            "Expected one published interval for {owner}/{key}, found {}",
            candidates.len()
        )
        .into());
    };
    let fact = &rec["finding"]["fact"];
    if fact["minimum"] != low
        || fact["maximum"] != high
        || rec["finding"]["status"] != "structural"
        || !p
            .witnesses
            .iter()
            .any(|w| typed.cited(rec).iter().any(|s| covers(*s, *w)))
    {
        return Err("Wrong interval values, assurance or original cell".into());
    }
    let index = read(&master.join("manifest.json"))?;
    let component = read(&master.join(text(&index["messages"][entity])?))?;
    if component["message_semantics"][id] != **rec {
        return Err("Component interval differs".into());
    }
    let parameter = text(&fact["parameter"])?;
    let other = entries(typed.records)
        .find(|(k, r)| k.as_str() != parameter && r["finding"]["fact"]["kind"] == "parameter")
        .ok_or("Need an independent wrong parameter control")?
        .0;
    let other_evidence = typed
        .evidence
        .iter()
        .find(|(_, s)| p.witnesses.iter().all(|w| !covers(**s, *w)))
        .ok_or("Need distinct original evidence")?
        .0;
    let rebuilt = dir.join("from-ir");
    if run(
        Command::new(reader)
            .arg("--batch-json")
            .arg(&source)
            .arg(ir_path)
            .arg(&rebuilt),
        &dir.join("ir.log"),
    )? != 0
        || load_master(&rebuilt)?.ir != raw
    {
        return Err("Public IR reader lost or rejected interval".into());
    }
    let mut manifests = BTreeMap::new();
    for (name, collection) in [("saved", &master), ("republished", &rebuilt)] {
        let output = dir.join(name);
        if run(
            Command::new(reader)
                .arg("--generate-from-json")
                .arg(collection.join("manifest.json"))
                .arg("--output")
                .arg(&output),
            &dir.join(format!("{name}.log")),
        )? != 0
        {
            return Err(format!("Public master reader rejected {name}").into());
        }
        let report = read(&output.join("manifest.json"))?;
        manifests.insert(
            name,
            json!({"counts":report["counts"],"sha256":sha(&output.join("manifest.json"))?}),
        );
    }
    let mut rejected = BTreeMap::new();
    let mut master_rejections = BTreeMap::new();
    for (name, path, value) in [
        (
            "wrong_minimum",
            "/finding/fact/minimum",
            json!(
                low.checked_sub(1)
                    .or_else(|| low.checked_add(1))
                    .ok_or("Cannot change minimum")?
            ),
        ),
        (
            "wrong_maximum",
            "/finding/fact/maximum",
            json!(
                high.checked_add(1)
                    .or_else(|| high.checked_sub(1))
                    .ok_or("Cannot change maximum")?
            ),
        ),
        ("wrong_parameter", "/finding/fact/parameter", json!(other)),
        ("neighboring_evidence", "/evidence", json!([other_evidence])),
        ("missing_dependency", "/requires", json!([subject])),
    ] {
        let mut forged = raw.clone();
        *forged["message_semantics"][id]
            .pointer_mut(path)
            .ok_or("Missing forged property")? = value;
        let input = dir.join(format!("{name}.json"));
        write(&input, &forged)?;
        let exit = run(
            Command::new(reader)
                .arg("--batch-json")
                .arg(&source)
                .arg(input)
                .arg(dir.join(name)),
            &dir.join(format!("{name}.log")),
        )?;
        if exit == 0 {
            return Err(format!("Public reader accepted {name}").into());
        }
        let collection = dir.join(format!("{name}-collection"));
        forge_collection(&master, &collection, &forged, id)?;
        let log = dir.join(format!("{name}-master.log"));
        let master_exit = run(
            Command::new(reader)
                .arg("--generate-from-json")
                .arg(collection.join("manifest.json"))
                .arg("--output")
                .arg(dir.join(format!("{name}-generated"))),
            &log,
        )?;
        if master_exit == 0 || fs::read(&log)? != fs::read(dir.join(format!("{name}.log")))? {
            return Err(
                format!("Master and IR did not reject {name} with the same diagnostic").into(),
            );
        }
        rejected.insert(name, exit);
        master_rejections.insert(name, master_exit);
    }
    write(
        &dir.join("results.json"),
        &json!({"source_sha256":reference.source_sha256,"owner":owner,"key":key,"definition":p.witnesses,"source_interval":[low,high],
        "record":id,"record_evidence":rec["evidence"],"parameter":parameter,"parameter_domain":typed.records[parameter]["finding"]["fact"]["value"],
        "requires":values(&rec["requires"]).collect::<Vec<_>>(),"reader_sha256":sha(Path::new(reader))?,"schema":raw["schema_version"],"readers":manifests,"forgeries_rejected":rejected,"mirrored_master_forgeries_rejected":master_rejections}),
    )
}
