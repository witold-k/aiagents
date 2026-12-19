// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Source-grounded checks that can reopen previously accepted payload metadata.

use super::*;
use crate::workflows::message_semantics::{Binding, Fact, Finding, Presence, ValueType};

pub(super) const UNIT_ISSUE: &str = ":source_unit_issue";

pub(super) struct UnitConflict<'a> {
    pub(super) fields: BTreeSet<&'a str>,
    pub(super) evidence: BTreeSet<String>,
    pub(super) documented_unit: Option<&'static str>,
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
        let (_, _, proof) = message_formalization::payload_parts(&candidate.records)?;
        let contract = candidate.records.values_mut().find(|record| {
            matches!(
                record.finding.supported_fact(),
                Some(Fact::PayloadContract { .. })
            )
        })?;
        contract.evidence = proof;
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
    if !matches!(
        domain,
        ValueType::LogicalDecimal {} | ValueType::Decimal { .. }
    ) || !domain.contains_literal(value)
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

/// Read the quantity assertion separately from quantities mentioned in the same prose.
/// The count must agree with the explicit, leading decimal positions in the owned row.
pub(super) fn time_quantity(clause: &str) -> Option<(usize, Option<&'static str>)> {
    let lower = clause.trim().to_ascii_lowercase();
    let (signature, quantity) = lower.split_once(" values represent ")?;
    let signature = signature.strip_prefix("the ").unwrap_or(signature);
    let (count, kind) = signature.split_once(' ')?;
    if !matches!(kind, "floating point" | "floating-point" | "decimal") {
        return None;
    }
    let quantity = quantity.strip_prefix("the ").unwrap_or(quantity);
    if !quantity
        .strip_prefix("times")
        .is_some_and(|tail| tail.is_empty() || tail.starts_with([' ', ',', '.', '(']))
    {
        return None;
    }
    let unit = ["seconds", "milliseconds", "microseconds", "nanoseconds"]
        .into_iter()
        .find(|unit| {
            quantity
                .strip_prefix("times in ")
                .or_else(|| quantity.strip_prefix("times ("))
                .and_then(|rest| rest.strip_prefix(unit))
                .is_some_and(|tail| tail.is_empty() || tail.starts_with([' ', ')', ',', '.']))
        });
    Some((message_wire::unsigned_number(count)?.try_into().ok()?, unit))
}

pub(super) fn conflicting_fields<'a>(
    records: &'a BTreeMap<String, Record>,
    subject: &str,
    count: usize,
) -> BTreeSet<&'a str> {
    let Some(Fact::PayloadContract { parameters, .. }) = records
        .get(&format!("{subject}:payload_contract"))
        .and_then(|record| record.finding.supported_fact())
    else {
        return BTreeSet::new();
    };
    parameters
        .iter()
        .filter_map(|id| {
            let record = records.get(id)?;
            let Fact::Parameter {
                binding: Binding::Position { index },
                unit: Some(unit),
                ..
            } = record.finding.supported_fact()?
            else {
                return None;
            };
            let angular = matches!(
                unit.trim().to_ascii_lowercase().as_str(),
                "deg" | "degree" | "degrees" | "°" | "rad" | "radian" | "radians"
            );
            (*index < count && angular).then_some(id.as_str())
        })
        .collect()
}
