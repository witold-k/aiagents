// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Discover exact original cells in a message declaration table.

use super::{
    entity_registry::{DeclarationId, EntityLocator, EntityRegistry, TableDeclaration},
    logical_rows::{LogicalTable, PhysicalCell, PhysicalRow, RowStatus},
    semantic_ir::message_identifier::equivalent_integer_cell,
};
use crate::{
    runtimetools::llmcall::{LlmCall, LlmCallResult},
    utils::stringutils::strip_code_fences,
    workflows::message_semantics::message_category,
};
use serde::Deserialize;
use simplelexer::tablelexer::DocumentAnalysis;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(super) const TABLE_AUTHORITY: &str = r#"Classify the purpose of this exact table, using its introduction and data. A current catalogue identifies entire application messages, commands or response types. A continued or damaged catalogue can mix parameter continuations with new declarations. Use the actual rows and caption to decide whether this table contains any rows for whole messages. An enumeration used inside a message, including status, error, state or flag codes, is a parameter value table even if its values are called codes or identifiers. A packet header layout, example frame and revision log also have role other. The nearest heading provides context. Allow an identifier column selected from a combined identifier-and-description column. Return exactly {"role":"catalogue","identifier_column":0} with the actual zero-based grid column containing independent message names or labels, or {"role":"other"}. Use other if uncertain."#;
const ROW_AUTHORITY: &str = r#"Classify the candidate cell of this admitted catalogue using its actual row and the leading rows for comparison. A current row that defines an identifier or lists its command name is a declaration. Treat a row of column labels as a header even when its cells are formatted as body cells. Do not copy a heading, descriptive text, reserved label or reference as a command name. Return exactly {"role":"declaration"} if the entire candidate cell is the identifier, or {"role":"named_declaration","name":"exact leading identifier"} if the same cell begins with an identifier followed by separately spaced description. Return {"role":"reserved"} for reserved or unassigned identifiers, {"role":"reference"} for a reference to a different message, and {"role":"other"} for headers, continuations, examples or uncertainty."#;
const ROW_GROUP_AUTHORITY: &str = r#"Independently classify each candidate in this admitted current message catalogue. Use the heading, table introduction, headers, nearby rows and the exact cell at identifier_grid_column. A row is operative only if it declares an entire message or lists its command name in an operative catalogue. Do not list headers, reserved or unassigned codes, examples, references, parameter rows, continuations or ambiguous rows. The name must be the exact full identifier cell, or its separately spaced leading identifier when the cell combines a label and description. Return JSON only: {"role":"row_declarations","rows":[{"row":7,"name":"exact identifier"}]}. Use original row numbers, and an empty array if none qualify."#;
const ROW_NAME_RECOVERY: &str = r#"Review only the numbered name options from the selected original cell of this exact row. Decide whether one option names the entire current application message. Exclude neighboring columns, descriptions, parameter rows, examples, references and reserved entries. Select the whole identifier even when it contains spaces. Return only {"role":"name_choice","choice":1} with the actual option number, or {"role":"other"} if the identifier or operative role is uncertain."#;
const ROW_NAME_JSON: &str = r#"
root ::= ws "{" ws "\"role\"" ws ":" ws ("\"other\"" | "\"name_choice\"" ws "," ws "\"choice\"" ws ":" ws [1-9] [0-9]*) ws "}" ws
ws ::= [ \t\r\n]*
"#;
const CONTINUATION_ROW_AUTHORITY: &str = r#"Independently decide whether the selected cell in this exact row names a current application message. The column was retrieved using a matching heading layout or repeated caption elsewhere. That match alone does not establish this table's purpose. Use the actual table caption, row and neighboring rows. A current row may start with a short identifier followed by its description. An example, status or parameter field, revision entry, reserved row or continuation of a previous message's payload is not a declaration. Return exactly {"role":"declaration"} for a full-cell identifier, {"role":"named_declaration","name":"exact leading identifier"} for a separately spaced leading identifier, or {"role":"other"} if uncertain."#;
const TABLE_CONFIRMATION: &str = r#"Verify the proposed current message catalogue classification against the source context. Its rows must enumerate entire application messages that can be independently sent or received, not data elements carried by another command or report. A catalogue may include reserved rows or parameter continuations as well as definitions. Reject worked examples, filled-in packet layouts, historical lists and tables of status, telemetry or error fields included within an application message. Confirm that the proposed column holds identifiers of entire messages. Return exactly {"role":"catalogue","identifier_column":0} using the actual proposed grid column, or {"role":"other"} if it is unsupported."#;
const DETAIL_AUTHORITY: &str = r#"Determine whether this key/value table directly defines a current individual application command or message. The cited name and numeric field labels also occur as column headings in an independently classified catalogue. Review the local heading, preceding source, full row structure and both exact selected cells. A worked example, reserved code, vendor range, historical record, field value or reference to an implementation elsewhere is insufficient. Return exactly {"role":"declaration"} if this table directly defines a current message whose identifier is all of the selected name cell, otherwise {"role":"other"}."#;
const ROWS_PER_REVIEW: usize = 6;

#[derive(Deserialize)]
#[serde(tag = "role", rename_all = "snake_case", deny_unknown_fields)]
enum Authority {
    Catalogue { identifier_column: usize },
    Declaration,
    NamedDeclaration { name: String },
    NameChoice { choice: usize },
    Reserved,
    Reference,
    Other,
    RowDeclarations { rows: Vec<ReviewedRow> },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewedRow {
    row: usize,
    name: String,
}

fn review_authority(
    llm: &LlmCall<'_>,
    prompt: &str,
    context: &str,
) -> Result<Authority, LlmCallResult> {
    let tokens = llm.max_tokens().min(if prompt == ROW_GROUP_AUTHORITY {
        420
    } else {
        160
    });
    let response = if prompt == ROW_NAME_RECOVERY {
        llm.evidence_review(|| llm.run_text_grammar_step(prompt, context, tokens, ROW_NAME_JSON))
    } else {
        llm.run_semantic_text_step(
            prompt,
            context,
            tokens,
            matches!(
                prompt,
                ROW_AUTHORITY
                    | ROW_GROUP_AUTHORITY
                    | TABLE_CONFIRMATION
                    | CONTINUATION_ROW_AUTHORITY
            ),
        )
    };
    match response {
        Ok(answer) => Ok(
            serde_json::from_str::<Authority>(&strip_code_fences(&answer))
                .unwrap_or(Authority::Other),
        ),
        Err(LlmCallResult::BlankTextCompletion) => Ok(Authority::Other),
        Err(error) => Err(error),
    }
}

pub(super) fn catalogue_column(
    llm: &LlmCall<'_>,
    context: &str,
) -> Result<Option<usize>, LlmCallResult> {
    Ok(match review_authority(llm, TABLE_AUTHORITY, context)? {
        Authority::Catalogue { identifier_column } => Some(identifier_column),
        _ => None,
    })
}

fn name(cell: &PhysicalCell<'_>) -> Option<EntityLocator> {
    let literal = cell.source.quote.trim();
    (!literal.is_empty() && literal.len() <= 128 && !literal.chars().any(char::is_control)).then(
        || EntityLocator {
            name: literal.to_owned(),
            offset: cell.source.span.start + cell.source.quote.len()
                - cell.source.quote.trim_start().len(),
        },
    )
}

fn body_rows<'a, 'doc>(
    table: &'a LogicalTable<'doc>,
) -> impl Iterator<Item = &'a PhysicalRow<'doc>> {
    table.rows.iter().flat_map(|logical| {
        logical
            .source_rows
            .iter()
            .filter(|row| match logical.status {
                RowStatus::PhysicalRow | RowStatus::ExplicitRowspan => true,
                // An uncertain continuation does not erase the first physical definition.
                // Require a row with every grid column explicitly present before offering it.
                RowStatus::Unresolved => {
                    let mut end = 0;
                    let complete = row.cells.iter().all(|cell| {
                        if cell.grid_column != end {
                            return false;
                        }
                        end += cell.colspan;
                        true
                    }) && end == table.grid_width;
                    // This is retrieval only. Require a second populated cell
                    // so incomplete single-cell continuation fragments stay out.
                    complete
                        && row
                            .cells
                            .iter()
                            .filter(|cell| !cell.source.quote.trim().is_empty())
                            .take(2)
                            .count()
                            == 2
                }
                _ => false,
            })
    })
}

fn evidence_row(row: &PhysicalRow<'_>) -> serde_json::Value {
    serde_json::json!({
        "row": row.grid_row,
        "cells": row.cells.iter().map(|cell| serde_json::json!({
            "column": cell.grid_column, "column_span": cell.colspan, "row_span": cell.rowspan,
            "header": cell.header,
            "text": crate::utils::stringutils::mask_embedded_data_uris(cell.source.quote).chars().take(400).collect::<String>(),
            "truncated": cell.source.quote.chars().nth(400).is_some(),
        })).collect::<Vec<_>>(),
    })
}

fn header_rows<'a, 'doc>(table: &'a LogicalTable<'doc>) -> Vec<&'a PhysicalRow<'doc>> {
    table
        .rows
        .iter()
        .take_while(|r| matches!(r.status, RowStatus::Header | RowStatus::Separator))
        .filter(|r| r.status == RowStatus::Header)
        .flat_map(|r| &r.source_rows)
        .take(4)
        .collect()
}

fn retrieval_layout(
    table: &LogicalTable<'_>,
    headers: &[&PhysicalRow<'_>],
) -> Option<HeaderLayout> {
    if headers.is_empty() {
        // HTML tables may represent headings as data cells. Use the first
        // row to prioritize retrieval, but leave its role to the row review.
        header_layout(&[body_rows(table).next()?])
    } else {
        header_layout(headers)
    }
}

type HeaderLayout = Vec<Vec<(usize, usize, usize, String)>>;
type NumericLayouts<'doc> = BTreeMap<(&'doc str, &'doc str), BTreeSet<i64>>;

fn numeric_layouts<'doc>(
    headers: &[&PhysicalRow<'doc>],
    rows: &[&PhysicalRow<'doc>],
    name_column: usize,
    layouts: &mut NumericLayouts<'doc>,
) {
    let [header] = headers else { return };
    let Some(name) = header
        .cells
        .iter()
        .find(|cell| cell.grid_column == name_column)
    else {
        return;
    };
    // Infer a retrieval layout from distinct numeric cells under exact
    // header labels. This does not establish the numeric field's wire role.
    for label in &header.cells {
        if label.grid_column == name_column || label.colspan != 1 || name.colspan != 1 {
            continue;
        }
        let values: Vec<_> = rows
            .iter()
            .filter_map(|row| {
                let cell = row
                    .cells
                    .iter()
                    .find(|cell| cell.grid_column == label.grid_column && cell.colspan == 1)?;
                equivalent_integer_cell(cell.source.quote)
            })
            .collect();
        let distinct: BTreeSet<_> = values.iter().copied().collect();
        if distinct.len() >= 2
            && distinct.len() == values.len()
            && values.len() >= rows.len().div_ceil(2)
        {
            layouts
                .entry((name.source.quote.trim(), label.source.quote.trim()))
                .or_default()
                .extend(distinct);
        }
    }
}

fn detail_candidates<'a, 'doc>(
    table: &'a LogicalTable<'doc>,
    layouts: &NumericLayouts<'doc>,
) -> Vec<(
    &'a PhysicalRow<'doc>,
    &'a PhysicalCell<'doc>,
    &'a PhysicalRow<'doc>,
)> {
    let rows: Vec<_> = body_rows(table).collect();
    let mut fields = BTreeMap::new();
    for row in rows {
        let [label, value] = row.cells.as_slice() else {
            return Vec::new();
        };
        if label.header
            || value.header
            || label.colspan != 1
            || value.colspan != 1
            || label.rowspan != 1
            || value.rowspan != 1
            || fields
                .insert(label.source.quote.trim(), (row, value))
                .is_some()
        {
            return Vec::new();
        }
    }
    let mut found = BTreeMap::new();
    for ((name_label, number_label), known) in layouts {
        if let (Some(&(name_row, name_cell)), Some(&(number_row, number_cell))) =
            (fields.get(name_label), fields.get(number_label))
            && let Some(number) = equivalent_integer_cell(number_cell.source.quote)
            && !known.contains(&number)
        {
            found.insert(
                (name_row.grid_row, number_row.grid_row),
                (name_row, name_cell, number_row),
            );
        }
    }
    found.into_values().collect()
}

struct TableReview<'a, 'doc> {
    table: &'a LogicalTable<'doc>,
    local_heading: Option<&'doc str>,
    introduction: &'doc str,
    headers: Vec<serde_json::Value>,
    sample: Vec<serde_json::Value>,
    column: usize,
    pending: VecDeque<(&'a PhysicalRow<'doc>, &'a PhysicalCell<'doc>)>,
    fallback: VecDeque<(&'a PhysicalRow<'doc>, &'a PhysicalCell<'doc>)>,
    inherited_column: bool,
}

impl TableReview<'_, '_> {
    fn review<E>(
        &mut self,
        limit: usize,
        ask: &mut impl FnMut(&str, &str) -> Result<Authority, E>,
        admitted: &mut Vec<TableDeclaration>,
    ) -> Result<(), E> {
        let rows: Vec<_> = self
            .pending
            .drain(..limit.min(self.pending.len()))
            .collect();
        if let [(row, cell)] = rows.as_slice() {
            let mut context = serde_json::json!({
                "local_heading": self.local_heading, "table_introduction": self.introduction,
                "headers": self.headers, "identifier_grid_column": self.column,
                "candidate_cell": cell.source.quote.trim().chars().take(400).collect::<String>(),
                "leading_rows": self.sample, "row": evidence_row(row)
            });
            if self.inherited_column
                || cell.rowspan > 1
                || cell.source.quote.split_whitespace().nth(1).is_some()
            {
                let nearby: Vec<_> = self
                    .table
                    .rows
                    .iter()
                    .flat_map(|group| &group.source_rows)
                    .filter(|candidate| {
                        let distance = candidate.grid_row.abs_diff(row.grid_row);
                        distance != 0 && distance <= 2
                    })
                    .map(evidence_row)
                    .collect();
                if !nearby.is_empty() {
                    context["neighboring_rows_for_context"] = serde_json::json!(nearby);
                }
            }
            let prompt = if self.inherited_column {
                CONTINUATION_ROW_AUTHORITY
            } else {
                ROW_AUTHORITY
            };
            let candidate = match ask(prompt, &context.to_string())? {
                Authority::Declaration => name(cell),
                Authority::NamedDeclaration { name } => {
                    let whole_multiword_cell = name == cell.source.quote.trim()
                        && name.split_whitespace().nth(1).is_some();
                    let anchored = if whole_multiword_cell {
                        None
                    } else {
                        reviewed_name(cell, name)
                    };
                    match anchored {
                        Some(name) => Some(name),
                        None => recover_row_name(cell, &mut context, ask)?,
                    }
                }
                _ => None,
            };
            if let Some(name) = candidate {
                admitted.push(table_declaration(row, name));
            }
        } else if !rows.is_empty() {
            let context = serde_json::json!({
                "local_heading": self.local_heading, "table_introduction": self.introduction,
                "headers": self.headers, "identifier_grid_column": self.column,
                "leading_rows": self.sample,
                "candidates": rows.iter().map(|(row, _)| evidence_row(row)).collect::<Vec<_>>(),
            });
            let mut decisions = BTreeMap::new();
            if let Authority::RowDeclarations { rows: reviewed } =
                ask(ROW_GROUP_AUTHORITY, &context.to_string())?
            {
                for decision in reviewed {
                    // More than one proposed name for the same row leaves its
                    // declaration unresolved. Do not select one by reply order.
                    decisions
                        .entry(decision.row)
                        .and_modify(|name| *name = None)
                        .or_insert(Some(decision.name));
                }
            }
            for (row, cell) in rows {
                if let Some(name) = decisions
                    .remove(&row.grid_row)
                    .flatten()
                    .and_then(|name| reviewed_name(cell, name))
                {
                    admitted.push(table_declaration(row, name));
                } else if plausible_fallback(row, cell) {
                    self.fallback.push_back((row, cell));
                }
            }
        }
        Ok(())
    }
}

fn plausible_fallback(row: &PhysicalRow<'_>, cell: &PhysicalCell<'_>) -> bool {
    let raw = cell.source.quote.trim();
    let Some(first) = raw.split_whitespace().next() else {
        return false;
    };
    first.len() <= 96
        && (first == raw
            || row.cells.iter().any(|other| {
                other.grid_column != cell.grid_column
                    && other
                        .source
                        .quote
                        .trim_start()
                        .starts_with(|ch: char| ch.is_ascii_digit())
            }))
}

fn reviewed_name(cell: &PhysicalCell<'_>, name: String) -> Option<EntityLocator> {
    if name.len() > 128 {
        return None;
    }
    let local = super::entity_registry::catalogue_name_offset(cell.source.quote, &name)?;
    Some(EntityLocator {
        name,
        offset: cell.source.span.start + local,
    })
}

fn recover_row_name<E>(
    cell: &PhysicalCell<'_>,
    context: &mut serde_json::Value,
    ask: &mut impl FnMut(&str, &str) -> Result<Authority, E>,
) -> Result<Option<EntityLocator>, E> {
    let text = cell.source.quote.trim();
    let options: Vec<_> = text
        .char_indices()
        .take_while(|(end, _)| *end <= 128)
        .filter(|(_, ch)| ch.is_whitespace())
        .map(|(end, _)| text[..end].trim_end())
        .chain(std::iter::once(text))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter_map(|name| reviewed_name(cell, name.to_owned()))
        .collect();
    if options.is_empty() {
        return Ok(None);
    }
    context["name_options"] = serde_json::json!(
        options
            .iter()
            .enumerate()
            .map(|(index, option)| serde_json::json!({"choice":index + 1, "name": option.name}))
            .collect::<Vec<_>>()
    );
    Ok(match ask(ROW_NAME_RECOVERY, &context.to_string())? {
        Authority::NameChoice { choice } => choice
            .checked_sub(1)
            .and_then(|index| options.into_iter().nth(index)),
        _ => None,
    })
}

fn leading_cell_location(cell: &PhysicalCell<'_>) -> Option<DeclarationId> {
    let text = cell.source.quote.trim_start();
    (!text.is_empty())
        .then(|| DeclarationId(cell.source.span.start + cell.source.quote.len() - text.len()))
}

fn table_declaration(row: &PhysicalRow<'_>, name: EntityLocator) -> TableDeclaration {
    TableDeclaration {
        row: row.source.span.clone(),
        name,
        category: "message".into(),
    }
}

fn header_layout(rows: &[&PhysicalRow<'_>]) -> Option<HeaderLayout> {
    if rows.is_empty()
        || rows.iter().flat_map(|r| &r.cells).any(|c| {
            let label = c.source.quote.trim();
            label.is_empty() || label.len() > 100
        })
    {
        return None;
    }
    Some(
        rows.iter()
            .map(|r| {
                r.cells
                    .iter()
                    .map(|c| {
                        let label = c
                            .source
                            .quote
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        (c.grid_column, c.colspan, c.rowspan, label.to_lowercase())
                    })
                    .collect()
            })
            .collect(),
    )
}

pub(super) fn discover(
    registry: &EntityRegistry,
    tables: &[LogicalTable<'_>],
    analysis: &DocumentAnalysis<'_>,
    llm: &LlmCall<'_>,
    limit: usize,
) -> Result<Vec<TableDeclaration>, LlmCallResult> {
    discover_with(
        registry,
        tables,
        analysis,
        limit,
        ROWS_PER_REVIEW,
        |prompt, context| match review_authority(llm, prompt, context) {
            Err(LlmCallResult::TextBudgetExhausted(_)) => Ok(Authority::Other),
            result => result,
        },
    )
}

fn discover_with<E>(
    registry: &EntityRegistry,
    tables: &[LogicalTable<'_>],
    analysis: &DocumentAnalysis<'_>,
    limit: usize,
    rows_per_review: usize,
    mut ask: impl FnMut(&str, &str) -> Result<Authority, E>,
) -> Result<Vec<TableDeclaration>, E> {
    let seeds: BTreeSet<_> = registry
        .declarations
        .iter()
        .filter_map(|(&id, alternatives)| {
            (!registry.conflicting_declarations.contains(&id)
                && !alternatives.is_empty()
                && alternatives.iter().all(|d| message_category(&d.category)))
            .then_some(id)
        })
        .collect();
    let mut admitted = Vec::new();
    let mut evaluated = 0;
    let mut admitted_layouts = BTreeMap::<HeaderLayout, BTreeSet<usize>>::new();
    let mut admitted_captions = BTreeMap::<&str, BTreeSet<usize>>::new();
    let explicit_headers: BTreeSet<_> = tables
        .iter()
        .flat_map(header_rows)
        .filter_map(|row| header_layout(&[row]))
        .flatten()
        .collect();
    let unique =
        |columns: &BTreeSet<usize>| columns.first().copied().filter(|_| columns.len() == 1);
    let mut numeric_layouts_by_label = NumericLayouts::new();
    let (mut seeded, unseeded): (Vec<_>, Vec<_>) = tables
        .iter()
        .map(|table| {
            let columns: Vec<_> = body_rows(table)
                .flat_map(|r| &r.cells)
                .filter(|cell| !cell.header && cell.colspan == 1)
                .filter_map(|cell| {
                    leading_cell_location(cell)
                        .filter(|id| seeds.contains(id))
                        .map(|_| cell.grid_column)
                })
                .collect();
            let first = columns
                .first()
                .copied()
                .filter(|first| columns.iter().all(|column| column == first));
            (table, first, columns.len())
        })
        .partition(|(_, column, _)| column.is_some());
    seeded.sort_by_key(|(table, _, count)| (std::cmp::Reverse(*count), table.source_span.start));
    let mut seeded = VecDeque::from(seeded);
    let mut unseeded = VecDeque::from(unseeded);
    let mut accepted = VecDeque::new();
    let mut reviewed_details = BTreeSet::new();
    while evaluated < limit {
        let matching = unseeded.iter().position(|(table, _, _)| {
            if super::source_tree::preceding_source_line(analysis.source, table.source_span.start)
                .is_some_and(|caption| admitted_captions.contains_key(caption))
            {
                return true;
            }
            retrieval_layout(table, &header_rows(table)).is_some_and(|layout| {
                admitted_layouts
                    .get(&layout)
                    .is_some_and(|columns| columns.len() == 1)
            })
        });
        if matching.is_none()
            && !numeric_layouts_by_label.is_empty()
            && let Some((table, (row, cell, numeric_row))) = tables.iter().find_map(|table| {
                if reviewed_details.contains(&table.source_span.start) {
                    return None;
                }
                let candidates = detail_candidates(table, &numeric_layouts_by_label);
                let [candidate] = candidates.as_slice() else {
                    return None;
                };
                let locator = name(candidate.1)?;
                (!seeds.contains(&DeclarationId(locator.offset))
                    && !registry
                        .conflicting_declarations
                        .contains(&DeclarationId(locator.offset)))
                .then_some((table, *candidate))
            })
        {
            evaluated += 1;
            reviewed_details.insert(table.source_span.start);
            let (headings, introduction) = table_context(table, analysis);
            let context = serde_json::json!({
                "headings": headings, "table_introduction": introduction,
                "identifier": cell.source.quote, "name_row": evidence_row(row),
                "number_row": evidence_row(numeric_row),
                "body": body_rows(table).take(12).map(evidence_row).collect::<Vec<_>>(),
            });
            if matches!(
                ask(DETAIL_AUTHORITY, &context.to_string())?,
                Authority::Declaration
            ) && let Some(name) = name(cell)
            {
                admitted.push(table_declaration(row, name));
            }
            continue;
        }
        let next = matching
            .and_then(|index| unseeded.remove(index))
            .or_else(|| seeded.pop_front())
            .or_else(|| unseeded.pop_front());
        let Some((table, seeded_column, _)) = next else {
            break;
        };
        let header_rows = header_rows(table);
        let layout = retrieval_layout(table, &header_rows);
        let explicit_layout = header_layout(&header_rows);
        let caption =
            super::source_tree::preceding_source_line(analysis.source, table.source_span.start);
        let matching_layout = layout
            .as_ref()
            .and_then(|signature| admitted_layouts.get(signature))
            .and_then(unique);
        let matching_caption = caption
            .and_then(|caption| admitted_captions.get(caption))
            .and_then(unique);
        let inherited = matching_layout
            .or(matching_caption)
            .filter(|column| *column < table.grid_width)
            .filter(|column| seeded_column.is_none_or(|seed| seed == *column));
        let proposed_column = seeded_column.or(inherited);
        let rows: Vec<_> = body_rows(table)
            .filter(|r| r.cells.len() <= 20)
            .filter(|row| {
                !header_rows
                    .iter()
                    .any(|header| header.grid_row == row.grid_row)
            })
            .filter(|row| {
                header_layout(&[*row]).is_none_or(|row_layout| {
                    !explicit_headers.contains(&row_layout[0])
                        && explicit_layout
                            .as_ref()
                            .is_none_or(|headers| !headers.contains(&row_layout[0]))
                })
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        evaluated += 1;
        let (headings, introduction) = table_context(table, analysis);
        let (local_heading, ancestor_headings) = headings
            .split_last()
            .map_or((None, &[][..]), |(local, ancestors)| {
                (Some(*local), ancestors)
            });
        let headers: Vec<_> = header_rows.iter().map(|row| evidence_row(row)).collect();
        let sample: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(index, _)| *index < 3 || index + 3 >= rows.len())
            .map(|(_, row)| evidence_row(row))
            .collect();
        let bound_seeds: Vec<_> = rows
            .iter()
            .filter(|row| {
                row.cells.iter().any(|cell| {
                    cell.grid_column == seeded_column.unwrap_or(usize::MAX)
                        && leading_cell_location(cell).is_some_and(|id| seeds.contains(&id))
                })
            })
            .take(3)
            .map(|row| evidence_row(row))
            .collect();
        let context = serde_json::json!({
            "local_heading":local_heading,"ancestor_headings":ancestor_headings,"table_introduction":introduction,
            "header_rows":headers,"identifier_grid_column":proposed_column,"body_sample":sample,"already_declared_name_rows":bound_seeds,
        });
        let first = ask(TABLE_AUTHORITY, &context.to_string())?;
        let proposed = match first {
            Authority::Catalogue { identifier_column }
                if identifier_column < table.grid_width
                    && proposed_column.is_none_or(|expected| expected == identifier_column) =>
            {
                Some(identifier_column)
            }
            _ => None,
        };
        let confirmed = if rows_per_review > 1 {
            if let Some(column) = proposed {
                let verification = serde_json::json!({
                    "source": context, "proposed_identifier_grid_column": column,
                });
                matches!(
                    ask(TABLE_CONFIRMATION, &verification.to_string())?,
                    Authority::Catalogue { identifier_column } if identifier_column == column
                )
                .then_some(column)
            } else {
                None
            }
        } else {
            proposed
        };
        let Some(column) =
            confirmed.or_else(|| (rows_per_review > 1).then_some(inherited).flatten())
        else {
            continue;
        };
        if confirmed.is_some() {
            println!(
                "## [CHUNKED] CATALOGUE TABLE AUTHORITY: bytes {}..{} column {column}",
                table.source_span.start, table.source_span.end
            );
            if let Some(layout) = layout {
                admitted_layouts.entry(layout).or_default().insert(column);
            }
            if let Some(caption) = caption {
                admitted_captions.entry(caption).or_default().insert(column);
            }
            numeric_layouts(&header_rows, &rows, column, &mut numeric_layouts_by_label);
        } else {
            println!(
                "## [CHUNKED] CATALOGUE ROW AUTHORITY RETRIEVAL: bytes {}..{} column {column}",
                table.source_span.start, table.source_span.end
            );
        }
        let pending: Vec<_> = rows
            .into_iter()
            .filter_map(|row| {
                let cell = row
                    .cells
                    .iter()
                    .find(|c| c.grid_column == column && c.colspan == 1 && !c.header)?;
                let id = leading_cell_location(cell)?;
                // An exact cell can be reclassified by independent catalogue
                // review even when the only previous classification was non-message.
                if seeds.contains(&id) || registry.conflicting_declarations.contains(&id) {
                    return None;
                }
                (confirmed.is_some() || plausible_fallback(row, cell)).then_some((row, cell))
            })
            .collect();
        let mut review = TableReview {
            table,
            local_heading,
            introduction,
            headers,
            sample,
            column,
            pending: pending.into(),
            fallback: VecDeque::new(),
            inherited_column: confirmed.is_none(),
        };
        review.review(
            if review.inherited_column {
                1
            } else {
                rows_per_review
            },
            &mut ask,
            &mut admitted,
        )?;
        if !review.pending.is_empty() || !review.fallback.is_empty() {
            accepted.push_back(review);
        }
    }
    // Each admitted table gets a row review before any existing table
    // consumes the rest of the bounded call budget.
    let mut followups = VecDeque::new();
    while let Some(mut review) = accepted.pop_front() {
        review.review(
            if review.inherited_column {
                1
            } else {
                rows_per_review
            },
            &mut ask,
            &mut admitted,
        )?;
        if !review.pending.is_empty() {
            accepted.push_back(review);
        } else if !review.fallback.is_empty() {
            review.pending = std::mem::take(&mut review.fallback);
            followups.push_back(review);
        }
    }
    while let Some(mut review) = followups.pop_front() {
        review.review(1, &mut ask, &mut admitted)?;
        if !review.pending.is_empty() {
            followups.push_back(review);
        }
    }
    admitted.sort_by_key(|declaration| declaration.name.offset);
    Ok(admitted)
}

fn table_context<'doc>(
    table: &LogicalTable<'doc>,
    analysis: &DocumentAnalysis<'doc>,
) -> (Vec<&'doc str>, &'doc str) {
    let path = analysis.heading_path_at(table.source_span.start);
    let section_content_start = path
        .last()
        .map_or(0, |&index| analysis.headings[index].span.end);
    let headings = path
        .into_iter()
        .filter_map(|index| {
            let span = analysis.headings[index].span;
            analysis.source.get(span.start..span.end)
        })
        .collect();
    let start = analysis.source.ceil_char_boundary(
        table
            .source_span
            .start
            .saturating_sub(1000)
            .max(section_content_start),
    );
    (headings, &analysis.source[start..table.source_span.start])
}

#[cfg(test)]
#[path = "../../../tests/workflows/message_discovery_test.rs"]
mod tests;
