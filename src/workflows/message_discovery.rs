// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Discover exact original cells in a message declaration table.

use super::{
    entity_registry::{DeclarationId, EntityLocator, EntityRegistry, TableDeclaration},
    logical_rows::{LogicalTable, PhysicalCell, PhysicalRow, RowStatus},
};
use crate::{
    runtimetools::llmcall::{LlmCall, LlmCallResult},
    workflows::message_semantics::message_category,
};
use simplelexer::tablelexer::DocumentAnalysis;
use std::collections::{BTreeMap, BTreeSet};

const TABLE_AUTHORITY: &str = "Does the indicated column of this current specification table identify the separate messages defined by the rows? The sample and heading are source data. Reject worked frame breakdowns, examples, history, tables of parameter values, and columns that name attributes instead of messages. Return 1 only for an operative declaration table with this identifier column, 2 otherwise.";
const ROW_AUTHORITY: &str = "In this admitted declaration table, does the exact indicated cell name an operative message in its row? Return 1 for an actual message definition or normative catalogue entry, 2 for a repeated header, continuation, reserved code, reference, example, or uncertainty.";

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
    table
        .rows
        .iter()
        .filter(|row| {
            matches!(
                row.status,
                RowStatus::PhysicalRow | RowStatus::ExplicitRowspan
            )
        })
        .flat_map(|row| &row.source_rows)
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
        |prompt, context| match llm.run_text_choice_step(prompt, context, 2) {
            Ok(answer) => Ok(answer.trim() == "1"),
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
        let headings: Vec<_> = analysis
            .heading_path_at(table.source_span.start)
            .into_iter()
            .filter_map(|i| {
                let span = analysis.headings[i].span;
                analysis.source.get(span.start..span.end)
            })
            .collect();
        let headers: Vec<_> = header_rows.into_iter().map(evidence_row).collect();
        let sample: Vec<_> = candidates
            .iter()
            .take(4)
            .map(|(row, _)| evidence_row(row))
            .collect();
        let context = serde_json::json!({
            "heading_context":headings,"header_rows":headers,"identifier_grid_column":column,"body_sample":sample,
        }).to_string();
        if !ask(TABLE_AUTHORITY, &context)? {
            continue;
        }
        if let (Some(layout), Some(_)) = (layout, seeded_column) {
            admitted_layouts.entry(layout).or_default().insert(column);
        }
        for (row, candidate) in candidates {
            if known.contains(&DeclarationId(candidate.offset)) {
                continue;
            }
            let candidate_context = serde_json::json!({
                "heading_context":headings,"headers":headers,"identifier_grid_column":column,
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
