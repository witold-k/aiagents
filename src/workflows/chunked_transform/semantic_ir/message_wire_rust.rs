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
pub(super) use structured::binding_matches_name as named_binding_covers;

#[path = "message_codec_verification.rs"]
mod verification;
pub(super) use verification::{
    CodecVerification, FrameExample, codec_cases, frame_examples, reference_envelope,
    type_rejections,
};
#[cfg(test)]
pub(super) use verification::{
    execute_assertions, verify_codec, verify_codec_with_examples, verify_packet,
};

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
        comment: if syntax == message_wire::SYNTAX_RECORD {
            super::message_comment_grammar::effective(&ir.message_semantics, *comment)
        } else {
            *comment
        },
    })
}

impl TextFrame<'_> {
    fn configuration(
        &self,
        record: &str,
        receive: bool,
    ) -> Result<message_rust_module::ComponentUse, String> {
        use message_rust_module::{Component, ComponentUse, Fragment};
        let mut endings: Vec<_> = self.delimiters.iter().map(String::as_str).collect();
        endings.sort_unstable_by_key(|token| (token.len(), *token));
        let ending = *endings.first().ok_or("Missing frame ending")?;
        let separator = self
            .field_separators
            .iter()
            .find(|s| s.as_str() == " ")
            .or_else(|| self.field_separators.first())
            .ok_or("Missing field separator")?;
        let separators: Vec<_> = self
            .field_separators
            .iter()
            .map(|s| s.as_bytes()[0])
            .collect();
        endings.reverse();
        let prefix = self.comment_prefix;
        let signed = self.integer == IntegerSyntax::SignedDecimal;
        let common = format!(
            "pub(crate) const ENDING: &str = {ending:?};\n#[allow(dead_code)]\npub(crate) const SEPARATOR: &str = {separator:?};\n#[allow(dead_code)]\npub(crate) const SEPARATORS: &[u8] = &{separators:?};\n#[allow(dead_code)]\npub(crate) const COMMENT: Option<&str> = {prefix:?};\n#[allow(dead_code)]\npub(crate) const SIGNED: bool = {signed};\n"
        );
        let decode = format!(
            "pub(crate) const ENDINGS: &[&str] = &{endings:?};\npub(crate) const SENTINEL: u8 = {};\n#[allow(dead_code)]\npub(crate) const IGNORE_TAIL: bool = {};\n#[allow(dead_code)]\npub(crate) const ALLOW_SHORT: bool = {};\npub(crate) const EMPTY_COMMENT_ALLOWED: bool = {};\n",
            ending.as_bytes()[ending.len() - 1],
            self.tail == Some(TrailingFields::Ignore),
            self.short == Some(ShortMessage::ContinueWithoutValue),
            self.comment == Some(CommentBody::PrintableAscii)
        );
        Ok(ComponentUse {
            definition: Component {
                module: "text_syntax",
                record: record.into(),
                common: Fragment {
                    source: common,
                    ..Default::default()
                },
                decode: Fragment {
                    source: decode,
                    ..Default::default()
                },
            },
            alias: None,
            receive,
            used_outside_type: false,
        })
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
) -> Result<RustModule, String> {
    let wire = outbound_empty_frame(ir, entity).ok_or("Missing validated empty outgoing frame")?;
    Ok(RustModule {
        body: format!(
            "//! Outgoing encoder for one empty text frame. Receive behavior is unresolved.\n\n\
         pub const GENERATION_SCOPE: &str = \"text_empty_frame_encoder\";\n\
         pub const SOURCE_FINGERPRINT: &str = {:?};\n\
         pub const MESSAGE_ID: &str = {entity:?};\n\n\
         /// An outgoing frame with no payload fields.\n\
         #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]\npub struct Message;\n\
         impl Message {{\n    pub const fn encode(self) -> &'static [u8] {{ {wire:?}.as_bytes() }}\n}}\n\
         /// Encodes the empty outgoing message.\npub const fn encode() -> &'static [u8] {{ Message.encode() }}\n",
            ir.document.source_fingerprint,
        ),
        ..Default::default()
    })
}

#[cfg(test)]
pub(super) fn generate_text_frame(
    ir: &SemanticIr,
    entity: &str,
    allow_model_supported: bool,
) -> Result<String, String> {
    generate_text(ir, entity, allow_model_supported, true).map(|module| module.standalone())
}

#[cfg(test)]
pub(super) fn generate_text_encoder(
    ir: &SemanticIr,
    entity: &str,
    allow_model_supported: bool,
) -> Result<String, String> {
    generate_text(ir, entity, allow_model_supported, false).map(|module| module.standalone())
}

pub(super) fn generate_text(
    ir: &SemanticIr,
    entity: &str,
    allow_model_supported: bool,
    receive: bool,
) -> Result<RustModule, String> {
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
    if let TextPayload::Alternatives(layout) = payload {
        output.push_str(&format!("pub const SELECTOR: &str = {selector:?};\n"));
        layout.write(&mut output, separator)?;
        let mut runtime = layout.runtime();
        if receive {
            runtime.insert(RuntimePart::TextFraming);
        }
        return Ok(RustModule {
            parameter_types: layout.parameter_types(),
            components: vec![frame.configuration(syntax, receive)?],
            body: output,
            runtime,
            ..Default::default()
        });
    }
    let keyed_only = matches!(payload, TextPayload::Keyed(_));
    let layout = match payload {
        TextPayload::Structured(layout) => layout,
        _ => structured::Layout::from_contract(ir, &format!("{subject}:payload_contract"))
            .ok_or("Unsupported typed field layout")?,
    };
    Ok(RustModule {
        parameter_types: layout.parameter_types(
            "Message",
            receive && frame.short == Some(ShortMessage::ContinueWithoutValue),
        ),
        body: output,
        components: vec![frame.configuration(syntax, receive)?],
        directional_api: Some(
            layout.directional_api(entity, &frame, separator, receive, keyed_only)?,
        ),
        ..Default::default()
    })
}

pub(super) fn generate(ir: &SemanticIr, entity: &str) -> Result<RustModule, String> {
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
    let layout = structured::Layout::from_contract(ir, &format!("{subject}:payload_contract"))
        .ok_or("Unsupported typed interval field layout")?;
    let tolerates_short = frame.short == Some(ShortMessage::ContinueWithoutValue);
    let directional_api = layout.directional_api(entity, &frame, None, true, false)?;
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
        let field_name = &layout.member_names()[0];
        let mut methods = |message: &str, value: &str| {
            writeln!(output, "impl {message} {{\n    /// Interprets the supplied report interval according to the source contract.\n    pub fn periodic_report(&self) -> PeriodicReport<'_> {{ periodic_report({value}) }}\n    pub fn disables_periodic_sending(&self) -> bool {{ self.periodic_report() == PeriodicReport::Disable }}\n}}").unwrap();
        };
        methods("Message", &format!("Some(self.{field_name}())"));
        if tolerates_short {
            methods("ReceivedMessage", &format!("self.{field_name}()"));
        }
    }
    Ok(RustModule {
        parameter_types: layout.parameter_types("Message", tolerates_short),
        body: output,
        components: vec![frame.configuration(syntax, true)?],
        directional_api: Some(directional_api),
        ..Default::default()
    })
}

pub(super) const INTEGER_CODE: &str = r#"
/// An arbitrary-length integer in canonical decimal form.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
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

    pub fn is_negative(&self) -> bool {
        self.0.starts_with('-')
    }
}

impl std::fmt::Display for Integer {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(self.as_str())
    }
}

macro_rules! integer_conversions {
    ($($native:ty),+) => {$(
        impl From<$native> for Integer {
            fn from(value: $native) -> Self {
                Self(value.to_string().into_boxed_str())
            }
        }

        impl TryFrom<&Integer> for $native {
            type Error = std::num::ParseIntError;

            fn try_from(value: &Integer) -> Result<Self, Self::Error> {
                value.as_str().parse()
            }
        }
    )+};
}

integer_conversions!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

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

pub(super) const UNSIGNED_INTEGER_CODE: &str = r#"
/// An arbitrary-length nonnegative integer. Ordering compares numeric magnitudes.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct UnsignedInteger(Integer);

impl UnsignedInteger {
    pub fn as_integer(&self) -> &Integer { &self.0 }
    pub fn as_str(&self) -> &str { self.0.as_str() }

    /// Compare to a machine-sized bound without narrowing the value.
    pub fn is_below(&self, minimum: u64) -> bool {
        u64::try_from(&self.0).is_ok_and(|value| value < minimum)
    }
}

impl std::borrow::Borrow<Integer> for UnsignedInteger {
    fn borrow(&self) -> &Integer { &self.0 }
}

impl TryFrom<Integer> for UnsignedInteger {
    type Error = ParseError;
    fn try_from(value: Integer) -> Result<Self, Self::Error> {
        if value.is_negative() { Err(ParseError::InvalidValue) } else { Ok(Self(value)) }
    }
}

impl From<UnsignedInteger> for Integer {
    fn from(value: UnsignedInteger) -> Self { value.0 }
}

impl std::fmt::Display for UnsignedInteger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { self.0.fmt(f) }
}

impl std::str::FromStr for UnsignedInteger {
    type Err = ParseError;
    fn from_str(token: &str) -> Result<Self, Self::Err> { Integer::parse_wire(token, false).map(Self) }
}

macro_rules! unsigned_conversions {
    ($($native:ty),+) => {$(
        impl From<$native> for UnsignedInteger {
            fn from(value: $native) -> Self { Self(Integer::from(value)) }
        }
        impl TryFrom<&UnsignedInteger> for $native {
            type Error = std::num::ParseIntError;
            fn try_from(value: &UnsignedInteger) -> Result<Self, Self::Error> {
                Self::try_from(value.as_integer())
            }
        }
    )+};
}
unsigned_conversions!(u8, u16, u32, u64, u128, usize);
"#;

pub(super) const PARSE_ERROR: &str = r#"#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParseError {
    CapacityExceeded,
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
            Self::CapacityExceeded => "numeric value exceeds available storage",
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

const PERIODIC_REPORT: &str = r#"
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PeriodicReport<'a> {
    Disable,
    MaximumInterval(&'a Integer),
    ExactInterval(&'a Integer),
    Unspecified,
}

/// Interprets a logical interval. The caller implements scheduling.
fn periodic_report(value: Option<&Integer>) -> PeriodicReport<'_> {
    match value {
        Some(value) if value.as_str() == "0" && ZERO_DISABLES => PeriodicReport::Disable,
        Some(value) if value.as_str() != "0" && !value.as_str().starts_with('-') => {
            if INTERVAL_IS_EXACT { PeriodicReport::ExactInterval(value) }
            else { PeriodicReport::MaximumInterval(value) }
        }
        _ => PeriodicReport::Unspecified,
    }
}
"#;

pub(super) const DECIMAL_CODE: &str = r#"
/// A decimal spelling normalized without floating-point rounding.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Decimal(Box<str>);

impl Decimal {
    /// Construct the exact value coefficient × 10 to the power of minus scale.
    /// No floating-point conversion or rounding occurs.
    pub fn from_scaled(coefficient: impl Into<Integer>, scale: usize) -> Result<Self, ParseError> {
        let coefficient = coefficient.into();
        let token = coefficient.as_str();
        if scale == 0 || token == "0" {
            return Ok(Self(coefficient.0));
        }
        let negative = token.starts_with('-');
        let digits = token.trim_start_matches('-');
        let zeros = (digits.len() - digits.trim_end_matches('0').len()).min(scale);
        let digits = &digits[..digits.len() - zeros];
        let scale = scale - zeros;
        let mut canonical = String::new();
        let capacity = digits.len().max(scale).checked_add(3).ok_or(ParseError::CapacityExceeded)?;
        canonical.try_reserve_exact(capacity).map_err(|_| ParseError::CapacityExceeded)?;
        if negative { canonical.push('-'); }
        if scale == 0 {
            canonical.push_str(digits);
        } else if let Some(whole) = digits.len().checked_sub(scale).filter(|n| *n > 0) {
            canonical.push_str(&digits[..whole]);
            canonical.push('.');
            canonical.push_str(&digits[whole..]);
        } else {
            canonical.push_str("0.");
            canonical.extend(std::iter::repeat_n('0', scale - digits.len()));
            canonical.push_str(digits);
        }
        Ok(Self(canonical.into_boxed_str()))
    }

    /// Return the exact signed coefficient and its minimal base-ten scale.
    pub fn into_scaled_parts(self) -> (Integer, usize) {
        let Some(point) = self.0.find('.') else { return (Integer(self.0), 0); };
        let mut digits = self.0.into_string();
        let scale = digits.len() - point - 1;
        digits.remove(point);
        let sign = usize::from(digits.starts_with('-'));
        let leading_zeros = digits[sign..].bytes().take_while(|&digit| digit == b'0').count();
        // Noninteger canonical decimals always have a nonzero fractional digit.
        digits.drain(sign..sign + leading_zeros);
        (Integer(digits.into_boxed_str()), scale)
    }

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

    pub fn is_negative(&self) -> bool {
        self.0.starts_with('-')
    }
}

impl std::fmt::Display for Decimal {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(self.as_str())
    }
}

impl From<Integer> for Decimal {
    fn from(value: Integer) -> Self { Self(value.0) }
}

impl TryFrom<Decimal> for Integer {
    type Error = ParseError;
    fn try_from(value: Decimal) -> Result<Self, Self::Error> {
        if value.0.contains('.') { Err(ParseError::InvalidValue) } else { Ok(Self(value.0)) }
    }
}

macro_rules! decimal_conversions {
    ($($native:ty),+) => {$(
        impl From<$native> for Decimal {
            fn from(value: $native) -> Self {
                Self::from(Integer::from(value))
            }
        }
        impl TryFrom<&Decimal> for $native {
            type Error = std::num::ParseIntError;
            fn try_from(value: &Decimal) -> Result<Self, Self::Error> {
                value.as_str().parse()
            }
        }
    )+};
}

decimal_conversions!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);


impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let left = self.as_str();
        let right = other.as_str();
        let left_negative = left.starts_with('-');
        let right_negative = right.starts_with('-');
        if left_negative != right_negative {
            return right_negative.cmp(&left_negative);
        }
        let left = left.trim_start_matches('-');
        let right = right.trim_start_matches('-');
        let (left_whole, left_fraction) = left.split_once('.').unwrap_or((left, ""));
        let (right_whole, right_fraction) = right.split_once('.').unwrap_or((right, ""));
        // Canonical fractions have no trailing zeroes. A longer equal prefix
        // therefore has a nonzero digit beyond the shorter fraction.
        let magnitude = left_whole.len().cmp(&right_whole.len()).then_with(|| left_whole.cmp(right_whole)).then_with(|| left_fraction.cmp(right_fraction));
        if left_negative { magnitude.reverse() } else { magnitude }
    }
}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(other)) }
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
