// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Lower mixed positional, literal-key and indexed-key payload contracts.

use super::*;

#[path = "message_typed_text.rs"]
pub(in super::super) mod typed;
use crate::workflows::message_semantics::{
    IndexDomain, Otherwise, Predicate, VariantResolution, VariantSelector,
};
use std::cell::OnceCell;
use std::fmt::Write as _;
use typed::{type_name, unique_name};

pub(in super::super) struct Layout<'a> {
    pub(super) fields: Vec<FieldSpec<'a>>,
    positional: usize,
}

pub(in super::super) struct Alternatives<'a> {
    branches: Vec<Branch<'a>>,
}

struct Branch<'a> {
    label: &'a str,
    selector: BranchSelector<'a>,
    layout: Layout<'a>,
}

enum BranchSelector<'a> {
    Count { minimum: usize, maximum: usize },
    Position { index: usize, expected: &'a Literal },
    Named { key: &'a str, expected: &'a Literal },
}

impl std::fmt::Display for BranchSelector<'_> {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (target, expected) = match self {
            Self::Count { minimum, maximum } => {
                return write!(out, "Dispatch::Count({minimum}, {maximum})");
            }
            Self::Position { index, expected } => (format!("Target::Position({index})"), expected),
            Self::Named { key, expected } => (format!("Target::Named({key:?})"), expected),
        };
        match expected {
            Literal::Text(text) => write!(out, "Dispatch::Value({target}, {text:?}, false)"),
            Literal::Integer(integer) => write!(
                out,
                "Dispatch::Value({target}, {:?}, true)",
                integer.to_string()
            ),
            Literal::Boolean(_) => Err(std::fmt::Error),
        }
    }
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
                        BranchSelector::Count {
                            minimum: *minimum,
                            maximum: *maximum,
                        }
                    }
                    VariantSelector::Value { parameter, equals }
                        if !matches!(equals, Literal::Boolean(_)) =>
                    {
                        let binding = layout
                            .fields
                            .iter()
                            .find(|field| field.id == parameter)?
                            .binding;
                        match binding {
                            Binding::Position { index } => BranchSelector::Position {
                                index: *index,
                                expected: equals,
                            },
                            Binding::Key { name, .. } => BranchSelector::Named {
                                key: name,
                                expected: equals,
                            },
                            _ => return None,
                        }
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
        write_shared(output, fraction)?;
        output.push_str(DISPATCH);
        let mut names = BTreeSet::new();
        let branches = self
            .branches
            .iter()
            .enumerate()
            .map(|(index, branch)| {
                let label = unique_name(
                    type_name(branch.label.rsplit(':').next().unwrap_or(branch.label)),
                    &mut names,
                );
                let name = format!("{label}Payload");
                branch.layout.write_type(output, &name, false, false)?;
                Ok((index, branch, label, name))
            })
            .collect::<Result<Vec<_>, String>>()?;
        output.push_str("#[derive(Clone, Debug, Eq, PartialEq)]\npub enum Message {\n");
        for (_, _, label, name) in &branches {
            writeln!(output, "    {label}({name}),").unwrap();
        }
        output.push_str("}\nimpl Message {\n    pub fn from_fields<'a>(fields: impl IntoIterator<Item = &'a str>) -> Result<Self, ParseError> { Self::read(fields) }\n");
        output.push_str(super::PARSE_FRAME);
        output.push_str(&FRAME_INPUT.replace("let mut tokens", "let tokens"));
        output.push_str("        Self::read(tokens)\n    }\n");
        output.push_str("    fn read<'a>(fields: impl IntoIterator<Item = &'a str>) -> Result<Self, ParseError> {\n        let fields: Vec<_> = fields.into_iter().collect();\n        let mut selected = None;\n");
        for (index, branch, _, _) in &branches {
            writeln!(output, "        if ({}).matches(&fields)? && selected.replace({index}).is_some() {{ return Err(ParseError::InvalidValue); }}", branch.selector).unwrap();
        }
        output.push_str("        match selected {\n");
        for (index, _, label, name) in &branches {
            writeln!(
                output,
                "            Some({index}) => {name}::from_fields(fields).map(Self::{label}),"
            )
            .unwrap();
        }
        output.push_str("            _ => Err(ParseError::InvalidValue),\n        }\n    }\n");
        output.push_str("    pub fn variant_id(&self) -> &'static str { match self {\n");
        for (_, branch, label, _) in &branches {
            writeln!(output, "        Self::{label}(_) => {:?},", branch.label).unwrap();
        }
        output.push_str("    }}\n    pub fn canonical_wire(&self) -> Option<String> {\n        let wire = match self {\n");
        for (_, _, label, _) in &branches {
            writeln!(
                output,
                "            Self::{label}(payload) => payload.canonical_wire()?,"
            )
            .unwrap();
        }
        output.push_str("        };\n        match (self, Self::parse(wire.as_bytes()).ok()?) {\n");
        for (_, _, label, _) in &branches {
            writeln!(
                output,
                "            (Self::{label}(_), Self::{label}(_)) => Some(wire),"
            )
            .unwrap();
        }
        output.push_str("            _ => None,\n        }\n    }\n}\n");
        Ok(())
    }
}

pub(super) struct FieldSpec<'a> {
    pub(super) id: &'a str,
    pub(super) binding: &'a Binding,
    pub(super) domain: Domain<'a>,
    pub(super) presence: &'a Presence,
    default: Option<String>,
    unit: Option<&'a str>,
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
                unit,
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
                unit: unit.as_deref(),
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

    fn presence(&self, field: &FieldSpec<'_>) -> Option<()> {
        match field.presence {
            Presence::Required {} | Presence::Optional {} => Some(()),
            Presence::Conditional {
                when: Predicate::ParameterEquals { parameter, value },
                ..
            } => self
                .fields
                .iter()
                .any(|other| {
                    other.id == parameter
                        && other.id != field.id
                        && !matches!(other.binding, Binding::IndexedKey { .. })
                        && !matches!(value, Literal::Boolean(_))
                })
                .then_some(()),
            Presence::Conditional { .. } => None,
        }
    }

    pub(super) fn write(
        &self,
        output: &mut String,
        fraction: Option<u8>,
        receive: bool,
        keyed_only: bool,
        tolerates_short: bool,
    ) -> Result<(), String> {
        if keyed_only
            && let [field] = self.fields.as_slice()
            && let Binding::Key { name, .. } = field.binding
        {
            writeln!(
                output,
                "pub const KEY: &str = {name:?};\npub const UNIT: Option<&str> = {:?};",
                field.unit
            )
            .unwrap();
        } else if self.positional == self.fields.len() {
            let units: Vec<_> = self.fields.iter().map(|field| field.unit).collect();
            writeln!(output, "pub const UNITS: &[Option<&str>] = &{units:?};").unwrap();
        }
        write_shared(output, fraction)?;
        self.write_type(output, "Message", keyed_only, tolerates_short)?;
        if receive {
            output.push_str("impl Message {\n");
            output.push_str(super::PARSE_FRAME);
            output.push_str(&FRAME_INPUT.replace("let mut tokens", "let tokens"));
            output.push_str("        Self::read(tokens, ALLOW_SHORT, IGNORE_TAIL)\n    }\n}\n");
        }
        Ok(())
    }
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
        "#[allow(dead_code)]\nconst FRACTION: char = {:?};",
        char::from(fraction.unwrap_or(b'.'))
    )
    .map_err(|error| error.to_string())?;
    output.push_str(INTEGER_CODE);
    output.push_str(DECIMAL_CODE);
    output.push_str(PARSE_ERROR);
    output.push_str(TEXT_VALUES);
    Ok(())
}

pub(in super::super) const TEXT_VALUES: &str = r#"
#[allow(dead_code)]
pub(crate) fn text_value(value: &str, separators: &[u8], comment: Option<&str>) -> Result<Box<str>, ParseError> {
    if !value.is_empty() && value.bytes().all(|byte| {
        byte.is_ascii_graphic() && byte != b'=' && !separators.contains(&byte)
    }) && comment.is_none_or(|marker| !value.contains(marker)) {
        Ok(value.into())
    } else {
        Err(ParseError::InvalidValue)
    }
}

#[allow(dead_code)]
pub(crate) fn index_value(key: &str, prefix: &str, minimum: u64, maximum: Option<u64>) -> Option<Result<Integer, ParseError>> {
    let index = key.strip_prefix(prefix)?;
    if !index.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        return None;
    }
    Some(Integer::parse_wire(index, false).and_then(|index| {
        let valid = match index.as_str().parse::<u64>() {
            Ok(value) => value >= minimum && maximum.is_none_or(|bound| value <= bound),
            Err(_) => maximum.is_none(),
        };
        valid.then_some(index).ok_or(ParseError::InvalidValue)
    }))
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
