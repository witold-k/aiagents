// SPDX-License-Identifier: Apache-2.0

//! Independent Revision F publication oracle. This module is used only by the
//! qualification binary and has no path into extraction or publication.
use super::{
    field_history::{snapshot_independent_metadata, verified_scopes},
    fixtures::{Result, inventory, output_directory, read, sha, write},
    metrics::{entries, load_master, sha_bytes, text},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

const OWNER: &str = "entity:123964";
const SUBJECT: &str = "message_semantic:entity:123964";

pub(super) fn check(condition: bool, message: &str) -> Result<()> {
    if !condition {
        return Err(format!("Structural publication comparison: {message}").into());
    }
    Ok(())
}

fn source_check(source: &str, records: &Value, id: &str, row: &Value) -> Result<()> {
    check(
        sha_bytes(source.as_bytes())? == super::revf_oracle::SOURCE,
        "unknown reference source",
    )?;
    let suffix = id
        .strip_prefix(SUBJECT)
        .ok_or("New record belongs to a different subject")?;
    let cites = |fragment: &str| {
        row["evidence"]
            .as_array()
            .is_some_and(|ids| ids.iter().any(|id| id == fragment))
    };
    check(
        &source[123964..123965] == "y" && cites("evidence:123964:123965"),
        "case-sensitive declaration",
    )?;
    let decl = &source[124636..124738];
    check(
        decl.starts_with("StringreplyTo=")
            && decl.contains("{getConfigB,")
            && cites("evidence:124636:124738"),
        "source type spelling",
    )?;
    let branch = &source[124768..125335];
    check(
        branch.starts_with("getConfigB response")
            && branch.contains("‘y’ response")
            && cites("evidence:124768:125335"),
        "owned branch",
    )?;
    let finding = &row["finding"];
    if suffix == ":source_selector_list_issue" {
        check(
            finding["status"] == "conflicting"
                && finding["issue"]
                    .as_str()
                    .is_some_and(|s| s.contains("getConfigA") && s.contains("getConfigB")),
            "list dispute strengthened or lost",
        )?;
        check(
            source[125780..125882] == decl.replace("getConfigB", "getConfigA")
                && cites("evidence:125780:125882"),
            "independent competing declaration",
        )?;
        for span in [
            "evidence:125363:125465",
            "evidence:125502:125604",
            "evidence:125641:125743",
            "evidence:125919:126021",
        ] {
            check(cites(span), "missing repeated parallel definition")?;
        }
        return Ok(());
    }
    let template = &source[126180..126324];
    let (caption, body) = template.split_once(':').ok_or("Missing source template")?;
    let expected = [
        "replyTo",
        "rx1Band1LO",
        "rx1Band1Start",
        "rx1Band1Stop",
        "tx1Band1LO",
        "tx1Band1Start",
        "tx1Band1Stop",
    ];
    check(
        caption == "Response format with minimum set of parameters"
            && cites("evidence:126180:126324"),
        "minimum authority",
    )?;
    let words: Vec<_> = body.split_whitespace().collect();
    check(
        words.len() == 3
            && words[..2] == ["y", "replyTo=getConfigB"]
            && words[2] == format!("{}=", expected[1..].join("="))
            && body.matches('=').count() == 7,
        "independent assignment list and lexical groups",
    )?;
    match suffix {
        ":source_frame_selector:126180" => check(
            finding
                == &json!({"status":"structural","fact":{"kind":"documented_frame_selector","message":SUBJECT,"key":"replyTo","value":"getConfigB"}}),
            "named selector",
        ),
        ":source_minimum_frame_issue" => {
            check(
                finding["status"] == "conflicting"
                    && finding["issue"].as_str().is_some_and(|s| {
                        s.contains("2 whitespace-separated arguments and 7 printed assignments")
                            && s.contains("global upper bound remains unresolved")
                    }),
                "cardinality dispute",
            )?;
            check(
                records[format!("{SUBJECT}:cardinality")]["finding"]["fact"]["maximum"] == 1,
                "original upper bound",
            )
        }
        _ => Err(format!("Unexpected source record {id}").into()),
    }
}

pub(super) fn package(
    master: &Path,
    generated: &Path,
    report: &Value,
) -> Result<(BTreeMap<String, String>, String, Value)> {
    if report["cargo_crate"]["status"] == "no_verified_scopes" {
        check(
            verified_scopes(report).is_empty() && report["cargo_crate"]["path"].is_null(),
            "unexpected package for zero verified scopes",
        )?;
        return Ok((BTreeMap::new(), String::new(), Value::Null));
    }
    check(
        report["cargo_crate"]["status"] == "integration_tests_passed",
        "unqualified Cargo package",
    )?;
    let root = generated.join(text(&report["cargo_crate"]["path"])?);
    let mut files = inventory(&root)?;
    let manifest = master.join("manifest.json");
    let metadata = snapshot_independent_metadata(&root, &manifest)?;
    let index = read(&manifest)?;
    let (snapshot, _) = text(&index["semantic_ir"])?
        .split_once('/')
        .ok_or("Missing snapshot")?;
    let document =
        fs::read_to_string(root.join("README.md"))?.replace(snapshot, "<source snapshot>");
    files.remove("README.md");
    files.remove("generation.json");
    Ok((files, document, metadata))
}

fn compare(
    old_master: &Path,
    old_generated: &Path,
    new_master: &Path,
    new_generated: &Path,
    field_context: bool,
) -> Result<Value> {
    let old = load_master(old_master)?;
    let new = load_master(new_master)?;
    check(old.source == new.source, "source bytes changed")?;
    for key in ["document", "graph", "message_index"] {
        check(old.ir[key] == new.ir[key], key)?;
    }
    let prior = &old.ir["message_semantics"];
    let records = &new.ir["message_semantics"];
    for (id, row) in entries(prior) {
        check(
            records.get(id) == Some(row),
            &format!("old record changed: {id}"),
        )?;
    }
    let mut gains = Vec::new();
    for (id, row) in entries(records).filter(|(id, _)| prior.get(*id).is_none()) {
        if !field_context {
            source_check(&old.source, prior, id, row)?;
        }
        gains.push(id);
    }
    let owner = if field_context {
        check(
            super::field_publication::collection(old_master)?
                == super::field_publication::collection(new_master)?,
            "collection manifest, policy, source, or component names",
        )?;
        super::field_publication::check_delta(&old.source, &old.ir, &new.ir, &gains)?;
        super::field_publication::check_generation(old_generated, new_generated, gains.len())?;
        super::field_publication::OWNER
    } else {
        OWNER
    };
    let old_index = read(&old_master.join("manifest.json"))?;
    let new_index = read(&new_master.join("manifest.json"))?;
    let mut changed_components = Vec::new();
    let mut added_evidence = Vec::new();
    check(
        old_index["messages"].as_object().map(|m| m.len())
            == new_index["messages"].as_object().map(|m| m.len()),
        "owner count",
    )?;
    for (id, path) in entries(&old_index["messages"]) {
        let old_path = old_master.join(text(path)?);
        let new_path = new_master.join(text(&new_index["messages"][id])?);
        if sha(&old_path)? == sha(&new_path)? {
            continue;
        }
        check(id == owner, "unrelated message JSON changed")?;
        let original = read(&old_path)?;
        let mut current = read(&new_path)?;
        for gain in &gains {
            check(
                current["message_semantics"].get(*gain) == records.get(*gain),
                "per-message finding differs from validated IR",
            )?;
            current["message_semantics"]
                .as_object_mut()
                .ok_or("Missing per-message records")?
                .remove(*gain);
        }
        let original_nodes = original["graph"]["nodes"]
            .as_array()
            .ok_or("Missing original graph nodes")?;
        let projected = current["graph"]["nodes"]
            .as_array_mut()
            .ok_or("Missing candidate graph nodes")?;
        for node in projected.iter().filter(|n| !original_nodes.contains(n)) {
            let evidence = text(&node["id"])?;
            let cited = gains.iter().any(|id| {
                records[*id]["evidence"]
                    .as_array()
                    .is_some_and(|ids| ids.contains(&node["id"]))
            });
            check(
                node["kind"] == "evidence"
                    && cited
                    && old.ir["graph"]["nodes"]
                        .as_array()
                        .is_some_and(|nodes| nodes.contains(node)),
                "new projected evidence differs from original graph or is unrelated",
            )?;
            added_evidence.push(evidence.to_owned());
        }
        projected.retain(|node| original_nodes.contains(node));
        check(original == current, "existing owner projection changed")?;
        changed_components.push(id);
    }
    check(
        gains.is_empty() == changed_components.is_empty(),
        "missing per-message gain",
    )?;
    let before = read(&old_generated.join("manifest.json"))?;
    let after = read(&new_generated.join("manifest.json"))?;
    for (id, message) in entries(&before["messages"]) {
        let current = &after["messages"][id];
        check(
            message["names"] == current["names"],
            "generated message name",
        )?;
        for (scope, original) in entries(&message["scopes"]) {
            check(
                current["scopes"][scope]["status"] == original["status"]
                    && current["scopes"][scope]["independent_verification"]
                        == original["independent_verification"],
                "directional scope status or verification changed",
            )?;
        }
    }
    check(
        before["scope_status_counts"] == after["scope_status_counts"],
        "scope status counts",
    )?;
    check(
        verified_scopes(&before) == verified_scopes(&after),
        "verified scope identities",
    )?;
    let original = package(old_master, old_generated, &before)?;
    check(
        original == package(new_master, new_generated, &after)?,
        "runtime, API, tests, or other package metadata",
    )?;
    if !gains.is_empty() {
        check(
            matches!(
                after["messages"][owner]["scopes"]["text_frame_codec"]["status"].as_str(),
                Some("blocked" | "applicability_unknown")
            ) && after["messages"][owner]["scopes"]["text_frame_codec"]["artifact"].is_null(),
            "unexpected codec readiness",
        )?;
    }
    Ok(json!({
        "source_sha256": sha_bytes(old.source.as_bytes())?,
        "old_schema": old.ir["schema_version"],
        "new_schema": new.ir["schema_version"],
        "old_records": record_count(&old.ir)?,
        "new_records": record_count(&new.ir)?,
        "gains": gains,
        "changed_owner_files": changed_components,
        "original_evidence_newly_projected": added_evidence,
        "owners": old_index["messages"].as_object().map(|m| m.len()),
        "unchanged_package_files": original.0.len(),
        "verified_scopes": verified_scopes(&after).len(),
        "scope_status_counts": after["scope_status_counts"]
    }))
}

fn record_count(ir: &Value) -> Result<usize> {
    match ir.get("message_semantics") {
        None => Ok(0),
        Some(records) => Ok(records
            .as_object()
            .ok_or("Invalid message semantics map")?
            .len()),
    }
}

fn matrix_master(dir: &Path) -> Result<PathBuf> {
    let candidates: Vec<_> = fs::read_dir(dir)?
        .collect::<std::io::Result<Vec<_>>>()?
        .into_iter()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with("-json-ir"))
        })
        .collect();
    match candidates.as_slice() {
        [one] => Ok(one.clone()),
        _ => Err("Expected one checkpoint master".into()),
    }
}

pub(super) fn execute(args: &[String], field_context: bool) -> Result<()> {
    match args {
        [kind, old, old_gen, new, new_gen, out] if field_context && kind == "review-pair" => {
            super::field_review_bindings::compare(Path::new(old),Path::new(old_gen),Path::new(new),Path::new(new_gen),Path::new(out))
        }
       [kind, tool, doc, master, archive, out] if field_context && kind == "reviews" => {
            super::field_review_bindings::qualify(tool, Path::new(doc), Path::new(master), Path::new(archive), Path::new(out))
        }
        [kind, tool, doc, master, out] if field_context && kind == "mutations" => {
            super::field_publication::mutations(tool, Path::new(doc), Path::new(master), Path::new(out))
        }
        [kind, old, old_gen, new, new_gen, out] if kind == "pair" => {
            let result = compare(
                Path::new(old), Path::new(old_gen), Path::new(new), Path::new(new_gen), field_context,
            )?;
            write(&output_directory(Path::new(out))?.join("results.json"), &result)
        }
        [kind, dir, out] if kind == "matrix" => {
            let dir = Path::new(dir);
            let report = read(&dir.join("results.json"))?;
            let mut results = BTreeMap::new();
            for (id, row) in entries(&report) {
                check(id.len() == 64 && id.bytes().all(|c| c.is_ascii_hexdigit()), "invalid checkpoint digest")?;
                check(row["error"].is_null() || row["error"] == "Checkpoint IR, JSON master or verified publication files differed", "strict matrix failed before publication comparison")?;
                let case = dir.join(id);
                let old = case.join("baseline");
                let new = case.join("candidate");
                let before = matrix_master(&old)?;
                let after = matrix_master(&new)?;
                if field_context {
                    for (run, master) in [(&old, &before), (&new, &after)] {
                        check(read(&run.join("audit.json.semantic-ir.json"))? == load_master(master)?.ir,
                            "checkpoint audit IR differs from master IR")?;
                    }
                }
                results.insert(id, compare(&before, &old.join("generated"), &after, &new.join("generated"), field_context)?);
            }
            check(!results.is_empty(), "no checkpoints")?;
            write(&output_directory(Path::new(out))?.join("results.json"), &json!(results))
        }
        _ => Err("Expected pair BASE_MASTER BASE_GENERATED NEW_MASTER NEW_GENERATED OUTPUT or matrix MATRIX_DIR OUTPUT".into()),
    }
}
