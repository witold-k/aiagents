// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Emit typed fields and field-specific parser branches from an admitted text layout.

use super::*;
use std::fmt::Write as _;

fn field_name(value: &str) -> String {
    let mut name = String::new();
    let mut separator = false;
    for character in value.chars() {
        if character.is_ascii_alphanumeric() {
            if separator && !name.is_empty() {
                name.push('_');
            }
            name.push(character.to_ascii_lowercase());
            separator = false;
        } else {
            separator = true;
        }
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
        "from_fields",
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

struct Member<'a> {
    field: &'a FieldSpec<'a>,
    name: String,
    ty: String,
}

impl Member<'_> {
    fn indexed(&self) -> bool {
        matches!(self.field.binding, Binding::IndexedKey { .. })
    }

    fn required(&self) -> bool {
        matches!(self.field.presence, Presence::Required {})
    }

    fn collection(&self) -> String {
        format!("std::collections::BTreeMap<Integer, {}>", self.ty)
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

    fn enum_type(&self, output: &mut String) {
        let literals: Vec<String> = match self.field.domain {
            Domain::TextEnum(values) => values.iter().cloned().collect(),
            Domain::IntegerEnum(values) => values.iter().map(i64::to_string).collect(),
            _ => return,
        };
        let mut used = BTreeSet::new();
        let variants = literals
            .iter()
            .map(|literal| {
                let name = if let Domain::IntegerEnum(_) = self.field.domain {
                    literal.strip_prefix('-').map_or_else(
                        || format!("Value{literal}"),
                        |number| format!("Negative{number}"),
                    )
                } else {
                    type_name(literal)
                };
                (unique_name(name, &mut used), literal)
            })
            .collect::<Vec<_>>();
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

impl Layout<'_> {
    pub(in super::super) fn member_names(&self) -> Vec<String> {
        let mut names = BTreeSet::new();
        self.fields
            .iter()
            .map(|field| {
                let name = match field.binding {
                    Binding::Position { index } => {
                        let label = field.id.rsplit(':').next().unwrap_or_default();
                        if label.starts_with(|character: char| character.is_ascii_alphabetic())
                            && !label.starts_with("field_")
                        {
                            member_name(label)
                        } else {
                            format!("field_{}", index + 1)
                        }
                    }
                    Binding::Key { name, .. } => member_name(name),
                    Binding::IndexedKey { prefix, .. } => member_name(prefix),
                    Binding::Payload {} => unreachable!("excluded whole-field binding"),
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

    pub(super) fn write_type(
        &self,
        output: &mut String,
        message: &str,
        keyed_only: bool,
        tolerates_short: bool,
    ) -> Result<(), String> {
        let mut types = BTreeSet::new();
        let members = self
            .fields
            .iter()
            .zip(self.member_names())
            .map(|(field, name)| {
                let ty = match field.domain {
                    Domain::Integer => "Integer".into(),
                    Domain::Decimal => "Decimal".into(),
                    Domain::Text => "Box<str>".into(),
                    Domain::IntegerEnum(_) | Domain::TextEnum(_) => {
                        unique_name(format!("{message}{}Value", type_name(&name)), &mut types)
                    }
                };
                Member { field, name, ty }
            })
            .collect::<Vec<_>>();
        for member in &members {
            member.enum_type(output);
        }

        writeln!(
            output,
            "#[derive(Clone, Debug, Eq, PartialEq)]\npub struct {message} {{"
        )
        .unwrap();
        for member in &members {
            let ty = if member.indexed() {
                member.collection()
            } else {
                format!("Option<{}>", member.ty)
            };
            writeln!(output, "    {}: {ty},", member.name).unwrap();
        }
        writeln!(output, "}}\nimpl {message} {{\n    /// Constructs a complete outgoing message and checks its wire constraints.").unwrap();
        if members.len() > 7 {
            output.push_str("    #[allow(clippy::too_many_arguments)]\n");
        }
        output.push_str("    pub fn new(");
        for member in &members {
            let ty = if member.indexed() {
                member.collection()
            } else if member.required() {
                member.ty.clone()
            } else {
                format!("Option<{}>", member.ty)
            };
            write!(output, "{}: {ty},", member.name).unwrap();
        }
        output.push_str(") -> Result<Self, ParseError> {\n        let message = Self {\n");
        for member in &members {
            let name = &member.name;
            if member.required() && !member.indexed() {
                writeln!(output, "            {name}: Some({name}),").unwrap();
            } else {
                writeln!(output, "            {name},").unwrap();
            }
        }
        output.push_str(
            "        };\n        message.validate(false)?;\n        Ok(message)\n    }\n",
        );

        for member in &members {
            let Member { field, name, ty } = member;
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
                if member.required() && !tolerates_short {
                    writeln!(output, "    pub fn {name}(&self) -> &{ty} {{ self.{name}.{borrow}().expect(\"validated required field\") }}").unwrap();
                } else {
                    writeln!(
                        output,
                        "    pub fn {name}(&self) -> Option<&{ty}> {{ self.{name}.{borrow}() }}"
                    )
                    .unwrap();
                }
            }
            if let Some(default) = &field.default {
                let parse = member.parse(&format!("{default:?}"));
                let supplied =
                    if matches!(field.domain, Domain::IntegerEnum(_) | Domain::TextEnum(_)) {
                        format!("self.{name}")
                    } else {
                        format!("self.{name}.clone()")
                    };
                writeln!(output, "    /// Returns the supplied value or its specified omission default.\n    pub fn effective_{name}(&self) -> Option<{ty}> {{ {supplied}.or_else(|| {parse}.ok()) }}").unwrap();
            }
        }

        output.push_str("    /// Reads unframed fields using the outgoing grammar.\n    pub fn from_fields<'a>(fields: impl IntoIterator<Item = &'a str>) -> Result<Self, ParseError> { Self::read(fields, false, false) }\n");
        Self::write_reader(output, &members, self.positional, keyed_only);
        Self::write_validate(output, &members)?;
        Self::write_encoder(output, &members);
        output.push_str("}\n");
        Ok(())
    }

    fn write_reader(
        output: &mut String,
        members: &[Member<'_>],
        positional: usize,
        keyed_only: bool,
    ) {
        let mutable = if members.is_empty() { "" } else { "mut " };
        writeln!(output, "    fn read<'a>(fields: impl IntoIterator<Item = &'a str>, allow_short: bool, ignore_tail: bool) -> Result<Self, ParseError> {{\n        let {mutable}message = Self {{").unwrap();
        for member in members {
            let initial = if member.indexed() {
                "std::collections::BTreeMap::new()"
            } else {
                "None"
            };
            writeln!(output, "            {}: {initial},", member.name).unwrap();
        }
        output.push_str("        };\n");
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
                        writeln!(output, "                if key == {key:?} {{\n                    if message.{name}.is_some() {{ return Err(ParseError::UnexpectedTrailingFields); }}\n                    message.{name} = Some({parse}?);\n                    continue;\n                }}").unwrap();
                    }
                    Binding::IndexedKey { prefix, domain, .. } => {
                        let IndexDomain { minimum, maximum } = domain;
                        writeln!(output, "                if let Some(index) = index_value(key, {prefix:?}, {minimum}, {maximum:?}) {{\n                    if message.{name}.insert(index?, {parse}?).is_some() {{ return Err(ParseError::UnexpectedTrailingFields); }}\n                    continue;\n                }}").unwrap();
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
                    Binding::IndexedKey { prefix, domain, .. } => format!(
                        "index_value(token, {prefix:?}, {}, {:?}).is_some()",
                        domain.minimum, domain.maximum
                    ),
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
                    "                {index} => message.{} = Some({}?),",
                    member.name,
                    member.parse("token")
                )
                .unwrap();
            }
            output.push_str("                _ if ignore_tail => continue,\n                _ => return Err(ParseError::UnexpectedTrailingFields),\n            }\n            position += 1;\n");
        } else {
            output.push_str("            if !ignore_tail { return Err(ParseError::UnexpectedTrailingFields); }\n");
        }
        output.push_str(
            "        }\n        message.validate(allow_short)?;\n        Ok(message)\n    }\n",
        );
    }

    fn write_validate(output: &mut String, members: &[Member<'_>]) -> Result<(), String> {
        let has_required = members.iter().any(Member::required);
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
            if member.required() {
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
                let selector = &trigger.name;
                let actual = if trigger.field.default.is_some() {
                    format!("self.effective_{selector}().as_ref()")
                } else {
                    format!("self.{selector}.as_ref()")
                };
                let expected = match value {
                    Literal::Text(value) => value.clone(),
                    Literal::Integer(value) => value.to_string(),
                    _ => return Err("Unsupported condition literal".into()),
                };
                let comparison = trigger.wire("value");
                writeln!(output, "        let matched = {actual}.is_some_and(|value| {comparison} == {expected:?});\n        if matched && self.{name}.is_none() {{ return Err(ParseError::MissingValue); }}").unwrap();
                if *otherwise == Otherwise::Forbidden {
                    writeln!(output, "        if !matched && self.{name}.is_some() {{ return Err(ParseError::InvalidValue); }}").unwrap();
                }
            }
            if matches!(member.field.binding, Binding::Position { .. }) && index > 0 {
                let previous = &members[index - 1].name;
                writeln!(output, "        if self.{previous}.is_none() && self.{name}.is_some() {{ return Err(ParseError::MissingValue); }}").unwrap();
            }
            if let Binding::IndexedKey { prefix, domain, .. } = member.field.binding {
                writeln!(output, "        for (index, value) in &self.{name} {{\n            index_value(&format!({:?}, index.as_str()), {prefix:?}, {}, {:?}).ok_or(ParseError::InvalidValue)??;\n            {}?;\n        }}", format!("{prefix}{{}}"), domain.minimum, domain.maximum, member.parse(&member.wire("value"))).unwrap();
            } else if matches!(
                member.field.domain,
                Domain::Integer | Domain::Decimal | Domain::Text
            ) {
                writeln!(
                    output,
                    "        if let Some(value) = &self.{name} {{ {}?; }}",
                    member.parse(&member.wire("value"))
                )
                .unwrap();
            }
        }
        output.push_str("        Ok(())\n    }\n");
        Ok(())
    }

    fn write_encoder(output: &mut String, members: &[Member<'_>]) {
        output.push_str("    /// Serializes a complete message using canonical wire spelling.\n    pub fn canonical_wire(&self) -> Option<String> {\n        self.validate(false).ok()?;\n        let mut frame = SELECTOR.to_string();\n");
        let named = members
            .iter()
            .any(|member| !matches!(member.field.binding, Binding::Position { .. }));
        if named {
            output.push_str("        let mut named = Vec::new();\n");
        }
        for member in members {
            let name = &member.name;
            let wire = member.wire("value");
            match member.field.binding {
                Binding::Position { .. } => writeln!(output, "        if let Some(value) = &self.{name} {{\n            frame.push_str(SEPARATOR);\n            frame.push_str({wire});\n        }}").unwrap(),
                Binding::Key { name: key, .. } => writeln!(output, "        if let Some(value) = &self.{name} {{ named.push(({key:?}.to_owned(), ({wire}).to_string())); }}").unwrap(),
                Binding::IndexedKey { prefix, .. } => writeln!(output, "        for (index, value) in &self.{name} {{ named.push((format!({:?}, index.as_str()), ({wire}).to_string())); }}", format!("{prefix}{{}}")).unwrap(),
                _ => unreachable!("excluded whole-field binding"),
            }
        }
        if named {
            output.push_str("        named.sort_unstable_by(|left, right| left.0.cmp(&right.0));\n        if named.windows(2).any(|pair| pair[0].0 == pair[1].0) { return None; }\n        for (key, value) in named {\n            frame.push_str(SEPARATOR);\n            frame.push_str(&key);\n            frame.push('=');\n            frame.push_str(&value);\n        }\n");
        }
        output.push_str("        frame.push_str(ENDING);\n        Some(frame)\n    }\n");
    }
}
