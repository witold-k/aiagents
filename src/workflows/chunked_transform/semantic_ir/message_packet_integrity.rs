// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Bind an admitted integrity reference to a calculation and worked packet octets.

use super::*;
use crate::workflows::message_semantics::{
    Fact, Finding, IntegrityAlgorithm, OctetOrder, PacketHeaderField, PacketRole,
    PacketRoleMeaning, PacketRuleKind,
};

pub(super) const RECORD: &str = "message_semantic:document_packet_integrity";

fn node<'a>(ir: &'a SemanticIr, id: &str) -> Option<&'a NodeData> {
    let nodes = &ir.graph.nodes;
    let index = nodes
        .binary_search_by(|node| node.id.as_str().cmp(id))
        .ok()?;
    Some(&nodes[index].data)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Segment {
    pub(super) byte_offset: u8,
    pub(super) low_bit: u8,
    pub(super) width: u8,
}

pub(super) fn segments(fields: &[PacketHeaderField], role: &PacketRole) -> Option<Vec<Segment>> {
    role.segments
        .iter()
        .map(|witness| {
            let field = fields.iter().find(|field| field.evidence == *witness)?;
            Some(Segment {
                byte_offset: field.byte_offset,
                low_bit: field.low_bit,
                width: field.width,
            })
        })
        .collect()
}

fn extract(header: &[u8], segments: &[Segment]) -> u64 {
    segments.iter().fold(0, |value, segment| {
        let mask = (1u64 << segment.width) - 1;
        let byte = u64::from(header[usize::from(segment.byte_offset)]);
        (value << segment.width) | ((byte >> segment.low_bit) & mask)
    })
}

pub(super) fn hex_octets(text: &str) -> Option<Vec<u8>> {
    text.split_ascii_whitespace()
        .map(|token| {
            let hex = token
                .strip_prefix("0x")
                .or_else(|| token.strip_prefix("0X"))?;
            (matches!(hex.len(), 1 | 2) && hex.bytes().all(|b| b.is_ascii_hexdigit()))
                .then(|| u8::from_str_radix(hex, 16).ok())
                .flatten()
        })
        .collect()
}

struct WorkedPacket<'a> {
    identity: (u64, u64, u64),
    request: bool,
    order: OctetOrder,
    suffix: Option<u8>,
    evidence: &'a Range<usize>,
}

fn worked_packet<'a>(
    row: &'a super::super::logical_rows::PhysicalRow<'_>,
    width: u8,
    roles: &[(&PacketRoleMeaning, Vec<Segment>)],
    length_counts_terminator: bool,
    terminator: u8,
    algorithm: IntegrityAlgorithm,
) -> Option<WorkedPacket<'a>> {
    let [header, payload, checksum, suffix @ ..] = row.cells.as_slice() else {
        return None;
    };
    if row.cells.iter().enumerate().any(|(i, cell)| {
        cell.grid_column != i || cell.colspan != 1 || cell.rowspan != 1 || cell.header
    }) {
        return None;
    }
    let raw = hex_octets(header.source.quote)?;
    let payload = hex_octets(payload.source.quote)?;
    let checksum: [u8; 2] = hex_octets(checksum.source.quote)?.try_into().ok()?;
    let suffix = match suffix {
        [] => None,
        [cell] => match hex_octets(cell.source.quote)?.as_slice() {
            [byte] => Some(*byte),
            _ => return None,
        },
        _ => return None,
    };
    if raw.len() != usize::from(width)
        || (!payload.is_empty() && payload.last() != Some(&terminator))
    {
        return None;
    }
    let mut direction = None;
    let (mut command, mut version, mut sequence) = (None, None, None);
    for (role, segments) in roles {
        let value = extract(&raw, segments);
        match role {
            PacketRoleMeaning::PayloadLength {} => {
                let excluded = usize::from(!length_counts_terminator && !payload.is_empty());
                if u64::try_from(payload.len() - excluded).ok()? != value {
                    return None;
                }
            }
            PacketRoleMeaning::Direction { request, response } => {
                direction = match value {
                    v if v == *request => Some(true),
                    v if v == *response => Some(false),
                    _ => return None,
                };
            }
            PacketRoleMeaning::CommandCode {} => command = Some(value),
            PacketRoleMeaning::Version { .. } => version = Some(value),
            PacketRoleMeaning::Sequence {} => sequence = Some(value),
            PacketRoleMeaning::ResponseStatus { .. } => {}
        }
    }
    let input = [raw, payload].concat();
    let value = algorithm.checksum(&input);
    let order = match (
        value.to_be_bytes() == checksum,
        value.to_le_bytes() == checksum,
    ) {
        (true, false) => OctetOrder::MostSignificantFirst,
        (false, true) => OctetOrder::LeastSignificantFirst,
        _ => return None,
    };
    Some(WorkedPacket {
        identity: (command?, version?, sequence?),
        request: direction?,
        order,
        suffix,
        evidence: &row.source.span,
    })
}

fn normalized_reference(reference: &str) -> String {
    reference
        .bytes()
        .filter(u8::is_ascii_alphanumeric)
        .map(|byte| char::from(byte.to_ascii_lowercase()))
        .collect()
}

pub(super) fn derive(ir: &SemanticIr, source: &str) -> Option<Record> {
    let fact = |id| message_wire_rust::fact(ir, id);
    let rules_id = message_packet_rules::RECORD;
    let roles_id = message_packet_roles::RECORD;
    let Fact::PacketRules { rules, .. } = fact(rules_id)? else {
        return None;
    };
    let Fact::PacketHeaderRoles { header, roles } = fact(roles_id)? else {
        return None;
    };
    let Fact::PacketHeader {
        byte_count,
        fields,
        payload_encoding,
        ..
    } = fact(header.as_str())?
    else {
        return None;
    };
    let Fact::LengthDelimitedPayload {
        terminator,
        length_includes_terminator,
        ..
    } = fact(payload_encoding)?
    else {
        return None;
    };
    let mut references = rules.iter().filter_map(|entry| match &entry.rule {
        PacketRuleKind::Integrity {
            width_bits,
            algorithm_reference,
            coverage,
        } => Some((*width_bits, algorithm_reference, *coverage, &entry.evidence)),
        _ => None,
    });
    let (width, reference, coverage, normative_evidence) = references.next()?;
    let explicitly_references_standard = normative_evidence.iter().any(|id| {
        matches!(node(ir, id), Some(NodeData::Evidence { quote, .. })
            if normalized_reference(quote).contains("rfc1171"))
    });
    let algorithm = match normalized_reference(reference).as_str() {
        "rfc1171" | "ppp" if explicitly_references_standard => IntegrityAlgorithm::Crc16IbmSdlc,
        _ => return None,
    };
    if references.next().is_some() || u16::from(algorithm.reflected_parameters().0) != width {
        return None;
    }
    let layout = roles
        .iter()
        .map(|role| Some((&role.meaning, segments(fields, role)?)))
        .collect::<Option<Vec<_>>>()?;
    if !roles
        .iter()
        .any(|role| matches!(role.meaning, PacketRoleMeaning::PayloadLength {}))
    {
        return None;
    }
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let tables = super::super::logical_rows::reconstruct(&analysis);
    let candidates: Vec<_> = tables
        .iter()
        .flat_map(|table| &table.rows)
        // A physically present blank payload cell can leave logical row
        // interpretation unresolved. The packet length validates that cell.
        .filter(|row| matches!(row.status, RowStatus::PhysicalRow | RowStatus::Unresolved))
        .flat_map(|row| &row.source_rows)
        .filter_map(|row| {
            worked_packet(
                row,
                *byte_count,
                &layout,
                *length_includes_terminator,
                *terminator,
                algorithm,
            )
        })
        .collect();
    let mut order = None;
    let mut evidence = normative_evidence.clone();
    for request in candidates.iter().filter(|candidate| candidate.request) {
        for response in candidates.iter().filter(|candidate| !candidate.request) {
            if request.identity != response.identity || request.suffix != response.suffix {
                continue;
            }
            if request.order != response.order || order.is_some_and(|prior| prior != request.order)
            {
                return None;
            }
            order = Some(request.order);
            for span in [request.evidence, response.evidence] {
                let id = format!("evidence:{}:{}", span.start, span.end);
                if !matches!(node(ir, &id), Some(NodeData::Evidence { span: actual, .. }) if actual == span)
                {
                    return None;
                }
                evidence.insert(id);
            }
        }
    }
    Some(Record {
        evidence,
        requires: BTreeSet::from([rules_id.into(), roles_id.into()]),
        finding: Finding::Structural {
            fact: Fact::PacketIntegrity {
                rules: rules_id.into(),
                roles: roles_id.into(),
                algorithm,
                coverage,
                trailer_byte_order: order?,
            },
        },
    })
}
