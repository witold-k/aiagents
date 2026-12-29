// SPDX-License-Identifier: Apache-2.0

//! Independent physical occurrence inventory. The input is the original UTF-8
//! document alone. Coordinates are half-open byte ranges, including markup.

use super::fixtures::{Result, sha, write};
use serde::Serialize;
use simplelexer::tablelexer::DocumentAnalysis;
use std::{fs, path::Path};

pub(super) type Span = [usize; 2];

/// Merge overlaps and adjacency; repeated witnesses contribute no extra bytes.
pub(super) fn union(mut spans: Vec<Span>) -> Vec<Span> {
    spans.retain(|[start, end]| start < end);
    spans.sort_unstable();
    let mut result: Vec<Span> = Vec::new();
    for [start, end] in spans {
        if let Some(last) = result.last_mut()
            && last[1] >= start
        {
            last[1] = last[1].max(end);
        } else {
            result.push([start, end]);
        }
    }
    result
}

#[derive(Serialize)]
pub(super) struct Cell {
    pub(super) span: Span,
    pub(super) row: usize,
    pub(super) column: usize,
    pub(super) extent: [usize; 2],
}

#[derive(Serialize)]
pub(super) struct Table {
    pub(super) span: Span,
    pub(super) rows: Vec<Span>,
    pub(super) cells: Vec<Cell>,
    pub(super) placement_issues: usize,
}

#[derive(Serialize)]
pub(super) struct Passage {
    pub(super) span: Span,
    pub(super) role: &'static str,
}

#[derive(Serialize)]
pub(super) struct Atlas {
    pub(super) source_sha256: String,
    pub(super) source_bytes: usize,
    pub(super) tables: Vec<Table>,
    pub(super) passages: Vec<Passage>,
    pub(super) substantive_union: Vec<Span>,
    pub(super) structural_or_whitespace: Vec<Span>,
}

fn passages(source: &str, tables: &[Table]) -> Vec<Passage> {
    let mut passages = Vec::new();
    let mut cursor = 0;
    let mut fenced = false;
    for [start, end] in union(tables.iter().map(|t| t.span).collect())
        .into_iter()
        .chain([[source.len(), source.len()]])
    {
        for line in source[cursor..start].split_inclusive('\n') {
            let fragment = line.trim();
            if !fragment.is_empty() {
                let left = cursor + line.len() - line.trim_start().len();
                let role = if fragment.starts_with("```") {
                    fenced = !fenced;
                    "fence"
                } else if fenced {
                    "literal_line"
                } else if fragment.starts_with('#') {
                    "heading"
                } else {
                    "prose_or_example"
                };
                passages.push(Passage {
                    span: [left, left + fragment.len()],
                    role,
                });
            }
            cursor += line.len();
        }
        cursor = end;
    }
    passages
}

pub(super) fn inventory(source: &str, hash: String) -> Atlas {
    let analysis = DocumentAnalysis::parse(source);
    let tables: Vec<_> = analysis
        .tables
        .iter()
        .map(|item| {
            let table = analysis.table(item);
            let cells = item
                .grid
                .placements
                .iter()
                .map(|p| Cell {
                    span: [p.span.start, p.span.end],
                    row: p.row,
                    column: p.column,
                    extent: [p.rowspan, p.colspan],
                })
                .collect();
            Table {
                span: [table.span.start, table.span.end],
                rows: table
                    .rows
                    .iter()
                    .map(|r| [r.span.start, r.span.end])
                    .collect(),
                cells,
                placement_issues: item.grid.issues.len(),
            }
        })
        .collect();
    let passages = passages(source, &tables);
    let substantive_union = union(
        passages
            .iter()
            .map(|p| p.span)
            .chain(tables.iter().flat_map(|t| t.cells.iter().map(|c| c.span)))
            .collect(),
    );
    let mut structural_or_whitespace = Vec::new();
    let mut cursor = 0;
    for [left, right] in substantive_union
        .iter()
        .copied()
        .chain([[source.len(), source.len()]])
    {
        if cursor < left {
            structural_or_whitespace.push([cursor, left]);
        }
        cursor = right;
    }
    Atlas {
        source_sha256: hash,
        source_bytes: source.len(),
        tables,
        passages,
        substantive_union,
        structural_or_whitespace,
    }
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [source, output] = args else {
        return Err("Usage: source-atlas SOURCE OUTPUT".into());
    };
    let path = Path::new(source);
    let atlas = inventory(&fs::read_to_string(path)?, sha(path)?);
    write(Path::new(output), &serde_json::to_value(atlas)?)
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/source_atlas_test.rs"]
mod tests;
