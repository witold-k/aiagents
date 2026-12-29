// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Publish projections of a validated IR snapshot, with resolvable graph and record IDs.

use super::*;
use serde_json::json;
use std::path::PathBuf;

const KIND: &str = "aiagents_message_ir_collection";

const VERSION: u64 = 2;
const SNAPSHOT_PREFIX: &str = "snapshot_master_v2_";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct GenerationPolicy {
    pub(super) allow_model_supported: bool,
    pub(super) request_status: Option<RequestStatusPolicy>,
}

impl GenerationPolicy {
    fn validate(&self) -> Result<(), String> {
        if self
            .request_status
            .as_ref()
            .is_some_and(|policy| policy.reason.trim().is_empty())
        {
            return Err("Supply a reason for the outgoing request status policy".into());
        }
        Ok(())
    }
}

/// Publish a saved, source-validated snapshot with the production default policy.
pub fn publish_message_ir_json(json: &str, source: &str, destination: &Path) -> Result<(), String> {
    publish_message_ir_json_with_policy(json, source, destination, true, None)
}

/// Publish a saved snapshot with an explicit generator policy.
pub fn publish_message_ir_json_with_policy(
    json: &str,
    source: &str,
    destination: &Path,
    allow_model_supported: bool,
    request_status: Option<&RequestStatusPolicy>,
) -> Result<(), String> {
    let mut ir: SemanticIr = serde_json::from_str(json).map_err(|error| error.to_string())?;
    ir.validate_graph(source, None)?;
    ir.materialize_batch_facts(source)?;
    ir.publish_message_json(source, destination, allow_model_supported, request_status)?;
    Ok(())
}

pub fn generate_from_json(
    manifest: &Path,
    destination: &Path,
    message: Option<&str>,
) -> Result<(), String> {
    generate_collection(manifest, destination, message, None)
}

pub(in super::super) fn generate_collection(
    manifest: &Path,
    destination: &Path,
    message: Option<&str>,
    completion: Option<serde_json::Value>,
) -> Result<(), String> {
    let master = load_collection(manifest)?;
    let selection = message
        .map(|query| select_message(&master.ir, query))
        .transpose()?;
    message_batch::publish_validated_batch(&master, destination, completion, selection)
}

impl SemanticIr {
    pub(in super::super) fn publish_message_json(
        &self,
        source: &str,
        destination: &Path,
        allow_model_supported: bool,
        request_status: Option<&RequestStatusPolicy>,
    ) -> Result<PathBuf, String> {
        let policy = GenerationPolicy {
            allow_model_supported,
            request_status: request_status.cloned(),
        };
        policy.validate()?;
        create_directory(destination)?;
        let manifest = destination.join("manifest.json");
        match manifest.symlink_metadata() {
            Ok(metadata) if metadata.is_file() => {
                let previous: serde_json::Value = serde_json::from_slice(
                    &fs::read(&manifest).map_err(|error| error.to_string())?,
                )
                .map_err(|error| error.to_string())?;
                if previous["kind"] != KIND
                    || !matches!(previous["schema_version"].as_u64(), Some(1 | VERSION))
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
        let snapshot = snapshot_name(&ir, &policy)?;
        let directory = destination.join(&snapshot);
        create_directory(&directory)?;
        message_batch::write_if_changed(&directory.join("semantic-ir.json"), &ir, false)?;
        message_batch::write_if_changed(
            &directory.join("source.json"),
            &serialized(&source)?,
            false,
        )?;
        let mut files = BTreeMap::new();
        for (identity, entry) in self.message_index.iter().flatten() {
            let (filename, message) = self.message_document(identity, entry);
            message_batch::write_if_changed(
                &directory.join(&filename),
                &serialized(&message)?,
                false,
            )?;
            files.insert(identity.as_str(), format!("{snapshot}/{filename}"));
        }
        // A live run must consume its own snapshot even if another run updates
        // the active pointer before generation starts.
        let snapshot_manifest = destination.join(format!("{snapshot}.manifest.json"));
        let contents = self.collection_manifest(&snapshot, &policy, files)?;
        message_batch::write_if_changed(&snapshot_manifest, &contents, false)?;
        // Commit the active collection only after all referenced files are present.
        message_batch::write_if_changed(&manifest, &contents, true)?;
        Ok(snapshot_manifest)
    }

    fn collection_manifest(
        &self,
        snapshot: &str,
        policy: &GenerationPolicy,
        files: BTreeMap<&str, String>,
    ) -> Result<String, String> {
        serialized(&json!({
            "schema_version": VERSION,
            "kind": KIND,
            "document": self.document,
            "semantic_ir": format!("{snapshot}/semantic-ir.json"),
            "source": format!("{snapshot}/source.json"),
            "generation_policy": policy,
            "messages": files,
        }))
    }

    fn message_document(
        &self,
        identity: &str,
        entry: &MessageProjection,
    ) -> (String, serde_json::Value) {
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
                if id == super::message_wire::SYNTAX_RECORD
                    && self
                        .message_semantics
                        .contains_key(super::message_comment_grammar::RECORD)
                {
                    pending.push(super::message_comment_grammar::RECORD);
                }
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
        let mut message = json!({
            "schema_version": 1,
            "id": identity,
            "document": self.document,
            "projection": entry,
            "message_semantics": records,
            "graph": { "nodes": nodes, "edges": edges },
            "shared_ir": "semantic-ir.json",
        });
        if let Some(reviews) = self
            .position_reviews
            .as_ref()
            .and_then(|set| set.for_owner(identity))
        {
            message["schema_version"] = json!(2);
            message["position_reviews"] = reviews;
        }
        (filename, message)
    }
}

fn snapshot_name(ir: &str, policy: &GenerationPolicy) -> Result<String, String> {
    Ok(format!(
        "{SNAPSHOT_PREFIX}{}",
        extraction_fingerprint(ir, &[&serialized(policy)?])
    ))
}

// Only computed component names are opened. Exact canonical bytes bind the
// manifest and message projections to the validated source and IR.
pub(super) struct ValidatedMaster {
    pub(super) ir: SemanticIr,
    pub(super) source: String,
    pub(super) policy: GenerationPolicy,
    pub(super) snapshot: String,
}

pub(super) fn load_collection(manifest: &Path) -> Result<ValidatedMaster, String> {
    let raw = read_component(manifest)?;
    let index: serde_json::Value = serde_json::from_str(&raw).map_err(|error| error.to_string())?;
    if index["kind"] != KIND || index["schema_version"] != VERSION {
        return Err("Expected a version 2 JSON master manifest; republish older collections from their IR and original source".into());
    }
    let snapshot = index["semantic_ir"]
        .as_str()
        .and_then(|path| path.strip_suffix("/semantic-ir.json"))
        .filter(|name| {
            name.strip_prefix(SNAPSHOT_PREFIX).is_some_and(|hash| {
                hash.len() == 16
                    && hash
                        .bytes()
                        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
            })
        })
        .ok_or("Invalid JSON master snapshot path")?;
    let directory = manifest
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(snapshot);
    if !directory
        .symlink_metadata()
        .is_ok_and(|metadata| metadata.is_dir())
    {
        return Err(format!(
            "Invalid JSON master snapshot directory: {}",
            directory.display()
        ));
    }
    let policy: GenerationPolicy = serde_json::from_value(index["generation_policy"].clone())
        .map_err(|error| format!("Invalid generation policy: {error}"))?;
    policy.validate()?;
    let ir_data = read_component(&directory.join("semantic-ir.json"))?;
    let source_data = read_component(&directory.join("source.json"))?;
    let source: String = serde_json::from_str(&source_data).map_err(|error| error.to_string())?;
    if source_data != serialized(&source)? {
        return Err("JSON master source component differs from its canonical bytes".into());
    }
    let mut ir: SemanticIr = serde_json::from_str(&ir_data).map_err(|error| error.to_string())?;
    ir.validate_graph(&source, None)?;
    if ir_data != serialized(&ir)? || snapshot != snapshot_name(&ir_data, &policy)? {
        return Err("JSON master snapshot fingerprint or IR bytes differ".into());
    }
    let mut files = BTreeMap::new();
    for (identity, entry) in ir.message_index.iter().flatten() {
        let (filename, message) = ir.message_document(identity, entry);
        let path = directory.join(&filename);
        if read_component(&path)? != serialized(&message)? {
            return Err(format!(
                "Message JSON differs from the authoritative IR: {}",
                path.display()
            ));
        }
        files.insert(identity.as_str(), format!("{snapshot}/{filename}"));
    }
    if raw != ir.collection_manifest(snapshot, &policy, files)? {
        return Err("JSON master manifest differs from the validated snapshot".into());
    }
    // Older self-contained collections already carry the original source.
    // Replay the structural check after validating the original components.
    ir.derive_comment_minimum();
    Ok(ValidatedMaster {
        ir,
        source,
        policy,
        snapshot: snapshot.into(),
    })
}

fn read_component(path: &Path) -> Result<String, String> {
    let metadata = path
        .symlink_metadata()
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!("{} must be a regular file", path.display()));
    }
    fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn select_message<'a>(ir: &'a SemanticIr, query: &str) -> Result<&'a str, String> {
    let messages = ir.message_index.as_ref().ok_or("IR has no message index")?;
    if let Some((id, _)) = messages.get_key_value(query) {
        return Ok(id);
    }
    let declarations: BTreeSet<_> = ir
        .graph
        .nodes
        .iter()
        .filter_map(|node| match &node.data {
            NodeData::Declaration { alternatives, .. }
                if alternatives.iter().any(|alt| alt.name == query) =>
            {
                Some(node.id.as_str())
            }
            _ => None,
        })
        .collect();
    let matches = messages
        .iter()
        .filter(|(_, projection)| {
            projection
                .declarations
                .iter()
                .any(|id| declarations.contains(id.as_str()))
        })
        .collect::<Vec<_>>();
    if let [(identity, _)] = matches.as_slice() {
        return Ok(identity);
    }
    if matches.is_empty() {
        return Err(format!("Unknown message: {query}"));
    }
    let catalogue = message_catalogue::Catalogue::from_graph(&ir.graph);
    if let [(identity, _)] = matches
        .into_iter()
        .filter(|(_, projection)| {
            projection.declarations.iter().any(|id| {
                declarations.contains(id.as_str())
                    && !matches!(
                        catalogue.role(id),
                        message_catalogue::DeclarationRole::Illustrative
                            | message_catalogue::DeclarationRole::SupplementalReference
                    )
            })
        })
        .collect::<Vec<_>>()
        .as_slice()
    {
        return Ok(identity);
    }
    Err(format!(
        "Ambiguous message name: {query}; select a stable identity"
    ))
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
