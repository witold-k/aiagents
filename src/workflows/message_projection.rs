// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Structural message projection from the consolidated graph.

use super::message_identifier::{IdentifierAssessment, Offer};
use super::*;
use crate::workflows::message_semantics::message_category;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MessageProjection {
    identity: Identity,
    pub(super) declarations: BTreeSet<String>,
    assertions: BTreeSet<String>,
    relationships: BTreeSet<String>,
    candidates: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) wire_discriminator: Option<IdentifierAssessment>,
}

impl MessageProjection {
    pub(super) fn resolved_declarations(&self) -> Option<&BTreeSet<String>> {
        (self.identity == Identity::Resolved).then_some(&self.declarations)
    }

    pub(super) fn identifier_offer<'a>(
        &self,
        graph: &'a SemanticGraph,
        source: &'a str,
    ) -> Option<Offer<'a>> {
        (self.identity == Identity::Resolved)
            .then(|| Offer::from_graph(graph, source, &self.declarations, &self.assertions))
            .flatten()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Identity {
    Resolved,
    Unresolved,
    Conflicting,
}

pub(super) fn project(graph: &SemanticGraph) -> BTreeMap<String, MessageProjection> {
    let membership: BTreeMap<_, _> = graph
        .edges
        .iter()
        .filter(|edge| edge.relation == EdgeKind::EntityDeclaration)
        .map(|edge| (edge.to.as_str(), edge.from.as_str()))
        .collect();
    let mut messages: BTreeMap<String, MessageProjection> = BTreeMap::new();
    for node in &graph.nodes {
        let NodeData::Declaration { alternatives, .. } = &node.data else {
            continue;
        };
        if !alternatives
            .iter()
            .any(|alt| message_category(&alt.category))
        {
            continue;
        }
        let entity = membership.get(node.id.as_str()).copied();
        let id = entity.unwrap_or(&node.id);
        messages
            .entry(id.into())
            .or_insert_with(|| MessageProjection {
                identity: if entity.is_some() {
                    Identity::Resolved
                } else {
                    Identity::Unresolved
                },
                declarations: BTreeSet::new(),
                assertions: BTreeSet::new(),
                relationships: BTreeSet::new(),
                candidates: BTreeSet::new(),
                wire_discriminator: None,
            });
    }

    // Include all declarations of the registry identity, including alternatives
    // whose category disagrees with the initial selection.
    for node in &graph.nodes {
        if let NodeData::Declaration {
            alternatives,
            identity_conflict,
            category_disagreement,
        } = &node.data
            && let Some(message) = messages.get_mut(
                membership
                    .get(node.id.as_str())
                    .copied()
                    .unwrap_or(&node.id),
            )
        {
            message.declarations.insert(node.id.clone());
            let catalogue_role = alternatives.iter().any(|alternative| {
                alternative.origin == DeclarationOrigin::ReviewedOriginalCatalogue
                    && alternatives
                        .iter()
                        .all(|other| other.name == alternative.name)
            });
            if *identity_conflict
                || (*category_disagreement
                    && !catalogue_role
                    && alternatives
                        .iter()
                        .any(|alt| !message_category(&alt.category)))
            {
                message.identity = Identity::Conflicting;
            }
        }
    }

    for edge in &graph.edges {
        match edge.relation {
            EdgeKind::Applicability { verified } => {
                if let Some(message) = messages.get_mut(&edge.to) {
                    if verified {
                        message.assertions.insert(edge.from.clone());
                    } else {
                        message.candidates.insert(edge.from.clone());
                    }
                }
            }
            EdgeKind::RelationshipSource | EdgeKind::RelationshipTarget => {
                if let Some(message) = messages.get_mut(&edge.to) {
                    message.relationships.insert(edge.from.clone());
                }
            }
            EdgeKind::CandidateDeclaration
            | EdgeKind::SourceCandidate
            | EdgeKind::TargetCandidate => {
                let entity = membership
                    .get(edge.to.as_str())
                    .copied()
                    .unwrap_or(&edge.to);
                if let Some(message) = messages.get_mut(entity) {
                    message.candidates.insert(edge.from.clone());
                }
            }
            _ => {}
        }
    }
    for message in messages.values_mut() {
        message
            .candidates
            .retain(|id| !message.assertions.contains(id) && !message.relationships.contains(id));
    }
    messages
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum RequirementStatus {
    Resolved,
    Missing,
    Unresolved,
    Conflicting,
    AssuranceRequired,
}

const IDENTITY: &[&str] = &["identity"];
const DISCRIMINATOR: &[&str] = &["identity", "wire_discriminator"];
const PAYLOAD: &[&str] = &[
    "identity",
    "parameter_ownership_and_binding",
    "value_domains_and_units",
    "presence_cardinality_and_defaults",
    "payload_constraints",
    "payload_error_behavior",
];
const WIRE: &[&str] = &[
    "identity",
    "wire_discriminator",
    "direction",
    "framing",
    "wire_applicability",
    "parameter_ownership_and_binding",
    "value_domains_and_units",
    "presence_cardinality_and_defaults",
    "payload_constraints",
    "payload_error_behavior",
    "frame_error_behavior",
];
const BEHAVIOR: &[&str] = &[
    "identity",
    "dependencies_and_relationships",
    "predicates_and_effects",
    "behavior_applicability",
    "timing_and_state",
    "behavior_error_requirements",
];

pub(super) fn task(
    ir: &SemanticIr,
    profile: &str,
    roots: &[String],
    assess: bool,
    allow_model_supported: bool,
) -> Result<String, String> {
    let requirements = match profile {
        "identity" => IDENTITY,
        "discriminator" => DISCRIMINATOR,
        "payload" => PAYLOAD,
        "wire" => WIRE,
        "behavior" => BEHAVIOR,
        _ => return Err(format!("Unknown message task profile {profile}")),
    };
    if roots.is_empty() {
        return Err("Select at least one message identity".into());
    }
    let mut report = BTreeMap::new();
    let mut discriminators = BTreeMap::new();
    let mut selected = BTreeSet::new();
    let mut blocked = Vec::new();
    for id in roots.iter().collect::<BTreeSet<_>>() {
        let message = ir
            .message_index
            .as_ref()
            .and_then(|index| index.get(id))
            .ok_or_else(|| format!("Unknown projected message identity {id}"))?;
        let statuses: BTreeMap<_, _> = requirements
            .iter()
            .map(|&requirement| {
                let status = if requirement == "identity" {
                    match message.identity {
                        Identity::Resolved => RequirementStatus::Resolved,
                        Identity::Unresolved => RequirementStatus::Unresolved,
                        Identity::Conflicting => RequirementStatus::Conflicting,
                    }
                } else if requirement == "wire_discriminator" {
                    match &message.wire_discriminator {
                        Some(IdentifierAssessment::ModelSupported { .. })
                            if allow_model_supported =>
                        {
                            RequirementStatus::Resolved
                        }
                        Some(IdentifierAssessment::ModelSupported { .. }) => {
                            RequirementStatus::AssuranceRequired
                        }
                        Some(IdentifierAssessment::Unresolved { .. }) => {
                            RequirementStatus::Unresolved
                        }
                        None => RequirementStatus::Missing,
                    }
                } else {
                    // There is no graph field that binds an implementation-level
                    // fact to this requirement. Prose links alone cannot fill it.
                    RequirementStatus::Missing
                };
                if !matches!(status, RequirementStatus::Resolved) {
                    blocked.push(if matches!(status, RequirementStatus::AssuranceRequired) {
                        format!("{id}/{requirement} (explicit model-supported policy required)")
                    } else {
                        format!("{id}/{requirement}")
                    });
                }
                (requirement, status)
            })
            .collect();
        report.insert(id, statuses);
        if requirements.contains(&"wire_discriminator")
            && let Some(discriminator) = &message.wire_discriminator
        {
            discriminators.insert(id, discriminator);
        }
        selected.extend(message.declarations.iter().map(String::as_str));
        if assess {
            selected.extend(message.assertions.iter().map(String::as_str));
            selected.extend(message.relationships.iter().map(String::as_str));
            selected.extend(message.candidates.iter().map(String::as_str));
        }
    }
    if !assess && !blocked.is_empty() {
        return Err(format!(
            "Implementation-critical uncertainty: {}",
            blocked.join(", ")
        ));
    }

    // Include exact evidence, qualification nodes, and endpoints of the selected
    // claims. Endpoints do not recursively pull in unrelated assertions.
    let mut included = selected.clone();
    for discriminator in discriminators.values() {
        if let IdentifierAssessment::ModelSupported {
            proposal,
            header_evidence,
            ..
        } = discriminator
        {
            included.insert(proposal.evidence.as_str());
            included.extend(header_evidence.as_deref());
        }
    }
    if assess {
        let qualifiers: BTreeSet<_> = ir
            .graph
            .edges
            .iter()
            .filter(|edge| {
                edge.relation == EdgeKind::Qualification && selected.contains(edge.from.as_str())
            })
            .map(|edge| edge.to.as_str())
            .collect();
        selected.extend(qualifiers.iter().copied());
        included.extend(qualifiers);
    }
    let links: Vec<_> = ir
        .graph
        .edges
        .iter()
        .filter(|edge| selected.contains(edge.from.as_str()))
        .collect();
    included.extend(links.iter().map(|edge| edge.to.as_str()));
    for node in &ir.graph.nodes {
        if included.contains(node.id.as_str())
            && let NodeData::Declaration { alternatives, .. } = &node.data
        {
            for alternative in alternatives {
                included.insert(&alternative.name_evidence);
                included.insert(&alternative.declaration_evidence);
                included.extend(
                    alternative
                        .aliases
                        .iter()
                        .map(|alias| alias.evidence.as_str()),
                );
            }
        }
    }
    let nodes: Vec<_> = ir
        .graph
        .nodes
        .iter()
        .filter(|node| included.contains(node.id.as_str()))
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({
        "profile": profile,
        "source_fingerprint": ir.document.source_fingerprint,
        "ready": blocked.is_empty(),
        "requirements": report,
        "wire_discriminators": discriminators,
        "nodes": nodes,
        "edges": links
    }))
    .map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "../../tests/workflows/message_projection_test.rs"]
mod tests;
