// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Source occurrences that qualify a projected message's catalogue authority.

use super::*;

struct Cell<'a> {
    column: usize,
    rowspan: usize,
    span: &'a Range<usize>,
    quote: &'a str,
    header: bool,
}

struct Row<'a> {
    grid_row: usize,
    table: &'a str,
    logical: &'a str,
    cells: Vec<Cell<'a>>,
}

pub(super) struct Catalogue<'a> {
    rows: Vec<Row<'a>>,
    nodes: BTreeMap<&'a str, &'a NodeData>,
    logical: BTreeMap<&'a str, Vec<usize>>,
    declaration_cells: BTreeMap<&'a str, Vec<(usize, usize)>>,
    repeated_leading: BTreeSet<usize>,
    revision_sections: Vec<&'a Range<usize>>,
    sections: Vec<&'a Range<usize>>,
}

#[derive(Serialize)]
pub(super) struct SourceRegion<'a> {
    table_span: &'a Range<usize>,
    anchored_body_rows: usize,
    body_rows: usize,
    unanchored_rows: Vec<usize>,
    signals: Vec<&'static str>,
}

#[derive(Serialize)]
pub(super) struct SourceCoverage<'a> {
    tables_examined: usize,
    tables_with_message_anchors: usize,
    suspicious_regions: Vec<SourceRegion<'a>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum DeclarationRole {
    Candidate,
    Header,
    AmbiguousLeadingRow,
    Historical,
}

impl<'a> Catalogue<'a> {
    pub(super) fn from_graph(graph: &'a SemanticGraph) -> Self {
        let nodes: BTreeMap<_, _> = graph
            .nodes
            .iter()
            .map(|node| (node.id.as_str(), &node.data))
            .collect();
        let parents: BTreeMap<_, _> = graph
            .edges
            .iter()
            .filter(|edge| edge.relation == EdgeKind::Contains)
            .map(|edge| (edge.to.as_str(), edge.from.as_str()))
            .collect();
        let mut physical = BTreeMap::<&str, Row<'_>>::new();
        for edge in &graph.edges {
            if !matches!(
                edge.relation,
                EdgeKind::Evidence {
                    role: EvidenceRole::TableCell,
                    ..
                }
            ) {
                continue;
            }
            let Some(NodeData::Cell {
                grid_column,
                rowspan,
                header,
                ..
            }) = nodes.get(edge.from.as_str())
            else {
                continue;
            };
            let Some(NodeData::Evidence { span, quote }) = nodes.get(edge.to.as_str()) else {
                continue;
            };
            let Some(row_id) = parents.get(edge.from.as_str()) else {
                continue;
            };
            let Some(logical) = parents.get(row_id).copied() else {
                continue;
            };
            let (Some(NodeData::PhysicalRow { grid_row }), Some(table)) =
                (nodes.get(row_id), parents.get(logical).copied())
            else {
                continue;
            };
            let row = physical.entry(row_id).or_insert_with(|| Row {
                grid_row: *grid_row,
                table,
                logical,
                cells: Vec::new(),
            });
            row.cells.push(Cell {
                column: *grid_column,
                rowspan: *rowspan,
                span,
                quote,
                header: *header,
            });
        }
        let mut rows: Vec<_> = physical.into_values().collect();
        let mut names_by_start = BTreeMap::<usize, Vec<(&str, usize)>>::new();
        for (&id, node) in &nodes {
            let NodeData::Declaration { alternatives, .. } = node else {
                continue;
            };
            for alternative in alternatives {
                if let Some(NodeData::Evidence { span, .. }) =
                    nodes.get(alternative.name_evidence.as_str())
                {
                    names_by_start
                        .entry(span.start)
                        .or_default()
                        .push((id, span.end));
                }
            }
        }
        let mut declaration_cells = BTreeMap::<_, Vec<_>>::new();
        let mut logical = BTreeMap::<&str, Vec<usize>>::new();
        let mut layouts = BTreeMap::<Vec<(usize, &str)>, Vec<usize>>::new();
        for (index, row) in rows.iter_mut().enumerate() {
            row.cells.sort_by_key(|cell| cell.column);
            for (cell_index, cell) in row.cells.iter().enumerate() {
                for (_, names) in names_by_start.range(cell.span.clone()) {
                    for &(declaration, end) in names {
                        if end <= cell.span.end {
                            let locations = declaration_cells.entry(declaration).or_default();
                            if locations.last() != Some(&(index, cell_index)) {
                                locations.push((index, cell_index));
                            }
                        }
                    }
                }
            }
            logical.entry(row.logical).or_default().push(index);
            if row.grid_row == 0 && row.cells.len() > 1 {
                let signature = row
                    .cells
                    .iter()
                    .map(|cell| (cell.column, cell.quote.trim()))
                    .collect();
                layouts.entry(signature).or_default().push(index);
            }
        }
        let repeated_leading = layouts
            .into_values()
            .filter(|rows| rows.len() > 1)
            .flatten()
            .collect();
        let revision_sections = graph
            .edges
            .iter()
            .filter_map(|edge| {
                let EdgeKind::Evidence {
                    role: EvidenceRole::SectionContext,
                    ..
                } = edge.relation
                else {
                    return None;
                };
                let (NodeData::Section { span, .. }, NodeData::Evidence { quote, .. }) =
                    (nodes.get(edge.from.as_str())?, nodes.get(edge.to.as_str())?)
                else {
                    return None;
                };
                super::super::coverage_audit::exact_revision_heading(quote).then_some(span)
            })
            .collect();
        let sections = graph
            .nodes
            .iter()
            .filter_map(|node| match &node.data {
                NodeData::Section { span, .. } => Some(span),
                _ => None,
            })
            .collect();
        Self {
            rows,
            nodes,
            logical,
            declaration_cells,
            repeated_leading,
            revision_sections,
            sections,
        }
    }

    fn locations(&self, declaration: &str) -> Vec<(usize, &Cell<'a>)> {
        self.declaration_cells
            .get(declaration)
            .into_iter()
            .flatten()
            .map(|&(row, cell)| (row, &self.rows[row].cells[cell]))
            .collect()
    }

    pub(super) fn source_coverage<'b>(
        &self,
        source: &'a str,
        declarations: impl Iterator<Item = &'b str>,
    ) -> SourceCoverage<'a> {
        let anchored: BTreeSet<_> = declarations
            .filter(|id| self.role(id) == DeclarationRole::Candidate)
            .flat_map(|id| {
                self.declaration_cells
                    .get(id)
                    .into_iter()
                    .flatten()
                    .map(|&(row, _)| row)
            })
            .collect();
        let mut tables = BTreeMap::<&str, Vec<(usize, &Row<'_>)>>::new();
        for (index, row) in self.rows.iter().enumerate() {
            tables.entry(row.table).or_default().push((index, row));
        }
        let mut known_headers = BTreeSet::new();
        let mut known_sections = BTreeSet::new();
        let mut known_captions = BTreeSet::new();
        let mut header_labels = BTreeSet::new();
        let mut summaries = Vec::new();
        for (id, mut rows) in tables {
            let Some(NodeData::Table { span, .. }) = self.nodes.get(id) else {
                continue;
            };
            rows.sort_by_key(|(_, row)| row.grid_row);
            let headers = rows
                .iter()
                .filter(|(_, row)| self.header_row(row))
                .take(4)
                .map(|(_, row)| {
                    row.cells
                        .iter()
                        .map(|cell| (cell.column, cell.quote.trim()))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            let section = self
                .sections
                .iter()
                .copied()
                .filter(|section| section.start <= span.start && span.end <= section.end)
                .min_by_key(|section| section.len())
                .map(|section| section.start);
            let caption = super::super::source_tree::preceding_source_line(source, span.start);
            let anchored_count = rows
                .iter()
                .filter(|(index, _)| anchored.contains(index))
                .count();
            if anchored_count > 0 {
                if !headers.is_empty() {
                    header_labels.extend(headers.iter().flatten().map(|(_, label)| *label));
                    known_headers.insert(headers.clone());
                }
                known_sections.extend(section);
                known_captions.extend(caption);
            }
            summaries.push((span, rows, headers, section, caption, anchored_count));
        }
        summaries.sort_by_key(|(span, _, _, _, _, _)| span.start);
        SourceCoverage {
            tables_examined: summaries.len(),
            tables_with_message_anchors: summaries
                .iter()
                .filter(|(_, _, _, _, _, count)| *count > 0)
                .count(),
            suspicious_regions: summaries
                .into_iter()
                .filter_map(|(span, rows, headers, section, caption, count)| {
                    let body: Vec<_> = rows
                        .iter()
                        .filter(|(_, row)| {
                            !self.header_row(row)
                                && row
                                    .cells
                                    .iter()
                                    .filter(|c| !c.quote.trim().is_empty())
                                    .take(2)
                                    .count()
                                    == 2
                        })
                        .collect();
                    let unanchored_rows: Vec<_> = body
                        .iter()
                        .filter(|(index, _)| !anchored.contains(index))
                        .map(|(_, row)| row.grid_row)
                        .collect();
                    if unanchored_rows.is_empty() {
                        return None;
                    }
                    let mut signals = Vec::new();
                    if count > 0 {
                        signals.push("table_contains_message_anchors");
                    } else {
                        if known_headers.contains(&headers) {
                            signals.push("headers_match_an_anchored_table");
                        }
                        if section.is_some_and(|section| known_sections.contains(&section)) {
                            signals.push("section_contains_message_anchors");
                        }
                        if caption.is_some_and(|caption| known_captions.contains(caption)) {
                            signals.push("preceding_line_matches_an_anchored_table");
                        }
                        let transposed: BTreeSet<_> = body
                            .iter()
                            .filter_map(|(_, row)| {
                                let [label, _] = row.cells.as_slice() else {
                                    return None;
                                };
                                let label = label.quote.trim();
                                header_labels.contains(label).then_some(label)
                            })
                            .collect();
                        if transposed.len() >= 2 {
                            signals.push("row_labels_match_anchored_table_headers");
                        }
                    }
                    (!signals.is_empty()).then_some(SourceRegion {
                        table_span: span,
                        anchored_body_rows: body.len() - unanchored_rows.len(),
                        body_rows: body.len(),
                        unanchored_rows,
                        signals,
                    })
                })
                .collect(),
        }
    }

    fn header_row(&self, row: &Row<'_>) -> bool {
        matches!(
            self.nodes[row.logical],
            NodeData::LogicalRow {
                status: RowStatus::Header
                    | RowStatus::RepeatedHeaderCandidate
                    | RowStatus::Separator
            }
        ) || row.cells.iter().all(|cell| cell.header)
    }

    pub(super) fn role(&self, declaration: &str) -> DeclarationRole {
        if let Some(NodeData::Declaration { alternatives, .. }) = self.nodes.get(declaration)
            && !alternatives.is_empty()
            && alternatives.iter().all(|alternative| {
                let Some(NodeData::Evidence { span, .. }) =
                    self.nodes.get(alternative.declaration_evidence.as_str())
                else {
                    return false;
                };
                self.sections
                    .iter()
                    .copied()
                    .filter(|section| section.start <= span.start && span.end <= section.end)
                    .min_by_key(|section| section.len())
                    .is_some_and(|section| self.revision_sections.contains(&section))
            })
        {
            return DeclarationRole::Historical;
        }
        let locations = self.locations(declaration);
        if locations.is_empty() {
            return DeclarationRole::Candidate;
        }
        if locations.iter().all(|(index, cell)| {
            cell.header
                || matches!(
                    self.nodes[self.rows[*index].logical],
                    NodeData::LogicalRow {
                        status: RowStatus::Header | RowStatus::RepeatedHeaderCandidate
                    }
                )
        }) {
            DeclarationRole::Header
        } else if locations
            .iter()
            .all(|(index, _)| self.repeated_leading.contains(index))
        {
            DeclarationRole::AmbiguousLeadingRow
        } else {
            DeclarationRole::Candidate
        }
    }

    pub(super) fn authority_gap(&self, message: &MessageProjection) -> Option<DeclarationRole> {
        let roles: Vec<_> = message
            .declarations
            .iter()
            .map(|id| self.role(id))
            .collect();
        if roles.contains(&DeclarationRole::Candidate) || roles.is_empty() {
            None
        } else if roles.contains(&DeclarationRole::AmbiguousLeadingRow) {
            Some(DeclarationRole::AmbiguousLeadingRow)
        } else if roles.contains(&DeclarationRole::Historical) {
            Some(DeclarationRole::Historical)
        } else {
            Some(DeclarationRole::Header)
        }
    }

    /// Retrieve explicit key witnesses only within the declaration's connected table rows.
    pub(super) fn named_slots(&self, message: &MessageProjection) -> BTreeSet<&'a str> {
        self.payload_cells(message)
            .flat_map(|cell| {
                let text = cell.quote.trim();
                message_formalization::explicit_keys(text)
                    .into_iter()
                    .chain(text.split_once('=').map(|(key, _)| key).filter(|key| {
                        key.starts_with(|ch: char| ch.is_ascii_alphabetic())
                            && key
                                .bytes()
                                .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
                    }))
            })
            .collect()
    }

    pub(super) fn indexed_slots(
        &self,
        message: &MessageProjection,
    ) -> BTreeMap<String, std::ops::RangeInclusive<u64>> {
        message_formalization::observed_indexed_ranges(
            self.payload_cells(message).map(|cell| cell.quote),
        )
    }

    fn payload_cells(&self, message: &MessageProjection) -> impl Iterator<Item = &Cell<'a>> {
        let declared_name_spans: BTreeSet<_> = message
            .declarations
            .iter()
            .filter_map(|id| match self.nodes.get(id.as_str()) {
                Some(NodeData::Declaration { alternatives, .. }) => Some(alternatives),
                _ => None,
            })
            .flatten()
            .filter_map(
                |alternative| match self.nodes.get(alternative.name_evidence.as_str()) {
                    Some(NodeData::Evidence { span, .. }) => Some((span.start, span.end)),
                    _ => None,
                },
            )
            .collect();
        let mut rows = BTreeSet::new();
        for (index, cell) in message
            .declarations
            .iter()
            .flat_map(|id| self.locations(id))
        {
            let first = &self.rows[index];
            rows.extend(&self.logical[first.logical]);
            let covered = first.grid_row..first.grid_row.saturating_add(cell.rowspan);
            rows.extend(
                self.rows
                    .iter()
                    .enumerate()
                    .filter(|(_, row)| row.table == first.table && covered.contains(&row.grid_row))
                    .map(|(index, _)| index),
            );
        }
        rows.into_iter()
            .flat_map(|index| &self.rows[index].cells)
            .filter(move |cell| !declared_name_spans.contains(&(cell.span.start, cell.span.end)))
    }

    /// Rank bounded payload refinements using type spellings for retrieval only.
    pub(super) fn numeric_shape_signal(&self, message: &MessageProjection) -> (bool, usize) {
        let rows: BTreeSet<_> = message
            .declarations
            .iter()
            .flat_map(|id| self.locations(id))
            .map(|(index, _)| index)
            .collect();
        let mut integers = 0;
        let mut decimals = 0;
        for token in rows
            .into_iter()
            .flat_map(|index| &self.rows[index].cells)
            .flat_map(|cell| cell.quote.split(|ch: char| !ch.is_ascii_alphabetic()))
        {
            if ["int", "integer"]
                .iter()
                .any(|label| token.eq_ignore_ascii_case(label))
            {
                integers += 1;
            } else if ["float", "decimal"]
                .iter()
                .any(|label| token.eq_ignore_ascii_case(label))
            {
                decimals += 1;
            }
        }
        (integers > 0 && decimals > 0, integers + decimals)
    }

    pub(super) fn payload_slots(&self, anchor: &Range<usize>, response: bool) -> BTreeSet<&'a str> {
        let Some((table, _)) = self
            .nodes
            .iter()
            .filter_map(|(&id, node)| match node {
                NodeData::Table { span, .. }
                    if span.start <= anchor.start && anchor.end <= span.end =>
                {
                    Some((id, span.len()))
                }
                _ => None,
            })
            .min_by_key(|(_, length)| *length)
        else {
            return BTreeSet::new();
        };
        self.rows
            .iter()
            .filter(|row| row.table == table)
            .filter_map(|row| {
                let [label, value] = row.cells.as_slice() else {
                    return None;
                };
                let label = label.quote.to_ascii_lowercase();
                let words: BTreeSet<_> = label
                    .split(|ch: char| !ch.is_ascii_alphabetic())
                    .filter(|word| !word.is_empty())
                    .collect();
                let payload = ["data", "payload", "body"]
                    .iter()
                    .any(|label| words.contains(label));
                let reply = ["response", "reply"]
                    .iter()
                    .any(|label| words.contains(label));
                let request = ["command", "request"]
                    .iter()
                    .any(|label| words.contains(label));
                (payload
                    && if response {
                        reply && !request
                    } else {
                        request && !reply
                    })
                .then_some(value.quote.trim())
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "../../../../tests/workflows/message_catalogue_test.rs"]
mod tests;
