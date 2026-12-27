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
use serde_json::json;

#[derive(Clone, Copy)]
pub(super) enum PacketPayload<'a> {
    Empty,
    Enumeration {
        record: &'a str,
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
    let parameter = parameters.first()?;
    let Fact::Parameter {
        binding: Binding::Position { index: 0 } | Binding::Payload {},
        value,
        presence,
        default: None,
        unit: None,
        ..
    } = fact(parameter)?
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
        record: parameter,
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

fn role_field(role: &PacketRoleMeaning) -> &'static str {
    match role {
        PacketRoleMeaning::Direction { .. } => "direction",
        PacketRoleMeaning::CommandCode {} => "command",
        PacketRoleMeaning::Version { .. } => "version",
        PacketRoleMeaning::ResponseStatus { .. } => "status",
        PacketRoleMeaning::Sequence {} => "sequence",
        PacketRoleMeaning::PayloadLength {} => "payload_length",
    }
}

fn shared_header(
    record: &str,
    bytes: u8,
    fields: &[(PacketRoleMeaning, Vec<Segment>)],
    algorithm: crate::workflows::message_semantics::IntegrityAlgorithm,
    order: OctetOrder,
) -> Result<message_rust_module::Component, String> {
    use std::fmt::Write as _;
    let mut common = format!("pub(crate) const BYTES: usize = {bytes};\n");
    let mut definition = String::from("pub(crate) struct Header {\n");
    let mut encode = String::from(
        "impl Header {\n    pub(crate) fn encode(&self, body: Option<(&[u8], u8)>) -> Vec<u8> {\n        let mut bytes = vec![0; BYTES];\n",
    );
    let mut decode = String::from(
        "impl Header {\n    pub(crate) fn decode(bytes: &[u8]) -> Self {\n        Self {\n",
    );
    for (role, segments) in fields {
        let field = role_field(role);
        let geometry: Vec<_> = segments
            .iter()
            .map(|s| (s.byte_offset, s.low_bit, s.width))
            .collect();
        let constant = field.to_ascii_uppercase();
        writeln!(
            common,
            "const {constant}: &[(usize,u8,u8)] = &{geometry:?};"
        )
        .unwrap();
        let native = unsigned_type(width(segments));
        writeln!(definition, "    pub(crate) {field}: {native},").unwrap();
        let value = if native == "u64" {
            format!("self.{field}")
        } else {
            format!("u64::from(self.{field})")
        };
        writeln!(encode, "        insert(&mut bytes, {value}, {constant});").unwrap();
        // Each read returns exactly the number of bits in its validated geometry.
        let narrow = if native == "u64" {
            String::new()
        } else {
            format!(" as {native}")
        };
        writeln!(
            decode,
            "            {field}: read(bytes, {constant}){narrow},"
        )
        .unwrap();
    }
    writeln!(common, "{definition}}}\n{encode}        if let Some((payload, terminator)) = body {{\n            bytes.extend_from_slice(payload);\n            bytes.push(terminator);\n        }}\n        let trailer = integrity(&bytes);\n        bytes.extend_from_slice(&trailer);\n        bytes\n    }}\n}}").unwrap();
    decode.push_str("        }\n    }\n}\n");
    let length_type = fields
        .iter()
        .find_map(|(role, segments)| {
            matches!(role, PacketRoleMeaning::PayloadLength {})
                .then(|| unsigned_type(width(segments)))
        })
        .ok_or("Missing validated packet length role")?;
    let length = match length_type {
        "u8" | "u16" => "Some(usize::from(self.header.payload_length))",
        _ => "usize::try_from(self.header.payload_length).ok()",
    };
    decode.push_str(&LENGTH_DELIMITED_FRAME.replace("LENGTH_AS_USIZE", length));

    let (_, polynomial, initial, final_xor) = algorithm.reflected_parameters();
    let bytes = match order {
        OctetOrder::MostSignificantFirst => "to_be_bytes",
        OctetOrder::LeastSignificantFirst => "to_le_bytes",
    };
    writeln!(common, "pub(crate) fn integrity(packet: &[u8]) -> [u8;2] {{\n    reflected_checksum(packet, {polynomial:#06x}, {initial:#06x}, {final_xor:#06x}).{bytes}()\n}}").unwrap();
    Ok(message_rust_module::Component {
        module: "packet_header",
        record: record.into(),
        common: message_rust_module::Fragment {
            source: common,
            dependencies: vec![RuntimePart::Insert, RuntimePart::ReflectedChecksum],
        },
        decode: message_rust_module::Fragment {
            source: decode,
            dependencies: vec![RuntimePart::Read, RuntimePart::DecodeError],
        },
    })
}

/// Layout of one admitted packet direction, lowered from borrowed master records.
struct PacketLayout<'a> {
    header: &'a str,
    header_bytes: u8,
    fields: Vec<(PacketRoleMeaning, Vec<Segment>)>,
    sequence_role: &'a PacketRole,
    sequence_width: u32,
    algorithm: crate::workflows::message_semantics::IntegrityAlgorithm,
    order: OctetOrder,
    payload: PacketPayload<'a>,
    terminator: u8,
    count_terminator: bool,
    command: u64,
}

impl<'a> PacketLayout<'a> {
    fn lower(
        ir: &'a SemanticIr,
        entity: &str,
        direction: PayloadDirection,
    ) -> Result<Self, String> {
        let fact = |id| message_wire_rust::fact(ir, id);
        let Some(Fact::PacketHeaderRoles { header, roles }) = fact(message_packet_roles::RECORD)
        else {
            return Err("Missing validated packet header roles".into());
        };
        let Some(Fact::PacketHeader {
            byte_count,
            fields,
            payload_encoding,
            ..
        }) = fact(header)
        else {
            return Err(format!("Missing validated packet header {header}"));
        };
        let Some(Fact::LengthDelimitedPayload {
            terminator,
            length_includes_terminator,
            ..
        }) = fact(payload_encoding)
        else {
            return Err(format!(
                "Unsupported packet payload framing in {payload_encoding}"
            ));
        };
        let Some(Finding::Structural {
            fact:
                Fact::PacketIntegrity {
                    algorithm,
                    trailer_byte_order,
                    ..
                },
        }) = ir
            .message_semantics
            .get(message_packet_integrity::RECORD)
            .map(|record| &record.finding)
        else {
            return Err("Missing independently validated packet integrity".into());
        };
        let Some(IdentifierAssessment::ModelSupported {
            value: Literal::Integer(code),
            ..
        }) = ir
            .message_index
            .as_ref()
            .and_then(|index| index.get(entity))
            .and_then(|entry| entry.wire_discriminator.as_ref())
        else {
            return Err(format!("Missing integer wire discriminator for {entity}"));
        };
        let subject = message_formalization::subject_for(entity, direction);
        let fields = write_segments(fields, roles).ok_or("Unsupported header segment layout")?;
        let sequence_role = roles
            .iter()
            .find(|role| matches!(role.meaning, PacketRoleMeaning::Sequence {}))
            .ok_or("Missing sequence role")?;
        let sequence_width = fields
            .iter()
            .find_map(|(role, segments)| {
                matches!(role, PacketRoleMeaning::Sequence {}).then(|| width(segments))
            })
            .ok_or("Missing sequence field")?;
        Ok(Self {
            header,
            header_bytes: *byte_count,
            fields,
            sequence_role,
            sequence_width,
            algorithm: *algorithm,
            order: *trailer_byte_order,
            payload: payload_layout(ir, &subject, direction)
                .ok_or_else(|| format!("Unsupported directional payload for {subject}"))?,
            terminator: *terminator,
            count_terminator: *length_includes_terminator,
            command: u64::try_from(*code).map_err(|_| "Negative unsigned command code")?,
        })
    }

    fn parameter_types(
        &self,
        message: &str,
        receives: bool,
    ) -> BTreeMap<String, serde_json::Value> {
        let mut fields = BTreeMap::new();
        let sequence = unsigned_type(self.sequence_width);
        fields.insert(
            format!("{message}::sequence"),
            json!({
                "record": message_packet_roles::RECORD, "header_record": self.header,
                "wire_binding": self.sequence_role, "width_bits": self.sequence_width,
                "presence": {"kind":"required"}, "outgoing_rust_type": sequence,
            }),
        );
        if let PacketPayload::Enumeration {
            record,
            values,
            optional,
            case_sensitive,
        } = self.payload
        {
            fields.insert(format!("{message}::payload"), json!({
                "record": record, "wire_literals": values, "case_sensitive": case_sensitive,
                "presence": {"kind": if optional {"optional"} else {"required"}},
                "terminator": self.terminator, "length_includes_terminator": self.count_terminator,
                "outgoing_rust_type": if optional {"Option<Payload>"} else {"Payload"},
            }));
        }
        if receives {
            for field in fields.values_mut() {
                field["received_rust_type"] = field["outgoing_rust_type"].clone();
            }
        }
        fields
    }
}

pub(super) fn generate(
    ir: &SemanticIr,
    entity: &str,
    allow_model_supported: bool,
    mode: Mode<'_>,
) -> Result<RustModule, String> {
    use std::fmt::Write as _;

    let layout = PacketLayout::lower(ir, entity, mode.direction())?;
    let fields = &layout.fields;
    let code = layout.command;
    let terminator = layout.terminator;
    let length_includes_terminator = layout.count_terminator;
    let (values, optional, case_sensitive) = match layout.payload {
        PacketPayload::Empty => (None, false, true),
        PacketPayload::Enumeration {
            values,
            optional,
            case_sensitive,
            ..
        } => (Some(values), optional, case_sensitive),
    };
    let len = if values.is_none() {
        "0"
    } else if !length_includes_terminator {
        "data.len()"
    } else if optional {
        "data.len() + usize::from(!data.is_empty())"
    } else {
        "data.len() + 1"
    };
    let definition = shared_header(
        layout.header,
        layout.header_bytes,
        fields,
        layout.algorithm,
        layout.order,
    )?;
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
    let metadata = format!(
        "//! Generated {artifact}.\n\n\
         pub const GENERATION_SCOPE: &str = {:?};\n\
         pub const ASSURANCE_POLICY: &str = {assurance:?};\n\
         pub const SOURCE_FINGERPRINT: &str = {:?};\n\
         pub const MESSAGE_ID: &str = {entity:?};\n",
        mode.scope(),
        ir.document.source_fingerprint,
    );
    let mut output = String::new();
    let mut exports = vec!["encode", "EncodeError"];
    if let Mode::Request(status) | Mode::RequestCodec(status) = mode {
        exports.push("REQUEST_STATUS_POLICY");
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
            exports.push("REQUIRED_ENDPOINT_CAPABILITY");
            writeln!(
                output,
                "pub const REQUIRED_ENDPOINT_CAPABILITY: &str = {capability:?};"
            )
            .unwrap();
        }
    }
    if let Some(values) = values {
        exports.push("Payload");
        write_payload_enum(&mut output, values);
    }
    let message = match mode.direction() {
        PayloadDirection::Outgoing => "Request",
        PayloadDirection::Response => "Response",
    };
    exports.push(message);
    let sequence_width = layout.sequence_width;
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
    if sequence_width < u64::BITS {
        let maximum = (1u64 << sequence_width) - 1;
        writeln!(
            output,
            "    if sequence > {maximum} {{ return Err(EncodeError::InvalidSequence); }}"
        )
        .unwrap();
    }
    writeln!(output, "    let header = header::Header {{").unwrap();
    for (role, segments) in fields {
        let native = unsigned_type(width(segments));
        let value = match role {
            PacketRoleMeaning::Direction { request, response } => match mode.direction() {
                PayloadDirection::Outgoing => request.to_string(),
                PayloadDirection::Response => response.to_string(),
            },
            PacketRoleMeaning::CommandCode {} => code.to_string(),
            PacketRoleMeaning::Version { current } => current.to_string(),
            PacketRoleMeaning::ResponseStatus { success } => match mode {
                Mode::SuccessResponse | Mode::SuccessResponseCodec => success.to_string(),
                _ if native == "u64" => "REQUEST_STATUS_POLICY.0".into(),
                _ => format!("REQUEST_STATUS_POLICY.0 as {native}"),
            },
            PacketRoleMeaning::Sequence {} if native == "u64" => "sequence".into(),
            PacketRoleMeaning::Sequence {} => format!("sequence as {native}"),
            PacketRoleMeaning::PayloadLength {} if values.is_none() => "0".into(),
            PacketRoleMeaning::PayloadLength {} => format!("({len}) as {native}"),
        };
        let name = role_field(role);
        if name == value {
            writeln!(output, "        {name},").unwrap();
        } else {
            writeln!(output, "        {name}: {value},").unwrap();
        }
    }
    let body = if values.is_none() {
        "None".into()
    } else if optional {
        format!("payload.map(|value| (value.as_str().as_bytes(), {terminator}))")
    } else {
        format!("Some((data, {terminator}))")
    };
    writeln!(output, "    }};\n    Ok(header.encode({body}))\n}}").unwrap();
    let directional_api = message_rust_module::DirectionalApi {
        entity: entity.into(),
        message_type: message,
        body: output,
        exports: exports.into_iter().map(str::to_owned).collect(),
        runtime: [RuntimePart::EncodeError].into(),
    };
    let mut output = metadata;
    if matches!(mode, Mode::RequestCodec(_)) {
        write_request_parser(
            &mut output,
            fields,
            values
                .is_some()
                .then_some((terminator, length_includes_terminator)),
            code,
            ir,
        )?;
    }
    if matches!(mode, Mode::SuccessResponseCodec) {
        let response = ResponseDecode {
            values,
            optional,
            case_sensitive,
            terminator,
            count_terminator: length_includes_terminator,
        };
        write_response_parser(&mut output, fields, response, code, ir)?;
    }
    let codec = matches!(mode, Mode::RequestCodec(_) | Mode::SuccessResponseCodec);
    Ok(RustModule {
        body: output,
        directional_api: Some(directional_api),
        parameter_types: layout.parameter_types(message, codec),
        components: vec![message_rust_module::ComponentUse {
            alias: Some("header"),
            used_outside_type: codec,
            definition,
            receive: codec,
        }],
        runtime: if codec {
            [RuntimePart::DecodeError].into()
        } else {
            BTreeSet::new()
        },
    })
}

fn unsigned_type(width: u32) -> &'static str {
    match width {
        0..=8 => "u8",
        9..=16 => "u16",
        17..=32 => "u32",
        _ => "u64",
    }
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
    let native = unsigned_type(width);
    let native_width = matches!(width, 8 | 16 | 32 | 64);
    let visibility = if native_width { "pub " } else { "" };
    writeln!(output, "/// Application packet with a source-defined {width}-bit sequence.\n#[derive(Clone, Copy, Debug, Eq, PartialEq)]\npub struct {message} {{\n    {visibility}sequence: {native},").unwrap();
    if has_payload {
        writeln!(output, "    pub payload: {ty},").unwrap();
    }
    writeln!(output, "}}\nimpl {message} {{").unwrap();
    let argument = if has_payload {
        format!(", payload: {ty}")
    } else {
        String::new()
    };
    writeln!(output, "    /// Constructs a packet after checking the sequence against its wire width.\n    pub fn new(sequence: impl TryInto<{native}>{argument}) -> Result<Self, EncodeError> {{\n        let sequence = sequence.try_into().map_err(|_| EncodeError::InvalidSequence)?;").unwrap();
    if !native_width {
        let maximum = (1u64 << width) - 1;
        writeln!(
            output,
            "        if sequence > {maximum} {{ return Err(EncodeError::InvalidSequence); }}"
        )
        .unwrap();
    }
    let member = if has_payload { ", payload" } else { "" };
    let payload_argument = if has_payload { ", self.payload" } else { "" };
    let widen = if native == "u64" {
        "self.sequence"
    } else {
        "u64::from(self.sequence)"
    };
    writeln!(output, "        Ok(Self {{ sequence{member} }})\n    }}\n    pub fn sequence(&self) -> {native} {{ self.sequence }}\n    pub fn encode(self) -> Result<Vec<u8>, EncodeError> {{ encode({widen}{payload_argument}) }}\n}}").unwrap();
}

fn write_request_parser(
    output: &mut String,
    fields: &[(PacketRoleMeaning, Vec<Segment>)],
    payload: Option<(u8, bool)>,
    command: u64,
    ir: &SemanticIr,
) -> Result<(), String> {
    use std::fmt::Write as _;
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
    write_length_check(output, payload.is_some(), false);
    if payload.is_some() {
        output.push_str(REQUEST_DECODE_PAYLOAD);
    } else {
        output
            .push_str("    Request::new(sequence).map_err(|_| DecodeError::WrongSequence)\n}\n\n");
    }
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
        let expression = format!("header.{}", role_field(role));
        match role {
            PacketRoleMeaning::Sequence {} => {
                writeln!(output, "    let sequence = {expression};").unwrap()
            }
            PacketRoleMeaning::PayloadLength {} => {}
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
                            let native = unsigned_type(width(segments));
                            if native == "u64" {
                                "REQUEST_STATUS_POLICY.0".into()
                            } else {
                                format!("REQUEST_STATUS_POLICY.0 as {native}")
                            }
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
    payload: ResponseDecode<'_>,
    command: u64,
    ir: &SemanticIr,
) -> Result<(), String> {
    use std::fmt::Write as _;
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
    let sequence_width = fields
        .iter()
        .find_map(|(role, segments)| {
            matches!(role, PacketRoleMeaning::Sequence {}).then(|| width(segments))
        })
        .ok_or("Missing sequence field")?;
    let native = unsigned_type(sequence_width);
    output.push_str(
        &REQUEST_DECODE_HEADER
            .replace(
                "Decode one request in the same version and status policy as the encoder.",
                "Decode one current-version successful reply for the expected request sequence.",
            )
            .replace(
                "packet: &[u8]) -> Result<Request",
                &format!("packet: &[u8], expected_sequence: {native}) -> Result<Response"),
            ),
    );
    write_decode_fields(output, fields, command, PayloadDirection::Response);
    write_length_check(output, payload.values.is_some(), payload.optional);
    output.push_str(
        "    if sequence != expected_sequence { return Err(DecodeError::WrongSequence); }\n",
    );
    if let Some(values) = payload.values {
        if payload.optional {
            output.push_str("    let payload = if body.is_empty() { None } else {\n        Some(decode_payload(body)?)\n    };\n");
        } else {
            output.push_str("    let payload = decode_payload(body)?;\n");
        }
        output.push_str("    Response::new(sequence, payload).map_err(|_| DecodeError::WrongSequence)\n}\n\nfn decode_payload(payload: &[u8]) -> Result<Payload, DecodeError> {\n    let content = payload.strip_suffix(&[TERMINATOR]).ok_or(DecodeError::InvalidTerminator)?;\n    let text = std::str::from_utf8(content).map_err(|_| DecodeError::InvalidPayload)?;\n");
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
        output
            .push_str("    Response::new(sequence).map_err(|_| DecodeError::WrongSequence)\n}\n\n");
    }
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
    let frame = header::Frame::parse(packet, MAXIMUM_PAYLOAD)?;
    let header = &frame.header;
"#;

fn write_length_check(output: &mut String, has_payload: bool, optional: bool) {
    if !has_payload {
        output.push_str("    if header.payload_length != 0 { return Err(DecodeError::InvalidPayload); }\n    frame.payload(false)?;\n");
    } else if optional {
        output.push_str(
            "    let body = frame.payload(header.payload_length != 0 && !COUNT_TERMINATOR)?;\n",
        );
    } else {
        output.push_str("    let body = frame.payload(!COUNT_TERMINATOR)?;\n");
    }
}

/// Parse the header before scope-specific discrimination. The validated length then
/// bounds the borrowed payload and positions the integrity trailer.
const LENGTH_DELIMITED_FRAME: &str = r#"
pub(crate) struct Frame<'a> {
    pub(crate) header: Header,
    packet: &'a [u8],
    maximum: usize,
}

impl<'a> Frame<'a> {
    pub(crate) fn parse(packet: &'a [u8], maximum: usize) -> Result<Self, DecodeError> {
        let minimum = BYTES + 2;
        let size = packet.len().checked_sub(minimum).ok_or(DecodeError::Truncated)?;
        if size > maximum {
            return Err(DecodeError::Oversized);
        }
        Ok(Self { header: Header::decode(&packet[..BYTES]), packet, maximum })
    }

    pub(crate) fn payload(&self, uncounted_terminator: bool) -> Result<&'a [u8], DecodeError> {
        let size = LENGTH_AS_USIZE
            .and_then(|len| len.checked_add(usize::from(uncounted_terminator)))
            .filter(|&len| len <= self.maximum).ok_or(DecodeError::Oversized)?;
        let observed = self.packet.len() - BYTES - 2;
        match observed.cmp(&size) {
            std::cmp::Ordering::Less => return Err(DecodeError::Truncated),
            std::cmp::Ordering::Greater => return Err(DecodeError::LengthMismatch),
            std::cmp::Ordering::Equal => {}
        }
        let (body, trailer) = self.packet.split_at(BYTES + size);
        if integrity(body) != trailer {
            return Err(DecodeError::IntegrityMismatch);
        }
        Ok(&body[BYTES..])
    }
}
"#;

const REQUEST_DECODE_PAYLOAD: &str = r#"    let payload = body
        .strip_suffix(&[TERMINATOR]).ok_or(DecodeError::InvalidTerminator)?;
    let content = std::str::from_utf8(payload).map_err(|_| DecodeError::InvalidPayload)?;
    let payload = Payload::try_from(content).map_err(|_| DecodeError::InvalidPayload)?;
    Request::new(sequence, payload).map_err(|_| DecodeError::WrongSequence)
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
) -> Result<RustModule, String> {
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
    let mut body = format!(
        "//! Generated {purpose}.\n\npub const GENERATION_SCOPE: &str = {scope:?};\npub const ASSURANCE_POLICY: &str = {policy:?};\npub const SOURCE_FINGERPRINT: &str = {:?};\n",
        ir.document.source_fingerprint,
    );
    let parameters = format!(
        "pub(crate) const FRAMING: EscapedFraming = EscapedFraming {{\n    delimiter: {delimiter}, escape: {escape}, optional_prefix: {initial_delimiter_optional},\n    substitutions: &{substitutions:?},\n}};\n"
    );
    let definition = message_rust_module::Component {
        module: "stream_framing",
        record: message_packet_rules::STREAM_RECORD.into(),
        common: message_rust_module::Fragment {
            source: parameters,
            dependencies: vec![RuntimePart::EscapedFraming],
        },
        decode: Default::default(),
    };
    let api = message_rust_module::DirectionalApi {
        entity: message_packet_rules::STREAM_RECORD.into(),
        message_type: "EnvelopeError",
        body: format!(
            "pub const STREAM_PROFILE: &str = {scheme:?};\n/// Escape a complete application packet for this stream profile.\npub fn wrap(packet: &[u8], initial_delimiter: bool) -> Result<Vec<u8>, EnvelopeError> {{\n    FRAMING.wrap(packet, initial_delimiter)\n}}\n"
        ),
        exports: vec![
            "STREAM_PROFILE".into(),
            "wrap".into(),
            "EnvelopeError".into(),
        ],
        runtime: [RuntimePart::EnvelopeError].into(),
    };
    let mut runtime = BTreeSet::new();
    if frame_codec {
        body.push_str("/// Decode one complete, bounded frame using this stream profile.\npub fn decode_frame(encoded: &[u8], maximum: usize) -> Result<Option<Vec<u8>>, FrameError> { FRAMING.decode_frame(encoded, maximum) }\n");
        runtime.insert(RuntimePart::FrameDecoder);
    }
    Ok(RustModule {
        body,
        runtime,
        directional_api: Some(api),
        components: vec![message_rust_module::ComponentUse {
            definition,
            alias: None,
            receive: false,
            used_outside_type: frame_codec,
        }],
        ..Default::default()
    })
}

pub(super) const STREAM_FRAME_DECODER: &str = r#"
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
impl EscapedFraming {
pub(crate) fn decode_frame(&self, encoded: &[u8], maximum: usize) -> Result<Option<Vec<u8>>, FrameError> {
    if encoded.last() != Some(&self.delimiter) {
        return Err(FrameError::MissingDelimiter);
    }
    let mut frames = encoded.split(|&byte| byte == self.delimiter).filter(|frame| !frame.is_empty());
    let Some(frame) = frames.next() else {
        return Ok(None);
    };
    if frames.next().is_some() {
        return Err(FrameError::MultiplePackets);
    }

    let mut data = Vec::new();
    let mut encoded = frame.iter().copied();
    while let Some(byte) = encoded.next() {
        let value = if byte == self.escape {
            let escaped = encoded.next().ok_or(FrameError::InvalidEscape)?;
            self.substitutions.iter()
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
}
"#;

pub(super) const ENVELOPE_ERROR: &str = r#"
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

"#;

pub(super) const ESCAPED_FRAMING: &str = r#"
pub(crate) struct EscapedFraming {
    pub(crate) delimiter: u8,
    pub(crate) escape: u8,
    pub(crate) optional_prefix: bool,
    pub(crate) substitutions: &'static [(u8, u8)],
}

/// Escape an already assembled application packet, including its integrity trailer.
impl EscapedFraming {
pub(crate) fn wrap(&self, packet: &[u8], initial_delimiter: bool) -> Result<Vec<u8>, EnvelopeError> {
    if packet.is_empty() {
        return Err(EnvelopeError::EmptyPacket);
    }
    if !initial_delimiter && !self.optional_prefix {
        return Err(EnvelopeError::MissingInitialDelimiter);
    }
    let mut output = Vec::new();
    if initial_delimiter {
        output.push(self.delimiter);
    }
    for &byte in packet {
        if let Some((_, escaped)) = self.substitutions.iter().find(|(original, _)| *original == byte) {
            output.extend_from_slice(&[self.escape, *escaped]);
        } else {
            output.push(byte);
        }
    }
    output.push(self.delimiter);
    Ok(output)
}
}
"#;

pub(super) fn payload_members(values: &BTreeSet<String>) -> impl Iterator<Item = (String, &str)> {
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
    output.push_str("    }}\n}\nimpl core::str::FromStr for Payload {\n    type Err = EncodeError;\n    fn from_str(value: &str) -> Result<Self, Self::Err> { match value {\n");
    for (variant, literal) in payload_members(values) {
        writeln!(output, "        {literal:?} => Ok(Self::{variant}),").unwrap();
    }
    output.push_str("        _ => Err(EncodeError::InvalidPayload),\n    }}\n}\n");
    output.push_str("impl TryFrom<&str> for Payload {\n    type Error = EncodeError;\n    fn try_from(value: &str) -> Result<Self, Self::Error> { value.parse() }\n}\n");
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
