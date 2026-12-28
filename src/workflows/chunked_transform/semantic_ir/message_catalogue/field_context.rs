// SPDX-License-Identifier: Apache-2.0

//! Preserve the original context of a partial column when both the field
//! declaration and its owner explicitly span the same continuation rows.

use super::*;
use crate::workflows::message_semantics::{Fact, Finding, PayloadDirection};

pub(in super::super) const ISSUE: &str = ":source_field_context_issue";

impl Catalogue<'_> {
    pub(in super::super) fn partial_field_context(
        &self,
        entry: &MessageProjection,
        subject: &str,
        records: &BTreeMap<String, Record>,
    ) -> Option<Record> {
        let (start, owner, alt) = self.reviewed_owner(entry)?;
        if owner.rowspan < 2
            || self
                .declaration_cells
                .values()
                .flatten()
                .filter(|(row, _)| *row == start)
                .count()
                != 1
        {
            return None;
        }
        let operative = format!("{subject}:operative");
        let payload = format!("{subject}:payload_issue");
        if !matches!(
            &records.get(subject)?.finding,
            Finding::Structural {
                fact: Fact::Subject {
                    direction: PayloadDirection::Outgoing,
                    entity
                }
            } if message_formalization::subject(entity) == subject
        ) || !matches!(records.get(&operative)?.finding.supported_fact(),
                Some(Fact::OperativeDefinition { message }) if message == subject)
            || !matches!(records.get(&payload)?.finding, Finding::Unknown { .. })
            || records.contains_key(&format!("{subject}:payload_contract"))
            || records.contains_key(&format!("{subject}:payload_alternatives"))
        {
            return None;
        }
        let root = &self.rows[start];
        let mut requires = BTreeSet::from([subject.to_owned(), operative, payload]);
        let mut evidence = BTreeSet::new();
        for field in root
            .cells
            .iter()
            .filter(|cell| !cell.header && cell.rowspan > 1 && cell.colspan == 1)
        {
            let field_id = message_formalization::evidence_id(field.span);
            // A partial property's proof can include counts, captions and
            // explanatory prose. Require the printed label and its unit in
            // the spanning cell itself before following that cell.
            let properties: Vec<_> = records
                .iter()
                .filter_map(|(id, record)| {
                    let Finding::Structural {
                        fact:
                            Fact::DocumentedFieldUnit {
                                message,
                                label,
                                unit,
                            },
                    } = &record.finding
                    else {
                        return None;
                    };
                    (message == subject
                        && record.evidence.contains(&field_id)
                        && message_formalization::contains_token(field.quote, label)
                        && message_formalization::contains_token(field.quote, unit))
                    .then(|| id.clone())
                })
                .collect();
            if properties.is_empty() {
                continue;
            }

            // Only a cell extending from the declaration row supplies a
            // structural link. Stop at a new declaration, including one the
            // catalogue reviewer did not accept. Proximity is insufficient.
            let end = root
                .grid_row
                .checked_add(field.rowspan.min(owner.rowspan))?;
            let mut context = BTreeSet::new();
            for (index, row) in self
                .rows
                .iter()
                .enumerate()
                .skip(start + 1)
                .take_while(|(_, row)| row.table == root.table && row.grid_row < end)
            {
                if self.header_row(row)
                    || self
                        .declaration_cells
                        .values()
                        .flatten()
                        .any(|(i, _)| *i == index)
                    || row.cells.iter().any(|cell| {
                        cell.column <= owner.column && owner.column < cell.column + cell.colspan
                    })
                {
                    break;
                }
                context.extend(
                    row.cells
                        .iter()
                        .filter(|cell| !cell.header && !cell.quote.trim().is_empty())
                        .map(|cell| message_formalization::evidence_id(cell.span)),
                );
            }
            if !context.is_empty() {
                requires.extend(properties);
                evidence.insert(field_id);
                evidence.extend(context);
            }
        }
        if evidence.is_empty() {
            return None;
        }
        evidence.extend([alt.name_evidence.clone(), alt.declaration_evidence.clone()]);
        Some(Record {
            requires,
            evidence,
            finding: Finding::Unknown {
                issue: "These continuation cells lie within both the declaration span and the span of a cell cited for a documented field quantity. Their applicability to individual outgoing fields remains unresolved.".into(),
            },
        })
    }
}

#[cfg(test)]
#[path = "../../../../../tests/workflows/chunked_transform/semantic_ir/message_catalogue/field_context_test.rs"]
mod tests;
