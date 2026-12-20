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
    enum_names: BTreeMap<String, String>,
}

pub(in super::super) struct Alternatives<'a> {
    branches: Vec<Branch<'a>>,
}

struct Branch<'a> {
    variant: String,
    payload: String,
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
        let (arm, key, expected) = match self {
            Self::Count { minimum, maximum } => {
                return write!(out, "Dispatch::Count({minimum}, {maximum})");
            }
            Self::Position { index, expected } => ("Position", index.to_string(), expected),
            Self::Named { key, expected } => ("Named", format!("{key:?}"), expected),
        };
        match expected {
            Literal::Text(text) => write!(out, "Dispatch::{arm}({key}, {text:?}, false)"),
            Literal::Integer(integer) => write!(
                out,
                "Dispatch::{arm}({key}, {:?}, true)",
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
        let mut labels = BTreeSet::new();
        let mut branches = variants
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
                let label = unique_name(
                    type_name(variant.id.rsplit(':').next().unwrap_or(&variant.id)),
                    &mut labels,
                );
                Some(Branch {
                    payload: format!("{label}Payload"),
                    variant: label,
                    label: &variant.id,
                    selector,
                    layout,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        // Share branch parameters only when they cite the same validated record.
        let mut counts = BTreeMap::new();
        for branch in &branches {
            for field in &branch.layout.fields {
                *counts.entry(field.id).or_insert(0usize) += 1;
            }
        }
        let mut used = typed::reserved_types();
        used.extend(branches.iter().map(|branch| branch.payload.clone()));
        let mut symbols = BTreeMap::new();
        for branch in &mut branches {
            let mut local = BTreeMap::new();
            for member in branch.layout.members(&branch.payload) {
                if matches!(
                    member.field.domain,
                    Domain::IntegerEnum(_) | Domain::TextEnum(_)
                ) {
                    let name = symbols
                        .entry(member.field.id.to_owned())
                        .or_insert_with(|| {
                            let suggested = if counts[member.field.id] > 1 {
                                type_name(&member.name)
                            } else {
                                member.ty
                            };
                            unique_name(suggested, &mut used)
                        });
                    local.insert(member.field.id.to_owned(), name.clone());
                }
            }
            branch.layout.enum_names = local;
        }
        Some(Self { branches })
    }

    pub(super) fn typed_branches(&self) -> impl Iterator<Item = (&str, &str, &Layout<'a>)> {
        self.branches.iter().map(|branch| {
            (
                branch.variant.as_str(),
                branch.payload.as_str(),
                &branch.layout,
            )
        })
    }

    pub(super) fn parameter_types(&self) -> BTreeMap<String, serde_json::Value> {
        self.branches
            .iter()
            .flat_map(|branch| branch.layout.parameter_types(&branch.payload, false))
            .collect()
    }

    pub(super) fn branch(&self, id: &str) -> Option<(&str, &str, &Layout<'a>)> {
        self.branches
            .iter()
            .find(|branch| branch.label == id)
            .map(|branch| {
                (
                    branch.variant.as_str(),
                    branch.payload.as_str(),
                    &branch.layout,
                )
            })
    }

    pub(super) fn runtime(&self) -> BTreeSet<RuntimePart> {
        let mut runtime = BTreeSet::from([RuntimePart::Dispatch, RuntimePart::ParseError]);
        for branch in &self.branches {
            runtime.extend(branch.layout.runtime());
        }
        runtime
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
        let mut emitted = BTreeSet::new();
        let mut branches = Vec::new();
        for (index, branch) in self.branches.iter().enumerate() {
            branch.layout.write_type(
                output,
                &branch.payload,
                false,
                false,
                Some(&branch.selector),
                &mut emitted,
            )?;
            branches.push((index, branch, &branch.variant, &branch.payload));
        }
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
        output.push_str("    }}\n    /// Encodes the validated payload branch.\n    pub fn encode(&self) -> String { match self {\n");
        for (_, _, label, _) in &branches {
            writeln!(
                output,
                "        Self::{label}(payload) => payload.encode(),"
            )
            .unwrap();
        }
        output.push_str("    }}\n    pub fn canonical_wire(&self) -> Option<String> { Some(self.encode()) }\n}\n");
        Ok(())
    }
}

pub(super) struct FieldSpec<'a> {
    source_label: Option<&'a str>,
    meanings: Option<&'a BTreeMap<String, String>>,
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
    pub(super) fn directional_api(
        &self,
        entity: &str,
        frame: &TextFrame<'_>,
        fraction: Option<u8>,
        receive: bool,
        keyed_only: bool,
    ) -> Result<super::message_rust_module::DirectionalApi, String> {
        let mut body = format!("pub const SELECTOR: &str = {:?};\n", frame.selector);
        let mut exports = self.write(
            &mut body,
            fraction,
            receive,
            keyed_only,
            receive && frame.short == Some(ShortMessage::ContinueWithoutValue),
        )?;
        let mut runtime = self.runtime();
        if receive {
            runtime.insert(RuntimePart::TextFraming);
        }
        exports.extend(
            runtime
                .iter()
                .filter_map(|part| part.exports().map(str::to_owned)),
        );
        Ok(super::message_rust_module::DirectionalApi {
            entity: entity.into(),
            message_type: "Message",
            body,
            exports,
            runtime,
        })
    }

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
            let source_label = match binding {
                Binding::Position { .. } => typed::positional_label(ir, id),
                Binding::Key { name, .. } => Some(name.as_str()),
                Binding::IndexedKey { prefix, .. } => Some(prefix.as_str()),
                Binding::Payload {} => None,
            };
            let meanings = ir
                .message_semantics
                .get(&format!("{id}:source_enumeration_meanings"))
                .and_then(|record| match &record.finding {
                    Finding::Structural {
                        fact: Fact::EnumerationMeanings { parameter, labels },
                    } if parameter == id => Some(labels),
                    _ => None,
                });
            fields.push(FieldSpec {
                meanings,
                source_label,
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
        let layout = Self {
            fields,
            positional,
            enum_names: BTreeMap::new(),
        };
        layout
            .fields
            .iter()
            .all(|field| layout.presence(field).is_some())
            .then_some(layout)
    }

    pub(super) fn runtime(&self) -> BTreeSet<RuntimePart> {
        let mut runtime = BTreeSet::from([RuntimePart::ParseError]);
        for field in &self.fields {
            match field.domain {
                Domain::Integer | Domain::IntegerEnum(_) => {
                    runtime.insert(RuntimePart::Integer);
                }
                Domain::Decimal => {
                    runtime.extend([RuntimePart::Integer, RuntimePart::Decimal]);
                }
                Domain::Text => {
                    runtime.insert(RuntimePart::TextValue);
                }
                Domain::TextEnum(_) => {}
            }
            if let Binding::IndexedKey { domain, .. } = field.binding {
                runtime.insert(RuntimePart::IndexValue);
                if domain.maximum.is_none() {
                    runtime.insert(RuntimePart::UnsignedInteger);
                    runtime.insert(RuntimePart::Integer);
                }
            }
        }
        runtime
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
    ) -> Result<Vec<String>, String> {
        let mut exports = vec!["SELECTOR".to_owned(), "Message".to_owned()];
        if keyed_only
            && let [field] = self.fields.as_slice()
            && let Binding::Key { name, .. } = field.binding
        {
            exports.extend(["KEY".into(), "UNIT".into()]);
            writeln!(
                output,
                "pub const KEY: &str = {name:?};\npub const UNIT: Option<&str> = {:?};",
                field.unit
            )
            .unwrap();
        } else if self.positional == self.fields.len() {
            exports.extend(["MIN_FIELDS".into(), "MAX_FIELDS".into(), "UNITS".into()]);
            let minimum = self
                .fields
                .iter()
                .filter(|field| matches!(field.presence, Presence::Required {}))
                .count();
            writeln!(output, "/// Minimum number of outgoing positional fields.\npub const MIN_FIELDS: usize = {minimum};\n/// Number of declared positional fields.\npub const MAX_FIELDS: usize = {};", self.fields.len()).unwrap();
            let units: Vec<_> = self.fields.iter().map(|field| field.unit).collect();
            writeln!(output, "pub const UNITS: &[Option<&str>] = &{units:?};").unwrap();
        }
        if self.has_decimal() {
            write_shared(output, fraction)?;
        }
        self.write_type(
            output,
            "Message",
            keyed_only,
            tolerates_short,
            None,
            &mut BTreeSet::new(),
        )?;
        if receive {
            let asymmetric = tolerates_short
                && self
                    .fields
                    .iter()
                    .any(|f| matches!(f.presence, Presence::Required {}));
            let received = if asymmetric {
                exports.push("ReceivedMessage".into());
                "ReceivedMessage"
            } else {
                "Self"
            };
            writeln!(output, "impl Message {{\n    /// Decodes one frame using the source-defined receive policy.\n    pub fn parse(input: &[u8]) -> Result<{received}, ParseError> {{").unwrap();
            output.push_str(&FRAME_INPUT.replace("let mut tokens", "let tokens"));
            writeln!(
                output,
                "        {received}::read(tokens, ALLOW_SHORT, IGNORE_TAIL)\n    }}\n}}"
            )
            .unwrap();
        }
        exports.extend(
            self.members("Message")
                .into_iter()
                .filter(|member| {
                    matches!(
                        member.field.domain,
                        Domain::IntegerEnum(_) | Domain::TextEnum(_)
                    )
                })
                .map(|member| member.ty),
        );
        exports.extend(
            typed::constructor::Constructor::for_members("Message", &self.members("Message"))
                .choices
                .into_values()
                .map(|choice| choice.ty),
        );
        Ok(exports)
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
    Ok(())
}

pub(in super::super) const TEXT_VALUE: &str = r#"
#[allow(dead_code)]
pub(crate) fn text_value(value: &str, separators: &[u8], comment: Option<&str>) -> Result<Box<str>, ParseError> {
    validate_text(value, separators, comment)?;
    Ok(value.into())
}

pub(crate) fn validate_text(value: &str, separators: &[u8], comment: Option<&str>) -> Result<(), ParseError> {
    if !value.is_empty() && value.bytes().all(|byte| {
        byte.is_ascii_graphic() && byte != b'=' && !separators.contains(&byte)
    }) && comment.is_none_or(|marker| !value.contains(marker)) {
        Ok(())
    } else {
        Err(ParseError::InvalidValue)
    }
}

"#;

pub(in super::super) const INDEX_VALUE: &str = r#"
pub(crate) fn index_digits<'a>(key: &'a str, prefix: &str) -> Option<&'a str> {
    let digits = key.strip_prefix(prefix)?;
    digits.as_bytes().first().is_some_and(u8::is_ascii_digit).then_some(digits)
}
"#;

pub(in super::super) const DISPATCH: &str = r#"
#[allow(dead_code)]
pub(crate) enum Dispatch {
    Count(usize, usize),
    Position(usize, &'static str, bool),
    Named(&'static str, &'static str, bool),
}

impl Dispatch {
    pub(crate) fn matches(&self, fields: &[&str]) -> Result<bool, ParseError> {
        let mut positional = fields.iter().take_while(|field| !field.contains('='));
        let (actual, expected, integer) = match self {
            Self::Count(minimum, maximum) => return Ok((*minimum..=*maximum).contains(&positional.count())),
            Self::Position(index, expected, integer) =>
                (positional.nth(*index).copied(), expected, *integer),
            Self::Named(key, expected, integer) => {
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
