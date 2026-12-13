// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Bounded review of source-grounded cross-window applicability proposals.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use serde::{Deserialize, Serialize};
use simplelexer::tablelexer::RowKind;

use super::assertion_staging::{AssertionCandidate, AssertionScope, source_window_index};
use super::entity_registry::{
    DeclarationId, DeclarationOrigin, EntityId, EntityLocator, EntityRegistry, RegistrySource,
    name_offset, name_offsets,
};
use super::logical_rows::{LogicalTable, spanning_cell_spans};
use crate::utils::stringutils::{
    overlapping_match_offsets, resolve_source_quote, strip_code_fences,
};

pub(super) const MAX_DECLARATIONS: usize = 12;
pub(super) const MAX_REVIEW_BYTES: usize = 24_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct ApplicabilityRequest {
    pub candidate: String,
    pub fact_index: usize,
    pub citation: Range<usize>,
    pub mentions: Vec<ApplicabilityMention>,
    pub repairs_invalid_metadata: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct ApplicabilityMention {
    pub span: Range<usize>,
    pub declarations: BTreeSet<DeclarationId>,
    pub qualifications: BTreeMap<DeclarationId, Range<usize>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registered_cell: Option<DeclarationId>,
}

impl ApplicabilityMention {
    pub(super) fn disconnected_from(&self, citation: &Range<usize>) -> bool {
        self.span.end <= citation.start || self.span.start >= citation.end
    }
}

#[derive(Debug, Serialize)]
pub(super) struct RecoveryTrace {
    pub candidate: String,
    pub fact_index: usize,
    previously_excluded: bool,
    pub outcome: RetrievalOutcome,
    proposed_names: BTreeSet<String>,
    pub declarations: BTreeSet<DeclarationId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum RetrievalOutcome {
    InvalidEvidence,
    IncompatibleScope,
    ConflictingProposals,
    MissingOwnerMention,
    UngroundedOwnerMention,
    MissingDeclaration,
    Retrieved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ReviewOutcome {
    MissingDeclaration,
    AmbiguousDeclarations,
    ReviewContextUnavailable,
    Withheld,
    InvalidResponse,
    InvalidEvidence,
    Accepted,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct ApplicabilityReview {
    pub request: ApplicabilityRequest,
    pub support: Option<ApplicabilitySupport>,
    pub eligible: bool,
    pub outcome: ReviewOutcome,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ApplicabilitySupport {
    pub declarations: Vec<DeclarationId>,
    pub evidence_quote: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_evidence_quote: Option<String>,
}

impl ApplicabilityRequest {
    pub(super) fn declarations(
        &self,
        registry: &EntityRegistry,
    ) -> Option<BTreeSet<DeclarationId>> {
        let mut context = BTreeSet::new();
        for mention in &self.mentions {
            if registry.unique_identity(&mention.declarations).is_none()
                && mention.qualifications.is_empty()
                && mention.registered_cell.is_none()
            {
                return None;
            }
            for id in &mention.declarations {
                let entity = registry.entity_for(*id)?;
                context.extend(&registry.entities.get(&entity)?.declarations);
            }
            if context.len() > MAX_DECLARATIONS {
                return None;
            }
        }
        Some(context)
    }

    fn supported_entities(
        &self,
        support: &ApplicabilitySupport,
        registry: &EntityRegistry,
        source: &str,
    ) -> Option<Vec<EntityId>> {
        self.declarations(registry)?;
        if support.declarations.len() != self.mentions.len() {
            return None;
        }
        let excerpt = source.get(self.citation.clone())?;
        let quote = resolve_source_quote(excerpt, &support.evidence_quote)?;
        if quote != support.evidence_quote {
            return None;
        }
        let mut positions = overlapping_match_offsets(excerpt, &quote);
        let start = self.citation.start + positions.next()?;
        if positions.next().is_some() {
            return None;
        }
        let separate_owner = self
            .mentions
            .iter()
            .any(|mention| mention.disconnected_from(&self.citation));
        if separate_owner && support.owner_evidence_quote.is_none() {
            return None;
        }
        self.mentions
            .iter()
            .zip(&support.declarations)
            .map(|(mention, id)| {
                let owner_bound = if let Some(owner_quote) = support.owner_evidence_quote.as_deref()
                {
                    mention.registered_cell.is_some()
                        && source.get(mention.span.clone()) == Some(owner_quote)
                } else {
                    start <= mention.span.start && mention.span.end <= start + quote.len()
                };
                (mention.declarations.contains(id)
                    && mention.registered_cell.is_none_or(|bound| bound == *id)
                    && owner_bound
                    && (mention.qualifications.is_empty()
                        || mention.qualifications.get(id).is_some_and(|span| {
                            start <= span.start && span.end <= start + quote.len()
                        })))
                .then(|| registry.entity_for(*id))
                .flatten()
            })
            .collect::<Option<BTreeSet<_>>>()
            .map(|entities| entities.into_iter().collect())
    }

    pub(super) fn review(
        self,
        answer: Option<&str>,
        eligible: bool,
        registry: &EntityRegistry,
        source: &str,
    ) -> ApplicabilityReview {
        let mut support = None;
        let outcome = if !eligible {
            if self
                .mentions
                .iter()
                .any(|mention| mention.declarations.is_empty())
            {
                ReviewOutcome::MissingDeclaration
            } else if self.declarations(registry).is_none() {
                if self.mentions.iter().any(|mention| {
                    registry.unique_identity(&mention.declarations).is_none()
                        && mention.qualifications.is_empty()
                        && mention.registered_cell.is_none()
                }) {
                    ReviewOutcome::AmbiguousDeclarations
                } else {
                    ReviewOutcome::ReviewContextUnavailable
                }
            } else {
                ReviewOutcome::ReviewContextUnavailable
            }
        } else if let Some(answer) = answer.filter(|answer| answer.trim() != "UNSUPPORTED") {
            match serde_json::from_str::<ApplicabilitySupport>(&strip_code_fences(answer.trim())) {
                Ok(proposed)
                    if self
                        .supported_entities(&proposed, registry, source)
                        .is_some() =>
                {
                    support = Some(proposed);
                    ReviewOutcome::Accepted
                }
                Ok(_) => ReviewOutcome::InvalidEvidence,
                Err(_) => ReviewOutcome::InvalidResponse,
            }
        } else {
            ReviewOutcome::Withheld
        };
        ApplicabilityReview {
            request: self,
            support,
            eligible,
            outcome,
        }
    }
}

impl ApplicabilityReview {
    pub(super) fn entities(
        &self,
        registry: &EntityRegistry,
        source: &str,
    ) -> Option<Vec<EntityId>> {
        self.request
            .supported_entities(self.support.as_ref()?, registry, source)
    }
}

/// A rendered operative fragment may omit the identifier cell of its own
/// original row, or of an explicitly spanning row. Only an independently
/// registered declaration at the exact original cell can anchor the repair.
fn registered_row_cell(
    name: &str,
    citation: &Range<usize>,
    registry: &EntityRegistry,
    source: &RegistrySource<'_, '_>,
    logical_tables: &[LogicalTable<'_>],
) -> Option<(Range<usize>, ApplicabilityMention)> {
    let (_, row) = source.analysis.source_row_at(citation.start)?;
    if row.kind != RowKind::Body || citation.end > row.span.end {
        return None;
    }
    let row_span = row.span.start..row.span.end;
    if source.analysis.source.get(row_span.clone())?
        != source.pre_normalized.get(row_span.clone())?
    {
        return None;
    }
    let physical_cells = row
        .cells
        .iter()
        .filter(|cell| !cell.header && cell.text.trim() == name)
        .map(|cell| cell.span.start..cell.span.end);
    let mut matched = physical_cells
        .chain(spanning_cell_spans(logical_tables, citation.start))
        .filter_map(|cell| {
            let literal = source.analysis.source.get(cell.clone())?;
            if literal.trim() != name {
                return None;
            }
            let start = cell.start + literal.len() - literal.trim_start().len();
            Some(start..start + name.len())
        });
    let span = matched.next()?;
    if matched.next().is_some() {
        return None;
    }
    let id = DeclarationId(span.start);
    let declarations: BTreeSet<_> = registry.declarations_named(name).collect();
    let declaration = registry.review_occurrence(id)?;
    if !declarations.contains(&id) || declaration.name != name || declaration.name_span != span {
        return None;
    }
    Some((
        row_span,
        ApplicabilityMention {
            span,
            declarations,
            qualifications: BTreeMap::new(),
            registered_cell: Some(id),
        },
    ))
}

pub(super) fn retrieve(
    candidates: &[AssertionCandidate],
    starts: &[usize],
    registry: &EntityRegistry,
    source: &RegistrySource<'_, '_>,
    logical_tables: &[LogicalTable<'_>],
    recover_classified_cells: bool,
) -> (Vec<ApplicabilityRequest>, Vec<RecoveryTrace>) {
    let mut requests = Vec::new();
    let mut diagnostics = Vec::new();
    for candidate in candidates {
        let Some(start) = source_window_index(&candidate.id).and_then(|window| starts.get(window))
        else {
            continue;
        };
        for (fact_index, fact) in candidate.facts.iter().enumerate() {
            let explicit = &fact.entity.owner_mentions;
            let owner_result = registry.owners(&fact.entity, *start);
            if owner_result
                .as_ref()
                .is_some_and(|owners| !owners.is_empty())
            {
                continue;
            }
            let repairs_invalid_metadata = owner_result.is_none();
            let previously_excluded = repairs_invalid_metadata
                && !(candidate.scope == AssertionScope::Entity
                    && fact.entity.owners.is_empty()
                    && fact.entity.declaration.is_none()
                    && fact
                        .entity
                        .references
                        .iter()
                        .all(|reference| !reference.same_entity));
            if !repairs_invalid_metadata
                && explicit.is_empty()
                && candidate.scope != AssertionScope::Entity
            {
                continue;
            }
            let mut names = fact
                .entity
                .original
                .as_ref()
                .map_or_else(BTreeSet::new, |original| original.proposed_owner_names());
            names.extend(fact.entity.owners.iter().map(|owner| owner.name.clone()));
            if let Some(declaration) = &fact.entity.declaration {
                names.insert(declaration.primary.name.clone());
            }
            let mut trace = RecoveryTrace {
                candidate: candidate.id.clone(),
                fact_index,
                previously_excluded,
                outcome: RetrievalOutcome::MissingOwnerMention,
                proposed_names: names,
                declarations: BTreeSet::new(),
            };
            let mut retrieve = || -> Result<_, RetrievalOutcome> {
                let normalized = source
                    .fact_citation(fact, *start)
                    .ok_or(RetrievalOutcome::InvalidEvidence)?;
                let citation = source
                    .citation(normalized.clone())
                    .ok_or(RetrievalOutcome::InvalidEvidence)?;
                // Name retrieval remains diagnostic until a review request has
                // a grounded operative mention and an eligible identity.
                trace.declarations.extend(
                    trace
                        .proposed_names
                        .iter()
                        .flat_map(|name| registry.declarations_named(name)),
                );
                if !matches!(
                    candidate.scope,
                    AssertionScope::Entity | AssertionScope::Unspecified
                ) {
                    return Err(RetrievalOutcome::IncompatibleScope);
                }
                let excerpt = &source.normalized.text[normalized.clone()];
                if repairs_invalid_metadata
                    && (trace.proposed_names.len() > 1
                        || fact
                            .entity
                            .references
                            .iter()
                            .any(|reference| reference.same_entity)
                        || fact.entity.original.as_ref().is_some_and(|proposal| {
                            // A failed equivalence with no source mention is
                            // diagnostic. It cannot certify or veto a separate
                            // applicability decision about the operative evidence.
                            proposal.has_equivalence_proposal(|name| {
                                name.is_some_and(|name| {
                                    name_offsets(excerpt, name).next().is_some()
                                })
                            })
                        }))
                {
                    return Err(RetrievalOutcome::ConflictingProposals);
                }
                let inferred;
                let locators = if explicit.is_empty() {
                    let hinted = trace.proposed_names.first().and_then(|name| {
                        let offset = name_offset(excerpt, name)?;
                        name_offset(&fact.statement, name)?;
                        Some(EntityLocator {
                            name: name.clone(),
                            offset,
                        })
                    });
                    inferred = hinted
                        .or_else(|| {
                            // A descriptive model label can fail exact lookup.
                            // Keep the existing source-only path when that label
                            // supplies no competing registered identity.
                            if candidate.scope == AssertionScope::Entity
                                && trace.declarations.is_empty()
                            {
                                registry.unique_mention(excerpt)
                            } else {
                                None
                            }
                        })
                        .filter(|mention| name_offset(&fact.statement, &mention.name).is_some())
                        .and_then(|mention| mention.absolute(normalized.start - *start));
                    inferred.as_slice()
                } else {
                    explicit
                };
                let mut mentions = locators
                    .iter()
                    .map(|mention| {
                        let span = source.name_span(&mention.absolute(*start)?)?;
                        if span.start < citation.start || span.end > citation.end {
                            return None;
                        }
                        if repairs_invalid_metadata {
                            let original = source.analysis.source;
                            if let Some((_, row)) = source.analysis.source_row_at(span.start) {
                                // Only an exact physical cell can anchor repaired
                                // ownership. Neighboring labels and descriptions
                                // cannot supply an owner by proximity.
                                if !row.cells.iter().any(|cell| {
                                    cell.span.start <= span.start
                                        && span.end <= cell.span.end
                                        && original[cell.span.start..cell.span.end].trim()
                                            == mention.name
                                }) {
                                    return None;
                                }
                            } else if explicit.is_empty()
                                && !trace.proposed_names.contains(&mention.name)
                                && !original.get(citation.clone())?.contains(&fact.statement)
                            {
                                return None;
                            }
                        }
                        let declarations = registry.declarations_named(&mention.name).collect();
                        let qualifications = if registry.unique_identity(&declarations).is_none() {
                            registry.distinguishing_headings(
                                &declarations,
                                &span,
                                &citation,
                                source,
                            )
                        } else {
                            BTreeMap::new()
                        };
                        trace.declarations.extend(&declarations);
                        Some(ApplicabilityMention {
                            span,
                            declarations,
                            qualifications,
                            registered_cell: None,
                        })
                    })
                    .collect::<Option<Vec<_>>>();
                let mut citation = citation;
                if explicit.is_empty()
                    && repairs_invalid_metadata
                    && mentions.as_ref().is_none_or(Vec::is_empty)
                    && let Some(name) = trace.proposed_names.first()
                    && name_offset(&fact.statement, name).is_some()
                    && let Some((row, mention)) =
                        registered_row_cell(name, &citation, registry, source, logical_tables)
                {
                    citation = row;
                    mentions = Some(vec![mention]);
                }
                if recover_classified_cells
                    && explicit.is_empty()
                    && candidate.scope == AssertionScope::Entity
                    && trace.proposed_names.is_empty()
                    && mentions.as_ref().is_none_or(Vec::is_empty)
                {
                    // Without a proposed name, only independent classification
                    // at this exact original cell can supply a review candidate.
                    let names: BTreeSet<_> = registry
                        .mentions(&fact.statement)
                        .map(|mention| mention.name)
                        .collect();
                    let mut cells = names.into_iter().filter_map(|name| {
                        let found = registered_row_cell(
                            &name,
                            &citation,
                            registry,
                            source,
                            logical_tables,
                        )?;
                        let id = found.1.registered_cell?;
                        registry
                            .declarations
                            .get(&id)?
                            .iter()
                            .any(|declaration| {
                                declaration.origin == DeclarationOrigin::ClassifiedTable
                                    && declaration.name_span == found.1.span
                            })
                            .then_some(found)
                    });
                    if let Some((row, mention)) = cells.next()
                        && cells.next().is_none()
                    {
                        trace.declarations.extend(&mention.declarations);
                        citation = row;
                        mentions = Some(vec![mention]);
                    }
                }
                let mentions = mentions.ok_or(RetrievalOutcome::UngroundedOwnerMention)?;
                if mentions.is_empty() {
                    return Err(RetrievalOutcome::MissingOwnerMention);
                }
                Ok(ApplicabilityRequest {
                    candidate: candidate.id.clone(),
                    fact_index,
                    citation,
                    mentions,
                    repairs_invalid_metadata,
                })
            };
            trace.outcome = match retrieve() {
                Ok(request) => {
                    let outcome = if request
                        .mentions
                        .iter()
                        .any(|mention| mention.declarations.is_empty())
                    {
                        RetrievalOutcome::MissingDeclaration
                    } else {
                        RetrievalOutcome::Retrieved
                    };
                    requests.push(request);
                    outcome
                }
                Err(reason) => reason,
            };
            diagnostics.push(trace);
        }
    }
    (requests, diagnostics)
}
