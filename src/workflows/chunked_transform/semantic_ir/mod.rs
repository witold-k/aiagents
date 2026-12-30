// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Versioned, original-source projection of completed and unresolved semantic work.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    io::{BufWriter, Write},
    ops::Range,
    path::Path,
    time::Instant,
};

use serde::{Deserialize, Serialize};

use crate::workflows::message_semantics::{
    Literal, MessageReview, Record, prepare_records, unique_records, validate_records,
};

#[path = "message_projection.rs"]
mod message_projection;
use message_projection::MessageProjection;
#[path = "message_batch.rs"]
mod message_batch;
mod message_examples;
mod message_json;
pub(super) mod message_payload_cardinality;
mod message_payload_composition;
mod message_payload_quality;
mod message_rust_crate;
mod message_rust_module;
mod source_plan_comparison;
pub use message_batch::generate_message_batch;
pub(super) use message_json::generate_collection;
pub use message_json::{
    generate_from_json, publish_message_ir_json, publish_message_ir_json_with_policy,
};
use message_rust_module::{RuntimePart, RustModule};
#[path = "message_catalogue.rs"]
mod message_catalogue;
#[path = "message_completion.rs"]
mod message_completion;
pub(super) use message_completion::{CompletionAttempt, DocumentMessageOptions, PendingCompletion};

pub(super) fn write_message_completion(
    audit_path: &str,
    report: &serde_json::Value,
) -> Result<(), String> {
    let path = format!("{audit_path}.message-completion.json");
    message_batch::write_if_changed(Path::new(&path), &format!("{report:#}\n"), true)
}

#[path = "message_identifier.rs"]
pub(super) mod message_identifier;
use crate::runtimetools::llmcall::{LlmCall, LlmCallResult};
pub(super) mod atomic_omission;
mod field_property_report;
mod message_comment_grammar;
#[path = "message_formalization.rs"]
pub(super) mod message_formalization;
#[path = "message_framing.rs"]
mod message_framing;
#[path = "message_packet_header.rs"]
mod message_packet_header;
#[path = "message_packet_integrity.rs"]
mod message_packet_integrity;
#[path = "message_packet_payload.rs"]
mod message_packet_payload;
#[path = "message_packet_roles.rs"]
mod message_packet_roles;
#[path = "message_packet_rules.rs"]
mod message_packet_rules;
#[path = "message_packet_rust.rs"]
mod message_packet_rust;
mod message_packet_verification;
#[path = "message_wire.rs"]
mod message_wire;
#[path = "message_wire_rust.rs"]
mod message_wire_rust;
use message_formalization::{Offer as FormalizationOffer, Review as FormalizationReview};
use message_identifier::IdentifierReview;

use super::{
    ContentRole, ExtractionCheckpoint, FactOrigin, FactReview, SharedApplicability,
    assertion_staging::{StagingRejectionReason, source_window_index},
    document_applicability::{RecoveryTrace, RetrievalOutcome, ReviewOutcome},
    document_relationships::RelationshipResult,
    entity_registry::{
        DeclarationId, DeclarationOrigin, EntityRegistry, ReferenceHypothesis, RegistrySource,
    },
    extraction_fingerprint,
    logical_rows::{LogicalTable, RowStatus},
    scope_resolution::{AssertionTarget, TargetGroups, UnresolvedAssociation},
    semantic_evidence::{
        EvidenceRole, EvidenceSpan, QualificationCompleteness, QualificationKind,
        QualificationStatus, SemanticQualification, SemanticVerdict,
    },
    source_tree::{BlockKind, SourceTree},
};
use crate::utils::stringutils::overlapping_match_offsets;

const SCHEMA_VERSION: u32 = 1;
const MESSAGE_SCHEMA_VERSION: u32 = 2;
const PROJECTED_MESSAGE_SCHEMA_VERSION: u32 = 3;
const FORMALIZED_MESSAGE_SCHEMA_VERSION: u32 = 4;
const WIRE_MESSAGE_SCHEMA_VERSION: u32 = 5;
const PACKET_HEADER_SCHEMA_VERSION: u32 = 6;
const PACKET_ROLES_SCHEMA_VERSION: u32 = 7;
const PACKET_INTEGRITY_SCHEMA_VERSION: u32 = 8;
const PACKET_SCOPED_RULES_SCHEMA_VERSION: u32 = 9;
const TEXT_CODEC_SCHEMA_VERSION: u32 = 10;
const PACKET_TRANSACTION_SCHEMA_VERSION: u32 = 11;
const PACKET_STREAM_CODEC_SCHEMA_VERSION: u32 = 12;
const TYPED_RELATIONSHIP_SCHEMA_VERSION: u32 = 13;
const COMPLEX_PAYLOAD_SCHEMA_VERSION: u32 = 14;
const FIELD_QUALIFICATIONS_SCHEMA_VERSION: u32 = 15;
const SUPPLEMENTAL_PROPERTY_SCHEMA_VERSION: u32 = 16;
const NAMED_VALUE_MEANINGS_SCHEMA_VERSION: u32 = 17;
const CONDITIONAL_RESPONSE_SCHEMA_VERSION: u32 = 18;
const DOCUMENTED_FRAME_SELECTOR_SCHEMA_VERSION: u32 = 19;
const PARTIAL_FIELD_CONTEXT_SCHEMA_VERSION: u32 = 20;
const POSITION_REVIEW_SCHEMA_VERSION: u32 = 21;
const COMMENT_MINIMUM_SCHEMA_VERSION: u32 = 22;
const DOCUMENTED_INTEGER_INTERVAL_SCHEMA_VERSION: u32 = 23;
const DOCUMENTED_FIELD_PROPERTY_SCHEMA_VERSION: u32 = 24;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SemanticIr {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    position_reviews: Option<message_formalization::position::ReviewSet>,
    schema_version: u32,
    document: Document,
    graph: SemanticGraph,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "unique_records"
    )]
    message_semantics: BTreeMap<String, Record>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_message_index"
    )]
    message_index: Option<BTreeMap<String, MessageProjection>>,
}

fn deserialize_message_index<'de, D>(
    deserializer: D,
) -> Result<Option<BTreeMap<String, MessageProjection>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    unique_records(deserializer).map(Some)
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    name: String,
    source_fingerprint: String,
    source_bytes: usize,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SemanticGraph {
    nodes: Vec<Node>,
    edges: Vec<Edge>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Node {
    id: String,
    #[serde(flatten)]
    data: NodeData,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum NodeData {
    DocumentScope,
    Section {
        heading_line: usize,
        level: usize,
        span: Range<usize>,
    },
    Block {
        block_kind: StructuralBlock,
        span: Range<usize>,
    },
    Table {
        grid_width: usize,
        span: Range<usize>,
    },
    LogicalRow {
        status: RowStatus,
    },
    PhysicalRow {
        grid_row: usize,
    },
    Cell {
        physical_column: usize,
        grid_column: usize,
        rowspan: usize,
        colspan: usize,
        header: bool,
    },
    Evidence {
        span: Range<usize>,
        quote: String,
    },
    Entity,
    Declaration {
        alternatives: Vec<DeclarationAlternative>,
        identity_conflict: bool,
        category_disagreement: bool,
    },
    RejectedAssertion {
        reason: StagingRejectionReason,
    },
    StagedAssertion {
        statement: String,
        proposed_scope: super::assertion_staging::AssertionScope,
        status: CandidateStatus,
        #[serde(skip_serializing_if = "Option::is_none")]
        applicability_issue: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        retrieval: Option<RetrievalOutcome>,
        #[serde(skip_serializing_if = "Option::is_none")]
        applicability_review: Option<ReviewOutcome>,
    },
    Assertion {
        statement: String,
        origin: FactOrigin,
        status: Verification,
        #[serde(skip_serializing_if = "Option::is_none")]
        assessed_verdict: Option<SemanticVerdict>,
        qualification_completeness: QualificationCompleteness,
        #[serde(skip_serializing_if = "Option::is_none")]
        content_role: Option<ContentRole>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reviewed_scope: Option<SharedApplicability>,
        applicability: ApplicabilityKind,
    },
    Relationship {
        status: RelationshipStatus,
        #[serde(
            default,
            skip_serializing_if = "QualificationCompleteness::is_unassessed"
        )]
        qualification_completeness: QualificationCompleteness,
        hypotheses: BTreeSet<String>,
        predicate: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reference: Option<ReferenceNames>,
    },
    Equivalence {
        status: EquivalenceStatus,
    },
    Qualification {
        qualification_kind: QualificationKind,
        interpretation: Option<String>,
        status: QualificationStatus,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReferenceNames {
    mention: String,
    proposed_target: Option<String>,
    identity_hypothesis: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeclarationAlternative {
    category: String,
    origin: DeclarationOrigin,
    name: String,
    name_evidence: String,
    declaration_evidence: String,
    aliases: Vec<Alias>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Alias {
    name: String,
    evidence: String,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StructuralBlock {
    Prose,
    FencedCode,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum CandidateStatus {
    Extracted,
    StructurallyValidated,
    ApplicabilityResolved,
    Unresolved,
    Conflicting,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Verification {
    Resolved,
    Supported,
    PartiallySupported,
    Unsupported,
    Contradicted,
    Unresolved,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ApplicabilityKind {
    Entities,
    Document,
    Component,
    Section,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RelationshipStatus {
    Candidate,
    Ineligible,
    Unsupported,
    Conflicting,
    PartiallySupported,
    Contradicted,
    Ambiguous,
    InsufficientEvidence,
    InvalidEvidence,
    Supported,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum EquivalenceStatus {
    Candidate,
    Withheld,
    Conflicting,
    Supported,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Edge {
    from: String,
    to: String,
    #[serde(flatten)]
    relation: EdgeKind,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum EdgeKind {
    Contains,
    EntityDeclaration,
    Evidence {
        role: EvidenceRole,
        declaration: Option<DeclarationId>,
    },
    Qualification,
    Interpretation,
    Applicability {
        verified: bool,
    },
    CandidateDeclaration,
    ReviewedApplicabilityDeclaration,
    SourceCandidate,
    TargetCandidate,
    RelationshipSource,
    RelationshipTarget,
    SourceDeclaration,
    TargetDeclaration,
    EquivalenceSource,
    EquivalenceTarget,
    StagedOccurrence,
}

const DOCUMENT: &str = "document";

fn declaration_id(id: DeclarationId) -> String {
    format!("declaration:{}", id.0)
}

fn assertion_id(group: usize, fact: usize) -> String {
    format!("assertion:{group}:{fact}")
}

#[derive(Default)]
struct Builder {
    nodes: BTreeMap<String, NodeData>,
    edges: BTreeSet<Edge>,
}

/// Recover an explicit numbered parent chain when markup flattened its levels.
fn section_heading_path(
    graph: &SemanticGraph,
    source: &str,
    anchor: &Range<usize>,
) -> Vec<Range<usize>> {
    let mut headings = graph
        .nodes
        .iter()
        .filter_map(|node| {
            let NodeData::Section { span, .. } = &node.data else {
                return None;
            };
            if span.start > anchor.start {
                return None;
            }
            let heading = source.get(span.clone())?.lines().next()?;
            Some((span, heading, span.start..span.start + heading.len()))
        })
        .collect::<Vec<_>>();
    headings.sort_unstable_by_key(|(span, _, _)| span.start);
    let Some((leaf, title, _)) = headings
        .iter()
        .rev()
        .find(|(span, _, _)| anchor.end <= span.end)
    else {
        return Vec::new();
    };
    let mut parent = section_number(title)
        .and_then(|number| number.rsplit_once('.'))
        .map(|(prefix, _)| prefix);
    let mut numbered = BTreeSet::new();
    for (span, heading, _) in headings
        .iter()
        .rev()
        .filter(|(span, _, _)| span.start < leaf.start)
    {
        let Some(expected) = parent else {
            break;
        };
        let Some(number) = section_number(heading) else {
            continue;
        };
        if number == expected {
            numbered.insert(span.start);
            parent = expected.rsplit_once('.').map(|(prefix, _)| prefix);
        } else if number.bytes().filter(|&b| b == b'.').count()
            <= expected.bytes().filter(|&b| b == b'.').count()
        {
            // A preceding peer at the expected parent level ends this chain.
            break;
        }
    }
    let earliest = numbered.first().copied().unwrap_or_default();
    headings
        .into_iter()
        .filter(|(span, _, _)| {
            numbered.contains(&span.start) || (span.start >= earliest && anchor.end <= span.end)
        })
        .map(|(_, _, heading)| heading)
        .collect()
}

fn section_number(heading: &str) -> Option<&str> {
    let title = heading.trim_start().trim_start_matches('#').trim_start();
    let number = title.split_ascii_whitespace().next()?.trim_end_matches('.');
    number
        .split('.')
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
        .then_some(number)
}

impl Builder {
    fn node(&mut self, id: &str, data: NodeData) -> Result<(), String> {
        if self.nodes.insert(id.into(), data).is_some() {
            return Err(format!("Duplicate semantic node {id}"));
        }
        Ok(())
    }

    fn edge(&mut self, from: &str, to: &str, relation: EdgeKind) {
        self.edges.insert(Edge {
            from: from.into(),
            to: to.into(),
            relation,
        });
    }

    fn fragment(&mut self, span: Range<usize>, source: &str) -> Result<String, String> {
        let quote = source
            .get(span.clone())
            .ok_or_else(|| format!("Invalid original range {span:?}"))?;
        let id = format!("evidence:{}:{}", span.start, span.end);
        self.nodes
            .entry(id.clone())
            .or_insert_with(|| NodeData::Evidence {
                span,
                quote: quote.into(),
            });
        Ok(id)
    }

    fn cite(
        &mut self,
        from: &str,
        span: Range<usize>,
        source: &str,
        role: EvidenceRole,
    ) -> Result<(), String> {
        let to = self.fragment(span, source)?;
        self.edge(
            from,
            &to,
            EdgeKind::Evidence {
                role,
                declaration: None,
            },
        );
        Ok(())
    }

    fn proof(&mut self, from: &str, evidence: &EvidenceSpan, source: &str) -> Result<(), String> {
        let EvidenceSpan {
            span,
            quote,
            role,
            declaration,
        } = evidence;
        if source.get(span.clone()) != Some(quote.as_str()) || quote.trim().is_empty() {
            return Err(format!("Invalid exact proof for {from} at {span:?}"));
        }
        let to = self.fragment(span.clone(), source)?;
        self.edge(
            from,
            &to,
            EdgeKind::Evidence {
                role: *role,
                declaration: *declaration,
            },
        );
        Ok(())
    }

    fn qualifications(
        &mut self,
        owner: &str,
        qualifications: &[SemanticQualification],
        source: &str,
    ) -> Result<(), String> {
        for (index, qualification) in qualifications.iter().enumerate() {
            let id = format!("qualification:{owner}:{index}");
            self.node(
                &id,
                NodeData::Qualification {
                    qualification_kind: qualification.kind,
                    interpretation: qualification.interpretation.clone(),
                    status: qualification.status,
                },
            )?;
            self.edge(owner, &id, EdgeKind::Qualification);
            self.proof(&id, &qualification.evidence, source)?;
        }
        Ok(())
    }

    fn finish(self) -> SemanticGraph {
        SemanticGraph {
            nodes: self
                .nodes
                .into_iter()
                .map(|(id, data)| Node { id, data })
                .collect(),
            edges: self.edges.into_iter().collect(),
        }
    }

    fn structure(
        &mut self,
        tree: &SourceTree,
        tables: &[LogicalTable<'_>],
        source: &str,
    ) -> Result<(), String> {
        self.node(DOCUMENT, NodeData::DocumentScope)?;
        let line_starts: Vec<_> = std::iter::once(0)
            .chain(source.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        let start = |line: usize| line_starts.get(line).copied().unwrap_or(source.len());
        let section_id =
            |index: usize| format!("section:{}", start(tree.sections[index].heading_line));
        for (index, section) in tree.sections.iter().enumerate() {
            let id = section_id(index);
            let heading = section.heading_line;
            self.node(
                &id,
                NodeData::Section {
                    heading_line: heading + 1,
                    level: section.level,
                    span: start(heading)..start(section.end_line),
                },
            )?;
            self.cite(
                &id,
                start(heading)..start(heading + 1),
                source,
                EvidenceRole::SectionContext,
            )?;
            let parent = section.parent.map(section_id);
            self.edge(
                parent.as_deref().unwrap_or(DOCUMENT),
                &id,
                EdgeKind::Contains,
            );
        }

        for block in &tree.blocks {
            let parent = block.section.map(section_id);
            let parent = parent.as_deref().unwrap_or(DOCUMENT);
            let span = start(block.start_line)..start(block.end_line);
            let block_kind = match block.kind {
                BlockKind::Prose => StructuralBlock::Prose,
                BlockKind::FencedCode => StructuralBlock::FencedCode,
                BlockKind::Table(index) => {
                    let table = tables.get(index).ok_or("Missing original logical table")?;
                    let id = format!("table:{}", table.source_span.start);
                    self.table(&id, table, source)?;
                    self.edge(parent, &id, EdgeKind::Contains);
                    continue;
                }
            };
            let id = format!("block:{}", span.start);
            self.node(&id, NodeData::Block { block_kind, span })?;
            self.edge(parent, &id, EdgeKind::Contains);
        }
        Ok(())
    }

    fn table(&mut self, id: &str, table: &LogicalTable<'_>, source: &str) -> Result<(), String> {
        self.node(
            id,
            NodeData::Table {
                grid_width: table.grid_width,
                span: table.source_span.clone(),
            },
        )?;
        for (index, logical) in table.rows.iter().enumerate() {
            let logical_id = format!("logical_row:{id}:{index}");
            self.node(
                &logical_id,
                NodeData::LogicalRow {
                    status: logical.status,
                },
            )?;
            self.edge(id, &logical_id, EdgeKind::Contains);
            for row in &logical.source_rows {
                let row_id = format!("row:{id}:{}", row.grid_row);
                self.node(
                    &row_id,
                    NodeData::PhysicalRow {
                        grid_row: row.grid_row,
                    },
                )?;
                self.edge(&logical_id, &row_id, EdgeKind::Contains);
                self.cite(
                    &row_id,
                    row.source.span.clone(),
                    source,
                    EvidenceRole::TableRow,
                )?;
                for cell in &row.cells {
                    let cell_id = format!("cell:{id}:{}:{}", row.grid_row, cell.physical_column);
                    self.node(
                        &cell_id,
                        NodeData::Cell {
                            physical_column: cell.physical_column,
                            grid_column: cell.grid_column,
                            rowspan: cell.rowspan,
                            colspan: cell.colspan,
                            header: cell.header,
                        },
                    )?;
                    self.edge(&row_id, &cell_id, EdgeKind::Contains);
                    self.cite(
                        &cell_id,
                        cell.source.span.clone(),
                        source,
                        EvidenceRole::TableCell,
                    )?;
                }
            }
        }
        Ok(())
    }

    fn registry(&mut self, registry: &EntityRegistry, source: &str) -> Result<(), String> {
        for (&id, occurrences) in &registry.declarations {
            let node = declaration_id(id);
            let mut alternatives = Vec::new();
            for occurrence in occurrences {
                if occurrence.name_span.start != id.0
                    || source.get(occurrence.name_span.clone()) != Some(occurrence.name.as_str())
                    || source.get(occurrence.source_span.clone()) != Some(occurrence.quote.as_str())
                {
                    return Err(format!("Invalid declaration {node}"));
                }
                let name_evidence = self.fragment(occurrence.name_span.clone(), source)?;
                let declaration_evidence = self.fragment(occurrence.source_span.clone(), source)?;
                self.edge(
                    &node,
                    &declaration_evidence,
                    EdgeKind::Evidence {
                        role: EvidenceRole::Declaration,
                        declaration: Some(id),
                    },
                );
                let aliases = occurrence
                    .aliases
                    .iter()
                    .map(|alias| {
                        if source.get(alias.span.clone()) != Some(alias.name.as_str()) {
                            return Err(format!("Invalid alias for {node}"));
                        }
                        Ok(Alias {
                            name: alias.name.clone(),
                            evidence: self.fragment(alias.span.clone(), source)?,
                        })
                    })
                    .collect::<Result<_, String>>()?;
                alternatives.push(DeclarationAlternative {
                    category: occurrence.category.clone(),
                    origin: occurrence.origin,
                    name: occurrence.name.clone(),
                    name_evidence,
                    declaration_evidence,
                    aliases,
                });
            }
            self.node(
                &node,
                NodeData::Declaration {
                    alternatives,
                    identity_conflict: registry.conflicting_declarations.contains(&id)
                        || registry.conflicting_equivalences.contains(&id),
                    category_disagreement: registry.category_disagreements.contains(&id),
                },
            )?;
        }
        for (&id, entity) in &registry.entities {
            let node = format!("entity:{}", id.0);
            self.node(&node, NodeData::Entity)?;
            for &declaration in &entity.declarations {
                self.edge(
                    &node,
                    &declaration_id(declaration),
                    EdgeKind::EntityDeclaration,
                );
            }
        }
        Ok(())
    }
}

fn staged_id(candidate: &str, index: usize) -> String {
    format!("staged:{candidate}:{index}")
}

type OccurrenceKey<'a> = (usize, usize, &'a str, &'a str);

impl Export<'_, '_> {
    fn staged(
        &self,
        graph: &mut Builder,
    ) -> Result<BTreeMap<OccurrenceKey<'_>, Vec<String>>, String> {
        let source = self.source.analysis.source;
        for (index, rejection) in self.checkpoint.staging_rejections.iter().enumerate() {
            graph.node(
                &format!("rejected:{index}"),
                NodeData::RejectedAssertion {
                    reason: rejection.reason,
                },
            )?;
        }
        let mut keys = BTreeMap::<_, Vec<_>>::new();
        let outcomes: BTreeMap<_, _> = self
            .unresolved
            .iter()
            .map(|record| {
                (
                    (record.candidate.as_str(), record.fact_index),
                    record.reason,
                )
            })
            .collect();
        let retrieval: BTreeMap<_, _> = self
            .retrieval
            .iter()
            .map(|record| ((record.candidate.as_str(), record.fact_index), record))
            .collect();
        let reviews: BTreeMap<_, _> = self
            .checkpoint
            .applicability_reviews
            .iter()
            .map(|review| {
                (
                    (review.request.candidate.as_str(), review.request.fact_index),
                    review,
                )
            })
            .collect();
        for candidate in &self.checkpoint.candidates {
            for (index, fact) in candidate.facts.iter().enumerate() {
                let key = (candidate.id.as_str(), index);
                let id = staged_id(key.0, key.1);
                let cite = source_window_index(&candidate.id)
                    .zip(fact.source_byte_offset)
                    .zip(fact.evidence_quote.as_deref())
                    .and_then(|((window, offset), quote)| {
                        let span = self.source.citation(
                            self.source.fact_citation(fact, *self.starts.get(window)?)?,
                        )?;
                        keys.entry((window, offset, quote, fact.statement.as_str()))
                            .or_default()
                            .push(id.clone());
                        Some(span)
                    });
                let issue = outcomes.get(&key).copied();
                let trace = retrieval.get(&key);
                let review = reviews.get(&key);
                let status = match (cite.is_some(), issue) {
                    (false, _) => CandidateStatus::Extracted,
                    (true, Some("conflicting_applicability")) => CandidateStatus::Conflicting,
                    (true, Some(_)) => CandidateStatus::Unresolved,
                    (true, None) => CandidateStatus::StructurallyValidated,
                };
                graph.node(
                    &id,
                    NodeData::StagedAssertion {
                        statement: fact.statement.clone(),
                        proposed_scope: candidate.scope,
                        status,
                        applicability_issue: issue.map(str::to_owned),
                        retrieval: trace.map(|record| record.outcome),
                        applicability_review: review.map(|record| record.outcome),
                    },
                )?;
                if let Some(span) = cite {
                    graph.cite(&id, span, source, EvidenceRole::Occurrence)?;
                }
                if let Some(trace) = trace {
                    for &target in &trace.declarations {
                        graph.edge(&id, &declaration_id(target), EdgeKind::CandidateDeclaration);
                    }
                }
                if let Some(review) = review {
                    for mention in &review.request.mentions {
                        graph.cite(&id, mention.span.clone(), source, EvidenceRole::Mention)?;
                        for &target in &mention.declarations {
                            graph.edge(
                                &id,
                                &declaration_id(target),
                                EdgeKind::CandidateDeclaration,
                            );
                        }
                    }
                    if let Some(support) = &review.support {
                        let span = exact_subspan(
                            source,
                            &review.request.citation,
                            &support.evidence_quote,
                        )
                        .ok_or_else(|| format!("Invalid saved applicability proof for {id}"))?;
                        graph.cite(&id, span, source, EvidenceRole::Operative)?;
                        for (&target, mention) in
                            support.declarations.iter().zip(&review.request.mentions)
                        {
                            graph.edge(
                                &id,
                                &declaration_id(target),
                                EdgeKind::ReviewedApplicabilityDeclaration,
                            );
                            if support.owner_evidence_quote.is_some() {
                                graph.cite(
                                    &id,
                                    mention.span.clone(),
                                    source,
                                    EvidenceRole::Declaration,
                                )?;
                            }
                            if let Some(span) = mention.qualifications.get(&target) {
                                graph.cite(
                                    &id,
                                    span.clone(),
                                    source,
                                    EvidenceRole::Qualification,
                                )?;
                            }
                        }
                    }
                }
            }
        }
        Ok(keys)
    }

    fn assertions(
        &self,
        graph: &mut Builder,
        staged: &BTreeMap<OccurrenceKey<'_>, Vec<String>>,
    ) -> Result<(), String> {
        let source = self.source.analysis.source;
        // Match the exact input occurrence used by scope resolution. Shared
        // literal records use the original full-line citation selected there.
        let mut resolved = BTreeMap::<_, Vec<_>>::new();
        for (target, occurrences) in self.resolved {
            for (window, fact) in occurrences {
                let Some(offset) = fact.source_byte_offset else {
                    continue;
                };
                let Some(cited) = &fact.evidence_quote else {
                    continue;
                };
                let Some(absolute) = self
                    .starts
                    .get(*window)
                    .and_then(|start| start.checked_add(offset))
                else {
                    continue;
                };
                let Some(ids) = staged.get(&(*window, offset, cited, &fact.statement)) else {
                    continue;
                };
                let (at, statement, citation) = if matches!(target, AssertionTarget::Entity(_)) {
                    (absolute, fact.statement.as_str(), cited.as_str())
                } else {
                    let (at, literal) = super::coverage_audit::assertion_context(
                        &self.source.normalized.text,
                        absolute,
                        cited.len(),
                    );
                    (at, literal.trim(), literal)
                };
                resolved
                    .entry((target, at, statement, citation))
                    .or_default()
                    .extend(ids);
            }
        }
        for (group_index, group) in self.checkpoint.assertion_groups.iter().enumerate() {
            let applicability = match group.target {
                AssertionTarget::Entity(_) => ApplicabilityKind::Entities,
                AssertionTarget::DocumentClaim => ApplicabilityKind::Document,
                AssertionTarget::SupportingComponentClaim => ApplicabilityKind::Component,
                AssertionTarget::SectionClaim { .. } => ApplicabilityKind::Section,
            };
            for (index, fact) in group.facts.iter().enumerate() {
                let id = assertion_id(group_index, index);
                let verdict = fact
                    .semantic_assessment
                    .as_ref()
                    .map(|assessment| assessment.verdict);
                let effective_verdict = fact
                    .semantic_assessment
                    .as_ref()
                    .map(super::semantic_evidence::SemanticAssessment::effective_verdict);
                let status = match (fact.review, effective_verdict) {
                    (FactReview::Supported, Some(SemanticVerdict::FullySupported)) => {
                        Verification::Supported
                    }
                    (FactReview::Pending, None) => Verification::Resolved,
                    (_, Some(SemanticVerdict::PartiallySupported)) => {
                        Verification::PartiallySupported
                    }
                    (_, Some(SemanticVerdict::Unsupported)) => Verification::Unsupported,
                    (_, Some(SemanticVerdict::Contradicted)) => Verification::Contradicted,
                    _ => Verification::Unresolved,
                };
                let qualification_completeness = fact
                    .semantic_assessment
                    .as_ref()
                    .map_or(QualificationCompleteness::Unassessed, |assessment| {
                        assessment.qualification_completeness
                    });
                let content_role = fact.scope_review.map(|review| review.role);
                let reviewed_scope = fact.scope_review.map(|review| review.applicability);
                graph.node(
                    &id,
                    NodeData::Assertion {
                        statement: fact.statement.clone(),
                        origin: fact.origin,
                        status,
                        assessed_verdict: verdict,
                        qualification_completeness,
                        content_role,
                        reviewed_scope,
                        applicability,
                    },
                )?;
                let mut selected_proof = false;
                for (occurrence_index, occurrence) in fact.evidence_occurrences.iter().enumerate() {
                    let bound = occurrence
                        .source_byte_offset
                        .zip(occurrence.evidence_quote.as_deref())
                        .and_then(|(offset, quote)| {
                            let at = self
                                .starts
                                .get(occurrence.source_chunk)?
                                .checked_add(offset)?;
                            let normalized = at..at.checked_add(quote.len())?;
                            (self.source.normalized.text.get(normalized.clone()) == Some(quote))
                                .then_some((at, quote, self.source.citation(normalized)?))
                        });
                    let Some((at, quote, span)) = bound else {
                        continue;
                    };
                    let selected = status == Verification::Supported
                        && fact.review_evidence_occurrence == Some(occurrence_index);
                    let candidates =
                        resolved.get(&(&group.target, at, fact.statement.as_str(), quote));
                    if selected {
                        let valid_scope = fact.scope_review.is_some_and(|review| {
                            review.supports(&group.target)
                                && (review.original_span.start_byte..review.original_span.end_byte)
                                    == span
                                && crate::utils::stringutils::line_index_at_byte_offset(
                                    source, span.start,
                                )
                                .is_some_and(|line| review.original_span.line == line + 1)
                        });
                        let valid_quote =
                            fact.review_evidence_quote.as_deref().is_some_and(|proof| {
                                source.get(span.clone()).is_some_and(|original| {
                                    super::review_witness_matches(proof, quote, original)
                                })
                            });
                        let valid_origin = match fact.origin {
                            FactOrigin::ExtractedAssertion => {
                                applicability == ApplicabilityKind::Entities
                            }
                            FactOrigin::LiteralSource => {
                                applicability != ApplicabilityKind::Entities
                                    && fact.statement == quote.trim()
                                    && fact.review_evidence_quote.as_deref() == Some(quote.trim())
                            }
                        };
                        if !valid_scope || !valid_quote || !valid_origin || candidates.is_none() {
                            return Err(format!(
                                "Saved assertion {id} no longer matches its selected source or applicability"
                            ));
                        }
                        selected_proof = true;
                    }
                    graph.cite(
                        &id,
                        span,
                        source,
                        if selected {
                            EvidenceRole::Operative
                        } else {
                            EvidenceRole::Occurrence
                        },
                    )?;
                    for candidate in candidates.into_iter().flatten() {
                        graph.edge(candidate, &id, EdgeKind::Interpretation);
                        if let Some(NodeData::StagedAssertion { status, .. }) =
                            graph.nodes.get_mut(*candidate)
                        {
                            *status = CandidateStatus::ApplicabilityResolved;
                        }
                    }
                }
                if status == Verification::Supported && !selected_proof {
                    return Err(format!(
                        "Supported assertion {id} has no selected original occurrence"
                    ));
                }
                if let Some(assessment) = &fact.semantic_assessment {
                    for evidence in &assessment.evidence {
                        graph.proof(&id, evidence, source)?;
                    }
                    graph.qualifications(&id, &assessment.qualifications, source)?;
                }
                let verified = status == Verification::Supported;
                match &group.target {
                    AssertionTarget::Entity(entities) => {
                        for entity in entities {
                            graph.edge(
                                &id,
                                &format!("entity:{}", entity.0),
                                EdgeKind::Applicability { verified },
                            );
                        }
                    }
                    AssertionTarget::SectionClaim { heading_line } => {
                        let section = graph.nodes.iter().find_map(|(id, data)| {
                            matches!(data, NodeData::Section { heading_line: line, .. } if line == heading_line).then_some(id.clone())
                        }).ok_or_else(|| format!("Missing applicability section at line {heading_line}"))?;
                        graph.edge(&id, &section, EdgeKind::Applicability { verified });
                    }
                    _ => graph.edge(&id, DOCUMENT, EdgeKind::Applicability { verified }),
                }
            }
        }
        Ok(())
    }

    fn relationships(&self, graph: &mut Builder) -> Result<(), String> {
        let source = self.source.analysis.source;
        let mut covered = BTreeSet::new();
        for (index, review) in self.checkpoint.relationship_reviews.iter().enumerate() {
            let id = format!("relationship:{index}");
            let request = &review.request;
            let qualification_completeness = match &review.result {
                RelationshipResult::Supported {
                    qualification_completeness,
                    ..
                }
                | RelationshipResult::PartiallySupported {
                    qualification_completeness,
                    ..
                } => *qualification_completeness,
                _ => QualificationCompleteness::Unassessed,
            };
            let (status, predicate) = match &review.result {
                RelationshipResult::Ineligible => (RelationshipStatus::Ineligible, None),
                RelationshipResult::Unsupported => (RelationshipStatus::Unsupported, None),
                RelationshipResult::Conflicting => (RelationshipStatus::Conflicting, None),
                RelationshipResult::Contradicted => (RelationshipStatus::Contradicted, None),
                RelationshipResult::Ambiguous => (RelationshipStatus::Ambiguous, None),
                RelationshipResult::InsufficientEvidence => {
                    (RelationshipStatus::InsufficientEvidence, None)
                }
                RelationshipResult::InvalidEvidence => (RelationshipStatus::InvalidEvidence, None),
                RelationshipResult::PartiallySupported {
                    evidence,
                    qualifications,
                    predicate,
                    ..
                } => {
                    for proof in evidence {
                        graph.proof(&id, proof, source)?;
                    }
                    graph.qualifications(&id, qualifications, source)?;
                    (RelationshipStatus::PartiallySupported, predicate.clone())
                }
                RelationshipResult::Supported {
                    source: from,
                    target,
                    source_entity,
                    target_entity,
                    relation,
                    evidence,
                    qualifications,
                    ..
                } => {
                    if self.registry.entity_for(*from) != Some(*source_entity)
                        || self.registry.entity_for(*target) != Some(*target_entity)
                        || !request.source_declarations.contains(from)
                        || !request.target_declarations.contains(target)
                    {
                        return Err(format!("Invalid endpoints in {id}"));
                    }
                    graph.edge(
                        &id,
                        &format!("entity:{}", source_entity.0),
                        EdgeKind::RelationshipSource,
                    );
                    graph.edge(
                        &id,
                        &format!("entity:{}", target_entity.0),
                        EdgeKind::RelationshipTarget,
                    );
                    graph.edge(&id, &declaration_id(*from), EdgeKind::SourceDeclaration);
                    graph.edge(&id, &declaration_id(*target), EdgeKind::TargetDeclaration);
                    for evidence in evidence {
                        graph.proof(&id, evidence, source)?;
                    }
                    graph.qualifications(&id, qualifications, source)?;
                    (RelationshipStatus::Supported, Some(relation.clone()))
                }
            };
            graph.node(
                &id,
                NodeData::Relationship {
                    status,
                    qualification_completeness,
                    hypotheses: request.hypotheses.clone(),
                    predicate,
                    reference: None,
                },
            )?;
            for (candidate, fact) in &request.occurrences {
                graph.edge(
                    &id,
                    &staged_id(candidate, *fact),
                    EdgeKind::StagedOccurrence,
                );
                for hypothesis in &request.hypotheses {
                    covered.insert((
                        candidate.as_str(),
                        *fact,
                        request.mention.start,
                        request.mention.end,
                        hypothesis.as_str(),
                    ));
                }
            }
            for &declaration in &request.source_declarations {
                graph.edge(&id, &declaration_id(declaration), EdgeKind::SourceCandidate);
            }
            for &declaration in &request.target_declarations {
                graph.edge(&id, &declaration_id(declaration), EdgeKind::TargetCandidate);
            }
            graph.cite(
                &id,
                request.mention.clone(),
                source,
                EvidenceRole::SectionContext,
            )?;
            for span in &request.fragments {
                graph.cite(&id, span.clone(), source, EvidenceRole::SectionContext)?;
            }
        }
        for (index, reference) in self.references.iter().enumerate() {
            if !reference.same_entity
                && reference.mention.as_ref().is_some_and(|mention| {
                    covered.contains(&(
                        reference.candidate.as_str(),
                        reference.fact_index,
                        mention.start,
                        mention.end,
                        reference.relation.as_str(),
                    ))
                })
            {
                continue;
            }
            let id = format!("reference:{index}");
            graph.node(
                &id,
                NodeData::Relationship {
                    status: RelationshipStatus::Candidate,
                    qualification_completeness: QualificationCompleteness::Unassessed,
                    hypotheses: BTreeSet::from([reference.relation.clone()]),
                    predicate: None,
                    reference: Some(ReferenceNames {
                        mention: reference.mention_name.clone(),
                        proposed_target: reference.target_name.clone(),
                        identity_hypothesis: reference.same_entity,
                    }),
                },
            )?;
            graph.edge(
                &id,
                &staged_id(&reference.candidate, reference.fact_index),
                EdgeKind::StagedOccurrence,
            );
            for &target in reference
                .retrieved_declarations
                .iter()
                .chain(reference.target_declaration.iter())
            {
                graph.edge(&id, &declaration_id(target), EdgeKind::TargetCandidate);
            }
            for span in reference.citation.iter().chain(reference.mention.iter()) {
                graph.cite(&id, span.clone(), source, EvidenceRole::SectionContext)?;
            }
        }
        for (index, review) in self.checkpoint.equivalence_reviews.iter().enumerate() {
            let id = format!("equivalence:{index}");
            let evidence = &review.evidence;
            let supported = review.supporting_quote.is_some();
            let from_entity = self.registry.entity_for(evidence.from);
            let accepted = supported
                && from_entity.is_some()
                && from_entity == self.registry.entity_for(evidence.to);
            let status = if accepted {
                EquivalenceStatus::Supported
            } else if supported {
                EquivalenceStatus::Conflicting
            } else {
                EquivalenceStatus::Withheld
            };
            graph.node(&id, NodeData::Equivalence { status })?;
            graph.edge(
                &id,
                &declaration_id(evidence.from),
                EdgeKind::EquivalenceSource,
            );
            graph.edge(
                &id,
                &declaration_id(evidence.to),
                EdgeKind::EquivalenceTarget,
            );
            let (span, role) = if let Some(quote) = &review.supporting_quote {
                (
                    exact_subspan(source, &evidence.citation, quote)
                        .ok_or_else(|| format!("Invalid equivalence proof {id}"))?,
                    EvidenceRole::Operative,
                )
            } else {
                (evidence.citation.clone(), EvidenceRole::SectionContext)
            };
            graph.cite(&id, span, source, role)?;
        }
        Ok(())
    }
}

fn exact_subspan(source: &str, within: &Range<usize>, quote: &str) -> Option<Range<usize>> {
    let excerpt = source.get(within.clone())?;
    if quote.trim().is_empty() {
        return None;
    }
    let mut offsets = overlapping_match_offsets(excerpt, quote);
    let at = within.start + offsets.next()?;
    offsets.next().is_none().then_some(at..at + quote.len())
}

fn parse_stage_response<T: serde::de::DeserializeOwned>(response: &str) -> Result<T, &'static str> {
    let response = crate::utils::stringutils::strip_code_fences(response);
    match response.trim() {
        "" => return Err("empty_model_response"),
        "null" => return Err("incomplete_response"),
        _ => {}
    }
    serde_json::from_str(&response).map_err(|error| {
        if error.is_data() {
            "invalid_response_schema"
        } else {
            "invalid_json"
        }
    })
}

impl SemanticIr {
    /// Select publication records using the same assessment exported to consumers.
    pub(super) fn supports_assertion(&self, group: usize, fact: usize) -> bool {
        let id = assertion_id(group, fact);
        self.graph
            .nodes
            .binary_search_by(|node| node.id.cmp(&id))
            .is_ok_and(|index| {
                matches!(
                    self.graph.nodes[index].data,
                    NodeData::Assertion {
                        status: Verification::Supported,
                        content_role: Some(role),
                        reviewed_scope: Some(scope),
                        ..
                    } if role.permits_technical_projection(scope)
                )
            })
    }

    fn validate(&self, source: &str, registry: &EntityRegistry) -> Result<(), String> {
        self.validate_graph(source, Some(registry))
    }

    fn validate_graph(
        &self,
        source: &str,
        registry: Option<&EntityRegistry>,
    ) -> Result<(), String> {
        if self.schema_version != self.expected_schema()
            || self.document.source_bytes != source.len()
            || self.document.source_fingerprint != extraction_fingerprint(source, &[])
        {
            return Err("Invalid IR schema or source identity".into());
        }
        let mut nodes = BTreeMap::new();
        for Node { id, data } in &self.graph.nodes {
            if nodes.insert(id.as_str(), data).is_some() {
                return Err(format!("Duplicate semantic node {id}"));
            }
            match data {
                NodeData::Evidence { span, quote }
                    if source.get(span.clone()) != Some(quote.as_str())
                        || id != &format!("evidence:{}:{}", span.start, span.end) =>
                {
                    return Err(format!("Invalid evidence fragment {id}"));
                }
                NodeData::Block { span, .. }
                | NodeData::Section { span, .. }
                | NodeData::Table { span, .. }
                    if span.is_empty() || source.get(span.clone()).is_none() =>
                {
                    return Err(format!("Invalid structural coordinates for {id}"));
                }
                _ => {}
            }
        }
        validate_records(&self.message_semantics, |evidence| {
            matches!(nodes.get(evidence), Some(NodeData::Evidence { .. }))
        })?;
        if !matches!(nodes.get(DOCUMENT), Some(NodeData::DocumentScope)) {
            return Err("Missing document scope".into());
        }
        let mut edges = BTreeSet::new();
        let mut outgoing = BTreeMap::<_, Vec<_>>::new();
        let mut membership = BTreeMap::new();
        let mut reviewed_equivalences = BTreeMap::<_, Vec<_>>::new();
        let mut parents = BTreeMap::new();
        for edge in &self.graph.edges {
            let from = nodes
                .get(edge.from.as_str())
                .ok_or_else(|| format!("Missing node {}", edge.from))?;
            let to = nodes
                .get(edge.to.as_str())
                .ok_or_else(|| format!("Missing node {}", edge.to))?;
            if !edges.insert(edge) || !edge.relation.matches(from, to) {
                return Err(format!("Duplicate or incompatible edge {edge:?}"));
            }
            if edge.relation == EdgeKind::Contains {
                if parents
                    .insert(edge.to.as_str(), edge.from.as_str())
                    .is_some()
                {
                    return Err(format!("Multiple structural parents for {}", edge.to));
                }
                if let (
                    NodeData::Section {
                        level: parent_level,
                        span: parent,
                        ..
                    },
                    NodeData::Section {
                        level: child_level,
                        span: child,
                        ..
                    },
                ) = (from, to)
                    && (child_level <= parent_level
                        || child.start <= parent.start
                        || child.end > parent.end)
                {
                    return Err(format!("Invalid nested section {}", edge.to));
                }
            }
            if let EdgeKind::Evidence {
                declaration: Some(id),
                role,
            } = edge.relation
            {
                let declared = matches!(
                    nodes.get(declaration_id(id).as_str()),
                    Some(NodeData::Declaration { alternatives, .. })
                        if alternatives.iter().any(|alternative| alternative.declaration_evidence == edge.to)
                );
                if role != EvidenceRole::Declaration || !declared {
                    return Err(format!("Invalid declaration evidence {edge:?}"));
                }
            }
            if edge.relation == EdgeKind::EntityDeclaration
                && membership
                    .insert(edge.to.as_str(), edge.from.as_str())
                    .is_some()
            {
                return Err(format!(
                    "Declaration {} assigned to multiple entities",
                    edge.to
                ));
            }
            outgoing.entry(edge.from.as_str()).or_default().push(edge);
        }

        // The graph uses the independently reviewed registry as the authority for
        // membership. Ordinary semantic edges cannot change these identities.
        let expected_entities: BTreeSet<_> = registry
            .into_iter()
            .flat_map(|registry| registry.entities.keys())
            .map(|id| format!("entity:{}", id.0))
            .collect();
        let expected_declarations: BTreeSet<_> = registry
            .into_iter()
            .flat_map(|registry| registry.declarations.keys())
            .copied()
            .map(declaration_id)
            .collect();
        let proof_at = |id: &str| match nodes.get(id) {
            Some(NodeData::Evidence { span, quote }) => Some((span, quote)),
            _ => None,
        };
        let original_tables = std::cell::OnceCell::new();
        for (&id, data) in &nodes {
            if matches!(
                data,
                NodeData::Section { .. }
                    | NodeData::Block { .. }
                    | NodeData::Table { .. }
                    | NodeData::LogicalRow { .. }
                    | NodeData::PhysicalRow { .. }
                    | NodeData::Cell { .. }
            ) && !parents.contains_key(id)
            {
                return Err(format!("Missing structural parent for {id}"));
            }
            let links = outgoing.get(id).map(Vec::as_slice).unwrap_or_default();
            let count = |kind| links.iter().filter(|edge| edge.relation == kind).count();
            let operative = links.iter().any(|edge| {
                matches!(
                    edge.relation,
                    EdgeKind::Evidence {
                        role: EvidenceRole::Operative,
                        ..
                    }
                ) && proof_at(&edge.to).is_some_and(|(_, quote)| !quote.trim().is_empty())
            });
            match data {
                NodeData::Entity if registry.is_some() && !expected_entities.contains(id) => {
                    return Err(format!("Unexpected entity {id}"));
                }
                NodeData::Declaration { alternatives, .. } => {
                    let declaration = id
                        .strip_prefix("declaration:")
                        .and_then(|value| value.parse::<usize>().ok())
                        .map(DeclarationId);
                    let Some(declaration) = declaration
                        .filter(|_| registry.is_none() || expected_declarations.contains(id))
                    else {
                        return Err(format!("Unexpected declaration {id}"));
                    };
                    if alternatives.is_empty()
                        || alternatives.iter().any(|alternative| {
                            proof_at(&alternative.name_evidence).is_none_or(|(span, quote)| {
                                span.start != declaration.0
                                    || quote != &alternative.name
                                    || quote.trim().is_empty()
                            }) || proof_at(&alternative.declaration_evidence)
                                .is_none_or(|(_, quote)| quote.trim().is_empty())
                                || !links.iter().any(|edge| {
                                    edge.to == alternative.declaration_evidence
                                        && edge.relation
                                            == (EdgeKind::Evidence {
                                                role: EvidenceRole::Declaration,
                                                declaration: Some(declaration),
                                            })
                                })
                                || alternative.aliases.iter().any(|alias| {
                                    proof_at(&alias.evidence)
                                        .is_none_or(|(_, quote)| quote != &alias.name)
                                })
                        })
                    {
                        return Err(format!("Invalid declaration evidence for {id}"));
                    }
                    let Some(registry) = registry else {
                        for alternative in alternatives
                            .iter()
                            .filter(|a| a.origin.is_reviewed_catalogue())
                        {
                            let analysis = original_tables.get_or_init(|| {
                                simplelexer::tablelexer::DocumentAnalysis::parse(source)
                            });
                            let (name, _) = proof_at(&alternative.name_evidence).unwrap();
                            let (row, _) = proof_at(&alternative.declaration_evidence).unwrap();
                            if !super::entity_registry::catalogue_row_binds(
                                analysis,
                                row,
                                name,
                                &alternative.name,
                            ) {
                                return Err(format!(
                                    "Reviewed catalogue evidence does not bind {id} to its original row"
                                ));
                            }
                        }
                        continue;
                    };
                    let expected_owner = registry
                        .entity_for(declaration)
                        .map(|id| format!("entity:{}", id.0));
                    let registered = &registry.declarations[&declaration];
                    if membership.get(id).copied() != expected_owner.as_deref()
                        || alternatives.len() != registered.len()
                    {
                        return Err(format!("Changed identity or occurrence count for {id}"));
                    }
                    for (alternative, original) in alternatives.iter().zip(registered) {
                        let same = |proof: &str, name: &str, span: &Range<usize>| {
                            proof_at(proof)
                                .is_some_and(|(actual, quote)| quote == name && actual == span)
                        };
                        if alternative.category != original.category
                            || alternative.origin != original.origin
                            || alternative.name != original.name
                            || !same(
                                &alternative.name_evidence,
                                &original.name,
                                &original.name_span,
                            )
                            || !same(
                                &alternative.declaration_evidence,
                                &original.quote,
                                &original.source_span,
                            )
                            || alternative.aliases.len() != original.aliases.len()
                            || alternative.aliases.iter().zip(&original.aliases).any(
                                |(alias, original)| {
                                    alias.name != original.name
                                        || !same(&alias.evidence, &original.name, &original.span)
                                },
                            )
                        {
                            return Err(format!("Invalid declaration alternative for {id}"));
                        }
                    }
                }
                NodeData::Assertion {
                    status: Verification::Supported,
                    assessed_verdict,
                    qualification_completeness,
                    content_role,
                    reviewed_scope,
                    ..
                } => {
                    let qualifiers: Vec<_> = links
                        .iter()
                        .filter(|edge| edge.relation == EdgeKind::Qualification)
                        .collect();
                    if !operative
                        || !content_role
                            .zip(*reviewed_scope)
                            .is_some_and(|(role, scope)| role.permits_technical_projection(scope))
                        || *assessed_verdict != Some(SemanticVerdict::FullySupported)
                        || matches!(
                            qualification_completeness,
                            QualificationCompleteness::Incomplete
                                | QualificationCompleteness::SourceOnly
                                | QualificationCompleteness::Unresolved
                        )
                        || (*qualification_completeness
                            == QualificationCompleteness::VerifiedAbsence
                            && !qualifiers.is_empty())
                        || (*qualification_completeness
                            == QualificationCompleteness::VerifiedExplicit
                            && qualifiers.is_empty())
                        || qualifiers.iter().any(|edge| {
                            !matches!(
                                nodes[edge.to.as_str()],
                                NodeData::Qualification {
                                    status: QualificationStatus::Supported,
                                    ..
                                }
                            )
                        })
                        || count(EdgeKind::Applicability { verified: true }) == 0
                    {
                        return Err(format!(
                            "Supported assertion lacks required verification or proof: {id}"
                        ));
                    }
                }
                NodeData::Relationship {
                    status: RelationshipStatus::Supported,
                    qualification_completeness,
                    predicate,
                    ..
                } => {
                    let correct_endpoint = |entity, declaration| {
                        let mut entities = links.iter().filter(|edge| edge.relation == entity);
                        let mut occurrences =
                            links.iter().filter(|edge| edge.relation == declaration);
                        let matches_registry = entities.next().zip(occurrences.next()).is_some_and(
                            |(entity, occurrence)| {
                                membership.get(occurrence.to.as_str()).copied()
                                    == Some(entity.to.as_str())
                            },
                        );
                        matches_registry
                            && entities.next().is_none()
                            && occurrences.next().is_none()
                    };
                    let qualifier_count = count(EdgeKind::Qualification);
                    if !operative
                        || match qualification_completeness {
                            QualificationCompleteness::Unassessed => false,
                            QualificationCompleteness::VerifiedExplicit => qualifier_count == 0,
                            QualificationCompleteness::VerifiedAbsence => qualifier_count != 0,
                            _ => true,
                        }
                        || predicate
                            .as_ref()
                            .is_none_or(|value| value.trim().is_empty())
                        || !correct_endpoint(
                            EdgeKind::RelationshipSource,
                            EdgeKind::SourceDeclaration,
                        )
                        || !correct_endpoint(
                            EdgeKind::RelationshipTarget,
                            EdgeKind::TargetDeclaration,
                        )
                        || links
                            .iter()
                            .filter(|edge| edge.relation == EdgeKind::Qualification)
                            .any(|edge| {
                                !matches!(
                                    nodes[edge.to.as_str()],
                                    NodeData::Qualification {
                                        status: QualificationStatus::Supported,
                                        ..
                                    }
                                )
                            })
                    {
                        return Err(format!(
                            "Supported relationship lacks required endpoints or proof: {id}"
                        ));
                    }
                }
                NodeData::Equivalence { status } => {
                    let endpoint = |kind| {
                        links
                            .iter()
                            .filter(move |edge| edge.relation == kind)
                            .map(|edge| edge.to.as_str())
                    };
                    let (mut sources, mut targets) = (
                        endpoint(EdgeKind::EquivalenceSource),
                        endpoint(EdgeKind::EquivalenceTarget),
                    );
                    let Some((from, to)) = sources.next().zip(targets.next()) else {
                        return Err(format!("Missing reviewed equivalence endpoints: {id}"));
                    };
                    if from == to || sources.next().is_some() || targets.next().is_some() {
                        return Err(format!("Invalid reviewed equivalence endpoints: {id}"));
                    }
                    let same_entity = membership
                        .get(from)
                        .is_some_and(|entity| membership.get(to) == Some(entity));
                    match status {
                        EquivalenceStatus::Supported if same_entity && operative => {
                            reviewed_equivalences.entry(from).or_default().push(to);
                            reviewed_equivalences.entry(to).or_default().push(from);
                        }
                        EquivalenceStatus::Supported => {
                            return Err(format!("Invalid reviewed equivalence {id}"));
                        }
                        _ if same_entity => {
                            return Err(format!(
                                "Withheld equivalence inside resolved identity: {id}"
                            ));
                        }
                        _ => {}
                    }
                }
                NodeData::Qualification {
                    interpretation,
                    status,
                    ..
                } if (*status == QualificationStatus::Supported
                    && interpretation
                        .as_ref()
                        .is_none_or(|text| text.trim().is_empty()))
                    || links
                        .iter()
                        .filter(|edge| {
                            matches!(edge.relation, EdgeKind::Evidence { .. })
                                && proof_at(&edge.to)
                                    .is_some_and(|(_, quote)| !quote.trim().is_empty())
                        })
                        .count()
                        != 1 =>
                {
                    return Err(format!(
                        "Qualification lacks exact evidence or interpretation: {id}"
                    ));
                }
                _ => {}
            }
        }
        // An imported graph must prove membership without access to the
        // checkpoint registry. A group is valid only if all of its declarations
        // are connected by independently reviewed equivalences.
        let mut components = BTreeMap::new();
        let mut visited = BTreeSet::new();
        for (&declaration, &entity) in &membership {
            if visited.contains(declaration) {
                continue;
            }
            if components.contains_key(entity) {
                return Err(format!(
                    "Entity {entity} joins declarations without reviewed equivalence"
                ));
            }
            let mut pending = vec![declaration];
            let mut first_offset = usize::MAX;
            while let Some(next) = pending.pop() {
                if visited.insert(next) {
                    let offset = next
                        .strip_prefix("declaration:")
                        .and_then(|offset| offset.parse::<usize>().ok())
                        .ok_or_else(|| format!("Invalid declaration anchor {next}"))?;
                    first_offset = first_offset.min(offset);
                    if let Some(neighbors) = reviewed_equivalences.get(next) {
                        pending.extend(neighbors);
                    }
                }
            }
            components.insert(entity, first_offset);
        }
        for (&id, data) in &nodes {
            if matches!(data, NodeData::Entity)
                && components
                    .get(id)
                    .is_none_or(|offset| id != format!("entity:{offset}"))
            {
                return Err(format!(
                    "Entity {id} lacks its canonical declaration anchor"
                ));
            }
        }
        if expected_entities
            .iter()
            .chain(&expected_declarations)
            .any(|id| !nodes.contains_key(id.as_str()))
        {
            return Err("Graph dropped an entity or declaration".into());
        }
        if let Some(index) = &self.message_index {
            let mut projected = message_projection::project(&self.graph);
            for (id, message) in &mut projected {
                if let Some(assessment) = index
                    .get(id)
                    .and_then(|entry| entry.wire_discriminator.as_ref())
                {
                    if message
                        .identifier_offer(&self.graph, source)
                        .is_none_or(|offer| !offer.validates(assessment))
                    {
                        return Err(format!("Invalid wire discriminator for {id}"));
                    }
                    message.wire_discriminator = Some(assessment.clone());
                }
            }
            if index != &projected {
                return Err("Message index does not match the consolidated graph".into());
            }
        }
        if self.schema_version >= FORMALIZED_MESSAGE_SCHEMA_VERSION {
            self.validate_formalization(source)?;
        }
        if let Some(reviews) = &self.position_reviews {
            reviews.validate(self, source)?;
        }
        Ok(())
    }
}

/// Validate the source and graph before preparing an implementation task.
pub fn prepare_message_ir(json: &str, source: &str, required: &[String]) -> Result<String, String> {
    let ir: SemanticIr = serde_json::from_str(json).map_err(|error| error.to_string())?;
    ir.validate_graph(source, None)?;
    prepare_records(&ir.message_semantics, required)
}

/// Assess or prepare a bounded task over automatically projected identities.
pub fn projected_message_task(
    json: &str,
    source: &str,
    profile: &str,
    messages: &[String],
    assess: bool,
) -> Result<String, String> {
    // Preserve the schema-3 discriminator API. New preparation callers pass an explicit policy.
    projected_message_task_with_policy(
        json,
        source,
        profile,
        messages,
        assess,
        profile == "discriminator",
    )
}

/// Prepare an experimental bounded task with an explicit assurance policy.
pub fn projected_message_task_with_policy(
    json: &str,
    source: &str,
    profile: &str,
    messages: &[String],
    assess: bool,
    allow_model_supported: bool,
) -> Result<String, String> {
    projected_message_task_with_request_status(
        json,
        source,
        profile,
        messages,
        assess,
        allow_model_supported,
        None,
    )
}

/// A caller-selected outgoing value for an unresolved request status field.
/// The policy is part of the task and artifact, never a source-derived fact.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequestStatusPolicy {
    pub value: u64,
    pub reason: String,
}

/// Assess or prepare a task with an explicitly selected outgoing status policy.
pub fn projected_message_task_with_request_status(
    json: &str,
    source: &str,
    profile: &str,
    messages: &[String],
    assess: bool,
    allow_model_supported: bool,
    request_status_policy: Option<&RequestStatusPolicy>,
) -> Result<String, String> {
    let mut ir: SemanticIr = serde_json::from_str(json).map_err(|error| error.to_string())?;
    ir.validate_graph(source, None)?;
    if matches!(
        profile,
        "application_request" | "application_request_codec" | "application_success_response"
    ) {
        ir.derive_packet_integrity(source);
    }
    if profile == "escaped_stream_frame_codec" {
        ir.derive_stream_envelope_receive();
    }
    if matches!(profile, "payload" | "framed_payload" | "empty_wire_payload") {
        ir.materialize_batch_facts(source)?;
    }
    ir.projected_task(
        profile,
        messages,
        assess,
        allow_model_supported,
        request_status_policy,
    )
}

impl SemanticIr {
    fn projected_task(
        &self,
        profile: &str,
        messages: &[String],
        assess: bool,
        allow_model_supported: bool,
        request_status_policy: Option<&RequestStatusPolicy>,
    ) -> Result<String, String> {
        if request_status_policy.is_some()
            && !matches!(profile, "application_request" | "application_request_codec")
        {
            return Err("A request status policy requires an application request scope".into());
        }
        if matches!(
            profile,
            "framing" | "framed_payload" | "response_payload" | "empty_wire_payload"
        ) || (self.schema_version >= FORMALIZED_MESSAGE_SCHEMA_VERSION
            && matches!(profile, "payload" | "behavior"))
        {
            return self.formalized_task(profile, messages, assess, allow_model_supported);
        }
        message_projection::task(
            self,
            profile,
            messages,
            assess,
            allow_model_supported,
            request_status_policy,
        )
    }
}

mod message_scope;
pub use message_scope::{ScopedRust, generate_scoped_message_crate};

/// Lower a single source-validated, wire-ready message to a standalone Rust module.
pub fn generate_message_rust(
    json: &str,
    source: &str,
    entity: &str,
    allow_model_supported: bool,
) -> Result<String, String> {
    message_scope::standalone(json, source, entity, "wire", allow_model_supported, None)
}

/// Lower a scoped, source-validated application request to a standalone Rust module.
pub fn generate_application_request_rust(
    json: &str,
    source: &str,
    entity: &str,
    allow_model_supported: bool,
    request_status_policy: Option<&RequestStatusPolicy>,
) -> Result<String, String> {
    generate_application_packet_rust(
        json,
        source,
        entity,
        "application_request",
        allow_model_supported,
        request_status_policy,
    )
}

/// Lower a selected application packet scope to standalone Rust.
pub fn generate_application_packet_rust(
    json: &str,
    source: &str,
    entity: &str,
    scope: &str,
    allow_model_supported: bool,
    request_status_policy: Option<&RequestStatusPolicy>,
) -> Result<String, String> {
    message_scope::standalone(
        json,
        source,
        entity,
        scope,
        allow_model_supported,
        request_status_policy,
    )
}

fn lower_application_packet(
    ir: &SemanticIr,
    entity: &str,
    scope: &str,
    allow_model_supported: bool,
    request_status_policy: Option<&RequestStatusPolicy>,
) -> Result<RustModule, String> {
    use message_packet_rust::Mode;
    let mode = match (scope, request_status_policy) {
        ("application_request", Some(policy)) => Mode::Request(policy),
        ("application_request_codec", Some(policy)) => Mode::RequestCodec(policy),
        ("application_success_response", None) => Mode::SuccessResponse,
        ("application_success_response_codec", None) => Mode::SuccessResponseCodec,
        _ => {
            return Err(format!(
                "Unsupported application packet generation scope or policy {scope}"
            ));
        }
    };
    message_packet_rust::generate(ir, entity, allow_model_supported, mode)
}

/// Lower a selected outgoing byte-stream envelope over already assembled packets.
pub fn generate_stream_envelope_rust(
    json: &str,
    source: &str,
    entity: &str,
    allow_model_supported: bool,
) -> Result<String, String> {
    message_scope::standalone(
        json,
        source,
        entity,
        "escaped_stream_envelope",
        allow_model_supported,
        None,
    )
}

/// Lower a codec for one complete, explicitly selected byte-stream envelope.
pub fn generate_stream_frame_rust(
    json: &str,
    source: &str,
    entity: &str,
    allow_model_supported: bool,
) -> Result<String, String> {
    message_scope::standalone(
        json,
        source,
        entity,
        "escaped_stream_frame_codec",
        allow_model_supported,
        None,
    )
}

/// Inspect a document's validated message inventory and its readiness.
pub fn inspect_message_ir(
    json: &str,
    source: &str,
    machine_readable: bool,
) -> Result<String, String> {
    let ir: SemanticIr = serde_json::from_str(json).map_err(|error| error.to_string())?;
    ir.validate_graph(source, None)?;
    message_projection::inspect(&ir, machine_readable)
}

/// Lower one selected source-validated text frame codec.
pub fn generate_text_frame_rust(
    json: &str,
    source: &str,
    entity: &str,
    allow_model_supported: bool,
) -> Result<String, String> {
    message_scope::standalone(
        json,
        source,
        entity,
        "text_frame_codec",
        allow_model_supported,
        None,
    )
}

impl EdgeKind {
    fn matches(self, from: &NodeData, to: &NodeData) -> bool {
        use NodeData as N;
        match self {
            Self::Contains => matches!(
                (from, to),
                (
                    N::DocumentScope | N::Section { .. },
                    N::Section { .. } | N::Block { .. } | N::Table { .. }
                ) | (N::Table { .. }, N::LogicalRow { .. })
                    | (N::LogicalRow { .. }, N::PhysicalRow { .. })
                    | (N::PhysicalRow { .. }, N::Cell { .. })
            ),
            Self::EntityDeclaration => matches!((from, to), (N::Entity, N::Declaration { .. })),
            Self::Evidence { .. } => {
                !matches!(from, N::Evidence { .. } | N::Entity) && matches!(to, N::Evidence { .. })
            }
            Self::Qualification => matches!(
                (from, to),
                (
                    N::Assertion { .. } | N::Relationship { .. },
                    N::Qualification { .. }
                )
            ),
            Self::Interpretation => {
                matches!((from, to), (N::StagedAssertion { .. }, N::Assertion { .. }))
            }
            Self::Applicability { verified } => {
                let N::Assertion {
                    status,
                    applicability,
                    ..
                } = from
                else {
                    return false;
                };
                verified == (*status == Verification::Supported)
                    && matches!(
                        (applicability, to),
                        (ApplicabilityKind::Entities, N::Entity)
                            | (ApplicabilityKind::Section, N::Section { .. })
                            | (
                                ApplicabilityKind::Document | ApplicabilityKind::Component,
                                N::DocumentScope
                            )
                    )
            }
            Self::CandidateDeclaration => matches!(
                (from, to),
                (N::StagedAssertion { .. }, N::Declaration { .. })
            ),
            Self::ReviewedApplicabilityDeclaration => matches!(
                (from, to),
                (
                    N::StagedAssertion {
                        applicability_review: Some(ReviewOutcome::Accepted),
                        ..
                    },
                    N::Declaration { .. }
                )
            ),
            Self::SourceCandidate | Self::TargetCandidate => {
                matches!((from, to), (N::Relationship { .. }, N::Declaration { .. }))
            }
            Self::RelationshipSource | Self::RelationshipTarget => matches!(
                (from, to),
                (
                    N::Relationship {
                        status: RelationshipStatus::Supported,
                        ..
                    },
                    N::Entity
                )
            ),
            Self::SourceDeclaration | Self::TargetDeclaration => matches!(
                (from, to),
                (
                    N::Relationship {
                        status: RelationshipStatus::Supported,
                        ..
                    },
                    N::Declaration { .. }
                )
            ),
            Self::EquivalenceSource | Self::EquivalenceTarget => {
                matches!((from, to), (N::Equivalence { .. }, N::Declaration { .. }))
            }
            Self::StagedOccurrence => matches!(
                (from, to),
                (N::Relationship { .. }, N::StagedAssertion { .. })
            ),
        }
    }
}

impl Builder {
    /// Retain incompatible exact-name offers without changing reviewed ownership.
    fn catalogue_conflicts(
        &mut self,
        declarations: &[super::entity_registry::TableDeclaration],
        conflicts: &BTreeSet<DeclarationId>,
        source: &str,
    ) -> Result<(), String> {
        for declaration in declarations {
            let at = declaration.name.offset;
            let anchor = DeclarationId(at);
            if !conflicts.contains(&anchor) {
                continue;
            }
            let end = at
                .checked_add(declaration.name.name.len())
                .ok_or("Invalid catalogue candidate range")?;
            if source.get(at..end) != Some(declaration.name.name.as_str()) {
                return Err("Catalogue candidate no longer matches the original source".into());
            }
            let id = format!("catalogue_candidate:{at}:{end}");
            if self.nodes.contains_key(&id) {
                continue;
            }
            self.node(
                &id,
                NodeData::StagedAssertion {
                    statement: declaration.name.name.clone(),
                    proposed_scope: super::assertion_staging::AssertionScope::Entity,
                    status: CandidateStatus::Conflicting,
                    applicability_issue: Some("conflicting_original_declaration".into()),
                    retrieval: None,
                    applicability_review: None,
                },
            )?;
            self.cite(&id, at..end, source, EvidenceRole::Occurrence)?;
            self.cite(
                &id,
                declaration.row.clone(),
                source,
                EvidenceRole::Occurrence,
            )?;
            let target = declaration_id(anchor);
            if self.nodes.contains_key(&target) {
                self.edge(&id, &target, EdgeKind::CandidateDeclaration);
            }
        }
        Ok(())
    }
}

pub(super) struct Export<'a, 'doc> {
    pub(super) checkpoint: &'a ExtractionCheckpoint,
    pub source: &'a RegistrySource<'a, 'doc>,
    pub registry: &'a EntityRegistry,
    pub catalogue_conflicts: &'a BTreeSet<DeclarationId>,
    pub starts: &'a [usize],
    pub tree: &'a SourceTree,
    pub tables: &'a [LogicalTable<'a>],
    pub resolved: &'a TargetGroups,
    pub unresolved: &'a [UnresolvedAssociation],
    pub retrieval: &'a [RecoveryTrace],
    pub references: &'a [ReferenceHypothesis],
}

impl Export<'_, '_> {
    fn build_with_review(
        &self,
        name: &str,
        review: Option<MessageReview>,
        project_messages: bool,
        document_wide: bool,
    ) -> Result<SemanticIr, String> {
        let source = self.source.analysis.source;
        let mut builder = Builder::default();
        builder.structure(self.tree, self.tables, source)?;
        builder.registry(self.registry, source)?;
        builder.catalogue_conflicts(
            &self.checkpoint.supplemental_message_declarations,
            self.catalogue_conflicts,
            source,
        )?;

        let staged = self.staged(&mut builder)?;
        self.assertions(&mut builder, &staged)?;
        self.relationships(&mut builder)?;
        let mut message_semantics = BTreeMap::new();
        let canonical_review = review.as_ref().is_some_and(MessageReview::is_canonical);
        if let Some(review) = review {
            let (records, evidence) = review.into_graph_parts();
            for span in evidence {
                builder.fragment(span, source)?;
            }
            message_semantics = records;
        }
        let graph = builder.finish();
        let message_index = (project_messages
            && (message_semantics.is_empty() || canonical_review))
            .then(|| message_projection::project(&graph))
            .filter(|index| document_wide || !index.is_empty());
        if canonical_review && message_index.as_ref().is_none_or(BTreeMap::is_empty) {
            return Err("Canonical message review requires projected message identities".into());
        }
        let mut ir = SemanticIr {
            position_reviews: None,
            schema_version: SCHEMA_VERSION,
            document: Document {
                name: name.into(),
                source_fingerprint: extraction_fingerprint(source, &[]),
                source_bytes: source.len(),
            },
            graph,
            message_semantics,
            message_index,
        };
        ir.schema_version = ir.expected_schema();
        // A canonical review can cite a detailed definition located by a
        // saved selector. Validate it after those selectors have been bound.
        if !canonical_review {
            ir.validate(source, self.registry)?;
        }
        Ok(ir)
    }

    pub(super) fn build_for(
        &self,
        input: &Path,
        project_messages: bool,
        document_wide: bool,
    ) -> Result<(SemanticIr, u128), String> {
        let started = Instant::now();
        let name = input
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("Semantic IR needs a UTF-8 filename")?;
        let review = std::env::var_os("AIFIX_MESSAGE_REVIEW_JSON")
            .map(|path| {
                let json = fs::read_to_string(path).map_err(|error| error.to_string())?;
                MessageReview::from_source(&json, self.source.analysis.source)
            })
            .transpose()?;
        let mut ir = self.build_with_review(name, review, project_messages, document_wide)?;
        ir.apply_identifier_reviews(
            &self.checkpoint.message_identifier_reviews,
            self.source.analysis.source,
        )?;
        ir.replay_formalization(
            &self.checkpoint.message_formalization_reviews,
            &self.checkpoint.message_completion_attempts,
            self.source.analysis.source,
        )?;
        ir.validate(self.source.analysis.source, self.registry)?;
        Ok((ir, started.elapsed().as_millis()))
    }
}

impl SemanticIr {
    /// Old checkpoints have no claim-level receipts. Never infer a decision
    /// from a scoped exhaustion or from an existing parameter's citations.
    pub(super) fn attach_position_reviews(
        &mut self,
        reviews: &BTreeMap<String, FormalizationReview>,
        source: &str,
    ) -> Result<(), String> {
        let mut positions = BTreeMap::new();
        for (entity, review) in reviews
            .iter()
            .filter(|(_, review)| !review.position_reviews.is_empty())
        {
            let Some(offer) = FormalizationOffer::new(self, entity, source) else {
                continue;
            };
            if offer.fingerprint() != review.fingerprint
                || !self.has_formalized_subject(&offer.subject())
            {
                continue;
            }
            offer.validate_position_reviews(&review.position_reviews, &self.message_semantics)?;
            positions.insert(entity.clone(), review.position_reviews.clone());
        }
        self.position_reviews = message_formalization::position::ReviewSet::new(
            positions,
            &self.document.source_fingerprint,
        );
        self.schema_version = self.expected_schema();
        Ok(())
    }

    fn expected_schema(&self) -> u32 {
        use crate::workflows::message_semantics::{Fact, Finding};
        if self.message_semantics.values().any(|r| {
            matches!(
                r.finding,
                Finding::Structural {
                    fact: Fact::DocumentedFieldProperty { .. }
                }
            )
        }) {
            return DOCUMENTED_FIELD_PROPERTY_SCHEMA_VERSION;
        }
        if self.message_semantics.values().any(|r| {
            matches!(
                r.finding,
                Finding::Structural {
                    fact: Fact::DocumentedIntegerInterval { .. }
                }
            )
        }) {
            return DOCUMENTED_INTEGER_INTERVAL_SCHEMA_VERSION;
        }
        if self
            .message_semantics
            .contains_key(message_comment_grammar::RECORD)
        {
            return COMMENT_MINIMUM_SCHEMA_VERSION;
        }
        match (
            self.message_index.is_some(),
            self.message_semantics.is_empty(),
        ) {
            (false, true) => SCHEMA_VERSION,
            (false, false) => MESSAGE_SCHEMA_VERSION,
            (true, true) => PROJECTED_MESSAGE_SCHEMA_VERSION,
            (true, false) if self.position_reviews.is_some() => POSITION_REVIEW_SCHEMA_VERSION,
            (true, false) if self.message_semantics.keys().any(|id| id.ends_with(message_catalogue::field_context::ISSUE)) => PARTIAL_FIELD_CONTEXT_SCHEMA_VERSION,
            (true, false) if self.message_semantics.values().any(|r| matches!(r.finding, Finding::Structural { fact: Fact::DocumentedFrameSelector {..} })) => DOCUMENTED_FRAME_SELECTOR_SCHEMA_VERSION,
            (true, false) if self.message_semantics.values().any(|r| matches!(r.finding, Finding::Structural { fact: Fact::SingleResponseOnOmission {..} })) => CONDITIONAL_RESPONSE_SCHEMA_VERSION,
            (true, false) if self.message_semantics.values().any(|r| matches!(r.finding, Finding::Structural { fact: Fact::NamedValueMeanings {..} })) => NAMED_VALUE_MEANINGS_SCHEMA_VERSION,
            (true, false) if self.message_semantics.values().any(|r| matches!(r.finding, Finding::Structural { fact: Fact::DocumentedFieldUnit {..} | Fact::AsynchronousSendPermitted {..} })) => SUPPLEMENTAL_PROPERTY_SCHEMA_VERSION,
            (true, false) if self.message_semantics.values().any(|record| matches!(record.finding, Finding::Structural {fact:Fact::EnumerationMeanings {..} | Fact::NamedValueDomain {..}})) => FIELD_QUALIFICATIONS_SCHEMA_VERSION,
            (true, false)
                if self.message_semantics.values().any(|record| {
                    matches!(
                        record.finding.supported_fact(),
                        Some(Fact::PayloadAlternatives { .. } | Fact::OpenCardinality { .. } | Fact::Parameter {
                            binding: crate::workflows::message_semantics::Binding::IndexedKey { .. }, ..
                        })
                    )
                }) =>
            {
                COMPLEX_PAYLOAD_SCHEMA_VERSION
            }
            (true, false)
                if self
                    .message_semantics
                    .keys()
                    .any(|id| id.ends_with(message_wire::PERIODIC_RELATION_SUFFIX)) =>
            {
                TYPED_RELATIONSHIP_SCHEMA_VERSION
            }
            (true, false)
                if self
                    .message_semantics
                    .contains_key(message_packet_rules::STREAM_RECEIVE_RECORD) =>
            {
                PACKET_STREAM_CODEC_SCHEMA_VERSION
            }
            (true, false)
                if self
                    .message_semantics
                    .contains_key(message_packet_rules::TRANSACTION_RECORD) =>
            {
                PACKET_TRANSACTION_SCHEMA_VERSION
            }
            (true, false)
                if self
                    .message_semantics
                    .keys()
                    .any(|id| id.ends_with(":text_wire_use")) =>
            {
                TEXT_CODEC_SCHEMA_VERSION
            }
            (true, false)
                if self.message_semantics.keys().any(|id| {
                    id.ends_with(":request_packet_rules")
                        || id == message_packet_rules::STREAM_RECORD
                        || (id.starts_with("message_semantic:response:")
                            && id.ends_with(":length_delimited_payload"))
                }) =>
            {
                PACKET_SCOPED_RULES_SCHEMA_VERSION
            }
            (true, false)
                if self
                    .message_semantics
                    .contains_key(message_packet_integrity::RECORD) =>
            {
                PACKET_INTEGRITY_SCHEMA_VERSION
            }
            (true, false)
                if self.message_semantics.values().any(|record| {
                    matches!(
                        record.finding.supported_fact(),
                        Some(Fact::PacketHeaderRoles { .. } | Fact::PacketRules { .. })
                    )
                }) =>
            {
                PACKET_ROLES_SCHEMA_VERSION
            }
            (true, false)
                if self.message_semantics.values().any(|record| {
                    matches!(
                        record.finding.supported_fact(),
                        Some(Fact::PacketHeader { .. })
                    )
                }) =>
            {
                PACKET_HEADER_SCHEMA_VERSION
            }
            (true, false)
                if self.message_semantics.values().any(|record| {
                    matches!(
                        record.finding.supported_fact(),
                        Some(
                            Fact::TextWireSyntax { .. }
                                | Fact::TextWireMessage { .. }
                                | Fact::LengthDelimitedPayload { .. }
                                | Fact::LengthDelimitedPayloadUse { .. }
                        )
                    )
                }) =>
            {
                WIRE_MESSAGE_SCHEMA_VERSION
            }
            (true, false) => FORMALIZED_MESSAGE_SCHEMA_VERSION,
        }
    }

    fn apply_identifier_reviews(
        &mut self,
        reviews: &BTreeMap<String, IdentifierReview>,
        source: &str,
    ) -> Result<(), String> {
        let Some(index) = &mut self.message_index else {
            return Ok(());
        };
        let mut catalogue = BTreeMap::new();
        for (id, review) in reviews {
            let Some(message) = index.get_mut(id) else {
                continue;
            };
            let Some(offer) = message.identifier_offer(&self.graph, source) else {
                continue;
            };
            if offer.fingerprint() == review.context_fingerprint {
                if !offer.validates_review(review) {
                    return Err(format!("Invalid checkpointed wire discriminator for {id}"));
                }
                if message_identifier::cites_payload_count(&self.graph, &review.assessment) {
                    use message_identifier::{IdentifierAssessment, IdentifierIssue, LiteralRole};
                    message.wire_discriminator = Some(IdentifierAssessment::Unresolved {
                        issue: IdentifierIssue::WireMeaning {
                            role: LiteralRole::Count,
                        },
                    });
                    continue;
                }
                if let Some(decision) = &review.catalogue
                    && let Some(column) = &decision.column
                    && catalogue
                        .insert(decision.table_start, column)
                        .is_some_and(|previous| previous != column)
                {
                    return Err(format!(
                        "Conflicting checkpointed wire selector columns for table at {}",
                        decision.table_start
                    ));
                }
                message.wire_discriminator = Some(review.assessment.clone());
            }
        }
        Ok(())
    }

    pub(super) fn interpret_identifiers(
        &mut self,
        reviews: &mut BTreeMap<String, IdentifierReview>,
        llm: &LlmCall<'_>,
        source: &str,
        limit: usize,
    ) -> Result<(), LlmCallResult> {
        self.interpret_identifiers_matching(reviews, llm, source, limit, false, |_| true)
    }

    fn interpret_identifiers_matching(
        &mut self,
        reviews: &mut BTreeMap<String, IdentifierReview>,
        llm: &LlmCall<'_>,
        source: &str,
        limit: usize,
        catalogue_only: bool,
        selected: impl Fn(&str) -> bool,
    ) -> Result<(), LlmCallResult> {
        let Some(index) = &mut self.message_index else {
            return Ok(());
        };
        let mut selector_columns: BTreeMap<_, _> = reviews
            .iter()
            .filter(|(id, _)| {
                index.get(*id).is_some_and(|message| {
                    message.wire_discriminator.as_ref() == Some(&reviews[*id].assessment)
                })
            })
            .filter_map(|(_, review)| {
                review
                    .catalogue
                    .as_ref()
                    .map(|decision| (decision.table_start, decision.column.clone()))
            })
            .fold(BTreeMap::new(), |mut columns, (table, column)| {
                if column.is_some() || !columns.contains_key(&table) {
                    columns.insert(table, column);
                }
                columns
            });
        let mut remaining = limit;
        for (id, message) in index {
            if !selected(id)
                || matches!(
                    message.wire_discriminator,
                    Some(message_identifier::IdentifierAssessment::ModelSupported { .. })
                )
            {
                continue;
            }
            let Some(offer) = message.identifier_offer(&self.graph, source) else {
                continue;
            };
            if catalogue_only && !offer.has_catalogue() {
                continue;
            }
            let decision = offer.catalogue_decision(&selector_columns);
            let reuses_column = decision.is_some();
            let fingerprint = offer.fingerprint();
            if let Some(previous) = reviews.get(id)
                && message.wire_discriminator.is_some()
                && previous.context_fingerprint == fingerprint
                && !offer.reconsiders_with_catalogue(previous, decision.as_ref())
                && !message_identifier::cites_payload_count(&self.graph, &previous.assessment)
            {
                continue;
            }
            if remaining == 0 && !reuses_column {
                continue;
            }
            println!("## [CHUNKED] WIRE DISCRIMINATOR REVIEW: {id}");
            let assessment = offer.interpret(llm, &mut selector_columns)?;
            let review = IdentifierReview {
                context_fingerprint: fingerprint,
                assessment,
                catalogue: offer.catalogue_decision(&selector_columns),
            };
            if let Some(previous) = reviews.insert(id.clone(), review.clone())
                && previous.assessment != review.assessment
            {
                let digest = extraction_fingerprint(&serde_json::json!(previous).to_string(), &[]);
                reviews.insert(format!("superseded_discriminator:{id}:{digest}"), previous);
            }
            message.wire_discriminator = Some(review.assessment);
            remaining -= usize::from(!reuses_column);
        }
        Ok(())
    }

    fn validate_formalization(&self, source: &str) -> Result<(), String> {
        use crate::workflows::message_semantics::{Applicability, Effect, Fact, Finding, Modality};
        let index = self
            .message_index
            .as_ref()
            .ok_or("Missing projected identities")?;
        let mut spans = BTreeMap::new();
        if self
            .message_semantics
            .values()
            .any(|r| r.finding.is_reviewed())
        {
            spans.extend(self.graph.nodes.iter().filter_map(|n| match &n.data {
                NodeData::Evidence { span, .. } => Some((n.id.as_str(), span)),
                _ => None,
            }));
        }
        let mut offers = BTreeMap::new();
        for (id, record) in &self.message_semantics {
            if let Finding::Structural {
                fact: Fact::Subject { entity, direction },
            } = &record.finding
            {
                let offer = FormalizationOffer::with_direction(self, entity, source, *direction)
                    .ok_or_else(|| {
                        format!("Missing subject's original interpretation evidence {id}")
                    })?;
                if !offer.supports_evidence(record) {
                    return Err(format!("Invalid structural subject evidence {id}"));
                }
                offers.insert(id.as_str(), offer);
            }
        }
        let source_obligations = self
            .message_semantics
            .keys()
            .any(|id| {
                id.ends_with(":source_payload_issue")
                    || id.ends_with(message_payload_quality::UNIT_ISSUE)
                    || id.ends_with(message_payload_quality::TIME_QUANTITY)
                    || id.ends_with(":source_enumeration_meanings")
                    || id.contains(":source_named_domain:")
                    || id.contains(":source_named_meanings:")
                    || id.contains(":source_integer_interval:")
                    || id.contains(message_catalogue::field_properties::MARKER)
                    || id.contains(":source_named_default:")
                    || id.contains(":source_named_unit:")
                    || id.contains(":source_field_unit:")
                    || id.contains(":source_named_group:")
                    || id.ends_with(":source_named_presence_issue")
                    || id.ends_with(message_payload_cardinality::ISSUE_SUFFIX)
                    || id.ends_with(message_catalogue::selector_lists::ISSUE)
                    || id.ends_with(message_catalogue::field_context::ISSUE)
                    || id.ends_with(message_catalogue::minimum_frames::ISSUE)
                    || id.contains(message_catalogue::minimum_frames::SELECTOR)
            })
            .then(|| message_catalogue::Catalogue::from_graph(&self.graph));
        let mut supplemental_records = None;
        let mut field_properties = BTreeMap::new();
        let mut example_observations = None;
        let mut source_relationships = None;
        for (id, record) in &self.message_semantics {
            if id.contains(message_catalogue::field_properties::MARKER)
                || matches!(
                    record.finding,
                    Finding::Structural {
                        fact: Fact::DocumentedFieldProperty { .. }
                    }
                )
            {
                let expected = id
                    .rsplit_once(message_catalogue::field_properties::MARKER)
                    .and_then(|(subject, _)| {
                        let entity = subject.strip_prefix("message_semantic:")?;
                        let entry = index.get(entity)?;
                        let catalogue = source_obligations.as_ref()?;
                        Some(field_properties.entry(subject).or_insert_with(|| {
                            catalogue
                                .field_properties(entry, subject, &self.message_semantics)
                                .map(|witness| witness.records)
                                .unwrap_or_default()
                        }))
                    })
                    .and_then(|records| records.get(id));
                if expected != Some(record) {
                    return Err(format!(
                        "Invalid field property or original evidence for {id}"
                    ));
                }
                continue;
            }
            if id.contains(":supplemental:")
                || !id.contains(":source_named_unit:")
                    && !id.contains(":source_field_unit:")
                    && matches!(
                        record.finding.supported_fact(),
                        Some(
                            Fact::DocumentedFieldUnit { .. }
                                | Fact::AsynchronousSendPermitted { .. }
                        )
                    )
            {
                let expected = supplemental_records.get_or_insert_with(|| {
                    message_catalogue::Catalogue::from_graph(&self.graph)
                        .supplemental(self, source)
                        .into_iter()
                        .flat_map(|association| association.records(self))
                        .collect::<BTreeMap<_, _>>()
                });
                if expected.get(id) != Some(record) {
                    return Err(format!(
                        "Invalid supplemental property or corroborating evidence for {id}"
                    ));
                }
                continue;
            }
            if id.contains(":source_named_domain:")
                || matches!(
                    record.finding.supported_fact(),
                    Some(Fact::NamedValueDomain { .. } | Fact::NamedValueMeanings { .. })
                )
                || id.contains(":source_integer_interval:")
                || id.contains(":source_named_default:")
                || id.contains(":source_named_unit:")
                || id.contains(":source_field_unit:")
                || id.contains(":source_named_group:")
                || matches!(
                    record.finding,
                    Finding::Structural {
                        fact: Fact::NamedOmissionDefault { .. }
                            | Fact::DocumentedIntegerInterval { .. }
                            | Fact::NamedPresenceGroup { .. }
                            | Fact::NamedValueDomain { .. }
                            | Fact::NamedValueMeanings { .. }
                    }
                )
            {
                let expected = id
                    .rsplit_once(":source_named_default:")
                    .or_else(|| id.rsplit_once(":source_integer_interval:"))
                    .or_else(|| id.rsplit_once(":source_named_unit:"))
                    .or_else(|| id.rsplit_once(":source_field_unit:"))
                    .or_else(|| id.rsplit_once(":source_named_domain:"))
                    .or_else(|| id.rsplit_once(":source_named_meanings:"))
                    .or_else(|| id.rsplit_once(":source_named_group:"))
                    .and_then(|(subject, _)| {
                        let entry = index.get(subject.strip_prefix("message_semantic:")?)?;
                        source_obligations
                            .as_ref()?
                            .named_source_records(entry, subject, &self.message_semantics)
                            .remove(id)
                    });
                if expected.as_ref() != Some(record) {
                    return Err(format!(
                        "Invalid named field domain, meaning, omission, unit or group witness for {id}"
                    ));
                }
                continue;
            }
            if let Some(subject) = id.strip_suffix(":source_named_presence_issue") {
                let expected = subject
                    .strip_prefix("message_semantic:")
                    .and_then(|entity| {
                        source_obligations.as_ref()?.named_presence_issue(
                            index.get(entity)?,
                            &self.message_semantics,
                            subject,
                        )
                    });
                if expected.as_ref() != Some(record) {
                    return Err(format!("Invalid named field presence witnesses for {id}"));
                }
                continue;
            }
            if id.ends_with(message_examples::SUFFIX)
                || matches!(
                    &record.finding,
                    Finding::Structural {
                        fact: Fact::IllustrativeFieldSpellings { .. }
                    } | Finding::Reviewed {
                        fact: Fact::IllustrativeFieldSpellings { .. }
                    } | Finding::ModelSupported {
                        fact: Fact::IllustrativeFieldSpellings { .. }
                    }
                )
            {
                if example_observations
                    .get_or_insert_with(|| {
                        message_examples::observations(&self.message_semantics, source)
                    })
                    .get(id)
                    != Some(record)
                {
                    return Err(format!(
                        "Invalid illustrative field spelling witness for {id}"
                    ));
                }
                continue;
            }
            if id.ends_with(":source_enumeration_meanings")
                || matches!(
                    &record.finding,
                    Finding::Structural {
                        fact: Fact::EnumerationMeanings { .. }
                    } | Finding::ModelSupported {
                        fact: Fact::EnumerationMeanings { .. }
                    } | Finding::Reviewed {
                        fact: Fact::EnumerationMeanings { .. }
                    }
                )
            {
                let expected = (|| {
                    let parameter = id.strip_suffix(":source_enumeration_meanings")?;
                    let Fact::Parameter { message, .. } = self
                        .message_semantics
                        .get(parameter)?
                        .finding
                        .supported_fact()?
                    else {
                        return None;
                    };
                    let entry = index.get(message.strip_prefix("message_semantic:")?)?;
                    source_obligations
                        .as_ref()?
                        .enumeration_meanings(entry, message, &self.message_semantics)
                        .remove(id)
                })();
                if expected.as_ref() != Some(record) {
                    return Err(format!("Invalid closed-domain meaning witness for {id}"));
                }
                continue;
            }
            if let Some(parameter) = id.strip_suffix(message_payload_quality::TIME_QUANTITY) {
                let expected = (|| {
                    let Fact::Parameter { message, .. } = self
                        .message_semantics
                        .get(parameter)?
                        .finding
                        .supported_fact()?
                    else {
                        return None;
                    };
                    let entry = index.get(message.strip_prefix("message_semantic:")?)?;
                    let mut witness = source_obligations.as_ref()?.time_witness(entry)?;
                    // Older published records assert only the epoch quantity.
                    // Verify an attributed reference literally whenever one is supplied.
                    if matches!(
                        record.finding,
                        Finding::Structural {
                            fact: Fact::TimeQuantity {
                                source_reference: None,
                                ..
                            }
                        }
                    ) {
                        witness.source_reference = None;
                    }
                    witness.records(&self.message_semantics, message).remove(id)
                })();
                if expected.as_ref() != Some(record) {
                    return Err(format!("Invalid source time quantity witnesses for {id}"));
                }
                continue;
            }
            if let Some(subject) = id.strip_suffix(message_catalogue::selector_lists::ISSUE) {
                let expected = subject
                    .strip_prefix("message_semantic:")
                    .and_then(|entity| {
                        source_obligations.as_ref()?.selector_list_issue(
                            index.get(entity)?,
                            subject,
                            &self.message_semantics,
                        )
                    });
                if expected.as_ref() != Some(record) {
                    return Err(format!("Invalid competing selector list evidence for {id}"));
                }
                continue;
            }
            if let Some(subject) = id.strip_suffix(message_catalogue::field_context::ISSUE) {
                let expected = subject
                    .strip_prefix("message_semantic:")
                    .and_then(|entity| {
                        source_obligations.as_ref()?.partial_field_context(
                            index.get(entity)?,
                            subject,
                            &self.message_semantics,
                        )
                    });
                if expected.as_ref() != Some(record) {
                    return Err(format!("Invalid unresolved field context for {id}"));
                }
                continue;
            }
            let frame_subject = id
                .strip_suffix(message_catalogue::minimum_frames::ISSUE)
                .or_else(|| {
                    id.rsplit_once(message_catalogue::minimum_frames::SELECTOR)
                        .map(|(subject, _)| subject)
                });
            if frame_subject.is_some()
                || matches!(
                    &record.finding,
                    Finding::Structural {
                        fact: Fact::DocumentedFrameSelector { .. }
                    } | Finding::ModelSupported {
                        fact: Fact::DocumentedFrameSelector { .. }
                    } | Finding::Reviewed {
                        fact: Fact::DocumentedFrameSelector { .. }
                    }
                )
            {
                let expected = frame_subject.and_then(|subject| {
                    let entity = subject.strip_prefix("message_semantic:")?;
                    source_obligations
                        .as_ref()?
                        .minimum_frame_records(
                            index.get(entity)?,
                            subject,
                            &self.message_semantics,
                        )?
                        .remove(id)
                });
                if expected.as_ref() != Some(record) {
                    return Err(format!("Invalid original minimum frame evidence for {id}"));
                }
                continue;
            }
            if let Some(subject) = id.strip_suffix(message_payload_cardinality::ISSUE_SUFFIX) {
                let expected = subject
                    .strip_prefix("message_semantic:")
                    .and_then(|entity| {
                        source_obligations
                            .as_ref()?
                            .cardinality_issue(index.get(entity)?, &self.message_semantics, subject)
                            .map(|issue| issue.record(subject))
                    });
                if expected.as_ref() != Some(record) {
                    return Err(format!("Invalid source cardinality witnesses for {id}"));
                }
                continue;
            }
            if let Some(subject) = id.strip_suffix(message_payload_quality::UNIT_ISSUE) {
                let expected = subject
                    .strip_prefix("message_semantic:")
                    .and_then(|entity| {
                        let catalogue = source_obligations.as_ref()?;
                        catalogue
                            .unit_conflict(index.get(entity)?, &self.message_semantics, subject)
                            .map(|conflict| conflict.record(subject.into()))
                    });
                if expected.as_ref() != Some(record) {
                    return Err(format!("Invalid original unit witnesses for {id}"));
                }
                continue;
            }
            if let Some(entity) = id
                .strip_prefix("message_semantic:")
                .and_then(|id| id.strip_suffix(":source_payload_issue"))
            {
                if !index
                    .get(entity)
                    .zip(source_obligations.as_ref())
                    .is_some_and(|(entry, catalogue)| {
                        catalogue.validates_payload_issue(self, entity, entry, record)
                    })
                {
                    return Err(format!(
                        "Invalid original payload obligation witnesses for {id}"
                    ));
                }
                continue;
            }
            if id.contains(":single_response_on_omission:")
                || matches!(
                    &record.finding,
                    Finding::Reviewed {
                        fact: Fact::SingleResponseOnOmission { .. }
                    } | Finding::ModelSupported {
                        fact: Fact::SingleResponseOnOmission { .. }
                    } | Finding::Structural {
                        fact: Fact::SingleResponseOnOmission { .. }
                    }
                )
            {
                if source_relationships
                    .get_or_insert_with(|| message_wire::source_relationships(self))
                    .get(id)
                    != Some(record)
                {
                    return Err(format!("Invalid source-scoped conditional response {id}"));
                }
                continue;
            }
            if let Finding::Structural {
                fact: Fact::Relationship { from, relation, .. },
            } = &record.finding
            {
                use crate::workflows::message_semantics::Relation;
                let valid = match relation {
                    Relation::ControlsPeriodOf => {
                        message_wire::periodic_relationship(self, &format!("{from}:text_wire"))
                            .is_some_and(|(key, derived)| &key == id && &derived == record)
                            || source_relationships
                                .get_or_insert_with(|| message_wire::source_relationships(self))
                                .get(id)
                                == Some(record)
                    }
                    Relation::RespondsImmediatelyTo | Relation::UsesConfigurationOf => {
                        source_relationships
                            .get_or_insert_with(|| message_wire::source_relationships(self))
                            .get(id)
                            == Some(record)
                    }
                    _ => false,
                };
                if !valid {
                    return Err(format!("Invalid derived source relationship {id}"));
                }
                continue;
            }
            if matches!(
                &record.finding,
                Finding::Structural {
                    fact: Fact::StreamEnvelopeReceive { .. }
                }
            ) {
                if id != message_packet_rules::STREAM_RECEIVE_RECORD
                    || message_packet_rules::derive_envelope_receive(self).as_ref() != Some(record)
                {
                    return Err(format!(
                        "Invalid incoming stream envelope witnesses for {id}"
                    ));
                }
                continue;
            }
            if id == message_comment_grammar::RECORD
                || matches!(
                    &record.finding,
                    Finding::Reviewed {
                        fact: Fact::TextCommentMinimum { .. }
                    } | Finding::ModelSupported {
                        fact: Fact::TextCommentMinimum { .. }
                    } | Finding::Structural {
                        fact: Fact::TextCommentMinimum { .. }
                    }
                )
            {
                if id != message_comment_grammar::RECORD
                    || message_comment_grammar::derive(self).as_ref() != Some(record)
                {
                    return Err(format!("Invalid source comment minimum for {id}"));
                }
                continue;
            }
            if matches!(
                &record.finding,
                Finding::Structural {
                    fact: Fact::TextDecimalSyntax { .. }
                }
            ) {
                if id != message_wire::DECIMAL_RECORD
                    || message_wire::derive_decimal(self).as_ref() != Some(record)
                {
                    return Err(format!(
                        "Invalid original decimal syntax witnesses for {id}"
                    ));
                }
                continue;
            }
            if matches!(
                &record.finding,
                Finding::Structural {
                    fact: Fact::PacketIntegrity { .. }
                }
            ) {
                if id != message_packet_integrity::RECORD
                    || message_packet_integrity::derive(self, source).as_ref() != Some(record)
                {
                    return Err(format!("Invalid packet integrity witnesses for {id}"));
                }
                continue;
            }
            if id == message_framing::RECORD || message_framing::is_property(id) {
                if !message_framing::Offer::new(self, source)
                    .is_some_and(|offer| offer.supports_record(id, record))
                {
                    return Err("Invalid original syntax evidence for document framing".into());
                }
                if !record.requires.is_empty()
                    && message_framing::derived_contract(&self.message_semantics).as_ref()
                        != Some(record)
                {
                    return Err("Invalid framing property dependencies".into());
                }
                continue;
            }
            if matches!(
                record.finding.supported_fact(),
                Some(
                    Fact::TextWireSyntax { .. }
                        | Fact::TextWireMessage { .. }
                        | Fact::TextWireUse { .. }
                        | Fact::LengthDelimitedPayload { .. }
                        | Fact::LengthDelimitedPayloadUse { .. }
                        | Fact::PacketHeader { .. }
                        | Fact::PacketHeaderRoles { .. }
                        | Fact::PacketRules { .. }
                )
            ) {
                let target = match record.finding.supported_fact() {
                    Some(Fact::TextWireUse { message, .. }) => format!(
                        "{}{}",
                        message_wire::CODEC_PREFIX,
                        message
                            .strip_prefix("message_semantic:")
                            .ok_or("Invalid text codec subject")?
                    ),
                    Some(Fact::TextWireSyntax { .. }) => message_wire::SYNTAX_TARGET.to_owned(),
                    Some(Fact::TextWireMessage { message, .. }) => format!(
                        "wire:{}",
                        message
                            .strip_prefix("message_semantic:")
                            .ok_or("Invalid wire subject")?
                    ),
                    Some(Fact::LengthDelimitedPayload { .. }) => {
                        message_packet_payload::TARGET.into()
                    }
                    Some(Fact::LengthDelimitedPayloadUse { message, .. }) => format!(
                        "{}{}",
                        message_packet_payload::PREFIX,
                        message
                            .strip_prefix("message_semantic:")
                            .ok_or("Invalid packet payload subject")?
                    ),
                    Some(Fact::PacketHeader { .. }) => message_packet_header::TARGET.into(),
                    Some(Fact::PacketHeaderRoles { .. }) => message_packet_roles::TARGET.into(),
                    Some(Fact::PacketRules { subject, .. })
                        if id == message_packet_rules::TRANSACTION_RECORD
                            && subject == message_packet_header::RECORD =>
                    {
                        message_packet_rules::TRANSACTION_TARGET.into()
                    }
                    Some(Fact::PacketRules { subject, .. })
                        if id == message_packet_rules::STREAM_RECORD
                            && subject == message_packet_header::RECORD =>
                    {
                        message_packet_rules::STREAM_TARGET.into()
                    }
                    Some(Fact::PacketRules { subject, .. })
                        if subject == message_packet_header::RECORD =>
                    {
                        message_packet_rules::SHARED.into()
                    }
                    Some(Fact::PacketRules { subject, .. })
                        if id.ends_with(":request_packet_rules") =>
                    {
                        format!(
                            "{}{}",
                            message_packet_rules::REQUEST_PREFIX,
                            subject
                                .strip_prefix("message_semantic:")
                                .ok_or("Invalid packet request rule subject")?
                        )
                    }
                    Some(Fact::PacketRules { subject, .. }) => format!(
                        "{}{}",
                        message_packet_rules::TARGET_PREFIX,
                        subject
                            .strip_prefix("message_semantic:")
                            .ok_or("Invalid packet rules subject")?
                    ),
                    _ => unreachable!(),
                };
                if id != &message_wire::record_id(&target)
                    || !message_wire::WireOffer::new(self, source, &target)
                        .is_some_and(|offer| offer.supports_record(record))
                {
                    return Err(format!("Invalid original evidence for wire fact {id}"));
                }
                continue;
            }
            let root = match &record.finding {
                Finding::Structural {
                    fact: Fact::Subject { entity, direction },
                } => {
                    let message = index.get(entity).ok_or("Unknown formalized identity")?;
                    if message.resolved_declarations().is_none()
                        || id != &message_formalization::subject_for(entity, *direction)
                    {
                        return Err(format!("Invalid formalized subject {id}"));
                    }
                    continue;
                }
                Finding::Reviewed {
                    fact: Fact::Relationship { from: message, .. },
                }
                | Finding::Reviewed {
                    fact:
                        Fact::OperativeDefinition { message }
                        | Fact::Parameter { message, .. }
                        | Fact::Cardinality { message, .. }
                        | Fact::OpenCardinality { message, .. }
                        | Fact::PayloadContract { message, .. }
                        | Fact::PayloadAlternatives { message, .. }
                        | Fact::BehaviorRule { message, .. },
                }
                | Finding::ModelSupported {
                    fact:
                        Fact::OperativeDefinition { message }
                        | Fact::Parameter { message, .. }
                        | Fact::Cardinality { message, .. }
                        | Fact::OpenCardinality { message, .. }
                        | Fact::PayloadContract { message, .. }
                        | Fact::PayloadAlternatives { message, .. }
                        | Fact::BehaviorRule { message, .. },
                } => message,
                Finding::Unknown { .. } => {
                    let Some((root, scope)) = id.rsplit_once(':') else {
                        return Err(format!("Invalid automatic issue {id}"));
                    };
                    if !matches!(
                        scope,
                        "authority_issue" | "payload_issue" | "behavior_issue"
                    ) || record.requires != BTreeSet::from([root.to_owned()])
                        || !offers
                            .get(root)
                            .is_some_and(|offer| offer.supports_subject_evidence(record))
                    {
                        return Err(format!("Invalid automatic issue {id}"));
                    }
                    continue;
                }
                _ => return Err(format!("Invalid canonical fact {id}")),
            };
            let relation_target = match record.finding.supported_fact() {
                Some(Fact::Relationship { to, .. }) if offers.contains_key(to.as_str()) => Some(to),
                Some(Fact::Relationship { .. }) => {
                    return Err(format!("Missing canonical relationship target for {id}"));
                }
                _ => None,
            };
            if !id
                .strip_prefix(root)
                .is_some_and(|tail| tail.starts_with(':'))
                || !matches!(
                    self.message_semantics.get(root).map(|r| &r.finding),
                    Some(Finding::Structural {
                        fact: Fact::Subject { .. }
                    })
                )
                || !record.requires.iter().all(|target| {
                    target == root
                        || relation_target == Some(target)
                        || target
                            .strip_prefix(root)
                            .is_some_and(|tail| tail.starts_with(':'))
                })
            {
                return Err(format!("Invalid canonical fact ownership {id}"));
            }
            let operative_id = format!("{root}:operative");
            let reviewed = record.finding.is_reviewed();
            let operative = self.message_semantics.get(&operative_id).filter(|r| {
                r.finding.is_reviewed() == reviewed
                    && matches!(
                        r.finding.supported_fact(),
                        Some(Fact::OperativeDefinition { .. })
                    )
            });
            let Some(operative) = operative else {
                return Err(format!(
                    "Missing operative definition with matching assurance for {id}"
                ));
            };
            if matches!(
                record.finding.supported_fact(),
                Some(Fact::OperativeDefinition { .. })
            ) {
                if id != &operative_id {
                    return Err(format!("Invalid operative definition ID {id}"));
                }
            } else if !record.requires.contains(&operative_id) {
                return Err(format!("Missing operative definition for {id}"));
            }
            if !offers.get(root.as_str()).is_some_and(|offer| {
                let grounded = if reviewed {
                    offer.supports_reviewed_evidence(record, operative, &spans)
                } else {
                    offer.supports_evidence(record)
                };
                grounded
                    && offer.supports_decimal_binding(id, record)
                    && offer.supports_numbered_binding(record)
                    && offer.supports_variant_binding(id, record)
                    && offer.supports_indexed_binding(record)
            }) {
                return Err(format!("Bad fact evidence for {id}"));
            }
            if let Some(Fact::BehaviorRule {
                effect: Effect::RequireEmptyPayload { nul_optional },
                applicability,
                modality,
                ..
            }) = record.finding.supported_fact()
            {
                let contract = format!("{root}:payload_contract");
                if !nul_optional
                    || *modality != Modality::Must
                    || !matches!(applicability, Applicability::Unconditional {})
                    || !record.requires.contains(&contract)
                    || !matches!(
                        self.message_semantics.get(&contract).and_then(|r| r.finding.supported_fact()),
                        Some(Fact::PayloadContract { parameters, .. }) if parameters.is_empty()
                    )
                {
                    return Err(format!("Missing complete empty payload contract for {id}"));
                }
            }
            if let Some(Fact::PayloadContract {
                parameters,
                cardinality,
                ..
            }) = record.finding.supported_fact()
            {
                let alternatives = self.payload_alternatives(root);
                let scoped = if let Some((_, variants, _)) = alternatives {
                    if !variants
                        .iter()
                        .any(|variant| variant.contract.as_ref() == Some(id))
                    {
                        return Err(format!(
                            "Payload contract {id} is not a member of its alternatives"
                        ));
                    }
                    parameters
                        .iter()
                        .chain(std::iter::once(cardinality))
                        .filter_map(|id| {
                            self.message_semantics
                                .get(id)
                                .map(|record| (id.clone(), record.clone()))
                        })
                        .collect()
                } else {
                    self.message_semantics
                        .iter()
                        .filter(|(id, _)| {
                            id.strip_prefix(root)
                                .is_some_and(|tail| tail.starts_with(':'))
                        })
                        .map(|(id, r)| (id.clone(), r.clone()))
                        .collect()
                };
                if message_formalization::payload_parts(&scoped).is_none_or(
                    |(count, fields, evidence)| {
                        &count != cardinality
                            || &fields != parameters
                            || evidence != record.evidence
                    },
                ) {
                    return Err(format!("Invalid payload completeness {id}"));
                }
            }
            if let Some(Fact::PayloadAlternatives { variants, .. }) =
                record.finding.supported_fact()
                && (id != &format!("{root}:payload_alternatives")
                    || variants.iter().any(|variant| {
                        variant.contract.as_ref() == Some(&format!("{root}:payload_contract"))
                    }))
            {
                return Err(format!("Invalid variant contract ownership {id}"));
            }
        }
        Ok(())
    }

    fn formalized_task(
        &self,
        profile: &str,
        messages: &[String],
        assess: bool,
        allow: bool,
    ) -> Result<String, String> {
        use crate::workflows::message_semantics::{
            Effect, Fact, Finding, PayloadDirection, VariantResolution, prepare_records_with_policy,
        };
        if messages.is_empty() {
            return Err("Select at least one message identity".into());
        }
        let framing_only = profile == "framing";
        let framed = profile == "framed_payload";
        let response = profile == "response_payload";
        let empty_wire = profile == "empty_wire_payload";
        let semantic_scope = if framed || response {
            "payload"
        } else {
            profile
        };
        let direction = if response {
            PayloadDirection::Response
        } else {
            PayloadDirection::Outgoing
        };
        if framing_only && messages != [message_framing::TARGET] {
            return Err("Document-level framing requires the document target".into());
        }
        let mut roots = Vec::new();
        let mut missing = Vec::new();
        let mut available = BTreeMap::new();
        let mut discriminators = BTreeMap::new();
        if framing_only || framed {
            if let Some(record) = self.message_semantics.get(message_framing::RECORD) {
                roots.push(message_framing::RECORD.to_owned());
                available.insert(message_framing::RECORD, record);
            } else {
                missing.push("document/framing".into());
            }
        }
        for entity in messages
            .iter()
            .filter(|_| !framing_only)
            .collect::<BTreeSet<_>>()
        {
            let subject = message_formalization::subject_for(entity, direction);
            let alternatives = self.payload_alternatives(&subject);
            let start = roots.len();
            for (id, record) in &self.message_semantics {
                if assess
                    && (id == &subject
                        || id
                            .strip_prefix(&subject)
                            .is_some_and(|tail| tail.starts_with(':')))
                {
                    available.insert(id.as_str(), record);
                }
                if matches!((record.finding.supported_fact(), semantic_scope),
                    (Some(Fact::PayloadAlternatives { message, .. }), "payload")
                    | (Some(Fact::BehaviorRule { message, .. }), "behavior")
                    | (Some(Fact::BehaviorRule { message, effect: Effect::RequireEmptyPayload { .. }, .. }), "empty_wire_payload") if message == &subject
                ) {
                    roots.push(id.clone());
                }
                if semantic_scope == "payload"
                    && alternatives.is_none()
                    && matches!(record.finding.supported_fact(), Some(Fact::PayloadContract { message, .. }) if message == &subject)
                {
                    roots.push(id.clone());
                }
                if semantic_scope == "behavior"
                    && matches!(&record.finding,
                        Finding::Structural { fact: Fact::Relationship { from, .. } } if from == &subject)
                {
                    roots.push(id.clone());
                }
            }
            if framed || empty_wire {
                let discriminator = self
                    .message_index
                    .as_ref()
                    .and_then(|index| index.get(entity))
                    .and_then(|message| message.wire_discriminator.as_ref());
                match discriminator {
                    Some(
                        assessment @ message_identifier::IdentifierAssessment::ModelSupported {
                            value,
                            ..
                        },
                    ) if (framed && matches!(value, Literal::Text(_)))
                        || (empty_wire
                            && matches!(value, Literal::Integer(_) | Literal::Text(_))) =>
                    {
                        discriminators.insert(entity, assessment);
                    }
                    _ => missing.push(format!(
                        "{entity}/{}wire discriminator",
                        if framed { "text " } else { "" }
                    )),
                }
            }
            let issue_scope = if empty_wire {
                "payload"
            } else {
                semantic_scope
            };
            let variant_issue = if semantic_scope == "payload" {
                alternatives.and_then(|(_, _, resolution)| match resolution {
                    VariantResolution::Disjoint => None,
                    VariantResolution::Incomplete => Some("incomplete variant payload contracts"),
                    VariantResolution::Ambiguous => {
                        Some("unresolved or overlapping variant selectors")
                    }
                })
            } else {
                None
            };
            let source_issue = (!response && issue_scope == "payload")
                .then(|| {
                    self.message_semantics
                        .get(&format!("{subject}:source_payload_issue"))
                        .or_else(|| {
                            self.message_semantics
                                .get(&format!("{subject}{}", message_payload_quality::UNIT_ISSUE))
                        })
                })
                .flatten()
                .and_then(|record| match &record.finding {
                    Finding::Unknown { issue } | Finding::Conflicting { issue } => {
                        Some(issue.as_str())
                    }
                    _ => None,
                });
            let issue = source_issue.or(variant_issue).or_else(|| {
                [
                    format!("{subject}:authority_issue"),
                    format!("{subject}:{issue_scope}_issue"),
                ]
                .iter()
                .find_map(|id| {
                    match self.message_semantics.get(id).map(|record| &record.finding) {
                        Some(Finding::Unknown { issue }) => Some(issue.as_str()),
                        _ => None,
                    }
                })
            });
            if roots.len() == start || issue.is_some() {
                missing.push(match issue {
                    Some(issue) => format!("{entity}/{profile} ({issue})"),
                    None => format!("{entity}/{profile}"),
                });
            }
        }
        let result = if missing.is_empty() {
            prepare_records_with_policy(&self.message_semantics, &roots, allow)
        } else {
            Err(format!(
                "Missing complete semantic requirements: {}",
                missing.join(", ")
            ))
        };
        let (ready, records, issue) = match result {
            Ok(json) => (
                true,
                serde_json::from_str::<serde_json::Value>(&json).map_err(|e| e.to_string())?,
                None,
            ),
            Err(issue) if assess => (
                false,
                serde_json::to_value(available).map_err(|error| error.to_string())?,
                Some(issue),
            ),
            Err(issue) => return Err(issue),
        };
        let mut context = serde_json::json!({
            "profile":profile, "ready":ready, "issue":issue, "records":records,
            "source_fingerprint":self.document.source_fingerprint,
            "assurance_policy": if allow {"model_supported"} else {"reviewed"},
            "implementation_scope": match profile {
                "payload" => "logical outgoing payload values, transport and tokenization supplied by caller",
                "response_payload" => "logical response payload values, transaction and tokenization supplied by caller",
                "framing" => "shared source-defined text message framing",
                "framed_payload" => "selected outgoing text messages including their discriminators and shared framing",
                "empty_wire_payload" => "selector and raw empty payload bytes, transport headers supplied by caller",
                _ => "selected source-supported rules only",
            },
            "implementation_policy": {"integer_api": "i64", "decimal_api": "finite_f64", "enumeration_api": "exact_canonical_values", "malformed_values": "reject"},
        });
        if framed || empty_wire {
            context["wire_discriminators"] = serde_json::json!(discriminators);
        }
        serde_json::to_string_pretty(&context).map_err(|e| e.to_string())
    }

    fn payload_alternatives(
        &self,
        subject: &str,
    ) -> Option<(
        &Record,
        &[crate::workflows::message_semantics::PayloadVariant],
        crate::workflows::message_semantics::VariantResolution,
    )> {
        use crate::workflows::message_semantics::{Fact, variant_resolution};
        let record = self
            .message_semantics
            .get(&format!("{subject}:payload_alternatives"))?;
        let Fact::PayloadAlternatives {
            variants, complete, ..
        } = record.finding.supported_fact()?
        else {
            return None;
        };
        Some((
            record,
            variants,
            variant_resolution(variants, *complete, &self.message_semantics),
        ))
    }

    fn apply_formalization(
        &mut self,
        reviews: &BTreeMap<String, FormalizationReview>,
        source: &str,
    ) -> Result<(), String> {
        self.replay_formalization(reviews, &BTreeMap::new(), source)
    }

    fn replay_formalization(
        &mut self,
        reviews: &BTreeMap<String, FormalizationReview>,
        attempts: &BTreeMap<String, CompletionAttempt>,
        source: &str,
    ) -> Result<(), String> {
        let catalogue = message_catalogue::Catalogue::from_graph(&self.graph);
        let illustrative: BTreeSet<_> = self
            .message_index
            .iter()
            .flatten()
            .filter(|(_, message)| {
                !message.declarations.is_empty()
                    && message.declarations.iter().all(|id| {
                        catalogue.role(id) == message_catalogue::DeclarationRole::Illustrative
                    })
            })
            .map(|(id, _)| id.clone())
            .collect();
        let mut evidence = BTreeMap::new();
        let mut stale = BTreeSet::new();
        for (entity, review) in reviews
            .iter()
            .filter(|(target, review)| !target.starts_with("wire:") && !review.records.is_empty())
        {
            let bound = if entity == message_framing::TARGET {
                if self.message_semantics.contains_key(message_framing::RECORD) {
                    continue;
                }
                message_framing::Offer::new(self, source)
                    .ok_or("Missing original syntax evidence for document framing")?
                    .bind(review)?
            } else {
                let Some(offer) = FormalizationOffer::new(self, entity, source) else {
                    let owner = entity.strip_suffix("@response").unwrap_or(entity);
                    if self
                        .message_index
                        .as_ref()
                        .is_some_and(|index| index.contains_key(owner))
                    {
                        stale.extend(review.records.keys().cloned());
                    }
                    continue;
                };
                if self.has_formalized_subject(&offer.subject()) {
                    continue;
                }
                if review.records.values().any(|r| r.finding.is_reviewed()) {
                    return Err(format!(
                        "Automatic review contains independently reviewed facts for {entity}"
                    ));
                }
                offer.bind(review)?
            };
            if bound.is_empty() {
                stale.extend(review.records.keys().cloned());
                continue;
            }
            stale.extend(review.withheld_prerequisites());
            evidence.extend(bound.into_iter().map(|n| (n.id.clone(), n)));
            let owner = entity.strip_suffix("@response").unwrap_or(entity);
            if illustrative.contains(owner)
                && let Some(records) =
                    review.without_example_authority(&message_formalization::subject_for(
                        owner,
                        if entity.ends_with("@response") {
                            crate::workflows::message_semantics::PayloadDirection::Response
                        } else {
                            crate::workflows::message_semantics::PayloadDirection::Outgoing
                        },
                    ))
            {
                stale.extend(review.records.keys().cloned());
                self.message_semantics.extend(records);
                continue;
            }
            self.message_semantics.extend(review.records.clone());
        }
        self.add_formalization_evidence(evidence);
        let mut pending = reviews
            .iter()
            .filter(|(target, _)| target.starts_with("wire:"))
            .filter(|(target, review)| {
                !review.records.is_empty()
                    && !self
                        .message_semantics
                        .contains_key(&message_wire::record_id(target))
            })
            .collect::<Vec<_>>();
        while !pending.is_empty() {
            let count = pending.len();
            let mut deferred = Vec::new();
            for (target, review) in pending {
                if attempts
                    .get(target)
                    .is_some_and(|attempt| !attempt.admitted())
                    || review.records.values().any(|record| {
                        record.requires.iter().any(|id| {
                            stale.contains(id) && !self.message_semantics.contains_key(id)
                        })
                    })
                {
                    stale.extend(review.records.keys().cloned());
                    continue;
                }
                if review
                    .records
                    .values()
                    .flat_map(|record| &record.requires)
                    .any(|id| {
                        !self.message_semantics.contains_key(id) && !review.records.contains_key(id)
                    })
                {
                    deferred.push((target, review));
                    continue;
                }
                let offer =
                    message_wire::WireOffer::new(self, source, target).ok_or_else(|| {
                        format!("Missing source context for checkpointed wire review {target}")
                    })?;
                if attempts.get(target).is_some_and(|attempt| {
                    !attempt.admits(
                        &offer,
                        self,
                        review.records.get(&message_wire::record_id(target)),
                    )
                }) {
                    stale.extend(review.records.keys().cloned());
                    continue;
                }
                let evidence = offer.bind(target, review)?;
                self.message_semantics.extend(review.records.clone());
                self.add_formalization_evidence(
                    evidence
                        .into_iter()
                        .map(|node| (node.id.clone(), node))
                        .collect(),
                );
            }
            if deferred.len() == count {
                let targets = deferred
                    .iter()
                    .map(|(target, _)| target.as_str())
                    .collect::<Vec<_>>();
                return Err(format!(
                    "Unresolved dependencies for checkpointed wire reviews: {}",
                    targets.join(", ")
                ));
            }
            pending = deferred;
        }
        self.derive_packet_integrity(source);
        if !self
            .message_semantics
            .contains_key(message_wire::DECIMAL_RECORD)
            && self
                .message_semantics
                .keys()
                .any(|id| id.ends_with(":text_wire_use"))
            && let Some(decimal) = message_wire::derive_decimal(self)
        {
            self.message_semantics
                .insert(message_wire::DECIMAL_RECORD.into(), decimal);
            self.schema_version = self.expected_schema();
        }
        self.derive_comment_minimum();
        Ok(())
    }

    fn derive_packet_integrity(&mut self, source: &str) {
        if !self
            .message_semantics
            .contains_key(message_packet_integrity::RECORD)
            && let Some(integrity) = message_packet_integrity::derive(self, source)
        {
            self.message_semantics
                .insert(message_packet_integrity::RECORD.into(), integrity);
            self.schema_version = self.expected_schema();
        }
    }

    fn derive_stream_envelope_receive(&mut self) {
        if !self
            .message_semantics
            .contains_key(message_packet_rules::STREAM_RECEIVE_RECORD)
            && let Some(receive) = message_packet_rules::derive_envelope_receive(self)
        {
            self.message_semantics
                .insert(message_packet_rules::STREAM_RECEIVE_RECORD.into(), receive);
            self.schema_version = self.expected_schema();
        }
    }

    fn derive_comment_minimum(&mut self) {
        if let Some(record) = message_comment_grammar::derive(self) {
            self.message_semantics
                .insert(message_comment_grammar::RECORD.into(), record);
            self.schema_version = self.expected_schema();
        } else if self
            .message_semantics
            .remove(message_comment_grammar::RECORD)
            .is_some()
        {
            self.schema_version = self.expected_schema();
        }
    }

    pub(super) fn materialize_batch_facts(&mut self, source: &str) -> Result<(), String> {
        self.derive_comment_minimum();
        let source_codecs = message_wire::source_codec_reviews(self, source);
        if !source_codecs.is_empty() {
            self.apply_formalization(&source_codecs, source)?;
        }
        self.derive_packet_integrity(source);
        self.derive_stream_envelope_receive();
        let relationships: Vec<_> = self
            .message_semantics
            .keys()
            .filter_map(|id| message_wire::periodic_relationship(self, id))
            .collect();
        for (id, relationship) in relationships {
            self.message_semantics.entry(id).or_insert(relationship);
        }
        let relationships = message_wire::source_relationships(self);
        self.message_semantics.extend(relationships);
        let catalogue = message_catalogue::Catalogue::from_graph(&self.graph);
        let quantities = self
            .message_index
            .iter()
            .flatten()
            .filter_map(|(id, entry)| {
                let witness = catalogue.time_witness(entry)?;
                Some(witness.records(&self.message_semantics, &message_formalization::subject(id)))
            })
            .flatten()
            .collect::<BTreeMap<_, _>>();
        let defaults = self
            .message_index
            .iter()
            .flatten()
            .flat_map(|(id, entry)| {
                catalogue.named_source_records(
                    entry,
                    &message_formalization::subject(id),
                    &self.message_semantics,
                )
            })
            .collect::<BTreeMap<_, _>>();
        let meanings = self
            .message_index
            .iter()
            .flatten()
            .flat_map(|(id, entry)| {
                catalogue.enumeration_meanings(
                    entry,
                    &message_formalization::subject(id),
                    &self.message_semantics,
                )
            })
            .collect::<BTreeMap<_, _>>();
        self.message_semantics.extend(meanings);
        let observations = message_examples::observations(&self.message_semantics, source);
        self.message_semantics.extend(observations);
        self.message_semantics.extend(defaults);
        self.message_semantics.extend(quantities);
        let field_context: Vec<_> = self
            .message_index
            .iter()
            .flatten()
            .filter_map(|(id, entry)| {
                let subject = message_formalization::subject(id);
                let record =
                    catalogue.partial_field_context(entry, &subject, &self.message_semantics)?;
                Some((
                    format!("{subject}{}", message_catalogue::field_context::ISSUE),
                    record,
                ))
            })
            .collect();
        self.message_semantics
            .retain(|id, _| !id.ends_with(message_catalogue::field_context::ISSUE));
        self.message_semantics.extend(field_context);
        let issues: Vec<_> = self
            .message_index
            .iter()
            .flatten()
            .filter_map(|(id, entry)| {
                Some((
                    format!(
                        "{}:source_payload_issue",
                        message_formalization::subject(id)
                    ),
                    catalogue.payload_issue(self, id, entry)?,
                ))
            })
            .collect();
        let unit_issues: Vec<_> = self
            .message_index
            .iter()
            .flatten()
            .filter_map(|(id, entry)| {
                let subject = message_formalization::subject(id);
                let conflict = catalogue.unit_conflict(entry, &self.message_semantics, &subject)?;
                Some((
                    format!("{subject}{}", message_payload_quality::UNIT_ISSUE),
                    conflict.record(subject),
                ))
            })
            .collect();
        self.message_semantics.extend(unit_issues);
        self.message_semantics.extend(issues);
        let cardinality_issues = self
            .message_index
            .iter()
            .flatten()
            .filter_map(|(id, entry)| {
                let subject = message_formalization::subject(id);
                let issue =
                    catalogue.cardinality_issue(entry, &self.message_semantics, &subject)?;
                Some((
                    format!("{subject}{}", message_payload_cardinality::ISSUE_SUFFIX),
                    issue.record(&subject),
                ))
            })
            .collect::<Vec<_>>();
        self.message_semantics.extend(cardinality_issues);
        let selector_issues: Vec<_> = self
            .message_index
            .iter()
            .flatten()
            .filter_map(|(id, entry)| {
                let subject = message_formalization::subject(id);
                let issue =
                    catalogue.selector_list_issue(entry, &subject, &self.message_semantics)?;
                Some((
                    format!("{subject}{}", message_catalogue::selector_lists::ISSUE),
                    issue,
                ))
            })
            .collect();
        self.message_semantics.extend(selector_issues);
        let frame_records: BTreeMap<_, _> = self
            .message_index
            .iter()
            .flatten()
            .filter_map(|(id, entry)| {
                let subject = message_formalization::subject(id);
                catalogue.minimum_frame_records(entry, &subject, &self.message_semantics)
            })
            .flatten()
            .collect();
        self.message_semantics.extend(frame_records);
        let presence_issues = self
            .message_index
            .iter()
            .flatten()
            .filter_map(|(id, entry)| {
                let subject = message_formalization::subject(id);
                let issue =
                    catalogue.named_presence_issue(entry, &self.message_semantics, &subject)?;
                Some((format!("{subject}:source_named_presence_issue"), issue))
            })
            .collect::<Vec<_>>();
        self.message_semantics.extend(presence_issues);
        let mut original = BTreeMap::new();
        let mut supplemental = BTreeMap::new();
        for association in catalogue.supplemental(self, source) {
            let records = association.records(self);
            if !records.is_empty() {
                for span in association.spans() {
                    let id = message_formalization::evidence_id(span);
                    original.entry(id.clone()).or_insert_with(|| Node {
                        id,
                        data: NodeData::Evidence {
                            span: span.clone(),
                            quote: source[span.clone()].to_owned(),
                        },
                    });
                }
                supplemental.extend(records);
            }
        }
        self.message_semantics.extend(supplemental);
        let mut partials = BTreeMap::new();
        for (entity, entry) in self.message_index.iter().flatten() {
            let subject = message_formalization::subject(entity);
            if let Some(admission) =
                catalogue.field_properties(entry, &subject, &self.message_semantics)
            {
                for (start, end) in admission.evidence {
                    let span = start..end;
                    let id = message_formalization::evidence_id(&span);
                    original.entry(id.clone()).or_insert_with(|| Node {
                        id,
                        data: NodeData::Evidence {
                            quote: source[span.clone()].to_owned(),
                            span,
                        },
                    });
                }
                partials.extend(admission.records);
            }
        }
        self.message_semantics
            .retain(|id, _| !id.contains(message_catalogue::field_properties::MARKER));
        self.message_semantics.extend(partials);
        self.add_formalization_evidence(original);
        self.schema_version = self.expected_schema();
        self.validate_graph(source, None)
    }

    fn add_formalization_evidence(&mut self, evidence: BTreeMap<String, Node>) {
        if !self.message_semantics.is_empty() && self.message_index.is_some() {
            self.schema_version = self.expected_schema();
            let existing: BTreeSet<_> = self.graph.nodes.iter().map(|n| n.id.clone()).collect();
            self.graph.nodes.extend(
                evidence
                    .into_iter()
                    .filter_map(|(id, n)| (!existing.contains(&id)).then_some(n)),
            );
            self.graph.nodes.sort_by(|a, b| a.id.cmp(&b.id));
        }
    }

    fn has_formalized_subject(&self, subject: &str) -> bool {
        use crate::workflows::message_semantics::{Fact, Finding};
        matches!(
            self.message_semantics
                .get(subject)
                .map(|record| &record.finding),
            Some(Finding::Structural {
                fact: Fact::Subject { .. }
            })
        )
    }

    pub(super) fn interpret_message_semantics(
        &mut self,
        reviews: &mut BTreeMap<String, FormalizationReview>,
        llm: &LlmCall<'_>,
        source: &str,
        targets: &str,
    ) -> Result<(), super::WorkflowResult> {
        for entity in targets
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<BTreeSet<_>>()
        {
            if entity.starts_with("wire:") {
                continue;
            }
            if entity == message_framing::TARGET {
                if !reviews.contains_key(entity)
                    && let Some(offer) = message_framing::Offer::new(self, source)
                {
                    println!("## [CHUNKED] DOCUMENT FRAMING REVIEW");
                    let review = offer
                        .interpret(llm)
                        .map_err(super::WorkflowResult::LlmCallResult)?;
                    reviews.insert(entity.into(), review);
                }
                continue;
            }
            let Some(offer) = FormalizationOffer::new(self, entity, source) else {
                println!(
                    "## [CHUNKED] TYPED MESSAGE BLOCKED: {entity}: no bounded operative source evidence"
                );
                continue;
            };
            if self.has_formalized_subject(&offer.subject()) {
                continue;
            }
            println!("## [CHUNKED] TYPED MESSAGE REVIEW: {entity}");
            let review = offer
                .interpret(llm)
                .map_err(super::WorkflowResult::LlmCallResult)?;
            reviews.insert(entity.into(), review);
        }
        self.apply_formalization(reviews, source)
            .map_err(super::WorkflowResult::Error)?;
        let mut pending = targets
            .split(',')
            .map(str::trim)
            .filter(|target| target.starts_with("wire:"))
            .collect::<BTreeSet<_>>();
        while !pending.is_empty() {
            let count = self.message_semantics.len();
            let mut deferred = BTreeMap::new();
            for target in pending {
                if reviews.contains_key(target)
                    || self
                        .message_semantics
                        .contains_key(&message_wire::record_id(target))
                {
                    continue;
                }
                let Some(offer) = message_wire::WireOffer::new(self, source, target) else {
                    deferred.insert(target, "no bounded source context");
                    continue;
                };
                if !offer.has_dependencies() {
                    deferred.insert(target, "missing shared syntax or payload contract");
                    continue;
                }
                println!("## [CHUNKED] TEXT WIRE REVIEW: {target}");
                let review = offer
                    .interpret(target, llm)
                    .map_err(super::WorkflowResult::LlmCallResult)?;
                reviews.insert(target.into(), review.clone());
                self.apply_formalization(&BTreeMap::from([(target.into(), review)]), source)
                    .map_err(super::WorkflowResult::Error)?;
            }
            if self.message_semantics.len() == count {
                for (target, issue) in deferred {
                    println!("## [CHUNKED] TEXT WIRE BLOCKED: {target}: {issue}");
                }
                break;
            }
            pending = deferred.into_keys().collect();
        }
        self.validate_graph(source, None)
            .map_err(super::WorkflowResult::Error)
    }

    pub(super) fn write(&self, audit_path: &str, construction_ms: u128) -> Result<(), String> {
        let destination = format!("{audit_path}.semantic-ir.json");
        let temporary = format!("{destination}.tmp-{}", std::process::id());
        let mut output = BufWriter::new(
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)
                .map_err(|error| error.to_string())?,
        );
        let mut publish = || -> Result<u64, String> {
            serde_json::to_writer(&mut output, self).map_err(|error| error.to_string())?;
            output
                .write_all(b"\n")
                .and_then(|()| output.flush())
                .map_err(|error| error.to_string())?;
            let bytes = output
                .get_ref()
                .metadata()
                .map_err(|error| error.to_string())?
                .len();
            fs::rename(&temporary, &destination).map_err(|error| error.to_string())?;
            Ok(bytes)
        };
        let bytes = publish().inspect_err(|_| {
            let _ = fs::remove_file(&temporary);
        })?;
        field_property_report::write(self, audit_path)?;
        println!(
            "## [CHUNKED] SEMANTIC IR VALIDATED: nodes={} edges={} construction_ms={construction_ms} bytes={bytes} output={destination}",
            self.graph.nodes.len(),
            self.graph.edges.len()
        );
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../../tests/workflows/semantic_ir_test.rs"]
mod tests;
