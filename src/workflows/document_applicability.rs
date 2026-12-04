// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Bounded review of source-grounded cross-window applicability proposals.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use serde::{Deserialize, Serialize};

use super::assertion_staging::{AssertionCandidate, AssertionScope, source_window_index};
use super::entity_registry::{
    DeclarationId, EntityId, EntityRegistry, RegistrySource, name_offset,
};
use crate::utils::stringutils::{resolve_source_quote, strip_code_fences};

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
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct ApplicabilityReview {
    pub request: ApplicabilityRequest,
    pub support: Option<ApplicabilitySupport>,
    pub eligible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ApplicabilitySupport {
    declarations: Vec<DeclarationId>,
    evidence_quote: String,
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
        let start = self.citation.start + excerpt.find(&quote)?;
        self.mentions
            .iter()
            .zip(&support.declarations)
            .map(|(mention, id)| {
                (mention.declarations.contains(id)
                    && start <= mention.span.start
                    && mention.span.end <= start + quote.len()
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
        let support = answer
            .and_then(|answer| serde_json::from_str(&strip_code_fences(answer.trim())).ok())
            .filter(|support| self.supported_entities(support, registry, source).is_some());
        ApplicabilityReview {
            request: self,
            support,
            eligible,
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

pub(super) fn retrieve(
    candidates: &[AssertionCandidate],
    starts: &[usize],
    registry: &EntityRegistry,
    source: &RegistrySource<'_, '_>,
) -> Vec<ApplicabilityRequest> {
    let mut requests = Vec::new();
    for candidate in candidates {
        if !matches!(
            candidate.scope,
            AssertionScope::Entity | AssertionScope::Unspecified
        ) {
            continue;
        }
        let Some(start) = source_window_index(&candidate.id).and_then(|window| starts.get(window))
        else {
            continue;
        };
        for (fact_index, fact) in candidate.facts.iter().enumerate() {
            let explicit = &fact.entity.owner_mentions;
            let owner_result = registry.owners(&fact.entity, *start);
            let repairs_invalid_metadata = owner_result.is_none()
                && candidate.scope == AssertionScope::Entity
                && fact.entity.owners.is_empty()
                && fact.entity.declaration.is_none()
                && fact
                    .entity
                    .references
                    .iter()
                    .all(|reference| !reference.same_entity);
            if (explicit.is_empty() && candidate.scope != AssertionScope::Entity)
                || (!repairs_invalid_metadata && owner_result != Some(Vec::new()))
            {
                continue;
            }
            let Some(normalized_citation) = source.fact_citation(fact, *start) else {
                continue;
            };
            let Some(citation) = source.citation(normalized_citation.clone()) else {
                continue;
            };
            let inferred;
            let locators = if explicit.is_empty() {
                let excerpt = &source.normalized.text[normalized_citation.clone()];
                inferred = registry
                    .unique_mention(excerpt)
                    .filter(|mention| name_offset(&fact.statement, &mention.name).is_some())
                    .and_then(|mention| mention.absolute(normalized_citation.start - *start));
                inferred.as_slice()
            } else {
                explicit
            };
            if locators.is_empty() {
                continue;
            }
            let mentions = locators
                .iter()
                .map(|mention| {
                    let span = source.name_span(&mention.absolute(*start)?)?;
                    if span.start < citation.start || span.end > citation.end {
                        return None;
                    }
                    if repairs_invalid_metadata && explicit.is_empty() {
                        let original = source.analysis.source;
                        if let Some((_, row)) = source.analysis.source_row_at(span.start) {
                            // A recovered table name must be an entire physical
                            // cell. Incidental names in descriptions cannot bind
                            // the row or borrow a neighboring cell's identity.
                            if !row.cells.iter().any(|cell| {
                                cell.span.start <= span.start
                                    && span.end <= cell.span.end
                                    && original[cell.span.start..cell.span.end].trim()
                                        == mention.name
                            }) {
                                return None;
                            }
                        } else if !original.get(citation.clone())?.contains(&fact.statement) {
                            // Invalid owner metadata provides no independent
                            // anchor for a paraphrase or a composite prose claim.
                            return None;
                        }
                    }
                    let declarations = registry.declarations_named(&mention.name).collect();
                    let qualifications = if registry.unique_identity(&declarations).is_none() {
                        registry.distinguishing_headings(&declarations, &span, &citation, source)
                    } else {
                        BTreeMap::new()
                    };
                    Some(ApplicabilityMention {
                        span,
                        declarations,
                        qualifications,
                    })
                })
                .collect::<Option<Vec<_>>>();
            if let Some(mentions) = mentions {
                requests.push(ApplicabilityRequest {
                    candidate: candidate.id.clone(),
                    fact_index,
                    citation,
                    mentions,
                    repairs_invalid_metadata,
                });
            }
        }
    }
    requests
}
