// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Source occurrences that qualify a projected message's catalogue authority.

use super::*;

#[path = "message_catalogue/defaults.rs"]
mod defaults;
#[path = "message_catalogue/field_context.rs"]
pub(super) mod field_context;
#[path = "message_catalogue/field_properties.rs"]
pub(super) mod field_properties;
#[path = "message_catalogue/fragmented.rs"]
pub(super) mod fragmented;
#[path = "message_catalogue/keyed_domains.rs"]
mod keyed_domains;
#[path = "message_catalogue/minimum_frames.rs"]
pub(super) mod minimum_frames;
#[path = "message_catalogue/selector_lists.rs"]
pub(super) mod selector_lists;
#[path = "message_catalogue/supplemental.rs"]
mod supplemental;

struct Cell<'a> {
    column: usize,
    rowspan: usize,
    colspan: usize,
    span: &'a Range<usize>,
    quote: &'a str,
    header: bool,
}

struct Row<'a> {
    evidence: Option<&'a str>,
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
    explanatory_names: BTreeSet<(usize, &'a str)>,
    conflicting_declarations: BTreeSet<&'a str>,
    revision_sections: Vec<&'a Range<usize>>,
    example_sections: Vec<&'a Range<usize>>,
    sections: Vec<&'a Range<usize>>,
}

pub(super) struct LiteralWitness<Span> {
    pub(super) value: Literal,
    pub(super) evidence: Vec<Span>,
}

pub(super) struct DomainWitness<'a> {
    pub(super) values: BTreeSet<&'a str>,
    pub(super) span: &'a Range<usize>,
    assignment: Option<(&'a str, &'a str)>,
}

pub(super) fn represents_fixed_value(
    value: &crate::workflows::message_semantics::ValueType,
    literal: &Literal,
) -> bool {
    use crate::workflows::message_semantics::ValueType;
    match (value, literal) {
        (ValueType::IntegerEnumeration { values }, Literal::Integer(value)) => {
            values.len() == 1 && values.contains(value)
        }
        (
            ValueType::CanonicalEnumeration { values }
            | ValueType::Enumeration {
                values,
                case_sensitive: true,
            },
            Literal::Text(value),
        ) => values.len() == 1 && values.contains(value),
        _ => false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PositionalSlot {
    Ordinal(usize),
    UnnamedAtZero(&'static str),
}

impl PositionalSlot {
    fn description(self) -> String {
        match self {
            Self::Ordinal(index) => format!("position {}", index + 1),
            Self::UnnamedAtZero(kind) => format!("optional unnamed {kind} position"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct PayloadGaps<'a> {
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) fragmented_properties: BTreeSet<String>,
    pub(super) named: BTreeSet<&'a str>,
    pub(super) indexed: BTreeSet<String>,
    pub(super) fixed: BTreeSet<&'a str>,
    pub(super) positional_defaults: BTreeSet<usize>,
    pub(super) named_defaults: BTreeSet<&'a str>,
    pub(super) optional_positions: BTreeSet<String>,
    pub(super) numeric_positions: BTreeSet<usize>,
    pub(super) named_enumerations: BTreeSet<&'a str>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) named_presence_groups: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) open_key_extensions: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) interval_conflicts: BTreeMap<String, BTreeSet<String>>,
    pub(super) named_presence: BTreeSet<&'a str>,
}

impl PayloadGaps<'_> {
    pub(super) fn is_empty(&self) -> bool {
        self.fragmented_properties.is_empty()
            && self.named.is_empty()
            && self.indexed.is_empty()
            && self.fixed.is_empty()
            && self.positional_defaults.is_empty()
            && self.named_defaults.is_empty()
            && self.optional_positions.is_empty()
            && self.numeric_positions.is_empty()
            && self.named_enumerations.is_empty()
            && self.named_presence.is_empty()
            && self.interval_conflicts.is_empty()
            && self.open_key_extensions.is_empty()
            && self.named_presence_groups.is_empty()
    }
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
    ConflictingDeclaration,
    Historical,
    Illustrative,
    SupplementalReference,
    Reserved,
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
        let row_evidence: BTreeMap<_, _> = graph
            .edges
            .iter()
            .filter(|e| {
                matches!(
                    e.relation,
                    EdgeKind::Evidence {
                        role: EvidenceRole::TableRow,
                        ..
                    }
                )
            })
            .map(|e| (e.from.as_str(), e.to.as_str()))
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
                colspan,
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
                evidence: row_evidence.get(row_id).copied(),
                grid_row: *grid_row,
                table,
                logical,
                cells: Vec::new(),
            });
            row.cells.push(Cell {
                column: *grid_column,
                rowspan: *rowspan,
                colspan: *colspan,
                span,
                quote,
                header: *header,
            });
        }
        let mut rows: Vec<_> = physical.into_values().collect();
        rows.sort_unstable_by_key(|row| {
            let table_start = match nodes[row.table] {
                NodeData::Table { span, .. } => span.start,
                _ => usize::MAX,
            };
            (table_start, row.grid_row)
        });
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
        let conflicting_declarations = graph
            .edges
            .iter()
            .filter_map(|edge| {
                (edge.relation == EdgeKind::CandidateDeclaration
                    && matches!(nodes.get(edge.from.as_str()), Some(NodeData::StagedAssertion {
                    status: CandidateStatus::Conflicting, applicability_issue: Some(issue), ..
                }) if issue == "conflicting_original_declaration"))
                .then_some(edge.to.as_str())
            })
            .collect();
        let mut section_headings: Vec<_> = graph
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
                Some((span, quote.as_str()))
            })
            .collect();
        section_headings.sort_unstable_by_key(|(span, _)| span.start);
        let revision_sections = section_headings
            .iter()
            .filter_map(|&(span, quote)| {
                super::super::coverage_audit::exact_revision_heading(quote).then_some(span)
            })
            .collect();
        let example_sections = illustrative_sections(&section_headings);
        let sections = graph
            .nodes
            .iter()
            .filter_map(|node| match &node.data {
                NodeData::Section { span, .. } => Some(span),
                _ => None,
            })
            .collect();
        let mut catalogue = Self {
            explanatory_names: BTreeSet::new(),
            rows,
            nodes,
            logical,
            declaration_cells,
            repeated_leading,
            conflicting_declarations,
            revision_sections,
            example_sections,
            sections,
        };
        catalogue.explanatory_names = catalogue.explanatory_name_spans();
        catalogue
    }

    fn locations(&self, declaration: &str) -> Vec<(usize, &Cell<'a>)> {
        self.declaration_cells
            .get(declaration)
            .into_iter()
            .flatten()
            .map(|&(row, cell)| (row, &self.rows[row].cells[cell]))
            .collect()
    }

    fn reviewed_owner(
        &self,
        message: &MessageProjection,
    ) -> Option<(usize, &Cell<'a>, &DeclarationAlternative)> {
        let declarations = message.resolved_declarations()?;
        if declarations.len() != 1 {
            return None;
        }
        let id = declarations.first()?;
        let NodeData::Declaration {
            alternatives,
            identity_conflict: false,
            category_disagreement: false,
        } = self.nodes.get(id.as_str())?
        else {
            return None;
        };
        let [alternative] = alternatives.as_slice() else {
            return None;
        };
        if !alternative.origin.is_reviewed_catalogue()
            || self.role(id) != DeclarationRole::Candidate
        {
            return None;
        }
        let locations = self.locations(id);
        let [(row, owner)] = locations.as_slice() else {
            return None;
        };
        (owner.colspan == 1 && owner.quote == alternative.name).then_some((
            *row,
            *owner,
            alternative,
        ))
    }

    /// An extracted declaration may already occupy the identifier column of a
    /// catalogue whose other rows were admitted later. Require an exact name
    /// cell and an independent reviewed row in this physical table and column.
    fn corroborating_declaration(
        &self,
        table: &str,
        column: usize,
        name_span: &Range<usize>,
    ) -> Option<&'a str> {
        let mut witness = None;
        for (declaration, locations) in &self.declaration_cells {
            let Some(NodeData::Declaration { alternatives, .. }) = self.nodes.get(declaration)
            else {
                continue;
            };
            for &(row, cell) in locations {
                let row = &self.rows[row];
                if row.table != table || self.header_row(row) {
                    continue;
                }
                let cell = &row.cells[cell];
                if cell.span == name_span || self.role(declaration) != DeclarationRole::Candidate {
                    continue;
                }
                for alternative in alternatives.iter().filter(|alt| {
                    alt.origin.is_reviewed_catalogue()
                        && crate::workflows::message_semantics::message_category(&alt.category)
                        && alt.name == cell.quote.trim()
                        && matches!(self.nodes.get(alt.name_evidence.as_str()), Some(NodeData::Evidence { span, .. }) if span == cell.span)
                }) {
                    if cell.column != column {
                        return None;
                    }
                    witness.get_or_insert(alternative.name_evidence.as_str());
                }
            }
        }
        witness
    }

    pub(super) fn catalogue_peer(
        &self,
        declaration: &str,
        selector: &str,
        name_span: &Range<usize>,
    ) -> Option<&'a str> {
        let mut locations = self
            .locations(declaration)
            .into_iter()
            .filter(|(_, cell)| cell.span == name_span && cell.quote == selector);
        let (row, cell) = locations.next().filter(|_| locations.next().is_none())?;
        if self.role(declaration) != DeclarationRole::Candidate {
            return None;
        }
        self.corroborating_declaration(self.rows[row].table, cell.column, name_span)
    }

    pub(super) fn allocation_comparison(
        &self,
        message: &MessageProjection,
        source: &str,
    ) -> Option<(String, BTreeMap<usize, String>)> {
        let declarations = message.resolved_declarations()?;
        let id = declarations
            .iter()
            .next()
            .filter(|_| declarations.len() == 1)?;
        let locations = self.locations(id);
        let [(target, cell)] = locations.as_slice() else {
            return None;
        };
        let row = &self.rows[*target];
        let peer = self.catalogue_peer(id, cell.quote, cell.span)?;
        let NodeData::Evidence {
            span: peer_span, ..
        } = self.nodes.get(peer)?
        else {
            return None;
        };
        let peer = self.rows.iter().find(|r| {
            r.table == row.table
                && r.cells
                    .iter()
                    .any(|c| c.span == peer_span && c.column == cell.column)
        })?;
        let negative = self
            .declaration_cells
            .keys()
            .filter(|id| self.role(id) == DeclarationRole::Reserved)
            .flat_map(|id| self.locations(id))
            .filter(|(index, c)| self.rows[*index].table == row.table && c.column == cell.column)
            .map(|(index, _)| &self.rows[index])
            .min_by_key(|r| (r.grid_row.abs_diff(row.grid_row), r.grid_row))?;
        let NodeData::Table { span, .. } = self.nodes.get(row.table)? else {
            return None;
        };
        let caption = message_wire::table_caption(source, span.start)?;
        let as_row = |r: &Row<'_>| {
            serde_json::json!({"row":r.grid_row, "cells":r.cells.iter().map(|c|serde_json::json!({"column":c.column,
            "text":c.quote, "span":[c.span.start,c.span.end]})).collect::<Vec<_>>()})
        };
        let headers = self
            .rows
            .iter()
            .find(|r| r.table == row.table && r.grid_row == 0)?;
        let mut choices = [row, peer, negative];
        choices.sort_by_key(|r| r.grid_row);
        let input =
            serde_json::json!({"table_introduction":&source[caption],"headers":as_row(headers),
            "identifier_grid_column":cell.column,"candidates":choices.map(as_row)})
            .to_string();
        let other = peer.cells.iter().find(|c| c.span == peer_span)?;
        (input.len() <= 10_000).then(|| {
            (
                input,
                BTreeMap::from([
                    (peer.grid_row, other.quote.into()),
                    (row.grid_row, cell.quote.into()),
                ]),
            )
        })
    }

    pub(super) fn discovery_priorities(&self, source: &'a str, ir: &SemanticIr) -> BTreeSet<usize> {
        let messages = ir
            .message_index
            .iter()
            .flatten()
            .map(|(_, message)| message);
        let declarations = messages
            .clone()
            .flat_map(|message| message.declarations.iter().map(String::as_str));
        let authority_gaps = messages.flat_map(|message| {
            message.declarations.iter().filter(move |declaration| {
                let role = self.role(declaration);
                role == DeclarationRole::AmbiguousLeadingRow
                    || role == DeclarationRole::Candidate
                        && message.resolved_declarations().is_none()
            })
        });
        let authority_regions = authority_gaps
            .flat_map(|declaration| self.locations(declaration))
            .filter_map(|(index, _)| match self.nodes.get(self.rows[index].table) {
                Some(NodeData::Table { span, .. }) => Some(span.start),
                _ => None,
            });
        self.source_coverage(source, declarations)
            .suspicious_regions
            .into_iter()
            .map(|region| region.table_span.start)
            .chain(authority_regions)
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
        if self.conflicting_declarations.contains(declaration) {
            return DeclarationRole::ConflictingDeclaration;
        }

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
        if let Some(NodeData::Declaration { alternatives, .. }) = self.nodes.get(declaration)
            && !alternatives.is_empty()
            && alternatives.iter().all(|alternative| {
                !alternative.origin.is_reviewed_catalogue()
                    && matches!(self.nodes.get(alternative.declaration_evidence.as_str()),
                        Some(NodeData::Evidence { span, .. }) if self.example_sections.iter()
                            .any(|section| section.start <= span.start && span.end <= section.end))
            })
        {
            return DeclarationRole::Illustrative;
        }
        let locations = self.locations(declaration);
        if let [(index, cell)] = locations.as_slice()
            && let Some(NodeData::Declaration { alternatives, .. }) = self.nodes.get(declaration)
            && !alternatives.is_empty()
            && alternatives.iter().all(|alternative| {
                !alternative.origin.is_reviewed_catalogue()
                    && self.joined_frame_example(*index, cell, alternative)
            })
        {
            return DeclarationRole::Illustrative;
        }
        if locations.is_empty() && let Some(NodeData::Declaration {alternatives,..})=self.nodes.get(declaration)
            && !alternatives.is_empty() && alternatives.iter().all(|a| !a.origin.is_reviewed_catalogue() &&
                matches!(self.nodes.get(a.name_evidence.as_str()),Some(NodeData::Evidence{span,..})
                    if self.explanatory_names.contains(&(span.start,a.name.as_str())))) {
            return DeclarationRole::SupplementalReference;
        }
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
        } else if locations.iter().all(|(index, identifier)| {
            if self.owned_rows(*index, identifier).len() != 1 {
                return false;
            }
            let mut meaning = self.rows[*index]
                .cells
                .iter()
                .filter(|cell| cell.span != identifier.span)
                .map(|cell| cell.quote.trim())
                .filter(|quote| !quote.is_empty());
            meaning.next().is_some_and(|quote| {
                ["reserved", "reserved for future use", "unassigned"]
                    .iter()
                    .any(|label| quote.trim_end_matches('.').eq_ignore_ascii_case(label))
            }) && meaning.next().is_none()
        }) {
            DeclarationRole::Reserved
        } else if locations
            .iter()
            .all(|(index, _)| self.repeated_leading.contains(index))
            && !matches!(self.nodes.get(declaration), Some(NodeData::Declaration { alternatives, identity_conflict: false, .. })
            if alternatives.iter().any(|alternative| {
                alternative.origin == DeclarationOrigin::ReviewedOriginalOperativeRow
                    && alternatives.iter().all(|other| other.name == alternative.name)
            }))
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
        if roles.contains(&DeclarationRole::ConflictingDeclaration) {
            Some(DeclarationRole::ConflictingDeclaration)
        } else if roles.contains(&DeclarationRole::Candidate) || roles.is_empty() {
            None
        } else if roles.contains(&DeclarationRole::AmbiguousLeadingRow) {
            Some(DeclarationRole::AmbiguousLeadingRow)
        } else if roles.contains(&DeclarationRole::Historical) {
            Some(DeclarationRole::Historical)
        } else if roles.contains(&DeclarationRole::Illustrative) {
            Some(DeclarationRole::Illustrative)
        } else if roles.contains(&DeclarationRole::SupplementalReference) {
            Some(DeclarationRole::SupplementalReference)
        } else if roles.contains(&DeclarationRole::Reserved) {
            Some(DeclarationRole::Reserved)
        } else {
            Some(DeclarationRole::Header)
        }
    }

    /// Retrieve explicit key witnesses only within the declaration's connected table rows.
    pub(super) fn named_slots(&self, message: &MessageProjection) -> BTreeSet<&'a str> {
        self.named_witnesses(message).into_keys().collect()
    }

    pub(super) fn named_witnesses(
        &self,
        message: &MessageProjection,
    ) -> BTreeMap<&'a str, Vec<&'a Range<usize>>> {
        let name_spans = self.declared_name_spans(message);
        let mut witnesses: BTreeMap<_, Vec<_>> = BTreeMap::new();
        let rows: Vec<_> = self.payload_rows(message).collect();
        let mut type_joins = BTreeMap::new();
        for cell in rows.iter().flat_map(|row| &row.cells) {
            let Some((raw, _)) = cell.quote.trim().split_once('=') else {
                continue;
            };
            let Some(suffix) = ["String", "Integer", "Decimal", "Float", "Text"]
                .iter()
                .find_map(|kind| raw.strip_prefix(kind))
                .filter(|key| {
                    !key.is_empty()
                        && key.starts_with(|c: char| c.is_ascii_alphabetic())
                        && key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                })
            else {
                continue;
            };
            let definitions = rows
                .iter()
                .flat_map(|row| &row.cells)
                .filter(|other| {
                    other.column != cell.column
                        && !other.quote.contains(raw)
                        && other.quote.match_indices(suffix).any(|(at, _)| {
                            !other.quote[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_')
                                && [" is the ", " identifies ", " specifies "]
                                    .iter()
                                    .any(|cue| other.quote[at + suffix.len()..].starts_with(cue))
                        })
                })
                .map(|w| w.span)
                .collect::<Vec<_>>();
            if !definitions.is_empty() {
                type_joins.insert(raw, (suffix, definitions));
            }
        }
        for row in rows {
            let cells = || {
                row.cells
                    .iter()
                    .filter(|cell| !name_spans.contains(&(cell.span.start, cell.span.end)))
            };
            let mut annotations: BTreeMap<_, Vec<_>> = BTreeMap::new();
            for cell in cells() {
                for label in message_formalization::parenthesized_keys(cell.quote) {
                    annotations.entry(label).or_default().push(cell.span);
                }
            }
            let labels = annotations.keys().copied().collect();
            for cell in cells() {
                let raw = cell_named_slots(cell.quote, &BTreeSet::new()).collect::<BTreeSet<_>>();
                for key in cell_named_slots(cell.quote, &labels) {
                    if let Some((bound, definitions)) = type_joins.get(key) {
                        let proof = witnesses.entry(*bound).or_default();
                        proof.push(cell.span);
                        proof.extend(definitions.iter().copied());
                        continue;
                    }
                    let proof = witnesses.entry(key).or_default();
                    proof.push(cell.span);
                    if !raw.contains(key) {
                        proof.extend(annotations.get(key).into_iter().flatten().copied());
                    }
                }
            }
        }
        for (key, domains) in self.paired_braced_domains(message) {
            let proof = witnesses.entry(key).or_default();
            for cell in domains {
                if !proof.contains(&cell.span) {
                    proof.push(cell.span);
                }
            }
        }
        witnesses
    }

    pub(super) fn supports_named_binding(
        &self,
        message: &MessageProjection,
        key: &str,
        evidence: &BTreeSet<String>,
    ) -> bool {
        self.named_witnesses(message)
            .get(key)
            .is_some_and(|witnesses| {
                witnesses.iter().all(|witness| {
                    evidence.iter().any(|id| {
                        matches!(self.nodes.get(id.as_str()), Some(NodeData::Evidence { span, .. })
                    if span.start <= witness.start && witness.end <= span.end)
                    })
                })
            })
    }

    /// Gather context for an exact key from its unambiguous logical slot.
    /// Keep these retrieval excerpts separate from the key's binding witnesses.
    pub(super) fn named_contexts(
        &self,
        message: &MessageProjection,
        witnesses: &BTreeMap<&str, Vec<&'a Range<usize>>>,
    ) -> BTreeMap<String, NamedContext> {
        let rows: Vec<_> = self.payload_rows(message).collect();
        let row_keys = |row: &Row<'_>| {
            witnesses
                .iter()
                .filter(|(_, spans)| row.cells.iter().any(|cell| spans.contains(&cell.span)))
                .map(|(key, _)| *key)
                .collect::<BTreeSet<_>>()
        };
        let mut contexts = BTreeMap::<_, NamedContext>::new();
        for (index, row) in rows.iter().enumerate() {
            let keys = row_keys(row);
            let mut keys = keys.into_iter();
            let Some(key) = keys.next().filter(|_| keys.next().is_none()) else {
                continue;
            };
            let context = contexts.entry(key.to_owned()).or_default();
            // The one printed key on this row anchors descriptive cells
            // even when a typeset label and its first sentence run together.
            context
                .binding_rows
                .push(row.cells.iter().map(|c| c.span.clone()).collect());
            context
                .cells
                .extend(row.cells.iter().map(|cell| cell.span.clone()));
            if let Some((optional, span)) = rows[..=index]
                .iter()
                .rev()
                .enumerate()
                .take_while(|(distance, other)| {
                    other.table == row.table
                        && other.grid_row.checked_add(*distance) == Some(row.grid_row)
                })
                .find_map(|(distance, row)| named_presence_header(row, distance > 0))
            {
                context.cells.push(span.clone());
                if optional {
                    context.optional_headers.push(span.clone());
                } else {
                    context.required_header = true;
                }
            }
            for (distance, next) in rows[index + 1..].iter().enumerate().take(2) {
                if next.table != row.table
                    || row.grid_row.checked_add(distance + 1) != Some(next.grid_row)
                {
                    break;
                }
                if !row_keys(next).is_empty() || named_presence_header(next, false).is_some() {
                    break;
                }
                for cell in &next.cells {
                    let lower = cell.quote.to_ascii_lowercase();
                    if [
                        "if this parameter ",
                        "if this key ",
                        "this parameter ",
                        "this key ",
                    ]
                    .iter()
                    .any(|cue| lower.starts_with(cue))
                        || distance == 0
                            && cell.quote.contains(". If this parameter is omitted,")
                            && continues_named_description(row, key, cell)
                        || lower.starts_with(&format!("{} is specified ", key.to_ascii_lowercase()))
                    {
                        context.cells.push(cell.span.clone());
                    }
                }
            }
        }
        contexts
    }

    pub(super) fn payload_issue(
        &self,
        ir: &SemanticIr,
        entity: &str,
        message: &MessageProjection,
    ) -> Option<Record> {
        self.issue_for_gaps(ir, entity, message, self.payload_gaps(ir, entity, message))
    }

    /// Early published receipts predate keyed namespace and group assessment.
    /// Check the entire old receipt against the obligations it actually covered;
    /// generation always computes the current set of obligations from the source.
    pub(super) fn validates_payload_issue(
        &self,
        ir: &SemanticIr,
        entity: &str,
        message: &MessageProjection,
        record: &Record,
    ) -> bool {
        if self.payload_issue(ir, entity, message).as_ref() == Some(record) {
            return true;
        }
        let mut gaps = self.payload_gaps(ir, entity, message);
        if !gaps.interval_conflicts.is_empty() {
            gaps.interval_conflicts.clear();
            if self
                .issue_for_gaps(ir, entity, message, gaps.clone())
                .as_ref()
                == Some(record)
            {
                return true;
            }
        }
        let original = self.literal_key_domains(message);
        // Old receipts can omit domains recovered from neighboring physical
        // rows. Reconstruct the prior obligation subset exactly. Readiness
        // always uses the complete current source check.
        let prior_domains = self.described_key_domains(message);
        let mut old_domains = gaps.clone();
        old_domains
            .named_enumerations
            .retain(|name| !prior_domains.contains_key(name) || original.contains_key(name));
        if self
            .issue_for_gaps(ir, entity, message, old_domains)
            .as_ref()
            == Some(record)
        {
            return true;
        }
        gaps.open_key_extensions.clear();
        gaps.named_presence_groups.clear();
        gaps.named_enumerations
            .retain(|name| !prior_domains.contains_key(name) || original.contains_key(name));
        self.issue_for_gaps(ir, entity, message, gaps).as_ref() == Some(record)
    }

    fn issue_for_gaps(
        &self,
        ir: &SemanticIr,
        entity: &str,
        message: &MessageProjection,
        mut gaps: PayloadGaps<'a>,
    ) -> Option<Record> {
        use crate::workflows::message_semantics::{Fact, Finding};
        let subject = message_formalization::subject(entity);
        message_wire_rust::fact(ir, &format!("{subject}:operative"))?;
        let assembled = matches!(
            message_wire_rust::fact(ir, &format!("{subject}:payload_contract")),
            Some(Fact::PayloadContract { .. })
        ) || ir.payload_alternatives(&subject).is_some();
        gaps.named_presence.clear();
        if gaps.is_empty() {
            return None;
        }
        let named = self.named_witnesses(message);
        let fixed = self.fixed_values(message);
        let positional_defaults = self.positional_defaults(message);
        let named_defaults = self.printed_defaults(message);
        let optional_positions = self.optional_positions(message);
        let open_indexes = self.open_index_witnesses(message);
        let numeric = self.numeric_positions(message);
        let domains = self.named_enumerations(message);
        let mut evidence: BTreeSet<_> = gaps
            .named
            .iter()
            .flat_map(|key| named[key].iter().copied())
            .chain(
                self.payload_cells(message)
                    .filter(|cell| {
                        message_formalization::observed_indexed_ranges(std::iter::once(cell.quote))
                            .keys()
                            .any(|key| gaps.indexed.contains(key))
                    })
                    .map(|cell| cell.span),
            )
            .chain(
                gaps.indexed
                    .iter()
                    .filter_map(|prefix| open_indexes.get(prefix).copied()),
            )
            .chain(
                self.payload_cells(message)
                    .filter(|cell| {
                        gaps.open_key_extensions
                            .contains(&format!("evidence:{}:{}", cell.span.start, cell.span.end))
                    })
                    .map(|cell| cell.span),
            )
            .chain(gaps.fixed.iter().flat_map(|key| {
                fixed[key]
                    .iter()
                    .flat_map(|value| value.evidence.iter().copied())
            }))
            .chain(gaps.positional_defaults.iter().flat_map(|index| {
                positional_defaults[index]
                    .iter()
                    .flat_map(|value| value.evidence.iter().copied())
            }))
            .chain(gaps.named_defaults.iter().flat_map(|key| {
                named_defaults[key]
                    .iter()
                    .flat_map(|value| value.evidence.iter().copied())
            }))
            .chain(
                optional_positions
                    .iter()
                    .filter(|(slot, _)| gaps.optional_positions.contains(&slot.description()))
                    .flat_map(|(_, spans)| spans.iter().copied()),
            )
            .chain(
                numeric
                    .as_ref()
                    .into_iter()
                    .filter(|_| !gaps.numeric_positions.is_empty())
                    .flat_map(|positions| positions.evidence.iter().copied()),
            )
            .chain(
                gaps.named_enumerations
                    .iter()
                    .flat_map(|key| domains[key].iter().map(|witness| witness.span)),
            )
            .map(|span| format!("evidence:{}:{}", span.start, span.end))
            .collect();
        if !gaps.fragmented_properties.is_empty()
            && let Some(entry) = self.joined_contract(message)
        {
            evidence.extend(
                entry
                    .cells
                    .iter()
                    .map(|cell| message_formalization::evidence_id(&cell.span)),
            );
        }
        evidence.extend(gaps.interval_conflicts.values().flatten().cloned());
        if !gaps.named_presence_groups.is_empty() {
            evidence.extend(
                self.named_presence_groups(message, &subject)
                    .into_values()
                    .flat_map(|r| r.evidence),
            );
        }
        let domain_conflict = gaps.named_enumerations.iter().any(|key| {
            domains[key].first().is_some_and(|first| {
                domains[key]
                    .iter()
                    .any(|other| other.values != first.values)
            })
        });
        let conflict = ir.payload_alternatives(&subject).is_none()
            && evidence.len() >= 2
            && (domain_conflict
                || named_defaults.values().any(|values| {
                    values.first().is_some_and(|first| {
                        values.iter().any(|other| {
                            other.spelling != first.spelling || other.typed != first.typed
                        })
                    })
                })
                || fixed
                    .values()
                    .chain(positional_defaults.values())
                    .any(|values| {
                        values.first().is_some_and(|first| {
                            values.iter().any(|witness| witness.value != first.value)
                        })
                    }));
        let coverage = if assembled {
            "Source payload obligations lack contract coverage"
        } else {
            "Partial payload has unresolved source qualifications or missing fields"
        };
        let mut issue = format!(
            "{coverage} (named: {:?}, indexed: {:?}, fixed value: {:?}, positional default: {:?}, named default: {:?}, optional position: {:?})",
            gaps.named,
            gaps.indexed,
            gaps.fixed,
            gaps.positional_defaults,
            gaps.named_defaults,
            gaps.optional_positions
        );
        if !gaps.named_presence_groups.is_empty() {
            issue.push_str(". The source requires a choice among named fields. Independent field presence does not express this constraint.");
        }
        if !gaps.interval_conflicts.is_empty() {
            issue.push_str(&format!(". Endpoint-only enumerations omit the interior of a declared integer interval: {:?}.",gaps.interval_conflicts.keys().collect::<Vec<_>>()));
        }
        if !gaps.open_key_extensions.is_empty() {
            issue.push_str(". The source permits vendor-defined keyed extensions that the typed contract cannot represent.");
        }
        if !gaps.numeric_positions.is_empty() {
            issue.push_str(&format!(
                ". Missing or incompatible numeric positions: {:?}",
                gaps.numeric_positions
            ));
        }
        if !gaps.named_enumerations.is_empty() {
            issue.push_str(&format!(
                ". Missing or incompatible named enumerations: {:?}",
                gaps.named_enumerations
            ));
        }
        if !gaps.fragmented_properties.is_empty() {
            issue.push_str(&format!(
                ". Properties of the original fragmented entry needing review: {:?}",
                gaps.fragmented_properties
            ));
        }
        Some(Record {
            evidence,
            requires: BTreeSet::from([subject]),
            finding: if conflict {
                let detail = if domain_conflict {
                    "Original clauses specify different closed domains for the same field."
                } else {
                    "Original clauses give different literals for the same field."
                };
                Finding::Conflicting {
                    issue: format!("{issue}. {detail}"),
                }
            } else {
                Finding::Unknown { issue }
            },
        })
    }

    pub(super) fn time_witness(
        &self,
        message: &MessageProjection,
    ) -> Option<message_payload_quality::TimeWitness> {
        let mut observations = self.payload_rows(message).filter_map(|row| {
            let mut types = row.cells.iter().filter_map(|cell| {
                Some((
                    message_formalization::numbered_decimal_prefix(cell.quote)?,
                    cell.span,
                ))
            });
            let (count, type_span) = types.next().filter(|_| types.next().is_none())?;
            let mut quantity = row.cells.iter().flat_map(|cell| {
                cell.quote.split(". ").filter_map(move |clause| {
                    let description = message_payload_quality::time_quantity(clause)?;
                    (description.count == count).then_some((description, cell.span))
                })
            });
            let (description, quantity_span) =
                quantity.next().filter(|_| quantity.next().is_none())?;
            Some(message_payload_quality::TimeWitness {
                count,
                unit: description.unit,
                epoch_based: description.epoch_based,
                source_reference: description.source_reference.map(str::to_owned),
                evidence: [type_span, quantity_span]
                    .map(|span| format!("evidence:{}:{}", span.start, span.end))
                    .into(),
            })
        });
        observations
            .next()
            .filter(|_| observations.next().is_none())
    }

    pub(super) fn unit_conflict<'ir>(
        &self,
        message: &MessageProjection,
        records: &'ir BTreeMap<String, Record>,
        subject: &str,
    ) -> Option<message_payload_quality::UnitConflict<'ir>> {
        let witness = self.time_witness(message)?;
        let fields = message_payload_quality::conflicting_fields(records, subject, witness.count);
        if fields.is_empty() {
            return None;
        }
        Some(message_payload_quality::UnitConflict {
            fields,
            evidence: witness.evidence,
            documented_unit: witness.unit,
            epoch_based: witness.epoch_based,
        })
    }

    pub(super) fn indexed_slots(
        &self,
        message: &MessageProjection,
    ) -> BTreeMap<String, std::ops::RangeInclusive<u64>> {
        message_formalization::observed_indexed_ranges(
            self.payload_cells(message).map(|cell| cell.quote),
        )
    }

    /// Distinguish an observed sequence from a source-declared open domain.
    fn open_index_witnesses(&self, message: &MessageProjection) -> BTreeMap<String, &Range<usize>> {
        let indexed = self.indexed_slots(message);
        let mut witnessed = BTreeMap::new();
        for cell in self.payload_cells(message) {
            for prefix in message_formalization::explicit_open_prefixes(
                cell.quote,
                indexed.keys().map(String::as_str),
            ) {
                witnessed.insert(prefix.to_owned(), cell.span);
            }
            let lower = cell.quote.to_ascii_lowercase();
            let local = message_formalization::observed_indexed_ranges(std::iter::once(cell.quote));
            for clause in lower.split(". ") {
                if ![
                    "no upper limit on the number of",
                    "no maximum index",
                    "indices are unbounded",
                ]
                .iter()
                .any(|cue| clause.contains(cue))
                {
                    continue;
                }
                for prefix in indexed.keys() {
                    let prefix_lower = prefix.to_ascii_lowercase();
                    let named = clause
                        .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                        .any(|token| token == prefix_lower);
                    if named || (indexed.len() == 1 && local.contains_key(prefix)) {
                        witnessed.insert(prefix.clone(), cell.span);
                    }
                }
            }
        }
        witnessed
    }

    pub(super) fn payload_gaps(
        &self,
        ir: &SemanticIr,
        entity: &str,
        message: &MessageProjection,
    ) -> PayloadGaps<'a> {
        self.contract_gaps(
            &ir.message_semantics,
            &message_formalization::subject(entity),
            message,
        )
    }

    pub(super) fn cardinality_issue(
        &self,
        message: &MessageProjection,
        records: &BTreeMap<String, Record>,
        subject: &str,
    ) -> Option<message_payload_cardinality::Issue> {
        let rows = self.payload_rows(message).collect::<Vec<_>>();
        let mut bounds = BTreeMap::<_, BTreeSet<_>>::new();
        for (index, row) in rows.iter().enumerate() {
            for header in self
                .rows
                .iter()
                .filter(|header| {
                    header.table == row.table && header.grid_row == 0 && row.grid_row > 0
                })
                .flat_map(|header| &header.cells)
            {
                let Some(cell) = row.cells.iter().find(|cell| cell.column == header.column) else {
                    continue;
                };
                let mut evidence = vec![header.span, cell.span];
                let bound = message_payload_cardinality::count_cell(header.quote, cell.quote)
                    .or_else(|| {
                        // A qualifier on the next physical row can finish the
                        // count cell of the same original declaration.
                        let next = rows.get(index + 1)?;
                        if next.table != row.table
                            || row.grid_row.checked_add(1) != Some(next.grid_row)
                        {
                            return None;
                        }
                        let qualifier = next
                            .cells
                            .iter()
                            .find(|other| other.column == header.column)?;
                        let qualifier_text = qualifier.quote.trim();
                        let count_text = cell.quote.trim();
                        if !matches!(
                            qualifier_text.to_ascii_lowercase().as_str(),
                            "(minimum)" | "(maximum)"
                        ) || !count_text.bytes().all(|byte| byte.is_ascii_digit())
                            || row.logical != next.logical
                        {
                            return None;
                        }
                        let bound = message_payload_cardinality::count_cell(
                            header.quote,
                            &format!("{count_text} {qualifier_text}"),
                        )?;
                        evidence.push(qualifier.span);
                        Some(bound)
                    });
                if let Some(bound) = bound {
                    bounds.entry(bound).or_default().extend(
                        evidence
                            .into_iter()
                            .map(|span| format!("evidence:{}:{}", span.start, span.end)),
                    );
                }
            }
        }
        message_payload_cardinality::check(records, subject, bounds)
    }

    pub(super) fn contract_gaps(
        &self,
        records: &BTreeMap<String, Record>,
        subject: &str,
        message: &MessageProjection,
    ) -> PayloadGaps<'a> {
        use crate::workflows::message_semantics::{Binding, Fact, Presence};
        let bindings: Vec<_> = payload_fields(records, subject)
            .filter_map(|record| match record.finding.supported_fact() {
                Some(Fact::Parameter {
                    message,
                    binding,
                    value,
                    presence,
                    default,
                    ..
                }) if message == subject => Some((binding, value, presence, default)),
                _ => None,
            })
            .collect();
        let open_indexes = self.open_index_witnesses(message);
        let named_enumerations = if records.contains_key(&format!("{subject}:payload_alternatives"))
        {
            BTreeSet::new()
        } else {
            self.named_enumerations(message)
                .into_iter()
                .filter_map(|(name, witnesses)| {
                    let covered = bindings.iter().any(|(binding, value, ..)| {
                        matches!(binding, Binding::Key { name: key, .. } if key == name)
                            && witnesses.iter().all(|witness| {
                                message_payload_quality::represents_domain(value, &witness.values)
                            })
                    });
                    (!covered).then_some(name)
                })
                .collect()
        };
        let mut interval_conflicts = BTreeMap::<String, BTreeSet<String>>::new();
        for (binding, value, ..) in &bindings {
            let Binding::Key { name, .. } = binding else {
                continue;
            };
            for cell in self.payload_cells(message) {
                if let Some((low, high)) =
                    message_payload_quality::endpoint_only_domain(cell.quote, name, value)
                {
                    interval_conflicts
                        .entry(format!("{name} = {low}..={high}"))
                        .or_default()
                        .insert(message_formalization::evidence_id(cell.span));
                }
            }
        }
        PayloadGaps {
            fragmented_properties: self.joined_contract_gaps(message,subject,records),
            interval_conflicts,
            named_presence_groups: self.named_presence_groups(message,subject).into_keys().collect(),
            open_key_extensions: self.payload_cells(message).filter(|cell|admits_vendor_defined_keys(cell.quote))
                .map(|cell|format!("evidence:{}:{}",cell.span.start,cell.span.end)).collect(),
            optional_positions: self.uncovered_optional_positions(message, records, subject),
            numeric_positions: self.uncovered_numeric_positions(message, records, subject),
            named_enumerations,
            named_presence: self.uncovered_named_presence(message, records, subject),
            named: self
                .named_slots(message)
                .into_iter()
                .filter(|name| {
                    !bindings
                        .iter()
                        .any(|(binding, ..)| message_wire_rust::named_binding_covers(binding, name))
                })
                .collect(),
            indexed: self
                .indexed_slots(message)
                .into_iter()
                .filter_map(|(prefix, range)| {
                    (!bindings.iter().any(|(binding, ..)| {
                        matches!(
                            binding, Binding::IndexedKey { prefix: key, domain, .. }
                                if key == &prefix && domain.minimum <= *range.start()
                                    && domain.maximum.is_none_or(|maximum| {
                                        !open_indexes.contains_key(&prefix) && maximum >= *range.end()
                                    })
                        )
                    }))
                    .then_some(prefix)
                })
                .collect(),
            fixed: self
                .fixed_values(message)
                .into_iter()
                .filter_map(|(name, required)| {
                    let covered = bindings.iter().any(|(binding, domain, ..)| {
                        matches!(binding, Binding::Key { name: key, .. } if key == name)
                            && required
                                .iter()
                                .all(|witness| represents_fixed_value(domain, &witness.value))
                    });
                    (!covered).then_some(name)
                })
                .collect(),
            named_defaults: self.printed_defaults(message).into_iter().filter_map(|(name, required)| {
                let bound = bindings.iter().any(|(binding, ..)| matches!(binding, Binding::Key {name:key, ..} if key == name));
                // A missing binding is already an open named-slot obligation. Its printed
                // decimal remains separately visible in the master throughout recovery.
                if !bound && required.iter().all(|w| w.typed.is_none()) {
                    return None;
                }
                let covered = bindings.iter().any(|(binding, _, presence, default)| {
                    matches!(binding, Binding::Key { name: key, .. } if key == name)
                        && matches!(presence, Presence::Optional {})
                        && required.iter().all(|witness| witness.typed.is_some() && default.as_ref() == witness.typed.as_ref())
                });
                (!covered).then_some(name)
            }).collect(),
            positional_defaults: self
                .positional_defaults(message)
                .into_iter()
                .filter_map(|(index, required)| {
                    let covered = bindings.iter().any(|(binding, _, presence, default)| {
                        matches!(binding, Binding::Position { index: slot } if *slot == index)
                            && matches!(presence, Presence::Optional {})
                            && required
                                .iter()
                                .all(|witness| default.as_ref() == Some(&witness.value))
                    });
                    (!covered).then_some(index)
                })
                .collect(),
        }
    }

    /// Reconstruct value labels from an owned wire definition and a separate
    /// description that identifies the same parameter and closed domain.
    pub(super) fn enumeration_meanings(
        &self,
        message: &MessageProjection,
        subject: &str,
        records: &BTreeMap<String, Record>,
    ) -> BTreeMap<String, Record> {
        use crate::workflows::message_semantics::{Binding, Fact, Finding, ValueType};
        let mut meanings = BTreeMap::new();
        if let Some(entry) = self.joined_contract(message) {
            let mut fields_by_position = BTreeMap::<_, Vec<_>>::new();
            for (id, record) in records {
                let Some(Fact::Parameter {
                    message: owner,
                    binding: Binding::Position { index },
                    value,
                    ..
                }) = record.finding.supported_fact()
                else {
                    continue;
                };
                if owner == subject {
                    fields_by_position
                        .entry(*index)
                        .or_default()
                        .push((id, record, value));
                }
            }
            for (index, fields) in fields_by_position {
                let [(id, record, value)] = fields.as_slice() else {
                    continue;
                };
                let Some(gloss) = entry.position_meanings(index) else {
                    continue;
                };
                let expected = gloss.labels.keys().map(String::as_str).collect();
                if !message_payload_quality::represents_domain(value, &expected)
                    || !entry.fields[index]
                        .evidence
                        .iter()
                        .all(|span| fragmented::cites(record, span))
                {
                    continue;
                }
                meanings.insert(
                    format!("{id}:source_enumeration_meanings"),
                    Record {
                        requires: [(*id).clone()].into(),
                        evidence: gloss
                            .witnesses
                            .iter()
                            .map(message_formalization::evidence_id)
                            .collect(),
                        finding: Finding::Structural {
                            fact: Fact::EnumerationMeanings {
                                parameter: (*id).clone(),
                                labels: gloss.labels,
                            },
                        },
                    },
                );
            }
        }
        for (id, field) in records {
            let Some(Fact::Parameter {
                message: owner,
                binding: Binding::Key { name, separator },
                value,
                ..
            }) = field.finding.supported_fact()
            else {
                continue;
            };
            if owner != subject {
                continue;
            }
            let values: BTreeSet<String> = match value {
                ValueType::CanonicalEnumeration { values }
                | ValueType::Enumeration {
                    values,
                    case_sensitive: true,
                } => values.clone(),
                ValueType::IntegerEnumeration { values } => {
                    values.iter().map(ToString::to_string).collect()
                }
                _ => continue,
            };
            let domain = values.iter().map(String::as_str).collect::<BTreeSet<_>>();
            let mut candidates = BTreeMap::<_, BTreeSet<_>>::new();
            let mut conflicting_domain = false;
            for row in self.payload_rows(message) {
                for wire in &row.cells {
                    let Some(rhs) = wire
                        .quote
                        .trim()
                        .strip_prefix(name)
                        .and_then(|s| s.trim_start().strip_prefix(separator))
                        .map(str::trim)
                    else {
                        continue;
                    };
                    let rhs = rhs
                        .split_once("(optional)")
                        .map_or(rhs, |(before, _)| before)
                        .trim();
                    let Some(labels) = message_payload_cardinality::labelled_literals(rhs, &domain)
                    else {
                        continue;
                    };
                    for description in &row.cells {
                        if wire.column == description.column {
                            continue;
                        }
                        let Some((_, clause)) = description.quote.split_once(&format!("({name})"))
                        else {
                            continue;
                        };
                        let Some((qualification, set)) = clause.split_once('{') else {
                            continue;
                        };
                        let Some((literals, _)) = set.split_once('}') else {
                            continue;
                        };
                        // A following parameter's explicit key ends the scope of
                        // this description. A different domain is adverse evidence.
                        let another_key = qualification.split('(').skip(1).any(|part| {
                            part.split_once(')').is_some_and(|(key, _)| {
                                key.starts_with(|c: char| c.is_alphabetic())
                                    && key.chars().all(|c| c.is_alphanumeric() || c == '_')
                            })
                        });
                        if another_key {
                            continue;
                        }
                        if literals.split(',').map(str::trim).collect::<BTreeSet<_>>() == domain {
                            candidates.entry(labels.clone()).or_default().extend(
                                [wire.span, description.span]
                                    .map(message_formalization::evidence_id),
                            );
                        } else {
                            conflicting_domain = true;
                        }
                    }
                }
            }
            if !conflicting_domain
                && candidates.len() == 1
                && let Some((labels, evidence)) = candidates.pop_first()
            {
                meanings.insert(
                    format!("{id}:source_enumeration_meanings"),
                    Record {
                        requires: [id.clone()].into(),
                        evidence,
                        finding: Finding::Structural {
                            fact: Fact::EnumerationMeanings {
                                parameter: id.clone(),
                                labels,
                            },
                        },
                    },
                );
            }
        }
        meanings
    }

    /// Two separately formatted cells must put the same literal names on
    /// either side of an explicit optional marker in the same owned row.
    pub(super) fn partition_witnesses(
        &self,
        message: &MessageProjection,
        primary: &BTreeSet<String>,
        optional: &BTreeSet<String>,
    ) -> Option<serde_json::Value> {
        if primary.is_empty() || optional.is_empty() {
            return None;
        }
        let mut rows=self.payload_rows(message).filter_map(|row| {
            let mut lists=BTreeMap::new();
            for cell in &row.cells {
                let Some((kind, before, marker, after)) = optional_section(cell.quote) else { continue };
                let mentions=|text:&str,key:&str| if kind=="wire_list" {
                    text.match_indices(key).any(|(at,_)|!text[..at].ends_with(|c:char|c.is_ascii_alphanumeric() || c=='_') && text[at+key.len()..].trim_start().starts_with('='))
                } else { text.contains(&format!("({key})")) };
                if !primary.iter().all(|key|mentions(before,key) && !mentions(after,key)) ||
                   !optional.iter().all(|key|mentions(after,key) && !mentions(before,key)) {continue;}
                let slice=serde_json::json!({"cell":[cell.span.start,cell.span.end],"before":before,"marker":marker,"after":after});
                if lists.insert(kind,slice).is_some() {return None;}
            }
            (lists.len()==2).then(||serde_json::json!(lists))
        });
        rows.next().filter(|_| rows.next().is_none())
    }

    pub(super) fn named_presence(
        &self,
        message: &MessageProjection,
    ) -> BTreeMap<&'a str, Vec<(bool, &'a Range<usize>)>> {
        let mut presence = BTreeMap::<_, Vec<_>>::new();
        let named = self.named_witnesses(message);
        for cell in self.payload_cells(message) {
            for key in cell_named_slots(cell.quote, &BTreeSet::new()) {
                if !named
                    .get(key)
                    .is_some_and(|spans| spans.contains(&cell.span))
                {
                    continue;
                }
                for (offset, _) in cell.quote.match_indices(key).filter(|(offset, _)| {
                    cell.quote[*offset + key.len()..]
                        .trim_start()
                        .starts_with('=')
                }) {
                    let prefix = cell.quote[..offset].trim_end().to_ascii_lowercase();
                    let mut annotations = [
                        ("(optional)", true),
                        ("(required)", false),
                        ("(mandatory)", false),
                    ]
                    .into_iter()
                    .filter(|(annotation, _)| prefix.ends_with(annotation));
                    if let Some((_, optional)) = annotations.next() {
                        presence.entry(key).or_default().push((optional, cell.span));
                    }
                }
            }
        }
        presence
    }

    /// A named group can follow positional operands. Check an existing binding
    /// against both the field-list marker and the corresponding description
    /// marker. Missing keys already have a separate source inventory.
    pub(super) fn bound_named_presence(
        &self,
        message: &MessageProjection,
        records: &BTreeMap<String, Record>,
        subject: &str,
    ) -> BTreeMap<&'a str, Vec<(bool, &'a Range<usize>)>> {
        use crate::workflows::message_semantics::{Binding, Fact};
        let mut presence = self.named_presence(message);
        let keys: BTreeSet<_> = payload_fields(records, subject)
            .filter_map(|field| match field.finding.supported_fact()? {
                Fact::Parameter {
                    message,
                    binding: Binding::Key { name, .. },
                    ..
                } if message == subject => Some(name.as_str()),
                _ => None,
            })
            .collect();
        if keys.is_empty() {
            return presence;
        }
        let domains = self.paired_braced_domains(message);
        for row in self.payload_rows(message) {
            let Some([_, _, _, fields]) = self.count_and_field_cells(row) else {
                continue;
            };
            let Some(("wire_list", _, _, tail)) = optional_section(fields.quote) else {
                continue;
            };
            for (name, _) in message_formalization::keyed_enumerations(tail) {
                let Some(proof) = domains.get(name).filter(|_| keys.contains(name)) else {
                    continue;
                };
                for description in &row.cells {
                    let Some(("descriptions", before, _, after)) =
                        optional_section(description.quote)
                    else {
                        continue;
                    };
                    let marker = format!("({name})");
                    if before.contains(&marker)
                        || !after.contains(&marker)
                        || description.column == fields.column
                        || ![fields.span, description.span]
                            .iter()
                            .all(|span| proof.iter().any(|w| w.span == *span))
                    {
                        continue;
                    }
                    let entries = presence.entry(name).or_default();
                    for span in [fields.span, description.span] {
                        if !entries.contains(&(true, span)) {
                            entries.push((true, span));
                        }
                    }
                }
            }
        }
        presence
    }

    pub(super) fn uncovered_named_presence(
        &self,
        message: &MessageProjection,
        records: &BTreeMap<String, Record>,
        subject: &str,
    ) -> BTreeSet<&'a str> {
        use crate::workflows::message_semantics::{Binding, Fact, Presence};
        if records.contains_key(&format!("{subject}:payload_alternatives")) {
            return BTreeSet::new();
        }
        self.bound_named_presence(message, records, subject)
            .into_iter()
            .filter_map(|(name, witnesses)| {
                let covered = payload_fields(records, subject).any(|record| {
                    matches!(record.finding.supported_fact(),
                    Some(Fact::Parameter { binding: Binding::Key { name: key, .. }, presence, .. })
                        if key == name && witnesses.iter().all(|(optional, _)| {
                            matches!((optional, presence),
                                (true, Presence::Optional {}) | (false, Presence::Required {}))
                        }))
                });
                (!covered).then_some(name)
            })
            .collect()
    }

    pub(super) fn named_presence_issue(
        &self,
        message: &MessageProjection,
        records: &BTreeMap<String, Record>,
        subject: &str,
    ) -> Option<Record> {
        use crate::workflows::message_semantics::Finding;
        if !records.contains_key(&format!("{subject}:operative")) {
            return None;
        }
        let gaps = self.uncovered_named_presence(message, records, subject);
        if gaps.is_empty() {
            return None;
        }
        let annotated = self.bound_named_presence(message, records, subject);
        let evidence = gaps
            .iter()
            .flat_map(|name| &annotated[name])
            .map(|(_, span)| format!("evidence:{}:{}", span.start, span.end))
            .collect::<BTreeSet<_>>();
        let contradictory = gaps.iter().any(|name| {
            annotated[name]
                .windows(2)
                .any(|pair| pair[0].0 != pair[1].0)
        });
        let issue = format!("Explicit named field presence remains unresolved: {gaps:?}");
        Some(Record {
            finding: if contradictory && evidence.len() >= 2 {
                Finding::Conflicting { issue }
            } else {
                Finding::Unknown { issue }
            },
            requires: BTreeSet::from([subject.to_owned()]),
            evidence,
        })
    }

    pub(super) fn named_enumerations(
        &self,
        message: &MessageProjection,
    ) -> BTreeMap<&'a str, Vec<DomainWitness<'a>>> {
        let mut domains = self.literal_key_domains(message);
        for (key, witnesses) in self.described_key_domains(message) {
            domains.entry(key).or_default().extend(witnesses);
        }
        domains
    }

    fn literal_key_domains(
        &self,
        message: &MessageProjection,
    ) -> BTreeMap<&'a str, Vec<DomainWitness<'a>>> {
        let known = self.named_slots(message);
        let mut domains = BTreeMap::<_, Vec<_>>::new();
        for cell in self.payload_cells(message) {
            if cell
                .quote
                .trim_start()
                .to_ascii_lowercase()
                .starts_with("example")
            {
                continue;
            }
            for (key, values) in message_formalization::declared_keyed_enumerations(cell.quote) {
                if known.contains(key) {
                    domains.entry(key).or_default().push(DomainWitness {
                        values,
                        span: cell.span,
                        assignment: None,
                    });
                }
            }
        }
        domains
    }

    fn count_and_field_cells<'row>(&'row self, row: &'row Row<'a>) -> Option<[&'row Cell<'a>; 4]> {
        let headers = || {
            self.rows
                .iter()
                .filter(|header| header.table == row.table && header.grid_row == 0)
                .flat_map(|header| &header.cells)
        };
        let mut columns = headers().filter(|cell| {
            matches!(
                cell.quote.trim().to_ascii_lowercase().as_str(),
                "count"
                    | "parameter count"
                    | "field count"
                    | "number of parameters"
                    | "no. of parameter(s)"
                    | "no. of parameters"
            )
        });
        let header = columns.next().filter(|_| columns.next().is_none())?;
        let mut field_columns = headers().filter(|cell| {
            matches!(
                cell.quote.trim().to_ascii_lowercase().as_str(),
                "fields" | "parameters" | "parameter types" | "name of the parameters"
            )
        });
        let field_column = field_columns
            .next()
            .filter(|_| field_columns.next().is_none())?;
        let count = row.cells.iter().find(|cell| cell.column == header.column)?;
        let cell = row
            .cells
            .iter()
            .find(|cell| cell.column == field_column.column)?;
        Some([header, count, field_column, cell])
    }

    pub(super) fn counted_numeric_prefix(
        &self,
        message: &MessageProjection,
    ) -> Option<message_formalization::CountedPrefix<'a>> {
        let mut rows = self.payload_rows(message).filter_map(|row| {
            let [header, count, _, fields] = self.count_and_field_cells(row)?;
            message_formalization::CountedPrefix::read(
                header.quote,
                count.quote,
                count.span,
                fields.quote,
                fields.span,
            )
        });
        rows.next().filter(|_| rows.next().is_none())
    }

    /// The count bounds the questions to ask. It is never a proof that a
    /// particular index exists or that the whole list consists of positions.
    pub(super) fn counted_position_column(
        &self,
        message: &MessageProjection,
    ) -> Option<(usize, &Range<usize>, &Range<usize>)> {
        let mut rows = self.payload_rows(message).filter_map(|row| {
            let [header, count, _, fields] = self.count_and_field_cells(row)?;
            let n = count.quote.trim().parse::<usize>().ok().or_else(|| {
                match message_payload_cardinality::count_cell(header.quote, count.quote)? {
                    message_payload_cardinality::Bound::Minimum(n) => Some(n),
                    _ => None,
                }
            })?;
            let tokens = fields.quote.split(|c: char| !c.is_ascii_alphabetic());
            let type_column = tokens.into_iter().any(|word| {
                [
                    "int", "integer", "float", "decimal", "binary", "enum", "string", "text",
                ]
                .iter()
                .any(|ty| word.eq_ignore_ascii_case(ty))
            });
            (n > 0 && n <= fields.quote.len() && type_column).then_some((
                n,
                count.span,
                fields.span,
            ))
        });
        rows.next().filter(|_| rows.next().is_none())
    }

    fn numeric_positions(&self, message: &MessageProjection) -> Option<NumericPositions<'a>> {
        let mut observed = self.payload_rows(message).filter_map(|row| {
            let [header, count, field_column, cell] = self.count_and_field_cells(row)?;
            let size = count.quote.trim().parse::<usize>().ok()?;
            let values = message_formalization::declared_numeric_types(cell.quote)?;
            if values.len() != size {
                return None;
            }
            Some(NumericPositions {
                values,
                evidence: [header.span, count.span, field_column.span, cell.span],
            })
        });
        observed.next().filter(|_| observed.next().is_none())
    }

    pub(super) fn uncovered_numeric_positions(
        &self,
        message: &MessageProjection,
        records: &BTreeMap<String, Record>,
        subject: &str,
    ) -> BTreeSet<usize> {
        use crate::workflows::message_semantics::{Binding, Fact, ValueType};
        if records.contains_key(&format!("{subject}:payload_alternatives")) {
            return BTreeSet::new();
        }
        let Some(inventory) = self.numeric_positions(message) else {
            return BTreeSet::new();
        };
        let fields = payload_fields(records, subject).collect::<Vec<_>>();
        inventory
            .values
            .into_iter()
            .enumerate()
            .filter_map(|(position, expected)| {
                let covered = fields.iter().any(|record| {
                    let Some(Fact::Parameter {
                        binding: Binding::Position { index },
                        value,
                        ..
                    }) = record.finding.supported_fact()
                    else {
                        return false;
                    };
                    *index == position
                        && matches!(
                            (&expected, value),
                            (
                                ValueType::LogicalInteger {},
                                ValueType::LogicalInteger {}
                                    | ValueType::Integer { .. }
                                    | ValueType::IntegerEnumeration { .. }
                            ) | (
                                ValueType::LogicalDecimal {},
                                ValueType::LogicalDecimal {} | ValueType::Decimal { .. }
                            )
                        )
                });
                (!covered).then_some(position)
            })
            .collect()
    }

    pub(super) fn uncovered_optional_positions(
        &self,
        message: &MessageProjection,
        records: &BTreeMap<String, Record>,
        subject: &str,
    ) -> BTreeSet<String> {
        use crate::workflows::message_semantics::{Binding, Fact, Presence, ValueType};
        let fields = payload_fields(records, subject).collect::<Vec<_>>();
        self.optional_positions(message).into_iter().filter_map(|(slot, witnesses)| {
            let covered = fields.iter().any(|record| {
                let Some(Fact::Parameter { binding: Binding::Position { index }, presence, value, .. }) = record.finding.supported_fact() else {
                    return false;
                };
                if !matches!(presence, Presence::Optional {} | Presence::Conditional { .. }) {
                    return false;
                }
                match slot {
                    PositionalSlot::Ordinal(expected) => *index == expected,
                    PositionalSlot::UnnamedAtZero(kind) => {
                        *index == 0 && match kind {
                            "int" | "integer" => matches!(value, ValueType::LogicalInteger {} | ValueType::Integer { .. } | ValueType::IntegerEnumeration { .. }),
                            "float" | "decimal" => matches!(value, ValueType::LogicalDecimal {} | ValueType::Decimal { .. }),
                            _ => matches!(value, ValueType::LogicalText {} | ValueType::CanonicalEnumeration { .. } | ValueType::Enumeration { .. }),
                        } && record.evidence.iter().any(|id| matches!(self.nodes.get(id.as_str()), Some(NodeData::Evidence { span, .. }) if
                            witnesses.first().is_some_and(|field| span.start <= field.start && field.end <= span.end)
                        ))
                    }
                }
            });
            (!covered).then(|| slot.description())
        }).collect()
    }

    pub(super) fn observes_optional_position(
        &self,
        message: &MessageProjection,
        index: usize,
    ) -> bool {
        self.optional_positions(message)
            .into_keys()
            .any(|slot| match slot {
                PositionalSlot::Ordinal(observed) => observed == index,
                PositionalSlot::UnnamedAtZero(_) => index == 0,
            })
    }

    fn optional_positions(
        &self,
        message: &MessageProjection,
    ) -> BTreeMap<PositionalSlot, Vec<&'a Range<usize>>> {
        let cells = self
            .payload_cells(message)
            .filter(|cell| {
                let text = cell.quote.trim_start();
                !text.starts_with("<img")
                    && !text
                        .get(..7)
                        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("example"))
            })
            .collect::<Vec<_>>();
        let mut positions = BTreeMap::<_, Vec<_>>::new();
        let ordinal = [
            "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth",
        ];
        for cell in &cells {
            let lower = cell.quote.to_ascii_lowercase();
            for clause in lower.split(". ").filter(|text| {
                !text.contains("key") && !text.contains("named") && !text.contains('=')
            }) {
                let words = clause
                    .split(|ch: char| !ch.is_ascii_alphanumeric())
                    .filter(|word| !word.is_empty())
                    .collect::<Vec<_>>();
                for (index, word) in ordinal.iter().enumerate() {
                    let declared = words.windows(3).any(|window| {
                        matches!(window, ["optional", position, "field" | "parameter"] if position == word)
                    }) || words.windows(4).any(|window| {
                        matches!(window, [position, "field" | "parameter", "is", "optional"] if position == word)
                    });
                    if declared {
                        positions
                            .entry(PositionalSlot::Ordinal(index))
                            .or_default()
                            .push(cell.span);
                    }
                }
            }
        }
        let has_zero_minimum = cells
            .iter()
            .find(|cell| matches!(cell.quote.trim(), "0(minimum)" | "0 (minimum)"));
        if let Some(minimum) = has_zero_minimum {
            let mut candidates = cells.iter().filter_map(|cell| {
                let (kind, label) = cell
                    .quote
                    .trim()
                    .strip_prefix("(optional)")?
                    .trim()
                    .split_once(char::is_whitespace)?;
                let valid_kind = ["int", "integer", "float", "decimal", "string"]
                    .into_iter()
                    .find(|candidate| candidate.eq_ignore_ascii_case(kind))?;
                (!label.trim().is_empty()
                    && label
                        .trim()
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, ' ' | '_' | '-')))
                .then_some((valid_kind, cell.span))
            });
            if let Some((kind, span)) = candidates.next().filter(|_| candidates.next().is_none()) {
                positions.insert(
                    PositionalSlot::UnnamedAtZero(kind),
                    vec![span, minimum.span],
                );
            }
        }
        positions
    }

    fn declared_name_spans(&self, message: &MessageProjection) -> BTreeSet<(usize, usize)> {
        message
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
            .collect()
    }

    pub(super) fn payload_quotes(
        &self,
        message: &MessageProjection,
    ) -> impl Iterator<Item = (&'a Range<usize>, &'a str)> {
        self.payload_cells(message)
            .map(|cell| (cell.span, cell.quote))
    }

    fn payload_cells(&self, message: &MessageProjection) -> impl Iterator<Item = &Cell<'a>> {
        let declared_name_spans = self.declared_name_spans(message);
        self.payload_rows(message)
            .flat_map(|row| &row.cells)
            .filter(move |cell| !declared_name_spans.contains(&(cell.span.start, cell.span.end)))
    }

    pub(super) fn joined_at(
        &self,
        index: usize,
    ) -> Option<super::super::message_fragments::Entry<'a>> {
        use super::super::message_fragments::{Cell as OriginalCell, joined_entry};
        let first = &self.rows[index];
        let pairs = self.rows[index..]
            .iter()
            .enumerate()
            .map_while(|(step, row)| {
                if row.table != first.table
                    || row.grid_row != first.grid_row + step
                    || self.header_row(row)
                {
                    return None;
                }
                let [left, right] = row.cells.as_slice() else {
                    return None;
                };
                (left.column == 0
                    && right.column == 1
                    && [left, right]
                        .iter()
                        .all(|cell| !cell.header && cell.colspan == 1 && cell.rowspan == 1))
                .then(|| {
                    [left, right].map(|cell| OriginalCell {
                        span: cell.span.clone(),
                        quote: cell.quote,
                    })
                })
            });
        joined_entry(pairs)
    }

    fn joined_frame_example(
        &self,
        index: usize,
        cell: &Cell<'_>,
        alternative: &DeclarationAlternative,
    ) -> bool {
        let Some(NodeData::Evidence { span, .. }) =
            self.nodes.get(alternative.name_evidence.as_str())
        else {
            return false;
        };
        let Some((before, after)) = span
            .start
            .checked_sub(cell.span.start)
            .filter(|_| span.end <= cell.span.end)
            .and_then(|offset| cell.quote.split_at_checked(offset))
        else {
            return false;
        };
        let Some(cue) = before.strip_suffix('"') else {
            return false;
        };
        let Some((frame, _)) = after.split_once('"') else {
            return false;
        };
        if !cue
            .trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ':'))
            .split(|c: char| !c.is_alphabetic())
            .next_back()
            .is_some_and(|word| word.eq_ignore_ascii_case("example"))
            || frame.split_whitespace().next() != Some(alternative.name.as_str())
        {
            return false;
        }
        self.rows[..index]
            .iter()
            .enumerate()
            .rev()
            .take_while(|(_, row)| row.table == self.rows[index].table)
            .filter_map(|(start, _)| self.joined_at(start))
            .any(|entry| {
                entry.selector == alternative.name
                    && entry.frame == frame
                    && entry.cells.iter().any(|part| part.span == *cell.span)
            })
    }

    /// The original cell and declaration name must agree at the same offset.
    /// No declaration can acquire this evidence by spelling alone.
    pub(super) fn reviewed_fragments(
        &self,
        declarations: &BTreeSet<String>,
    ) -> BTreeMap<String, super::super::message_fragments::Entry<'a>> {
        let mut entries = BTreeMap::new();
        for id in declarations {
            let Some(NodeData::Declaration { alternatives, .. }) = self.nodes.get(id.as_str())
            else {
                continue;
            };
            if self.role(id) != DeclarationRole::Candidate {
                continue;
            }
            for alt in alternatives
                .iter()
                .filter(|alt| alt.origin.is_reviewed_catalogue())
            {
                let Some(NodeData::Evidence { span, .. }) =
                    self.nodes.get(alt.name_evidence.as_str())
                else {
                    continue;
                };
                for (index, cell) in self.locations(id) {
                    if cell.column == 0
                        && cell.quote.trim_start().starts_with(&alt.name)
                        && span.start
                            == cell.span.start + cell.quote.len() - cell.quote.trim_start().len()
                        && let Some(entry) = self.joined_at(index)
                        && entry.selector == alt.name
                    {
                        entries.insert(alt.declaration_evidence.clone(), entry);
                    }
                }
            }
        }
        entries
    }

    fn owned_rows(&self, index: usize, cell: &Cell<'_>) -> BTreeSet<usize> {
        let first = &self.rows[index];
        let mut rows: BTreeSet<_> = self.logical[first.logical].iter().copied().collect();
        if cell.rowspan > 1 {
            let covered = first.grid_row..first.grid_row.saturating_add(cell.rowspan);
            rows.extend(self.rows.iter().enumerate().filter_map(|(index, row)| {
                (row.table == first.table && covered.contains(&row.grid_row)).then_some(index)
            }));
        }
        rows
    }

    fn payload_rows(&self, message: &MessageProjection) -> impl Iterator<Item = &Row<'a>> {
        let rows: BTreeSet<_> = message
            .declarations
            .iter()
            .filter(|id| self.role(id) == DeclarationRole::Candidate)
            .flat_map(|id| self.locations(id))
            .flat_map(|(index, cell)| self.owned_rows(index, cell))
            .collect();
        rows.into_iter().map(|index| &self.rows[index])
    }

    pub(super) fn owned_cells_at(
        &self,
        message: &MessageProjection,
        anchor: &str,
    ) -> impl Iterator<Item = &'a Range<usize>> {
        let rows: BTreeSet<_> = message.declarations.iter()
            .filter(|id| self.role(id) == DeclarationRole::Candidate)
            .filter(|id| {
                matches!(self.nodes.get(id.as_str()), Some(NodeData::Declaration { alternatives, .. })
                    if alternatives.iter().any(|alternative| alternative.declaration_evidence == anchor))
            })
            .flat_map(|id| self.locations(id))
            .flat_map(|(index, cell)| self.owned_rows(index, cell))
            .collect();
        rows.into_iter()
            .flat_map(|index| &self.rows[index].cells)
            .filter(|cell| !cell.header && !cell.quote.trim().is_empty())
            .map(|cell| cell.span)
    }

    pub(super) fn positional_defaults(
        &self,
        message: &MessageProjection,
    ) -> BTreeMap<usize, Vec<LiteralWitness<&'a Range<usize>>>> {
        let mut defaults = self.named_positional_defaults(message);
        let rows: Vec<_> = self.payload_rows(message).collect();
        let tuple = rows
            .iter()
            .flat_map(|row| {
                row.cells.iter().filter_map(|types| {
                    let count = message_formalization::numbered_numeric_count(types.quote)?;
                    let mut matching = row.cells.iter().filter(|cell| {
                        cell.span != types.span && cell.quote.trim().parse::<usize>() == Ok(count)
                    });
                    let declared_count = matching.next()?;
                    matching
                        .next()
                        .is_none()
                        .then_some((count, types.span, declared_count.span))
                })
            })
            .collect::<Vec<_>>();
        let [(count, types, declared_count)] = tuple.as_slice() else {
            return defaults;
        };
        let witnesses = rows
            .iter()
            .flat_map(|row| &row.cells)
            .filter_map(|cell| {
                let value = message_formalization::final_default_clause(*count, cell.quote)?;
                Some(LiteralWitness {
                    value: Literal::Integer(value),
                    evidence: vec![types, declared_count, cell.span],
                })
            })
            .collect::<Vec<_>>();
        if !witnesses.is_empty() {
            defaults.entry(count - 1).or_default().extend(witnesses);
        }
        defaults
    }

    /// Resolve an omission clause by field label only inside an unambiguous
    /// counted tuple. The order and label must be printed in the original cells.
    pub(super) fn named_positional_defaults(
        &self,
        message: &MessageProjection,
    ) -> BTreeMap<usize, Vec<LiteralWitness<&'a Range<usize>>>> {
        let declared_name_spans = self.declared_name_spans(message);
        let rows: Vec<_> = self.payload_rows(message).collect();
        let mut declarations = rows.iter().flat_map(|row| {
            row.cells.iter().filter_map(|types| {
                let names = message_formalization::packed_decimal_ids(types.quote)?;
                let mut matching = row.cells.iter().filter(|cell| {
                    !declared_name_spans.contains(&(cell.span.start, cell.span.end))
                        && cell.span != types.span
                        && cell.quote.trim().parse::<usize>() == Ok(names.len())
                });
                let count = matching.next().filter(|_| matching.next().is_none())?;
                Some((names, types.span, count.span))
            })
        });
        let Some((names, types, count)) = declarations
            .next()
            .filter(|_| declarations.next().is_none())
        else {
            return BTreeMap::new();
        };
        let mut defaults = BTreeMap::<_, Vec<_>>::new();
        for cell in rows.iter().flat_map(|row| &row.cells) {
            for (index, label) in names.iter().enumerate() {
                if let Some(value) = message_formalization::named_decimal_default(cell.quote, label)
                {
                    defaults.entry(index).or_default().push(LiteralWitness {
                        value: Literal::Integer(value),
                        evidence: vec![types, count, cell.span],
                    });
                }
            }
        }
        defaults
    }

    pub(super) fn named_defaults(
        &self,
        message: &MessageProjection,
    ) -> BTreeMap<&'a str, Vec<LiteralWitness<&'a Range<usize>>>> {
        let known = self.named_witnesses(message);
        let mut defaults: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for row in self.payload_rows(message) {
            for cell in &row.cells {
                for clause in cell.quote.split(". ") {
                    let clause = clause.trim().trim_end_matches('.');
                    if let Some((name, literal)) = clause.split_once(" defaults to ")
                        && let Some((name, _)) = known.get_key_value(name.trim_matches('`'))
                        && let Some(value) = single_literal(literal)
                    {
                        defaults.entry(*name).or_default().push(LiteralWitness {
                            value,
                            evidence: vec![cell.span],
                        });
                    }
                    let Some((label, value)) = clause
                        .strip_prefix("If the ")
                        .and_then(|clause| {
                            clause.split_once(" is not specified, it is assumed to be ")
                        })
                        .and_then(|(label, value)| Some((label, single_literal(value)?)))
                    else {
                        continue;
                    };
                    let description = cell.quote.split_once(" (");
                    let Some((title, described_key)) = description
                        .and_then(|(title, rest)| Some((title, rest.split_once(')')?.0)))
                    else {
                        continue;
                    };
                    if !title
                        .split_whitespace()
                        .next_back()
                        .is_some_and(|word| word.eq_ignore_ascii_case(label))
                    {
                        continue;
                    }
                    let Some((&name, spans)) = known.get_key_value(described_key) else {
                        continue;
                    };
                    let mut bindings = row
                        .cells
                        .iter()
                        .filter(|binding| spans.contains(&binding.span));
                    if let Some(binding) = bindings.next()
                        && bindings.next().is_none()
                        && binding.span != cell.span
                    {
                        defaults.entry(name).or_default().push(LiteralWitness {
                            value,
                            evidence: vec![cell.span, binding.span],
                        });
                    }
                }
            }
        }
        defaults
    }

    /// Only a whole, unconditional choice clause and literal keys from this
    /// declaration can establish a group. A count by itself cannot name its members.
    pub(super) fn named_presence_groups(
        &self,
        message: &MessageProjection,
        subject: &str,
    ) -> BTreeMap<String, Record> {
        use crate::workflows::message_semantics::{Fact, Finding};
        let mut groups = BTreeMap::new();
        let mut bindings = None;
        for cell in self.payload_cells(message) {
            let text = cell.quote.trim().trim_end_matches('.');
            let Some((names, exactly_one)) = text
                .strip_prefix("Exactly one of ")
                .map(|s| (s, true))
                .or_else(|| text.strip_prefix("At least one of ").map(|s| (s, false)))
            else {
                continue;
            };
            let Some(names) = [
                " must be present",
                " must be supplied",
                " must be specified",
            ]
            .iter()
            .find_map(|suffix| names.strip_suffix(suffix)) else {
                continue;
            };
            let known = bindings.get_or_insert_with(|| self.named_witnesses(message));
            let keys = names.replace(", or ", ", ").replace(" or ", ", ");
            let names: Vec<_> = keys.split(", ").map(|s| s.trim_matches('`')).collect();
            let keys: BTreeSet<_> = names.iter().map(|s| (*s).to_string()).collect();
            if keys.len() < 2
                || keys.len() != names.len()
                || !names.iter().all(|k| known.contains_key(k))
            {
                continue;
            }
            let evidence = std::iter::once(cell.span)
                .chain(names.iter().flat_map(|key| known[key].iter().copied()))
                .map(|span| format!("evidence:{}:{}", span.start, span.end))
                .collect();
            groups.insert(
                format!("{subject}:source_named_group:{}", cell.span.start),
                Record {
                    evidence,
                    requires: BTreeSet::from([subject.to_owned(), format!("{subject}:operative")]),
                    finding: Finding::Structural {
                        fact: Fact::NamedPresenceGroup {
                            message: subject.into(),
                            keys,
                            exactly_one,
                        },
                    },
                },
            );
        }
        groups
    }

    pub(super) fn named_epoch_unit(
        &self,
        message: &MessageProjection,
        key: &str,
    ) -> Option<(&'a str, BTreeSet<String>)> {
        let bindings = self.named_witnesses(message);
        let wires = bindings.get(key)?;
        let mut unit = None;
        let mut evidence = BTreeSet::new();
        for row in self.payload_rows(message) {
            for cell in &row.cells {
                let Some(measurement) =
                    message_payload_quality::named_epoch_measurement(cell.quote, key)
                else {
                    continue;
                };
                let mut operands = row.cells.iter().filter(|operand| {
                    operand.column != cell.column
                        && wires.contains(&operand.span)
                        && message_payload_quality::has_named_epoch_operand(
                            operand.quote,
                            key,
                            measurement,
                        )
                });
                let operand = operands.next().filter(|_| operands.next().is_none())?;
                if unit.is_some_and(|unit| unit != measurement) {
                    return None;
                }
                unit = Some(measurement);
                evidence.extend([cell.span, operand.span].map(message_formalization::evidence_id));
            }
        }
        self.supports_named_binding(message, key, &evidence)
            .then_some((unit?, evidence))
    }

    fn integer_intervals(
        &self,
        projection: &MessageProjection,
        subject: &str,
        records: &BTreeMap<String, Record>,
    ) -> BTreeMap<String, Record> {
        use crate::workflows::message_semantics::{Binding, Fact, Finding, ValueType};
        let mut fields = BTreeMap::<_, Option<_>>::new();
        for (parameter, record) in records {
            let Some(Fact::Parameter {
                message,
                binding: Binding::Key { name, .. },
                value,
                ..
            }) = record.finding.supported_fact()
            else {
                continue;
            };
            if message != subject {
                continue;
            }
            let integer = matches!(
                value,
                ValueType::LogicalInteger {}
                    | ValueType::IntegerEnumeration { .. }
                    | ValueType::Integer { .. }
            );
            fields
                .entry(name)
                .and_modify(|previous| *previous = None)
                .or_insert(integer.then_some((parameter, record)));
        }
        let mut intervals = BTreeMap::new();
        for (name, field) in fields {
            let Some((parameter, record)) = field else {
                continue;
            };
            let mut observed = BTreeMap::<_, BTreeSet<_>>::new();
            let mut field_cites_definition = false;
            for row in self.payload_rows(projection) {
                for cell in &row.cells {
                    for bounds in
                        message_payload_quality::defined_integer_intervals(cell.quote, name)
                    {
                        let id = message_formalization::evidence_id(cell.span);
                        field_cites_definition |= record.evidence.contains(&id)
                            || row.evidence.is_some_and(|r| record.evidence.contains(r));
                        observed.entry(bounds).or_default().insert(id);
                    }
                }
            }
            if observed.len() != 1 || !field_cites_definition {
                continue;
            }
            let Some(((minimum, maximum), evidence)) = observed.into_iter().next() else {
                continue;
            };
            intervals.insert(
                format!("{subject}:source_integer_interval:{name}"),
                Record {
                    evidence,
                    requires: [
                        subject.to_owned(),
                        format!("{subject}:operative"),
                        parameter.clone(),
                    ]
                    .into(),
                    finding: Finding::Structural {
                        fact: Fact::DocumentedIntegerInterval {
                            parameter: parameter.clone(),
                            minimum,
                            maximum,
                        },
                    },
                },
            );
        }
        intervals
    }

    pub(super) fn named_source_records(
        &self,
        message: &MessageProjection,
        subject: &str,
        records: &BTreeMap<String, Record>,
    ) -> BTreeMap<String, Record> {
        use crate::workflows::message_semantics::{Fact, Finding};
        let operative = format!("{subject}:operative");
        if !matches!(records.get(&operative).and_then(|r|r.finding.supported_fact()),Some(Fact::OperativeDefinition{message}) if message == subject)
        {
            return BTreeMap::new();
        }
        let bindings = self.named_witnesses(message);
        let defaults = self
            .printed_defaults(message)
            .into_iter()
            .filter_map(|(key, witnesses)| {
                let first = witnesses.first()?;
                if !witnesses
                    .iter()
                    .all(|w| w.spelling == first.spelling && w.typed == first.typed)
                {
                    return None;
                }
                let spelling = first.spelling.clone();
                let evidence = bindings
                    .get(key)?
                    .iter()
                    .copied()
                    .chain(witnesses.iter().flat_map(|w| w.evidence.iter().copied()))
                    .map(|span| format!("evidence:{}:{}", span.start, span.end))
                    .collect();
                Some((
                    format!("{subject}:source_named_default:{key}"),
                    Record {
                        evidence,
                        requires: BTreeSet::from([subject.into(), operative.clone()]),
                        finding: Finding::Structural {
                            fact: Fact::NamedOmissionDefault {
                                message: subject.into(),
                                key: key.into(),
                                spelling,
                            },
                        },
                    },
                ))
            });
        let domains = self
            .described_key_domains(message)
            .into_iter()
            .filter_map(|(key, witnesses)| {
                let values = &witnesses.first()?.values;
                if witnesses.iter().any(|w| &w.values != values) {
                    return None;
                }
                let domain = format!("{subject}:source_named_domain:{key}");
                let evidence = witnesses
                    .iter()
                    .map(|w| message_formalization::evidence_id(w.span))
                    .collect();
                let meanings = keyed_domains::complete_meanings(values, &witnesses).map(
                    |(labels, evidence)| {
                        (
                            format!("{subject}:source_named_meanings:{key}"),
                            Record {
                                evidence,
                                requires: [subject.to_owned(), domain.clone()].into(),
                                finding: Finding::Structural {
                                    fact: Fact::NamedValueMeanings {
                                        message: subject.into(),
                                        key: key.into(),
                                        labels,
                                    },
                                },
                            },
                        )
                    },
                );
                let record = Record {
                    evidence,
                    requires: [subject.to_owned(), operative.clone()].into(),
                    finding: Finding::Structural {
                        fact: Fact::NamedValueDomain {
                            message: subject.into(),
                            key: key.into(),
                            values: values.iter().map(|value| (*value).to_owned()).collect(),
                        },
                    },
                };
                Some(std::iter::once((domain, record)).chain(meanings))
            })
            .flatten();
        let mut time_units = BTreeMap::<_, Vec<_>>::new();
        let rows: Vec<_> = self.payload_rows(message).collect();
        for (index, row) in rows.iter().enumerate() {
            for cell in &row.cells {
                let inline = message_payload_quality::named_time_measurement(cell.quote)
                    .map(|(key, unit)| (key, unit, None));
                let continued = || {
                    let (_, key) = cell.quote.trim().strip_suffix(')')?.rsplit_once(" (")?;
                    let next = rows.get(index + 1)?;
                    if row.table != next.table
                        || row.grid_row.checked_add(1) != Some(next.grid_row)
                        || next
                            .cells
                            .iter()
                            .any(|other| bindings.values().any(|spans| spans.contains(&other.span)))
                    {
                        return None;
                    }
                    let mut matches = next
                        .cells
                        .iter()
                        .filter(|other| other.column == cell.column);
                    let other = matches.next().filter(|_| matches.next().is_none())?;
                    if !continues_named_description(row, key, other) {
                        return None;
                    }
                    Some((
                        key,
                        message_payload_quality::continued_time_unit(other.quote)?,
                        Some(other.span),
                    ))
                };
                let Some((key, unit, continuation)) = inline.or_else(continued) else {
                    continue;
                };
                let placeholder = format!("{key}=");
                let mut operands = row.cells.iter().filter(|operand| {
                    operand.column != cell.column
                        && operand.quote.trim() == placeholder
                        && bindings
                            .get(key)
                            .is_some_and(|spans| spans.contains(&operand.span))
                });
                if let Some(operand) = operands.next().filter(|_| operands.next().is_none()) {
                    time_units.entry(key).or_default().push((
                        unit,
                        cell.span,
                        operand.span,
                        continuation,
                    ));
                }
            }
        }
        let time_units = time_units.into_iter().filter_map(|(key, witnesses)| {
            let unit = witnesses.first()?.0;
            let spans: Vec<_> = witnesses
                .iter()
                .flat_map(|(_, text, operand, continuation)| {
                    [*text, *operand].into_iter().chain(*continuation)
                })
                .collect();
            if witnesses.iter().any(|(other, ..)| *other != unit)
                || !bindings[key].iter().all(|span| spans.contains(span))
            {
                return None;
            }
            Some((
                format!("{subject}:source_named_unit:{key}"),
                Record {
                    evidence: spans
                        .into_iter()
                        .map(message_formalization::evidence_id)
                        .collect(),
                    requires: BTreeSet::from([subject.to_owned(), operative.clone()]),
                    finding: Finding::Structural {
                        fact: Fact::DocumentedFieldUnit {
                            message: subject.to_owned(),
                            label: key.to_owned(),
                            unit: unit.to_owned(),
                        },
                    },
                },
            ))
        });
        let mut column_units = BTreeMap::new();
        if let Some((_, count, column)) = self.counted_position_column(message)
            && let Some(NodeData::Evidence { quote, .. }) = self
                .nodes
                .get(message_formalization::evidence_id(column).as_str())
        {
            for (label, unit) in message_payload_quality::column_epoch_units(quote) {
                column_units.insert(
                    format!("{subject}:source_field_unit:{label}"),
                    Record {
                        evidence: [count, column]
                            .map(message_formalization::evidence_id)
                            .into(),
                        requires: [subject.to_owned(), operative.clone()].into(),
                        finding: Finding::Structural {
                            fact: Fact::DocumentedFieldUnit {
                                message: subject.to_owned(),
                                label: label.to_owned(),
                                unit: unit.to_owned(),
                            },
                        },
                    },
                );
            }
        }
        let partial_epoch_units = (!records.contains_key(&format!("{subject}:payload_contract"))
            && !records.contains_key(&format!("{subject}:payload_alternatives")))
        .then(|| {
            records.iter().filter_map(|(id, field)| {
                use crate::workflows::message_semantics::{Binding, ValueType};
                let Fact::Parameter {
                    message: owner,
                    binding: Binding::Key { name, .. },
                    value: ValueType::LogicalDecimal {} | ValueType::LogicalInteger {},
                    unit: None,
                    ..
                } = field.finding.supported_fact()?
                else {
                    return None;
                };
                (owner == subject).then_some((id, name))
            })
        })
        .into_iter()
        .flatten()
        .filter_map(|(id, key)| {
            let (unit, evidence) = self.named_epoch_unit(message, key)?;
            Some((
                format!("{subject}:source_named_unit:{key}"),
                Record {
                    evidence,
                    requires: [subject.to_owned(), operative.clone(), id.clone()].into(),
                    finding: Finding::Structural {
                        fact: Fact::DocumentedFieldUnit {
                            message: subject.into(),
                            label: key.clone(),
                            unit: unit.into(),
                        },
                    },
                },
            ))
        });
        defaults
            .chain(self.integer_intervals(message, subject, records))
            .chain(domains)
            .chain(partial_epoch_units)
            .chain(time_units)
            .chain(column_units)
            .chain(self.named_presence_groups(message, subject))
            .collect()
    }

    pub(super) fn fixed_values(
        &self,
        message: &MessageProjection,
    ) -> BTreeMap<&'a str, Vec<LiteralWitness<&'a Range<usize>>>> {
        let rows: Vec<_> = self.payload_rows(message).collect();
        let names = self.named_slots(message);
        let mut fixed: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for row in &rows {
            let previous = rows.iter().find(|other| {
                other.table == row.table && other.grid_row.checked_add(1) == Some(row.grid_row)
            });
            for cell in &row.cells {
                for clause in cell.quote.split(". ") {
                    let clause = clause.trim().trim_end_matches('.');
                    if let Some((name, value)) = clause.split_once(" must equal ")
                        && names.contains(name)
                        && let Some(value) = single_literal(value)
                    {
                        fixed.entry(name).or_default().push(LiteralWitness {
                            value,
                            evidence: vec![cell.span],
                        });
                    }
                    let Some(value) = clause
                        .strip_prefix("If this key is used, the value is always ")
                        .or_else(|| clause.strip_prefix("When present, the value must be "))
                        .and_then(single_literal)
                    else {
                        continue;
                    };
                    let Some(previous) = previous else {
                        continue;
                    };
                    let mut assignments = previous.cells.iter().filter_map(|binding| {
                        let (name, literal) = binding.quote.trim().split_once('=')?;
                        names.contains(name).then_some(())?;
                        Some((name, single_literal(literal)?, binding.span))
                    });
                    if let Some((name, adjoining, span)) = assignments.next()
                        && assignments.next().is_none()
                        && adjoining == value
                    {
                        fixed.entry(name).or_default().push(LiteralWitness {
                            value,
                            evidence: vec![span, cell.span],
                        });
                    }
                }
            }
        }
        fixed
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

struct NumericPositions<'a> {
    values: Vec<crate::workflows::message_semantics::ValueType>,
    evidence: [&'a Range<usize>; 4],
}

fn numbered_section(heading: &str) -> Option<(Vec<usize>, &str)> {
    let (label, title) = heading
        .trim()
        .trim_start_matches('#')
        .trim()
        .split_once(char::is_whitespace)?;
    let path = label
        .trim_end_matches('.')
        .split('.')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    Some((path, title.trim_start()))
}

fn illustrative_sections<'a>(headings: &[(&'a Range<usize>, &str)]) -> Vec<&'a Range<usize>> {
    let mut current = None::<Vec<usize>>;
    let mut examples = Vec::new();
    for (index, &(span, quote)) in headings.iter().enumerate() {
        let quote = quote.trim().trim_start_matches('#').trim();
        let numbered = numbered_section(quote);
        let title = numbered.as_ref().map_or(quote, |(_, title)| *title);
        if [
            "Example",
            "Examples",
            "Worked Example",
            "Worked Examples",
            "Application Examples",
            "Usage Examples",
            "Example Message Sets",
        ]
        .iter()
        .any(|label| title.eq_ignore_ascii_case(label))
        {
            examples.push(span);
            current = numbered.map(|(path, _)| path);
        } else if let Some((path, _)) = numbered {
            // Some document conversions print all levels with the same Markdown
            // marker. An explicit numbered child still belongs to the example.
            if current
                .as_ref()
                .is_some_and(|parent| path.len() > parent.len() && path.starts_with(parent))
            {
                examples.push(span);
            } else {
                current = None;
            }
        } else if quote.ends_with(':')
            && let Some(parent) = &current
            && let Some(previous) = index
                .checked_sub(1)
                .and_then(|i| numbered_section(headings[i].1))
            && let Some(next) = headings
                .get(index + 1)
                .and_then(|(_, heading)| numbered_section(heading))
            && previous.0.len() == parent.len() + 1
            && previous.0.starts_with(parent)
            && next.0.len() == previous.0.len()
            && next.0.starts_with(parent)
            && previous.0.last().and_then(|n| n.checked_add(1)).as_ref() == next.0.last()
        {
            // Conversion promoted a prose caption between two consecutive,
            // explicitly numbered children of the same example section.
            examples.push(span);
        } else if !examples
            .iter()
            .any(|parent| parent.start <= span.start && span.end <= parent.end)
        {
            current = None;
        }
    }
    examples
}

/// Split a single explicit declaration section. Later qualifiers make its
/// extent ambiguous and are left for separate review.
fn optional_section(text: &str) -> Option<(&'static str, &str, &str, &str)> {
    let lower = text.to_ascii_lowercase();
    let mut markers = lower.match_indices("(optional");
    let (at, _) = markers.next()?;
    if markers.next().is_some() {
        return None;
    }
    let end = at + lower[at..].find(')')? + 1;
    let kind = match &lower[at..end] {
        "(optional)" => "wire_list",
        "(optional key-value format parameters)"
        | "(optional key-value pairs)"
        | "(optional key value pairs)"
        | "(optional named parameters)" => "descriptions",
        _ => return None,
    };
    if ["(required", "(mandatory", "(conditional"]
        .iter()
        .any(|s| lower[end..].contains(s))
    {
        return None;
    }
    Some((kind, &text[..at], &text[at..end], &text[end..]))
}

fn payload_fields<'a>(
    records: &'a BTreeMap<String, Record>,
    subject: &str,
) -> impl Iterator<Item = &'a Record> {
    use crate::workflows::message_semantics::Fact;
    let fact = |id: &str| {
        records
            .get(id)
            .and_then(|record| record.finding.supported_fact())
    };
    let alternatives = match fact(&format!("{subject}:payload_alternatives")) {
        Some(Fact::PayloadAlternatives { variants, .. }) => variants.as_slice(),
        _ => &[],
    };
    let direct = format!("{subject}:payload_contract");
    let fields = std::iter::once(direct.as_str())
        .chain(
            alternatives
                .iter()
                .filter_map(|variant| variant.contract.as_deref()),
        )
        .filter_map(|id| match fact(id) {
            Some(Fact::PayloadContract {
                parameters,
                message,
                ..
            }) if message == subject => Some(parameters),
            _ => None,
        })
        .collect::<Vec<_>>()
        .into_iter()
        .flatten()
        .filter_map(|id| records.get(id))
        .collect::<Vec<_>>();
    if fact(&direct).is_none() && alternatives.is_empty() {
        return records.values().filter(|record| {
            matches!(record.finding.supported_fact(), Some(Fact::Parameter { message, .. }) if message == subject)
        }).collect::<Vec<_>>().into_iter();
    }
    fields.into_iter()
}

#[derive(Default)]
pub(super) struct NamedContext {
    pub(super) binding_rows: Vec<Vec<Range<usize>>>,
    pub(super) cells: Vec<Range<usize>>,
    pub(super) optional_headers: Vec<Range<usize>>,
    pub(super) required_header: bool,
}

/// A following description may introduce the field before referring to
/// "this parameter". Require the preceding key caption in the same column.
fn continues_named_description(row: &Row<'_>, key: &str, cell: &Cell<'_>) -> bool {
    let Some(opening) = cell.quote.split_whitespace().next() else {
        return false;
    };
    row.cells
        .iter()
        .filter(|title| title.column == cell.column)
        .any(|title| {
            title
                .quote
                .trim()
                .strip_suffix(&format!(" ({key})"))
                .filter(|caption| {
                    caption
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-'))
                        && !caption.split_whitespace().any(|word| {
                            matches!(
                                word.to_ascii_lowercase().as_str(),
                                "example"
                                    | "illustration"
                                    | "historical"
                                    | "former"
                                    | "previous"
                                    | "if"
                                    | "when"
                                    | "unless"
                            )
                        })
                })
                .and_then(|caption| caption.split_whitespace().last())
                .is_some_and(|noun| opening.eq_ignore_ascii_case(noun))
        })
}

fn named_presence_header<'a>(
    row: &Row<'a>,
    following_row: bool,
) -> Option<(bool, &'a Range<usize>)> {
    let mut headings = row.cells.iter().filter_map(|cell| {
        let raw = cell.quote.trim();
        let marker = if following_row && raw.ends_with(')') {
            raw.rsplit_once('(').map_or(raw, |(_, heading)| heading)
        } else {
            raw
        };
        let text = marker
            .trim_start_matches('(')
            .trim_end_matches(')')
            .to_ascii_lowercase()
            .replace("key value", "key-value");
        let (presence, label) = text.split_once(' ')?;
        [
            "key-value format parameters",
            "key-value parameters",
            "key-value pairs",
            "named parameters",
        ]
        .contains(&label)
        .then_some(())?;
        Some((
            match presence {
                "optional" => true,
                "required" | "mandatory" => false,
                _ => return None,
            },
            cell.span,
        ))
    });
    headings.next().filter(|_| headings.next().is_none())
}

fn single_literal(text: &str) -> Option<Literal> {
    let text = text.trim();
    let quoted = [('“', '”'), ('‘', '’'), ('"', '"'), ('\'', '\'')]
        .into_iter()
        .find_map(|(open, close)| text.strip_prefix(open)?.strip_suffix(close));
    let token = quoted.unwrap_or(text);
    if let Ok(value) = token.parse::<i64>()
        && value.to_string() == token
    {
        Some(Literal::Integer(value))
    } else {
        quoted
            .filter(|text| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_graphic()))
            .map(|text| Literal::Text(text.into()))
    }
}

/// An explicit open vendor namespace is different from a finite set of
/// known keys or a numeric indexed family. Preserve its exact owned witness.
fn admits_vendor_defined_keys(text: &str) -> bool {
    text.to_ascii_lowercase()
        .replace('-', " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .split(['.', ';', '\n'])
        .any(|clause| {
            let clause = clause.trim();
            // The permission is independently operative even when the
            // following syntax is in another cell, or its rendering is damaged.
            if let Some((_, declaration)) = clause
                .strip_prefix("in addition to ")
                .and_then(|intro| intro.split_once(','))
                && [
                    "vendor specific keys may be defined",
                    "vendor defined keys may be defined",
                ]
                .iter()
                .any(|cue| {
                    declaration.trim().strip_prefix(cue).is_some_and(|tail| {
                        tail.is_empty()
                            || tail
                                .trim_start_matches([',', ' '])
                                .starts_with("following this syntax:")
                    })
                })
            {
                return true;
            }
            [
                "vendor specific commands",
                "vendor specific keys",
                "vendor defined keys",
                "vendor specific parameters",
            ]
            .iter()
            .any(|noun| {
                clause.strip_prefix(noun).is_some_and(|rest| {
                    [
                        " may be used",
                        " may be supplied",
                        " may be included",
                        " are permitted",
                        " are allowed",
                    ]
                    .iter()
                    .any(|verb| rest.starts_with(verb))
                        && (rest.contains("prefixed with a vendor key")
                            || rest.contains("vendor prefix")
                            || rest.contains("vendor specific prefix"))
                })
            })
        })
}

fn cell_named_slots<'a>(text: &'a str, labels: &BTreeSet<&str>) -> impl Iterator<Item = &'a str> {
    let text = text.trim();
    message_formalization::explicit_keys_with_labels(text, labels)
        .into_iter()
        .chain(text.split_once('=').map(|(key, _)| key).filter(|key| {
            key.starts_with(|ch: char| ch.is_ascii_alphabetic())
                && key
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
        }))
}

#[cfg(test)]
#[path = "../../../../tests/workflows/message_catalogue_test.rs"]
mod tests;
