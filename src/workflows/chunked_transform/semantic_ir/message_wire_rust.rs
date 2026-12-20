// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Deterministic lowering for the closed subset of text wire semantics.

// Each finding is checked against the emitter's supported subset before a task can
// claim wire readiness. New codec shapes need an explicit lowering and check.

use super::*;
#[path = "message_structured_rust.rs"]
pub(super) mod structured;
use crate::workflows::message_semantics::{
    Applicability, Binding, CommentBody, Effect, Fact, Finding, IntegerSyntax, PositiveInterval,
    Predicate, Presence, ShortMessage, TextBodyLayout, TextMessageBehavior, TrailingFields,
    ValueType,
};
pub(super) use structured::{TEXT_VALUES, binding_matches_name as named_binding_covers};

#[path = "message_codec_verification.rs"]
mod verification;
pub(super) use verification::{
    CodecVerification, FrameExample, codec_cases, execute_assertions, frame_examples,
};
#[cfg(test)]
pub(super) use verification::{verify_codec, verify_codec_with_examples, verify_packet};

pub(super) fn fact<'a>(ir: &'a SemanticIr, id: &str) -> Option<&'a Fact> {
    ir.message_semantics.get(id)?.finding.supported_fact()
}

pub(super) fn text_wire_bindings<'a>(
    ir: &'a SemanticIr,
    id: &str,
) -> impl Iterator<Item = &'a Fact> {
    [
        message_wire::record_id(&format!("{}{id}", message_wire::CODEC_PREFIX)),
        message_wire::record_id(&format!("wire:{id}")),
    ]
    .into_iter()
    .filter_map(move |key| fact(ir, &key))
}

pub(super) fn selector_agrees(ir: &SemanticIr, id: &str, expected: &str) -> bool {
    use message_identifier::IdentifierAssessment;
    let indexed = ir
        .message_index
        .as_ref()
        .and_then(|index| index.get(id))
        .and_then(|message| message.wire_discriminator.as_ref());
    if matches!(indexed, Some(IdentifierAssessment::ModelSupported { value, .. })
        if !matches!(value, Literal::Text(text) if text == expected))
    {
        return false;
    }
    text_wire_bindings(ir, id).all(|fact| match fact {
        Fact::TextWireMessage { selector, .. } | Fact::TextWireUse { selector, .. } => {
            selector == expected
        }
        _ => false,
    })
}

pub(super) fn standard_selector_allows(ir: &SemanticIr, selector: &str) -> bool {
    let Some(framing) = ir.message_semantics.get(message_framing::RECORD) else {
        return true;
    };
    let single_letter = ir.graph.nodes.iter().any(|node| {
        framing.evidence.contains(&node.id)
            && matches!(&node.data, NodeData::Evidence { quote, .. } if declares_single_letter_selector(quote))
    });
    !single_letter || matches!(selector.as_bytes(), [letter] if letter.is_ascii_alphabetic())
}

pub(super) fn declares_single_letter_selector(quote: &str) -> bool {
    single_letter_selector_role(quote).is_some()
}

pub(super) use super::super::message_discovery::single_letter_selector_role;

pub(super) fn closure(ir: &SemanticIr, entity: &str) -> Vec<String> {
    let subject = message_formalization::subject(entity);
    let mut ids = vec![message_wire::record_id(&format!("wire:{entity}"))];
    ids.extend(ir.message_semantics.iter().filter(|(_, record)| {
        matches!(record.finding.supported_fact(), Some(Fact::BehaviorRule { message, .. }) if message == &subject)
    }).map(|(id, _)| id.clone()));
    ids
}

pub(super) fn grammar(
    encoding: &str,
    delimiters: &[String],
    separators: &[String],
    comment: Option<&str>,
) -> bool {
    // All supported line endings share a final sentinel. No separator can
    // contain that sentinel, although it may be a prefix of a longer ending.
    let Some(sentinel) = delimiters
        .first()
        .filter(|d| d.is_ascii())
        .and_then(|d| d.as_bytes().last())
    else {
        return false;
    };
    encoding.eq_ignore_ascii_case("ascii")
        && !sentinel.is_ascii_graphic()
        && *sentinel != b' '
        && delimiters.iter().all(|d| {
            d.is_ascii()
                && d.as_bytes().last() == Some(sentinel)
                && d.bytes().filter(|b| b == sentinel).count() == 1
        })
        && !separators.is_empty()
        && separators.iter().all(|s| {
            s.len() == 1
                && s.as_bytes()[0].is_ascii_whitespace()
                && !s.as_bytes().contains(sentinel)
        })
        && comment.is_none_or(|c| c.len() == 1 && c.as_bytes()[0].is_ascii_graphic())
}

pub(super) fn spelling(value: &str, separators: &[String], comment: Option<&str>) -> bool {
    !value.is_empty()
        && value.bytes().all(|b| b.is_ascii_graphic())
        && separators.iter().all(|s| !value.contains(s))
        && comment.is_none_or(|c| !value.contains(c))
}

pub(super) struct Field<'a> {
    pub(super) id: &'a str,
    unit: Option<&'a str>,
}

pub(super) fn positional_integer<'a>(ir: &'a SemanticIr, subject: &str) -> Option<Field<'a>> {
    let Fact::PayloadContract {
        parameters,
        cardinality,
        ..
    } = fact(ir, &format!("{subject}:payload_contract"))?
    else {
        return None;
    };
    let Fact::Cardinality {
        minimum: 1,
        maximum: 1,
        ..
    } = fact(ir, cardinality)?
    else {
        return None;
    };
    let id = parameters.first()?;
    if parameters.len() != 1 {
        return None;
    }
    let Fact::Parameter {
        binding: Binding::Position { index: 0 },
        value: ValueType::LogicalInteger {},
        presence: Presence::Required {},
        unit,
        default: None,
        ..
    } = fact(ir, id)?
    else {
        return None;
    };
    Some(Field {
        id,
        unit: unit.as_deref(),
    })
}

pub(super) fn behavior_supported(
    ir: &SemanticIr,
    subject: &str,
    field: &Field<'_>,
    behavior: &TextMessageBehavior,
) -> bool {
    let mut existing = ir.message_semantics.values().filter_map(|record| {
        let Fact::BehaviorRule {
            message,
            applicability,
            effect,
            ..
        } = record.finding.supported_fact()?
        else {
            return None;
        };
        (message == subject).then_some((applicability, effect))
    });
    match behavior {
        TextMessageBehavior::CodecOnly {} => existing.next().is_none(),
        TextMessageBehavior::PeriodicReport { zero_disables, .. } => {
            let rule = existing.next();
            *zero_disables
                && field.unit.is_some_and(|unit| !unit.trim().is_empty())
                && matches!(rule, Some((
                    Applicability::When { predicate: Predicate::ParameterEquals {
                        parameter, value: Literal::Integer(0),
                    }},
                    Effect::DisablePeriodicSending {},
                )) if parameter == field.id)
                && existing.next().is_none()
        }
    }
}

pub(super) fn has_issue(ir: &SemanticIr, subject: &str) -> bool {
    ["authority_issue", "payload_issue", "behavior_issue"]
        .iter()
        .any(|issue| {
            ir.message_semantics
                .get(&format!("{subject}:{issue}"))
                .is_some_and(|record| {
                    !matches!(
                        record.finding,
                        Finding::Absent {} | Finding::NotApplicable {}
                    )
                })
        })
}

pub(super) struct TextFrame<'a> {
    selector: &'a str,
    delimiters: &'a [String],
    field_separators: &'a [String],
    comment_prefix: Option<&'a str>,
    integer: IntegerSyntax,
    short: Option<ShortMessage>,
    tail: Option<TrailingFields>,
    comment: Option<CommentBody>,
}

pub(super) fn frame<'a>(
    ir: &'a SemanticIr,
    syntax: &str,
    selector: &'a str,
) -> Option<TextFrame<'a>> {
    let frame = outbound_frame(ir, syntax, selector)?;
    (frame.short.is_some() && frame.tail.is_some() && frame.comment.is_some()).then_some(frame)
}

pub(super) fn outbound_frame<'a>(
    ir: &'a SemanticIr,
    syntax: &str,
    selector: &'a str,
) -> Option<TextFrame<'a>> {
    let Fact::TextWireSyntax {
        framing,
        integer: Some(integer),
        short,
        tail,
        layout: Some(TextBodyLayout::SelectorThenDelimitedFields),
        comment,
    } = fact(ir, syntax)?
    else {
        return None;
    };
    let Fact::Framing {
        encoding,
        delimiters,
        field_separators,
        comment_prefix,
    } = fact(ir, framing)?
    else {
        return None;
    };
    let prefix = comment_prefix.as_deref();
    if !grammar(encoding, delimiters, field_separators, prefix)
        || !spelling(selector, field_separators, prefix)
        || comment.is_some_and(|comment| (comment == CommentBody::NoComment) != prefix.is_none())
    {
        return None;
    }
    Some(TextFrame {
        selector,
        delimiters,
        field_separators,
        comment_prefix: prefix,
        integer: *integer,
        short: *short,
        tail: *tail,
        comment: *comment,
    })
}

impl TextFrame<'_> {
    fn write_constants(
        &self,
        output: &mut String,
        receive: bool,
        structured: bool,
    ) -> Result<(), String> {
        use std::fmt::Write as _;
        let Self {
            selector,
            delimiters,
            field_separators,
            comment_prefix,
            integer,
            short,
            tail,
            comment,
        } = self;
        let mut endings: Vec<_> = delimiters.iter().map(String::as_str).collect();
        endings.sort_unstable_by_key(|token| (token.len(), *token));
        let ending = *endings.first().ok_or("Missing frame ending")?;
        let separator = field_separators
            .iter()
            .find(|separator| separator.as_str() == " ")
            .or_else(|| field_separators.first())
            .ok_or("Missing field separator")?;
        if !receive {
            writeln!(
                output,
                "pub const SELECTOR: &str = {selector:?};\nconst ENDING: &str = {ending:?};\n#[allow(dead_code)]\nconst SEPARATOR: &str = {separator:?};\n#[allow(dead_code)]\nconst SIGNED: bool = {};",
                *integer == IntegerSyntax::SignedDecimal,
            ).map_err(|error| error.to_string())?;
            if structured {
                let separators: Vec<_> = field_separators.iter().map(|s| s.as_bytes()[0]).collect();
                writeln!(output, "#[allow(dead_code)]\nconst SEPARATORS: &[u8] = &{separators:?};\n#[allow(dead_code)]\nconst COMMENT: Option<&str> = {comment_prefix:?};")
                    .map_err(|error| error.to_string())?;
            }
            return Ok(());
        }
        endings.reverse();
        let separators: Vec<_> = field_separators.iter().map(|s| s.as_bytes()[0]).collect();
        writeln!(
            output,
            "pub const SELECTOR: &str = {selector:?};\nconst ENDINGS: &[&str] = &{endings:?};"
        )
        .map_err(|error| error.to_string())?;
        writeln!(output, "const ENDING: &str = {ending:?};\n#[allow(dead_code)]\nconst SEPARATOR: &str = {separator:?};\n#[allow(dead_code)]\nconst SEPARATORS: &[u8] = &{separators:?};")
            .map_err(|error| error.to_string())?;
        writeln!(
            output,
            "#[allow(dead_code)]\nconst COMMENT: Option<&str> = {comment_prefix:?};\nconst SENTINEL: u8 = {};",
            ending.as_bytes()[ending.len() - 1]
        )
        .map_err(|error| error.to_string())?;
        writeln!(
            output,
            "#[allow(dead_code)]\nconst SIGNED: bool = {};\n#[allow(dead_code)]\nconst IGNORE_TAIL: bool = {};\n#[allow(dead_code)]\nconst ALLOW_SHORT: bool = {};\nconst EMPTY_COMMENT_ALLOWED: bool = {};",
            *integer == IntegerSyntax::SignedDecimal,
            *tail == Some(TrailingFields::Ignore),
            *short == Some(ShortMessage::ContinueWithoutValue),
            *comment == Some(CommentBody::PrintableAscii),
        )
        .map_err(|error| error.to_string())
    }

    pub(super) fn supports_outbound_payload(
        &self,
        separator: Option<u8>,
        payload: &TextPayload<'_>,
    ) -> bool {
        !matches!(payload, TextPayload::Alternatives(_))
            && self.comment_prefix.is_none_or(|prefix| {
                !prefix.bytes().any(|byte| {
                    byte.is_ascii_digit()
                        || (byte == b'-' && self.integer == IntegerSyntax::SignedDecimal)
                })
            })
            && self.supports_payload(separator, payload)
    }

    pub(super) fn supports_payload(
        &self,
        separator: Option<u8>,
        payload: &TextPayload<'_>,
    ) -> bool {
        let defaults_fit =
            |value: &str| self.integer == IntegerSyntax::SignedDecimal || !value.starts_with('-');
        let lexical = !payload.has_decimal()
            || separator.is_some_and(|separator| {
                self.comment_prefix
                    .is_none_or(|comment| !comment.as_bytes().contains(&separator))
                    && self
                        .field_separators
                        .iter()
                        .chain(self.delimiters)
                        .all(|token| !token.as_bytes().contains(&separator))
            });
        lexical
            && match payload {
                TextPayload::Positional(fields) => {
                    fields
                        .kinds
                        .iter()
                        .zip(&fields.defaults)
                        .all(|(kind, default)| match kind {
                            FieldKind::TextEnum(values) => values.iter().all(|value| {
                                spelling(value, self.field_separators, self.comment_prefix)
                            }),
                            FieldKind::IntegerEnum(values) => {
                                self.integer == IntegerSyntax::SignedDecimal
                                    || values.iter().all(|value| *value >= 0)
                            }
                            _ => default.as_deref().is_none_or(defaults_fit),
                        })
                }
                TextPayload::Keyed(field) => {
                    spelling(field.name, self.field_separators, self.comment_prefix)
                        && !field.name.contains('=')
                        && self.comment_prefix != Some("=")
                        && separator != Some(b'=')
                        && field.default.as_deref().is_none_or(defaults_fit)
                }
                TextPayload::Structured(layout) => layout.accepts_frame(self, separator),
                TextPayload::Alternatives(layout) => layout.accepts_frame(self, separator),
            }
    }
}

#[derive(PartialEq, Eq)]
enum FieldKind {
    Integer,
    Decimal,
    IntegerEnum(Vec<i64>),
    TextEnum(Vec<String>),
}

pub(super) enum TextPayload<'a> {
    Positional(PositionalFields),
    Keyed(KeyedDecimal<'a>),
    Structured(structured::Layout<'a>),
    Alternatives(structured::Alternatives<'a>),
}

impl TextPayload<'_> {
    pub(super) fn has_decimal(&self) -> bool {
        match self {
            Self::Positional(fields) => fields.has_decimal(),
            Self::Keyed(_) => true,
            Self::Structured(layout) => layout.has_decimal(),
            Self::Alternatives(layout) => layout.has_decimal(),
        }
    }

    pub(super) fn capability(&self) -> &'static str {
        match self {
            Self::Positional(fields) => fields.capability(),
            Self::Keyed(_) => "single_named_decimal",
            Self::Structured(layout) if layout.has_indexed() => "indexed_text_payload",
            Self::Structured(_) => "structured_text_payload",
            Self::Alternatives(_) => "selected_text_payload_variants",
        }
    }

    pub(super) fn covers_named_slots(&self, names: &BTreeSet<&str>) -> bool {
        match self {
            Self::Positional(_) => names.is_empty(),
            Self::Keyed(field) => names.iter().all(|name| *name == field.name),
            Self::Structured(layout) => layout.covers_named_slots(names),
            Self::Alternatives(layout) => layout.covers_named_slots(names),
        }
    }

    pub(super) fn covers_indexed_slot(
        &self,
        prefix: &str,
        observed: &std::ops::RangeInclusive<u64>,
    ) -> bool {
        match self {
            Self::Structured(layout) => layout.covers_indexed_slot(prefix, observed),
            Self::Alternatives(layout) => layout.covers_indexed_slot(prefix, observed),
            _ => false,
        }
    }
}

pub(super) struct KeyedDecimal<'a> {
    name: &'a str,
    required: bool,
    default: Option<String>,
}

pub(super) struct PositionalFields {
    minimum: usize,
    kinds: Vec<FieldKind>,
    defaults: Vec<Option<String>>,
}

impl PositionalFields {
    fn has_decimal(&self) -> bool {
        self.kinds.contains(&FieldKind::Decimal)
    }

    fn capability(&self) -> &'static str {
        if self
            .kinds
            .iter()
            .any(|kind| matches!(kind, FieldKind::IntegerEnum(_) | FieldKind::TextEnum(_)))
        {
            return "positional_enumerations";
        }
        match (
            self.kinds.is_empty(),
            self.has_decimal(),
            self.kinds.contains(&FieldKind::Integer),
        ) {
            (true, _, _) => "empty_positional",
            (_, true, false) => "positional_decimals",
            (_, false, true) => "positional_integers",
            _ => "positional_numeric",
        }
    }
}

pub(super) fn text_payload<'a>(ir: &'a SemanticIr, subject: &str) -> Option<TextPayload<'a>> {
    if ir.payload_alternatives(subject).is_some() {
        return structured::Alternatives::for_subject(ir, subject).map(TextPayload::Alternatives);
    }
    let contract = format!("{subject}:payload_contract");
    simple_text_payload(ir, &contract).or_else(|| {
        structured::Layout::from_contract(ir, &contract)
            .filter(structured::Layout::has_named)
            .map(TextPayload::Structured)
    })
}

fn simple_text_payload<'a>(ir: &'a SemanticIr, contract: &str) -> Option<TextPayload<'a>> {
    let Fact::PayloadContract {
        parameters,
        cardinality,
        ..
    } = fact(ir, contract)?
    else {
        return None;
    };
    let Fact::Cardinality {
        minimum, maximum, ..
    } = fact(ir, cardinality)?
    else {
        return None;
    };
    if *maximum != parameters.len() || *minimum > *maximum {
        return None;
    }
    if *maximum == 1
        && let Some(parameter) = parameters.first()
        && let Some(field) = keyed_decimal(ir, parameter, *minimum)
    {
        return Some(TextPayload::Keyed(field));
    }
    let mut fields = BTreeMap::new();
    for parameter in parameters {
        let Fact::Parameter {
            binding: Binding::Position { index },
            value,
            presence,
            default,
            ..
        } = fact(ir, parameter)?
        else {
            return None;
        };
        let kind = match value {
            ValueType::LogicalInteger {}
            | ValueType::Integer {
                radix: 10,
                allow_plus: false,
            } => FieldKind::Integer,
            ValueType::LogicalDecimal {}
            | ValueType::Decimal {
                allow_exponent: false,
                allow_plus: false,
            } => FieldKind::Decimal,
            ValueType::IntegerEnumeration { values } if !values.is_empty() => {
                FieldKind::IntegerEnum(values.iter().copied().collect())
            }
            ValueType::CanonicalEnumeration { values }
            | ValueType::Enumeration {
                values,
                case_sensitive: true,
            } if !values.is_empty() => FieldKind::TextEnum(values.iter().cloned().collect()),
            _ => return None,
        };
        let required = *index < *minimum;
        if *index >= *maximum
            || (required && !matches!(presence, Presence::Required {}))
            || (!required && !matches!(presence, Presence::Optional {}))
        {
            return None;
        }
        let default = match default.as_ref() {
            None => None,
            Some(default) if !required && value.contains_literal(default) => match default {
                Literal::Integer(value) => Some(value.to_string()),
                Literal::Text(value) => Some(value.clone()),
                _ => return None,
            },
            _ => return None,
        };
        if fields.insert(*index, (kind, default)).is_some() {
            return None;
        }
    }
    let (kinds, defaults) = fields.into_values().unzip();
    Some(TextPayload::Positional(PositionalFields {
        minimum: *minimum,
        kinds,
        defaults,
    }))
}

fn keyed_decimal<'a>(ir: &'a SemanticIr, id: &str, minimum: usize) -> Option<KeyedDecimal<'a>> {
    let Fact::Parameter {
        binding: Binding::Key { name, separator },
        value:
            ValueType::LogicalDecimal {}
            | ValueType::Decimal {
                allow_exponent: false,
                allow_plus: false,
            },
        presence,
        default,
        ..
    } = fact(ir, id)?
    else {
        return None;
    };
    let required = match presence {
        Presence::Required {} if minimum == 1 => true,
        Presence::Optional {} if minimum == 0 => false,
        _ => return None,
    };
    let evidence = &ir.message_semantics.get(id)?.evidence;
    if separator != "="
        || !ir.graph.nodes.iter().any(|node| {
            evidence.contains(&node.id)
                && matches!(&node.data,
            NodeData::Evidence { quote, .. }
                if message_formalization::explicit_keys(quote).contains(name.as_str()))
        })
    {
        return None;
    }
    let default = match default {
        None => None,
        Some(Literal::Integer(value)) if !required => Some(value.to_string()),
        _ => return None,
    };
    Some(KeyedDecimal {
        name,
        required,
        default,
    })
}

pub(super) fn fraction_separator(ir: &SemanticIr, syntax: &str) -> Option<u8> {
    let Finding::Structural {
        fact:
            Fact::TextDecimalSyntax {
                syntax: declared,
                fraction_separator,
            },
    } = &ir
        .message_semantics
        .get(message_wire::DECIMAL_RECORD)?
        .finding
    else {
        return None;
    };
    (declared == syntax).then_some(*fraction_separator)
}

pub(super) fn outbound_empty_frame(ir: &SemanticIr, entity: &str) -> Option<String> {
    let subject = message_formalization::subject(entity);
    let key = message_wire::record_id(&format!("{}{entity}", message_wire::CODEC_PREFIX));
    let Fact::TextWireUse {
        syntax, selector, ..
    } = fact(ir, &key)?
    else {
        return None;
    };
    let Fact::TextWireSyntax {
        framing,
        layout: Some(TextBodyLayout::SelectorThenDelimitedFields),
        ..
    } = fact(ir, syntax)?
    else {
        return None;
    };
    let Fact::EmptyTextOutboundFraming {
        encoding,
        delimiter,
    } = fact(ir, framing)?
    else {
        return None;
    };
    let TextPayload::Positional(fields) = text_payload(ir, &subject)? else {
        return None;
    };
    if fields.minimum != 0
        || !fields.kinds.is_empty()
        || !message_framing::outbound_empty_grammar(encoding, delimiter)
        || selector.is_empty()
        || !selector.bytes().all(|byte| byte.is_ascii_alphanumeric())
        || !selector_agrees(ir, entity, selector)
        || !standard_selector_allows(ir, selector)
    {
        return None;
    }
    Some(format!("{selector}{delimiter}"))
}

pub(super) fn generate_text_outbound_empty(
    ir: &SemanticIr,
    entity: &str,
) -> Result<String, String> {
    let wire = outbound_empty_frame(ir, entity).ok_or("Missing validated empty outgoing frame")?;
    Ok(format!(
        "//! Outgoing encoder for one empty text frame. Receive behavior is unresolved.\n\n\
         pub const GENERATION_SCOPE: &str = \"text_empty_frame_encoder\";\n\
         pub const SOURCE_FINGERPRINT: &str = {:?};\n\
         pub const MESSAGE_ID: &str = {entity:?};\n\n\
         pub const fn encode() -> &'static [u8] {{\n    {wire:?}.as_bytes()\n}}\n",
        ir.document.source_fingerprint,
    ))
}

pub(super) fn generate_text_frame(
    ir: &SemanticIr,
    entity: &str,
    allow_model_supported: bool,
) -> Result<String, String> {
    generate_text(ir, entity, allow_model_supported, true)
}

pub(super) fn generate_text_encoder(
    ir: &SemanticIr,
    entity: &str,
    allow_model_supported: bool,
) -> Result<String, String> {
    generate_text(ir, entity, allow_model_supported, false)
}

fn generate_text(
    ir: &SemanticIr,
    entity: &str,
    allow_model_supported: bool,
    receive: bool,
) -> Result<String, String> {
    let subject = message_formalization::subject(entity);
    let key = message_wire::record_id(&format!("{}{entity}", message_wire::CODEC_PREFIX));
    let Some(Fact::TextWireUse {
        syntax, selector, ..
    }) = fact(ir, &key)
    else {
        return Err("Missing validated text frame use".into());
    };
    let get_frame = if receive { frame } else { outbound_frame };
    let frame = get_frame(ir, syntax, selector).ok_or("Missing validated text frame layout")?;
    let separator = fraction_separator(ir, syntax);
    let payload = text_payload(ir, &subject).ok_or("Unsupported text payload layout")?;
    let supported = if receive {
        frame.supports_payload(separator, &payload)
    } else {
        frame.supports_outbound_payload(separator, &payload)
    };
    if !supported {
        return Err("Unsupported numeric syntax or field default".into());
    }
    let policy = if allow_model_supported {
        "model_supported"
    } else {
        "reviewed"
    };
    let (description, scope) = if receive {
        (
            "Generated codec for one text message frame.",
            "text_frame_codec",
        )
    } else {
        (
            "Generated encoder for one outgoing text message frame.",
            "text_frame_encoder",
        )
    };
    let mut output = format!(
        "//! {description}\n\n\
         pub const GENERATION_SCOPE: &str = {scope:?};\n\
         pub const ASSURANCE_POLICY: &str = {policy:?};\n\
         pub const SOURCE_FINGERPRINT: &str = {:?};\n\
         pub const MESSAGE_ID: &str = {entity:?};\n",
        ir.document.source_fingerprint,
    );
    frame.write_constants(&mut output, receive, true)?;
    if receive {
        output.push_str(TEXT_FRAMING);
    }
    match payload {
        TextPayload::Structured(layout) => layout.write(
            &mut output,
            separator,
            receive,
            false,
            receive && frame.short == Some(ShortMessage::ContinueWithoutValue),
        )?,
        TextPayload::Alternatives(layout) => layout.write(&mut output, separator)?,
        TextPayload::Positional(_) | TextPayload::Keyed(_) => {
            let layout =
                structured::Layout::from_contract(ir, &format!("{subject}:payload_contract"))
                    .ok_or("Unsupported typed field layout")?;
            layout.write(
                &mut output,
                separator,
                receive,
                matches!(payload, TextPayload::Keyed(_)),
                receive && frame.short == Some(ShortMessage::ContinueWithoutValue),
            )?;
        }
    }
    Ok(output)
}

pub(super) fn generate(ir: &SemanticIr, entity: &str) -> Result<String, String> {
    use std::fmt::Write as _;
    let subject = message_formalization::subject(entity);
    let wire_id = message_wire::record_id(&format!("wire:{entity}"));
    let Some(Fact::TextWireMessage {
        selector,
        sender,
        receiver,
        syntax,
        behavior,
        ..
    }) = fact(ir, &wire_id)
    else {
        return Err("Missing validated text wire message".into());
    };
    let frame = frame(ir, syntax, selector).ok_or("Missing validated text wire syntax")?;
    let field = positional_integer(ir, &subject).ok_or("Unsupported text wire field layout")?;
    let mut output = String::new();
    writeln!(
        output,
        "// Generated by AIAGENTS from source fingerprint {}.",
        ir.document.source_fingerprint
    )
    .map_err(|error| error.to_string())?;
    writeln!(
        output,
        "pub const SENDER: &str = {sender:?};\npub const RECEIVER: &str = {receiver:?};"
    )
    .map_err(|error| error.to_string())?;
    writeln!(output, "pub const UNIT: Option<&str> = {:?};", field.unit)
        .map_err(|error| error.to_string())?;
    frame.write_constants(&mut output, true, false)?;
    for part in [
        INTEGER_CODE,
        PARSE_ERROR,
        TEXT_FRAMING,
        INTEGER_MESSAGE,
        FRAME_INPUT,
        INTEGER_TAIL,
    ] {
        output.push_str(part);
    }
    if let TextMessageBehavior::PeriodicReport {
        report,
        zero_disables,
        positive_interval,
        ..
    } = behavior
    {
        writeln!(output, "\npub const PERIODIC_REPORT_SELECTOR: &str = {report:?};\nconst ZERO_DISABLES: bool = {zero_disables};\nconst INTERVAL_IS_EXACT: bool = {};",
            *positive_interval == PositiveInterval::Exact)
            .map_err(|error| error.to_string())?;
        output.push_str(PERIODIC_REPORT);
    }
    Ok(output)
}

pub(super) const INTEGER_CODE: &str = r#"
/// An arbitrary-length integer in canonical decimal form.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Integer(Box<str>);

impl Integer {
    pub fn parse(token: &str) -> Result<Self, ParseError> {
        Self::parse_wire(token, true)
    }

    pub(crate) fn parse_wire(token: &str, signed: bool) -> Result<Self, ParseError> {
        let (negative, digits) = match token.strip_prefix('-') {
            Some(digits) if signed => (true, digits),
            _ => (false, token),
        };
        if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(ParseError::InvalidValue);
        }
        let digits = digits.trim_start_matches('0');
        let canonical = if digits.is_empty() {
            "0".into()
        } else if negative {
            format!("-{digits}").into()
        } else {
            digits.into()
        };
        Ok(Self(canonical))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::str::FromStr for Integer {
    type Err = ParseError;
    fn from_str(token: &str) -> Result<Self, Self::Err> { Self::parse(token) }
}

impl Ord for Integer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let left = self.as_str();
        let right = other.as_str();
        match (left.starts_with('-'), right.starts_with('-')) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            (true, true) => right.len().cmp(&left.len()).then_with(|| right.cmp(left)),
            (false, false) => left.len().cmp(&right.len()).then_with(|| left.cmp(right)),
        }
    }
}

impl PartialOrd for Integer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(other)) }
}

"#;

pub(super) const PARSE_ERROR: &str = r#"#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParseError {
    InvalidCharacter,
    InvalidFraming,
    WrongDiscriminator,
    MissingValue,
    InvalidValue,
    UnexpectedTrailingFields,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::InvalidCharacter => "invalid character in frame",
            Self::InvalidFraming => "expected one complete message frame",
            Self::WrongDiscriminator => "message discriminator does not match",
            Self::MissingValue => "required value is missing",
            Self::InvalidValue => "invalid payload value",
            Self::UnexpectedTrailingFields => "unexpected trailing fields",
        })
    }
}

impl std::error::Error for ParseError {}

"#;

const INTEGER_MESSAGE: &str = r#"#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Message {
    value: Option<Integer>,
}

impl Message {
    /// Build a complete outgoing message from a validated integer.
    pub fn new(value: Integer) -> Self {
        Self { value: Some(value) }
    }

    pub fn value(&self) -> Option<&Integer> {
        self.value.as_ref()
    }

    /// Parse exactly one framed message. Errors describe local decoding failures.
    pub fn parse(input: &[u8]) -> Result<Self, ParseError> {
"#;

const FRAME_INPUT: &str = r#"        let mut tokens = text_tokens(input, SELECTOR, TextFraming {
            endings: ENDINGS, separators: SEPARATORS, comment: COMMENT, sentinel: SENTINEL,
            empty_comment_allowed: EMPTY_COMMENT_ALLOWED,
        })?;
"#;

pub(super) const TEXT_FRAMING: &str = r#"
pub(crate) struct TextFraming {
    pub(crate) endings: &'static [&'static str],
    pub(crate) separators: &'static [u8],
    pub(crate) comment: Option<&'static str>,
    pub(crate) sentinel: u8,
    pub(crate) empty_comment_allowed: bool,
}

pub(crate) fn text_tokens<'a>(
    input: &'a [u8], selector: &str, framing: TextFraming,
) -> Result<impl Iterator<Item = &'a str>, ParseError> {
    if !input.is_ascii() {
        return Err(ParseError::InvalidCharacter);
    }
    let input = std::str::from_utf8(input).map_err(|_| ParseError::InvalidCharacter)?;
    let body = framing.endings.iter().find_map(|ending| input.strip_suffix(ending))
        .ok_or(ParseError::InvalidFraming)?;
    if body.as_bytes().contains(&framing.sentinel) {
        return Err(ParseError::InvalidFraming);
    }
    let (fields, comment) = framing.comment.and_then(|marker| body.split_once(marker))
        .map_or((body, None), |(fields, comment)| (fields, Some(comment)));
    let printable = |byte: u8| byte == b' ' || byte.is_ascii_graphic();
    if fields.bytes().any(|byte| !printable(byte) && !framing.separators.contains(&byte))
        || comment.is_some_and(|comment| {
            !comment.bytes().all(printable) || comment.is_empty() && !framing.empty_comment_allowed
        })
    {
        return Err(ParseError::InvalidCharacter);
    }
    let separator = move |c: char| c.is_ascii() && framing.separators.contains(&(c as u8));
    let mut tokens = fields.split(separator);
    if tokens.next() != Some(selector) {
        return Err(ParseError::WrongDiscriminator);
    }
    Ok(tokens.filter(|token| !token.is_empty()))
}
"#;

const INTEGER_TAIL: &str = r#"        let Some(token) = tokens.next() else {
            return if ALLOW_SHORT {
                Ok(Self { value: None })
            } else {
                Err(ParseError::MissingValue)
            };
        };
        let value = Integer::parse_wire(token, SIGNED)?;
        if !IGNORE_TAIL && tokens.next().is_some() {
            return Err(ParseError::UnexpectedTrailingFields);
        }
        Ok(Self::new(value))
    }

    /// Serialize an outgoing message. An incomplete received message has no outgoing form.
    pub fn canonical_wire(&self) -> Option<String> {
        let value = self.value()?;
        if !SIGNED && value.as_str().starts_with('-') { return None; }
        Some(format!("{SELECTOR}{SEPARATOR}{}{ENDING}", value.as_str()))
    }
}
"#;

const PERIODIC_REPORT: &str = r#"
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PeriodicReport<'a> {
    Disable,
    MaximumInterval(&'a Integer),
    ExactInterval(&'a Integer),
    Unspecified,
}

impl Message {
    /// Return the requested effect. Scheduling and report transmission belong to the caller.
    pub fn periodic_report(&self) -> PeriodicReport<'_> {
        match self.value() {
            Some(value) if value.as_str() == "0" && ZERO_DISABLES => PeriodicReport::Disable,
            Some(value) if value.as_str() != "0" && !value.as_str().starts_with('-') => {
                if INTERVAL_IS_EXACT {
                    PeriodicReport::ExactInterval(value)
                } else {
                    PeriodicReport::MaximumInterval(value)
                }
            }
            _ => PeriodicReport::Unspecified,
        }
    }

    pub fn disables_periodic_sending(&self) -> bool {
        self.periodic_report() == PeriodicReport::Disable
    }
}
"#;

pub(super) const DECIMAL_CODE: &str = r#"
/// A decimal spelling normalized without floating-point rounding.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Decimal(Box<str>);

impl Decimal {
    pub fn parse(token: &str) -> Result<Self, ParseError> {
        Self::parse_wire(token, true, '.')
    }

    pub(crate) fn parse_wire(token: &str, signed: bool, fraction_mark: char) -> Result<Self, ParseError> {
        let (negative, digits) = match token.strip_prefix('-') {
            Some(digits) if signed => (true, digits),
            _ => (false, token),
        };
        let (whole, fraction) = digits.split_once(fraction_mark)
            .map_or((digits, None), |(whole, fraction)| (whole, Some(fraction)));
        let is_digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
        if !is_digits(whole) || fraction.is_some_and(|part| !is_digits(part)) {
            return Err(ParseError::InvalidValue);
        }
        let whole = whole.trim_start_matches('0');
        let whole = if whole.is_empty() { "0" } else { whole };
        let fraction = fraction.unwrap_or_default().trim_end_matches('0');
        let sign = if negative && (whole != "0" || !fraction.is_empty()) { "-" } else { "" };
        let canonical = if fraction.is_empty() {
            format!("{sign}{whole}")
        } else {
            format!("{sign}{whole}.{fraction}")
        };
        Ok(Self(canonical.into_boxed_str()))
    }

    #[allow(dead_code)]
    pub(crate) fn wire(&self, fraction: char) -> std::borrow::Cow<'_, str> {
        if fraction == '.' || !self.0.contains('.') {
            std::borrow::Cow::Borrowed(self.as_str())
        } else {
            std::borrow::Cow::Owned(self.0.replace('.', &fraction.to_string()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::str::FromStr for Decimal {
    type Err = ParseError;
    fn from_str(token: &str) -> Result<Self, Self::Err> { Self::parse(token) }
}

"#;

const PARSE_FRAME: &str = "    pub fn parse(input: &[u8]) -> Result<Self, ParseError> {\n";

#[cfg(test)]
#[path = "../../../../tests/workflows/message_wire_rust_test.rs"]
mod tests;
