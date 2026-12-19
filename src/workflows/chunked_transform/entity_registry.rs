// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Declaration occurrences and resolved entity identities for a document snapshot.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use serde::{Deserialize, Serialize};
use simplelexer::tablelexer::{DocumentAnalysis, NormalizedTableText, RowKind};

use super::assertion_staging::{
    AssertionCandidate, CandidateFact, OriginalProposal, source_window_index,
};
use super::source_tree::original_source_span;
use crate::utils::stringutils::{normalize_category_label, overlapping_match_offsets};

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(super) struct EntityProposal {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<OriginalProposal>,
    pub declaration: Option<DeclarationProposal>,
    pub owners: Vec<EntityLocator>,
    pub owner_mentions: Vec<EntityLocator>,
    pub references: Vec<ReferenceProposal>,
    pub invalid_reference: bool,
    pub invalid: bool,
}

impl EntityProposal {
    pub(super) fn is_empty(&self) -> bool {
        self.original.is_none()
            && self.declaration.is_none()
            && self.owners.is_empty()
            && self.owner_mentions.is_empty()
            && self.references.is_empty()
            && !self.invalid_reference
            && !self.invalid
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub(super) struct EntityLocator {
    pub name: String,
    pub offset: usize,
}

impl EntityLocator {
    pub(super) fn absolute(&self, start: usize) -> Option<Self> {
        Some(Self {
            name: self.name.clone(),
            offset: start.checked_add(self.offset)?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(super) struct ReferenceProposal {
    pub target: Option<EntityLocator>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unbound_target_segment: Option<String>,
    pub mention: EntityLocator,
    pub relation: String,
    pub same_entity: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct TableDeclaration {
    pub row: Range<usize>,
    pub name: EntityLocator,
    pub category: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub operative_row_review: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(super) struct DeclarationProposal {
    pub primary: EntityLocator,
    pub category: String,
    pub aliases: Vec<EntityLocator>,
}

impl DeclarationProposal {
    pub(super) fn absolute(&self, start: usize) -> Option<Self> {
        Some(Self {
            primary: self.primary.absolute(start)?,
            category: self.category.clone(),
            aliases: self
                .aliases
                .iter()
                .map(|alias| alias.absolute(start))
                .collect::<Option<_>>()?,
        })
    }
}

/// Byte offset of the name in the original document snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(super) struct DeclarationId(pub usize);

/// Stable within the reviewed snapshot. A merged entity uses the lowest
/// declaration ID in its independently reviewed equivalence group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(super) struct EntityId(pub usize);

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct DeclarationOccurrence {
    pub name: String,
    pub category: String,
    pub name_span: Range<usize>,
    pub source_span: Range<usize>,
    pub heading_path: Vec<usize>,
    pub quote: String,
    pub aliases: Vec<EntityAlias>,
    pub origin: DeclarationOrigin,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct EntityAlias {
    pub name: String,
    pub span: Range<usize>,
}

#[derive(Debug, Serialize)]
pub(super) struct ReferenceHypothesis {
    pub candidate: String,
    pub fact_index: usize,
    pub citation: Option<Range<usize>>,
    pub relation: String,
    pub mention_name: String,
    pub mention: Option<Range<usize>>,
    pub target_declaration: Option<DeclarationId>,
    pub target_entity: Option<EntityId>,
    pub target_proposal: Option<EntityLocator>,
    pub target_name: Option<String>,
    pub unbound_target_segment: Option<String>,
    pub retrieved_declarations: BTreeSet<DeclarationId>,
    pub same_entity: bool,
    evidence: Option<EquivalenceEvidence>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct EquivalenceEvidence {
    pub from: DeclarationId,
    pub to: DeclarationId,
    pub citation: Range<usize>,
    pub mention: Range<usize>,
    pub distant_target_mention: Option<Range<usize>>,
}

impl EquivalenceEvidence {
    pub(super) fn supports(&self, source: &str, quote: &str) -> bool {
        let Some(excerpt) = source.get(self.citation.clone()) else {
            return false;
        };
        let Some(start) = excerpt
            .find(quote)
            .map(|offset| self.citation.start + offset)
        else {
            return false;
        };
        let covers = |span: &Range<usize>| start <= span.start && span.end <= start + quote.len();
        covers(&self.mention) && self.distant_target_mention.as_ref().is_none_or(covers)
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct EquivalenceReview {
    pub evidence: EquivalenceEvidence,
    pub supporting_quote: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum DeclarationOrigin {
    ExtractedAssertion,
    ClassifiedTable,
    ReviewedOriginalCatalogue,
    ReviewedOriginalOperativeRow,
}

impl DeclarationOrigin {
    pub(super) fn is_reviewed_catalogue(self) -> bool {
        matches!(
            self,
            Self::ReviewedOriginalCatalogue | Self::ReviewedOriginalOperativeRow
        )
    }
}

#[derive(Clone, Debug, Serialize)]
pub(super) struct Entity {
    pub declarations: Vec<DeclarationId>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub(super) struct EntityRegistry {
    pub entities: BTreeMap<EntityId, Entity>,
    pub declarations: BTreeMap<DeclarationId, Vec<DeclarationOccurrence>>,
    pub conflicting_declarations: BTreeSet<DeclarationId>,
    pub category_disagreements: BTreeSet<DeclarationId>,
    pub conflicting_equivalences: BTreeSet<DeclarationId>,
    #[serde(skip)]
    by_normalized_locator: BTreeMap<EntityLocator, DeclarationId>,
    #[serde(skip)]
    by_declaration: BTreeMap<DeclarationId, EntityId>,
    #[serde(skip)]
    by_name: BTreeMap<String, BTreeSet<DeclarationId>>,
}

pub(super) struct RegistrySource<'a, 'doc> {
    pub analysis: &'a DocumentAnalysis<'doc>,
    pub normalized: &'a NormalizedTableText,
    pub pre_normalized: &'a str,
}

impl RegistrySource<'_, '_> {
    pub(super) fn citation(&self, span: Range<usize>) -> Option<Range<usize>> {
        let quote = self.normalized.text.get(span.clone())?;
        let (start, end, _) = original_source_span(
            self.analysis,
            self.normalized,
            self.pre_normalized,
            span.start,
            quote,
        )
        .ok()?;
        (!self
            .analysis
            .fences
            .iter()
            .any(|fence| start < fence.end && fence.start < end))
        .then_some(start..end)
    }

    pub(super) fn fact_citation(&self, fact: &CandidateFact, start: usize) -> Option<Range<usize>> {
        let segment = start.checked_add(fact.source_byte_offset?)?;
        let quote = fact.evidence_quote.as_deref()?;
        let end = segment.checked_add(quote.len())?;
        (!fact.source_locator_ambiguous && self.normalized.text.get(segment..end) == Some(quote))
            .then_some(segment..end)
    }

    pub(super) fn name_span(&self, locator: &EntityLocator) -> Option<Range<usize>> {
        let finish = locator.offset.checked_add(locator.name.len())?;
        if locator.name.is_empty()
            || self.normalized.text.get(locator.offset..finish) != Some(locator.name.as_str())
        {
            return None;
        }
        let span = self.citation(locator.offset..finish)?;
        if self.normalized.source_offset(locator.offset).is_some() {
            return Some(span);
        }
        // Rewritten HTML has a physical row map. Require one exact, complete
        // original cell in this physical row. A physically present rowspan
        // origin can name an entity. Covered rows have no copy of that cell.
        let (_, row) = self.analysis.source_row_at(span.start)?;
        let mut cells = row.cells.iter().filter_map(|cell| {
            let literal = self.analysis.source.get(cell.span.start..cell.span.end)?;
            if cell.colspan != 1
                || literal.trim() != locator.name
                || cell.text.trim() != locator.name
            {
                return None;
            }
            let offset = cell.span.start + literal.len() - literal.trim_start().len();
            Some(offset..offset + locator.name.len())
        });
        let cell = cells.next()?;
        cells.next().is_none().then_some(cell)
    }

    fn ground(
        &self,
        proposal: &DeclarationProposal,
        citation: Range<usize>,
        origin: DeclarationOrigin,
    ) -> Option<DeclarationOccurrence> {
        let source_span = self.citation(citation.clone())?;
        let ground_name = |locator: &EntityLocator| {
            let end = locator.offset.checked_add(locator.name.len())?;
            let span = self.name_span(locator)?;
            (locator.offset >= citation.start
                && end <= citation.end
                && span.start >= source_span.start
                && span.end <= source_span.end)
                .then_some(span)
        };
        let name_span = ground_name(&proposal.primary)?;
        if proposal.category.trim().is_empty()
            || self
                .analysis
                .source_row_at(name_span.start)
                .is_some_and(|(_, row)| row.kind != RowKind::Body)
        {
            return None;
        }
        let mut aliases = proposal
            .aliases
            .iter()
            .map(|alias| {
                let span = ground_name(alias)?;
                (span.start >= name_span.end || span.end <= name_span.start).then_some(
                    EntityAlias {
                        name: alias.name.clone(),
                        span,
                    },
                )
            })
            .collect::<Option<Vec<_>>>()?;
        aliases.sort_by_key(|alias| (alias.span.start, alias.span.end));
        aliases.dedup();
        Some(DeclarationOccurrence {
            name: proposal.primary.name.clone(),
            category: proposal.category.clone(),
            heading_path: self
                .analysis
                .heading_path_at(name_span.start)
                .into_iter()
                .map(|index| self.analysis.headings[index].span.start)
                .collect(),
            name_span,
            quote: self.analysis.source.get(source_span.clone())?.to_owned(),
            source_span,
            aliases,
            origin,
        })
    }
}

impl EntityRegistry {
    pub(super) fn discover(
        candidates: &[AssertionCandidate],
        starts: &[usize],
        source: &RegistrySource<'_, '_>,
        table_declarations: &[TableDeclaration],
    ) -> Self {
        let mut registry = Self::default();
        for candidate in candidates {
            let Some(start) = source_window_index(&candidate.id)
                .and_then(|i| starts.get(i))
                .copied()
            else {
                continue;
            };
            for fact in &candidate.facts {
                let Some(declaration) = fact
                    .entity
                    .declaration
                    .as_ref()
                    .and_then(|d| d.absolute(start))
                else {
                    continue;
                };
                let Some(citation) = source.fact_citation(fact, start) else {
                    continue;
                };
                if let Some(occurrence) = source.ground(
                    &declaration,
                    citation,
                    DeclarationOrigin::ExtractedAssertion,
                ) {
                    registry.register(declaration, occurrence);
                }
            }
        }
        for table in table_declarations {
            let proposal = DeclarationProposal {
                primary: table.name.clone(),
                category: table.category.clone(),
                aliases: Vec::new(),
            };
            if let Some(occurrence) = source.ground(
                &proposal,
                table.row.clone(),
                DeclarationOrigin::ClassifiedTable,
            ) {
                registry.register(proposal, occurrence);
            }
        }
        registry.resolve_identities(&[]);
        registry
    }

    fn register(&mut self, declaration: DeclarationProposal, occurrence: DeclarationOccurrence) {
        let id = DeclarationId(occurrence.name_span.start);
        for locator in std::iter::once(declaration.primary).chain(declaration.aliases) {
            if let Some(previous) = self.by_normalized_locator.insert(locator, id)
                && previous != id
            {
                self.conflicting_declarations.extend([previous, id]);
            }
        }
        self.register_occurrence(occurrence);
    }

    fn register_occurrence(&mut self, occurrence: DeclarationOccurrence) {
        let id = DeclarationId(occurrence.name_span.start);
        // Retain conflicting occurrences in retrieval. Resolution can withhold them.
        for name in std::iter::once(&occurrence.name)
            .chain(occurrence.aliases.iter().map(|alias| &alias.name))
        {
            self.by_name.entry(name.clone()).or_default().insert(id);
        }
        let alternatives = self.declarations.entry(id).or_default();
        // A second description of the same exact physical name may disagree
        // about category without supplying evidence of a second identity.
        if alternatives.iter().any(|previous| {
            normalize_category_label(&previous.category)
                != normalize_category_label(&occurrence.category)
        }) {
            self.category_disagreements.insert(id);
        }
        if alternatives.iter().any(|previous| {
            previous.name_span != occurrence.name_span
                || (!previous.aliases.is_empty()
                    && !occurrence.aliases.is_empty()
                    && previous.aliases != occurrence.aliases)
        }) {
            self.conflicting_declarations.insert(id);
        }
        if !alternatives.contains(&occurrence) {
            alternatives.push(occurrence);
        }
    }

    pub(super) fn register_original_table_messages(
        &mut self,
        declarations: &[TableDeclaration],
        source: &RegistrySource<'_, '_>,
    ) -> Result<(), String> {
        for declaration in declarations {
            let at = declaration.name.offset;
            let name = &declaration.name.name;
            let end = at
                .checked_add(name.len())
                .ok_or("Invalid declaration name range")?;
            let (_, row) = source
                .analysis
                .source_row_at(at)
                .ok_or("Missing original declaration row")?;
            let exact = row.kind == RowKind::Body
                && row.span.start == declaration.row.start
                && row.span.end == declaration.row.end
                && row.cells.iter().any(|cell| {
                    cell.colspan == 1
                        && cell.span.start <= at
                        && cell.span.end >= end
                        && source
                            .analysis
                            .source
                            .get(cell.span.start..cell.span.end)
                            .is_some_and(|text| {
                                catalogue_name_offset(text, name) == Some(at - cell.span.start)
                                    && catalogue_name_offset(cell.text, name).is_some()
                            })
                });
            if !exact || name.is_empty() || source.analysis.source.get(at..end) != Some(name) {
                return Err(format!(
                    "Invalid exact original message declaration at {at}"
                ));
            }
            self.register_occurrence(DeclarationOccurrence {
                name: name.clone(),
                category: declaration.category.clone(),
                name_span: at..end,
                source_span: declaration.row.clone(),
                heading_path: source
                    .analysis
                    .heading_path_at(at)
                    .into_iter()
                    .map(|index| source.analysis.headings[index].span.start)
                    .collect(),
                quote: source.analysis.source[declaration.row.clone()].into(),
                aliases: Vec::new(),
                origin: if declaration.operative_row_review {
                    DeclarationOrigin::ReviewedOriginalOperativeRow
                } else {
                    DeclarationOrigin::ReviewedOriginalCatalogue
                },
            });
        }
        self.resolve_identities(&[]);
        Ok(())
    }

    pub(super) fn register_compatible_catalogue_additions(
        &mut self,
        declarations: &[TableDeclaration],
        source: &RegistrySource<'_, '_>,
        reviews: &[EquivalenceReview],
    ) -> Result<BTreeSet<DeclarationId>, String> {
        let mut checked = Self::default();
        checked.register_original_table_messages(declarations, source)?;
        let mut conflicts = BTreeSet::new();
        for (id, alternatives) in checked.declarations {
            if checked.conflicting_declarations.contains(&id)
                || self.conflicting_declarations.contains(&id)
            {
                conflicts.insert(id);
                continue;
            }
            for addition in alternatives {
                if self.declarations.get(&id).is_none_or(|prior| {
                    prior.iter().all(|previous| {
                        previous.name == addition.name && previous.name_span == addition.name_span
                    })
                }) {
                    self.register_occurrence(addition);
                } else {
                    conflicts.insert(id);
                }
            }
        }
        self.resolve_identities(reviews);
        Ok(conflicts)
    }

    pub(super) fn locate(&self, locator: &EntityLocator, start: usize) -> Option<DeclarationId> {
        let id = *self.by_normalized_locator.get(&locator.absolute(start)?)?;
        (!self.conflicting_declarations.contains(&id)).then_some(id)
    }

    pub(super) fn declarations_named(
        &self,
        name: &str,
    ) -> impl Iterator<Item = DeclarationId> + '_ {
        self.by_name.get(name).into_iter().flatten().copied()
    }

    /// Recover a single exact spelling from an otherwise unbound entity citation.
    /// Competing names require a staged owner proposal. Homonyms of the same
    /// spelling remain separate declaration candidates in the review.
    pub(super) fn unique_mention(&self, excerpt: &str) -> Option<EntityLocator> {
        let mut mentions = self.mentions(excerpt);
        let mention = mentions.next()?;
        mentions.next().is_none().then_some(mention)
    }

    pub(super) fn mentions<'a>(
        &'a self,
        excerpt: &'a str,
    ) -> impl Iterator<Item = EntityLocator> + 'a {
        self.by_name.keys().flat_map(|name| {
            name_offsets(excerpt, name).map(|offset| EntityLocator {
                name: name.clone(),
                offset,
            })
        })
    }

    pub(super) fn distinguishing_headings(
        &self,
        ids: &BTreeSet<DeclarationId>,
        mention: &Range<usize>,
        citation: &Range<usize>,
        source: &RegistrySource<'_, '_>,
    ) -> BTreeMap<DeclarationId, Range<usize>> {
        let Some(excerpt) = source.analysis.source.get(citation.clone()) else {
            return BTreeMap::new();
        };
        let mut headings = BTreeMap::<_, BTreeSet<_>>::new();
        for id in ids {
            let Some(entity) = self.entity_for(*id) else {
                return BTreeMap::new();
            };
            for declaration in &self.declarations[id] {
                for heading in &source.analysis.headings {
                    if declaration.heading_path.contains(&heading.span.start) {
                        headings
                            .entry(heading.text.trim())
                            .or_default()
                            .insert(entity);
                    }
                }
            }
        }
        let mut qualified = BTreeMap::new();
        for (text, entities) in headings {
            if entities.len() != 1 {
                continue;
            }
            let Some(offset) = name_offset(excerpt, text) else {
                continue;
            };
            let span = citation.start + offset..citation.start + offset + text.len();
            let between = if span.end <= mention.start {
                span.end..mention.start
            } else if mention.end <= span.start {
                mention.end..span.start
            } else {
                continue;
            };
            // Only admit an inline form that can be read as a qualified
            // name. A section label elsewhere in the excerpt can be incidental.
            if between.is_empty()
                || between.len() > 12
                || !source.analysis.source.get(between).is_some_and(|gap| {
                    gap.chars()
                        .all(|ch| matches!(ch, ' ' | '\t' | ':' | '/' | '-' | '(' | '[' | '·'))
                })
            {
                continue;
            }
            for id in ids {
                if self
                    .entity_for(*id)
                    .is_some_and(|entity| entities.contains(&entity))
                {
                    qualified.insert(*id, span.clone());
                }
            }
        }
        let entities: BTreeSet<_> = qualified
            .keys()
            .filter_map(|id| self.entity_for(*id))
            .collect();
        if entities.len() == 1 {
            qualified
        } else {
            BTreeMap::new()
        }
    }

    pub(super) fn review_occurrence(&self, id: DeclarationId) -> Option<&DeclarationOccurrence> {
        self.declarations
            .get(&id)?
            .iter()
            .max_by_key(|declaration| {
                (
                    !declaration.aliases.is_empty(),
                    declaration.source_span.len(),
                )
            })
    }

    pub(super) fn unique_identity(&self, ids: &BTreeSet<DeclarationId>) -> Option<EntityId> {
        let mut mapped = ids.iter().map(|id| self.entity_for(*id));
        let first = mapped.next()??;
        mapped.all(|entity| entity == Some(first)).then_some(first)
    }

    pub(super) fn entity_for(&self, id: DeclarationId) -> Option<EntityId> {
        self.by_declaration.get(&id).copied()
    }

    pub(super) fn owners(&self, proposal: &EntityProposal, start: usize) -> Option<Vec<EntityId>> {
        if proposal.invalid {
            return None;
        }
        let locate = |locator: &EntityLocator| self.entity_for(self.locate(locator, start)?);
        let declaration = proposal.declaration.as_ref().map(|entry| &entry.primary);
        if proposal
            .references
            .iter()
            .filter(|reference| reference.same_entity)
            .any(|reference| {
                let left = declaration.and_then(locate);
                left.is_none() || left != reference.target.as_ref().and_then(locate)
            })
        {
            return None;
        }
        let owners = proposal
            .owners
            .iter()
            .chain(declaration)
            .map(locate)
            .collect::<Option<BTreeSet<_>>>()?;
        Some(owners.into_iter().collect())
    }

    pub(super) fn references(
        &self,
        candidates: &[AssertionCandidate],
        starts: &[usize],
        source: &RegistrySource<'_, '_>,
    ) -> Vec<ReferenceHypothesis> {
        let mut results = Vec::new();
        for candidate in candidates {
            let Some(start) = source_window_index(&candidate.id)
                .and_then(|i| starts.get(i))
                .copied()
            else {
                continue;
            };
            for (fact_index, fact) in candidate.facts.iter().enumerate() {
                let citation = source
                    .fact_citation(fact, start)
                    .and_then(|span| source.citation(span));
                for reference in &fact.entity.references {
                    let mention = reference
                        .mention
                        .absolute(start)
                        .and_then(|span| source.name_span(&span))
                        .filter(|mention| {
                            citation.as_ref().is_some_and(|span| {
                                span.start <= mention.start && mention.end <= span.end
                            })
                        });
                    let target = mention
                        .as_ref()
                        .and_then(|_| self.locate(reference.target.as_ref()?, start));
                    let retrieved_declarations: BTreeSet<_> = if mention.is_some() {
                        self.declarations_named(
                            reference
                                .target_name
                                .as_deref()
                                .unwrap_or(&reference.mention.name),
                        )
                        .collect()
                    } else {
                        BTreeSet::new()
                    };
                    let evidence = (|| {
                        if !reference.same_entity
                            || fact.entity.invalid
                            || fact.entity.invalid_reference
                        {
                            return None;
                        }
                        let from =
                            self.locate(&fact.entity.declaration.as_ref()?.primary, start)?;
                        // A distant equivalence requires a separately identified
                        // target. The referring declaration itself is insufficient.
                        let (to, distant_target_mention) = if let Some(to) = target {
                            (to, None)
                        } else {
                            let name = reference.target_name.as_deref()?;
                            if name == reference.mention.name {
                                return None;
                            }
                            let excerpt = citation.clone()?;
                            let at = excerpt.start
                                + name_offset(source.analysis.source.get(excerpt)?, name)?;
                            let candidates = retrieved_declarations
                                .iter()
                                .copied()
                                .filter(|id| *id != from)
                                .collect();
                            self.unique_identity(&candidates)?;
                            (*candidates.first()?, Some(at..at + name.len()))
                        };
                        (from != to).then_some(EquivalenceEvidence {
                            from,
                            to,
                            citation: citation.clone()?,
                            mention: mention.clone()?,
                            distant_target_mention,
                        })
                    })();
                    results.push(ReferenceHypothesis {
                        candidate: candidate.id.clone(),
                        fact_index,
                        citation: citation.clone(),
                        relation: reference.relation.clone(),
                        mention_name: reference.mention.name.clone(),
                        retrieved_declarations,
                        mention,
                        target_declaration: target,
                        target_entity: target.and_then(|id| self.entity_for(id)),
                        target_proposal: reference.target.clone(),
                        target_name: reference.target_name.clone(),
                        unbound_target_segment: reference.unbound_target_segment.clone(),
                        same_entity: reference.same_entity,
                        evidence,
                    });
                }
            }
        }
        results
    }

    /// Multiple proposals for one mention can refer to homonyms. Keep the
    /// hypotheses in the report and do not ask the verifier to choose a target.
    pub(super) fn equivalence_candidates(
        references: &[ReferenceHypothesis],
    ) -> Vec<EquivalenceEvidence> {
        let mut per_mention = BTreeMap::<_, Vec<&EquivalenceEvidence>>::new();
        for evidence in references
            .iter()
            .filter_map(|reference| reference.evidence.as_ref())
        {
            let existing = per_mention
                .entry((evidence.from, evidence.mention.start))
                .or_default();
            if !existing.contains(&evidence) {
                existing.push(evidence);
            }
        }
        per_mention
            .into_values()
            .filter_map(|evidence| {
                let first = evidence[0];
                if evidence.iter().any(|candidate| candidate.to != first.to) {
                    return None;
                }
                // Choose the most complete staged excerpt for this same occurrence.
                evidence
                    .into_iter()
                    .max_by_key(|item| (item.citation.len(), item.citation.start))
                    .cloned()
            })
            .collect()
    }

    /// Confirmed equivalences are symmetric and transitive. If a connected
    /// component also contains a withheld equivalence, retain its occurrences
    /// as separate candidates and withhold their applicability.
    pub(super) fn resolve_identities(&mut self, reviews: &[EquivalenceReview]) {
        let mut neighbors = BTreeMap::<_, Vec<_>>::new();
        for review in reviews
            .iter()
            .filter(|review| review.supporting_quote.is_some())
        {
            let EquivalenceEvidence { from, to, .. } = review.evidence;
            neighbors.entry(from).or_default().push(to);
            neighbors.entry(to).or_default().push(from);
        }
        self.by_declaration.clear();
        self.entities.clear();
        self.conflicting_equivalences.clear();
        for &first in self.declarations.keys() {
            if self.by_declaration.contains_key(&first)
                || self.conflicting_declarations.contains(&first)
            {
                continue;
            }
            let id = EntityId(first.0);
            let mut queue = vec![first];
            let mut declarations = BTreeSet::new();
            while let Some(next) = queue.pop() {
                if !self.conflicting_declarations.contains(&next)
                    && declarations.insert(next)
                    && let Some(adjacent) = neighbors.get(&next)
                {
                    queue.extend(adjacent);
                }
            }
            self.by_declaration
                .extend(declarations.iter().map(|&declaration| (declaration, id)));
            self.entities.insert(
                id,
                Entity {
                    declarations: declarations.into_iter().collect(),
                },
            );
        }
        let conflicts: BTreeSet<_> = reviews
            .iter()
            .filter(|review| review.supporting_quote.is_none())
            .filter_map(|review| {
                let id = self.entity_for(review.evidence.from)?;
                (self.entity_for(review.evidence.to) == Some(id)).then_some(id)
            })
            .collect();
        for id in conflicts {
            if let Some(entity) = self.entities.remove(&id) {
                for declaration in entity.declarations {
                    self.by_declaration.remove(&declaration);
                    self.conflicting_equivalences.insert(declaration);
                }
            }
        }
    }
}

pub(super) fn name_offsets<'a>(text: &'a str, name: &'a str) -> impl Iterator<Item = usize> + 'a {
    let valid = !name.is_empty() && name.trim() == name && !name.chars().any(char::is_control);
    overlapping_match_offsets(text, name).filter(move |&at| {
        let (before, tail) = text.split_at(at);
        let after = &tail[name.len()..];
        let word = |ch: char| ch.is_alphanumeric() || ch == '_';
        valid
            && !(before.chars().next_back().is_some_and(word) && name.starts_with(word)
                || after.starts_with(word) && name.ends_with(word))
    })
}

/// Locate an exact, uniquely identifiable spelling inside a numbered segment.
pub(super) fn name_offset(text: &str, name: &str) -> Option<usize> {
    let mut matches = name_offsets(text, name);
    let start = matches.next()?;
    matches.next().is_none().then_some(start)
}

/// Bind an identifier selected by catalogue review to a whole cell or a
/// separately written leading label in a combined label/description cell.
pub(super) fn catalogue_name_offset(text: &str, name: &str) -> Option<usize> {
    let trimmed = text.trim_start();
    let rest = trimmed.strip_prefix(name)?;
    (!name.is_empty()
        && name.trim() == name
        && !name.chars().any(char::is_control)
        && (rest.is_empty() || rest.starts_with(char::is_whitespace)))
    .then_some(text.len() - trimmed.len())
}

#[cfg(test)]
#[path = "../../../tests/workflows/entity_registry_test.rs"]
mod tests;
