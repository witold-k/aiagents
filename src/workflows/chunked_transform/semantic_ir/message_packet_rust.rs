// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Deterministic lowering for fixed headers with empty or ASCII enumeration payloads.

use super::message_wire_rust::structured::typed::{type_name, unique_name};
use super::*;
use crate::workflows::message_semantics::{
    Binding, Fact, Finding, OctetOrder, PacketHeaderField, PacketRole, PacketRoleMeaning,
    PacketRuleKind, PayloadDirection, Presence, ValueType,
};
use message_identifier::IdentifierAssessment;
use message_packet_integrity::Segment;

pub(super) enum PacketPayload<'a> {
    Empty,
    Enumeration {
        values: &'a BTreeSet<String>,
        optional: bool,
        case_sensitive: bool,
    },
}

pub(super) fn agrees_with_directional_slot(
    ir: &SemanticIr,
    entity: &str,
    direction: PayloadDirection,
    payload: &PacketPayload<'_>,
) -> bool {
    let anchor = ir
        .message_index
        .as_ref()
        .and_then(|index| index.get(entity))
        .and_then(|entry| entry.wire_discriminator.as_ref())
        .and_then(|assessment| message_identifier::catalogue_definition_row(&ir.graph, assessment));
    let Some(anchor) = anchor else { return true };
    let catalogue = message_catalogue::Catalogue::from_graph(&ir.graph);
    let slots = catalogue.payload_slots(&anchor, direction == PayloadDirection::Response);
    slots.len() <= 1
        && slots
            .into_iter()
            .all(|slot| braced_payload_matches(slot, payload))
}

fn braced_payload_matches(slot: &str, payload: &PacketPayload<'_>) -> bool {
    let mut groups = slot
        .split('{')
        .skip(1)
        .filter_map(|group| group.split_once('}'))
        .map(|(body, _)| body.trim());
    let Some(first) = groups.next() else {
        return true;
    };
    match payload {
        PacketPayload::Empty => first.is_empty() && groups.all(str::is_empty),
        PacketPayload::Enumeration {
            values, optional, ..
        } => {
            let matches_value = |body: &str| {
                if body.is_empty() {
                    return *optional;
                }
                let mut members = body
                    .split(|ch: char| ch.is_ascii_whitespace() || matches!(ch, ',' | '.'))
                    .filter(|token| !token.is_empty() && *token != "or")
                    .peekable();
                values.contains(body)
                    || (members.peek().is_some() && members.all(|token| values.contains(token)))
            };
            matches_value(first) && groups.all(matches_value)
        }
    }
}

pub(super) fn payload_layout<'a>(
    ir: &'a SemanticIr,
    subject: &str,
    direction: PayloadDirection,
) -> Option<PacketPayload<'a>> {
    let contract = format!("{subject}:payload_contract");
    let fact = |id| message_wire_rust::fact(ir, id);
    let Fact::PayloadContract {
        parameters,
        cardinality,
        ..
    } = fact(&contract)?
    else {
        return None;
    };
    let Fact::Cardinality {
        minimum, maximum, ..
    } = fact(cardinality)?
    else {
        return None;
    };
    if *maximum == 0 && *minimum == 0 && parameters.is_empty() {
        return Some(PacketPayload::Empty);
    }
    if *maximum != 1
        || parameters.len() != 1
        || *minimum > 1
        || (direction == PayloadDirection::Outgoing && *minimum != 1)
    {
        return None;
    }
    let Fact::Parameter {
        binding: Binding::Position { index: 0 } | Binding::Payload {},
        value,
        presence,
        default: None,
        unit: None,
        ..
    } = fact(parameters.first()?)?
    else {
        return None;
    };
    let (values, case_sensitive) = match value {
        ValueType::CanonicalEnumeration { values } => (values, true),
        ValueType::Enumeration {
            values,
            case_sensitive,
        } if *case_sensitive || direction == PayloadDirection::Response => {
            (values, *case_sensitive)
        }
        _ => return None,
    };
    let optional = *minimum == 0;
    (matches!(
        (optional, presence),
        (true, Presence::Optional {}) | (false, Presence::Required {})
    ) && !values.is_empty()
        && values
            .iter()
            .all(|value| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_graphic())))
    .then_some(PacketPayload::Enumeration {
        values,
        optional,
        case_sensitive,
    })
}

pub(super) fn width(segments: &[Segment]) -> u32 {
    segments
        .iter()
        .map(|segment| u32::from(segment.width))
        .sum()
}

pub(super) fn fits(value: u64, width: u32) -> bool {
    (1..=64).contains(&width) && value.checked_shr(width).is_none_or(|rest| rest == 0)
}

pub(super) fn write_segments(
    fields: &[PacketHeaderField],
    roles: &[PacketRole],
) -> Option<Vec<(PacketRoleMeaning, Vec<Segment>)>> {
    let distinct: BTreeSet<_> = roles.iter().flat_map(|role| &role.segments).collect();
    if distinct.len() != fields.len()
        || roles.iter().map(|role| role.segments.len()).sum::<usize>() != fields.len()
        || roles.len() != 6
    {
        return None;
    }
    roles
        .iter()
        .map(|role| {
            let segments = message_packet_integrity::segments(fields, role)?;
            (1..=64)
                .contains(&width(&segments))
                .then(|| (role.meaning.clone(), segments))
        })
        .collect()
}

pub(super) fn header_segments(ir: &SemanticIr) -> Option<Vec<(PacketRoleMeaning, Vec<Segment>)>> {
    let Fact::PacketHeaderRoles { header, roles } =
        message_wire_rust::fact(ir, message_packet_roles::RECORD)?
    else {
        return None;
    };
    let Fact::PacketHeader { fields, .. } = message_wire_rust::fact(ir, header)? else {
        return None;
    };
    write_segments(fields, roles)
}

#[derive(Clone, Copy)]
pub(super) enum Mode<'a> {
    Request(&'a RequestStatusPolicy),
    RequestCodec(&'a RequestStatusPolicy),
    SuccessResponse,
    SuccessResponseCodec,
}

impl Mode<'_> {
    fn scope(self) -> &'static str {
        match self {
            Self::Request(_) => "application_request",
            Self::RequestCodec(_) => "application_request_codec",
            Self::SuccessResponse => "application_success_response",
            Self::SuccessResponseCodec => "application_success_response_codec",
        }
    }

    fn direction(self) -> PayloadDirection {
        match self {
            Self::SuccessResponse | Self::SuccessResponseCodec => PayloadDirection::Response,
            _ => PayloadDirection::Outgoing,
        }
    }
}

pub(super) fn generate(
    ir: &SemanticIr,
    entity: &str,
    allow_model_supported: bool,
    mode: Mode<'_>,
) -> Result<String, String> {
    use std::fmt::Write as _;

    let fact = |id| message_wire_rust::fact(ir, id);
    let fallback = || "No deterministic lowering for this application packet layout".to_owned();
    let subject = message_formalization::subject_for(entity, mode.direction());
    let Fact::PacketHeaderRoles { header, roles } =
        fact(message_packet_roles::RECORD).ok_or_else(fallback)?
    else {
        return Err(fallback());
    };
    let Fact::PacketHeader {
        byte_count,
        fields,
        payload_encoding,
        ..
    } = fact(header).ok_or_else(fallback)?
    else {
        return Err(fallback());
    };
    let Fact::LengthDelimitedPayload {
        terminator,
        length_includes_terminator,
        ..
    } = fact(payload_encoding).ok_or_else(fallback)?
    else {
        return Err(fallback());
    };
    let Finding::Structural {
        fact:
            Fact::PacketIntegrity {
                algorithm,
                trailer_byte_order,
                ..
            },
    } = &ir
        .message_semantics
        .get(message_packet_integrity::RECORD)
        .ok_or_else(fallback)?
        .finding
    else {
        return Err(fallback());
    };
    let Some(IdentifierAssessment::ModelSupported {
        value: Literal::Integer(code),
        ..
    }) = &ir
        .message_index
        .as_ref()
        .and_then(|index| index.get(entity))
        .ok_or_else(fallback)?
        .wire_discriminator
    else {
        return Err(fallback());
    };
    let code = u64::try_from(*code).map_err(|_| fallback())?;
    let fields = write_segments(fields, roles).ok_or_else(fallback)?;
    let payload = payload_layout(ir, &subject, mode.direction()).ok_or_else(fallback)?;
    let (values, optional, case_sensitive) = match payload {
        PacketPayload::Empty => (None, false, true),
        PacketPayload::Enumeration {
            values,
            optional,
            case_sensitive,
        } => (Some(values), optional, case_sensitive),
    };
    let len = if values.is_none() {
        "0"
    } else if !*length_includes_terminator {
        "data.len()"
    } else if optional {
        "data.len() + usize::from(!data.is_empty())"
    } else {
        "data.len() + 1"
    };
    let (_, polynomial, initial, final_xor) = algorithm.reflected_parameters();
    let byte_order = match trailer_byte_order {
        OctetOrder::MostSignificantFirst => "to_be_bytes",
        OctetOrder::LeastSignificantFirst => "to_le_bytes",
    };
    let assurance = if allow_model_supported {
        "model_supported"
    } else {
        "reviewed"
    };
    let artifact = match mode {
        Mode::Request(_) => "application request encoder",
        Mode::RequestCodec(_) => "application request codec",
        Mode::SuccessResponse => "successful application response encoder",
        Mode::SuccessResponseCodec => "successful application response codec",
    };
    let mut output = format!(
        "//! Generated {artifact}.\n\n\
         pub const GENERATION_SCOPE: &str = {:?};\n\
         pub const ASSURANCE_POLICY: &str = {assurance:?};\n\
         pub const SOURCE_FINGERPRINT: &str = {:?};\n\
         pub const MESSAGE_ID: &str = {entity:?};\n",
        mode.scope(),
        ir.document.source_fingerprint,
    );
    if let Mode::Request(status) | Mode::RequestCodec(status) = mode {
        writeln!(
            output,
            "pub const REQUEST_STATUS_POLICY: (u64, &str) = ({}, {:?});",
            status.value, status.reason
        )
        .unwrap();
        let key = message_packet_rules::record_id(&format!(
            "{}{entity}",
            message_packet_rules::REQUEST_PREFIX
        ));
        if let Some(record) = ir.message_semantics.get(&key)
            && let Some(capability) = message_packet_rules::request_capability(record)?
        {
            writeln!(
                output,
                "pub const REQUIRED_ENDPOINT_CAPABILITY: &str = {capability:?};"
            )
            .unwrap();
        }
    }
    output.push_str(ENCODE_ERROR);
    if let Some(values) = values {
        write_payload_enum(&mut output, values);
    }
    let message = match mode.direction() {
        PayloadDirection::Outgoing => "Request",
        PayloadDirection::Response => "Response",
    };
    let sequence_width = fields
        .iter()
        .find_map(|(role, segments)| {
            matches!(role, PacketRoleMeaning::Sequence {}).then(|| width(segments))
        })
        .ok_or_else(fallback)?;
    write_packet_type(
        &mut output,
        message,
        sequence_width,
        values.is_some(),
        optional,
    );
    let encode_docs = match mode {
        Mode::SuccessResponse | Mode::SuccessResponseCodec => {
            "/// Encode one successful reply. The caller supplies the correlated sequence."
        }
        _ => "/// Encode one packet. The caller allocates the sequence and selects the endpoint.",
    };
    writeln!(output, "{encode_docs}").unwrap();
    if values.is_none() {
        writeln!(
            output,
            "pub fn encode(sequence: u64) -> Result<Vec<u8>, EncodeError> {{"
        )
        .unwrap();
    } else if optional {
        writeln!(output, "pub fn encode(sequence: u64, payload: Option<Payload>) -> Result<Vec<u8>, EncodeError> {{").unwrap();
        writeln!(
            output,
            "    let data = payload.map_or(&[][..], |value| value.as_str().as_bytes());"
        )
        .unwrap();
    } else {
        writeln!(
            output,
            "pub fn encode(sequence: u64, payload: Payload) -> Result<Vec<u8>, EncodeError> {{"
        )
        .unwrap();
        writeln!(output, "    let data = payload.as_str().as_bytes();").unwrap();
    }
    writeln!(output, "    let mut packet = vec![0u8; {byte_count}];").unwrap();
    for (role, segments) in &fields {
        let value = match role {
            PacketRoleMeaning::Direction { request, response } => match mode.direction() {
                PayloadDirection::Outgoing => request.to_string(),
                PayloadDirection::Response => response.to_string(),
            },
            PacketRoleMeaning::CommandCode {} => code.to_string(),
            PacketRoleMeaning::Version { current } => current.to_string(),
            PacketRoleMeaning::ResponseStatus { success } => match mode {
                Mode::SuccessResponse | Mode::SuccessResponseCodec => success.to_string(),
                _ => "REQUEST_STATUS_POLICY.0".into(),
            },
            PacketRoleMeaning::Sequence {} => {
                let bits = width(segments);
                if bits < u64::BITS {
                    let maximum = (1u64 << bits) - 1;
                    writeln!(output, "    if sequence > {maximum} {{").unwrap();
                    writeln!(output, "        return Err(EncodeError::InvalidSequence);").unwrap();
                    writeln!(output, "    }}").unwrap();
                }
                "sequence".into()
            }
            PacketRoleMeaning::PayloadLength {} if values.is_none() => "0".into(),
            PacketRoleMeaning::PayloadLength {} => format!("({len}) as u64"),
        };
        write!(output, "    insert(&mut packet, {value}, &[").unwrap();
        for segment in segments {
            write!(
                output,
                "({}, {}, {}),",
                segment.byte_offset, segment.low_bit, segment.width
            )
            .unwrap();
        }
        writeln!(output, "]);").unwrap();
    }
    if values.is_some() {
        writeln!(output, "    packet.extend_from_slice(data);").unwrap();
        if optional {
            writeln!(
                output,
                "    if !data.is_empty() {{\n        packet.push({terminator});\n    }}"
            )
            .unwrap();
        } else {
            writeln!(output, "    packet.push({terminator});").unwrap();
        }
    }
    writeln!(
        output,
        "\x20   let integrity = checksum(&packet).{byte_order}();\n\
         \x20   packet.extend_from_slice(&integrity);\n\
         \x20   Ok(packet)\n}}\n"
    )
    .unwrap();
    output.push_str(INSERT);
    writeln!(output, "\nfn checksum(packet: &[u8]) -> u16 {{\n    reflected_checksum(packet, {polynomial:#06x}, {initial:#06x}, {final_xor:#06x})\n}}").unwrap();
    output.push_str(REFLECTED_CHECKSUM);
    if matches!(mode, Mode::RequestCodec(_)) {
        write_request_parser(
            &mut output,
            &fields,
            *byte_count,
            values
                .is_some()
                .then_some((*terminator, *length_includes_terminator)),
            code,
            *trailer_byte_order,
            ir,
        )?;
    }
    if matches!(mode, Mode::SuccessResponseCodec) {
        let response = ResponseDecode {
            values,
            optional,
            case_sensitive,
            terminator: *terminator,
            count_terminator: *length_includes_terminator,
        };
        write_response_parser(
            &mut output,
            &fields,
            *byte_count,
            response,
            code,
            *trailer_byte_order,
            ir,
        )?;
    }
    Ok(output)
}

fn write_packet_type(
    output: &mut String,
    message: &str,
    width: u32,
    has_payload: bool,
    optional: bool,
) {
    use std::fmt::Write as _;
    let ty = if optional {
        "Option<Payload>"
    } else {
        "Payload"
    };
    writeln!(output, "#[derive(Clone, Copy, Debug, Eq, PartialEq)]\npub struct {message} {{\n    pub sequence: u64,").unwrap();
    if has_payload {
        writeln!(output, "    pub payload: {ty},").unwrap();
    }
    writeln!(output, "}}\nimpl {message} {{").unwrap();
    let argument = if has_payload {
        format!(", payload: {ty}")
    } else {
        String::new()
    };
    writeln!(output, "    /// Constructs an outgoing packet within the source sequence range.\n    pub fn new(sequence: u64{argument}) -> Result<Self, EncodeError> {{").unwrap();
    if width < u64::BITS {
        let maximum = (1u64 << width) - 1;
        writeln!(
            output,
            "        if sequence > {maximum} {{ return Err(EncodeError::InvalidSequence); }}"
        )
        .unwrap();
    }
    let member = if has_payload { ", payload" } else { "" };
    let payload_argument = if has_payload { ", self.payload" } else { "" };
    writeln!(output, "        Ok(Self {{ sequence{member} }})\n    }}\n    pub fn encode(self) -> Result<Vec<u8>, EncodeError> {{ encode(self.sequence{payload_argument}) }}\n}}").unwrap();
}

fn write_request_parser(
    output: &mut String,
    fields: &[(PacketRoleMeaning, Vec<Segment>)],
    header_bytes: u8,
    payload: Option<(u8, bool)>,
    command: u64,
    byte_order: OctetOrder,
    ir: &SemanticIr,
) -> Result<(), String> {
    use std::fmt::Write as _;
    let fcs_decode = match byte_order {
        OctetOrder::MostSignificantFirst => "from_be_bytes",
        OctetOrder::LeastSignificantFirst => "from_le_bytes",
    };
    output.push_str(REQUEST_DECODE_TYPES);
    writeln!(output, "const HEADER_BYTES: usize = {header_bytes};").unwrap();
    if let Some((terminator, length_includes_terminator)) = payload {
        let maximum =
            message_packet_rules::payload_maximum(ir)?.ok_or("Missing packet payload limit")?;
        writeln!(
            output,
            "const TERMINATOR: u8 = {terminator};\nconst MAXIMUM_PAYLOAD: usize = {maximum};\nconst COUNT_TERMINATOR: bool = {length_includes_terminator};"
        ).unwrap();
    } else {
        writeln!(output, "const MAXIMUM_PAYLOAD: usize = 0;").unwrap();
    }
    output.push_str(REQUEST_DECODE_HEADER);
    write_decode_fields(output, fields, command, PayloadDirection::Outgoing);
    if payload.is_some() {
        output.push_str(REQUEST_DECODE_LENGTH);
    } else {
        output.push_str(REQUEST_DECODE_EMPTY_LENGTH);
    }
    output.push_str(REQUEST_DECODE_SIZE);
    writeln!(
        output,
        "    if checksum(&packet[..integrity_at]) != u16::{fcs_decode}([packet[integrity_at], packet[integrity_at + 1]]) {{\n        return Err(DecodeError::IntegrityMismatch);\n    }}"
    ).unwrap();
    if payload.is_some() {
        output.push_str(REQUEST_DECODE_PAYLOAD);
    } else {
        output.push_str("    Ok(Request { sequence })\n}\n\n");
    }
    output.push_str(REQUEST_DECODE_FIELDS);
    Ok(())
}

fn write_decode_fields(
    output: &mut String,
    fields: &[(PacketRoleMeaning, Vec<Segment>)],
    command: u64,
    direction: PayloadDirection,
) {
    use std::fmt::Write as _;
    for (role, segments) in fields {
        let expression = format!(
            "read(header, &{:?})",
            segments
                .iter()
                .map(|segment| (segment.byte_offset, segment.low_bit, segment.width))
                .collect::<Vec<_>>(),
        );
        match role {
            PacketRoleMeaning::Sequence {} => {
                writeln!(output, "    let sequence = {expression};").unwrap()
            }
            PacketRoleMeaning::PayloadLength {} => {
                writeln!(output, "    let declared = {expression};").unwrap()
            }
            _ => {
                let (expected, error) = match role {
                    PacketRoleMeaning::Direction { request, response } => {
                        let value = if direction == PayloadDirection::Outgoing {
                            request
                        } else {
                            response
                        };
                        (value.to_string(), "WrongDirection")
                    }
                    PacketRoleMeaning::CommandCode {} => (command.to_string(), "WrongCommand"),
                    PacketRoleMeaning::Version { current } => {
                        (current.to_string(), "UnsupportedVersion")
                    }
                    PacketRoleMeaning::ResponseStatus { success } => {
                        let value = if direction == PayloadDirection::Outgoing {
                            "REQUEST_STATUS_POLICY.0".into()
                        } else {
                            success.to_string()
                        };
                        (value, "UnexpectedStatus")
                    }
                    _ => unreachable!("value and length fields emit bindings"),
                };
                writeln!(output, "    if {expression} != {expected} {{\n        return Err(DecodeError::{error});\n    }}").unwrap();
            }
        }
    }
}

struct ResponseDecode<'a> {
    values: Option<&'a BTreeSet<String>>,
    optional: bool,
    case_sensitive: bool,
    terminator: u8,
    count_terminator: bool,
}

fn write_response_parser(
    output: &mut String,
    fields: &[(PacketRoleMeaning, Vec<Segment>)],
    header_bytes: u8,
    payload: ResponseDecode<'_>,
    command: u64,
    byte_order: OctetOrder,
    ir: &SemanticIr,
) -> Result<(), String> {
    use std::fmt::Write as _;
    let fcs_decode = match byte_order {
        OctetOrder::MostSignificantFirst => "from_be_bytes",
        OctetOrder::LeastSignificantFirst => "from_le_bytes",
    };
    output.push_str(REQUEST_DECODE_TYPES);
    writeln!(output, "const HEADER_BYTES: usize = {header_bytes};").unwrap();
    let maximum = if payload.values.is_some() {
        message_packet_rules::payload_maximum(ir)?.ok_or("Missing packet payload limit")?
    } else {
        0
    };
    writeln!(output, "const MAXIMUM_PAYLOAD: usize = {maximum};").unwrap();
    if payload.values.is_some() {
        writeln!(
            output,
            "const TERMINATOR: u8 = {};\nconst COUNT_TERMINATOR: bool = {};",
            payload.terminator, payload.count_terminator
        )
        .unwrap();
    }
    output.push_str(
        &REQUEST_DECODE_HEADER
            .replace(
                "Decode one request in the same version and status policy as the encoder.",
                "Decode one current-version successful reply for the expected request sequence.",
            )
            .replace(
                "packet: &[u8]) -> Result<Request",
                "packet: &[u8], expected_sequence: u64) -> Result<Response",
            ),
    );
    write_decode_fields(output, fields, command, PayloadDirection::Response);
    if payload.values.is_none() {
        output.push_str(REQUEST_DECODE_EMPTY_LENGTH);
    } else if payload.optional {
        output.push_str("    let uncounted_terminator = usize::from(declared != 0 && !COUNT_TERMINATOR);\n    if declared > (MAXIMUM_PAYLOAD - uncounted_terminator) as u64 {\n        return Err(DecodeError::Oversized);\n    }\n    let integrity_at = HEADER_BYTES + declared as usize + uncounted_terminator;\n");
    } else {
        output.push_str(REQUEST_DECODE_LENGTH);
    }
    output.push_str(REQUEST_DECODE_SIZE);
    writeln!(output, "    if checksum(&packet[..integrity_at]) != u16::{fcs_decode}([packet[integrity_at], packet[integrity_at + 1]]) {{\n        return Err(DecodeError::IntegrityMismatch);\n    }}").unwrap();
    output.push_str(
        "    if sequence != expected_sequence { return Err(DecodeError::WrongSequence); }\n",
    );
    if let Some(values) = payload.values {
        if payload.optional {
            output.push_str("    let payload = if declared == 0 { None } else {\n        Some(decode_payload(&packet[HEADER_BYTES..integrity_at])?)\n    };\n");
        } else {
            output.push_str(
                "    let payload = decode_payload(&packet[HEADER_BYTES..integrity_at])?;\n",
            );
        }
        output.push_str("    Ok(Response { sequence, payload })\n}\n\nfn decode_payload(payload: &[u8]) -> Result<Payload, DecodeError> {\n    let content = payload.strip_suffix(&[TERMINATOR]).ok_or(DecodeError::InvalidTerminator)?;\n    let text = std::str::from_utf8(content).map_err(|_| DecodeError::InvalidPayload)?;\n");
        if payload.case_sensitive {
            output
                .push_str("    Payload::try_from(text).map_err(|_| DecodeError::InvalidPayload)\n");
        } else {
            for (variant, literal) in payload_members(values) {
                writeln!(output, "    if text.eq_ignore_ascii_case({literal:?}) {{ return Ok(Payload::{variant}); }}").unwrap();
            }
            output.push_str("    Err(DecodeError::InvalidPayload)\n");
        }
        output.push_str("}\n\n");
    } else {
        output.push_str("    Ok(Response { sequence })\n}\n\n");
    }
    output.push_str(REQUEST_DECODE_FIELDS);
    Ok(())
}

pub(super) const REQUEST_DECODE_TYPES: &str = r#"
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DecodeError {
    Truncated,
    Oversized,
    WrongDirection,
    WrongCommand,
    UnsupportedVersion,
    UnexpectedStatus,
    LengthMismatch,
    IntegrityMismatch,
    InvalidTerminator,
    InvalidPayload,
    WrongSequence,
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Truncated => "the packet ended before the declared payload and integrity trailer",
            Self::Oversized => "the packet exceeds the payload limit",
            Self::WrongDirection => "the packet direction differs from the selected message",
            Self::WrongCommand => "the command does not match the selected message",
            Self::UnsupportedVersion => "the version differs from the selected version",
            Self::UnexpectedStatus => "the status differs from the selected status policy",
            Self::LengthMismatch => "the packet contains octets after the declared boundary",
            Self::IntegrityMismatch => "the calculated integrity value differs from the trailer",
            Self::InvalidTerminator => "the payload terminator is missing",
            Self::WrongSequence => "the reply sequence does not match the outstanding request",
            Self::InvalidPayload => "the payload differs from the selected message value domain",
        })
    }
}

impl std::error::Error for DecodeError {}

"#;

const REQUEST_DECODE_HEADER: &str = r#"
/// Decode one request in the same version and status policy as the encoder.
pub fn decode(packet: &[u8]) -> Result<Request, DecodeError> {
    const INTEGRITY_BYTES: usize = 2;
    if packet.len() < HEADER_BYTES + INTEGRITY_BYTES {
        return Err(DecodeError::Truncated);
    }
    if packet.len() > HEADER_BYTES + MAXIMUM_PAYLOAD + INTEGRITY_BYTES {
        return Err(DecodeError::Oversized);
    }
    let header = &packet[..HEADER_BYTES];
"#;

const REQUEST_DECODE_LENGTH: &str = r#"    let uncounted_terminator = usize::from(!COUNT_TERMINATOR);
    if declared > (MAXIMUM_PAYLOAD - uncounted_terminator) as u64 {
        return Err(DecodeError::Oversized);
    }
    let integrity_at = HEADER_BYTES + declared as usize + uncounted_terminator;
"#;

const REQUEST_DECODE_EMPTY_LENGTH: &str = r#"    if declared != 0 {
        return Err(DecodeError::InvalidPayload);
    }
    let integrity_at = HEADER_BYTES;
"#;

const REQUEST_DECODE_SIZE: &str = r#"    let expected_length = integrity_at + INTEGRITY_BYTES;
    if packet.len() < expected_length {
        return Err(DecodeError::Truncated);
    }
    if packet.len() > expected_length {
        return Err(DecodeError::LengthMismatch);
    }
"#;

const REQUEST_DECODE_PAYLOAD: &str = r#"    let payload = packet[HEADER_BYTES..integrity_at]
        .strip_suffix(&[TERMINATOR]).ok_or(DecodeError::InvalidTerminator)?;
    let content = std::str::from_utf8(payload).map_err(|_| DecodeError::InvalidPayload)?;
    let payload = Payload::try_from(content).map_err(|_| DecodeError::InvalidPayload)?;
    Ok(Request { sequence, payload })
}

"#;

pub(super) const REQUEST_DECODE_FIELDS: &str = r#"pub(crate) fn read(header: &[u8], segments: &[(usize, u8, u8)]) -> u64 {
    segments.iter().fold(0, |value, &(offset, low_bit, width)| {
        let mask = (1u64 << width) - 1;
        (value << width) | ((u64::from(header[offset]) >> low_bit) & mask)
    })
}
"#;

pub(super) fn generate_envelope(
    ir: &SemanticIr,
    allow_model_supported: bool,
    frame_codec: bool,
) -> Result<String, String> {
    let Some(PacketRuleKind::EscapedEnvelope {
        scheme,
        delimiter,
        escape,
        substitutions,
        initial_delimiter_optional,
        ..
    }) = message_packet_rules::complete_envelope(ir)?
    else {
        return Err("Missing validated escaped stream envelope".into());
    };
    let substitutions = substitutions
        .iter()
        .map(|entry| (entry.original, entry.escaped))
        .collect::<Vec<_>>();
    let policy = if allow_model_supported {
        "model_supported"
    } else {
        "reviewed"
    };
    let (purpose, scope) = if frame_codec {
        (
            "bounded byte-stream frame codec",
            "escaped_stream_frame_codec",
        )
    } else {
        ("outgoing byte-stream envelope", "escaped_stream_envelope")
    };
    let mut output = format!(
        r#"//! Generated {purpose}.

pub const GENERATION_SCOPE: &str = {scope:?};
pub const ASSURANCE_POLICY: &str = {policy:?};
pub const SOURCE_FINGERPRINT: &str = {:?};
pub const STREAM_PROFILE: &str = {scheme:?};
const DELIMITER: u8 = {delimiter};
const ESCAPE: u8 = {escape};
const OPTIONAL_PREFIX: bool = {initial_delimiter_optional};
const SUBSTITUTIONS: &[(u8, u8)] = &{substitutions:?};
{ENVELOPE}"#,
        ir.document.source_fingerprint
    );
    if frame_codec {
        output.push_str(STREAM_FRAME_DECODER);
    }
    Ok(output)
}

const STREAM_FRAME_DECODER: &str = r#"
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrameError {
    MissingDelimiter,
    MultiplePackets,
    InvalidEscape,
    Oversized,
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::MissingDelimiter => "expected a terminal delimiter",
            Self::MultiplePackets => "expected at most one nonempty packet",
            Self::InvalidEscape => "invalid or incomplete escape sequence",
            Self::Oversized => "decoded packet exceeds the caller's limit",
        })
    }
}

impl std::error::Error for FrameError {}

/// Recover one complete packet from an already bounded stream frame.
pub fn decode_frame(encoded: &[u8], maximum: usize) -> Result<Option<Vec<u8>>, FrameError> {
    if encoded.last() != Some(&DELIMITER) {
        return Err(FrameError::MissingDelimiter);
    }
    let mut frames = encoded.split(|&byte| byte == DELIMITER).filter(|frame| !frame.is_empty());
    let Some(frame) = frames.next() else {
        return Ok(None);
    };
    if frames.next().is_some() {
        return Err(FrameError::MultiplePackets);
    }

    let mut data = Vec::new();
    let mut encoded = frame.iter().copied();
    while let Some(byte) = encoded.next() {
        let value = if byte == ESCAPE {
            let escaped = encoded.next().ok_or(FrameError::InvalidEscape)?;
            SUBSTITUTIONS.iter()
                .find_map(|&(original, replacement)| (replacement == escaped).then_some(original))
                .ok_or(FrameError::InvalidEscape)?
        } else {
            byte
        };
        if data.len() == maximum {
            return Err(FrameError::Oversized);
        }
        data.push(value);
    }
    Ok(Some(data))
}
"#;

const ENVELOPE: &str = r#"
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnvelopeError {
    EmptyPacket,
    MissingInitialDelimiter,
}

impl std::fmt::Display for EnvelopeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyPacket => formatter.write_str("the application packet is empty"),
            Self::MissingInitialDelimiter => formatter.write_str("the stream profile requires an initial delimiter"),
        }
    }
}

impl std::error::Error for EnvelopeError {}

/// Escape an already assembled application packet, including its integrity trailer.
pub fn wrap(packet: &[u8], initial_delimiter: bool) -> Result<Vec<u8>, EnvelopeError> {
    if packet.is_empty() {
        return Err(EnvelopeError::EmptyPacket);
    }
    if !initial_delimiter && !OPTIONAL_PREFIX {
        return Err(EnvelopeError::MissingInitialDelimiter);
    }
    let mut output = Vec::new();
    if initial_delimiter {
        output.push(DELIMITER);
    }
    for &byte in packet {
        if let Some((_, escaped)) = SUBSTITUTIONS.iter().find(|(original, _)| *original == byte) {
            output.extend_from_slice(&[ESCAPE, *escaped]);
        } else {
            output.push(byte);
        }
    }
    output.push(DELIMITER);
    Ok(output)
}
"#;

fn payload_members(values: &BTreeSet<String>) -> impl Iterator<Item = (String, &str)> {
    let mut names = BTreeSet::new();
    values
        .iter()
        .map(move |value| (unique_name(type_name(value), &mut names), value.as_str()))
}

fn write_payload_enum(output: &mut String, values: &BTreeSet<String>) {
    use std::fmt::Write as _;
    output.push_str("#[derive(Clone, Copy, Debug, Eq, PartialEq)]\npub enum Payload {\n");
    for (variant, literal) in payload_members(values) {
        writeln!(
            output,
            "    #[doc = {:?}]\n    {variant},",
            format!("Wire value: {literal}")
        )
        .unwrap();
    }
    output.push_str("}\nimpl Payload {\n    pub fn as_str(self) -> &'static str { match self {\n");
    for (variant, literal) in payload_members(values) {
        writeln!(output, "        Self::{variant} => {literal:?},").unwrap();
    }
    output.push_str("    }}\n}\nimpl TryFrom<&str> for Payload {\n    type Error = EncodeError;\n    fn try_from(value: &str) -> Result<Self, Self::Error> { match value {\n");
    for (variant, literal) in payload_members(values) {
        writeln!(output, "        {literal:?} => Ok(Self::{variant}),").unwrap();
    }
    output.push_str("        _ => Err(EncodeError::InvalidPayload),\n    }}\n}\n");
}

pub(super) const ENCODE_ERROR: &str = r#"
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EncodeError {
    InvalidSequence,
    InvalidPayload,
}

impl std::fmt::Display for EncodeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSequence => formatter.write_str("sequence value exceeds its field width"),
            Self::InvalidPayload => formatter.write_str("value is outside the canonical payload domain"),
        }
    }
}

impl std::error::Error for EncodeError {}

 "#;

pub(super) const REFLECTED_CHECKSUM: &str = r#"
pub(crate) fn reflected_checksum(packet: &[u8], polynomial: u16, initial: u16, final_xor: u16) -> u16 {
    let mut register = initial;
    for &byte in packet {
        register ^= u16::from(byte);
        for _ in 0..8 {
            let feedback = if register & 1 == 1 { polynomial } else { 0 };
            register = (register >> 1) ^ feedback;
        }
    }
    register ^ final_xor
}
"#;

pub(super) const INSERT: &str = r#"pub(crate) fn insert(packet: &mut [u8], value: u64, segments: &[(usize, u8, u8)]) {
    // Segment order is numeric significance, independent of byte offset.
    let mut remaining: u32 = segments.iter().map(|&(_, _, width)| u32::from(width)).sum();
    for &(offset, low_bit, width) in segments {
        remaining -= u32::from(width);
        let mask = (1u64 << width) - 1;
        packet[offset] |= (((value >> remaining) & mask) as u8) << low_bit;
    }
}
"#;

#[cfg(test)]
#[path = "../../../../tests/workflows/message_packet_rust_test.rs"]
mod tests;
