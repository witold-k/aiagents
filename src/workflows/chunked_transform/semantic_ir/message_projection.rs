// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Structural message projection from the consolidated graph.

use super::message_identifier::{IdentifierAssessment, Offer};
use super::*;
use crate::workflows::message_semantics::{Fact, message_category, prepare_records_with_policy};

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MessageProjection {
    identity: Identity,
    pub(super) declarations: BTreeSet<String>,
    pub(super) assertions: BTreeSet<String>,
    pub(super) relationships: BTreeSet<String>,
    pub(super) candidates: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) wire_discriminator: Option<IdentifierAssessment>,
}

impl MessageProjection {
    pub(super) fn resolved_declarations(&self) -> Option<&BTreeSet<String>> {
        (self.identity == Identity::Resolved).then_some(&self.declarations)
    }

    pub(super) fn identity_status(&self) -> RequirementStatus {
        match self.identity {
            Identity::Resolved => RequirementStatus::Resolved,
            Identity::Unresolved => RequirementStatus::Unresolved,
            Identity::Conflicting => RequirementStatus::Conflicting,
        }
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
                alternative.origin.is_reviewed_catalogue()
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
pub(super) enum RequirementStatus {
    Resolved,
    Missing,
    Unresolved,
    Conflicting,
    AssuranceRequired,
    NotApplicable,
}

impl RequirementStatus {
    fn ready(self) -> bool {
        matches!(self, Self::Resolved | Self::NotApplicable)
    }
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
    "payload_encoding",
    "parameter_ownership_and_binding",
    "value_domains_and_units",
    "presence_cardinality_and_defaults",
    "payload_constraints",
    "payload_error_behavior",
    "frame_error_behavior",
    "message_behavior",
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
        message.identity_status()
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

pub(super) fn ownership_status(
    ir: &SemanticIr,
    entity: &str,
    allow_model_supported: bool,
) -> RequirementStatus {
    use crate::workflows::message_semantics::{Fact, VariantResolution};
    if ir.schema_version < FORMALIZED_MESSAGE_SCHEMA_VERSION {
        return RequirementStatus::Missing;
    }
    let subject = message_formalization::subject(entity);
    let catalogue = std::cell::OnceCell::new();
    let source_catalogue =
        || catalogue.get_or_init(|| message_catalogue::Catalogue::from_graph(&ir.graph));
    let entry = ir
        .message_index
        .as_ref()
        .and_then(|index| index.get(entity));
    if (ir
        .message_semantics
        .contains_key(&format!("{subject}:payload_contract"))
        || ir
            .message_semantics
            .contains_key(&format!("{subject}:payload_alternatives")))
        && entry.is_some_and(|entry| {
            source_catalogue()
                .cardinality_issue(entry, &ir.message_semantics, &subject)
                .is_some()
        })
    {
        return RequirementStatus::Conflicting;
    }
    if [
        message_catalogue::selector_lists::ISSUE,
        message_catalogue::minimum_frames::ISSUE,
    ]
    .iter()
    .any(|issue| {
        ir.message_semantics
            .contains_key(&format!("{subject}{issue}"))
    }) {
        return RequirementStatus::Conflicting;
    }
    if ["payload_issue", "authority_issue"].iter().any(|issue| {
        ir.message_semantics
            .contains_key(&format!("{subject}:{issue}"))
    }) {
        return RequirementStatus::Unresolved;
    }
    if let Some(record) = ir
        .message_semantics
        .get(&format!("{subject}:source_payload_issue"))
    {
        return if matches!(
            record.finding,
            crate::workflows::message_semantics::Finding::Conflicting { .. }
        ) {
            RequirementStatus::Conflicting
        } else {
            RequirementStatus::Unresolved
        };
    }
    let has_source_gap = || {
        entry.is_some_and(|message| {
            let catalogue = source_catalogue();
            !catalogue.payload_gaps(ir, entity, message).is_empty()
                || catalogue
                    .unit_conflict(message, &ir.message_semantics, &subject)
                    .is_some()
        })
    };
    if let Some((_, _, resolution)) = ir.payload_alternatives(&subject) {
        return match resolution {
            VariantResolution::Disjoint if has_source_gap() => RequirementStatus::Unresolved,
            VariantResolution::Disjoint => packet_support(
                ir,
                &[format!("{subject}:payload_alternatives")],
                allow_model_supported,
            ),
            VariantResolution::Incomplete => RequirementStatus::Unresolved,
            VariantResolution::Ambiguous => RequirementStatus::Conflicting,
        };
    }
    let mut unresolved = false;
    let prefix = format!("{subject}:");
    for (_, record) in ir
        .message_semantics
        .range(prefix.clone()..)
        .take_while(|(id, _)| id.starts_with(&prefix))
    {
        match record.finding.supported_fact() {
            Some(Fact::PayloadContract { message, .. }) if message == &subject => {
                if has_source_gap() {
                    return RequirementStatus::Unresolved;
                }
                return if record.finding.is_reviewed() || allow_model_supported {
                    RequirementStatus::Resolved
                } else {
                    RequirementStatus::AssuranceRequired
                };
            }
            Some(Fact::Parameter { message, .. }) if message == &subject => unresolved = true,
            _ => {}
        }
    }
    if unresolved {
        RequirementStatus::Unresolved
    } else {
        RequirementStatus::Missing
    }
}

fn wire_statuses(
    ir: &SemanticIr,
    entity: &str,
    message: &MessageProjection,
    allow: bool,
) -> BTreeMap<&'static str, RequirementStatus> {
    use super::message_wire_rust as rust;
    use crate::workflows::message_semantics::{
        CommentBody, Fact, TextBodyLayout, TextMessageBehavior, prepare_records_with_policy,
    };
    use RequirementStatus::*;
    let subject = message_formalization::subject(entity);
    let ownership = ownership_status(ir, entity, allow);
    let mut result: BTreeMap<_, _> = WIRE
        .iter()
        .map(|&name| (name, requirement_status(message, name, allow, ownership)))
        .collect();
    let shared = rust::fact(ir, message_wire::SYNTAX_RECORD);
    let framing = rust::fact(ir, message_framing::RECORD);
    let closure = rust::closure(ir, entity);
    let packet_use =
        message_packet_payload::record_id(&format!("{}{entity}", message_packet_payload::PREFIX));
    let has_packet_use = matches!(
        rust::fact(ir, &packet_use),
        Some(Fact::LengthDelimitedPayloadUse { .. })
    );
    let Some(Fact::TextWireMessage {
        selector, behavior, ..
    }) = rust::fact(ir, &closure[0])
    else {
        if has_packet_use {
            let roots = [packet_use];
            let status =
                if prepare_records_with_policy(&ir.message_semantics, &roots, allow).is_ok() {
                    Resolved
                } else if !allow
                    && prepare_records_with_policy(&ir.message_semantics, &roots, true).is_ok()
                {
                    AssuranceRequired
                } else {
                    Unresolved
                };
            result.insert("payload_encoding", status);
        }
        return result;
    };
    let status = |established| if established { Resolved } else { Unresolved };
    let catalogue = message_catalogue::Catalogue::from_graph(&ir.graph);
    let contract = catalogue
        .indexed_slots(message)
        .is_empty()
        .then(|| rust::positional_integer(ir, &subject))
        .flatten();
    let framing_status = match framing {
        Some(Fact::Framing {
            encoding,
            delimiters,
            field_separators,
            comment_prefix,
        }) => status(rust::grammar(
            encoding,
            delimiters,
            field_separators,
            comment_prefix.as_deref(),
        )),
        _ => Missing,
    };
    let selector_status = if !rust::selector_agrees(ir, entity, selector)
        || !rust::standard_selector_allows(ir, selector)
    {
        Conflicting
    } else if let Some(Fact::Framing {
        field_separators,
        comment_prefix,
        ..
    }) = framing
    {
        status(rust::spelling(
            selector,
            field_separators,
            comment_prefix.as_deref(),
        ))
    } else {
        Missing
    };
    result.insert("wire_discriminator", selector_status);
    result.insert("direction", Resolved);
    result.insert("wire_applicability", Resolved);
    let (integer, tail, short, layout, comment) = match shared {
        Some(Fact::TextWireSyntax {
            integer,
            tail,
            short,
            layout,
            comment,
            ..
        }) => (
            integer.is_some(),
            tail.is_some(),
            short.is_some(),
            *layout == Some(TextBodyLayout::SelectorThenDelimitedFields),
            matches!(
                (comment, framing),
                (
                    Some(CommentBody::NoComment),
                    Some(Fact::Framing {
                        comment_prefix: None,
                        ..
                    })
                ) | (
                    Some(CommentBody::PrintableAscii | CommentBody::NonemptyPrintableAscii),
                    Some(Fact::Framing {
                        comment_prefix: Some(_),
                        ..
                    })
                )
            ),
        ),
        _ => (false, false, false, false, false),
    };
    let framing_status = if framing_status.ready() {
        status(layout && comment)
    } else {
        framing_status
    };
    result.insert("framing", framing_status);
    result.insert(
        "payload_encoding",
        if has_packet_use {
            Conflicting
        } else {
            framing_status
        },
    );
    let ownership = if let Some(gap) = text_layout_source_gap(ir, message, None) {
        gap
    } else if rust::has_issue(ir, &subject) {
        Unresolved
    } else {
        status(contract.is_some())
    };
    result.insert("parameter_ownership_and_binding", ownership);
    result.insert(
        "value_domains_and_units",
        status(integer && contract.is_some()),
    );
    result.insert(
        "presence_cardinality_and_defaults",
        status(short && contract.is_some()),
    );
    result.insert(
        "payload_constraints",
        status(integer && tail && contract.is_some() && framing_status.ready()),
    );
    result.insert(
        "payload_error_behavior",
        status(integer && tail && short && contract.is_some()),
    );
    result.insert("frame_error_behavior", framing_status);
    result.insert(
        "message_behavior",
        match behavior {
            TextMessageBehavior::CodecOnly {}
                if contract.as_ref().is_some_and(|field| {
                    rust::behavior_supported(ir, &subject, field, behavior)
                }) && !rust::has_issue(ir, &subject) =>
            {
                NotApplicable
            }
            _ => status(
                contract
                    .as_ref()
                    .is_some_and(|field| rust::behavior_supported(ir, &subject, field, behavior))
                    && !rust::has_issue(ir, &subject),
            ),
        },
    );
    if prepare_records_with_policy(&ir.message_semantics, &closure, allow).is_err() {
        let assurance = if !allow
            && prepare_records_with_policy(&ir.message_semantics, &closure, true).is_ok()
        {
            AssuranceRequired
        } else {
            Unresolved
        };
        for (requirement, status) in &mut result {
            if *requirement != "identity" && status.ready() {
                *status = assurance;
            }
        }
    }
    result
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
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    wire_subrequirements: BTreeMap<&'static str, RequirementStatus>,
    wire_generation_ready: bool,
}

fn packet_support(ir: &SemanticIr, dependencies: &[String], allow: bool) -> RequirementStatus {
    if dependencies
        .iter()
        .any(|id| !ir.message_semantics.contains_key(id))
    {
        return RequirementStatus::Missing;
    }
    if prepare_records_with_policy(&ir.message_semantics, dependencies, allow).is_ok() {
        RequirementStatus::Resolved
    } else if !allow
        && prepare_records_with_policy(&ir.message_semantics, dependencies, true).is_ok()
    {
        RequirementStatus::AssuranceRequired
    } else {
        RequirementStatus::Unresolved
    }
}

fn packet_subrequirements(
    ir: &SemanticIr,
    entity: &str,
    message: &MessageProjection,
    allow: bool,
) -> BTreeMap<&'static str, RequirementStatus> {
    use crate::workflows::message_semantics::{PacketRoleMeaning, PacketRuleKind};
    use RequirementStatus::*;
    let request_payload =
        message_packet_payload::record_id(&format!("{}{entity}", message_packet_payload::PREFIX));
    let fact = |id: &str| message_wire_rust::fact(ir, id);
    let payload = if matches!(
        fact(&request_payload),
        Some(Fact::LengthDelimitedPayloadUse { .. })
    ) {
        request_payload
    } else {
        let response_payload = message_packet_payload::record_id(&format!(
            "{}{entity}",
            message_packet_payload::RESPONSE_PREFIX
        ));
        if !matches!(
            fact(&response_payload),
            Some(Fact::LengthDelimitedPayloadUse { .. })
        ) {
            return BTreeMap::new();
        }
        response_payload
    };
    let subject = message_formalization::subject(entity);
    let response = message_formalization::subject_for(
        entity,
        crate::workflows::message_semantics::PayloadDirection::Response,
    );
    let target_id = format!("{subject}:packet_rules");
    let header = message_packet_header::RECORD;
    let roles_id = message_packet_roles::RECORD;
    let roles: &[crate::workflows::message_semantics::PacketRole] = match fact(roles_id) {
        Some(Fact::PacketHeaderRoles { roles, .. }) => roles,
        _ => &[],
    };
    let fields = match fact(header) {
        Some(Fact::PacketHeader { fields, .. }) => fields.as_slice(),
        _ => &[],
    };
    let source_roles = match (
        roles.is_empty(),
        roles.iter().map(|role| role.segments.len()).sum::<usize>() == fields.len(),
    ) {
        (true, _) => Missing,
        (false, true) => packet_support(ir, &[roles_id.into()], allow),
        (false, false) => Unresolved,
    };
    let mut direction = Missing;
    if let Some(command) = roles
        .iter()
        .find(|role| matches!(role.meaning, PacketRoleMeaning::CommandCode {}))
        && roles
            .iter()
            .any(|role| matches!(role.meaning, PacketRoleMeaning::Direction { .. }))
    {
        direction = Unresolved;
        if let Some(IdentifierAssessment::ModelSupported {
            value: Literal::Integer(code),
            ..
        }) = &message.wire_discriminator
        {
            let width: u32 = fields
                .iter()
                .filter(|field| command.segments.contains(&field.evidence))
                .map(|field| u32::from(field.width))
                .sum();
            direction = if u64::try_from(*code)
                .is_ok_and(|value| value.checked_shr(width).is_none_or(|value| value == 0))
            {
                if allow {
                    packet_support(ir, &[payload.clone(), roles_id.into()], true)
                } else {
                    AssuranceRequired
                }
            } else {
                Conflicting
            };
        }
    }

    let rules = |id| match fact(id) {
        Some(Fact::PacketRules { rules, .. }) => rules.as_slice(),
        _ => &[],
    };
    let shared = rules(message_packet_rules::RECORD);
    let local = rules(&target_id);
    let partial = |present| if present { Unresolved } else { Missing };
    let empty: Vec<_> = shared
        .iter()
        .filter_map(|entry| match entry.rule {
            PacketRuleKind::EmptyTerminator { policy } => Some(policy),
            _ => None,
        })
        .collect();
    let boundary_status = if empty
        .first()
        .is_some_and(|first| empty.iter().any(|policy| policy != first))
    {
        Conflicting
    } else {
        partial(
            !empty.is_empty()
                || shared
                    .iter()
                    .any(|entry| matches!(entry.rule, PacketRuleKind::PayloadLimit { .. })),
        )
    };
    let target_has_response = local
        .iter()
        .any(|entry| matches!(entry.rule, PacketRuleKind::ResponsePayload { .. }));
    let capability = local
        .iter()
        .any(|entry| matches!(entry.rule, PacketRuleKind::DeviceCapability { .. }));
    let local_capabilities: BTreeSet<_> = local
        .iter()
        .filter_map(|entry| match &entry.rule {
            PacketRuleKind::DeviceCapability {
                capability,
                unsupported_response_codes,
            } => Some((capability, unsupported_response_codes)),
            _ => None,
        })
        .collect();
    let local_response_policies: BTreeSet<_> = local
        .iter()
        .filter_map(|entry| match entry.rule {
            PacketRuleKind::ResponsePayload { optional } => Some(optional),
            _ => None,
        })
        .collect();
    let request_id = message_packet_rules::record_id(&format!(
        "{}{entity}",
        message_packet_rules::REQUEST_PREFIX
    ));
    let cross_scope_conflict = ir.message_semantics.get(&request_id).is_some_and(|record| {
        match message_packet_rules::request_capability(record) {
            Ok(Some(request)) => local_capabilities
                .iter()
                .any(|(local, _)| local.as_str() != request),
            Err(_) => true,
            Ok(None) => false,
        }
    });
    let integrity = shared
        .iter()
        .any(|entry| matches!(entry.rule, PacketRuleKind::Integrity { .. }));
    let transport = shared.iter().any(|entry| {
        matches!(
            entry.rule,
            PacketRuleKind::EscapedEnvelope { .. } | PacketRuleKind::SingleMessageDatagram { .. }
        )
    });
    let transaction = shared.iter().any(|entry| {
        matches!(
            entry.rule,
            PacketRuleKind::StopAndWait {}
                | PacketRuleKind::Sequence { .. }
                | PacketRuleKind::ResponseTimeout { .. }
                | PacketRuleKind::InterOctetTimeout { .. }
        )
    });
    let response_payload = format!("{response}:payload_contract");
    BTreeMap::from([
        (
            "canonical_identity",
            requirement_status(message, "identity", allow, Missing),
        ),
        ("direction_and_command_code", direction),
        (
            "header_layout",
            packet_support(ir, &[payload.clone(), header.into()], allow),
        ),
        ("header_field_roles", source_roles),
        ("header_value_encoding", source_roles),
        (
            "payload_encoding",
            packet_support(ir, std::slice::from_ref(&payload), allow),
        ),
        (
            "request_payload_structure",
            packet_support(ir, &[format!("{subject}:payload_contract")], allow),
        ),
        (
            "response_payload_structure",
            packet_support(ir, &[response_payload], allow),
        ),
        (
            "request_response_applicability",
            if local_capabilities.len() > 1
                || local_response_policies.len() > 1
                || cross_scope_conflict
            {
                Conflicting
            } else if target_has_response && capability {
                packet_support(ir, &[target_id], allow)
            } else {
                partial(target_has_response || capability)
            },
        ),
        ("packet_boundaries", boundary_status),
        (
            "integrity",
            if ir
                .message_semantics
                .contains_key(message_packet_integrity::RECORD)
            {
                packet_support(ir, &[message_packet_integrity::RECORD.into()], allow)
            } else {
                partial(integrity)
            },
        ),
        ("transport_applicability", partial(transport)),
        ("transaction_behavior", partial(transaction)),
        (
            "error_behavior",
            partial(capability || transaction || integrity),
        ),
    ])
}

const PACKET_PROFILES: &[&str] = &[
    "application_request",
    "application_request_parse",
    "application_request_codec",
    "application_response",
    "application_success_response",
    "application_success_response_codec",
    "application_codec",
    "transport_envelope",
    "escaped_stream_envelope",
    "escaped_stream_frame_codec",
    "transaction",
];

type RequirementMap = BTreeMap<&'static str, RequirementStatus>;

struct ScopedPacket {
    requirements: RequirementMap,
    roots: Vec<String>,
    capability: &'static str,
    endpoint_capability: Option<String>,
}

fn application_packet(
    ir: &SemanticIr,
    entity: &str,
    common: &RequirementMap,
    allow: bool,
    direction: crate::workflows::message_semantics::PayloadDirection,
    status_policy: Option<&RequestStatusPolicy>,
) -> ScopedPacket {
    use crate::workflows::message_semantics::{
        EmptyTerminator, PacketRoleMeaning, PayloadDirection,
    };
    use RequirementStatus::*;
    use message_packet_rust::{PacketPayload, fits, width};
    let get = |key| common.get(key).copied().unwrap_or(Missing);
    let subject = message_formalization::subject_for(entity, direction);
    let (prefix, payload_requirement, boundaries) = match direction {
        PayloadDirection::Outgoing => (
            message_packet_payload::PREFIX,
            "request_payload_structure",
            "request_packet_boundaries",
        ),
        PayloadDirection::Response => (
            message_packet_payload::RESPONSE_PREFIX,
            "response_payload_structure",
            "response_packet_boundaries",
        ),
    };
    let payload = message_packet_payload::record_id(&format!("{prefix}{entity}"));
    let mut result = ScopedPacket {
        requirements: BTreeMap::from([
            ("canonical_identity", get("canonical_identity")),
            (
                "direction_and_command_code",
                get("direction_and_command_code"),
            ),
            ("header_layout", get("header_layout")),
            ("header_field_roles", get("header_field_roles")),
            ("header_value_encoding", get("header_value_encoding")),
            (
                "payload_encoding",
                packet_support(ir, std::slice::from_ref(&payload), allow),
            ),
            (payload_requirement, get(payload_requirement)),
            ("integrity", get("integrity")),
        ]),
        roots: vec![
            payload,
            message_packet_roles::RECORD.into(),
            message_packet_integrity::RECORD.into(),
        ],
        capability: "unsupported_layout",
        endpoint_capability: None,
    };
    let layout = message_packet_rust::header_segments(ir);
    let field_width = |role: fn(&PacketRoleMeaning) -> bool| {
        layout
            .as_ref()?
            .iter()
            .find(|(meaning, _)| role(meaning))
            .map(|(_, segments)| width(segments))
    };
    let status_width = field_width(|role| matches!(role, PacketRoleMeaning::ResponseStatus { .. }));
    if direction == PayloadDirection::Outgoing {
        let applicability = message_packet_rules::record_id(&format!(
            "{}{entity}",
            message_packet_rules::REQUEST_PREFIX
        ));
        if let Some(record) = ir.message_semantics.get(&applicability) {
            let status = match message_packet_rules::request_capability(record) {
                Ok(Some(capability)) => {
                    result.endpoint_capability = Some(capability.into());
                    packet_support(ir, std::slice::from_ref(&applicability), allow)
                }
                Ok(None) => Unresolved,
                Err(_) => Conflicting,
            };
            result
                .requirements
                .insert("request_endpoint_applicability", status);
            result.roots.push(applicability);
        }
        let status = match (status_width, status_policy) {
            (None, _) => Missing,
            (Some(_), None) => Unresolved,
            (Some(width), Some(policy))
                if fits(policy.value, width) && !policy.reason.trim().is_empty() =>
            {
                Resolved
            }
            (Some(_), Some(_)) => Conflicting,
        };
        result.requirements.insert("request_status_policy", status);
    } else {
        result.requirements.insert(
            "success_status",
            status_width.map_or(Missing, |_| get("header_value_encoding")),
        );
    }
    if ["authority_issue", "payload_issue"].iter().any(|issue| {
        ir.message_semantics
            .contains_key(&format!("{subject}:{issue}"))
    }) {
        result.requirements.insert(payload_requirement, Unresolved);
    }

    let payload = message_packet_rust::payload_layout(ir, &subject, direction);
    if payload.as_ref().is_some_and(|payload| {
        !message_packet_rust::agrees_with_directional_slot(ir, entity, direction, payload)
    }) {
        result.requirements.insert(payload_requirement, Conflicting);
    }
    let bound = match (
        message_wire_rust::fact(ir, message_packet_payload::RECORD),
        payload.as_ref(),
        message_packet_rules::payload_maximum(ir),
        field_width(|role| matches!(role, PacketRoleMeaning::PayloadLength {})),
    ) {
        (Some(Fact::LengthDelimitedPayload { .. }), Some(PacketPayload::Empty), _, Some(_)) => {
            result.capability = "fixed_header_empty_payload_crc16";
            Resolved
        }
        (_, _, Err(_), _) => Conflicting,
        (_, _, Ok(None), _) => Missing,
        (
            Some(Fact::LengthDelimitedPayload {
                encoding,
                terminator,
                length_includes_terminator,
            }),
            Some(PacketPayload::Enumeration { values, .. }),
            Ok(Some(limit)),
            Some(length_width),
        ) if encoding.eq_ignore_ascii_case("ascii") => {
            if values.iter().all(|value| {
                value.len() < usize::from(limit)
                    && !value.as_bytes().contains(terminator)
                    && u64::try_from(value.len() + usize::from(*length_includes_terminator))
                        .is_ok_and(|length| fits(length, length_width))
            }) {
                result.capability = "fixed_header_ascii_enumeration_crc16";
                Resolved
            } else {
                Conflicting
            }
        }
        _ => Unresolved,
    };
    result.requirements.insert(boundaries, bound);
    let empty_request =
        direction == PayloadDirection::Outgoing && matches!(payload, Some(PacketPayload::Empty));
    if direction == PayloadDirection::Response || empty_request {
        let omission = match payload {
            Some(PacketPayload::Enumeration {
                optional: false, ..
            }) => NotApplicable,
            Some(_) => match message_packet_rules::empty_termination(ir) {
                Ok(Some(EmptyTerminator::Omitted | EmptyTerminator::Optional)) => Resolved,
                Ok(Some(EmptyTerminator::Required)) => Unresolved,
                Ok(None) => Missing,
                Err(_) => Conflicting,
            },
            None => Unresolved,
        };
        result.requirements.insert(
            if empty_request {
                "empty_request_serialization"
            } else {
                "empty_response_serialization"
            },
            omission,
        );
    }
    result
}

fn checked_rule<T: PartialEq>(
    mut choices: impl Iterator<Item = T>,
    assurance: RequirementStatus,
    usable: impl FnOnce(T) -> bool,
) -> RequirementStatus {
    use RequirementStatus::*;
    let Some(value) = choices.next() else {
        return Missing;
    };
    if choices.any(|other| other != value) {
        Conflicting
    } else if usable(value) {
        assurance
    } else {
        Unresolved
    }
}

fn transaction_requirements(ir: &SemanticIr, allow: bool) -> (RequirementMap, Vec<String>) {
    use crate::workflows::message_semantics::{PacketRoleMeaning, PacketRuleKind};
    use RequirementStatus::*;
    use message_packet_rules::{RECORD, TRANSACTION_RECORD};
    use message_packet_rust::{fits, width};

    let mut roots = vec![message_packet_roles::RECORD.into()];
    let packets = [RECORD, TRANSACTION_RECORD]
        .into_iter()
        .filter_map(|id| {
            let Some(Fact::PacketRules { rules, .. }) = message_wire_rust::fact(ir, id) else {
                return None;
            };
            roots.push(id.into());
            Some(rules.as_slice())
        })
        .flatten()
        .map(|entry| &entry.rule)
        .collect::<Vec<_>>();
    let rules = || packets.iter().copied();
    let assurance = packet_support(ir, &roots, allow);
    let layout = message_packet_rust::header_segments(ir);
    let role_width = |role: fn(&PacketRoleMeaning) -> bool| {
        layout
            .as_ref()?
            .iter()
            .find(|(meaning, _)| role(meaning))
            .map(|(_, segments)| width(segments))
    };
    let sequence_width = role_width(|role| matches!(role, PacketRoleMeaning::Sequence {}));
    let status_width = role_width(|role| matches!(role, PacketRoleMeaning::ResponseStatus { .. }));
    let echo = checked_rule(
        rules().filter_map(|rule| match rule {
            PacketRuleKind::Sequence {
                echo_modality: Some(modality),
                ..
            } => Some(modality),
            _ => None,
        }),
        assurance,
        |_| true,
    );
    let sequence = checked_rule(
        rules().filter_map(|rule| match rule {
            PacketRuleKind::Sequence {
                initial,
                increment,
                echo_in_response,
                ..
            } => Some((*initial, *increment, *echo_in_response)),
            _ => None,
        }),
        if echo.ready() { assurance } else { echo },
        |(initial, increment, echo)| {
            echo && sequence_width
                .is_some_and(|bits| fits(initial, bits) && increment > 0 && fits(increment, bits))
        },
    );
    let rollover = checked_rule(
        rules().filter_map(|rule| match rule {
            PacketRuleKind::SequenceRollover { maximum, wraps_to } => Some((*maximum, *wraps_to)),
            _ => None,
        }),
        if sequence.ready() {
            assurance
        } else {
            sequence
        },
        |(maximum, wraps_to)| {
            wraps_to < maximum && sequence_width.is_some_and(|bits| fits(maximum, bits))
        },
    );
    let wait = if rules().any(|rule| matches!(rule, PacketRuleKind::StopAndWait {})) {
        assurance
    } else {
        Missing
    };
    let timeout = checked_rule(
        rules().filter_map(|rule| match rule {
            PacketRuleKind::ResponseTimeout { seconds } => Some(*seconds),
            _ => None,
        }),
        assurance,
        |seconds| seconds > 0,
    );
    let gap_comparison = checked_rule(
        rules().filter_map(|rule| match rule {
            PacketRuleKind::InterOctetTimeout {
                comparison: Some(comparison),
                ..
            } => Some(comparison),
            _ => None,
        }),
        assurance,
        |_| true,
    );
    let gap = checked_rule(
        rules().filter_map(|rule| match rule {
            PacketRuleKind::InterOctetTimeout {
                seconds,
                response_code,
                ..
            } => Some((*seconds, *response_code)),
            _ => None,
        }),
        if gap_comparison.ready() {
            assurance
        } else {
            gap_comparison
        },
        |(seconds, response)| {
            seconds > 0 && status_width.is_some_and(|bits| fits(response.into(), bits))
        },
    );
    let statuses = BTreeMap::from([
        ("sequence_correlation", sequence),
        ("sequence_rollover", rollover),
        ("stop_and_wait", wait),
        ("default_response_timeout", timeout),
        ("inter_octet_timeout", gap),
    ]);
    (statuses, roots)
}

fn packet_scope(
    ir: &SemanticIr,
    entity: &str,
    message: &MessageProjection,
    profile: &str,
    allow: bool,
    status_policy: Option<&RequestStatusPolicy>,
) -> ScopedPacket {
    use crate::workflows::message_semantics::PayloadDirection;
    use RequirementStatus::*;
    let common = packet_subrequirements(ir, entity, message, allow);
    let get = |key| common.get(key).copied().unwrap_or(Missing);
    let mut scoped = match profile {
        "application_request"
        | "application_request_parse"
        | "application_request_codec"
        | "application_codec" => application_packet(
            ir,
            entity,
            &common,
            allow,
            PayloadDirection::Outgoing,
            status_policy,
        ),
        "application_success_response" | "application_success_response_codec" => {
            application_packet(ir, entity, &common, allow, PayloadDirection::Response, None)
        }
        _ => ScopedPacket {
            requirements: BTreeMap::from([(
                "canonical_identity",
                requirement_status(message, "identity", allow, Missing),
            )]),
            roots: Vec::new(),
            capability: "unsupported_scope",
            endpoint_capability: None,
        },
    };
    if profile == "application_success_response_codec" {
        let (timing, roots) = transaction_requirements(ir, allow);
        scoped
            .requirements
            .insert("sequence_correlation", timing["sequence_correlation"]);
        scoped.roots.extend(roots);
    }
    if matches!(profile, "application_request_parse" | "application_codec") {
        scoped
            .requirements
            .insert("receive_header_policy", Unresolved);
        scoped
            .requirements
            .insert("request_decode_error_behavior", Unresolved);
        scoped.capability = "unsupported_scope";
    }
    if matches!(profile, "application_response" | "application_codec") {
        for key in [
            "header_layout",
            "header_field_roles",
            "response_payload_structure",
            "packet_boundaries",
            "integrity",
        ] {
            scoped.requirements.insert(key, get(key));
        }
        scoped
            .requirements
            .insert("response_status_policy", Unresolved);
        scoped
            .requirements
            .insert("response_payload_encoding", Unresolved);
        let subject = message_formalization::subject_for(
            entity,
            crate::workflows::message_semantics::PayloadDirection::Response,
        );
        scoped.roots.extend([
            format!("{subject}:payload_contract"),
            message_packet_roles::RECORD.into(),
            message_packet_integrity::RECORD.into(),
        ]);
    }
    if matches!(profile, "transport_envelope" | "transaction") {
        scoped.roots.push(message_packet_rules::RECORD.into());
        if profile == "transport_envelope" {
            scoped
                .requirements
                .insert("transport_profile_selection", Unresolved);
            scoped
                .requirements
                .insert("transport_applicability", get("transport_applicability"));
        } else {
            let subject = message_formalization::subject(entity);
            scoped.roots.push(format!("{subject}:packet_rules"));
            for key in [
                "request_response_applicability",
                "transaction_behavior",
                "error_behavior",
            ] {
                scoped.requirements.insert(key, get(key));
            }
            let (timing, roots) = transaction_requirements(ir, allow);
            let timing_statuses = |status| timing.values().any(|observed| *observed == status);
            let timing_status = if timing_statuses(Conflicting) {
                Conflicting
            } else if timing.values().all(|status| status.ready()) {
                Resolved
            } else if timing
                .values()
                .all(|status| status.ready() || *status == AssuranceRequired)
            {
                AssuranceRequired
            } else {
                Unresolved
            };
            scoped
                .requirements
                .insert("timing_and_sequence", timing_status);
            scoped.requirements.extend(timing);
            scoped.roots.extend(roots);
        }
    }
    if matches!(
        profile,
        "escaped_stream_envelope" | "escaped_stream_frame_codec"
    ) {
        let id = message_packet_rules::STREAM_RECORD;
        scoped.roots.push(id.into());
        let status = match message_packet_rules::complete_envelope(ir) {
            Ok(Some(_)) => {
                scoped.capability = "escaped_byte_stream_encoder";
                packet_support(ir, &scoped.roots, allow)
            }
            Ok(None) if ir.message_semantics.contains_key(id) => Unresolved,
            Ok(None) => Missing,
            Err(_) => Conflicting,
        };
        for key in [
            "escape_substitutions",
            "transport_boundaries",
            "integrity_ordering",
        ] {
            scoped.requirements.insert(key, status);
        }
        if profile == "escaped_stream_frame_codec" {
            let receive = message_packet_rules::STREAM_RECEIVE_RECORD.to_owned();
            let receive_status = packet_support(ir, std::slice::from_ref(&receive), allow);
            scoped
                .requirements
                .insert("incoming_escape_substitutions", receive_status);
            scoped
                .requirements
                .insert("empty_delimiter_handling", receive_status);
            scoped.roots.push(receive);
            scoped.capability = if receive_status == Missing {
                "unsupported_receive_rules"
            } else {
                "bounded_escaped_stream_frame_codec"
            };
        }
    }
    scoped.roots.sort_unstable();
    scoped.roots.dedup();
    let closure = packet_support(ir, &scoped.roots, allow);
    scoped.requirements.insert("dependency_closure", closure);
    scoped
}

fn text_codec_scope(
    ir: &SemanticIr,
    entity: &str,
    message: &MessageProjection,
    allow: bool,
    receive: bool,
) -> ScopedPacket {
    use RequirementStatus::*;
    let subject = message_formalization::subject(entity);
    let key = message_wire::record_id(&format!("{}{entity}", message_wire::CODEC_PREFIX));
    let layout = message_wire_rust::text_payload(ir, &subject);
    let needs_decimal = layout.as_ref().is_some_and(|layout| layout.has_decimal());
    let mut roots = vec![key.clone()];
    if !receive {
        roots.push(format!("{subject}:payload_contract"));
    }
    if needs_decimal {
        roots.push(message_wire::DECIMAL_RECORD.into());
    }
    if receive
        && ir
            .message_semantics
            .contains_key(super::message_comment_grammar::RECORD)
        && matches!(message_wire_rust::fact(ir, &key), Some(Fact::TextWireUse { syntax, .. }) if syntax == message_wire::SYNTAX_RECORD)
    {
        roots.push(super::message_comment_grammar::RECORD.into());
    }
    let supports = |id: &str| packet_support(ir, &[id.into()], allow);
    let mut scoped = ScopedPacket {
        requirements: BTreeMap::from([
            (
                "canonical_identity",
                requirement_status(message, "identity", allow, Missing),
            ),
            ("payload_contract", ownership_status(ir, entity, allow)),
            ("wire_applicability", supports(&key)),
            ("framing", Missing),
            (
                "payload_wire_syntax",
                if needs_decimal {
                    supports(message_wire::DECIMAL_RECORD)
                } else {
                    Missing
                },
            ),
            ("dependency_closure", packet_support(ir, &roots, allow)),
        ]),
        roots,
        capability: "unsupported_text_payload_layout",
        endpoint_capability: None,
    };
    let indexed_slots = message_catalogue::Catalogue::from_graph(&ir.graph).indexed_slots(message);
    if !indexed_slots.is_empty() {
        let matched = layout.as_ref().is_some_and(|layout| {
            indexed_slots
                .iter()
                .all(|(prefix, observed)| layout.covers_indexed_slot(prefix, observed))
        });
        scoped.requirements.insert(
            "indexed_payload_bindings",
            if matched { Resolved } else { Conflicting },
        );
    }
    if let Some(Fact::TextWireUse {
        syntax, selector, ..
    }) = message_wire_rust::fact(ir, &key)
    {
        if let Some(status) = text_layout_source_gap(ir, message, layout.as_ref()) {
            scoped.requirements.insert("payload_contract", status);
        }
        if !message_wire_rust::selector_agrees(ir, entity, selector)
            || !message_wire_rust::standard_selector_allows(ir, selector)
        {
            scoped
                .requirements
                .insert("wire_applicability", Conflicting);
        }
        let codec_frame = message_wire_rust::frame(ir, syntax, selector);
        if !receive && codec_frame.is_some() {
            scoped
                .requirements
                .insert("scope_applicability", NotApplicable);
        }
        let frame = if receive {
            codec_frame
        } else {
            message_wire_rust::outbound_frame(ir, syntax, selector)
        };
        if let Some(frame) = frame {
            scoped.requirements.insert("framing", supports(syntax));
            let separator = message_wire_rust::fraction_separator(ir, syntax);
            let syntax_status = match layout {
                Some(_) if needs_decimal && separator.is_none() => Missing,
                Some(layout)
                    if if receive {
                        frame.supports_payload(separator, &layout)
                    } else {
                        frame.supports_outbound_payload(separator, &layout)
                    } =>
                {
                    scoped.capability = layout.capability();
                    if needs_decimal {
                        supports(message_wire::DECIMAL_RECORD)
                    } else {
                        supports(syntax)
                    }
                }
                Some(_) => Conflicting,
                None => Unresolved,
            };
            scoped
                .requirements
                .insert("payload_wire_syntax", syntax_status);
        } else {
            scoped.requirements.insert("framing", Unresolved);
        }
    }
    scoped
}

fn text_outbound_empty_scope(
    ir: &SemanticIr,
    entity: &str,
    message: &MessageProjection,
    allow: bool,
) -> ScopedPacket {
    use RequirementStatus::*;
    let subject = message_formalization::subject(entity);
    let key = message_wire::record_id(&format!("{}{entity}", message_wire::CODEC_PREFIX));
    let mut scoped = ScopedPacket {
        requirements: BTreeMap::new(),
        roots: vec![key.clone(), format!("{subject}:payload_contract")],
        capability: "empty_text_frame_encoder",
        endpoint_capability: None,
    };
    let layout = message_wire_rust::text_payload(ir, &subject);
    let catalogue = message_catalogue::Catalogue::from_graph(&ir.graph);
    let ownership = if !catalogue.indexed_slots(message).is_empty() {
        Conflicting
    } else {
        text_layout_source_gap(ir, message, layout.as_ref())
            .unwrap_or_else(|| ownership_status(ir, entity, allow))
    };
    let framing = match message_wire_rust::fact(ir, message_framing::RECORD) {
        Some(Fact::EmptyTextOutboundFraming { .. }) => {
            if message_wire_rust::outbound_empty_frame(ir, entity).is_some() {
                packet_support(ir, &[message_framing::RECORD.into()], allow)
            } else {
                Unresolved
            }
        }
        Some(Fact::Framing { .. }) => NotApplicable,
        _ => Missing,
    };
    scoped.requirements.extend([
        (
            "canonical_identity",
            requirement_status(message, "identity", allow, Missing),
        ),
        ("payload_contract", ownership),
        ("wire_applicability", packet_support(ir, &[key], allow)),
        ("scope_applicability", framing),
        (
            "dependency_closure",
            packet_support(ir, &scoped.roots, allow),
        ),
    ]);
    scoped
}

fn text_layout_source_gap(
    ir: &SemanticIr,
    message: &MessageProjection,
    layout: Option<&message_wire_rust::TextPayload<'_>>,
) -> Option<RequirementStatus> {
    let catalogue = message_catalogue::Catalogue::from_graph(&ir.graph);
    let slots = catalogue.named_slots(message);
    if catalogue.authority_gap(message).is_some() {
        Some(RequirementStatus::Unresolved)
    } else if !slots.is_empty() && !layout.is_some_and(|layout| layout.covers_named_slots(&slots)) {
        // A named slot in the original declaration must be represented before lowering.
        Some(RequirementStatus::Conflicting)
    } else {
        None
    }
}

// Canonical IR validates the subject IDs, dependencies and original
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
        let subject = match record.finding.supported_fact() {
            Some(
                Fact::Parameter { message, .. }
                | Fact::PayloadContract { message, .. }
                | Fact::PayloadAlternatives { message, .. }
                | Fact::Cardinality { message, .. }
                | Fact::OpenCardinality { message, .. }
                | Fact::BehaviorRule { message, .. }
                | Fact::TextWireMessage { message, .. }
                | Fact::LengthDelimitedPayloadUse { message, .. }
                | Fact::PacketRules {
                    subject: message, ..
                }
                | Fact::OperativeDefinition { message }
                | Fact::Relationship { from: message, .. },
            ) => Some(message.as_str()),
            _ if matches!(
                record.finding,
                Finding::Unknown { .. } | Finding::Conflicting { .. }
            ) && record.requires.len() == 1 =>
            {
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
    use crate::workflows::message_semantics::Fact;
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
        let wire_requirements = wire_statuses(ir, id, message, false);
        let typed_records = typed.remove(id.as_str()).unwrap_or_default();
        let owned_parameters = typed_records
            .iter()
            .filter_map(|(&id, &record)| {
                matches!(
                    record.finding.supported_fact(),
                    Some(Fact::Parameter { .. })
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
                wire_generation_ready: wire_requirements.values().all(|status| status.ready()),
                wire_requirements,
                wire_subrequirements: packet_subrequirements(ir, id, message, false),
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
        let shared_wire_records: BTreeMap<_, _> = [
            message_framing::RECORD,
            message_wire::SYNTAX_RECORD,
            message_packet_payload::RECORD,
            message_packet_header::RECORD,
            message_packet_roles::RECORD,
            message_packet_rules::RECORD,
        ]
        .into_iter()
        .filter_map(|id| ir.message_semantics.get(id).map(|record| (id, record)))
        .collect();
        witnesses.extend(
            shared_wire_records
                .values()
                .flat_map(|record| record.evidence.iter().map(String::as_str)),
        );
        let evidence: BTreeMap<_, _> = witnesses.into_iter().map(|id| (id, nodes[id])).collect();
        return serde_json::to_string_pretty(&serde_json::json!({
            "messages": messages,
            "equivalence_reviews": equivalences,
            "unbound_references": unbound_references,
            "qualifications": qualifications,
            "claim_edges": claim_edges,
            "shared_wire_records": shared_wire_records,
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
            .filter(|(_, status)| !status.ready())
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
    status_policy: Option<&RequestStatusPolicy>,
) -> Result<String, String> {
    let text_codec = profile == "text_frame_codec";
    let text_encoder = profile == "text_frame_encoder";
    let text_outbound = profile == "text_empty_frame_encoder";
    let scoped_profile =
        PACKET_PROFILES.contains(&profile) || text_codec || text_encoder || text_outbound;
    let full = matches!(profile, "wire" | "complete_message");
    let requirements = match profile {
        "identity" => IDENTITY,
        "discriminator" => DISCRIMINATOR,
        "payload" => PAYLOAD,
        "wire" | "complete_message" => WIRE,
        "behavior" => BEHAVIOR,
        _ if scoped_profile => DISCRIMINATOR,
        _ => return Err(format!("Unknown message task profile {profile}")),
    };
    if roots.is_empty() {
        return Err("Select at least one message identity".into());
    }
    let mut report = BTreeMap::new();
    let mut discriminators = BTreeMap::new();
    let mut selected = BTreeSet::new();
    let mut blocked = Vec::new();
    let mut wire_records = BTreeMap::<String, Record>::new();
    let mut wire_subrequirements = BTreeMap::new();
    let mut scoped_dependencies = BTreeMap::new();
    let mut capabilities = BTreeMap::new();
    let mut endpoint_capabilities = BTreeMap::new();
    for id in roots.iter().collect::<BTreeSet<_>>() {
        let message = ir
            .message_index
            .as_ref()
            .and_then(|index| index.get(id))
            .ok_or_else(|| format!("Unknown projected message identity {id}"))?;
        let ownership = ownership_status(ir, id, allow_model_supported);
        let statuses: BTreeMap<_, _> = if scoped_profile {
            let scoped = if text_codec || text_encoder {
                text_codec_scope(ir, id, message, allow_model_supported, text_codec)
            } else if text_outbound {
                text_outbound_empty_scope(ir, id, message, allow_model_supported)
            } else {
                packet_scope(
                    ir,
                    id,
                    message,
                    profile,
                    allow_model_supported,
                    status_policy,
                )
            };
            let present = scoped
                .roots
                .iter()
                .filter(|root| ir.message_semantics.contains_key(*root))
                .cloned()
                .collect::<Vec<_>>();
            if let Ok(context) = prepare_records_with_policy(
                &ir.message_semantics,
                &present,
                allow_model_supported || assess,
            ) {
                wire_records.extend(
                    serde_json::from_str::<BTreeMap<String, Record>>(&context)
                        .map_err(|error| error.to_string())?,
                );
            }
            scoped_dependencies.insert(id, scoped.roots);
            capabilities.insert(id, scoped.capability);
            if let Some(capability) = scoped.endpoint_capability {
                endpoint_capabilities.insert(id, capability);
            }
            scoped.requirements
        } else if full {
            let statuses = wire_statuses(ir, id, message, allow_model_supported);
            let mut closure = message_wire_rust::closure(ir, id);
            let packet_use = message_packet_payload::record_id(&format!(
                "{}{id}",
                message_packet_payload::PREFIX
            ));
            if !ir.message_semantics.contains_key(&closure[0]) {
                closure = vec![packet_use];
                let diagnostics = packet_subrequirements(ir, id, message, allow_model_supported);
                if !diagnostics.is_empty() {
                    let subject = message_formalization::subject(id);
                    let response = message_formalization::subject_for(
                        id,
                        crate::workflows::message_semantics::PayloadDirection::Response,
                    );
                    closure.extend(
                        [
                            message_packet_header::RECORD.into(),
                            message_packet_roles::RECORD.into(),
                            message_packet_rules::RECORD.into(),
                            message_packet_integrity::RECORD.into(),
                            format!("{subject}:packet_rules"),
                            format!("{response}:payload_contract"),
                        ]
                        .into_iter()
                        .filter(|id| ir.message_semantics.contains_key(id)),
                    );
                    wire_subrequirements.insert(id, diagnostics);
                }
            }
            if let Ok(context) = crate::workflows::message_semantics::prepare_records_with_policy(
                &ir.message_semantics,
                &closure,
                allow_model_supported || assess,
            ) {
                wire_records.extend(
                    serde_json::from_str::<BTreeMap<String, Record>>(&context)
                        .map_err(|error| error.to_string())?,
                );
            }
            statuses
        } else {
            requirements
                .iter()
                .map(|&requirement| {
                    (
                        requirement,
                        requirement_status(message, requirement, allow_model_supported, ownership),
                    )
                })
                .collect()
        };
        for (&requirement, status) in &statuses {
            if !status.ready() {
                blocked.push(if matches!(status, RequirementStatus::AssuranceRequired) {
                    format!("{id}/{requirement} (explicit model-supported policy required)")
                } else {
                    format!("{id}/{requirement}")
                });
            }
        }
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
    included.extend(
        wire_records
            .values()
            .flat_map(|record| record.evidence.iter().map(String::as_str)),
    );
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
    let mut context = serde_json::json!({
        "profile": profile,
        "source_fingerprint": ir.document.source_fingerprint,
        "ready": blocked.is_empty(),
        "requirements": report,
        "wire_discriminators": discriminators,
        "nodes": nodes,
        "edges": links
    });
    if full {
        context["records"] = serde_json::json!(wire_records);
        if !wire_subrequirements.is_empty() {
            context["wire_subrequirements"] = serde_json::json!(wire_subrequirements);
        }
        context["assurance_policy"] = serde_json::json!(if allow_model_supported {
            "model_supported"
        } else {
            "reviewed"
        });
        if wire_subrequirements.is_empty() {
            context["implementation_scope"] = serde_json::json!(
                "one complete application message frame, with local codec errors and any source-defined message effect exposed to the caller"
            );
            context["implementation_policy"] = serde_json::json!({
                "malformed_frame_or_value": "typed local decode error",
                "integer_api": "arbitrary-length canonical decimal",
                "serialization": "use a space when permitted and the shortest permitted frame ending"
            });
        } else {
            context["implementation_scope"] = serde_json::json!(
                "application packet and separately assessed transport constraints"
            );
        }
    }
    if scoped_profile {
        context["generation_scope"] = serde_json::json!(profile);
        context["assurance_policy"] = serde_json::json!(if allow_model_supported {
            "model_supported"
        } else {
            "reviewed"
        });
        context["records"] = serde_json::json!(wire_records);
        context["dependency_roots"] = serde_json::json!(scoped_dependencies);
        context["generator_capability"] = serde_json::json!(capabilities);
        if matches!(profile, "application_request" | "application_request_codec") {
            context["implementation_policy"] = serde_json::json!({
                "request_status": status_policy,
                "request_status_source_status": "unresolved",
                "caller_responsibilities": ["sequence allocation", "endpoint applicability", "transport"]
            });
            if !endpoint_capabilities.is_empty() {
                context["required_endpoint_capabilities"] =
                    serde_json::json!(endpoint_capabilities);
            }
            if profile == "application_request_codec" {
                context["implementation_policy"]["decode_scope"] = serde_json::json!(
                    "one packet in the current source version with the selected outgoing status value"
                );
            }
        }
        if matches!(
            profile,
            "application_success_response" | "application_success_response_codec"
        ) {
            context["implementation_policy"] = serde_json::json!({
                "status": "source-defined success",
                "protocol_version": "current source version",
                "empty_optional_payload": "omit the terminator where all applicable clauses permit omission",
                "caller_responsibilities": ["provide the sequence and confirm transaction success", "transport"]
            });
            if profile == "application_success_response_codec" {
                context["implementation_policy"]["decode_scope"] = serde_json::json!({
                    "expect": "current-version response with source-defined success status, matching command and caller-supplied sequence",
                    "blank_wire_profile": "the common allowed omitted-terminator representation",
                    "other_statuses": "outside the successful reply codec",
                });
            }
        }
        if profile == "escaped_stream_envelope" {
            context["implementation_policy"] = serde_json::json!({
                "direction": "outgoing",
                "caller_responsibilities": ["application packet construction and integrity", "physical transport selection and I/O"]
            });
        }
        if profile == "escaped_stream_frame_codec" {
            context["implementation_policy"] = serde_json::json!({
                "decoder_input": "one bounded stream frame with a caller-supplied decoded size limit",
                "empty_delimiters": "ignore",
                "malformed_escape": "typed local decode error",
                "caller_responsibilities": ["stream buffering and resynchronization", "application packet validation", "physical transport selection and I/O"]
            });
        }
        if text_codec {
            context["implementation_policy"] = serde_json::json!({
                "decimal_api": "lossless canonical text",
                "caller_responsibilities": ["endpoint selection and behavior", "transport"]
            });
            if capabilities
                .values()
                .any(|capability| *capability == "single_named_decimal")
            {
                context["implementation_policy"]["repeated_named_field"] =
                    serde_json::json!("reject");
            }
        }
        if profile == "transaction" {
            context["implementation_policy"] = serde_json::json!({
                "default_response_timeout": "the ordinary source timeout, with deployment alternatives assessed separately",
                "comparison_modalities": "retain the source comparison and obligation for each admitted rule"
            });
        }
    }
    if profile == "complete_message" {
        context["generation_scope"] = serde_json::json!(profile);
    }
    serde_json::to_string_pretty(&context).map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "../../../../tests/workflows/message_projection_test.rs"]
mod tests;
