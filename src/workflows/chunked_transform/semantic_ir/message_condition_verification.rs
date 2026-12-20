// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Generate positive and negative witnesses from source presence predicates.
//! Wire ordering here comes from the independently sampled bindings.

use super::{Binding, Literal, Predicate, Presence, StructuredSample, structured};
use crate::workflows::message_semantics::Otherwise;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Cases {
    pub valid: Vec<(Vec<String>, Vec<String>)>,
    pub invalid: BTreeSet<Vec<String>>,
}

struct Condition {
    dependent: usize,
    trigger: usize,
    literal: String,
    forbidden: bool,
}

pub(super) fn cases(
    layout: &structured::Layout<'_>,
    samples: &[StructuredSample<'_>],
    fixed: Option<(&str, &str)>,
    signed: bool,
) -> Option<Cases> {
    let at = |id| samples.iter().position(|sample| sample.id == id);
    let fixed = match fixed {
        Some((id, value)) => BTreeMap::from([(at(id)?, value.to_owned())]),
        None => BTreeMap::new(),
    };
    let mut assignments = vec![fixed.clone()];
    let mut conditions = Vec::new();
    for field in &layout.fields {
        let Presence::Conditional { when, otherwise } = field.presence else {
            continue;
        };
        let Predicate::ParameterEquals { parameter, value } = when else {
            return None;
        };
        let trigger = layout.fields.iter().find(|f| f.id == parameter)?;
        if !matches!(trigger.presence, Presence::Required {})
            || !matches!(field.binding, Binding::Key { .. })
        {
            return None;
        }
        let (active, inactive) = witnesses(&trigger.domain, value, signed)?;
        let index = at(trigger.id)?;
        if !fixed.contains_key(&index) {
            for value in [Some(active.clone()), inactive].into_iter().flatten() {
                let mut assignment = fixed.clone();
                assignment.insert(index, value);
                if !assignments.contains(&assignment) {
                    assignments.push(assignment);
                }
            }
        }
        conditions.push(Condition {
            dependent: at(field.id)?,
            trigger: index,
            literal: active,
            forbidden: *otherwise == Otherwise::Forbidden,
        });
    }
    let mut results = Cases::default();
    for assignment in assignments {
        for complete in [true, false] {
            let mut include: Vec<_> = samples
                .iter()
                .enumerate()
                .map(|(i, s)| complete || s.required || assignment.contains_key(&i))
                .collect();
            let mut invert = Vec::new();
            for condition in &conditions {
                let value = assignment
                    .get(&condition.trigger)
                    .unwrap_or(&samples[condition.trigger].wire);
                let active = value == &condition.literal;
                include[condition.dependent] = active || (complete && !condition.forbidden);
                if active || condition.forbidden {
                    invert.push(condition.dependent);
                }
            }
            if fixed.keys().any(|&slot| !include[slot]) {
                continue;
            }
            let tokens = |included: &[bool], canonical: bool| -> Vec<String> {
                samples
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| included[*index])
                    .map(|(index, sample)| {
                        sample.token(assignment.get(&index).unwrap_or(if canonical {
                            &sample.wire
                        } else {
                            &sample.raw
                        }))
                    })
                    .collect()
            };
            let pair = (tokens(&include, false), tokens(&include, true));
            if !results.valid.contains(&pair) {
                results.valid.push(pair);
            }
            for at in invert {
                include[at] = !include[at];
                results.invalid.insert(tokens(&include, false));
                include[at] = !include[at];
            }
        }
    }
    Some(results)
}

fn witnesses(
    domain: &structured::Domain<'_>,
    value: &Literal,
    signed: bool,
) -> Option<(String, Option<String>)> {
    use structured::Domain;
    match (domain, value) {
        (Domain::TextEnum(values), Literal::Text(value)) if values.contains(value) => Some((
            value.clone(),
            values.iter().find(|other| *other != value).cloned(),
        )),
        (Domain::IntegerEnum(values), Literal::Integer(value)) if values.contains(value) => Some((
            value.to_string(),
            values
                .iter()
                .find(|other| *other != value)
                .map(ToString::to_string),
        )),
        (Domain::Integer | Domain::Decimal, Literal::Integer(value)) if signed || *value >= 0 => {
            Some((
                value.to_string(),
                Some(if *value == 0 { "1" } else { "0" }.into()),
            ))
        }
        (Domain::Text, Literal::Text(value)) => Some((
            value.clone(),
            Some(if value == "a" { "b" } else { "a" }.into()),
        )),
        _ => None,
    }
}
