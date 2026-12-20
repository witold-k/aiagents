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
use std::fmt::Write as _;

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

pub(super) fn assertions(
    ir: &SemanticIr,
    entity: &str,
    scope: &str,
    policy: Option<&RequestStatusPolicy>,
) -> Option<String> {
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
    let (samples, optional, case_sensitive, nonmember) = match payload {
        PacketPayload::Empty => (vec![None], false, true, None),
        PacketPayload::Enumeration {
            values,
            optional,
            case_sensitive,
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
            (samples, optional, case_sensitive, nonmember)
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
    for (index, sample) in samples.into_iter().enumerate() {
        let expected = contract.packet(sequence, sample)?;
        let value = sample.map(|text| format!("Payload::try_from({text:?}).unwrap()"));
        let arguments = match (&value, optional) {
            (Some(value), true) => format!(", Some({value})"),
            (Some(value), false) => format!(", {value}"),
            (None, true) => ", None".into(),
            (None, false) => String::new(),
        };
        writeln!(
            assertions,
            "{{ let original: Vec<u8> = {expected:?}.into(); assert_eq!(encode({sequence}{arguments}).unwrap(), original); assert_eq!({message}::new({sequence}{arguments}).unwrap().encode().unwrap(), original);"
        ).unwrap();
        if receive {
            let correlation = if request_status.is_none() {
                format!(", {sequence}")
            } else {
                String::new()
            };
            writeln!(
                assertions,
                "let decoded = decode(&original{correlation}).unwrap(); assert_eq!(decoded.sequence, {sequence});"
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
    Some(assertions)
}
