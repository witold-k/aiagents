// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Reconcile assertion applicability proposals before independent review.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::assertion_staging::{
    AssertionCandidate, AssertionScope, CandidateFact, source_window_index,
};
use super::entity_registry::{EntityId, EntityRegistry};

/// Resolved owner or a shared applicability claim eligible for separate review.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum AssertionTarget {
    Entity(Vec<EntityId>),
    DocumentClaim,
    SupportingComponentClaim,
    SectionClaim { heading_line: usize },
}

pub(super) type TargetGroups =
    std::collections::BTreeMap<AssertionTarget, Vec<(usize, CandidateFact)>>;

#[derive(Debug, serde::Serialize)]
pub(super) struct UnresolvedAssociation {
    pub candidate: String,
    pub reason: &'static str,
}

/// Reconcile independent evidence proposals before reviewing semantic applicability.
pub(super) fn resolve_assertion_targets(
    candidates: &[AssertionCandidate],
    sources: &[&str],
    starts: &[usize],
    registry: &EntityRegistry,
    reviewed: &BTreeMap<(&str, usize), Vec<EntityId>>,
    prose_section: impl Fn(usize, &str) -> Option<Option<usize>>,
) -> (TargetGroups, Vec<UnresolvedAssociation>) {
    let mut occurrences = BTreeMap::<_, Vec<_>>::new();
    let mut groups = TargetGroups::new();
    let mut unresolved = Vec::new();
    for candidate in candidates {
        for (index, fact) in candidate.facts.iter().enumerate() {
            let located = (|| {
                let window = source_window_index(&candidate.id)?;
                let (source, start) = sources.get(window).zip(starts.get(window))?;
                let (offset, quote) = fact
                    .source_byte_offset
                    .zip(fact.evidence_quote.as_deref())?;
                (!fact.source_locator_ambiguous
                    && source.get(offset..offset.checked_add(quote.len())?) == Some(quote))
                .then_some((window, *start, offset, quote))
            })();
            if let Some((window, start, offset, quote)) = located {
                occurrences
                    .entry((start + offset, fact.statement.as_str()))
                    .or_default()
                    .push((candidate, fact, window, start, quote, index));
            } else {
                unresolved.push(UnresolvedAssociation {
                    candidate: candidate.id.clone(),
                    reason: "invalid_assertion_locator",
                });
            }
        }
    }
    for ((at, _), occurrences) in occurrences {
        let mut proposed = BTreeSet::new();
        let mut invalid = false;
        let mut unresolved_mention = false;
        let mut invalid_scope = false;
        let mut entity_scope = false;
        let mut defines_entity = false;
        for (candidate, fact, _, start, _, index) in &occurrences {
            let mut owners = registry.owners(&fact.entity, *start);
            if owners == Some(Vec::new()) {
                if let Some(selection) = reviewed.get(&(candidate.id.as_str(), *index)) {
                    owners = Some(selection.clone());
                } else {
                    unresolved_mention |= !fact.entity.owner_mentions.is_empty();
                }
            }
            match owners {
                Some(owners) if !owners.is_empty() => {
                    defines_entity |= fact.entity.declaration.is_some();
                    proposed.insert(AssertionTarget::Entity(owners));
                }
                Some(_) => {}
                None => invalid = true,
            }
            match candidate.scope {
                AssertionScope::Document => {
                    proposed.insert(AssertionTarget::DocumentClaim);
                }
                AssertionScope::Infrastructure => {
                    proposed.insert(AssertionTarget::SupportingComponentClaim);
                }
                AssertionScope::Entity => entity_scope = true,
                AssertionScope::Invalid => invalid_scope = true,
                AssertionScope::Unspecified => {}
            }
        }
        if defines_entity {
            // A definition can be in force throughout the document and still
            // define one entity. Preserve the scope proposals in staging.
            proposed.retain(|target| matches!(target, AssertionTarget::Entity(_)));
        }
        let result = if invalid_scope {
            Err("invalid_scope_proposal")
        } else if invalid {
            Err("invalid_or_unregistered_declaration")
        } else if unresolved_mention {
            Err("unresolved_document_applicability")
        } else if proposed.len() > 1 {
            Err("conflicting_applicability")
        } else {
            match proposed.pop_first() {
                Some(target @ AssertionTarget::Entity(_)) => Ok(target),
                Some(_) if entity_scope => Err("conflicting_applicability"),
                None if entity_scope => Err("unbound_entity_applicability"),
                explicit => occurrences
                    .iter()
                    .filter_map(|(_, _, _, _, quote, _)| prose_section(at, quote))
                    .next()
                    .and_then(|section| {
                        explicit.or_else(|| {
                            section
                                .map(|heading_line| AssertionTarget::SectionClaim { heading_line })
                        })
                    })
                    .ok_or("no_supported_scope_proposal"),
            }
        };
        match result {
            Ok(target) => groups.entry(target).or_default().extend(
                occurrences
                    .into_iter()
                    .map(|(_, fact, window, _, _, _)| (window, fact.clone())),
            ),
            Err(reason) => {
                unresolved.extend(occurrences.into_iter().map(|(candidate, _, _, _, _, _)| {
                    UnresolvedAssociation {
                        candidate: candidate.id.clone(),
                        reason,
                    }
                }))
            }
        }
    }
    (groups, unresolved)
}
