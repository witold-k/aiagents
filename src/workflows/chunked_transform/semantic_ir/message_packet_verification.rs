// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Independent executable cases for validated fixed-header application packets.

use super::*;
use crate::workflows::message_semantics::{
    Fact, IntegrityAlgorithm, OctetOrder, PacketHeaderField, PacketRole, PacketRoleMeaning,
    PayloadDirection,
};
use message_identifier::IdentifierAssessment;
use message_packet_rust::PacketPayload;
use message_rust_crate::ContractTests;
use std::fmt::Write as _;

/// Literal octets from a physical source row cited by the validated integrity
/// record. The optional fourth cell is the transport suffix, outside the packet.
pub(super) struct SourcePacket {
    span: std::ops::Range<usize>,
    header: Vec<u8>,
    payload: Vec<u8>,
    packet: Vec<u8>,
    suffix: Option<u8>,
}

pub(super) fn source_packets(ir: &SemanticIr, source: &str) -> Vec<SourcePacket> {
    use crate::workflows::message_semantics::Finding;
    let Some(record) = ir.message_semantics.get(message_packet_integrity::RECORD) else {
        return Vec::new();
    };
    if !matches!(
        record.finding,
        Finding::Structural {
            fact: Fact::PacketIntegrity { .. }
        }
    ) {
        return Vec::new();
    }
    let table = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let tables = super::super::logical_rows::reconstruct(&table);
    let mut packets = BTreeMap::new();
    for row in tables
        .iter()
        .flat_map(|table| &table.rows)
        .flat_map(|row| &row.source_rows)
    {
        let span = &row.source.span;
        if !record
            .evidence
            .contains(&format!("evidence:{}:{}", span.start, span.end))
        {
            continue;
        }
        let [header, payload, check, suffix @ ..] = row.cells.as_slice() else {
            continue;
        };
        let octets = message_packet_integrity::hex_octets;
        let (Some(header), Some(payload), Some(check)) = (
            octets(header.source.quote),
            octets(payload.source.quote),
            octets(check.source.quote),
        ) else {
            continue;
        };
        if check.len() != 2 || header.is_empty() {
            continue;
        }
        let suffix = match suffix {
            [] => None,
            [cell] => match octets(cell.source.quote).as_deref() {
                Some([byte]) => Some(*byte),
                _ => continue,
            },
            _ => continue,
        };
        let packet = [header.as_slice(), payload.as_slice(), &check].concat();
        packets.insert(
            (span.start, span.end),
            SourcePacket {
                span: span.clone(),
                header,
                payload,
                packet,
                suffix,
            },
        );
    }
    packets.into_values().collect()
}

pub(super) fn source_transport_tests(
    ir: &SemanticIr,
    examples: &[SourcePacket],
    receive: bool,
    suite: &mut ContractTests,
) {
    use crate::workflows::message_semantics::PacketRuleKind;
    let Ok(Some(PacketRuleKind::EscapedEnvelope {
        delimiter,
        substitutions,
        initial_delimiter_optional: true,
        ..
    })) = message_packet_rules::complete_envelope(ir)
    else {
        return;
    };
    for example in examples {
        // A trailing-delimiter row spells an entire escaped frame literally only
        // when no payload octet needs substitution.
        if example.suffix != Some(*delimiter)
            || example
                .packet
                .iter()
                .any(|b| substitutions.iter().any(|pair| pair.original == *b))
        {
            continue;
        }
        let plain = &example.packet;
        let mut frame = plain.clone();
        frame.push(*delimiter);
        writeln!(
            suite.assertions,
            "assert_eq!(wrap(&{plain:?}, false).unwrap(), {frame:?});"
        )
        .unwrap();
        if receive {
            writeln!(suite.assertions, "assert_eq!(decode_frame(&{frame:?}, {}).unwrap().as_deref(), Some({plain:?}.as_slice()));", plain.len()).unwrap();
        }
        suite.source_spans.push(example.span.clone());
    }
}

#[derive(Clone, Copy)]
struct Contract<'a> {
    header_bytes: usize,
    fields: &'a [PacketHeaderField],
    roles: &'a [PacketRole],
    algorithm: IntegrityAlgorithm,
    order: OctetOrder,
    command: u64,
    request_status: Option<u64>,
    terminator: u8,
    length_includes_terminator: bool,
}

impl Contract<'_> {
    fn packet(&self, sequence: u64, payload: Option<&str>) -> Option<Vec<u8>> {
        let length = payload.map_or(0, |text| {
            text.len() + usize::from(self.length_includes_terminator)
        });
        let mut bytes = vec![0u8; self.header_bytes];
        for role in self.roles {
            let mut value = match role.meaning {
                PacketRoleMeaning::Direction { request, response } => {
                    if self.request_status.is_some() {
                        request
                    } else {
                        response
                    }
                }
                PacketRoleMeaning::CommandCode {} => self.command,
                PacketRoleMeaning::Version { current } => current,
                PacketRoleMeaning::ResponseStatus { success } => {
                    self.request_status.unwrap_or(success)
                }
                PacketRoleMeaning::Sequence {} => sequence,
                PacketRoleMeaning::PayloadLength {} => length.try_into().ok()?,
            };
            // Dispatch the least-significant bits first, directly by original header cells.
            for reference in role.segments.iter().rev() {
                let field = self
                    .fields
                    .iter()
                    .find(|field| field.evidence == *reference)?;
                let byte = bytes.get_mut(usize::from(field.byte_offset))?;
                for bit in field.low_bit..field.low_bit.checked_add(field.width)? {
                    *byte |= ((value & 1) as u8).checked_shl(bit.into())?;
                    value >>= 1;
                }
            }
            if value != 0 {
                return None;
            }
        }
        if let Some(text) = payload {
            bytes.extend_from_slice(text.as_bytes());
            bytes.push(self.terminator);
        }
        let trailer = checksum(self.algorithm, &bytes);
        bytes.extend(match self.order {
            OctetOrder::MostSignificantFirst => trailer.to_be_bytes(),
            OctetOrder::LeastSignificantFirst => trailer.to_le_bytes(),
        });
        Some(bytes)
    }
}

impl Contract<'_> {
    fn source_sequence(&self, example: &SourcePacket) -> Option<u64> {
        if example.header.len() != self.header_bytes {
            return None;
        }
        let mut sequence = None;
        for role in self.roles {
            let mut value = 0u64;
            for reference in &role.segments {
                let field = self.fields.iter().find(|f| f.evidence == *reference)?;
                let byte = *example.header.get(usize::from(field.byte_offset))?;
                let mask = (1u64 << field.width) - 1;
                value = (value << field.width) | ((u64::from(byte) >> field.low_bit) & mask);
            }
            let expected = match role.meaning {
                PacketRoleMeaning::CommandCode {} => self.command,
                PacketRoleMeaning::Version { current } => current,
                PacketRoleMeaning::Direction { request, response } => {
                    if self.request_status.is_some() {
                        request
                    } else {
                        response
                    }
                }
                PacketRoleMeaning::ResponseStatus { success } => {
                    self.request_status.unwrap_or(success)
                }
                PacketRoleMeaning::Sequence {} => {
                    sequence = Some(value);
                    continue;
                }
                PacketRoleMeaning::PayloadLength {} => continue,
            };
            if value != expected {
                return None;
            }
        }
        sequence
    }
}

fn checksum(algorithm: IntegrityAlgorithm, bytes: &[u8]) -> u16 {
    // Use the ordinary polynomial and shift toward the most-significant bit.
    let (_, reflected, initial, final_xor) = algorithm.reflected_parameters();
    let polynomial = reflected.reverse_bits();
    let mut register = initial.reverse_bits();
    for &byte in bytes {
        for bit in 0..8 {
            let feedback = ((register >> 15) as u8) ^ ((byte >> bit) & 1);
            register <<= 1;
            if feedback != 0 {
                register ^= polynomial;
            }
        }
    }
    register.reverse_bits() ^ final_xor
}

/// Compile-time consumer checks, with the constructor arity grounded in the directional contract.
pub(super) fn type_rejections(ir: &SemanticIr, entity: &str, scope: &str) -> Vec<String> {
    let (direction, ty) = match scope {
        "application_request" | "application_request_codec" => {
            (PayloadDirection::Outgoing, "Request")
        }
        "application_success_response" | "application_success_response_codec" => {
            (PayloadDirection::Response, "Response")
        }
        _ => return Vec::new(),
    };
    let subject = message_formalization::subject_for(entity, direction);
    let Some(payload) = message_packet_rust::payload_layout(ir, &subject, direction) else {
        return Vec::new();
    };
    let mut checks = vec![format!("let _ = {ty}::new();")];
    let argument = match payload {
        PacketPayload::Empty => String::new(),
        PacketPayload::Enumeration {
            values, optional, ..
        } => {
            let mut used = message_packet_rust::payload_members(values)
                .map(|(name, _)| name)
                .collect();
            let missing = message_wire_rust::structured::typed::unique_name(
                "UndeclaredVariant".into(),
                &mut used,
            );
            checks.push(format!("let _ = Payload::{missing};"));
            checks.push(format!("let _ = {ty}::new(0u8);"));
            if optional {
                ", None".into()
            } else if let Some((name, _)) = message_packet_rust::payload_members(values).next() {
                checks.push(format!("let _ = {ty}::new(0u8, None);"));
                format!(", Payload::{name}")
            } else {
                return checks;
            }
        }
    };
    checks.push(format!("let _ = {ty}::new(\"sequence\"{argument});"));
    checks
}

pub(super) fn assertions(
    ir: &SemanticIr,
    entity: &str,
    scope: &str,
    policy: Option<&RequestStatusPolicy>,
    examples: &[SourcePacket],
) -> Option<ContractTests> {
    let (direction, receive) = match scope {
        "application_request" => (PayloadDirection::Outgoing, false),
        "application_request_codec" => (PayloadDirection::Outgoing, true),
        "application_success_response" => (PayloadDirection::Response, false),
        "application_success_response_codec" => (PayloadDirection::Response, true),
        _ => return None,
    };
    let request_status = match direction {
        PayloadDirection::Outgoing => Some(policy?.value),
        PayloadDirection::Response => None,
    };
    let fact = |id| message_wire_rust::fact(ir, id);
    let Fact::PacketHeaderRoles { header, roles } = fact(message_packet_roles::RECORD)? else {
        return None;
    };
    let Fact::PacketHeader {
        byte_count,
        fields,
        payload_encoding,
        ..
    } = fact(header)?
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
    let crate::workflows::message_semantics::Finding::Structural {
        fact:
            Fact::PacketIntegrity {
                algorithm,
                trailer_byte_order,
                ..
            },
    } = &ir
        .message_semantics
        .get(message_packet_integrity::RECORD)?
        .finding
    else {
        return None;
    };
    let IdentifierAssessment::ModelSupported {
        value: Literal::Integer(command),
        ..
    } = ir
        .message_index
        .as_ref()?
        .get(entity)?
        .wire_discriminator
        .as_ref()?
    else {
        return None;
    };
    let contract = Contract {
        header_bytes: usize::from(*byte_count),
        fields,
        roles,
        algorithm: *algorithm,
        order: *trailer_byte_order,
        command: (*command).try_into().ok()?,
        request_status,
        terminator: *terminator,
        length_includes_terminator: *length_includes_terminator,
    };
    let subject = message_formalization::subject_for(entity, direction);
    let payload = message_packet_rust::payload_layout(ir, &subject, direction)?;
    let sequence_fields = roles
        .iter()
        .find(|role| role.meaning == PacketRoleMeaning::Sequence {})?;
    let width: u32 = sequence_fields
        .segments
        .iter()
        .map(|reference| {
            fields
                .iter()
                .find(|field| &field.evidence == reference)
                .map(|field| u32::from(field.width))
        })
        .sum::<Option<u32>>()?;
    let maximum = u64::MAX.checked_shr(64u32.checked_sub(width)?)?;
    let sequence = 0x796a_5bc4_3dea_17b6 & maximum;
    let (samples, optional, case_sensitive, nonmember, variants) = match payload {
        PacketPayload::Empty => (vec![None], false, true, None, BTreeMap::new()),
        PacketPayload::Enumeration {
            values,
            optional,
            case_sensitive,
            ..
        } => {
            let mut samples: Vec<_> = values.iter().map(|value| Some(value.as_str())).collect();
            samples.extend(optional.then_some(None));
            let nonmember = (b'!'..=b'~')
                .filter(|byte| *byte != contract.terminator)
                .map(|byte| char::from(byte).to_string())
                .find(|token| {
                    !values.iter().any(|value| {
                        if case_sensitive {
                            value == token
                        } else {
                            value.eq_ignore_ascii_case(token)
                        }
                    })
                });
            (
                samples,
                optional,
                case_sensitive,
                nonmember,
                message_packet_rust::payload_members(values)
                    .map(|(name, literal)| (literal, name))
                    .collect(),
            )
        }
    };
    let mut assertions = String::new();
    if let Some(token) = nonmember {
        writeln!(
            assertions,
            "assert!(Payload::try_from({token:?}).is_err());"
        )
        .unwrap();
        if receive {
            let invalid = contract.packet(sequence, Some(&token))?;
            let correlation = if request_status.is_none() {
                format!(", {sequence}")
            } else {
                String::new()
            };
            writeln!(
                assertions,
                "assert!(decode(&{invalid:?}{correlation}).is_err());"
            )
            .unwrap();
        }
    }
    let message = if request_status.is_some() {
        "Request"
    } else {
        "Response"
    };
    let mut usage = None;
    let mut packet = None;
    for (index, sample) in samples.into_iter().enumerate() {
        let expected = contract.packet(sequence, sample)?;
        let value = sample.map(|text| format!("Payload::{}", variants[text]));
        if let (Some(literal), Some(value)) = (sample, &value) {
            writeln!(
                assertions,
                "assert_eq!(Payload::try_from({literal:?}), Ok({value}));"
            )
            .unwrap();
        }
        let arguments = match (&value, optional) {
            (Some(value), true) => format!(", Some({value})"),
            (Some(value), false) => format!(", {value}"),
            (None, true) => ", None".into(),
            (None, false) => String::new(),
        };
        writeln!(
            assertions,
            "{{ let original: Vec<u8> = {expected:?}.into(); assert_eq!(encode({sequence}{arguments}).unwrap(), original); assert_eq!({message}::new({sequence}u64{arguments}).unwrap().encode().unwrap(), original);"
        ).unwrap();
        if index == 0 {
            packet = Some(expected.clone());
            usage = Some(format!(
                "let message = {message}::new({sequence}u64{arguments}).unwrap();\nassert_eq!(message.encode().unwrap(), {expected:?});"
            ));
        }
        if receive {
            let correlation = if request_status.is_none() {
                format!(", {sequence}")
            } else {
                String::new()
            };
            writeln!(
                assertions,
                "let decoded = decode(&original{correlation}).unwrap(); assert_eq!(decoded.sequence(), {sequence});"
            ).unwrap();
            match (&value, optional) {
                (Some(value), true) => {
                    writeln!(assertions, "assert_eq!(decoded.payload, Some({value}));").unwrap()
                }
                (Some(value), false) => {
                    writeln!(assertions, "assert_eq!(decoded.payload, {value});").unwrap()
                }
                (None, true) => assertions.push_str("assert_eq!(decoded.payload, None);\n"),
                (None, false) => {}
            }
            if !case_sensitive && let Some(text) = sample {
                let mut alias = text.to_ascii_uppercase();
                if alias == text {
                    alias = text.to_ascii_lowercase();
                }
                if alias != text {
                    let aliased = contract.packet(sequence, Some(&alias))?;
                    writeln!(
                        assertions,
                        "assert_eq!(decode(&{aliased:?}{correlation}).unwrap(), decoded);"
                    )
                    .unwrap();
                }
            }
            if index == 0 {
                writeln!(
                    assertions,
                    "assert!(decode(&original[..original.len()-1]{correlation}).is_err());"
                )
                .unwrap();
                writeln!(assertions, "let mut invalid = original; *invalid.last_mut().unwrap() ^= 1; assert!(decode(&invalid{correlation}).is_err());").unwrap();
                let different_command = Contract {
                    command: contract.command ^ 1,
                    ..contract
                };
                let wrong_command = different_command.packet(sequence, sample)?;
                writeln!(assertions, "assert_eq!(decode(&{wrong_command:?}{correlation}), Err(DecodeError::WrongCommand));").unwrap();
                if request_status.is_none() {
                    writeln!(
                        assertions,
                        "assert!(decode(&{:?}, {}).is_err());",
                        expected,
                        sequence ^ 1
                    )
                    .unwrap();
                }
            }
        }
        if index == 0 {
            let limit = contract.packet(maximum, sample)?;
            writeln!(
                assertions,
                "assert_eq!(encode({maximum}{arguments}).unwrap(), {limit:?});"
            )
            .unwrap();
            if let Some(outside) = maximum.checked_add(1) {
                writeln!(
                    assertions,
                    "assert!(encode({outside}{arguments}).is_err()); assert!({message}::new({outside}{arguments}).is_err());"
                )
                .unwrap();
            }
        }
        assertions.push_str("}\n");
    }
    let transport_frame = match (message_packet_rules::complete_envelope(ir), &packet) {
        (
            Ok(Some(crate::workflows::message_semantics::PacketRuleKind::EscapedEnvelope {
                delimiter,
                escape,
                substitutions,
                ..
            })),
            Some(bytes),
        ) => Some(message_wire_rust::reference_envelope(
            *delimiter,
            *escape,
            substitutions,
            bytes,
        )),
        _ => None,
    };
    let mut suite = ContractTests {
        assertions,
        usage,
        packet,
        transport_frame,
        source_spans: Vec::new(),
    };
    for example in examples {
        let Some(sequence) = contract.source_sequence(example) else {
            continue;
        };
        let (args, canonical) = if example.payload.is_empty() {
            if !variants.is_empty() && !optional {
                continue;
            }
            (
                if optional {
                    ", None".into()
                } else {
                    String::new()
                },
                true,
            )
        } else {
            let Some(token) = example
                .payload
                .strip_suffix(&[*terminator])
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
            else {
                continue;
            };
            let Some((literal, variant)) = variants.iter().find(|(literal, _)| {
                **literal == token || !case_sensitive && literal.eq_ignore_ascii_case(token)
            }) else {
                continue;
            };
            (
                if optional {
                    format!(", Some(Payload::{variant})")
                } else {
                    format!(", Payload::{variant}")
                },
                *literal == token,
            )
        };
        if !receive && !canonical {
            continue;
        }
        let wire = &example.packet;
        writeln!(
            suite.assertions,
            "{{ let expected = {message}::new({sequence}u64{args}).unwrap();"
        )
        .unwrap();
        if canonical {
            writeln!(
                suite.assertions,
                "assert_eq!(expected.encode().unwrap(), {wire:?});"
            )
            .unwrap();
        }
        if receive {
            let correlated = if request_status.is_none() {
                format!(", {sequence}")
            } else {
                String::new()
            };
            writeln!(
                suite.assertions,
                "assert_eq!(decode(&{wire:?}{correlated}).unwrap(), expected);"
            )
            .unwrap();
        }
        suite.assertions.push_str("}\n");
        suite.source_spans.push(example.span.clone());
    }
    Some(suite)
}
