// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Source-grounded checks that can reopen previously accepted payload metadata.

use super::*;
use crate::workflows::message_semantics::{Binding, Fact, Finding};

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
