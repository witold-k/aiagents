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

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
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

fn requirement_status(
    message: &MessageProjection,
    requirement: &str,
    allow_model_supported: bool,
    ownership: RequirementStatus,
) -> RequirementStatus {
    if requirement == "identity" {
        match message.identity {
            Identity::Resolved => RequirementStatus::Resolved,
            Identity::Unresolved => RequirementStatus::Unresolved,
            Identity::Conflicting => RequirementStatus::Conflicting,
        }
    } else if requirement == "wire_discriminator" {
        match &message.wire_discriminator {
            Some(IdentifierAssessment::ModelSupported { .. }) if allow_model_supported => {
                RequirementStatus::Resolved
            }
            Some(IdentifierAssessment::ModelSupported { .. }) => {
                RequirementStatus::AssuranceRequired
            }
            Some(IdentifierAssessment::Unresolved { .. }) => RequirementStatus::Unresolved,
            None => RequirementStatus::Missing,
        }
    } else if requirement == "parameter_ownership_and_binding" {
        ownership
    } else {
        // There is no graph field that binds an implementation-level
        // fact to this requirement. Prose links alone cannot fill it.
        RequirementStatus::Missing
    }
}

fn ownership_status(
    ir: &SemanticIr,
    entity: &str,
    allow_model_supported: bool,
) -> RequirementStatus {
    use crate::workflows::message_semantics::{Fact, Finding};
    if ir.schema_version != FORMALIZED_MESSAGE_SCHEMA_VERSION {
        return RequirementStatus::Missing;
    }
    let subject = message_formalization::subject(entity);
    if ["payload_issue", "authority_issue"].iter().any(|issue| {
        ir.message_semantics
            .contains_key(&format!("{subject}:{issue}"))
    }) {
        return RequirementStatus::Unresolved;
    }
    let mut unresolved = false;
    let prefix = format!("{subject}:");
    for (_, record) in ir
        .message_semantics
        .range(prefix.clone()..)
        .take_while(|(id, _)| id.starts_with(&prefix))
    {
        match &record.finding {
            Finding::ModelSupported {
                fact: Fact::PayloadContract { message, .. },
            } if message == &subject => {
                return if allow_model_supported {
                    RequirementStatus::Resolved
                } else {
                    RequirementStatus::AssuranceRequired
                };
            }
            Finding::ModelSupported {
                fact: Fact::Parameter { message, .. },
            } if message == &subject => unresolved = true,
            _ => {}
        }
    }
    if unresolved {
        RequirementStatus::Unresolved
    } else {
        RequirementStatus::Missing
    }
}

#[derive(Serialize)]
struct InventoryEntry<'a> {
    canonical_identity: Option<&'a str>,
    source_declaration_count: usize,
    identity_status: Identity,
    names: BTreeSet<&'a str>,
    same_spelling_peers: BTreeSet<&'a str>,
    declarations: BTreeMap<&'a str, &'a [DeclarationAlternative]>,
    supported_assertions: BTreeMap<&'a str, &'a NodeData>,
    unresolved_candidates: BTreeMap<&'a str, &'a NodeData>,
    relationships: BTreeMap<&'a str, &'a NodeData>,
    wire_discriminator: Option<&'a IdentifierAssessment>,
    owned_parameters: BTreeMap<&'a str, &'a Record>,
    typed_records: BTreeMap<&'a str, &'a Record>,
    wire_requirements: BTreeMap<&'static str, RequirementStatus>,
    wire_generation_ready: bool,
}

// Automatic IR validates the subject IDs, dependencies and original
// evidence of typed records. Standalone sidecar IDs are a different namespace.
fn typed_by_entity(ir: &SemanticIr) -> BTreeMap<&str, BTreeMap<&str, &Record>> {
    use crate::workflows::message_semantics::{Fact, Finding};
    let mut result = BTreeMap::<_, BTreeMap<_, _>>::new();
    if ir.message_index.is_none() {
        return result;
    }
    let mut subjects = BTreeMap::new();
    for (id, record) in &ir.message_semantics {
        if let Finding::Structural {
            fact: Fact::Subject { entity, .. },
        } = &record.finding
        {
            subjects.insert(id.as_str(), entity.as_str());
            result
                .entry(entity.as_str())
                .or_default()
                .insert(id.as_str(), record);
        }
    }
    for (id, record) in &ir.message_semantics {
        let subject = match &record.finding {
            Finding::ModelSupported {
                fact:
                    Fact::Parameter { message, .. }
                    | Fact::PayloadContract { message, .. }
                    | Fact::Cardinality { message, .. }
                    | Fact::BehaviorRule { message, .. }
                    | Fact::OperativeDefinition { message },
            } => Some(message.as_str()),
            Finding::Unknown { .. } if record.requires.len() == 1 => {
                record.requires.first().map(String::as_str)
            }
            _ => None,
        };
        if let Some(entity) = subject.and_then(|id| subjects.get(id)) {
            result
                .entry(*entity)
                .or_default()
                .insert(id.as_str(), record);
        }
    }
    result
}

pub(super) fn inspect(ir: &SemanticIr, machine_readable: bool) -> Result<String, String> {
    use crate::workflows::message_semantics::{Fact, Finding};
    use std::fmt::Write;

    let nodes: BTreeMap<_, _> = ir
        .graph
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), &n.data))
        .collect();
    let mut typed = typed_by_entity(ir);
    let projected;
    let index = match &ir.message_index {
        Some(index) => index,
        None => {
            projected = project(&ir.graph);
            &projected
        }
    };
    fn select<'a>(
        nodes: &BTreeMap<&str, &'a NodeData>,
        ids: &'a BTreeSet<String>,
    ) -> BTreeMap<&'a str, &'a NodeData> {
        ids.iter()
            .map(|id| (id.as_str(), nodes[id.as_str()]))
            .collect()
    }
    let mut by_name = BTreeMap::<_, BTreeSet<_>>::new();
    let mut messages = BTreeMap::new();
    for (id, message) in index {
        let declarations: BTreeMap<_, _> = message
            .declarations
            .iter()
            .filter_map(|id| {
                let NodeData::Declaration { alternatives, .. } = nodes[id.as_str()] else {
                    return None;
                };
                Some((id.as_str(), alternatives.as_slice()))
            })
            .collect();
        let names: BTreeSet<_> = declarations
            .values()
            .flat_map(|alternatives| {
                alternatives.iter().flat_map(|alternative| {
                    std::iter::once(alternative.name.as_str())
                        .chain(alternative.aliases.iter().map(|alias| alias.name.as_str()))
                })
            })
            .collect();
        for name in &names {
            by_name.entry(*name).or_default().insert(id.as_str());
        }
        let ownership = ownership_status(ir, id, false);
        let wire_requirements: BTreeMap<_, _> = WIRE
            .iter()
            .map(|&name| (name, requirement_status(message, name, false, ownership)))
            .collect();
        let typed_records = typed.remove(id.as_str()).unwrap_or_default();
        let owned_parameters = typed_records
            .iter()
            .filter_map(|(&id, &record)| {
                matches!(
                    record.finding,
                    Finding::ModelSupported {
                        fact: Fact::Parameter { .. }
                    }
                )
                .then_some((id, record))
            })
            .collect();
        messages.insert(
            id.as_str(),
            InventoryEntry {
                canonical_identity: (message.identity == Identity::Resolved).then_some(id),
                source_declaration_count: declarations.len(),
                identity_status: message.identity,
                names,
                same_spelling_peers: BTreeSet::new(),
                declarations,
                supported_assertions: select(&nodes, &message.assertions),
                unresolved_candidates: select(&nodes, &message.candidates),
                relationships: select(&nodes, &message.relationships),
                wire_discriminator: message.wire_discriminator.as_ref(),
                owned_parameters,
                typed_records,
                wire_generation_ready: wire_requirements
                    .values()
                    .all(|status| *status == RequirementStatus::Resolved),
                wire_requirements,
            },
        );
    }
    for (id, message) in &mut messages {
        message.same_spelling_peers.extend(
            message
                .names
                .iter()
                .flat_map(|name| &by_name[name])
                .copied()
                .filter(|peer| peer != id),
        );
    }

    let mut outgoing = BTreeMap::<_, Vec<_>>::new();
    for edge in &ir.graph.edges {
        outgoing.entry(edge.from.as_str()).or_default().push(edge);
    }
    let links = |id: &str| outgoing.get(id).map(Vec::as_slice).unwrap_or_default();
    let equivalences: BTreeMap<_, _> = nodes
        .iter()
        .filter(|(_, data)| matches!(data, NodeData::Equivalence { .. }))
        .map(|(&id, data)| (id, serde_json::json!({"review": data, "edges": links(id)})))
        .collect();
    let unbound_references: BTreeMap<_, _> = nodes
        .iter()
        .filter(|(id, data)| {
            matches!(
                data,
                NodeData::Relationship {
                    reference: Some(_),
                    ..
                }
            ) && !links(id)
                .iter()
                .any(|edge| edge.relation == EdgeKind::TargetCandidate)
        })
        .map(|(&id, data)| {
            (
                id,
                serde_json::json!({"reference": data, "edges": links(id)}),
            )
        })
        .collect();
    if machine_readable {
        let claims: BTreeSet<_> = equivalences
            .keys()
            .chain(unbound_references.keys())
            .copied()
            .chain(messages.values().flat_map(|message| {
                message
                    .supported_assertions
                    .keys()
                    .chain(message.unresolved_candidates.keys())
                    .chain(message.relationships.keys())
                    .copied()
            }))
            .collect();
        let qualification_ids: BTreeSet<_> = claims
            .iter()
            .flat_map(|id| links(id))
            .filter(|edge| edge.relation == EdgeKind::Qualification)
            .map(|edge| edge.to.as_str())
            .collect();
        let qualifications: BTreeMap<_, _> = qualification_ids
            .iter()
            .map(|&id| (id, nodes[id]))
            .collect();
        let claim_edges: Vec<_> = claims
            .union(&qualification_ids)
            .flat_map(|id| links(id))
            .collect();
        let mut witnesses: BTreeSet<_> = claim_edges
            .iter()
            .filter_map(|edge| {
                matches!(edge.relation, EdgeKind::Evidence { .. }).then_some(edge.to.as_str())
            })
            .collect();
        for message in messages.values() {
            for declaration in message
                .declarations
                .values()
                .flat_map(|alternatives| alternatives.iter())
            {
                witnesses.insert(&declaration.name_evidence);
                witnesses.insert(&declaration.declaration_evidence);
                witnesses.extend(
                    declaration
                        .aliases
                        .iter()
                        .map(|alias| alias.evidence.as_str()),
                );
            }
            witnesses.extend(
                message
                    .typed_records
                    .values()
                    .flat_map(|record| record.evidence.iter().map(String::as_str)),
            );
            if let Some(IdentifierAssessment::ModelSupported {
                proposal,
                header_evidence,
                ..
            }) = &message.wire_discriminator
            {
                witnesses.insert(&proposal.evidence);
                witnesses.extend(header_evidence.as_deref());
            }
        }
        let evidence: BTreeMap<_, _> = witnesses.into_iter().map(|id| (id, nodes[id])).collect();
        return serde_json::to_string_pretty(&serde_json::json!({
            "messages": messages,
            "equivalence_reviews": equivalences,
            "unbound_references": unbound_references,
            "qualifications": qualifications,
            "claim_edges": claim_edges,
            "evidence": evidence,
        }))
        .map_err(|error| error.to_string());
    }

    let mut summary = format!(
        "{} message entries, {} equivalence reviews, {} unbound references\n",
        messages.len(),
        equivalences.len(),
        unbound_references.len()
    );
    for (id, message) in messages {
        let blocked = message
            .wire_requirements
            .iter()
            .filter(|(_, status)| **status != RequirementStatus::Resolved)
            .map(|(&name, _)| name)
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(summary,
            "{id} {:?} {:?} | {} declarations, {} parameters, {} supported assertions, {} candidates, {} relationships | wire: {}",
            message.names, message.identity_status, message.declarations.len(),
            message.owned_parameters.len(), message.supported_assertions.len(),
            message.unresolved_candidates.len(), message.relationships.len(),
            if message.wire_generation_ready { "ready".into() } else { format!("blocked ({blocked})") },
        ).unwrap();
        if let Some(discriminator) = message.wire_discriminator {
            writeln!(summary, "  Wire discriminator {:?}", discriminator).unwrap();
        }
        if !message.same_spelling_peers.is_empty() {
            writeln!(
                summary,
                "  Same spelling, equivalence unproven {:?}",
                message.same_spelling_peers
            )
            .unwrap();
        }
    }
    Ok(summary)
}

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
        let ownership = ownership_status(ir, id, allow_model_supported);
        let statuses: BTreeMap<_, _> = requirements
            .iter()
            .map(|&requirement| {
                let status =
                    requirement_status(message, requirement, allow_model_supported, ownership);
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

    // Carry the reviewed link that justified a canonical group's membership
    // alongside the original declarations and witnesses.
    let supported_equivalences: BTreeSet<_> = ir
        .graph
        .nodes
        .iter()
        .filter_map(|node| {
            matches!(
                node.data,
                NodeData::Equivalence {
                    status: EquivalenceStatus::Supported
                }
            )
            .then_some(node.id.as_str())
        })
        .collect();
    let canonical_proofs: BTreeSet<_> = ir
        .graph
        .edges
        .iter()
        .filter_map(|edge| {
            (edge.relation == EdgeKind::EquivalenceSource
                && selected.contains(edge.to.as_str())
                && supported_equivalences.contains(edge.from.as_str()))
            .then_some(edge.from.as_str())
        })
        .collect();
    selected.extend(canonical_proofs);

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
