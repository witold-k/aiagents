// SPDX-License-Identifier: Apache-2.0

use super::{
    fixtures::{Result, write},
    metrics::{entries, sha_bytes, text, values},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

const SOURCE: &str = "03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81";
const SUFFIX: &str = "_messages.v10.checkpoint.json";

fn section_entries(bundle: &[u8]) -> Result<BTreeMap<&str, &[u8]>> {
    let mut markers = Vec::new();
    let mut offset = 0;
    for line in bundle.split_inclusive(|byte| *byte == b'\n') {
        if let Some(raw) = line.strip_suffix(b"\n")
            && let Some(path) = raw
                .strip_suffix(b"\r")
                .unwrap_or(raw)
                .strip_prefix(b"===== ./")
                .and_then(|path| path.strip_suffix(b" ====="))
            && !path.is_empty()
            && !path.contains(&b'\r')
        {
            let path = std::str::from_utf8(path)?;
            if path
                .split('/')
                .any(|part| matches!(part, "" | "." | ".." | ".git") || part.contains(['\0', '\\']))
            {
                return Err(format!("Unsafe section path {path:?}").into());
            }
            markers.push((path, offset, offset + line.len()));
        }
        offset += line.len();
    }
    if markers.is_empty() {
        return Err("No section markers found".into());
    }
    let mut sections = BTreeMap::new();
    for (index, &(path, _, start)) in markers.iter().enumerate() {
        let end = markers
            .get(index + 1)
            .map_or(bundle.len(), |marker| marker.1);
        if sections.insert(path, &bundle[start..end]).is_some() {
            return Err(format!("Repeated section {path}").into());
        }
    }
    Ok(sections)
}

fn basename(path: &Path) -> Result<&str> {
    path.file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("Invalid filename in {}", path.display()).into())
}

fn output_file(root: &Path, path: &Path, bytes: &[u8]) -> Result<()> {
    let path = root.join(path);
    fs::create_dir_all(path.parent().ok_or("Missing destination parent")?)?;
    fs::write(path, bytes)?;
    Ok(())
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let (bundle, output, hash) = match args {
        [bundle, output] => (bundle, output, None),
        [bundle, output, flag, digest] if flag == "--checkpoint-sha256" => {
            (bundle, output, Some(digest.as_str()))
        }
        _ => return Err("Usage: unpack-checkpoint EXPORT OUTPUT [--checkpoint-sha256 SHA]".into()),
    };
    let output = Path::new(output);
    if fs::symlink_metadata(output).is_ok() {
        return Err(format!("Output already exists: {}", output.display()).into());
    }
    let raw = fs::read(bundle)?;
    let sections = section_entries(&raw)?;
    let mut candidates = Vec::new();
    let mut sources = Vec::new();
    let mut manifests = BTreeMap::new();
    for (&path, &data) in &sections {
        let path = Path::new(path);
        if basename(path)?.ends_with(SUFFIX) {
            let checkpoint: Value = serde_json::from_slice(data)?;
            if checkpoint["version"] == 36
                && checkpoint["next_chunk"] == 23
                && checkpoint["coverage_next_chunk"] == 23
                && checkpoint["source_fingerprint"] == "caff48f3efbfad3b"
                && checkpoint["message_completion_attempts"]["indexed_value:entity:67679:rx"]["outcome"]
                    == json!({"status":"exhausted", "reason":"concrete_indexed_key_needs_reconciliation"})
                && (hash.is_none() || Some(sha_bytes(data)?.as_str()) == hash)
            {
                candidates.push((path, data, checkpoint));
            }
        }
        if basename(path)? == "manifest.json" {
            let manifest: Value = serde_json::from_slice(data)?;
            if manifest["kind"] == "aiagents_message_ir_collection" {
                let component = path.with_file_name(text(&manifest["source"])?);
                if let Some(&entry) =
                    sections.get(component.to_str().ok_or("Invalid source component path")?)
                {
                    let source: String = serde_json::from_slice(entry)?;
                    if sha_bytes(source.as_bytes())? == SOURCE {
                        sources.push((component, source));
                    }
                }
            }
            manifests.insert(path, manifest);
        }
    }
    if candidates.len() != 1 || sources.is_empty() {
        return Err(format!(
            "Found {} matching checkpoints and {} verifiable original source components",
            candidates.len(),
            sources.len()
        )
        .into());
    }
    let (cp, checkpoint_bytes, checkpoint) = candidates.pop().unwrap();
    let parent = cp.parent().ok_or("Missing checkpoint directory")?;
    let stem = basename(cp)?
        .strip_suffix(SUFFIX)
        .ok_or("Invalid checkpoint suffix")?;
    let filename = format!("{stem}.md");
    let source = &sources[0].1;
    if sources.iter().any(|(_, other)| other != source) {
        return Err("Source components disagree".into());
    }
    let mut reports = Vec::new();
    for (path, report) in manifests
        .into_iter()
        .filter(|(path, _)| path.starts_with(parent))
    {
        let counts = &report["counts"];
        if counts.get("typed_semantic_records").is_none()
            || counts.get("independently_verified_scopes").is_none()
        {
            continue;
        }
        let mut names: Vec<_> = entries(&report["messages"])
            .map(|(_, row)| row)
            .filter(|row| {
                row["scopes"]["text_frame_codec"]["independent_verification"] == "verified"
            })
            .flat_map(|row| values(&row["names"]))
            .collect();
        names.sort_by_key(|name| name.as_str());
        reports.push(json!({"path":path,"verified_identities":counts["independently_verified_message_identities"],
            "verified_names":names,"typed_records":counts["typed_semantic_records"],"typed_parameters":counts["typed_parameter_records"],
            "wire_discriminators":counts["typed_wire_discriminators"],"directional_contracts":counts["complete_directional_payload_contracts"],
            "indexed_families":counts["indexed_parameter_families"],"failed_scopes":counts["failed_verification_scopes"]}));
    }
    let observed = reports.iter().any(|report| {
        report["verified_names"] == json!(["A", "E", "F", "G", "K", "M", "S"])
            && [
                "verified_identities",
                "typed_records",
                "typed_parameters",
                "wire_discriminators",
                "directional_contracts",
                "indexed_families",
                "failed_scopes",
            ]
            .into_iter()
            .zip([7, 213, 43, 28, 11, 0, 0])
            .all(|(key, value)| report[key] == value)
    });
    let rejections: BTreeMap<_, _> = entries(&checkpoint["message_completion_attempts"])
        .filter(|&(key, task)| {
            [
                "indexed_binding:",
                "indexed_value:",
                "indexed_payload_review:",
            ]
            .iter()
            .any(|kind| key.starts_with(kind))
                && task["outcome"]["status"] == "exhausted"
        })
        .map(|(key, task)| (key, &task["outcome"]))
        .collect();
    let bindings_observed = [
        "indexed_binding:entity:67679:tx",
        "indexed_binding:entity:80403:rx",
        "indexed_binding:entity:80403:tx",
    ]
    .into_iter()
    .all(|key| {
        rejections.iter().any(|(&id, &outcome)| {
            id == key && outcome["reason"] == "independent_payload_review_rejected"
        })
    });
    let hashes: BTreeMap<_, _> = sections
        .iter()
        .map(|(&path, data)| Ok((path, sha_bytes(data)?)))
        .collect::<Result<_>>()?;
    let mut report = json!({"bundle_sha256":sha_bytes(&raw)?, "checkpoint_section":cp,
        "checkpoint_section_sha256":sha_bytes(checkpoint_bytes)?, "checkpoint_digest_independently_matched":hash.is_some(),
        "source_sha256":SOURCE,"source_components":sources.iter().map(|(path, _)| path).collect::<Vec<_>>(),
        "section_hashes":hashes,"indexed_negative_decisions":rejections,"reported_binding_rejections_observed":bindings_observed,
        "captured_generation_reports":reports,"reported_seven_identity_metrics_observed":observed});
    if let Some(markdown) = sections.get(&parent.join(&filename).to_string_lossy()[..]) {
        report["markdown_section_same_bytes"] = json!(*markdown == source.as_bytes());
    }
    let section_root = Path::new("sections");
    let input_root = Path::new("input");
    let receipts = cp.with_extension("diagnostic-receipts");
    let checkpoint_prefix = format!("{stem}_messages.v10.checkpoint");
    let mut files: BTreeMap<PathBuf, &[u8]> = BTreeMap::new();
    for (&path, &data) in &sections {
        let path = Path::new(path);
        files.insert(section_root.join(path), data);
        let name = basename(path)?;
        if path.parent() == Some(parent) && name.starts_with(&checkpoint_prefix) {
            files.insert(input_root.join(name), data);
        }
        if path.parent() == Some(&receipts) {
            files.insert(input_root.join(basename(&receipts)?).join(name), data);
        }
    }
    files.insert(input_root.join(filename), source.as_bytes());
    let paths: BTreeSet<_> = files.keys().collect();
    if paths.iter().any(|path| {
        path.ancestors()
            .skip(1)
            .any(|ancestor| paths.contains(&ancestor.to_path_buf()))
    }) {
        return Err("Conflicting paths in section export".into());
    }
    // Reserve a new destination after checks, so concurrent runs cannot replace
    // an existing directory. Publish the completion report last.
    fs::create_dir(output)?;
    for (path, data) in files {
        output_file(output, &path, data)?;
    }
    write(&output.join("qualification-input.json"), &report)?;
    report.as_object_mut().unwrap().remove("section_hashes");
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
