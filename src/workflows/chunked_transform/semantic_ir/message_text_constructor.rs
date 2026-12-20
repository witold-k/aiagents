// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Lower finite, source-exclusive conditional fields to typed constructor arguments.

use super::{Binding, Literal, Member, Otherwise, Predicate, Presence, unique_name};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

pub(in super::super::super) struct Arm {
    pub variant: String,
    pub literal: String,
    pub fields: Vec<usize>,
}

pub(in super::super::super) struct Choice {
    pub ty: String,
    pub arms: Vec<Arm>,
    fields: Vec<usize>,
}

pub(in super::super::super) struct Constructor {
    pub inputs: Vec<(usize, String)>,
    pub choices: BTreeMap<usize, Choice>,
}

impl Constructor {
    pub(in super::super::super) fn for_members(message: &str, members: &[Member<'_>]) -> Self {
        let mut choices = BTreeMap::new();
        let mut types = members.iter().map(|member| member.ty.clone()).collect();
        let mut grouped = BTreeSet::new();
        for (index, selector) in members.iter().enumerate() {
            if !selector.direct(false) {
                continue;
            }
            let variants = selector.variants();
            if variants.is_empty() {
                continue;
            }
            let mut fields_by_literal = BTreeMap::<String, Vec<usize>>::new();
            for (at, dependent) in members.iter().enumerate() {
                if let Presence::Conditional {
                    when: Predicate::ParameterEquals { parameter, value },
                    otherwise: Otherwise::Forbidden,
                } = dependent.field.presence
                    && parameter == selector.field.id
                    && matches!(dependent.field.binding, Binding::Key { .. })
                {
                    let literal = match value {
                        Literal::Text(text) => text.clone(),
                        Literal::Integer(value) => value.to_string(),
                        Literal::Boolean(_) => continue,
                    };
                    fields_by_literal.entry(literal).or_default().push(at);
                }
            }
            if fields_by_literal.is_empty() {
                continue;
            }
            let mut fields: Vec<_> = fields_by_literal.values().flatten().copied().collect();
            fields.sort_unstable();
            let arms = variants
                .into_iter()
                .map(|(variant, literal)| Arm {
                    fields: fields_by_literal.remove(&literal).unwrap_or_default(),
                    variant,
                    literal,
                })
                .collect();
            // The ordinary validated constructor also supports conditions outside
            // this finite shape. Only replace its inputs for an exhaustive choice.
            if fields_by_literal.is_empty() {
                grouped.extend(fields.iter().copied());
                let owner = if message == "Message" { "" } else { message };
                let ty = unique_name(format!("{owner}{}Selection", selector.ty), &mut types);
                choices.insert(index, Choice { ty, arms, fields });
            }
        }
        let inputs = members
            .iter()
            .enumerate()
            .filter(|(index, _)| !grouped.contains(index))
            .map(|(index, member)| {
                (
                    index,
                    choices
                        .get(&index)
                        .map_or_else(|| member.storage_type(false), |choice| choice.ty.clone()),
                )
            })
            .collect();
        Self { inputs, choices }
    }

    pub(super) fn write_types(&self, out: &mut String, members: &[Member<'_>]) {
        for (&index, choice) in &self.choices {
            writeln!(out, "/// Values allowed together by the presence rules on {}.\n#[derive(Clone, Debug, Eq, PartialEq)]\npub enum {} {{", members[index].name, choice.ty).unwrap();
            for arm in &choice.arms {
                writeln!(
                    out,
                    "    #[doc = {:?}]",
                    format!("Wire value: {}", arm.literal)
                )
                .unwrap();
                if arm.fields.is_empty() {
                    writeln!(out, "    {},", arm.variant).unwrap();
                } else {
                    writeln!(out, "    {} {{", arm.variant).unwrap();
                    for &at in &arm.fields {
                        writeln!(out, "        {}: {},", members[at].name, members[at].ty).unwrap();
                    }
                    out.push_str("    },\n");
                }
            }
            out.push_str("}\n");
        }
    }

    pub(super) fn write_bindings(&self, out: &mut String, members: &[Member<'_>]) {
        for (&index, choice) in &self.choices {
            let selector = &members[index];
            let mut targets = vec![selector.name.as_str()];
            targets.extend(choice.fields.iter().map(|&at| members[at].name.as_str()));
            writeln!(
                out,
                "        let ({}) = match {} {{",
                targets.join(", "),
                selector.name
            )
            .unwrap();
            for arm in &choice.arms {
                let pattern = if arm.fields.is_empty() {
                    String::new()
                } else {
                    let names: Vec<_> = arm
                        .fields
                        .iter()
                        .map(|&at| members[at].name.as_str())
                        .collect();
                    format!(" {{ {} }}", names.join(", "))
                };
                let mut values = vec![format!("{}::{}", selector.ty, arm.variant)];
                values.extend(choice.fields.iter().map(|at| {
                    if arm.fields.contains(at) {
                        format!("Some({})", members[*at].name)
                    } else {
                        "None".into()
                    }
                }));
                writeln!(
                    out,
                    "            {}::{}{pattern} => ({}),",
                    choice.ty,
                    arm.variant,
                    values.join(", ")
                )
                .unwrap();
            }
            out.push_str("        };\n");
        }
    }
}
