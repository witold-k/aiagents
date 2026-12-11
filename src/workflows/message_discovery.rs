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
use std::collections::{BTreeMap, BTreeSet};

const TABLE_AUTHORITY: &str = r#"Classify the purpose of this exact table, using its introduction and data. A current list of command names or a table defining message types has role catalogue. Individual fields of one example frame, a revision changelog and parameter value tables have role other. The nearest heading provides context. An ancestor heading only matters if its subject applies to this table. Return exactly {"role":"catalogue","identifier_column":0} with the actual zero-based grid column containing the message names or labels, or {"role":"other"}. Use other if uncertain."#;
const ROW_AUTHORITY: &str = r#"Classify the candidate cell of this admitted catalogue. A row that defines this candidate or lists its command name is a declaration. Judge whether this row itself is reserved or unassigned. A header, continuation, actual example, or reference to a different message is other. Return exactly {"role":"declaration"} or {"role":"other"}. Use other if uncertain."#;

#[derive(Deserialize)]
#[serde(tag = "role", rename_all = "snake_case", deny_unknown_fields)]
enum Authority {
    Catalogue { identifier_column: usize },
    Declaration,
    Other,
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
    let rows: Vec<_> = table
        .rows
        .iter()
        .take_while(|r| matches!(r.status, RowStatus::Header | RowStatus::Separator))
        .filter(|r| r.status == RowStatus::Header)
        .flat_map(|r| &r.source_rows)
        .take(4)
        .collect();
    if rows.is_empty() {
        body_rows(table).take(1).collect()
    } else {
        rows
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
        |prompt, context| match llm.run_text_step_limited_with_temperature(
            prompt,
            context,
            llm.max_tokens().min(160),
            0.0,
        ) {
            Ok(answer) => Ok(
                match serde_json::from_str::<Authority>(&strip_code_fences(&answer)) {
                    Ok(Authority::Catalogue { identifier_column }) if prompt == TABLE_AUTHORITY => {
                        serde_json::from_str::<serde_json::Value>(context).is_ok_and(|value| {
                            value["identifier_grid_column"].as_u64()
                                == u64::try_from(identifier_column).ok()
                        })
                    }
                    Ok(Authority::Declaration) if prompt == ROW_AUTHORITY => true,
                    _ => false,
                },
            ),
            Err(LlmCallResult::BlankTextCompletion) => Ok(false),
            Err(error) => Err(error),
        },
    )
}

fn discover_with<E>(
    registry: &EntityRegistry,
    tables: &[LogicalTable<'_>],
    analysis: &DocumentAnalysis<'_>,
    limit: usize,
    mut ask: impl FnMut(&str, &str) -> Result<bool, E>,
) -> Result<Vec<TableDeclaration>, E> {
    let known: BTreeSet<_> = registry.declarations.keys().copied().collect();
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
    for (table, seeded_column) in seeded.into_iter().chain(unseeded) {
        if evaluated == limit {
            break;
        }
        let header_rows = header_rows(table);
        let layout = header_layout(&header_rows);
        let column = seeded_column.or_else(|| {
            let columns = admitted_layouts.get(layout.as_ref()?)?;
            (columns.len() == 1).then(|| *columns.first().unwrap())
        });
        let Some(column) = column else { continue };
        let candidates: Vec<_> = body_rows(table)
            .filter(|r| r.cells.len() <= 20)
            .filter(|row| {
                !header_rows
                    .iter()
                    .any(|header| header.grid_row == row.grid_row)
            })
            .filter(|row| {
                header_layout(&[*row]).is_none_or(|row_layout| {
                    layout
                        .as_ref()
                        .is_none_or(|headers| !headers.contains(&row_layout[0]))
                })
            })
            .filter_map(|row| {
                let cell = row
                    .cells
                    .iter()
                    .find(|c| c.grid_column == column && c.colspan == 1 && !c.header)?;
                let candidate = name(cell)?;
                Some((row, candidate))
            })
            .collect();
        if candidates.is_empty() {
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
        let sample: Vec<_> = candidates
            .iter()
            .take(4)
            .map(|(row, _)| evidence_row(row))
            .collect();
        let bound_seeds: Vec<_> = candidates
            .iter()
            .filter(|(_, locator)| seeds.contains(&DeclarationId(locator.offset)))
            .take(3)
            .map(|(row, _)| evidence_row(row))
            .collect();
        let context = serde_json::json!({
            "local_heading":local_heading,"ancestor_headings":ancestor_headings,"table_introduction":introduction,
            "header_rows":headers,"identifier_grid_column":column,"body_sample":sample,"already_declared_name_rows":bound_seeds,
        }).to_string();
        if !ask(TABLE_AUTHORITY, &context)? {
            continue;
        }
        if let (Some(layout), Some(_)) = (layout, seeded_column) {
            admitted_layouts.entry(layout).or_default().insert(column);
        }
        for (row, candidate) in candidates {
            let id = DeclarationId(candidate.offset);
            let revisit_category = registry.category_disagreements.contains(&id)
                && !registry.conflicting_declarations.contains(&id);
            if known.contains(&id) && !revisit_category {
                continue;
            }
            let candidate_context = serde_json::json!({
                "local_heading":local_heading,"table_introduction":introduction,
                "headers":headers,"identifier_grid_column":column,
                "candidate_cell":candidate.name,"row":evidence_row(row)
            })
            .to_string();
            if ask(ROW_AUTHORITY, &candidate_context)? {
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
