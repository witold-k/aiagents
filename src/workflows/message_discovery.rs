// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Discover exact original cells in a message declaration table.

use super::{
    entity_registry::{DeclarationId, EntityLocator, EntityRegistry, TableDeclaration},
    logical_rows::{LogicalTable, PhysicalCell, PhysicalRow, RowStatus},
};
use crate::{
    runtimetools::llmcall::{LlmCall, LlmCallResult},
    utils::stringutils::strip_code_fences,
    workflows::message_semantics::message_category,
};
use serde::Deserialize;
use simplelexer::tablelexer::DocumentAnalysis;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(super) const TABLE_AUTHORITY: &str = r#"Classify the purpose of this exact table, using its introduction and data. A current catalogue identifies entire application messages, commands or response types. An enumeration used inside a message, including status, error, state or flag codes, is a parameter value table even if its values are called codes or identifiers. A packet header layout, example frame and revision log also have role other. The nearest heading provides context. Allow an identifier column selected from a combined identifier-and-description column. Return exactly {"role":"catalogue","identifier_column":0} with the actual zero-based grid column containing independent message names or labels, or {"role":"other"}. Use other if uncertain."#;
const ROW_AUTHORITY: &str = r#"Classify the candidate cell of this admitted catalogue using its actual row and the leading rows for comparison. A current row that defines an identifier or lists its command name is a declaration. Treat a row of column labels as a header even when its cells are formatted as body cells. Do not copy a heading, descriptive text, reserved label or reference as a command name. Return exactly {"role":"declaration"} if the entire candidate cell is the identifier, or {"role":"named_declaration","name":"exact leading identifier"} if the same cell begins with an identifier followed by separately spaced description. Return {"role":"reserved"} for reserved or unassigned identifiers, {"role":"reference"} for a reference to a different message, and {"role":"other"} for headers, continuations, examples or uncertainty."#;

#[derive(Deserialize)]
#[serde(tag = "role", rename_all = "snake_case", deny_unknown_fields)]
enum Authority {
    Catalogue { identifier_column: usize },
    Declaration,
    NamedDeclaration { name: String },
    Reserved,
    Reference,
    Other,
}

fn review_authority(
    llm: &LlmCall<'_>,
    prompt: &str,
    context: &str,
) -> Result<Authority, LlmCallResult> {
    match llm.run_semantic_text_step(
        prompt,
        context,
        llm.max_tokens().min(160),
        prompt == ROW_AUTHORITY,
    ) {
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
                    // A name plus an isolated annotation is insufficient for recovery.
                    complete
                        && row
                            .cells
                            .iter()
                            .filter(|cell| !cell.source.quote.trim().is_empty())
                            .take(3)
                            .count()
                            == 3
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
            "text": cell.source.quote.chars().take(400).collect::<String>(),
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
    let (seeded, unseeded): (Vec<_>, Vec<_>) = tables
        .iter()
        .filter_map(|table| {
            let columns: BTreeSet<_> = body_rows(table)
                .flat_map(|r| &r.cells)
                .filter(|cell| !cell.header && cell.colspan == 1)
                .filter_map(|cell| {
                    name(cell)
                        .filter(|n| seeds.contains(&DeclarationId(n.offset)))
                        .map(|_| cell.grid_column)
                })
                .collect();
            (columns.len() <= 1).then(|| (table, columns.first().copied()))
        })
        .partition(|(_, column)| column.is_some());
    let mut seeded = VecDeque::from(seeded);
    let mut unseeded = VecDeque::from(unseeded);
    while evaluated < limit {
        let next = seeded.pop_front().or_else(|| {
            let matching = unseeded.iter().position(|(table, _)| {
                retrieval_layout(table, &header_rows(table)).is_some_and(|layout| {
                    admitted_layouts
                        .get(&layout)
                        .is_some_and(|columns| columns.len() == 1)
                })
            });
            matching
                .and_then(|index| unseeded.remove(index))
                .or_else(|| unseeded.pop_front())
        });
        let Some((table, seeded_column)) = next else {
            break;
        };
        let header_rows = header_rows(table);
        let layout = retrieval_layout(table, &header_rows);
        let explicit_layout = header_layout(&header_rows);
        let proposed_column = seeded_column.or_else(|| {
            let columns = admitted_layouts.get(layout.as_ref()?)?;
            (columns.len() == 1).then(|| *columns.first().unwrap())
        });
        let rows: Vec<_> = body_rows(table)
            .filter(|r| r.cells.len() <= 20)
            .filter(|row| {
                !header_rows
                    .iter()
                    .any(|header| header.grid_row == row.grid_row)
            })
            .filter(|row| {
                header_layout(&[*row]).is_none_or(|row_layout| {
                    explicit_layout
                        .as_ref()
                        .is_none_or(|headers| !headers.contains(&row_layout[0]))
                })
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        evaluated += 1;
        let heading_path = analysis.heading_path_at(table.source_span.start);
        let section_content_start = heading_path
            .last()
            .map_or(0, |&i| analysis.headings[i].span.end);
        let headings: Vec<_> = heading_path
            .into_iter()
            .filter_map(|i| {
                let span = analysis.headings[i].span;
                analysis.source.get(span.start..span.end)
            })
            .collect();
        let (local_heading, ancestor_headings) = headings
            .split_last()
            .map_or((None, &[][..]), |(local, ancestors)| {
                (Some(*local), ancestors)
            });
        let start = analysis.source.ceil_char_boundary(
            table
                .source_span
                .start
                .saturating_sub(1000)
                .max(section_content_start),
        );
        let introduction = &analysis.source[start..table.source_span.start];
        let headers: Vec<_> = header_rows.into_iter().map(evidence_row).collect();
        let sample: Vec<_> = rows.iter().take(4).map(|row| evidence_row(row)).collect();
        let bound_seeds: Vec<_> = rows
            .iter()
            .filter(|row| {
                row.cells.iter().any(|cell| {
                    cell.grid_column == seeded_column.unwrap_or(usize::MAX)
                        && name(cell)
                            .is_some_and(|locator| seeds.contains(&DeclarationId(locator.offset)))
                })
            })
            .take(3)
            .map(|row| evidence_row(row))
            .collect();
        let context = serde_json::json!({
            "local_heading":local_heading,"ancestor_headings":ancestor_headings,"table_introduction":introduction,
            "header_rows":headers,"identifier_grid_column":proposed_column,"body_sample":sample,"already_declared_name_rows":bound_seeds,
        }).to_string();
        let Authority::Catalogue {
            identifier_column: column,
        } = ask(TABLE_AUTHORITY, &context)?
        else {
            continue;
        };
        if column >= table.grid_width || proposed_column.is_some_and(|expected| expected != column)
        {
            continue;
        }
        if let Some(layout) = layout {
            admitted_layouts.entry(layout).or_default().insert(column);
        }
        for row in rows {
            let Some(cell) = row
                .cells
                .iter()
                .find(|c| c.grid_column == column && c.colspan == 1 && !c.header)
            else {
                continue;
            };
            let candidate = name(cell);
            let leading = cell.source.quote.trim_start();
            if leading.is_empty() {
                continue;
            }
            let id =
                DeclarationId(cell.source.span.start + cell.source.quote.len() - leading.len());
            // An exact cell can be reclassified by independent catalogue
            // review even when the only previous classification was non-message.
            if seeds.contains(&id) || registry.conflicting_declarations.contains(&id) {
                continue;
            }
            let candidate_context = serde_json::json!({
                "local_heading":local_heading,"table_introduction":introduction,
                "headers":headers,"identifier_grid_column":column,
                "candidate_cell":leading.trim_end().chars().take(400).collect::<String>(),
                "leading_rows":sample,"row":evidence_row(row)
            })
            .to_string();
            let admitted_name = match ask(ROW_AUTHORITY, &candidate_context)? {
                Authority::Declaration => candidate,
                Authority::NamedDeclaration { name } if name.len() <= 128 => {
                    super::entity_registry::catalogue_name_offset(cell.source.quote, &name).map(
                        |local| EntityLocator {
                            name,
                            offset: cell.source.span.start + local,
                        },
                    )
                }
                _ => None,
            };
            if let Some(candidate) = admitted_name {
                admitted.push(TableDeclaration {
                    row: row.source.span.clone(),
                    name: candidate,
                    category: "message".into(),
                });
            }
        }
    }
    Ok(admitted)
}

#[cfg(test)]
#[path = "../../tests/workflows/message_discovery_test.rs"]
mod tests;
