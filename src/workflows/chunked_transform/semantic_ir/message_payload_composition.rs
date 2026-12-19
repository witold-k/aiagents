// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Assemble a coverage candidate without extracting already accepted fields again.

use super::*;
use crate::workflows::message_semantics::{Binding, Fact, Finding, Presence};

pub(super) fn compose(prior: &FormalizationReview, subject: &str) -> Option<FormalizationReview> {
    compose_fields(prior, subject, false)
}

pub(super) fn compose_counted_positions(
    prior: &FormalizationReview,
    subject: &str,
) -> Option<FormalizationReview> {
    compose_fields(prior, subject, true)
}

fn compose_fields(
    prior: &FormalizationReview,
    subject: &str,
    positions_witnessed: bool,
) -> Option<FormalizationReview> {
    let contract = format!("{subject}:payload_contract");
    if prior.records.contains_key(&contract)
        || prior
            .records
            .contains_key(&format!("{subject}:payload_alternatives"))
    {
        return None;
    }
    let operative = format!("{subject}:operative");
    let authority = prior.records.get(&operative)?;
    let fields = prior
        .records
        .values()
        .filter_map(|record| match record.finding.supported_fact()? {
            Fact::Parameter {
                message,
                binding,
                presence,
                ..
            } if message == subject => Some((binding, presence)),
            _ => None,
        })
        .collect::<Vec<_>>();
    // This path is for composing independent fields in one ordinary, finite payload.
    // Specialized variant and indexed assemblers handle their own cardinalities.
    if !positions_witnessed
        && !fields
            .iter()
            .any(|(binding, _)| matches!(binding, Binding::Key { .. }))
        || fields
            .iter()
            .any(|(binding, _)| matches!(binding, Binding::IndexedKey { .. }))
    {
        return None;
    }
    let minimum = fields
        .iter()
        .filter(|(_, presence)| matches!(presence, Presence::Required {}))
        .count();
    let cardinality = format!("{subject}:cardinality");
    let count = Fact::Cardinality {
        message: subject.into(),
        minimum,
        maximum: fields.len(),
    };
    let base_requires = BTreeSet::from([subject.to_owned(), operative]);
    let mut candidate = prior.clone();
    if let Some(record) = candidate.records.get_mut(&cardinality) {
        if record.finding.supported_fact() != Some(&count) {
            let Finding::ModelSupported {
                fact: existing @ Fact::Cardinality { .. },
            } = &mut record.finding
            else {
                return None;
            };
            *existing = count;
        }
    } else {
        candidate.records.insert(
            cardinality.clone(),
            Record {
                evidence: authority.evidence.clone(),
                requires: base_requires.clone(),
                finding: Finding::ModelSupported { fact: count },
            },
        );
    }
    let (observed, parameters, evidence) =
        message_formalization::payload_parts(&candidate.records)?;
    if observed != cardinality {
        return None;
    }
    let fact = Fact::PayloadContract {
        message: subject.into(),
        parameters,
        cardinality,
    };
    let mut requires = fact.dependencies();
    requires.extend(base_requires);
    candidate.records.insert(
        contract,
        Record {
            evidence,
            requires,
            finding: Finding::ModelSupported { fact },
        },
    );
    candidate
        .records
        .remove(&format!("{subject}:payload_issue"));
    Some(candidate)
}
