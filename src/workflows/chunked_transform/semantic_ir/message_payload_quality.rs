// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Source-grounded checks that can reopen previously accepted payload metadata.

use super::*;
use crate::workflows::message_semantics::{Binding, Fact, Finding, Presence, ValueType};

pub(super) const UNIT_ISSUE: &str = ":source_unit_issue";
pub(super) const TIME_QUANTITY: &str = ":source_time_quantity";

/// Detect a previously admitted pair of integer literals which omits the
/// interior of an explicitly declared inclusive interval for the same key.
pub(super) fn endpoint_only_domain(
    quote: &str,
    key: &str,
    value: &ValueType,
) -> Option<(i64, i64)> {
    let ValueType::IntegerEnumeration { values } = value else {
        return None;
    };
    if values.len() != 2 {
        return None;
    }
    let (text, _) = crate::utils::stringutils::decoded_entity_view(quote);
    let normative = text
        .split_once("Example:")
        .map_or(text.as_str(), |(before, _)| before);
    for (at, _) in normative.match_indices('=') {
        if message_formalization::assigned_key(normative, at) != Some(key) {
            continue;
        }
        let Some((inside, _)) = normative[at + 1..]
            .trim_start()
            .strip_prefix('<')
            .and_then(|tail| tail.split_once('>'))
        else {
            continue;
        };
        let parts: Vec<_> = inside.split_whitespace().collect();
        let [kind, low, "to", high] = parts.as_slice() else {
            continue;
        };
        if !["integer", "int"]
            .iter()
            .any(|name| name.eq_ignore_ascii_case(kind))
        {
            continue;
        }
        let (Ok(low), Ok(high)) = (low.parse::<i64>(), high.parse::<i64>()) else {
            continue;
        };
        if low.checked_add(1).is_some_and(|inside| inside < high)
            && values.contains(&low)
            && values.contains(&high)
        {
            return Some((low, high));
        }
    }
    None
}

pub(super) struct TimeWitness {
    pub(super) count: usize,
    pub(super) unit: Option<&'static str>,
    pub(super) epoch_based: bool,
    pub(super) source_reference: Option<String>,
    pub(super) evidence: BTreeSet<String>,
}

impl TimeWitness {
    pub(super) fn records(
        &self,
        records: &BTreeMap<String, Record>,
        subject: &str,
    ) -> BTreeMap<String, Record> {
        decimal_positions(records, subject, self.count)
            .map(|(id, _)| {
                (
                    format!("{id}{TIME_QUANTITY}"),
                    Record {
                        evidence: self.evidence.clone(),
                        requires: BTreeSet::from([id.to_owned()]),
                        finding: Finding::Structural {
                            fact: Fact::TimeQuantity {
                                parameter: id.to_owned(),
                                epoch_based: self.epoch_based,
                                source_reference: self.source_reference.clone(),
                            },
                        },
                    },
                )
            })
            .collect()
    }
}

pub(super) struct UnitConflict<'a> {
    pub(super) fields: BTreeSet<&'a str>,
    pub(super) evidence: BTreeSet<String>,
    pub(super) documented_unit: Option<&'static str>,
    pub(super) epoch_based: bool,
}

impl UnitConflict<'_> {
    pub(super) fn record(&self, subject: String) -> Record {
        Record {
            evidence: self.evidence.clone(),
            requires: BTreeSet::from([subject]),
            finding: Finding::Unknown {
                issue: format!(
                    "Source describes the quantities as times but these fields have angular units: {:?}",
                    self.fields
                ),
            },
        }
    }

    pub(super) fn correction(&self, prior: &FormalizationReview) -> Option<FormalizationReview> {
        let mut candidate = prior.clone();
        for id in &self.fields {
            let field = candidate.records.get_mut(*id)?;
            let Finding::ModelSupported {
                fact: Fact::Parameter { unit, .. },
            } = &mut field.finding
            else {
                return None;
            };
            *unit = self.documented_unit.map(str::to_owned);
            field.evidence.extend(self.evidence.iter().cloned());
        }
        // A partial review can carry supported parameters without an envelope.
        // Refresh the existing envelope's evidence only when one is present.
        if candidate.records.values().any(|record| {
            matches!(
                record.finding.supported_fact(),
                Some(Fact::PayloadContract { .. })
            )
        }) {
            let (_, _, proof) = message_formalization::payload_parts(&candidate.records)?;
            let contract = candidate.records.values_mut().find(|record| {
                matches!(
                    record.finding.supported_fact(),
                    Some(Fact::PayloadContract { .. })
                )
            })?;
            if !matches!(contract.finding, Finding::ModelSupported { .. }) {
                return None;
            }
            contract.evidence = proof;
        }
        Some(candidate)
    }
}

pub(super) fn restore_positional_default(
    prior: &FormalizationReview,
    subject: &str,
    position: usize,
    value: &Literal,
    evidence: &BTreeSet<String>,
) -> Option<(String, FormalizationReview)> {
    let mut fields = prior.records.iter().filter(|(_, field)| {
        matches!(
            field.finding.supported_fact(),
            Some(Fact::Parameter { message, binding: Binding::Position { index }, .. })
                if message == subject && *index == position
        )
    });
    let (id, _) = fields.next().filter(|_| fields.next().is_none())?;
    let mut candidate = prior.clone();
    let field = candidate.records.get_mut(id)?;
    let Finding::ModelSupported {
        fact:
            Fact::Parameter {
                value: domain,
                presence,
                default,
                ..
            },
    } = &mut field.finding
    else {
        return None;
    };
    if !domain.contains_literal(value)
        || matches!(presence, Presence::Conditional { .. })
        || (matches!(presence, Presence::Optional {}) && default.as_ref() == Some(value))
    {
        return None;
    }
    let was_required = matches!(presence, Presence::Required {});
    *presence = Presence::Optional {};
    *default = Some(value.clone());
    field.evidence.extend(evidence.iter().cloned());
    let contract = format!("{subject}:payload_contract");
    if let Some(record) = candidate.records.get(&contract) {
        if record.finding.is_reviewed() {
            return None;
        }
        let Fact::PayloadContract { cardinality, .. } = record.finding.supported_fact()? else {
            return None;
        };
        if was_required {
            let count = candidate.records.get_mut(&cardinality.clone())?;
            let Finding::ModelSupported {
                fact: Fact::Cardinality { minimum, .. },
            } = &mut count.finding
            else {
                return None;
            };
            *minimum = minimum.checked_sub(1)?;
            count.evidence.extend(evidence.iter().cloned());
        }
        let (_, _, proof) = message_formalization::payload_parts(&candidate.records)?;
        candidate.records.get_mut(&contract)?.evidence = proof;
    }
    Some((id.clone(), candidate))
}

pub(super) fn represents_domain(value: &ValueType, source: &BTreeSet<&str>) -> bool {
    match value {
        ValueType::CanonicalEnumeration { values } | ValueType::Enumeration { values, .. } => {
            values.iter().map(String::as_str).eq(source.iter().copied())
        }
        ValueType::IntegerEnumeration { values } => numeric_domain(source).as_ref() == Some(values),
        _ => false,
    }
}

fn numeric_domain(source: &BTreeSet<&str>) -> Option<BTreeSet<i64>> {
    source
        .iter()
        .map(|literal| {
            let value: i64 = literal.parse().ok()?;
            (value.to_string() == *literal).then_some(value)
        })
        .collect()
}

pub(super) fn restore_named_domain(
    prior: &FormalizationReview,
    subject: &str,
    key: &str,
    source: &BTreeSet<&str>,
    evidence: &BTreeSet<String>,
) -> Option<(String, FormalizationReview)> {
    if prior
        .records
        .contains_key(&format!("{subject}:payload_alternatives"))
    {
        return None;
    }
    let mut fields = prior.records.iter().filter(|(_, field)| {
        matches!(
            field.finding.supported_fact(),
            Some(Fact::Parameter { message, binding: Binding::Key { name, .. }, .. })
                if message == subject && name == key
        )
    });
    let (id, _) = fields.next().filter(|_| fields.next().is_none())?;
    let mut candidate = prior.clone();
    let field = candidate.records.get_mut(id)?;
    let Finding::ModelSupported {
        fact: Fact::Parameter { value, default, .. },
    } = &mut field.finding
    else {
        return None;
    };
    if represents_domain(value, source) {
        return None;
    }
    let values = || source.iter().map(|literal| (*literal).to_owned()).collect();
    let domain = match value {
        ValueType::LogicalText {} | ValueType::CanonicalEnumeration { .. } => {
            ValueType::CanonicalEnumeration { values: values() }
        }
        ValueType::Enumeration { case_sensitive, .. } => ValueType::Enumeration {
            values: values(),
            case_sensitive: *case_sensitive,
        },
        ValueType::LogicalInteger {} | ValueType::IntegerEnumeration { .. } => {
            ValueType::IntegerEnumeration {
                values: numeric_domain(source)?,
            }
        }
        _ => return None,
    };
    if default
        .as_ref()
        .is_some_and(|literal| !domain.contains_literal(literal))
    {
        return None;
    }
    *value = domain;
    field.evidence.extend(evidence.iter().cloned());
    let contract = format!("{subject}:payload_contract");
    if let Some(record) = candidate.records.get(&contract) {
        if record.finding.is_reviewed() {
            return None;
        }
        let (_, _, proof) = message_formalization::payload_parts(&candidate.records)?;
        candidate.records.get_mut(&contract)?.evidence = proof;
    }
    Some((id.clone(), candidate))
}

pub(super) struct TimeDescription<'a> {
    pub(super) count: usize,
    pub(super) unit: Option<&'static str>,
    pub(super) epoch_based: bool,
    pub(super) source_reference: Option<&'a str>,
}

/// Only parse the quantity immediately governed by the tuple declaration.
/// Units in a subsequent description of the measured event do not qualify its timestamp.
pub(super) fn time_quantity(clause: &str) -> Option<TimeDescription<'_>> {
    let clause = clause.trim();
    let lower = clause.to_ascii_lowercase();
    let (signature, quantity) = lower.split_once(" values represent ")?;
    let signature = signature.strip_prefix("the ").unwrap_or(signature);
    let (count, kind) = signature.split_once(' ')?;
    if !matches!(kind, "floating point" | "floating-point" | "decimal") {
        return None;
    }
    let quantity = quantity.strip_prefix("the ").unwrap_or(quantity);
    let tail = ["times", "timestamps", "time stamps"]
        .into_iter()
        .find_map(|noun| {
            quantity
                .strip_prefix(noun)
                .filter(|tail| tail.is_empty() || tail.starts_with([' ', ',', '.', '(']))
        })?;
    let unit = ["seconds", "milliseconds", "microseconds", "nanoseconds"]
        .into_iter()
        .find(|unit| {
            tail.strip_prefix(" in ")
                .or_else(|| tail.strip_prefix(" ("))
                .and_then(|rest| rest.strip_prefix(unit))
                .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', ')', ',', '.']))
        });
    let parenthetical = tail
        .strip_prefix(" (")
        .and_then(|rest| rest.split_once(')'))
        .map(|(reference, _)| reference);
    let source_reference = parenthetical
        .filter(|reference| {
            reference.len() <= 100
                && reference
                    .split_whitespace()
                    .any(|token| matches!(token, "epoch" | "epochal"))
        })
        .and_then(|reference| {
            // ASCII case folding preserves byte offsets, including non-ASCII source text.
            let start = clause.len() - tail.len() + 2;
            clause.get(start..start + reference.len())
        });
    let epoch_based = source_reference.is_some()
        || tail.starts_with(" since the epoch")
        || tail.starts_with(" measured from the epoch");
    Some(TimeDescription {
        count: message_wire::unsigned_number(count)?.try_into().ok()?,
        unit,
        epoch_based,
        source_reference,
    })
}

fn decimal_positions<'a>(
    records: &'a BTreeMap<String, Record>,
    subject: &str,
    count: usize,
) -> impl Iterator<Item = (&'a str, Option<&'a str>)> {
    let envelope = records
        .get(&format!("{subject}:payload_contract"))
        .and_then(|record| record.finding.supported_fact());
    let parameters = match envelope {
        Some(Fact::PayloadContract { parameters, .. }) => Some(parameters),
        _ => None,
    };
    // A row-level ordinal is ambiguous across alternatives. Also exclude
    // positions claimed by multiple records, even with different value types.
    let alternative_layout = records.values().any(|record| matches!(
        record.finding.supported_fact(), Some(Fact::PayloadAlternatives { message, .. }) if message == subject
    ));
    let mut positions = BTreeMap::new();
    if parameters.is_some() || !alternative_layout {
        for (id, record) in records {
            if parameters.is_some_and(|members| !members.contains(id)) {
                continue;
            }
            if let Some(Fact::Parameter {
                message,
                binding: Binding::Position { index },
                value,
                unit,
                ..
            }) = record.finding.supported_fact()
                && message == subject
                && *index < count
            {
                let field = matches!(
                    value,
                    ValueType::LogicalDecimal {} | ValueType::Decimal { .. }
                )
                .then_some((id.as_str(), unit.as_deref()));
                positions
                    .entry(*index)
                    .and_modify(|slot| *slot = None)
                    .or_insert(field);
            }
        }
    }
    positions.into_values().flatten()
}

pub(super) fn conflicting_fields<'a>(
    records: &'a BTreeMap<String, Record>,
    subject: &str,
    count: usize,
) -> BTreeSet<&'a str> {
    decimal_positions(records, subject, count)
        .filter_map(|(id, unit)| {
            matches!(
                unit?.trim().to_ascii_lowercase().as_str(),
                "deg" | "degree" | "degrees" | "°" | "rad" | "radian" | "radians"
            )
            .then_some(id)
        })
        .collect()
}

#[cfg(test)]
#[path = "../../../../tests/workflows/message_payload_quality_test.rs"]
mod tests;
