// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Lower mixed positional, literal-key and indexed-key payload contracts.

use super::*;
use crate::workflows::message_semantics::{
    IndexDomain, Otherwise, Predicate, VariantResolution, VariantSelector,
};
use std::cell::OnceCell;
use std::fmt::Write as _;

pub(in super::super) struct Layout<'a> {
    pub(super) fields: Vec<FieldSpec<'a>>,
    positional: usize,
}

pub(in super::super) struct Alternatives<'a> {
    branches: Vec<Branch<'a>>,
}

struct Branch<'a> {
    label: &'a str,
    selector: String,
    layout: Layout<'a>,
}

impl<'a> Alternatives<'a> {
    pub(super) fn for_subject(ir: &'a SemanticIr, subject: &str) -> Option<Self> {
        let (_, variants, VariantResolution::Disjoint) = ir.payload_alternatives(subject)? else {
            return None;
        };
        let branches = variants
            .iter()
            .map(|variant| {
                let layout = Layout::from_contract(ir, variant.contract.as_deref()?)?;
                let selector = match &variant.selector {
                    VariantSelector::PositionalCount { minimum, maximum } => {
                        format!("Dispatch::Count({minimum}, {maximum})")
                    }
                    VariantSelector::Value { parameter, equals } => {
                        let binding = layout
                            .fields
                            .iter()
                            .find(|field| field.id == parameter)?
                            .binding;
                        let target = match binding {
                            Binding::Position { index } => format!("Target::Position({index})"),
                            Binding::Key { name, .. } => format!("Target::Named({name:?})"),
                            _ => return None,
                        };
                        let (value, integer) = match equals {
                            Literal::Text(value) => (value.clone(), false),
                            Literal::Integer(value) => (value.to_string(), true),
                            Literal::Boolean(_) => return None,
                        };
                        format!("Dispatch::Value({target}, {value:?}, {integer})")
                    }
                    _ => return None,
                };
                Some(Branch {
                    label: &variant.id,
                    selector,
                    layout,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self { branches })
    }

    pub(super) fn has_decimal(&self) -> bool {
        self.branches
            .iter()
            .any(|branch| branch.layout.has_decimal())
    }

    pub(super) fn covers_named_slots(&self, names: &BTreeSet<&str>) -> bool {
        names.iter().all(|name| {
            self.branches.iter().any(|branch| {
                branch
                    .layout
                    .fields
                    .iter()
                    .any(|field| binding_matches_name(field.binding, name))
            })
        })
    }

    pub(super) fn covers_indexed_slot(
        &self,
        prefix: &str,
        observed: &std::ops::RangeInclusive<u64>,
    ) -> bool {
        self.branches
            .iter()
            .any(|branch| branch.layout.covers_indexed_slot(prefix, observed))
    }

    pub(super) fn accepts_frame(&self, frame: &TextFrame<'_>, fraction: Option<u8>) -> bool {
        frame.tail == Some(TrailingFields::Reject)
            && frame.short == Some(ShortMessage::Reject)
            && self
                .branches
                .iter()
                .all(|branch| branch.layout.accepts_frame(frame, fraction))
    }

    pub(super) fn write(&self, output: &mut String, fraction: Option<u8>) -> Result<(), String> {
        let result = |error: std::fmt::Error| error.to_string();
        write_shared(output, fraction)?;
        output.push_str(DISPATCH);
        for (index, branch) in self.branches.iter().enumerate() {
            branch
                .layout
                .write_slots(output, &format!("SLOTS_{index}"))?;
            writeln!(
                output,
                "#[derive(Clone, Debug, Eq, PartialEq)]\npub struct Payload{index}(Payload);"
            )
            .map_err(result)?;
            writeln!(
                output,
                "impl Payload{index} {{ pub fn fields(&self) -> &Payload {{ &self.0 }} }}"
            )
            .map_err(result)?;
        }
        output.push_str("#[derive(Clone, Debug, Eq, PartialEq)]\npub enum Message {\n");
        for index in 0..self.branches.len() {
            writeln!(output, "    Variant{index}(Payload{index}),").map_err(result)?;
        }
        output.push_str(
            "}\nimpl Message {\n    pub fn parse(input: &[u8]) -> Result<Self, ParseError> {\n",
        );
        output.push_str(frame_tokens()?);
        output.push_str("        let fields: Vec<_> = tokens.filter(|token| !token.is_empty()).collect();\n        let mut selected = None;\n");
        for (index, branch) in self.branches.iter().enumerate() {
            writeln!(output, "        if ({}).matches(&fields)? && selected.replace({index}).is_some() {{ return Err(ParseError::InvalidValue); }}", branch.selector).map_err(result)?;
        }
        output.push_str("        match selected {\n");
        for (index, branch) in self.branches.iter().enumerate() {
            writeln!(output, "            Some({index}) => Payload::read(fields, SLOTS_{index}, {}, ALLOW_SHORT, IGNORE_TAIL).map(|value| Self::Variant{index}(Payload{index}(value))),", branch.layout.positional).map_err(result)?;
        }
        output.push_str("            _ => Err(ParseError::InvalidValue),\n        }\n    }\n");
        output.push_str("    pub fn variant_id(&self) -> &'static str { match self {\n");
        for (index, branch) in self.branches.iter().enumerate() {
            writeln!(
                output,
                "        Self::Variant{index}(_) => {:?},",
                branch.label
            )
            .map_err(result)?;
        }
        output.push_str(
            "    }}\n    pub fn canonical_wire(&self) -> Option<String> { match self {\n",
        );
        for index in 0..self.branches.len() {
            writeln!(
                output,
                "        Self::Variant{index}(payload) => payload.0.canonical_wire(SLOTS_{index}),"
            )
            .map_err(result)?;
        }
        output.push_str("    }}\n}\n");
        Ok(())
    }
}

pub(super) struct FieldSpec<'a> {
    pub(super) id: &'a str,
    pub(super) binding: &'a Binding,
    pub(super) domain: Domain<'a>,
    pub(super) presence: &'a Presence,
    default: Option<String>,
}

pub(super) enum Domain<'a> {
    Integer,
    Decimal,
    Text,
    TextEnum(&'a BTreeSet<String>),
    IntegerEnum(&'a BTreeSet<i64>),
}

impl<'a> Layout<'a> {
    pub(super) fn from_contract(ir: &'a SemanticIr, contract: &str) -> Option<Self> {
        let Fact::PayloadContract {
            parameters,
            cardinality,
            message,
        } = fact(ir, contract)?
        else {
            return None;
        };
        let scoped = parameters
            .iter()
            .chain(std::iter::once(cardinality))
            .filter_map(|id| {
                ir.message_semantics
                    .get(id)
                    .map(|record| (id.clone(), record.clone()))
            })
            .collect();
        let (count, members, _) = message_formalization::payload_parts(&scoped)?;
        if &count != cardinality || &members != parameters {
            return None;
        }
        let mut fields = Vec::new();
        let catalogue = OnceCell::new();
        for id in parameters {
            let Fact::Parameter {
                binding,
                value,
                presence,
                default,
                ..
            } = fact(ir, id)?
            else {
                return None;
            };
            let domain = match value {
                ValueType::LogicalInteger {}
                | ValueType::Integer {
                    radix: 10,
                    allow_plus: false,
                } => Domain::Integer,
                ValueType::LogicalDecimal {}
                | ValueType::Decimal {
                    allow_exponent: false,
                    allow_plus: false,
                } => Domain::Decimal,
                ValueType::LogicalText {} => Domain::Text,
                ValueType::CanonicalEnumeration { values }
                | ValueType::Enumeration {
                    values,
                    case_sensitive: true,
                } => Domain::TextEnum(values),
                ValueType::IntegerEnumeration { values } => Domain::IntegerEnum(values),
                _ => return None,
            };
            match binding {
                Binding::Position { .. } => {}
                Binding::Key { separator, .. } | Binding::IndexedKey { separator, .. }
                    if separator == "=" =>
                {
                    let evidence = &ir.message_semantics.get(id)?.evidence;
                    let literal_witness = ir.graph.nodes.iter().any(|node| {
                        evidence.contains(&node.id) && matches!(&node.data, NodeData::Evidence { quote, .. }
                            if message_formalization::explicit_keys(quote).iter().any(|key| binding_matches_name(binding, key))
                                || quote.match_indices('=').any(|(at, _)| message_formalization::assigned_key(quote, at)
                                .is_some_and(|key| binding_matches_name(binding, key))))
                    });
                    let owned_key_witness = || {
                        let Binding::Key { name, .. } = binding else {
                            return false;
                        };
                        message
                            .strip_prefix("message_semantic:")
                            .and_then(|entity| ir.message_index.as_ref()?.get(entity))
                            .is_some_and(|entry| {
                                catalogue
                                    .get_or_init(|| {
                                        message_catalogue::Catalogue::from_graph(&ir.graph)
                                    })
                                    .supports_named_binding(entry, name, evidence)
                            })
                    };
                    if !literal_witness && !owned_key_witness() {
                        return None;
                    }
                }
                _ => return None,
            }
            if matches!(presence, Presence::Conditional { .. })
                && !matches!(binding, Binding::Key { .. })
            {
                return None;
            }
            fields.push(FieldSpec {
                id,
                binding,
                domain,
                presence,
                default: match default {
                    None => None,
                    Some(Literal::Integer(value)) => Some(value.to_string()),
                    Some(Literal::Text(value)) => Some(value.clone()),
                    _ => return None,
                },
            });
        }
        fields.sort_by_key(|field| match field.binding {
            Binding::Position { index } => (0, *index, ""),
            Binding::Key { name, .. } => (1, 0, name.as_str()),
            Binding::IndexedKey { prefix, .. } => (2, 0, prefix.as_str()),
            Binding::Payload {} => unreachable!("excluded whole-field binding"),
        });
        let positional = fields
            .iter()
            .take_while(|field| matches!(field.binding, Binding::Position { .. }))
            .count();
        let layout = Self { fields, positional };
        layout
            .fields
            .iter()
            .all(|field| layout.presence(field).is_some())
            .then_some(layout)
    }

    pub(super) fn has_decimal(&self) -> bool {
        self.fields
            .iter()
            .any(|field| matches!(field.domain, Domain::Decimal))
    }

    pub(super) fn has_named(&self) -> bool {
        self.fields.len() != self.positional
    }

    pub(super) fn has_indexed(&self) -> bool {
        self.fields
            .iter()
            .any(|field| matches!(field.binding, Binding::IndexedKey { .. }))
    }

    pub(super) fn covers_named_slots(&self, names: &BTreeSet<&str>) -> bool {
        names.iter().all(|name| {
            self.fields
                .iter()
                .any(|field| binding_matches_name(field.binding, name))
        })
    }

    pub(super) fn covers_indexed_slot(
        &self,
        prefix: &str,
        observed: &std::ops::RangeInclusive<u64>,
    ) -> bool {
        self.fields.iter().any(|field| {
            matches!(field.binding,
            Binding::IndexedKey { prefix: key, domain, .. }
                if key == prefix && domain.minimum <= *observed.start()
                    && domain.maximum.is_none_or(|maximum| maximum >= *observed.end()))
        })
    }

    pub(super) fn accepts_frame(&self, frame: &TextFrame<'_>, fraction: Option<u8>) -> bool {
        let spelling = |text| {
            super::spelling(text, frame.field_separators, frame.comment_prefix)
                && !text.contains('=')
        };
        frame.comment_prefix != Some("=")
            && fraction != Some(b'=')
            && self.fields.iter().all(|field| {
                let key_valid = match field.binding {
                    Binding::Position { .. } => true,
                    Binding::Key { name, .. } => spelling(name),
                    Binding::IndexedKey { prefix, .. } => spelling(prefix),
                    Binding::Payload {} => false,
                };
                key_valid
                    && match field.domain {
                        Domain::TextEnum(values) => values.iter().all(|value| spelling(value)),
                        Domain::IntegerEnum(values) => {
                            frame.integer == IntegerSyntax::SignedDecimal
                                || values.iter().all(|value| *value >= 0)
                        }
                        Domain::Text => field.default.as_deref().is_none_or(spelling),
                        _ => {
                            frame.integer == IntegerSyntax::SignedDecimal
                                || field
                                    .default
                                    .as_ref()
                                    .is_none_or(|value| !value.starts_with('-'))
                        }
                    }
            })
    }

    fn presence(&self, field: &FieldSpec<'_>) -> Option<String> {
        Some(match field.presence {
            Presence::Required {} => "Presence::Required".to_owned(),
            Presence::Optional {} => "Presence::Optional".to_owned(),
            Presence::Conditional {
                when: Predicate::ParameterEquals { parameter, value },
                otherwise,
            } => {
                let selector = self.fields.iter().position(|field| field.id == parameter)?;
                if selector
                    == self
                        .fields
                        .iter()
                        .position(|candidate| candidate.id == field.id)?
                    || matches!(self.fields[selector].binding, Binding::IndexedKey { .. })
                {
                    return None;
                }
                let raw = match value {
                    Literal::Text(value) => value.clone(),
                    Literal::Integer(value) => value.to_string(),
                    Literal::Boolean(_) => return None,
                };
                format!(
                    "Presence::Conditional {{ selector: {selector}, value: {raw:?}, forbidden: {} }}",
                    matches!(otherwise, Otherwise::Forbidden),
                )
            }
            Presence::Conditional { .. } => return None,
        })
    }

    fn write_slots(&self, output: &mut String, name: &str) -> Result<(), String> {
        writeln!(output, "const {name}: &[Slot] = &[").map_err(|error| error.to_string())?;
        for field in &self.fields {
            let wire = match field.binding {
                Binding::Position { .. } => "Wire::Position".to_owned(),
                Binding::Key { name, .. } => format!("Wire::Key({name:?})"),
                Binding::IndexedKey {
                    prefix,
                    domain: IndexDomain { minimum, maximum },
                    ..
                } => format!(
                    "Wire::Indexed {{ prefix: {prefix:?}, minimum: {minimum}, maximum: {maximum:?} }}"
                ),
                Binding::Payload {} => return Err("Unsupported whole-field binding".into()),
            };
            let domain = match field.domain {
                Domain::Integer => "Domain::Integer".to_owned(),
                Domain::Decimal => "Domain::Decimal".to_owned(),
                Domain::Text => "Domain::Text".to_owned(),
                Domain::TextEnum(values) => {
                    format!("Domain::TextEnum(&{:?})", values.iter().collect::<Vec<_>>())
                }
                Domain::IntegerEnum(values) => format!(
                    "Domain::IntegerEnum(&{:?})",
                    values.iter().map(i64::to_string).collect::<Vec<_>>()
                ),
            };
            let presence = self
                .presence(field)
                .ok_or("Unsupported conditional presence")?;
            writeln!(output, "    Slot {{ wire: {wire}, domain: {domain}, presence: {presence}, default: {:?} }},", field.default)
                .map_err(|error| error.to_string())?;
        }
        output.push_str("];\n");
        Ok(())
    }

    pub(super) fn write(
        &self,
        output: &mut String,
        fraction: Option<u8>,
        receive: bool,
    ) -> Result<(), String> {
        self.write_slots(output, "SLOTS")?;
        write_shared(output, fraction)?;
        output.push_str(
            r#"
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Message(Payload);

impl Message {
    pub fn from_fields<'a>(fields: impl IntoIterator<Item = &'a str>) -> Result<Self, ParseError> {
"#,
        );
        writeln!(
            output,
            "        Payload::read(fields, SLOTS, {}, false, false).map(Self)",
            self.positional
        )
        .map_err(|error| error.to_string())?;
        output.push_str(
            r#"    }

    pub fn payload(&self) -> &Payload { &self.0 }

"#,
        );
        if receive {
            output.push_str(super::PARSE_FRAME);
            output.push_str(frame_tokens()?);
            writeln!(output, "        let fields = tokens.filter(|token| !token.is_empty());\n        Payload::read(fields, SLOTS, {}, ALLOW_SHORT, IGNORE_TAIL).map(Self)", self.positional)
                .map_err(|error| error.to_string())?;
            output.push_str("    }\n\n");
        }
        output.push_str(
            r#"    pub fn canonical_wire(&self) -> Option<String> {
        self.0.canonical_wire(SLOTS)
    }
}
"#,
        );
        Ok(())
    }
}

fn frame_tokens() -> Result<&'static str, String> {
    FRAME_INPUT
        .strip_suffix("        let mut tokens = tokens.filter(|token| !token.is_empty());\n")
        .ok_or_else(|| "Missing shared frame tokenization".into())
}

pub(in super::super) fn binding_matches_name(binding: &Binding, name: &str) -> bool {
    match binding {
        Binding::Key { name: exact, .. } => exact == name,
        Binding::IndexedKey { prefix, domain, .. } => name
            .strip_prefix(prefix)
            .is_some_and(|suffix| domain.contains(suffix)),
        _ => false,
    }
}

fn write_shared(output: &mut String, fraction: Option<u8>) -> Result<(), String> {
    writeln!(
        output,
        "const FRACTION: char = {:?};",
        char::from(fraction.unwrap_or(b'.'))
    )
    .map_err(|error| error.to_string())?;
    output.push_str(INTEGER_CODE);
    output.push_str(DECIMAL_CODE);
    output.push_str(&PARSE_ERROR.replace("invalid decimal integer", "invalid payload value"));
    output.push_str(STRUCTURED_PAYLOAD);
    Ok(())
}

const STRUCTURED_PAYLOAD: &str = r#"
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Value {
    Integer(Integer),
    Decimal(Decimal),
    Text(Box<str>),
    Enumeration(&'static str),
}

impl Value {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Integer(value) => value.as_str(),
            Self::Decimal(value) => value.as_str(),
            Self::Text(value) => value,
            Self::Enumeration(value) => value,
        }
    }
}

#[allow(dead_code)]
enum Wire {
    Position,
    Key(&'static str),
    Indexed { prefix: &'static str, minimum: u64, maximum: Option<u64> },
}

impl Wire {
    fn match_key(&self, key: &str) -> Option<Result<String, ParseError>> {
        match self {
            Self::Key(name) if key == *name => Some(Ok(key.into())),
            Self::Indexed { prefix, minimum, maximum } => {
                let index = key.strip_prefix(prefix)?;
                if index.is_empty() || !index.as_bytes()[0].is_ascii_digit() {
                    return None;
                }
                if !index.bytes().all(|byte| byte.is_ascii_digit()) {
                    return Some(Err(ParseError::InvalidValue));
                }
                let index = index.trim_start_matches('0');
                let index = if index.is_empty() { "0" } else { index };
                let valid = match index.parse::<u64>() {
                    Ok(value) => value >= *minimum && maximum.is_none_or(|bound| value <= bound),
                    Err(_) => maximum.is_none(),
                };
                Some(valid.then(|| format!("{prefix}{index}")).ok_or(ParseError::InvalidValue))
            }
            _ => None,
        }
    }
}

#[allow(dead_code)]
enum Domain {
    Integer,
    Decimal,
    Text,
    TextEnum(&'static [&'static str]),
    IntegerEnum(&'static [&'static str]),
}

impl Domain {
    fn parse(&self, value: &str) -> Result<Value, ParseError> {
        match self {
            Self::Integer => Integer::parse(value).map(Value::Integer),
            Self::Decimal => Decimal::parse(value).map(Value::Decimal),
            Self::Text if !value.is_empty() && value.bytes().all(|byte| {
                byte.is_ascii_graphic() && byte != b'=' && !SEPARATORS.contains(&byte)
            }) && COMMENT.is_none_or(|marker| !value.contains(marker)) => Ok(Value::Text(value.into())),
            Self::TextEnum(values) => values.iter().copied().find(|literal| *literal == value)
                .map(Value::Enumeration).ok_or(ParseError::InvalidValue),
            Self::IntegerEnum(values) => {
                let value = Integer::parse(value)?;
                if values.contains(&value.as_str()) { Ok(Value::Integer(value)) }
                else { Err(ParseError::InvalidValue) }
            }
            _ => Err(ParseError::InvalidValue),
        }
    }
}

#[allow(dead_code)]
enum Presence {
    Required,
    Optional,
    Conditional { selector: usize, value: &'static str, forbidden: bool },
}

struct Slot {
    wire: Wire,
    domain: Domain,
    presence: Presence,
    default: Option<&'static str>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Payload {
    positional: Vec<Value>,
    named: std::collections::BTreeMap<String, Value>,
}

impl Payload {
    pub fn positional(&self) -> &[Value] { &self.positional }

    pub fn named(&self) -> &std::collections::BTreeMap<String, Value> { &self.named }

    fn read<'a>(
        fields: impl IntoIterator<Item = &'a str>,
        slots: &[Slot],
        positional: usize,
        allow_short: bool,
        ignore_tail: bool,
    ) -> Result<Self, ParseError> {
        let mut result = Self { positional: Vec::new(), named: std::collections::BTreeMap::new() };
        let mut named = false;
        for token in fields {
            if let Some((key, raw)) = token.split_once('=') {
                named = true;
                let found = slots[positional..].iter().find_map(|slot| {
                    slot.wire.match_key(key).map(|name| (slot, name))
                });
                if let Some((slot, name)) = found {
                    if result.named.insert(name?, slot.domain.parse(raw)?).is_some() {
                        return Err(ParseError::UnexpectedTrailingFields);
                    }
                } else if key.is_empty() || raw.is_empty() || raw.contains('=') {
                    return Err(ParseError::InvalidValue);
                } else if !ignore_tail {
                    return Err(ParseError::UnexpectedTrailingFields);
                }
            } else if slots[positional..].iter().any(|slot| slot.wire.match_key(token).is_some()) {
                return Err(ParseError::InvalidValue);
            } else if !named && result.positional.len() < positional {
                result.positional.push(slots[result.positional.len()].domain.parse(token)?);
            } else if named || !ignore_tail {
                return Err(ParseError::UnexpectedTrailingFields);
            }
        }
        result.validate(slots, allow_short)?;
        Ok(result)
    }

    fn supplied(&self, index: usize, slot: &Slot) -> Option<&Value> {
        match slot.wire {
            Wire::Position => self.positional.get(index),
            Wire::Key(name) => self.named.get(name),
            Wire::Indexed { .. } => None,
        }
    }

    fn effective(&self, index: usize, slots: &[Slot]) -> Option<Value> {
        let slot = slots.get(index)?;
        self.supplied(index, slot).cloned().or_else(|| slot.domain.parse(slot.default?).ok())
    }

    fn validate(&self, slots: &[Slot], allow_short: bool) -> Result<(), ParseError> {
        for (index, slot) in slots.iter().enumerate() {
            let present = self.supplied(index, slot).is_some();
            match slot.presence {
                Presence::Required if !present && !allow_short => return Err(ParseError::MissingValue),
                Presence::Conditional { selector, value, forbidden } => {
                    let matched = self.effective(selector, slots).is_some_and(|actual| actual.as_str() == value);
                    if matched && !present { return Err(ParseError::MissingValue); }
                    if !matched && forbidden && present { return Err(ParseError::InvalidValue); }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn canonical_wire(&self, slots: &[Slot]) -> Option<String> {
        self.validate(slots, false).ok()?;
        let mut frame = SELECTOR.to_string();
        for value in &self.positional {
            frame.push_str(SEPARATOR);
            frame.push_str(value.as_str());
        }
        for (name, value) in &self.named {
            frame.push_str(SEPARATOR);
            frame.push_str(name);
            frame.push('=');
            frame.push_str(value.as_str());
        }
        frame.push_str(ENDING);
        Some(frame)
    }
}
"#;

const DISPATCH: &str = r#"
#[allow(dead_code)]
enum Target { Position(usize), Named(&'static str) }
#[allow(dead_code)]
enum Dispatch { Count(usize, usize), Value(Target, &'static str, bool) }

impl Dispatch {
    fn matches(&self, fields: &[&str]) -> Result<bool, ParseError> {
        let mut positional = fields.iter().take_while(|field| !field.contains('='));
        let (actual, expected, integer) = match self {
            Self::Count(minimum, maximum) => return Ok((*minimum..=*maximum).contains(&positional.count())),
            Self::Value(Target::Position(index), expected, integer) =>
                (positional.nth(*index).copied(), expected, *integer),
            Self::Value(Target::Named(key), expected, integer) => {
                let mut values = fields.iter().filter_map(|field| match field.split_once('=') {
                    Some((name, value)) if name == *key => Some(value),
                    _ => None,
                });
                let first = values.next();
                if values.next().is_some() { return Err(ParseError::UnexpectedTrailingFields); }
                (first, expected, *integer)
            }
        };
        let Some(actual) = actual else { return Ok(false) };
        if integer { Ok(Integer::parse(actual)?.as_str() == *expected) }
        else { Ok(actual == *expected) }
    }
}
"#;
