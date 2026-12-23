// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Compare an outgoing payload's admitted layout with explicitly documented counts.

use super::*;
use crate::workflows::message_semantics::{
    Binding, Fact, Finding, Otherwise, Predicate, Presence, ValueType,
};

pub(super) const ISSUE_SUFFIX: &str = ":source_cardinality_issue";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(in super::super) enum Bound {
    Minimum(usize),
    Maximum(usize),
}

pub(super) fn count_heading(label: &str) -> bool {
    let label = label.trim().to_ascii_lowercase();
    count_column(&label)
        || ["minimum ", "maximum "].iter().any(|prefix| {
            label.strip_prefix(prefix).is_some_and(|label| {
                matches!(
                    label,
                    "parameter count" | "field count" | "number of parameters"
                )
            })
        })
}

fn count_column(label: &str) -> bool {
    matches!(
        label,
        "count"
            | "field count"
            | "parameter count"
            | "number of parameters"
            | "no. of parameter(s)"
            | "no. of parameters"
    )
}

pub(in super::super) fn count_cell(header: &str, cell: &str) -> Option<Bound> {
    let header = header.trim().to_ascii_lowercase();
    let cell = cell.trim().to_ascii_lowercase();
    for (word, kind) in [
        ("minimum", Bound::Minimum as fn(usize) -> Bound),
        ("maximum", Bound::Maximum),
    ] {
        let number = if count_column(&header) {
            cell.strip_suffix(&format!("({word})"))
                .map(str::trim_end)
                .or_else(|| cell.strip_prefix(&format!("{word} ")))
        } else if [
            format!("{word} parameter count"),
            format!("{word} field count"),
            format!("{word} number of parameters"),
        ]
        .contains(&header)
        {
            Some(cell.as_str())
        } else {
            None
        };
        if let Some(number) = number {
            return number.parse().ok().map(kind);
        }
    }
    None
}

pub(super) struct Issue {
    pub(super) minimum: Option<usize>,
    pub(super) maximum: Option<usize>,
    pub(super) evidence: BTreeSet<String>,
    reason: String,
}

impl Issue {
    pub(super) fn record(&self, subject: &str) -> Record {
        Record {
            evidence: self.evidence.clone(),
            requires: BTreeSet::from([subject.to_owned()]),
            finding: Finding::Conflicting {
                issue: self.reason.clone(),
            },
        }
    }
}

fn fact<'a>(records: &'a BTreeMap<String, Record>, id: &str) -> Option<&'a Fact> {
    records.get(id)?.finding.supported_fact()
}

/// Compute the exact count envelope for independent equality guards whose
/// triggers have unconditional presence. An absent optional trigger uses its
/// source default. Keep the stored cardinality as the structural envelope for
/// correlated or otherwise unsupported guards.
fn conditional_counts(
    records: &BTreeMap<String, Record>,
    parameters: &BTreeSet<String>,
    mut minimum: usize,
    mut maximum: Option<usize>,
) -> Option<(usize, Option<usize>)> {
    let mut groups = BTreeMap::<&str, Vec<(&Literal, &Otherwise)>>::new();
    for id in parameters {
        let Fact::Parameter { presence, .. } = fact(records, id)? else {
            return None;
        };
        match presence {
            Presence::Conditional {
                when: Predicate::ParameterEquals { parameter, value },
                otherwise,
            } if parameters.contains(parameter) => {
                groups
                    .entry(parameter)
                    .or_default()
                    .push((value, otherwise));
            }
            Presence::Conditional { .. } => return None,
            _ => {}
        }
    }
    for (trigger, guards) in groups {
        let Fact::Parameter {
            binding,
            value,
            presence,
            default,
            ..
        } = fact(records, trigger)?
        else {
            return None;
        };
        let optional = match (binding, presence) {
            (Binding::Position { .. } | Binding::Key { .. }, Presence::Required {}) => false,
            (Binding::Key { .. }, Presence::Optional {}) => true,
            // Optional positions interact with the contiguous prefix rule.
            _ => return None,
        };
        let mut matches = Vec::new();
        for &(value, _) in &guards {
            if !matches.contains(&value) {
                matches.push(value);
            }
        }
        let has_other = match value {
            ValueType::IntegerEnumeration { values } => values.len() > matches.len(),
            ValueType::CanonicalEnumeration { values }
            | ValueType::Enumeration {
                values,
                case_sensitive: true,
            } => values.len() > matches.len(),
            ValueType::Enumeration {
                case_sensitive: false,
                ..
            } => return None,
            _ => true,
        };
        let mut cases = matches
            .into_iter()
            .filter(|literal| value.contains_literal(literal))
            .map(|literal| (Some(literal), usize::from(optional)))
            .collect::<Vec<_>>();
        if has_other {
            cases.push((None, usize::from(optional)));
        }
        if optional {
            cases.push((default.as_ref(), 0));
        }
        let mut attainable_min = usize::MAX;
        let mut attainable_max = 0;
        for (effective, supplied) in cases {
            let required = guards
                .iter()
                .filter(|(value, _)| Some(*value) == effective)
                .count();
            let allowed = guards
                .iter()
                .filter(|(value, otherwise)| {
                    Some(*value) == effective || matches!(otherwise, Otherwise::Optional)
                })
                .count();
            attainable_min = attainable_min.min(supplied + required);
            attainable_max = attainable_max.max(supplied + allowed);
        }
        minimum = minimum.checked_add(attainable_min)?;
        maximum = match maximum {
            Some(max) => Some(
                max.checked_sub(guards.len() + usize::from(optional))?
                    .checked_add(attainable_max)?,
            ),
            None => None,
        };
    }
    Some((minimum, maximum))
}

pub(super) fn check(
    records: &BTreeMap<String, Record>,
    subject: &str,
    bounds: BTreeMap<Bound, BTreeSet<String>>,
) -> Option<Issue> {
    let mut minima = BTreeSet::new();
    let mut maxima = BTreeSet::new();
    for bound in bounds.keys() {
        match *bound {
            Bound::Minimum(count) => minima.insert(count),
            Bound::Maximum(count) => maxima.insert(count),
        };
    }
    let minimum = minima.first().copied();
    let maximum = maxima.first().copied();
    if minimum.is_none() && maximum.is_none() {
        return None;
    }
    let alternatives = fact(records, &format!("{subject}:payload_alternatives"));
    let direct = format!("{subject}:payload_contract");
    let contracts = match alternatives {
        Some(Fact::PayloadAlternatives { variants, .. }) => {
            // Counts printed in different declaration rows can describe individual
            // alternatives. The common envelope can be checked once all are known.
            if minima.len() > 1 || maxima.len() > 1 {
                return None;
            }
            variants
                .iter()
                .map(|variant| variant.contract.as_deref())
                .collect::<Option<Vec<_>>>()?
        }
        _ => vec![direct.as_str()],
    };
    let mut lower = usize::MAX;
    let mut upper = Some(0);
    let mut conservative = false;
    for contract in contracts {
        let Fact::PayloadContract {
            parameters,
            cardinality,
            ..
        } = fact(records, contract)?
        else {
            return None;
        };
        let conditional = parameters.iter().any(|id| {
            matches!(
                fact(records, id),
                Some(Fact::Parameter {
                    presence: Presence::Conditional { .. },
                    ..
                })
            )
        });
        let (mut min, mut max) = match fact(records, cardinality)? {
            Fact::Cardinality {
                minimum, maximum, ..
            } => (*minimum, Some(*maximum)),
            Fact::OpenCardinality { minimum, .. } => (*minimum, None),
            _ => return None,
        };
        if conditional {
            if alternatives.is_none()
                && let Some(bounds) = conditional_counts(records, parameters, min, max)
            {
                (min, max) = bounds;
            } else {
                conservative = true;
            }
        }
        lower = lower.min(min);
        upper = upper.zip(max).map(|(previous, max)| previous.max(max));
    }
    let contradictory_source = minima.len() > 1
        || maxima.len() > 1
        || minimum.zip(maximum).is_some_and(|(min, max)| min > max);
    let disagree = if conservative {
        // The stored lower count counts unconditional requirements only. An
        // equality guard can further restrict the attainable payload counts.
        minimum.is_some_and(|count| count < lower || upper.is_some_and(|max| count > max))
            || maximum.is_some_and(|count| count < lower || upper.is_some_and(|max| count > max))
    } else {
        minimum.is_some_and(|count| count != lower)
            || maximum.is_some_and(|count| upper != Some(count))
    };
    (contradictory_source || disagree).then(|| Issue {
        minimum: (!contradictory_source).then_some(minimum).flatten(),
        maximum: (!contradictory_source).then_some(maximum).flatten(),
        evidence: bounds.into_values().flatten().collect(),
        reason: if contradictory_source {
            format!("Original payload counts conflict (minimum {minima:?}, maximum {maxima:?})")
        } else {
            format!("Outgoing payload count disagrees with source (declared minimum {minimum:?}, maximum {maximum:?}; admitted minimum {lower}, maximum {upper:?})")
        },
    })
}

pub(super) fn require_fields(
    prior: &FormalizationReview,
    subject: &str,
    fields: &BTreeSet<String>,
    issue: &Issue,
) -> Option<FormalizationReview> {
    let expected = issue.minimum?;
    let contract = format!("{subject}:payload_contract");
    let Fact::PayloadContract {
        parameters,
        cardinality,
        ..
    } = fact(&prior.records, &contract)?
    else {
        return None;
    };
    if fields.is_empty()
        || !fields.is_subset(parameters)
        || prior.records[&contract].finding.is_reviewed()
    {
        return None;
    }
    let mut candidate = prior.clone();
    let count = candidate.records.get_mut(cardinality)?;
    let (minimum, maximum) = match &mut count.finding {
        Finding::ModelSupported {
            fact: Fact::Cardinality {
                minimum, maximum, ..
            },
        } => (minimum, Some(*maximum)),
        Finding::ModelSupported {
            fact: Fact::OpenCardinality { minimum, .. },
        } => (minimum, None),
        _ => return None,
    };
    if minimum.checked_add(fields.len()) != Some(expected)
        || issue.maximum.is_some_and(|bound| maximum != Some(bound))
    {
        return None;
    }
    *minimum = expected;
    let operative = candidate
        .records
        .get(&format!("{subject}:operative"))?
        .evidence
        .clone();
    for id in fields {
        let record = candidate.records.get_mut(id)?;
        let Finding::ModelSupported {
            fact:
                Fact::Parameter {
                    binding,
                    presence,
                    default: None,
                    ..
                },
        } = &mut record.finding
        else {
            return None;
        };
        if !matches!(presence, Presence::Optional {})
            || matches!(binding, Binding::IndexedKey { .. })
        {
            return None;
        }
        *presence = Presence::Required {};
        record.evidence.extend(operative.iter().cloned());
    }
    let (_, _, proof) = message_formalization::payload_parts(&candidate.records)?;
    candidate.records.get_mut(&contract)?.evidence = proof;
    Some(candidate)
}

pub(super) fn revise_key_presence(
    prior: &FormalizationReview,
    subject: &str,
    name: &str,
    optional: bool,
    evidence: &BTreeSet<String>,
) -> Option<(String, FormalizationReview)> {
    if prior
        .records
        .contains_key(&format!("{subject}:payload_alternatives"))
    {
        return None;
    }
    let mut fields = prior.records.iter().filter(|(_, field)| {
        matches!(field.finding.supported_fact(),
            Some(Fact::Parameter { message, binding: Binding::Key { name: key, .. }, .. }) if message == subject && key == name)
    });
    let (id, _) = fields.next().filter(|_| fields.next().is_none())?;
    let mut candidate = prior.clone();
    let field = candidate.records.get_mut(id)?;
    let Finding::ModelSupported {
        fact: Fact::Parameter {
            presence, default, ..
        },
    } = &mut field.finding
    else {
        return None;
    };
    match (optional, &presence) {
        (true, Presence::Required {}) => *presence = Presence::Optional {},
        (false, Presence::Optional {}) if default.is_none() => *presence = Presence::Required {},
        _ => return None,
    }
    field.evidence.extend(evidence.iter().cloned());
    let contract = format!("{subject}:payload_contract");
    if let Some(record) = candidate.records.get(&contract) {
        let Finding::ModelSupported {
            fact:
                Fact::PayloadContract {
                    parameters,
                    cardinality,
                    ..
                },
        } = &record.finding
        else {
            return None;
        };
        if !parameters.contains(id) {
            return None;
        }
        let count = candidate.records.get_mut(&cardinality.clone())?;
        let Finding::ModelSupported {
            fact: Fact::Cardinality { minimum, .. } | Fact::OpenCardinality { minimum, .. },
        } = &mut count.finding
        else {
            return None;
        };
        *minimum = if optional {
            minimum.checked_sub(1)?
        } else {
            minimum.checked_add(1)?
        };
        count.evidence.extend(evidence.iter().cloned());
        let (_, _, proof) = message_formalization::payload_parts(&candidate.records)?;
        candidate.records.get_mut(&contract)?.evidence = proof;
    }
    Some((id.clone(), candidate))
}

/// Independent counterexamples for a disputed two-key layout. Hypothetical
/// wire tokens only exercise already admitted domains; they establish no defaults.
/// Recognize a single assignment whose complete, labelled alternatives are also
/// enumerated in its description. A disjunction between keys cannot match.
fn labelled_value_choice(
    partition: &serde_json::Value,
    primary: &str,
    separator: &str,
    values: &[String],
) -> Option<serde_json::Value> {
    let description = partition["descriptions"]["before"].as_str()?.trim_end();
    let (definition, literals) = description.strip_suffix('}')?.rsplit_once('{')?;
    if !definition.contains(&format!("({primary})")) {
        return None;
    }
    let domain: BTreeSet<_> = values.iter().map(String::as_str).collect();
    if literals.split(',').map(str::trim).collect::<BTreeSet<_>>() != domain {
        return None;
    }
    let wire = partition["wire_list"]["before"].as_str()?.trim();
    let rhs = wire
        .strip_prefix(primary)?
        .trim_start()
        .strip_prefix(separator)?
        .trim();
    let arms = labelled_literals(rhs, &domain)?;
    Some(serde_json::json!({
        "original_columns":partition, "key":primary, "separator":separator,
        "right_hand_side":rhs, "literal_to_printed_meaning":arms,
    }))
}

/// Read explicit literal (meaning) alternatives. Only an exhaustive match
/// against an independently established, case-sensitive domain is admissible.
pub(super) fn labelled_literals(
    rhs: &str,
    domain: &BTreeSet<&str>,
) -> Option<BTreeMap<String, String>> {
    let mut arms = BTreeMap::new();
    let mut rest = rhs.strip_prefix("where").unwrap_or(rhs).trim();
    loop {
        let (literal, tail) = rest.split_once('(')?;
        let (meaning, tail) = tail.split_once(')')?;
        let (literal, meaning) = (literal.trim(), meaning.trim());
        if !domain.contains(literal)
            || meaning.is_empty()
            || meaning.len() > 80
            || !meaning
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
            || arms
                .insert(literal.to_owned(), meaning.to_owned())
                .is_some()
        {
            return None;
        }
        if tail.trim().is_empty() {
            break;
        }
        rest = tail.trim_start().strip_prefix("or")?.trim_start();
    }
    (arms.len() == domain.len()).then_some(arms)
}

pub(super) struct PresenceCases {
    pub(super) labelled_choice: Option<serde_json::Value>,
    pub(super) context: String,
    valid: BTreeSet<usize>,
    invalid: BTreeSet<usize>,
}

impl PresenceCases {
    pub(super) fn for_disputed_choice(
        records: &BTreeMap<String, Record>,
        subject: &str,
        primary: &BTreeSet<String>,
        optional: &BTreeSet<String>,
        partition: &serde_json::Value,
    ) -> Option<Self> {
        if primary.len() != 1 || optional.len() != 1 {
            return None;
        }
        let (primary, optional) = (primary.first()?, optional.first()?);
        let mut fields = BTreeMap::new();
        for r in records.values() {
            if let Some(Fact::Parameter {
                message,
                binding: Binding::Key { name, separator },
                value,
                ..
            }) = r.finding.supported_fact()
                && message == subject
                && fields.insert(name, (separator, value)).is_some()
            {
                return None;
            }
        }
        let (&(sep, type_), &(optional_sep, optional_type)) =
            (fields.get(primary)?, fields.get(optional)?);
        let values: Vec<String> = match type_ {
            ValueType::IntegerEnumeration { values } => {
                values.iter().map(ToString::to_string).collect()
            }
            ValueType::CanonicalEnumeration { values } => values.iter().cloned().collect(),
            _ => return None,
        };
        if !(2..=4).contains(&values.len()) {
            return None;
        }
        let optional_value = match optional_type {
            ValueType::LogicalDecimal {} | ValueType::LogicalInteger {} => "1".into(),
            ValueType::CanonicalEnumeration { values } => values.first()?.clone(),
            ValueType::IntegerEnumeration { values } => values.first()?.to_string(),
            _ => return None,
        };
        let other = format!("{optional}{optional_sep}{optional_value}");
        let mut cases = vec![vec![other.clone()], vec![]];
        for value in &values {
            let field = format!("{primary}{sep}{value}");
            cases.push(vec![field.clone()]);
            cases.push(vec![field, other.clone()]);
        }
        cases.sort();
        let mut valid = BTreeSet::new();
        let mut invalid = BTreeSet::new();
        let inputs = cases
            .iter()
            .enumerate()
            .map(|(i, keys)| {
                let id = i + 1;
                if keys.iter().any(|k| k != &other) {
                    valid.insert(id);
                } else {
                    invalid.insert(id);
                }
                serde_json::json!({"id":id,"supplied_wire_fields":keys})
            })
            .collect::<Vec<_>>();
        let context = serde_json::json!({"original_columns":partition,"declared_minimum":1,
            "source_review_in_dispute":"choice among different keys",
            "hypothetical_outgoing_payloads":inputs})
        .to_string();
        Some(Self {
            labelled_choice: labelled_value_choice(partition, primary, sep, &values),
            context,
            valid,
            invalid,
        })
    }

    pub(super) fn assess(&self, reply: &str) -> Result<(), &'static str> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Decision {
            choice_role: String,
            valid: Vec<usize>,
            invalid: Vec<usize>,
            uncertain: Vec<usize>,
        }
        let decision: Decision = parse_stage_response(reply)?;
        if decision.choice_role != "values_of_one_field" {
            return Err("key_choice_not_resolved_by_counterexamples");
        }
        if !decision.uncertain.is_empty()
            || decision.valid.len() != self.valid.len()
            || decision.invalid.len() != self.invalid.len()
            || decision.valid.into_iter().collect::<BTreeSet<_>>() != self.valid
            || decision.invalid.into_iter().collect::<BTreeSet<_>>() != self.invalid
        {
            return Err("outgoing_presence_counterexamples_disagree");
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../../tests/workflows/message_payload_cardinality_test.rs"]
mod tests;
