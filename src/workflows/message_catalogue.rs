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
    repeated_leading: BTreeSet<usize>,
    revision_sections: Vec<&'a Range<usize>>,
    sections: Vec<&'a Range<usize>>,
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
        let mut logical = BTreeMap::<&str, Vec<usize>>::new();
        let mut layouts = BTreeMap::<Vec<(usize, &str)>, Vec<usize>>::new();
        for (index, row) in rows.iter_mut().enumerate() {
            row.cells.sort_by_key(|cell| cell.column);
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
            repeated_leading,
            revision_sections,
            sections,
        }
    }

    fn locations(&self, declaration: &str) -> Vec<(usize, &Cell<'a>)> {
        let Some(NodeData::Declaration { alternatives, .. }) = self.nodes.get(declaration) else {
            return Vec::new();
        };
        let names: Vec<_> = alternatives
            .iter()
            .filter_map(
                |alternative| match self.nodes.get(alternative.name_evidence.as_str()) {
                    Some(NodeData::Evidence { span, .. }) => Some(span),
                    _ => None,
                },
            )
            .collect();
        self.rows
            .iter()
            .enumerate()
            .flat_map(|(index, row)| {
                row.cells
                    .iter()
                    .filter(|cell| {
                        names
                            .iter()
                            .any(|name| cell.span.start <= name.start && name.end <= cell.span.end)
                    })
                    .map(move |cell| (index, cell))
                    .collect::<Vec<_>>()
            })
            .collect()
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
#[path = "../../tests/workflows/message_catalogue_test.rs"]
mod tests;
