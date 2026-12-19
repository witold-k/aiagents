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

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct PayloadGaps<'a> {
    pub(super) named: BTreeSet<&'a str>,
    pub(super) indexed: BTreeSet<String>,
    pub(super) fixed: BTreeSet<&'a str>,
    pub(super) positional_defaults: BTreeSet<usize>,
    pub(super) named_defaults: BTreeSet<&'a str>,
    pub(super) optional_positions: BTreeSet<String>,
    pub(super) numeric_positions: BTreeSet<usize>,
    pub(super) named_enumerations: BTreeSet<&'a str>,
    pub(super) named_presence: BTreeSet<&'a str>,
}

impl PayloadGaps<'_> {
    pub(super) fn is_empty(&self) -> bool {
        self.named.is_empty()
            && self.indexed.is_empty()
            && self.fixed.is_empty()
            && self.positional_defaults.is_empty()
            && self.named_defaults.is_empty()
            && self.optional_positions.is_empty()
            && self.numeric_positions.is_empty()
            && self.named_enumerations.is_empty()
            && self.named_presence.is_empty()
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
        Self {
            rows,
            nodes,
            logical,
            declaration_cells,
            repeated_leading,
            conflicting_declarations,
            revision_sections,
            example_sections,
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
        for row in self.payload_rows(message) {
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
                    let proof = witnesses.entry(key).or_default();
                    proof.push(cell.span);
                    if !raw.contains(key) {
                        proof.extend(annotations.get(key).into_iter().flatten().copied());
                    }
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
                .find_map(|(_, row)| named_presence_header(row))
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
                if !row_keys(next).is_empty() || named_presence_header(next).is_some() {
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
        use crate::workflows::message_semantics::{Fact, Finding};
        let subject = message_formalization::subject(entity);
        if message_wire_rust::fact(ir, &format!("{subject}:operative")).is_none()
            || !(matches!(
                message_wire_rust::fact(ir, &format!("{subject}:payload_contract")),
                Some(Fact::PayloadContract { .. })
            ) || ir.payload_alternatives(&subject).is_some())
        {
            return None;
        }
        let mut gaps = self.payload_gaps(ir, entity, message);
        gaps.named_presence.clear();
        if gaps.is_empty() {
            return None;
        }
        let named = self.named_witnesses(message);
        let fixed = self.fixed_values(message);
        let positional_defaults = self.positional_defaults(message);
        let named_defaults = self.named_defaults(message);
        let optional_positions = self.optional_positions(message);
        let open_indexes = self.open_index_witnesses(message);
        let numeric = self.numeric_positions(message);
        let domains = self.named_enumerations(message);
        let evidence: BTreeSet<_> = gaps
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
                || fixed
                    .values()
                    .chain(named_defaults.values())
                    .chain(positional_defaults.values())
                    .any(|values| {
                        values.first().is_some_and(|first| {
                            values.iter().any(|witness| witness.value != first.value)
                        })
                    }));
        let mut issue = format!(
            "Source payload obligations lack contract coverage (named: {:?}, indexed: {:?}, fixed value: {:?}, positional default: {:?}, named default: {:?}, optional position: {:?})",
            gaps.named,
            gaps.indexed,
            gaps.fixed,
            gaps.positional_defaults,
            gaps.named_defaults,
            gaps.optional_positions
        );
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
                    let (described, unit, epoch_based) =
                        message_payload_quality::time_quantity(clause)?;
                    (described == count).then_some((unit, epoch_based, cell.span))
                })
            });
            let (unit, epoch_based, quantity_span) =
                quantity.next().filter(|_| quantity.next().is_none())?;
            Some(message_payload_quality::TimeWitness {
                count,
                unit,
                epoch_based,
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
        PayloadGaps {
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
            named_defaults: self.named_defaults(message).into_iter().filter_map(|(name, required)| {
                let covered = bindings.iter().any(|(binding, _, presence, default)| {
                    matches!(binding, Binding::Key { name: key, .. } if key == name)
                        && matches!(presence, Presence::Optional {})
                        && required.iter().all(|witness| default.as_ref() == Some(&witness.value))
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
        self.named_presence(message)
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
        let annotated = self.named_presence(message);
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
                    });
                }
            }
        }
        domains
    }

    fn numeric_positions(&self, message: &MessageProjection) -> Option<NumericPositions<'a>> {
        let mut observed = self.payload_rows(message).filter_map(|row| {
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
            let size = count.quote.trim().parse::<usize>().ok()?;
            let cell = row
                .cells
                .iter()
                .find(|cell| cell.column == field_column.column)?;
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

fn illustrative_sections<'a>(headings: &[(&'a Range<usize>, &str)]) -> Vec<&'a Range<usize>> {
    let mut current = None::<Vec<usize>>;
    let mut examples = Vec::new();
    for &(span, quote) in headings {
        let quote = quote.trim().trim_start_matches('#').trim();
        let numbered = quote
            .split_once(char::is_whitespace)
            .and_then(|(label, title)| {
                let path = label
                    .trim_end_matches('.')
                    .split('.')
                    .map(str::parse::<usize>)
                    .collect::<Result<Vec<_>, _>>()
                    .ok()?;
                Some((path, title.trim_start()))
            });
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
        } else if !examples
            .iter()
            .any(|parent| parent.start <= span.start && span.end <= parent.end)
        {
            current = None;
        }
    }
    examples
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
    pub(super) cells: Vec<Range<usize>>,
    pub(super) optional_headers: Vec<Range<usize>>,
    pub(super) required_header: bool,
}

fn named_presence_header<'a>(row: &Row<'a>) -> Option<(bool, &'a Range<usize>)> {
    let mut headings = row.cells.iter().filter_map(|cell| {
        let text = cell
            .quote
            .trim()
            .trim_start_matches('(')
            .trim_end_matches(')')
            .to_ascii_lowercase()
            .replace("key value", "key-value");
        let (presence, label) = text.split_once(' ')?;
        [
            "key-value format parameters",
            "key-value parameters",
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
