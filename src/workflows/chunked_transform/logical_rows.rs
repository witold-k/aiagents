// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Logical row groups grounded in explicit source grid relationships.

use std::collections::BTreeSet;
use std::ops::Range;

use serde::{Deserialize, Serialize};
use simplelexer::tablelexer::{DocumentAnalysis, RowKind, Span, TableType};

#[derive(Debug, Serialize)]
pub(super) struct SourceFragment<'a> {
    pub span: Range<usize>,
    pub quote: &'a str,
}

impl<'a> SourceFragment<'a> {
    fn new(source: &'a str, span: Span) -> Self {
        let span = span.start..span.end;
        Self {
            quote: &source[span.clone()],
            span,
        }
    }
}

#[derive(Debug, Serialize)]
pub(super) struct PhysicalCell<'a> {
    pub source: SourceFragment<'a>,
    pub physical_column: usize,
    pub grid_column: usize,
    pub rowspan: usize,
    pub colspan: usize,
    pub header: bool,
}

#[derive(Debug, Serialize)]
pub(super) struct PhysicalRow<'a> {
    pub source: SourceFragment<'a>,
    pub grid_row: usize,
    pub cells: Vec<PhysicalCell<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum RowStatus {
    PhysicalRow,
    ExplicitRowspan,
    Header,
    Separator,
    RepeatedHeaderCandidate,
    Unresolved,
}

#[derive(Debug, Serialize)]
pub(super) struct LogicalRow<'a> {
    pub status: RowStatus,
    pub source_rows: Vec<PhysicalRow<'a>>,
}

#[derive(Debug, Serialize)]
pub(super) struct LogicalTable<'a> {
    pub source_span: Range<usize>,
    pub grid_width: usize,
    pub rows: Vec<LogicalRow<'a>>,
}

#[derive(Debug)]
struct RowspanRegion {
    rows: Range<usize>,
    ambiguous: bool,
}

fn rowspan_regions(spans: BTreeSet<(usize, usize)>, row_count: usize) -> Vec<RowspanRegion> {
    let mut regions: Vec<RowspanRegion> = Vec::new();
    for (start, end) in spans {
        let end_in_table = end.min(row_count);
        if let Some(previous) = regions.last_mut()
            && start < previous.rows.end
        {
            // Identical ranges were deduplicated. Intersecting ranges do
            // not establish a single unambiguous group boundary.
            previous.rows.end = previous.rows.end.max(end_in_table);
            previous.ambiguous = true;
        } else {
            regions.push(RowspanRegion {
                rows: start..end_in_table,
                ambiguous: end > row_count,
            });
        }
    }
    regions
}

/// Cite cells connected to an occurrence by the existing unambiguous logical
/// row grouping. Each cell retains its own original source coordinates.
pub(super) fn related_cell_spans(
    tables: &[LogicalTable<'_>],
    at: usize,
) -> impl Iterator<Item = Range<usize>> {
    tables
        .iter()
        .filter(move |table| table.source_span.contains(&at))
        .flat_map(|table| &table.rows)
        .filter(move |row| {
            row.status == RowStatus::ExplicitRowspan
                && row
                    .source_rows
                    .iter()
                    .any(|physical| physical.source.span.contains(&at))
        })
        .flat_map(|row| &row.source_rows)
        .flat_map(|physical| &physical.cells)
        .filter(|cell| !cell.header && !cell.source.quote.trim().is_empty())
        .map(|cell| cell.source.span.clone())
}

/// Cells from earlier physical rows whose explicit rowspan covers the
/// current physical row in an unambiguous logical group.
pub(super) fn spanning_cell_spans(
    tables: &[LogicalTable<'_>],
    at: usize,
) -> impl Iterator<Item = Range<usize>> {
    tables
        .iter()
        .filter(move |table| table.source_span.contains(&at))
        .flat_map(|table| &table.rows)
        .filter(|row| row.status == RowStatus::ExplicitRowspan)
        .flat_map(move |row| {
            let operative = row
                .source_rows
                .iter()
                .find(|row| row.source.span.contains(&at));
            row.source_rows.iter().flat_map(move |origin| {
                origin.cells.iter().filter(move |cell| {
                    !cell.header
                        && operative.is_some_and(|row| {
                            origin.grid_row < row.grid_row
                                && row.grid_row < origin.grid_row + cell.rowspan
                        })
                })
            })
        })
        .map(|cell| cell.source.span.clone())
}

/// Return original header cells overlapping the columns of a resolved body
/// row. Repeated headers and conflicting grids lack a reliable association.
pub(super) fn header_cell_spans(
    tables: &[LogicalTable<'_>],
    at: usize,
) -> impl Iterator<Item = Range<usize>> {
    tables
        .iter()
        .filter(move |table| table.source_span.contains(&at))
        .flat_map(move |table| {
            let row = table.rows.iter().find(|row| {
                matches!(
                    row.status,
                    RowStatus::PhysicalRow | RowStatus::ExplicitRowspan
                ) && row
                    .source_rows
                    .iter()
                    .any(|physical| physical.source.span.contains(&at))
            });
            let has_repeated_header = table
                .rows
                .iter()
                .any(|row| row.status == RowStatus::RepeatedHeaderCandidate);
            table
                .rows
                .iter()
                .filter(move |header| !has_repeated_header && header.status == RowStatus::Header)
                .flat_map(|header| &header.source_rows)
                .flat_map(|header| &header.cells)
                .filter(move |header| {
                    !header.source.quote.trim().is_empty()
                        && row.is_some_and(|row| {
                            row.source_rows
                                .iter()
                                .flat_map(|physical| &physical.cells)
                                .any(|cell| {
                                    header.grid_column < cell.grid_column + cell.colspan
                                        && cell.grid_column < header.grid_column + header.colspan
                                })
                        })
                })
                .map(|header| header.source.span.clone())
        })
}

/// Each physical cell is emitted once. Its grid interval describes coverage
/// over rows and columns without copying the cell into covered positions.
pub(super) fn reconstruct<'a>(analysis: &DocumentAnalysis<'a>) -> Vec<LogicalTable<'a>> {
    analysis
        .tables
        .iter()
        .map(|item| {
            let table = analysis.table(item);
            let source = analysis.source;
            let grid = &item.grid;
            let mut issues = vec![false; table.rows.len()];
            for issue in &grid.issues {
                issues[issue.row] = true;
            }

            let header = table.rows.first().filter(|row| row.kind == RowKind::Header);
            let mut statuses = Vec::with_capacity(table.rows.len());
            let mut physical = Vec::with_capacity(table.rows.len());
            for (grid_row, row) in table.rows.iter().enumerate() {
                let status = match row.kind {
                    RowKind::Header => RowStatus::Header,
                    RowKind::Separator => RowStatus::Separator,
                    RowKind::Body
                        if table.table_type == TableType::Markdown
                            && header.is_some_and(|header| {
                                header
                                    .cells
                                    .iter()
                                    .map(|cell| cell.text.trim())
                                    .eq(row.cells.iter().map(|cell| cell.text.trim()))
                            }) =>
                    {
                        RowStatus::RepeatedHeaderCandidate
                    }
                    RowKind::Body
                        if issues[grid_row]
                            || row.cells.iter().any(|cell| cell.text.trim().is_empty()) =>
                    {
                        RowStatus::Unresolved
                    }
                    RowKind::Body => RowStatus::PhysicalRow,
                };
                statuses.push(status);
                physical.push(PhysicalRow {
                    source: SourceFragment::new(source, row.span),
                    grid_row,
                    cells: Vec::with_capacity(row.cells.len()),
                });
            }

            let mut spans = BTreeSet::new();
            for placement in &grid.placements {
                let cell = &table.rows[placement.row].cells[placement.cell];
                physical[placement.row].cells.push(PhysicalCell {
                    source: SourceFragment::new(source, placement.span),
                    physical_column: cell.column,
                    grid_column: placement.column,
                    rowspan: placement.rowspan,
                    colspan: placement.colspan,
                    header: cell.header,
                });
                if placement.rowspan > 1 {
                    spans.insert((
                        placement.row,
                        placement.row.saturating_add(placement.rowspan),
                    ));
                }
            }

            let mut groups = vec![1; physical.len()];
            for region in rowspan_regions(spans, physical.len()) {
                let range = region.rows;
                if region.ambiguous
                    || range
                        .clone()
                        .any(|row| issues[row] || table.rows[row].kind != RowKind::Body)
                {
                    for status in &mut statuses[range] {
                        if *status == RowStatus::PhysicalRow {
                            *status = RowStatus::Unresolved;
                        }
                    }
                } else {
                    statuses[range.start] = RowStatus::ExplicitRowspan;
                    groups[range.start] = range.len();
                }
            }

            let mut input = physical.into_iter();
            let mut rows = Vec::new();
            while let Some(first) = input.next() {
                let index = first.grid_row;
                let source_rows = std::iter::once(first)
                    .chain(input.by_ref().take(groups[index] - 1))
                    .collect();
                rows.push(LogicalRow {
                    status: statuses[index],
                    source_rows,
                });
            }
            LogicalTable {
                source_span: table.span.start..table.span.end,
                grid_width: grid.width,
                rows,
            }
        })
        .collect()
}
