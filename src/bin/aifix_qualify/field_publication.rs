// SPDX-License-Identifier: Apache-2.0

//! Independent reference for the narrow Revision F field-context change.
use super::{
    fixtures::{Result, copy_tree, inventory, output_directory, read, run, sha, write},
    metrics::{entries, integer, sha_bytes, text},
    revf_oracle::SOURCE,
    structural_publication::check,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path},
    process::Command,
};

pub(super) const OWNER: &str = "entity:120709";
const SUBJECT: &str = "message_semantic:entity:120709";
const ISSUE: &str = "message_semantic:entity:120709:source_field_context_issue";

fn bare_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!(parts.next(), Some(Component::Normal(_)))
        && parts.next().is_none()
        && !name.contains('/')
}

pub(super) fn collection(root: &Path) -> Result<Value> {
    let path = root.join("manifest.json");
    let mut manifest = read(&path)?;
    let (snapshot, _) = text(&manifest["semantic_ir"])?
        .split_once('/')
        .ok_or("Missing snapshot")?;
    let snapshot = snapshot.to_owned();
    check(bare_name(&snapshot), "invalid snapshot name")?;
    check(
        sha(&path)? == sha(&root.join(format!("{snapshot}.manifest.json")))?,
        "snapshot manifest alias",
    )?;
    let prefix = format!("{snapshot}/");
    let mut names = BTreeSet::new();
    let mut member = |value: &mut Value| -> Result<()> {
        let name = text(value)?
            .strip_prefix(&prefix)
            .ok_or("Mixed snapshot paths")?
            .to_owned();
        check(
            bare_name(&name) && names.insert(name.clone()),
            "invalid or duplicate member",
        )?;
        *value = json!(name);
        Ok(())
    };
    member(&mut manifest["semantic_ir"])?;
    member(&mut manifest["source"])?;
    for path in manifest["messages"]
        .as_object_mut()
        .ok_or("Missing owner components")?
        .values_mut()
    {
        member(path)?;
    }
    let dir = root.join(snapshot);
    check(
        inventory(&dir)?.into_keys().collect::<BTreeSet<_>>() == names,
        "snapshot file membership",
    )?;
    Ok(
        json!({"manifest":manifest,"embedded_source_bytes_sha256":sha(&dir.join(text(&manifest["source"])?) )?}),
    )
}

pub(super) fn check_delta(source: &str, old: &Value, new: &Value, gains: &[&String]) -> Result<()> {
    let records = &old["message_semantics"];
    let unit = format!("{SUBJECT}:source_field_unit:time");
    let payload = format!("{SUBJECT}:payload_issue");
    let operative = format!("{SUBJECT}:operative");
    let eligible = sha_bytes(source.as_bytes())? == SOURCE
        && records[&unit]["finding"]["fact"]["kind"] == "documented_field_unit"
        && records[&operative]["finding"]["fact"]["kind"] == "operative_definition"
        && records[&payload]["finding"]["status"] == "unknown";
    if !eligible {
        return check(
            old == new,
            "changed IR without the field reference prerequisites",
        );
    }
    check(
        gains.len() == 1 && gains[0] == ISSUE,
        "missing or unexpected field-context record",
    )?;
    check(
        &source[120709..120710] == "w"
            && source[121243..121789].contains("time (GPS seconds)")
            && source[121807..121957]
                .contains("mandatory if Doppler compensation is to be applied")
            && source[121975..122584].contains("all following values must also be omitted"),
        "reference clauses",
    )?;
    let row = &new["message_semantics"][ISSUE];
    let expected_evidence = json!([
        "evidence:120689:121799",
        "evidence:120709:120710",
        "evidence:121243:121789",
        "evidence:121807:121957",
        "evidence:121975:122584"
    ]);
    check(
        row["evidence"] == expected_evidence
            && row["requires"] == json!([SUBJECT, operative, payload, unit])
            && row["finding"]
                == json!({"status":"unknown","issue":"These continuation cells lie within both the declaration span and the span of a cell cited for a documented field quantity. Their applicability to individual outgoing fields remains unresolved."}),
        "field-context witnesses, dependencies or assurance",
    )?;
    let mut restored = new.clone();
    check(
        matches!(old["schema_version"].as_u64(), Some(17 | 19)) && new["schema_version"] == 20,
        "field-context schema version",
    )?;
    restored["schema_version"] = old["schema_version"].clone();
    restored["message_semantics"]
        .as_object_mut()
        .ok_or("Missing records")?
        .remove(ISSUE);
    check(&restored == old, "unrelated IR change")
}

fn surface(root: &Path) -> Result<BTreeMap<String, String>> {
    let mut output = BTreeMap::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if entry.file_type()?.is_file() && entry.file_name() != "manifest.json" {
            output.insert(
                entry
                    .file_name()
                    .into_string()
                    .map_err(|_| "Invalid filename")?,
                sha(&entry.path())?,
            );
        }
    }
    Ok(output)
}

pub(super) fn check_generation(old_dir: &Path, new_dir: &Path, gain: usize) -> Result<()> {
    let old = read(&old_dir.join("manifest.json"))?;
    let mut new = read(&new_dir.join("manifest.json"))?;
    check(
        surface(old_dir)? == surface(new_dir)?,
        "generated top-level files",
    )?;
    if gain != 0 {
        for key in ["typed_semantic_records", "unresolved_findings"] {
            check(
                integer(&new["counts"][key])? == integer(&old["counts"][key])? + gain as u64,
                "unexpected generation counts",
            )?;
            new["counts"][key] = old["counts"][key].clone();
        }
    }
    // Two independent ordinary runs include wall-clock durations in their reports.
    for stage in ["catalogue_admission", "formalization"] {
        let recorded = &old["completion"][stage]["elapsed_ms"];
        if new["completion"][stage]["elapsed_ms"] != *recorded {
            integer(recorded)?;
            integer(&new["completion"][stage]["elapsed_ms"])?;
            new["completion"][stage]["elapsed_ms"] = recorded.clone();
        }
    }
    if new["cargo_crate"]["path"] != old["cargo_crate"]["path"] {
        let name = text(&new["cargo_crate"]["path"])?.to_owned();
        let original = &old["cargo_crate"]["path"];
        for (owner, message) in entries(&old["messages"]) {
            for (scope, row) in entries(&message["scopes"]) {
                if row["artifact"].get("verified_crate").is_some() {
                    let actual =
                        &mut new["messages"][owner]["scopes"][scope]["artifact"]["verified_crate"];
                    check(
                        *actual == name && row["artifact"]["verified_crate"] == *original,
                        "scope references wrong package",
                    )?;
                    *actual = original.clone();
                }
            }
        }
        new["cargo_crate"]["path"] = original.clone();
    }
    check(old == new, "unexpected generated report change")
}

/// Exercise both public readers. Every rejected input differs from a
/// separately accepted collection at the intended validation boundary.
pub(super) fn mutations(tool: &str, doc: &Path, master: &Path, out: &Path) -> Result<()> {
    let out = output_directory(out)?;
    let original_files = inventory(master)?;
    let manifest = read(&master.join("manifest.json"))?;
    let ir_path = master.join(text(&manifest["semantic_ir"])?);
    let mut ir = read(&ir_path)?;
    let original = ir["message_semantics"][ISSUE].clone();
    check(
        sha(doc)? == SOURCE && original["finding"]["status"] == "unknown",
        "field mutation input",
    )?;
    let inspect =
        |ir: &Path, log: &Path| run(Command::new(tool).arg("--inspect-ir").arg(doc).arg(ir), log);
    check(
        inspect(&ir_path, &out.join("accepted.log"))? == 0,
        "original field IR rejected",
    )?;
    let mut cases = Vec::new();
    for key in ["evidence", "requires"] {
        let items = original[key].as_array().ok_or("Missing field witnesses")?;
        for i in 0..items.len() {
            let mut record = original.clone();
            record[key].as_array_mut().unwrap().remove(i);
            cases.push((format!("drop-{key}-{i}"), record));
        }
    }
    // Both source positions contain exactly the same receiver clause,
    // but neither can replace the original entire continuation witness.
    let source = fs::read_to_string(doc)?;
    check(
        source[87012..87099] == source[122145..122232],
        "repeated original clause",
    )?;
    for (name, evidence) in [
        ("different-owner", "evidence:87012:87099"),
        ("clause-only", "evidence:122145:122232"),
    ] {
        let mut record = original.clone();
        let proofs = record["evidence"].as_array_mut().unwrap();
        *proofs
            .iter_mut()
            .find(|id| **id == "evidence:121975:122584")
            .ok_or("Missing continuation")? = json!(evidence);
        cases.push((name.into(), record));
    }
    for (name, status, issue) in [
        (
            "fabricated-conflict",
            "conflicting",
            "Two obligations apply under the same condition.",
        ),
        (
            "fabricated-optional",
            "unknown",
            "The sender may omit this field when the condition is inactive.",
        ),
    ] {
        let mut record = original.clone();
        record["finding"] = json!({"status":status,"issue":issue});
        cases.push((name.into(), record));
    }
    let mut results = BTreeMap::new();
    for (name, record) in cases {
        ir["message_semantics"][ISSUE] = record;
        let input = out.join(format!("{name}.json"));
        let log = out.join(format!("{name}.log"));
        write(&input, &ir)?;
        let exit = inspect(&input, &log)?;
        let error = fs::read_to_string(log)?;
        check(
            exit != 0 && error.contains(ISSUE),
            &format!("missing field rejection for {name}: {error}"),
        )?;
        results.insert(name, json!({"exit":exit,"reason":error.trim()}));
    }
    let copy = out.join("component");
    copy_tree(master, &copy)?;
    let member = copy.join(text(&manifest["messages"][OWNER])?);
    let mut value = read(&member)?;
    value["message_semantics"]
        .as_object_mut()
        .ok_or("Missing component records")?
        .remove(ISSUE)
        .ok_or("Missing component field issue")?;
    write(&member, &value)?;
    let log = out.join("component.log");
    let exit = run(
        Command::new(tool)
            .arg("--generate-from-json")
            .arg(copy.join("manifest.json"))
            .arg("--output")
            .arg(out.join("generation")),
        &log,
    )?;
    let error = fs::read_to_string(log)?;
    check(
        exit != 0 && error.contains("Message JSON differs from the authoritative IR"),
        "component mismatch accepted or wrong failure",
    )?;
    check(
        original_files == inventory(master)?,
        "original collection changed during mutation checks",
    )?;
    write(
        &out.join("results.json"),
        &json!({"input_manifest_sha256":sha(&master.join("manifest.json"))?, "source_sha256":SOURCE,
        "accepted_original":true,"ir_rejections":results,"component_mismatch_exit":exit,"original_files_preserved":original_files.len()}),
    )
}
