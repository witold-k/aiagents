// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Source-grounded table metadata for extraction prompts. The lexer recognizes
//! explicit syntax only; flattened PDF text remains an unresolved hypothesis.
//! All offsets refer to the *same* normalized input used for extraction.
use simplelexer::tablelexer::{DocumentAnalysis, DocumentChunk, RowKind, TableType};

pub(super) fn table_context(analysis: &DocumentAnalysis<'_>, start: usize, end: usize) -> String {
    let mut out = String::new();
    let mut table_count = 0usize;
    let mut row_count = 0usize;
    let mut omitted = false;
    for block in &analysis.blocks {
        let DocumentChunk::Table(table) = block else {
            continue;
        };
        if table.span.end <= start || table.span.start >= end {
            continue;
        }
        // Never pass cells from outside the source window as apparent evidence.
        let rows: Vec<_> = table
            .rows
            .iter()
            .filter(|row| {
                row.span.start >= start && row.span.end <= end && row.kind != RowKind::Separator
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        if table_count == 4 || row_count >= 24 {
            omitted = true;
            break;
        }
        table_count += 1;
        let kind = match table.table_type {
            TableType::Markdown => "Markdown",
            TableType::Html => "HTML",
        };
        let grid = table.audit_grid();
        out.push_str(&format!(
            "TABLE {}: syntax={} source_bytes={}..{} columns={} (explicit syntax only)\n",
            table_count, kind, table.span.start, table.span.end, grid.width
        ));
        for row in rows {
            if row_count == 24 {
                omitted = true;
                break;
            }
            row_count += 1;
            out.push_str(&format!(
                "  ROW source_bytes={}..{} kind={:?}",
                row.span.start, row.span.end, row.kind
            ));
            for cell in row.cells.iter().take(12) {
                let snippet: String = cell.text.chars().take(100).collect();
                let snippet = snippet.replace(['\n', '\r'], " ");
                out.push_str(&format!(
                    " | cell[{}] bytes={}..{} rowspan={} colspan={} text={:?}",
                    cell.column,
                    cell.span.start,
                    cell.span.end,
                    cell.rowspan,
                    cell.colspan,
                    snippet
                ));
            }
            out.push('\n');
        }
        if !grid.issues.is_empty() {
            out.push_str(&format!(
                "  GRID REVIEW: {} possible structural issues; do not infer missing cells\n",
                grid.issues.len()
            ));
        }
    }
    if omitted {
        out.push_str("TRUNCATED: further table rows or tables omitted; absence here does not imply absence in SOURCE.\n");
    }
    if out.is_empty() {
        return String::new();
    }
    format!(
        "=== EXPLICIT TABLE STRUCTURE (simplelexer, source-window-only) ===\n\
         The following metadata describes only syntax observed in the SOURCE window.\n\
         It is NOT a source quote or an identity declaration. Cite only SOURCE segment IDs.\n\
         Do not infer missing cells, row ownership, or message identity.\n{}\n",
        out
    )
}

#[derive(Debug, serde::Serialize)]
pub(super) struct DelimiterContinuation<'a> {
    table_start: usize,
    pub(super) earlier_row: usize,
    pub(super) later_row: usize,
    pub(super) column: usize,
    pub(super) earlier_cell_index: usize,
    pub(super) later_cell_index: usize,
    pub(super) earlier_cell: &'a str,
    pub(super) later_cell: &'a str,
    earlier_normalized_span: [usize; 2],
    later_normalized_span: [usize; 2],
    earlier_original_span: Option<[usize; 2]>,
    later_original_span: Option<[usize; 2]>,
    relation: &'static str,
    evidence_kind: &'static str,
    pub(super) decoded_fragment: String,
    semantic_verified: bool,
}

/// Find delimiter fragments only in unmerged origins in the same logical
/// column of adjacent body rows. Original coordinates require exact mapping.
pub(super) fn delimiter_continuation_candidates<'a>(
    analysis: &DocumentAnalysis<'a>,
    original: &DocumentAnalysis<'_>,
    normalized: &simplelexer::tablelexer::NormalizedTableText,
    pre_normalized: &str,
) -> Vec<DelimiterContinuation<'a>> {
    use simplelexer::tablelexer::GridSlot;

    let original_span = |span: [usize; 2]| {
        let quote = analysis.source.get(span[0]..span[1])?;
        if normalized.text.get(span[0]..span[1]) != Some(quote) {
            return None;
        }
        let (begin, end, exact) = super::message_identity::original_source_span(
            original,
            normalized,
            pre_normalized,
            span[0],
            quote,
        )
        .ok()?;
        exact.then_some([begin, end])
    };
    let mut candidates = Vec::new();
    for item in &analysis.tables {
        let table = analysis.table(item);
        let grid = &item.grid;
        for (index, pair) in table.rows.windows(2).enumerate() {
            let (earlier, later) = (&pair[0], &pair[1]);
            if earlier.kind != RowKind::Body || later.kind != RowKind::Body {
                continue;
            }
            for column in 0..grid.width {
                let (GridSlot::Origin(left), GridSlot::Origin(right)) =
                    (grid.cell_at(index, column), grid.cell_at(index + 1, column))
                else {
                    continue;
                };
                if left.rowspan != 1
                    || left.colspan != 1
                    || right.rowspan != 1
                    || right.colspan != 1
                {
                    continue;
                }
                let a = &earlier.cells[left.cell];
                let b = &later.cells[right.cell];
                let Some(fragment) =
                    crate::utils::stringutils::encoded_angle_continuation(a.text, b.text)
                else {
                    continue;
                };
                let earlier_span = [a.span.start, a.span.end];
                let later_span = [b.span.start, b.span.end];
                candidates.push(DelimiterContinuation {
                    table_start: table.span.start,
                    earlier_row: earlier.span.start,
                    later_row: later.span.start,
                    column,
                    earlier_cell_index: left.cell,
                    later_cell_index: right.cell,
                    earlier_cell: a.text,
                    later_cell: b.text,
                    earlier_normalized_span: earlier_span,
                    later_normalized_span: later_span,
                    earlier_original_span: original_span(earlier_span),
                    later_original_span: original_span(later_span),
                    relation: "text_continuation",
                    evidence_kind: "encoded_angle_delimiter",
                    decoded_fragment: fragment,
                    semantic_verified: false,
                });
            }
        }
    }
    candidates
}

#[cfg(test)]
#[path = "../../tests/workflows/table_context_test.rs"]
mod tests;
