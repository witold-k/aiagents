// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Emit typed fields and field-specific parser branches from an admitted text layout.

use super::*;
#[path = "message_text_constructor.rs"]
pub(in super::super) mod constructor;
use constructor::Constructor;
use std::fmt::Write as _;

pub(in super::super::super) fn field_name(value: &str) -> String {
    let mut name = String::new();
    let mut previous = None::<char>;
    let mut chars = value.chars().peekable();
    while let Some(character) = chars.next() {
        if character.is_ascii_alphanumeric() {
            let word_boundary = previous.is_some_and(|last| {
                !last.is_ascii_alphanumeric()
                    || character.is_ascii_uppercase()
                        && (last.is_ascii_lowercase()
                            || last.is_ascii_uppercase()
                                && chars.peek().is_some_and(char::is_ascii_lowercase))
            });
            if word_boundary && !name.is_empty() {
                name.push('_');
            }
            name.push(character.to_ascii_lowercase());
        }
        previous = Some(character);
    }
    if name.is_empty() || name.starts_with(|character: char| character.is_ascii_digit()) {
        name.insert_str(0, "field_");
    }
    if [
        "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn",
        "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
        "return", "self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use",
        "where", "while", "async", "await", "dyn", "abstract", "become", "box", "do", "final",
        "gen", "macro", "override", "priv", "try", "typeof", "unsized", "virtual", "yield",
    ]
    .contains(&name.as_str())
    {
        name.push('_');
    }
    name
}

pub(in super::super) fn member_name(value: &str) -> String {
    let mut name = field_name(value);
    if [
        "new",
        "parse",
        "read",
        "validate",
        "canonical_wire",
        "encode",
        "encode_fields",
        "from_fields",
        "periodic_report",
        "disables_periodic_sending",
    ]
    .contains(&name.as_str())
    {
        name.push_str("_2");
    }
    name
}

pub(in super::super::super) fn type_name(value: &str) -> String {
    let name = field_name(value)
        .split('_')
        .filter(|word| !word.is_empty())
        .map(|word| format!("{}{}", word[..1].to_ascii_uppercase(), &word[1..]))
        .collect::<String>();
    if name == "Self" {
        "SelfValue".into()
    } else {
        name
    }
}

pub(in super::super::super) fn unique_name(
    mut name: String,
    used: &mut BTreeSet<String>,
) -> String {
    let base = name.clone();
    let mut suffix = 2;
    while !used.insert(name.clone()) {
        name = if base.starts_with(|c: char| c.is_ascii_uppercase()) {
            format!("{base}{suffix}")
        } else {
            format!("{base}_{suffix}")
        };
        suffix += 1;
    }
    name
}

pub(in super::super) struct Member<'a> {
    pub(in super::super) field: &'a FieldSpec<'a>,
    pub(in super::super) name: String,
    pub(in super::super) ty: String,
}

impl Member<'_> {
    fn indexed(&self) -> bool {
        matches!(self.field.binding, Binding::IndexedKey { .. })
    }

    fn required(&self) -> bool {
        matches!(self.field.presence, Presence::Required {})
    }

    fn direct(&self, received: bool) -> bool {
        self.required() && !self.indexed() && !received
    }

    pub(in super::super) fn storage_type(&self, received: bool) -> String {
        if self.indexed() {
            self.collection()
        } else if self.direct(received) {
            self.ty.clone()
        } else {
            format!("Option<{}>", self.ty)
        }
    }

    fn borrow(&self, received: bool) -> String {
        let name = &self.name;
        if self.indexed() || self.direct(received) {
            format!("&self.{name}")
        } else {
            let borrow = if matches!(self.field.domain, Domain::Text) {
                "as_deref"
            } else {
                "as_ref"
            };
            let required = if self.required() { "?" } else { "" };
            format!("self.{name}.{borrow}(){required}")
        }
    }

    fn borrowed_type(&self) -> String {
        let ty = if matches!(self.field.domain, Domain::Text) {
            "str"
        } else {
            &self.ty
        };
        if self.indexed() {
            format!("&{}", self.collection())
        } else if self.required() {
            format!("&{ty}")
        } else {
            format!("Option<&{ty}>")
        }
    }

    pub(in super::super) fn index_type(domain: &IndexDomain) -> &'static str {
        match domain.maximum {
            None => "UnsignedInteger",
            Some(0..=255) => "u8",
            Some(256..=65535) => "u16",
            Some(65536..=4294967295) => "u32",
            Some(_) => "u64",
        }
    }

    fn collection(&self) -> String {
        let Binding::IndexedKey { domain, .. } = self.field.binding else {
            unreachable!("only indexed bindings have a collection")
        };
        format!(
            "std::collections::BTreeMap<{}, {}>",
            Self::index_type(domain),
            self.ty
        )
    }

    fn parse(&self, value: &str) -> String {
        match self.field.domain {
            Domain::Integer => format!("Integer::parse_wire({value}, SIGNED)"),
            Domain::Decimal => format!("Decimal::parse_wire({value}, SIGNED, FRACTION)"),
            Domain::Text => format!("text_value({value}, SEPARATORS, COMMENT)"),
            Domain::IntegerEnum(_) | Domain::TextEnum(_) => format!("{}::parse({value})", self.ty),
        }
    }

    fn wire(&self, value: &str) -> String {
        match self.field.domain {
            Domain::Decimal => format!("{value}.wire(FRACTION).as_ref()"),
            Domain::Text => format!("{value}.as_ref()"),
            _ => format!("{value}.as_str()"),
        }
    }

    pub(in super::super) fn variants(&self) -> Vec<(String, String)> {
        let literals: Vec<String> = match self.field.domain {
            Domain::TextEnum(values) => values.iter().cloned().collect(),
            Domain::IntegerEnum(values) => values.iter().map(i64::to_string).collect(),
            _ => return Vec::new(),
        };
        let mut used = BTreeSet::new();
        literals
            .into_iter()
            .map(|literal| {
                let name = if let Some(meaning) =
                    self.field.meanings.and_then(|labels| labels.get(&literal))
                {
                    type_name(meaning)
                } else if let Domain::IntegerEnum(_) = self.field.domain {
                    literal.strip_prefix('-').map_or_else(
                        || format!("Value{literal}"),
                        |number| format!("Negative{number}"),
                    )
                } else {
                    type_name(&literal)
                };
                (unique_name(name, &mut used), literal)
            })
            .collect()
    }

    fn default_expression(&self, default: &str) -> Result<String, String> {
        match self.field.domain {
            Domain::Integer | Domain::Decimal => {
                let value = default
                    .parse::<i64>()
                    .map_err(|_| format!("Unsupported numeric default on {}", self.field.id))?;
                Ok(format!("{}::from({value}i64)", self.ty))
            }
            Domain::Text => Ok(format!("Box::<str>::from({default:?})")),
            Domain::IntegerEnum(_) | Domain::TextEnum(_) => {
                let (variant, _) = self
                    .variants()
                    .into_iter()
                    .find(|(_, literal)| literal == default)
                    .ok_or_else(|| {
                        format!("Default outside declared enumeration on {}", self.field.id)
                    })?;
                Ok(format!("{}::{variant}", self.ty))
            }
        }
    }

    fn matches_literal(
        &self,
        value: &Literal,
        received: bool,
        apply_default: bool,
    ) -> Result<String, String> {
        let expected = match value {
            Literal::Text(value) => value.clone(),
            Literal::Integer(value) => value.to_string(),
            _ => return Err("Unsupported selector literal".into()),
        };
        let name = &self.name;
        let compare = |value: &str| -> Result<String, String> {
            Ok(match self.field.domain {
                Domain::IntegerEnum(_) | Domain::TextEnum(_) => {
                    let variant = self
                        .variants()
                        .into_iter()
                        .find(|(_, literal)| literal == &expected)
                        .ok_or("Selector outside the admitted enumeration")?
                        .0;
                    format!("{value} == {}::{variant}", self.ty)
                }
                Domain::Text => format!("{value}.as_ref() == {expected:?}"),
                Domain::Integer | Domain::Decimal => format!("{value}.as_str() == {expected:?}"),
            })
        };
        if apply_default && self.field.default.is_some() {
            compare(&format!("self.effective_{name}()"))
        } else if self.direct(received) {
            compare(&format!("self.{name}"))
        } else {
            let comparison = compare(
                if matches!(
                    self.field.domain,
                    Domain::IntegerEnum(_) | Domain::TextEnum(_)
                ) {
                    "*value"
                } else {
                    "value"
                },
            )?;
            Ok(format!(
                "self.{name}.as_ref().is_some_and(|value| {comparison})"
            ))
        }
    }

    fn enum_type(&self, output: &mut String) {
        let variants = self.variants();
        if variants.is_empty() {
            return;
        }
        let ty = &self.ty;
        writeln!(
            output,
            "#[derive(Clone, Copy, Debug, Eq, PartialEq)]\npub enum {ty} {{"
        )
        .unwrap();
        for (name, literal) in &variants {
            writeln!(
                output,
                "    #[doc = {:?}]\n    {name},",
                format!("Wire value: {literal}")
            )
            .unwrap();
        }
        writeln!(
            output,
            "}}\nimpl {ty} {{\n    pub fn as_str(self) -> &'static str {{ match self {{"
        )
        .unwrap();
        for (name, literal) in &variants {
            writeln!(output, "        Self::{name} => {literal:?},").unwrap();
        }
        output.push_str("    }}\n    pub fn parse(token: &str) -> Result<Self, ParseError> {\n");
        if matches!(self.field.domain, Domain::IntegerEnum(_)) {
            output.push_str("        let integer = Integer::parse_wire(token, SIGNED)?;\n        let token = integer.as_str();\n");
        }
        output.push_str("        match token {\n");
        for (name, literal) in variants {
            writeln!(output, "            {literal:?} => Ok(Self::{name}),").unwrap();
        }
        output.push_str("            _ => Err(ParseError::InvalidValue),\n        }\n    }\n}\n");
        writeln!(output, "impl std::str::FromStr for {ty} {{\n    type Err = ParseError;\n    fn from_str(token: &str) -> Result<Self, Self::Err> {{ Self::parse(token) }}\n}}").unwrap();
    }
}

/// A semantic record ID can be an internal alias. Only expose its positional
/// label if its normalized spelling occurs in the evidence of this parameter.
pub(super) fn positional_label<'a>(ir: &SemanticIr, id: &'a str) -> Option<&'a str> {
    let candidate = id.rsplit(':').next()?;
    if !candidate.starts_with(|c: char| c.is_ascii_alphabetic())
        || candidate
            .strip_prefix("field_")
            .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let label = field_name(candidate);
    let witnesses = &ir.message_semantics.get(id)?.evidence;
    let supported = ir.graph.nodes.iter().any(|node| {
        let NodeData::Evidence { quote, .. } = &node.data else {
            return false;
        };
        if !witnesses.contains(&node.id) {
            return false;
        }
        // Converted tables sometimes concatenate the label and the next cell's
        // text. The validated parameter supplies the candidate spelling.
        let words = field_name(quote);
        words.match_indices(&label).any(|(at, _)| {
            (at == 0 || words.as_bytes()[at - 1] == b'_')
                && (label.contains('_')
                    || words
                        .as_bytes()
                        .get(at + label.len())
                        .is_none_or(|b| *b == b'_'))
        })
    });
    supported.then_some(candidate)
}

impl FieldSpec<'_> {
    fn binding_doc(&self) -> String {
        match self.binding {
            Binding::Position { index } => {
                let mut doc = format!("Positional parameter {}.", index + 1);
                if self.source_label.is_none() {
                    doc.push_str(" The validated record has no parameter label. The accessor uses its position.");
                }
                doc
            }
            Binding::Key { name, separator } => {
                format!("Named parameter with wire prefix {name}{separator}.")
            }
            Binding::IndexedKey { prefix, domain, .. } => {
                let limits = domain.maximum.map_or_else(
                    || format!("{} or greater", domain.minimum),
                    |max| format!("{} through {max}", domain.minimum),
                );
                format!("Sparse entries with wire prefix {prefix}. Allowed indices are {limits}.")
            }
            Binding::Payload {} => unreachable!("excluded whole-field binding"),
        }
    }
}

pub(super) fn reserved_types() -> BTreeSet<String> {
    [
        "Message",
        "ReceivedMessage",
        "Integer",
        "UnsignedInteger",
        "Decimal",
        "Option",
        "Result",
        "String",
        "Box",
        "Vec",
        "ParseError",
        "TextFraming",
        "Dispatch",
        "Target",
        "PeriodicReport",
    ]
    .map(str::to_owned)
    .into_iter()
    .collect()
}

impl Layout<'_> {
    pub(in super::super) fn parameter_types(
        &self,
        message: &str,
        can_receive_short: bool,
    ) -> BTreeMap<String, serde_json::Value> {
        self.members(message)
            .into_iter()
            .map(|member| {
                let field = member.field;
                let name = format!("{message}::{}", member.name);
                let mut item = serde_json::json!({
                    "record": field.id,
                    "source_label": field.source_label,
                    "wire_binding": field.binding,
                    "presence": field.presence,
                    "unit": field.unit,
                    "omission_default": field.default,
                    "outgoing_rust_type": member.storage_type(false),
                });
                if can_receive_short {
                    item["received_rust_type"] = serde_json::json!(member.storage_type(true));
                }
                (name, item)
            })
            .collect()
    }

    pub(in super::super) fn member_names(&self) -> Vec<String> {
        let mut names = BTreeSet::new();
        self.fields
            .iter()
            .map(|field| {
                let name = if let Some(label) = field.source_label {
                    let name = member_name(label);
                    if matches!(field.binding, Binding::IndexedKey { .. }) && names.contains(&name)
                    {
                        format!("{name}_by_index")
                    } else {
                        name
                    }
                } else if let Binding::Position { index } = field.binding {
                    format!("field_{}", index + 1)
                } else {
                    unreachable!("only positional bindings have a neutral label")
                };
                let mut name = unique_name(name, &mut names);
                if field.default.is_some() {
                    while !names.insert(format!("effective_{name}")) {
                        name = unique_name(name, &mut names);
                    }
                }
                name
            })
            .collect()
    }

    pub(in super::super) fn members(&self, message: &str) -> Vec<Member<'_>> {
        let mut types = reserved_types();
        self.fields
            .iter()
            .zip(self.member_names())
            .map(|(field, name)| {
                let ty = match field.domain {
                    Domain::Integer => "Integer".into(),
                    Domain::Decimal => "Decimal".into(),
                    Domain::Text => "Box<str>".into(),
                    Domain::IntegerEnum(_) | Domain::TextEnum(_)
                        if self.enum_names.contains_key(field.id) =>
                    {
                        self.enum_names[field.id].clone()
                    }
                    Domain::IntegerEnum(_) | Domain::TextEnum(_) => {
                        let label = type_name(&name);
                        let ty = if message == "Message" {
                            label
                        } else {
                            format!("{message}{label}")
                        };
                        unique_name(ty, &mut types)
                    }
                };
                Member { field, name, ty }
            })
            .collect()
    }

    pub(super) fn write_type(
        &self,
        output: &mut String,
        message: &str,
        keyed_only: bool,
        tolerates_short: bool,
        selector: Option<&BranchSelector<'_>>,
        emitted: &mut BTreeSet<String>,
    ) -> Result<(), String> {
        let members = self.members(message);
        for member in &members {
            if emitted.insert(member.ty.clone()) {
                member.enum_type(output);
            }
        }

        let constructor = Constructor::for_members(message, &members);
        constructor.write_types(output, &members);
        let asymmetric = tolerates_short && members.iter().any(Member::required);
        Self::write_struct(output, message, &members, false);
        writeln!(output, "impl {message} {{\n    /// Constructs a complete outgoing message and checks its wire constraints.").unwrap();
        if constructor.inputs.len() > 7 {
            output.push_str("    #[allow(clippy::too_many_arguments)]\n");
        }
        output.push_str("    pub fn new(");
        for (at, ty) in &constructor.inputs {
            write!(output, "{}: {ty},", members[*at].name).unwrap();
        }
        output.push_str(") -> Result<Self, ParseError> {\n");
        constructor.write_bindings(output, &members);
        output.push_str("        let message = Self {\n");
        for member in &members {
            writeln!(output, "            {},", member.name).unwrap();
        }
        output.push_str(
            "        };\n        message.validate(false)?;\n        Ok(message)\n    }\n",
        );
        Self::write_accessors(output, &members, false)?;
        Self::write_validate(output, &members, false, selector)?;
        Self::write_encoder(output, &members, asymmetric);
        output.push_str("    /// Reads unframed fields using the outgoing grammar.\n    pub fn from_fields<'a>(fields: impl IntoIterator<Item = &'a str>) -> Result<Self, ParseError> {\n");
        if asymmetric {
            output.push_str(
                "        ReceivedMessage::read(fields, false, false)?.try_into()\n    }\n}\n",
            );
            Self::write_struct(output, "ReceivedMessage", &members, true);
            output.push_str("impl ReceivedMessage {\n");
            Self::write_accessors(output, &members, true)?;
            Self::write_validate(output, &members, true, selector)?;
            let args = members
                .iter()
                .map(|m| m.borrow(true))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(output, "    /// Returns an outgoing frame if all transmit requirements are met.\n    pub fn canonical_wire(&self) -> Option<String> {{\n        self.validate(false).ok()?;\n        Some(Message::encode_fields({args}))\n    }}").unwrap();
        } else {
            output.push_str("        Self::read(fields, false, false)\n    }\n");
        }
        Self::write_reader(output, &members, self.positional, keyed_only, asymmetric);
        output.push_str("}\n");
        if asymmetric {
            output.push_str("impl TryFrom<ReceivedMessage> for Message {\n    type Error = ParseError;\n    fn try_from(received: ReceivedMessage) -> Result<Self, Self::Error> {\n        received.validate(false)?;\n        Ok(Self {\n");
            for member in &members {
                let extract = if member.direct(false) {
                    ".ok_or(ParseError::MissingValue)?"
                } else {
                    ""
                };
                writeln!(
                    output,
                    "            {}: received.{}{extract},",
                    member.name, member.name
                )
                .unwrap();
            }
            output.push_str("        })\n    }\n}\n");
        }
        Ok(())
    }

    fn write_struct(output: &mut String, message: &str, members: &[Member<'_>], received: bool) {
        let doc = if received {
            "A received payload, including any omissions permitted by its receive contract."
        } else {
            "A validated outgoing payload."
        };
        writeln!(
            output,
            "/// {doc}\n#[derive(Clone, Debug, Eq, PartialEq)]\npub struct {message} {{"
        )
        .unwrap();
        for member in members {
            writeln!(
                output,
                "    {}: {},",
                member.name,
                member.storage_type(received)
            )
            .unwrap();
        }
        output.push_str("}\n");
    }

    fn write_accessors(
        output: &mut String,
        members: &[Member<'_>],
        received: bool,
    ) -> Result<(), String> {
        for member in members {
            let Member { field, name, ty } = member;
            let presence = match field.presence {
                Presence::Required {} if received && !member.indexed() => {
                    "Required for transmission. A short received frame can omit this value.".into()
                }
                Presence::Required {} => "Required for transmission.".into(),
                Presence::Optional {} => "Optional for transmission.".into(),
                Presence::Conditional {
                    when: Predicate::ParameterEquals { parameter, value },
                    otherwise,
                } => {
                    let selector = members
                        .iter()
                        .find(|m| m.field.id == parameter)
                        .ok_or("Missing condition selector")?;
                    let literal = match value {
                        Literal::Text(value) => value.clone(),
                        Literal::Integer(value) => value.to_string(),
                        Literal::Boolean(value) => value.to_string(),
                    };
                    let other = if *otherwise == Otherwise::Forbidden {
                        "forbidden"
                    } else {
                        "optional"
                    };
                    format!(
                        "Required when {} equals {literal:?}, otherwise {other}.",
                        selector.name
                    )
                }
                _ => return Err("Unsupported parameter presence".into()),
            };
            writeln!(
                output,
                "    #[doc = {:?}]",
                format!("{} {presence}", field.binding_doc())
            )
            .unwrap();
            writeln!(
                output,
                "    #[doc = {:?}]",
                format!("Semantic parameter record: {}", field.id)
            )
            .unwrap();
            if let Some(unit) = field.unit {
                writeln!(output, "    #[doc = {:?}]", format!("Unit: {unit}")).unwrap();
            }
            if member.indexed() {
                writeln!(
                    output,
                    "    pub fn {name}(&self) -> &{} {{ &self.{name} }}",
                    member.collection()
                )
                .unwrap();
            } else {
                let (ty, borrow) = if matches!(field.domain, Domain::Text) {
                    ("str", "as_deref")
                } else {
                    (ty.as_str(), "as_ref")
                };
                if member.direct(received) {
                    writeln!(
                        output,
                        "    pub fn {name}(&self) -> &{ty} {{ &self.{name} }}"
                    )
                    .unwrap();
                } else {
                    writeln!(
                        output,
                        "    pub fn {name}(&self) -> Option<&{ty}> {{ self.{name}.{borrow}() }}"
                    )
                    .unwrap();
                }
            }
            if let Some(default) = &field.default {
                let expression = member.default_expression(default)?;
                let effective =
                    if matches!(field.domain, Domain::IntegerEnum(_) | Domain::TextEnum(_)) {
                        format!("self.{name}.unwrap_or({expression})")
                    } else {
                        format!("self.{name}.clone().unwrap_or_else(|| {expression})")
                    };
                writeln!(output, "    #[doc = {:?}]\n    pub fn effective_{name}(&self) -> {ty} {{ {effective} }}",
                    format!("Returns the supplied value or the documented omission default {default:?}.")).unwrap();
            }
        }
        Ok(())
    }

    fn write_reader(
        output: &mut String,
        members: &[Member<'_>],
        positional: usize,
        keyed_only: bool,
        received: bool,
    ) {
        output.push_str("    fn read<'a>(fields: impl IntoIterator<Item = &'a str>, allow_short: bool, ignore_tail: bool) -> Result<Self, ParseError> {\n");
        for member in members {
            let initial = if member.indexed() {
                "std::collections::BTreeMap::new()"
            } else {
                "None"
            };
            writeln!(output, "        let mut slot_{} = {initial};", member.name).unwrap();
        }
        let named = &members[positional..];
        if positional != 0 {
            output.push_str("        let mut position = 0;\n");
        }
        if positional != 0 && !named.is_empty() {
            output.push_str("        let mut named = false;\n");
        }
        let token = if members.is_empty() {
            "_token"
        } else {
            "token"
        };
        writeln!(output, "        for {token} in fields {{").unwrap();
        if !named.is_empty() {
            output.push_str("            if let Some((key, raw)) = token.split_once('=') {\n");
            if positional != 0 {
                output.push_str("                named = true;\n");
            }
            for member in named {
                let name = &member.name;
                let parse = member.parse("raw");
                match member.field.binding {
                    Binding::Key { name: key, .. } => {
                        writeln!(output, "                if key == {key:?} {{\n                    if slot_{name}.is_some() {{ return Err(ParseError::UnexpectedTrailingFields); }}\n                    slot_{name} = Some({parse}?);\n                    continue;\n                }}").unwrap();
                    }
                    Binding::IndexedKey { prefix, domain, .. } => {
                        let key_ty = Member::index_type(domain);
                        writeln!(output, "                if let Some(digits) = index_digits(key, {prefix:?}) {{\n                    let index = digits.parse::<{key_ty}>().map_err(|_| ParseError::InvalidValue)?;\n                    if slot_{name}.insert(index, {parse}?).is_some() {{ return Err(ParseError::UnexpectedTrailingFields); }}\n                    continue;\n                }}").unwrap();
                    }
                    _ => unreachable!("only named fields remain"),
                }
            }
            if !keyed_only {
                output.push_str("                if key.is_empty() || raw.is_empty() || raw.contains('=') { return Err(ParseError::InvalidValue); }\n");
            }
            output.push_str("                if ignore_tail { continue; }\n                return Err(ParseError::UnexpectedTrailingFields);\n            }\n");
            for member in named {
                let test = match member.field.binding {
                    Binding::Key { name, .. } => format!("token == {name:?}"),
                    Binding::IndexedKey { prefix, .. } => {
                        format!("index_digits(token, {prefix:?}).is_some()")
                    }
                    _ => unreachable!("only named fields remain"),
                };
                writeln!(
                    output,
                    "            if {test} {{ return Err(ParseError::InvalidValue); }}"
                )
                .unwrap();
            }
        }
        if positional != 0 {
            if !named.is_empty() {
                output.push_str(
                    "            if named { return Err(ParseError::UnexpectedTrailingFields); }\n",
                );
            }
            output.push_str("            match position {\n");
            for (index, member) in members[..positional].iter().enumerate() {
                writeln!(
                    output,
                    "                {index} => slot_{} = Some({}?),",
                    member.name,
                    member.parse("token")
                )
                .unwrap();
            }
            output.push_str("                _ if ignore_tail => continue,\n                _ => return Err(ParseError::UnexpectedTrailingFields),\n            }\n            position += 1;\n");
        } else {
            output.push_str("            if !ignore_tail { return Err(ParseError::UnexpectedTrailingFields); }\n");
        }
        output.push_str("        }\n        let message = Self {\n");
        for member in members {
            let extract = if member.direct(received) {
                ".ok_or(ParseError::MissingValue)?"
            } else {
                ""
            };
            writeln!(output, "            {0}: slot_{0}{extract},", member.name).unwrap();
        }
        output.push_str(
            "        };\n        message.validate(allow_short)?;\n        Ok(message)\n    }\n",
        );
    }

    fn check_branch(
        members: &[Member<'_>],
        selector: &BranchSelector<'_>,
    ) -> Result<String, String> {
        let expected = match selector {
            BranchSelector::Count { minimum, maximum } => {
                let positional = members
                    .iter()
                    .take_while(|m| matches!(m.field.binding, Binding::Position { .. }));
                let mut count = 0usize;
                let mut optional = String::new();
                for member in positional {
                    if member.direct(false) {
                        count += 1;
                    } else {
                        write!(optional, " + usize::from(self.{}.is_some())", member.name).unwrap();
                    }
                }
                if optional.is_empty() {
                    return if (*minimum..=*maximum).contains(&count) {
                        Ok(String::new())
                    } else {
                        Err("Payload branch can never match its positional discriminator".into())
                    };
                }
                return Ok(format!(
                    "        if !({minimum}..={maximum}).contains(&({count}usize{optional})) {{ return Err(ParseError::InvalidValue); }}\n"
                ));
            }
            BranchSelector::Position { expected, .. } | BranchSelector::Named { expected, .. } => {
                expected
            }
        };
        let member = members
            .iter()
            .find(|m| match (selector, m.field.binding) {
                (BranchSelector::Position { index, .. }, Binding::Position { index: at }) => {
                    index == at
                }
                (BranchSelector::Named { key, .. }, Binding::Key { name, .. }) => key == name,
                _ => false,
            })
            .ok_or("Missing payload discriminator")?;
        let matched = member.matches_literal(expected, false, false)?;
        Ok(format!(
            "        let selected = {matched};\n        if !selected {{ return Err(ParseError::InvalidValue); }}\n"
        ))
    }

    fn write_validate(
        output: &mut String,
        members: &[Member<'_>],
        received: bool,
        selector: Option<&BranchSelector<'_>>,
    ) -> Result<(), String> {
        let has_required = members.iter().any(|m| m.required() && !m.direct(received));
        let short = if has_required {
            "allow_short"
        } else {
            "_allow_short"
        };
        writeln!(
            output,
            "    fn validate(&self, {short}: bool) -> Result<(), ParseError> {{"
        )
        .unwrap();
        for (index, member) in members.iter().enumerate() {
            let name = &member.name;
            let missing = if member.indexed() {
                "is_empty()"
            } else {
                "is_none()"
            };
            if member.required() && !member.direct(received) {
                writeln!(output, "        if !allow_short && self.{name}.{missing} {{ return Err(ParseError::MissingValue); }}").unwrap();
            }
            if let Presence::Conditional {
                when: Predicate::ParameterEquals { parameter, value },
                otherwise,
            } = member.field.presence
            {
                let trigger = members
                    .iter()
                    .find(|member| member.field.id == parameter)
                    .ok_or("Missing condition selector")?;
                let matched = trigger.matches_literal(value, received, true)?;
                writeln!(output, "        let matched = {matched};\n        if matched && self.{name}.is_none() {{ return Err(ParseError::MissingValue); }}").unwrap();
                if *otherwise == Otherwise::Forbidden {
                    writeln!(output, "        if !matched && self.{name}.is_some() {{ return Err(ParseError::InvalidValue); }}").unwrap();
                }
            }
            if matches!(member.field.binding, Binding::Position { .. })
                && index > 0
                && !members[index - 1].direct(received)
            {
                let previous = &members[index - 1].name;
                let present = if member.direct(received) {
                    String::new()
                } else {
                    format!(" && self.{name}.is_some()")
                };
                writeln!(output, "        if self.{previous}.is_none(){present} {{ return Err(ParseError::MissingValue); }}").unwrap();
            }
            let direct = member.direct(received);
            let value = if direct {
                format!("self.{name}")
            } else {
                "value".into()
            };
            let borrow = if direct { "&" } else { "" };
            let invalid = match member.field.domain {
                Domain::Integer | Domain::Decimal => {
                    Some(format!("!SIGNED && {value}.is_negative()"))
                }
                Domain::Text => Some(format!(
                    "validate_text({borrow}{value}, SEPARATORS, COMMENT).is_err()"
                )),
                Domain::IntegerEnum(_) | Domain::TextEnum(_) => None,
            };
            if let Binding::IndexedKey { domain, .. } = member.field.binding {
                let minimum = domain.minimum;
                let invalid_index = match domain.maximum {
                    Some(maximum) => format!("!({minimum}..={maximum}).contains(index)"),
                    None => format!("index.is_below({minimum})"),
                };
                if let Some(invalid) = invalid {
                    writeln!(output, "        for (index, value) in &self.{name} {{\n            if {invalid_index} || {invalid} {{ return Err(ParseError::InvalidValue); }}\n        }}").unwrap();
                } else {
                    writeln!(output, "        if self.{name}.keys().any(|index| {invalid_index}) {{ return Err(ParseError::InvalidValue); }}").unwrap();
                }
            } else if let Some(invalid) = invalid {
                let predicate = if direct {
                    invalid
                } else {
                    format!("self.{name}.as_ref().is_some_and(|value| {invalid})")
                };
                writeln!(
                    output,
                    "        if {predicate} {{ return Err(ParseError::InvalidValue); }}"
                )
                .unwrap();
            }
        }
        if let Some(selector) = selector {
            output.push_str(&Self::check_branch(members, selector)?);
        }
        output.push_str("        Ok(())\n    }\n");
        Ok(())
    }

    fn write_encoder(output: &mut String, members: &[Member<'_>], asymmetric: bool) {
        output.push_str("    /// Serializes the validated outgoing payload with canonical wire spelling.\n    pub fn encode(&self) -> String {\n");
        if asymmetric {
            let args = members
                .iter()
                .map(|m| m.borrow(false))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(output, "        Self::encode_fields({args})\n    }}").unwrap();
            if members.len() > 7 {
                output.push_str("    #[allow(clippy::too_many_arguments)]\n");
            }
            output.push_str("    fn encode_fields(");
            for member in members {
                write!(output, "field_{}: {},", member.name, member.borrowed_type()).unwrap();
            }
            output.push_str(") -> String {\n");
        }
        output.push_str("        let mut frame = SELECTOR.to_string();\n");
        let indexed = members
            .iter()
            .any(|m| matches!(m.field.binding, Binding::IndexedKey { .. }));
        if indexed {
            output.push_str("        let mut named = Vec::new();\n");
        }
        for member in members {
            let name = &member.name;
            let source = if asymmetric {
                format!("field_{name}")
            } else {
                member.borrow(false)
            };
            let wire = if matches!(member.field.domain, Domain::Text) {
                "value".into()
            } else {
                member.wire("value")
            };
            let bind = if member.direct(false) {
                format!("{{ let value = {source};")
            } else {
                format!("if let Some(value) = {source} {{")
            };
            match member.field.binding {
                Binding::Position { .. } => writeln!(output, "        {bind}\n            frame.push_str(SEPARATOR);\n            frame.push_str({wire});\n        }}").unwrap(),
                Binding::Key { name: key, .. } if !indexed => writeln!(output, "        {bind}\n            frame.push_str(SEPARATOR);\n            frame.push_str({:?});\n            frame.push_str({wire});\n        }}", format!("{key}=")).unwrap(),
                Binding::Key { name: key, .. } => writeln!(output, "        {bind} named.push(({key:?}.to_owned(), ({wire}).to_string())); }}").unwrap(),
                Binding::IndexedKey { prefix, .. } => writeln!(output, "        for (index, value) in {source} {{ named.push((format!({:?}), ({wire}).to_string())); }}", format!("{prefix}{{index}}")).unwrap(),
                _ => unreachable!("excluded whole-field binding"),
            }
        }
        if indexed {
            // Admission proves the declared keys and indexed families have disjoint wire names.
            output.push_str("        named.sort_unstable_by(|left, right| left.0.cmp(&right.0));\n        for (key, value) in named {\n            frame.push_str(SEPARATOR);\n            frame.push_str(&key);\n            frame.push('=');\n            frame.push_str(&value);\n        }\n");
        }
        output.push_str("        frame.push_str(ENDING);\n        frame\n    }\n    pub fn canonical_wire(&self) -> Option<String> { Some(self.encode()) }\n");
    }
}
