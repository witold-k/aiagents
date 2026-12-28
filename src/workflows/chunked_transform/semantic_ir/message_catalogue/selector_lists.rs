// SPDX-License-Identifier: Apache-2.0

//! A disputed closed selector list in an already incomplete single-field
//! contract. Compare only parallel definitions under one explicit spanning
//! cell. No competing spelling supplies a replacement domain.

use super::*;
use crate::utils::stringutils::contains_delimited_literal;
use crate::workflows::message_semantics::{Binding, Fact, Finding, ValueType};

pub(in super::super) const ISSUE: &str = ":source_selector_list_issue";

/// Recognize a whole positive listing. Keep the introductory bytes so that
/// a change of subject, condition, modality or field spelling breaks the match.
pub(super) fn listing(text: &str) -> Option<(&str, BTreeSet<&str>)> {
    let (prefix, items) = text.trim().split_once('{')?;
    let (field, qualification) = prefix.trim_end().split_once('=')?;
    if field.is_empty() || field.chars().any(char::is_whitespace) {
        return None;
    }
    let qualifier = qualification.trim();
    let positive = matches!(qualifier, "one of" | "must be one of" | "shall be one of")
        || qualifier
            .strip_prefix(", where ")
            .and_then(|tail| tail.strip_suffix(" is one of"))
            .is_some_and(|variable| {
                !variable.is_empty() && variable.chars().all(|c| c.is_alphanumeric() || c == '_')
            });
    if !positive {
        return None;
    }
    Some((
        prefix,
        message_formalization::braced_literals(items.strip_suffix('}')?)?,
    ))
}

impl Catalogue<'_> {
    pub(in super::super) fn selector_list_issue(
        &self,
        message: &MessageProjection,
        subject: &str,
        records: &BTreeMap<String, Record>,
    ) -> Option<Record> {
        let (row_index, owner, alt) = self.reviewed_owner(message)?;
        let declaration = message.declarations.first()?;
        let root = &self.rows[row_index];
        if owner.rowspan < 3 {
            return None;
        }
        let operative = format!("{subject}:operative");
        let payload = format!("{subject}:payload_contract");
        if !matches!(records.get(&operative)?.finding.supported_fact(),Some(Fact::OperativeDefinition{message}) if message==subject)
            || records.contains_key(&format!("{subject}:payload_alternatives"))
        {
            return None;
        }
        let Some(Fact::PayloadContract {
            message: contract_owner,
            parameters,
            ..
        }) = records.get(&payload)?.finding.supported_fact()
        else {
            return None;
        };
        if contract_owner != subject || parameters.len() != 1 {
            return None;
        }
        let parameter = parameters.first()?;
        let prior = records.get(parameter)?;
        let Some(Fact::Parameter {
            message: field_owner,
            binding,
            value:
                ValueType::CanonicalEnumeration { values }
                | ValueType::Enumeration {
                    values,
                    case_sensitive: true,
                },
            ..
        }) = prior.finding.supported_fact()
        else {
            return None;
        };
        if field_owner != subject || !prior.evidence.contains(&alt.declaration_evidence) {
            return None;
        }
        // This is a review of a pre-existing disputed slot. The record label
        // alone cannot establish the key: the catalogue must independently
        // bind its exact printed assignment to the reviewed declaration.
        let key = match binding {
            Binding::Key { name, .. } => name.as_str(),
            Binding::Position { index: 0 } => parameter.strip_prefix(subject)?.strip_prefix(':')?,
            _ => return None,
        };
        let witnesses = self.named_witnesses(message);
        let known = witnesses.get(key)?;
        let mut definitions = root.cells.iter().filter_map(|cell| {
            let (prefix, choices) = listing(cell.quote)?;
            (cell.colspan == 1
                && !cell.header
                && known.contains(&cell.span)
                && prefix.split_once('=')?.0.ends_with(key)
                && values
                    .iter()
                    .map(String::as_str)
                    .eq(choices.iter().copied()))
            .then_some((cell, prefix, choices))
        });
        let (field, prefix, prior_values) = definitions.next()?;
        if definitions.next().is_some() {
            return None;
        }
        let end = root.grid_row.checked_add(owner.rowspan)?;
        let owned: Vec<_> = self.rows[row_index..]
            .iter()
            .take_while(|r| r.table == root.table && r.grid_row < end)
            .collect();
        if owned.len() != owner.rowspan
            || owned
                .iter()
                .enumerate()
                .any(|(i, r)| r.grid_row != root.grid_row + i)
        {
            return None;
        }
        if self.declaration_cells.iter().any(|(id, cells)| {
            *id != declaration
                && cells.iter().any(|(index, _)| {
                    self.rows[*index].table == root.table
                        && (root.grid_row..end).contains(&self.rows[*index].grid_row)
                })
        }) {
            return None;
        }
        let mut evidence: BTreeSet<_> = [
            alt.name_evidence.clone(),
            alt.declaration_evidence.clone(),
            message_formalization::evidence_id(field.span),
        ]
        .into();
        let mut differences = Vec::new();
        for (i, row) in owned.iter().enumerate().skip(1) {
            for scope in row.cells.iter().filter(|c| {
                c.rowspan > 1
                    && c.column != field.column
                    && c.colspan == 1
                    && !c.header
                    && prior_values
                        .iter()
                        .filter(|v| contains_delimited_literal(c.quote, v))
                        .count()
                        == 1
                    && !c.quote.split(|ch: char| !ch.is_alphabetic()).any(|word| {
                        [
                            "example",
                            "examples",
                            "illustrative",
                            "historical",
                            "obsolete",
                            "deprecated",
                        ]
                        .iter()
                        .any(|marker| word.eq_ignore_ascii_case(marker))
                    })
            }) {
                let Some(group) = i
                    .checked_add(scope.rowspan)
                    .and_then(|end| owned.get(i..end))
                else {
                    continue;
                };
                if let Some((variants, proof)) =
                    parallel_lists(&owned, group, scope, owner, field, prefix, &prior_values)
                {
                    differences.push(format!(
                        "{}..{}: {variants:?}",
                        scope.span.start, scope.span.end
                    ));
                    evidence.extend(proof);
                }
            }
        }
        if differences.is_empty() {
            return None;
        }
        Some(Record {
            evidence,
            requires: [subject.to_owned(), operative, payload, parameter.clone()].into(),
            finding: Finding::Conflicting {
                issue: format!(
                    "The source prints competing literal lists for the declared key {key:?} under the same spanning cell (byte intervals and distinct lists: {}). The single closed parameter domain matches only one list. Branch applicability and the complete outgoing domain remain unresolved.",
                    differences.join(", ")
                ),
            },
        })
    }
}

fn parallel_lists<'a>(
    owned: &[&Row<'a>],
    group: &[&Row<'a>],
    scope: &Cell<'a>,
    owner: &Cell<'a>,
    field: &Cell<'a>,
    prefix: &str,
    expected: &BTreeSet<&str>,
) -> Option<(BTreeSet<BTreeSet<&'a str>>, BTreeSet<String>)> {
    let mut shapes = None;
    let mut variants = BTreeSet::new();
    let mut proof = BTreeSet::new();
    for row in group {
        let mut shape = BTreeMap::new();
        let mut found = false;
        for origin in owned.iter().take_while(|r| r.grid_row <= row.grid_row) {
            for cell in &origin.cells {
                if row.grid_row - origin.grid_row >= cell.rowspan {
                    continue;
                }
                // Reject ambiguous occupancy, other spanning contexts or a
                // merged field. Blank and missing neighbors remain distinct.
                if cell.colspan != 1 || cell.header || shape.contains_key(&cell.column) {
                    return None;
                }
                if cell.column == field.column {
                    let (lead, values) = listing(cell.quote)?;
                    if cell.rowspan != 1 || lead != prefix {
                        return None;
                    }
                    variants.insert(values);
                    shape.insert(cell.column, None);
                    found = true;
                } else {
                    if cell.rowspan > 1 && cell.span != owner.span && cell.span != scope.span {
                        return None;
                    }
                    shape.insert(cell.column, Some(cell.quote));
                }
                if !cell.span.is_empty() {
                    proof.insert(message_formalization::evidence_id(cell.span));
                }
            }
        }
        if !found || shapes.as_ref().is_some_and(|prior| prior != &shape) {
            return None;
        }
        shapes = Some(shape);
    }
    (variants.len() > 1 && variants.contains(expected)).then_some((variants, proof))
}

#[cfg(test)]
#[path = "../../../../../tests/workflows/chunked_transform/semantic_ir/message_catalogue/selector_lists_test.rs"]
mod tests;
