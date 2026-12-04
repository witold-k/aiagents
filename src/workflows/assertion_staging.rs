// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Source-positioned assertion and entity proposals from the numbered exchange.

use serde::{Deserialize, Serialize};

use super::entity_registry::{
    DeclarationProposal, EntityLocator, EntityProposal, ReferenceProposal, name_offset,
};
use crate::utils::stringutils::overlapping_match_offsets;

/// Optional scope proposed by the extraction model. An omitted scope leaves
/// ownership open for document-wide resolution.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum AssertionScope {
    #[default]
    Unspecified,
    Document,
    Infrastructure,
    #[serde(alias = "entity-specific")]
    Entity,
    Invalid,
}

impl AssertionScope {
    pub(super) fn is_unspecified(&self) -> bool {
        *self == Self::Unspecified
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct AssertionCandidate {
    /// Stable within a collection; never derived from a suggested filename.
    pub id: String,
    /// Original, potentially free-form model/source label; not an identity.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub proposed_name: String,
    #[serde(default, skip_serializing_if = "AssertionScope::is_unspecified")]
    pub scope: AssertionScope,
    /// Source-attributed assertions pending semantic review.
    pub facts: Vec<CandidateFact>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct CandidateFact {
    pub statement: String,
    pub segment_id: String,
    pub evidence_quote: Option<String>,
    /// Exact byte position in the original source chunk; None in legacy checkpoints.
    #[serde(default)]
    pub source_byte_offset: Option<usize>,
    /// A recovery window matched multiple parent positions; never guess.
    #[serde(default)]
    pub source_locator_ambiguous: bool,
    /// Unique exact statement position in the parent chunk, if available.
    /// Diagnostic only; never substitutes for segment evidence or identity.
    #[serde(default)]
    pub statement_byte_offset: Option<usize>,
    #[serde(default, skip_serializing_if = "EntityProposal::is_empty")]
    pub entity: EntityProposal,
}

/// Locate a statement exactly once in the model-visible window and convert
/// to the parent chunk's coordinate system. Repeated or paraphrased statements
/// have no statement-specific locator.
fn unique_statement_in_parent(
    source: &str,
    statement: &str,
    parent_start: Option<usize>,
) -> Option<usize> {
    if statement.is_empty() {
        return None;
    }
    let parent_start = parent_start?;
    let mut matches = overlapping_match_offsets(source, statement);
    let at = matches.next()?;
    matches
        .next()
        .is_none()
        .then(|| parent_start.checked_add(at))
        .flatten()
}

#[cfg(test)]
#[path = "../../tests/workflows/assertion_staging_unique_statement_test.rs"]
mod unique_statement_in_parent_tests;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WindowAssertions<'a> {
    #[serde(borrow)]
    facts: Vec<&'a serde_json::value::RawValue>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WindowAssertion<'a> {
    statement: String,
    segment_id: String,
    #[serde(borrow)]
    scope: Option<&'a serde_json::value::RawValue>,
    #[serde(borrow)]
    declaration: Option<&'a serde_json::value::RawValue>,
    #[serde(borrow)]
    owners: Option<&'a serde_json::value::RawValue>,
    #[serde(borrow)]
    owner_mentions: Option<&'a serde_json::value::RawValue>,
    #[serde(borrow)]
    aliases: Option<&'a serde_json::value::RawValue>,
    #[serde(borrow)]
    references: Option<&'a serde_json::value::RawValue>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeclarationFields {
    name: String,
    category: String,
    #[serde(default)]
    aliases: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OwnerFields {
    segment_id: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReferenceFields {
    segment_id: Option<String>,
    target_name: Option<String>,
    name: String,
    relation: String,
    #[serde(default)]
    same_entity: bool,
}

pub(super) type StagedAssertions = Result<(Vec<AssertionCandidate>, usize), String>;

/// Recover valid siblings from a complete envelope. Only evidence from the
/// numbered window can enter staging. Scope neither supplies evidence nor
/// influences whether a valid locator can be staged.
pub(super) fn stage_window_assertions(
    response: &str,
    parent: &str,
    range: std::ops::Range<usize>,
    id_prefix: &str,
    offset: usize,
) -> StagedAssertions {
    let response = crate::utils::stringutils::strip_code_fences(response.trim());
    let response = response.trim();
    if !response.starts_with('{') {
        return Err("Assertion response must be a JSON object".into());
    }
    let envelope: WindowAssertions<'_> = serde_json::from_str(response)
        .map_err(|err| format!("Invalid assertion response: {err}"))?;
    let source = &parent[range.clone()];
    let segments = super::evidence_segments(source);
    let by_id: std::collections::HashMap<_, _> = segments
        .iter()
        .map(|segment| (segment.id.as_str(), segment))
        .collect();
    let mut candidates = Vec::new();
    let mut rejected = 0;
    for (index, value) in envelope.facts.into_iter().enumerate() {
        let stage = || -> Result<_, String> {
            if !value.get().starts_with('{') {
                return Err("Assertion entry must be a JSON object".into());
            }
            let entry: WindowAssertion<'_> = serde_json::from_str(value.get())
                .map_err(|err| format!("Invalid assertion fields: {err}"))?;
            let statement = entry.statement.trim();
            if statement.is_empty() || statement.chars().count() > 4_000 {
                return Err("Empty or oversized assertion".into());
            }
            let segment = by_id
                .get(entry.segment_id.as_str())
                .ok_or_else(|| format!("Unknown segment locator {:?}", entry.segment_id))?;
            let locate = |segment_id: &str, name: String| {
                let evidence = by_id.get(segment_id)?;
                let relative = name_offset(&evidence.text, &name)?;
                Some(EntityLocator {
                    name,
                    offset: range.start + evidence.byte_offset + relative,
                })
            };
            let scope = entry.scope.map_or(AssertionScope::Unspecified, |raw| {
                serde_json::from_str(raw.get()).unwrap_or(AssertionScope::Invalid)
            });
            let mut entity = EntityProposal::default();
            let adjacent_aliases = entry.aliases.map_or_else(
                || Ok(Vec::<String>::new()),
                |raw| serde_json::from_str(raw.get()),
            );
            if let Some(raw) = entry.declaration {
                let proposal = (|| {
                    let fields: DeclarationFields = serde_json::from_str(raw.get()).ok()?;
                    let primary = locate(&entry.segment_id, fields.name)?;
                    let category = fields.category.trim();
                    if category.is_empty() || category.chars().any(char::is_control) {
                        return None;
                    }
                    let mut aliases = fields.aliases;
                    aliases.sort_unstable();
                    aliases.dedup();
                    let aliases_valid = adjacent_aliases.is_ok_and(|mut other| {
                        other.sort_unstable();
                        other.dedup();
                        if aliases.is_empty() {
                            aliases = other;
                            return true;
                        }
                        other.is_empty() || other == aliases
                    });
                    let aliases = if aliases_valid {
                        aliases
                            .into_iter()
                            .map(|name| {
                                (name != primary.name)
                                    .then(|| locate(&entry.segment_id, name))
                                    .flatten()
                            })
                            .collect::<Option<Vec<_>>>()
                    } else {
                        None
                    };
                    entity.invalid |= aliases.is_none();
                    Some(DeclarationProposal {
                        primary,
                        category: category.to_owned(),
                        aliases: aliases.unwrap_or_default(),
                    })
                })();
                entity.invalid |= proposal.is_none();
                entity.declaration = proposal;
            } else {
                entity.invalid |= !adjacent_aliases.is_ok_and(|aliases| aliases.is_empty());
            }
            if let Some(raw) = entry.owners {
                let owners = (|| {
                    let owners: Vec<OwnerFields> = serde_json::from_str(raw.get()).ok()?;
                    owners
                        .into_iter()
                        .map(|owner| locate(&owner.segment_id, owner.name))
                        .collect::<Option<Vec<_>>>()
                })();
                match owners {
                    Some(mut owners) if !owners.is_empty() => {
                        owners.sort_unstable();
                        owners.dedup();
                        entity.owners = owners;
                    }
                    _ => entity.invalid = true,
                }
            }
            if let Some(raw) = entry.owner_mentions {
                let mentions = (|| {
                    let names: Vec<String> = serde_json::from_str(raw.get()).ok()?;
                    if names.is_empty() || !entity.owners.is_empty() || entity.declaration.is_some()
                    {
                        return None;
                    }
                    names
                        .into_iter()
                        .map(|name| locate(&entry.segment_id, name))
                        .collect::<Option<Vec<_>>>()
                })();
                match mentions {
                    Some(mut mentions) => {
                        mentions.sort_unstable();
                        mentions.dedup();
                        entity.owner_mentions = mentions;
                    }
                    None => entity.invalid = true,
                }
            }
            if let Some(raw) = entry.references {
                if let Ok(references) = serde_json::from_str::<Vec<ReferenceFields>>(raw.get()) {
                    for reference in references {
                        // A source mention can request document-wide retrieval.
                        let mention = locate(&entry.segment_id, reference.name.clone());
                        let valid_target_name = reference.target_name.as_ref().is_none_or(|name| {
                            !name.is_empty()
                                && name.trim() == name
                                && !name.chars().any(char::is_control)
                        });
                        let target = reference.segment_id.as_ref().and_then(|segment| {
                            locate(
                                segment,
                                reference.target_name.clone().unwrap_or(reference.name),
                            )
                            .filter(|target| mention.as_ref() != Some(target))
                        });
                        let unbound_target_segment =
                            reference.segment_id.filter(|_| target.is_none());
                        let same_entity = reference.same_entity
                            || (reference.relation == "same_entity"
                                && entity.declaration.is_some());
                        let relation = reference.relation.trim();
                        entity.invalid_reference |= unbound_target_segment.is_some();
                        if let Some(mention) = mention
                            && valid_target_name
                            && (!same_entity || unbound_target_segment.is_none())
                            && !relation.is_empty()
                            && !relation.chars().any(char::is_control)
                        {
                            entity.references.push(ReferenceProposal {
                                target,
                                target_name: reference.target_name,
                                unbound_target_segment,
                                mention,
                                relation: relation.to_owned(),
                                same_entity,
                            });
                        } else {
                            entity.invalid_reference = true;
                        }
                    }
                } else {
                    entity.invalid_reference = true;
                }
            }
            Ok(AssertionCandidate {
                id: format!("{id_prefix}{}", offset + candidates.len()),
                proposed_name: String::new(),
                scope,
                facts: vec![CandidateFact {
                    statement: statement.to_owned(),
                    segment_id: entry.segment_id,
                    evidence_quote: Some(segment.text.clone()),
                    source_byte_offset: Some(range.start + segment.byte_offset),
                    source_locator_ambiguous: false,
                    entity,
                    statement_byte_offset: unique_statement_in_parent(
                        source,
                        statement,
                        Some(range.start),
                    ),
                }],
            })
        };
        match stage() {
            Ok(candidate) => candidates.push(candidate),
            Err(reason) => {
                rejected += 1;
                println!(
                    "## [CHUNKED] REJECT ASSERTION {id_prefix} byte {} entry {index}: {reason}",
                    range.start
                );
            }
        }
    }
    Ok((candidates, rejected))
}

/// Candidate IDs carry the parent window for all stored evidence offsets.
pub(super) fn source_window_index(id: &str) -> Option<usize> {
    let suffix = id.strip_prefix("coverage-").unwrap_or(id);
    let rest = suffix.strip_prefix("window-")?;
    let (window, _) = rest.split_once("-candidate-")?;
    window.parse().ok()
}

#[cfg(test)]
#[path = "../../tests/workflows/assertion_staging_test.rs"]
mod tests;
