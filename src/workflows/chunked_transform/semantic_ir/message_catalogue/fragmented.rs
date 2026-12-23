// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Compare individual properties of a counted, wrapped definition with the
//! authoritative records. The same cell can establish more than one property.

use super::super::super::message_fragments::Entry;
use super::*;
use crate::workflows::message_semantics::{Binding, Fact, Presence, ValueType};

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Match {
    Represented,
    Missing,
    Conflicting,
    Uncorroborated,
    Unsupported,
}

fn assessment(present: Option<bool>) -> Match {
    match present {
        None => Match::Missing,
        Some(true) => Match::Represented,
        Some(false) => Match::Conflicting,
    }
}

pub(super) fn cites(record: &Record, witness: &Range<usize>) -> bool {
    record.evidence.iter().any(|id| {
        let Some((start, end)) = id.strip_prefix("evidence:").and_then(|s| s.split_once(':'))
        else {
            return false;
        };
        start
            .parse::<usize>()
            .is_ok_and(|start| start <= witness.start)
            && end.parse::<usize>().is_ok_and(|end| end >= witness.end)
    })
}

fn properties(
    entry: &Entry<'_>,
    subject: &str,
    records: &BTreeMap<String, Record>,
) -> BTreeMap<String, Match> {
    let mut result = BTreeMap::new();
    let mut positions = BTreeMap::new();
    let mut cardinalities = Vec::new();
    let mut contracts = Vec::new();
    for (id, record) in records {
        match record.finding.supported_fact() {
            Some(Fact::Parameter {
                message,
                binding,
                value,
                unit,
                presence,
                ..
            }) if message == subject => match binding {
                Binding::Position { index } if *index < entry.count => {
                    positions
                        .entry(*index)
                        .or_insert_with(Vec::new)
                        .push((value, unit, presence, record, id));
                }
                _ => {
                    result.insert(format!("outside_count:{binding:?}"), Match::Conflicting);
                }
            },
            Some(Fact::PayloadContract {
                message,
                parameters,
                ..
            }) if message == subject => contracts.push(parameters),
            Some(Fact::Cardinality {
                message,
                minimum,
                maximum,
            }) if message == subject => {
                cardinalities.push(*minimum == entry.count && *maximum == entry.count);
            }
            Some(Fact::OpenCardinality { message, .. }) if message == subject => {
                cardinalities.push(false)
            }
            _ => {}
        }
    }
    result.insert(
        "fixed_outgoing_count".into(),
        assessment((!cardinalities.is_empty()).then_some(cardinalities == [true])),
    );
    if entry.qualified_count() {
        result.insert(
            "qualified_count_needs_presence_review".into(),
            Match::Unsupported,
        );
    }
    for (index, printed) in entry.fields.iter().enumerate() {
        let facts = positions.get(&index);
        let field = facts.and_then(|matches| match matches.as_slice() {
            [record] => Some(record),
            _ => None,
        });
        let mut check = |property: &str, holds: Option<bool>| {
            result.insert(
                format!("position:{index}:{property}"),
                if facts.is_some() && field.is_none() {
                    Match::Conflicting
                } else {
                    assessment(holds)
                },
            );
        };
        check("binding", field.map(|_| true));
        if !contracts.is_empty() {
            check("in_contract", field.map(|(_, _, _, _, id)| matches!(contracts.as_slice(), [parameters] if parameters.contains(*id))));
        }
        let ty = printed.kind.to_ascii_lowercase();
        let kind_matches = field.map(|(value, _, _, _, _)| match ty.as_str() {
            "integer" | "int" => matches!(
                value,
                ValueType::LogicalInteger {}
                    | ValueType::Integer { .. }
                    | ValueType::IntegerEnumeration { .. }
            ),
            "decimal" | "float" => matches!(
                value,
                ValueType::LogicalDecimal {} | ValueType::Decimal { .. }
            ),
            "string" | "text" => matches!(
                value,
                ValueType::LogicalText {}
                    | ValueType::CanonicalEnumeration { .. }
                    | ValueType::Enumeration { .. }
            ),
            _ => false,
        });
        check("type", kind_matches);
        if !printed.alternatives.is_empty() {
            let expected = printed.alternatives.iter().copied().collect();
            check(
                "closed_domain",
                field.map(|(value, _, _, _, _)| {
                    message_payload_quality::represents_domain(value, &expected)
                }),
            );
        }
        check(
            "outgoing_presence",
            field.map(|(_, _, p, _, _)| matches!(p, Presence::Required {})),
        );
        if let Some(expected) = printed.unit {
            check(
                "unit",
                field.and_then(|(_, u, _, _, _)| u.as_ref().map(|u| u == expected)),
            );
        }
        if printed.unit.is_none() && field.is_some_and(|(_, unit, _, _, _)| unit.is_some()) {
            result.insert(
                format!("position:{index}:unit_evidence"),
                Match::Uncorroborated,
            );
        }
        if printed.alternatives.is_empty()
            && field.is_some_and(|(value, _, _, _, _)| {
                matches!(
                    value,
                    ValueType::CanonicalEnumeration { .. }
                        | ValueType::IntegerEnumeration { .. }
                        | ValueType::Enumeration { .. }
                )
            })
        {
            result.insert(
                format!("position:{index}:domain_evidence"),
                Match::Uncorroborated,
            );
        }
        if matches!(ty.as_str(), "bool" | "boolean") {
            result.insert(format!("position:{index}:type"), Match::Unsupported);
        }
        if let Some((_, _, _, record, _)) = field {
            let key = format!("position:{index}:source_binding");
            result.insert(
                key,
                if cites(record, &printed.declaration) {
                    Match::Represented
                } else {
                    Match::Uncorroborated
                },
            );
            if !printed.alternatives.is_empty()
                && printed.evidence.iter().any(|span| !cites(record, span))
            {
                result.insert(
                    format!("position:{index}:domain_evidence"),
                    Match::Uncorroborated,
                );
            }
        }
    }
    result
}

pub(in super::super) fn needed_positions(
    entry: &Entry<'_>,
    subject: &str,
    records: &BTreeMap<String, Record>,
) -> BTreeSet<usize> {
    properties(entry, subject, records)
        .into_iter()
        .filter_map(|(key, state)| {
            if matches!(state, Match::Represented | Match::Unsupported) {
                return None;
            }
            if key.ends_with(":in_contract") {
                return None;
            }
            key.strip_prefix("position:")?
                .split_once(':')?
                .0
                .parse()
                .ok()
        })
        .collect()
}

impl<'a> Catalogue<'a> {
    pub(in super::super) fn joined_contract(
        &self,
        message: &MessageProjection,
    ) -> Option<Entry<'a>> {
        let mut reviewed = self
            .reviewed_fragments(message.resolved_declarations()?)
            .into_values();
        let entry = reviewed.next()?;
        reviewed.next().is_none().then_some(entry)
    }

    pub(in super::super) fn original_header(
        &self,
        source: &str,
        origin: &Range<usize>,
    ) -> Vec<super::super::super::message_fragments::Cell<'a>> {
        self.rows.iter().find(|row| row.grid_row==0 && matches!(self.nodes[row.table],NodeData::Table{span,..}
            if span.start>=origin.end && source.get(origin.end..span.start).is_some_and(|gap|gap.trim().is_empty())))
            .into_iter().flat_map(|row| &row.cells)
            .map(|cell|super::super::super::message_fragments::Cell{span:cell.span.clone(),quote:cell.quote}).collect()
    }

    pub(in super::super) fn counted_size(&self, message: &MessageProjection) -> Option<usize> {
        self.counted_position_column(message)
            .map(|(n, _, _)| n)
            .or_else(|| self.joined_contract(message).map(|entry| entry.count))
    }

    pub(in super::super) fn joined_contract_gaps(
        &self,
        message: &MessageProjection,
        subject: &str,
        records: &BTreeMap<String, Record>,
    ) -> BTreeSet<String> {
        self.joined_contract(message)
            .map(|entry| {
                properties(&entry, subject, records)
                    .into_iter()
                    .filter(|(_, status)| *status != Match::Represented)
                    .map(|(key, _)| key)
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(in super::super) fn fragment_inventory(&self, ir: &SemanticIr) -> Vec<serde_json::Value> {
        let mut owners = BTreeMap::<_, Vec<_>>::new();
        for (entity, message) in ir.message_index.iter().flatten() {
            for entry in self.reviewed_fragments(&message.declarations).into_values() {
                owners
                    .entry(entry.cells[0].span.start)
                    .or_default()
                    .push(entity);
            }
        }
        self.rows.iter().enumerate().filter_map(|(index,row)| {
            let entry = self.joined_at(index)?;
            let found = owners.get(&entry.cells[0].span.start).map(Vec::as_slice).unwrap_or_default();
            let props = match found {
                [entity] => properties(&entry, &message_formalization::subject(entity), &ir.message_semantics),
                _ => BTreeMap::new(),
            };
            let status = match found {
                [] => "unassociated",
                [_] if props.values().all(|v| *v==Match::Represented) => "represented",
                [_] if props.values().any(|v| *v==Match::Conflicting) => "conflicting",
                [_] => "partially_represented",
                _ => "ambiguous",
            };
            Some(serde_json::json!({"table":row.table,"row":row.grid_row,"role":"candidate_fragmented_definition",
                "occurrence":entry,"owners":found,"status":status,"properties":props}))
        }).collect()
    }
}

#[cfg(test)]
#[path = "../../../../../tests/workflows/message_catalogue/fragmented_test.rs"]
mod tests;
