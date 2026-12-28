// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Fixed header geometry from original packet bit diagrams.

use super::*;
use crate::workflows::message_semantics::{Fact, Finding, PacketHeaderField};

pub(super) const TARGET: &str = "wire:packet:header";
pub(super) const RECORD: &str = "message_semantic:document_packet_header";

const SELECT: &str = r#"Identify the original operative bit diagram that defines the fixed packet header for the shared length-delimited payload. Return JSON with keys candidate (the numbered diagram) and payload_starts_at (the zero-based byte number of the first payload byte in that diagram, after the fixed header). Use the actual byte row labels, not the ordinal of a displayed row. Exclude worked examples and transport wrappers. If the diagram or boundary is uncertain, return null. Do not output field names or infer omitted bit positions."#;
const SELECT_RECOVERY: &str = r#"Use only an original diagram offered by candidate number. Find the first payload byte from its original byte labels. Return only {"candidate":1,"payload_starts_at":4} with the actual diagram number and byte label as integers, or null if either is unclear. The numbers shown here illustrate JSON structure and supply no source evidence."#;
const AUDIT: &str = r#"Audit that this original operative diagram describes the fixed header for the shared payload and that the proposed zero-based byte is the FIRST byte of that payload. Exclude examples and transport wrapping fields. Return exactly {"entailed":true} or {"entailed":false}."#;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    candidate: usize,
    payload_starts_at: u8,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Audit {
    entailed: bool,
}

struct Cell<'a> {
    column: usize,
    width: usize,
    text: &'a str,
    id: &'a str,
}

struct Octet<'a> {
    ordinal_evidence: &'a str,
    fields: Vec<PacketHeaderField>,
    labels: Vec<Cell<'a>>,
}

struct Diagram<'a> {
    table: &'a str,
    span: &'a Range<usize>,
    axis: BTreeSet<&'a str>,
    octets: Vec<Octet<'a>>,
}

#[derive(Default)]
struct TableGraph<'a> {
    nodes: BTreeMap<&'a str, &'a NodeData>,
    children: BTreeMap<&'a str, Vec<&'a str>>,
    cells: BTreeMap<&'a str, Option<&'a str>>,
}

impl<'a> TableGraph<'a> {
    fn new(graph: &'a SemanticGraph) -> Self {
        let mut tree = Self {
            nodes: graph
                .nodes
                .iter()
                .map(|n| (n.id.as_str(), &n.data))
                .collect(),
            ..Self::default()
        };
        for edge in &graph.edges {
            match edge.relation {
                EdgeKind::Contains => tree.children.entry(&edge.from).or_default().push(&edge.to),
                EdgeKind::Evidence {
                    role: EvidenceRole::TableCell,
                    ..
                } => {
                    tree.cells
                        .entry(&edge.from)
                        .and_modify(|value| *value = None)
                        .or_insert(Some(&edge.to));
                }
                _ => {}
            }
        }
        tree
    }

    fn children(&self, parent: &str) -> impl Iterator<Item = &'a str> + '_ {
        self.children.get(parent).into_iter().flatten().copied()
    }

    fn row_cells(&self, row: &str) -> Option<Vec<Cell<'a>>> {
        let mut cells = self
            .children(row)
            .map(|id| {
                let NodeData::Cell {
                    grid_column,
                    colspan,
                    rowspan: 1,
                    ..
                } = self.nodes.get(id)?
                else {
                    return None;
                };
                let evidence = self.cells.get(id).copied().flatten()?;
                let NodeData::Evidence { quote, .. } = self.nodes.get(evidence)? else {
                    return None;
                };
                Some(Cell {
                    column: *grid_column,
                    width: *colspan,
                    text: quote,
                    id: evidence,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        cells.sort_unstable_by_key(|cell| cell.column);
        Some(cells)
    }

    fn diagram(&self, table: &'a str, span: &'a Range<usize>) -> Option<Diagram<'a>> {
        let row_entries: Vec<_> = self
            .children(table)
            .flat_map(|group| self.children(group))
            .filter_map(|row| match self.nodes.get(row) {
                Some(NodeData::PhysicalRow { grid_row }) => Some((*grid_row, row)),
                _ => None,
            })
            .collect();
        let rows: BTreeMap<_, _> = row_entries.iter().copied().collect();
        if rows.len() != row_entries.len() {
            return None;
        }

        let mut headers = rows.iter().filter_map(|(i, row)| {
            let cells = self.row_cells(row)?;
            let [index, bits @ ..] = cells.as_slice() else {
                return None;
            };
            if index.column != 0 || index.width != 1 || bits.len() != 8 {
                return None;
            }
            let bit_numbers = bits
                .iter()
                .enumerate()
                .map(|(i, cell)| {
                    (cell.column == i + 1 && cell.width == 1)
                        .then(|| cell.text.trim().parse::<u8>().ok())
                        .flatten()
                })
                .collect::<Option<Vec<_>>>()?;
            if !bit_numbers.iter().copied().eq(0..8)
                && !bit_numbers.iter().copied().eq((0..8).rev())
            {
                return None;
            }
            Some((*i, bit_numbers, bits.iter().map(|cell| cell.id).collect()))
        });
        let (header, bits, axis) = headers.next()?;
        if headers.next().is_some() {
            return None;
        }
        let mut octets = Vec::new();
        for (byte_offset, (position, row)) in (0u8..=64).zip(rows.range((header + 1)..)) {
            if *position != header + usize::from(byte_offset) + 1 {
                break;
            }
            let Some(cells) = self.row_cells(row) else {
                break;
            };
            let Some(octet) = decode_octet(byte_offset, &bits, cells) else {
                break;
            };
            octets.push(octet);
        }
        (octets.len() >= 2).then_some(Diagram {
            table,
            span,
            axis,
            octets,
        })
    }
}

fn decode_octet<'a>(byte_offset: u8, bits: &[u8], mut labels: Vec<Cell<'a>>) -> Option<Octet<'a>> {
    let [index, fields @ ..] = labels.as_slice() else {
        return None;
    };
    if index.column != 0 || index.width != 1 || index.text.trim().parse::<u8>().ok()? != byte_offset
    {
        return None;
    }
    let ordinal_evidence = index.id;
    let mut next = 1usize;
    let mut output = Vec::new();
    for field in fields {
        let end = next.checked_add(field.width)?;
        if field.column != next || end > 9 || field.width == 0 || field.text.trim().is_empty() {
            return None;
        }
        let low_bit = *bits[next - 1..end - 1].iter().min()?;
        output.push(PacketHeaderField {
            byte_offset,
            low_bit,
            width: u8::try_from(field.width).ok()?,
            label: field.text.into(),
            evidence: field.id.into(),
        });
        next = end;
    }
    if next != 9 {
        return None;
    }
    labels.remove(0);
    Some(Octet {
        ordinal_evidence,
        fields: output,
        labels,
    })
}

pub(super) struct Offer<'a> {
    source: &'a str,
    graph: TableGraph<'a>,
    shared: &'a Record,
    diagrams: Vec<Diagram<'a>>,
}

impl<'a> Offer<'a> {
    pub(super) fn new(ir: &'a SemanticIr, source: &'a str) -> Option<Self> {
        let shared = ir.message_semantics.get(message_packet_payload::RECORD)?;
        if !matches!(
            shared.finding.supported_fact(),
            Some(Fact::LengthDelimitedPayload { .. })
        ) {
            return None;
        }
        let graph = TableGraph::new(&ir.graph);
        let scope: BTreeSet<_> = shared
            .evidence
            .iter()
            .filter_map(|id| {
                let NodeData::Evidence { span, .. } = graph.nodes.get(id.as_str())? else {
                    return None;
                };
                graph
                    .nodes
                    .iter()
                    .filter_map(|(id, data)| match data {
                        NodeData::Section { span: section, .. }
                            if section.start <= span.start && section.end >= span.end =>
                        {
                            Some((section.len(), *id))
                        }
                        _ => None,
                    })
                    .min()
                    .map(|(_, id)| id)
            })
            .collect();
        let mut diagrams: Vec<_> = scope
            .into_iter()
            .flat_map(|section| graph.children(section))
            .filter_map(|id| {
                let NodeData::Table {
                    grid_width: 9,
                    span,
                } = graph.nodes.get(id)?
                else {
                    return None;
                };
                (span.len() <= 5_000)
                    .then(|| graph.diagram(id, span))
                    .flatten()
            })
            .collect();
        diagrams.sort_unstable_by_key(|diagram| diagram.span.start);
        (!diagrams.is_empty() && diagrams.len() <= 4).then_some(Self {
            source,
            graph,
            shared,
            diagrams,
        })
    }

    fn context(&self) -> String {
        serde_json::json!({
            "diagrams": self.diagrams.iter().enumerate().map(|(i, diagram)| {
                let caption_start = self.source[..diagram.span.start].trim_end().rfind('\n')
                    .map_or(0, |i| i + 1);
                let caption = self.source[caption_start..diagram.span.start].trim();
                serde_json::json!({"n": i + 1, "table": &self.source[diagram.span.clone()],
                    "preceding_line": (caption.len() <= 300).then_some(caption)})
            }).collect::<Vec<_>>(),
            "shared_payload": self.shared.finding.supported_fact(),
            "original_payload_evidence": self.shared.evidence.iter().filter_map(|id| {
                match self.graph.nodes.get(id.as_str()) {
                    Some(NodeData::Evidence { quote, .. }) => Some(quote),
                    _ => None,
                }
            }).collect::<Vec<_>>(),
        })
        .to_string()
    }

    pub(super) fn fingerprint(&self) -> String {
        extraction_fingerprint(&self.context(), &[SELECT, AUDIT])
    }

    pub(super) fn attempt_fingerprint(&self) -> String {
        extraction_fingerprint(&self.fingerprint(), &[SELECT_RECOVERY])
    }

    fn proposal(&self, selection: Selection) -> Option<Record> {
        let diagram = self.diagrams.get(selection.candidate.checked_sub(1)?)?;
        let count = usize::from(selection.payload_starts_at);
        if count == 0 || count >= diagram.octets.len() {
            return None;
        }
        let mut evidence = self.shared.evidence.clone();
        evidence.extend(diagram.axis.iter().map(|&id| id.into()));
        let mut fields = Vec::new();
        for header in &diagram.octets[..count] {
            evidence.insert(header.ordinal_evidence.into());
            evidence.extend(header.fields.iter().map(|field| field.evidence.clone()));
            fields.extend(header.fields.iter().cloned());
        }
        let first = &diagram.octets[count];
        evidence.insert(first.ordinal_evidence.into());
        evidence.extend(first.labels.iter().map(|cell| cell.id.into()));
        Some(Record {
            evidence,
            requires: BTreeSet::from([message_packet_payload::RECORD.into()]),
            finding: Finding::ModelSupported {
                fact: Fact::PacketHeader {
                    payload_encoding: message_packet_payload::RECORD.into(),
                    table: diagram.table.into(),
                    byte_count: selection.payload_starts_at,
                    fields,
                },
            },
        })
    }

    pub(super) fn supports_record(&self, record: &Record) -> bool {
        let Some(
            fact @ Fact::PacketHeader {
                table, byte_count, ..
            },
        ) = record.finding.supported_fact()
        else {
            return false;
        };
        let Some(index) = self
            .diagrams
            .iter()
            .position(|diagram| diagram.table == table)
        else {
            return false;
        };
        if !self.matches_original_grid(&self.diagrams[index], *byte_count) {
            return false;
        }
        self.proposal(Selection {
            candidate: index + 1,
            payload_starts_at: *byte_count,
        })
        .is_some_and(|expected| {
            expected.requires == record.requires
                && expected.evidence == record.evidence
                && expected.finding.supported_fact() == Some(fact)
        })
    }

    fn matches_original_grid(&self, diagram: &Diagram<'_>, byte_count: u8) -> bool {
        let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(self.source);
        let tables = super::super::logical_rows::reconstruct(&analysis);
        let Some(original) = tables
            .iter()
            .find(|table| &table.source_span == diagram.span)
        else {
            return false;
        };
        let mut builder = Builder::default();
        if builder.table(diagram.table, original, self.source).is_err() {
            return false;
        }
        let graph = builder.finish();
        let graph_view = TableGraph::new(&graph);
        let Some(reconstructed) = graph_view.diagram(diagram.table, diagram.span) else {
            return false;
        };
        let count = usize::from(byte_count);
        reconstructed.axis == diagram.axis
            && reconstructed
                .octets
                .get(..=count)
                .zip(diagram.octets.get(..=count))
                .is_some_and(|(source, projected)| {
                    source.iter().zip(projected).all(|(left, right)| {
                        left.ordinal_evidence == right.ordinal_evidence
                            && left.fields == right.fields
                    })
                })
    }

    pub(super) fn bind(&self, review: &FormalizationReview) -> Result<Vec<Node>, String> {
        if review.fingerprint != self.fingerprint() || review.records.len() != 1 {
            return Err("Invalid checkpointed packet header context".into());
        }
        let record = review
            .records
            .get(RECORD)
            .filter(|record| !record.finding.is_reviewed() && self.supports_record(record))
            .ok_or("Invalid checkpointed packet header layout")?;
        Ok(record
            .evidence
            .iter()
            .filter_map(|id| match self.graph.nodes.get(id.as_str()) {
                Some(NodeData::Evidence { span, quote }) => Some(Node {
                    id: id.clone(),
                    data: NodeData::Evidence {
                        span: span.clone(),
                        quote: quote.clone(),
                    },
                }),
                _ => None,
            })
            .collect())
    }

    pub(super) fn interpret(
        &self,
        llm: &LlmCall<'_>,
        issues: &mut Vec<String>,
    ) -> Result<FormalizationReview, LlmCallResult> {
        self.interpret_with(issues, |prompt, context| {
            match llm.run_semantic_text_step(
                prompt,
                context,
                llm.max_tokens().min(384),
                prompt == AUDIT,
            ) {
                Err(LlmCallResult::BlankTextCompletion) => Ok(String::new()),
                reply => reply,
            }
        })
    }

    fn interpret_with<E>(
        &self,
        issues: &mut Vec<String>,
        mut ask: impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<FormalizationReview, E> {
        let mut review = FormalizationReview {
            position_reviews: Vec::new(),
            fingerprint: self.fingerprint(),
            records: BTreeMap::new(),
        };
        let context = self.context();
        let parse = |response: &str| -> Result<_, &'static str> {
            let selection = parse_stage_response::<Selection>(response)?;
            let record = self
                .proposal(selection)
                .ok_or("invalid_diagram_or_boundary")?;
            Ok((selection, record))
        };
        let (selection, record) = match parse(&ask(SELECT, &context)?) {
            Ok(result) => result,
            Err(reason) => {
                issues.push(format!("packet_header/1/{reason}"));
                if reason == "incomplete_response" {
                    return Ok(review);
                }
                match parse(&ask(SELECT_RECOVERY, &context)?) {
                    Ok(result) => result,
                    Err(reason) => {
                        issues.push(format!("packet_header/2/{reason}"));
                        return Ok(review);
                    }
                }
            }
        };
        let request = format!(
            "{context}\nProposed diagram and boundary: {}",
            serde_json::json!(selection)
        );
        match parse_stage_response::<Audit>(&ask(AUDIT, &request)?) {
            Ok(Audit { entailed: true }) => {
                review.records.insert(RECORD.into(), record);
            }
            Ok(Audit { entailed: false }) => {
                issues.push("packet_header_review/1/semantic_review_rejection".into());
            }
            Err(reason) => issues.push(format!("packet_header_review/1/{reason}")),
        }
        Ok(review)
    }
}

#[cfg(test)]
#[path = "../../../../tests/workflows/message_packet_header_test.rs"]
mod tests;
