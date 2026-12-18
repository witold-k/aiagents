// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Publish projections of a validated IR snapshot, with resolvable graph and record IDs.

use super::*;
use serde_json::json;

const KIND: &str = "aiagents_message_ir_collection";

/// Publish a saved, source-validated snapshot with the same exporter as production.
pub fn publish_message_ir_json(json: &str, source: &str, destination: &Path) -> Result<(), String> {
    let ir: SemanticIr = serde_json::from_str(json).map_err(|error| error.to_string())?;
    ir.validate_graph(source, None)?;
    ir.publish_message_json(destination)
}

impl SemanticIr {
    pub(in super::super) fn publish_message_json(&self, destination: &Path) -> Result<(), String> {
        create_directory(destination)?;
        let manifest = destination.join("manifest.json");
        match manifest.symlink_metadata() {
            Ok(metadata) if metadata.is_file() => {
                let previous: serde_json::Value = serde_json::from_slice(
                    &fs::read(&manifest).map_err(|error| error.to_string())?,
                )
                .map_err(|error| error.to_string())?;
                if previous["kind"] != KIND
                    || previous["schema_version"] != 1
                    || previous["document"]["name"] != self.document.name
                {
                    return Err(format!(
                        "Conflicting message JSON collection: {}",
                        manifest.display()
                    ));
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            _ => {
                return Err(format!(
                    "Invalid message JSON manifest: {}",
                    manifest.display()
                ));
            }
        }

        let ir = serialized(self)?;
        // The layout is part of the snapshot identity. Keep ID-only snapshots immutable.
        let snapshot = format!("snapshot_named_v1_{}", extraction_fingerprint(&ir, &[]));
        let directory = destination.join(&snapshot);
        create_directory(&directory)?;
        message_batch::write_if_changed(&directory.join("semantic-ir.json"), &ir, false)?;
        let mut files = BTreeMap::new();
        for (identity, entry) in self.message_index.iter().flatten() {
            let mut selected: BTreeSet<&str> = entry
                .declarations
                .iter()
                .chain(&entry.assertions)
                .chain(&entry.candidates)
                .chain(&entry.relationships)
                .map(String::as_str)
                .collect();
            selected.insert(identity);
            // Boundaries prevent an identity ending in :12 from matching :123.
            let marker = format!(":{identity}");
            let subject = message_formalization::subject(identity);
            let mut pending: Vec<_> = self
                .message_semantics
                .iter()
                .filter(|(id, record)| {
                    use crate::workflows::message_semantics::{Fact, Finding};
                    matches!(&record.finding,
                    Finding::Reviewed { fact: Fact::Relationship { from, to, .. } }
                    | Finding::ModelSupported { fact: Fact::Relationship { from, to, .. } }
                    | Finding::Structural { fact: Fact::Relationship { from, to, .. } }
                    if from == &subject || to == &subject)
                        || id.match_indices(&marker).any(|(start, _)| {
                            let remainder = &id[start + marker.len()..];
                            remainder.is_empty() || remainder.starts_with(':')
                        })
                })
                .map(|(id, _)| id.as_str())
                .collect();
            let mut records = BTreeMap::new();
            while let Some(id) = pending.pop() {
                if let Some(record) = self.message_semantics.get(id)
                    && records.insert(id, record).is_none()
                {
                    pending.extend(record.requires.iter().map(String::as_str));
                    selected.extend(record.evidence.iter().map(String::as_str));
                }
            }

            // Include the local graph and its immediate endpoints. Remaining references
            // (including shared syntax, alias evidence, and related projections) resolve in the snapshot.
            let edges: Vec<_> = self
                .graph
                .edges
                .iter()
                .filter(|edge| selected.contains(edge.from.as_str()))
                .collect();
            selected.extend(edges.iter().map(|edge| edge.to.as_str()));
            let nodes: Vec<_> = self
                .graph
                .nodes
                .iter()
                .filter(|node| selected.contains(node.id.as_str()))
                .collect();
            // Competing declaration names remain in the projection. Use the first
            // spelling in lexical order solely as a deterministic filename label.
            let name = nodes
                .iter()
                .filter(|node| entry.declarations.contains(&node.id))
                .filter_map(|node| match &node.data {
                    NodeData::Declaration { alternatives, .. } => Some(alternatives),
                    _ => None,
                })
                .flatten()
                .map(|alternative| alternative.name.trim())
                .filter(|name| !name.is_empty())
                .min();
            let filename = message_filename(name, identity);
            let message = json!({
                "schema_version": 1,
                "id": identity,
                "document": self.document,
                "projection": entry,
                "message_semantics": records,
                "graph": { "nodes": nodes, "edges": edges },
                "shared_ir": "semantic-ir.json",
            });
            message_batch::write_if_changed(
                &directory.join(&filename),
                &serialized(&message)?,
                false,
            )?;
            files.insert(identity, format!("{snapshot}/{filename}"));
        }
        // Commit the collection only after all referenced immutable files are present.
        message_batch::write_if_changed(
            &manifest,
            &serialized(&json!({
                "schema_version": 1,
                "kind": KIND,
                "document": self.document,
                "semantic_ir": format!("{snapshot}/semantic-ir.json"),
                "messages": files,
            }))?,
            true,
        )
    }
}

fn message_filename(name: Option<&str>, identity: &str) -> String {
    // Limit the ASCII label to leave room for the complete encoded identity.
    let label: String = name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("unknown")
        .chars()
        .take(128)
        .map(|character| match character {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' => character,
            _ => '_',
        })
        .collect();
    let encoded_id: String = identity.bytes().map(|byte| format!("{byte:02x}")).collect();
    format!("{label}_{encoded_id}.json")
}

fn serialized(value: &impl Serialize) -> Result<String, String> {
    serde_json::to_string_pretty(value)
        .map(|mut content| {
            content.push('\n');
            content
        })
        .map_err(|error| error.to_string())
}

fn create_directory(path: &Path) -> Result<(), String> {
    match fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(error)
            if error.kind() == std::io::ErrorKind::AlreadyExists
                && path
                    .symlink_metadata()
                    .is_ok_and(|metadata| metadata.is_dir()) =>
        {
            Ok(())
        }
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

#[cfg(test)]
#[path = "../../../../tests/workflows/message_json_test.rs"]
mod tests;
