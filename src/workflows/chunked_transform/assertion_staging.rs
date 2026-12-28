// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Source-positioned assertion and entity proposals from the numbered exchange.

use serde::{Deserialize, Serialize};

use super::entity_registry::{
    DeclarationProposal, EntityLocator, EntityProposal, ReferenceProposal, name_offsets,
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
#[path = "../../../tests/workflows/assertion_staging_unique_statement_test.rs"]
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
    #[serde(borrow, default, deserialize_with = "present_raw")]
    scope: Option<&'a serde_json::value::RawValue>,
    #[serde(borrow, default, deserialize_with = "present_raw")]
    declaration: Option<&'a serde_json::value::RawValue>,
    #[serde(borrow, default, deserialize_with = "present_raw")]
    owners: Option<&'a serde_json::value::RawValue>,
    #[serde(borrow, default, deserialize_with = "present_raw")]
    owner_mentions: Option<&'a serde_json::value::RawValue>,
    #[serde(borrow, default, deserialize_with = "present_raw")]
    aliases: Option<&'a serde_json::value::RawValue>,
    #[serde(borrow, default, deserialize_with = "present_raw")]
    references: Option<&'a serde_json::value::RawValue>,
}

pub(super) fn present_raw<'de, D>(
    deserializer: D,
) -> Result<Option<&'de serde_json::value::RawValue>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Deserialize::deserialize(deserializer).map(Some)
}

/// Model-supplied metadata. The strings contain JSON values, including values
/// that do not match the exchange schema. This record never supplies facts to
/// the registry. The original citation and occurrence ID live on the assertion.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(super) struct OriginalProposal {
    #[serde(skip_serializing_if = "Option::is_none")]
    scope: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    declaration: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    owners: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    owner_mentions: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    aliases: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    references: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<ProposalIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(super) struct ProposalIssue {
    pub field: ProposalField,
    pub reason: ProposalRejection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ProposalField {
    Scope,
    Declaration,
    Aliases,
    Owners,
    OwnerMentions,
    References,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ProposalRejection {
    InvalidFields,
    UnknownSegment,
    NameAbsent,
    AmbiguousName,
    ConflictingProposals,
}

impl OriginalProposal {
    pub(super) fn permits_shared_scope_review(
        &self,
        has_grounded_owner: impl Fn(&str) -> bool,
    ) -> bool {
        let names = self.proposed_owner_names();
        self.aliases.is_none()
            && names.len() <= 1
            && names.iter().all(|name| !has_grounded_owner(name))
            && !self.has_equivalence_proposal(|_| true)
    }

    pub(super) fn has_equivalence_proposal(
        &self,
        include_mention: impl Fn(Option<&str>) -> bool,
    ) -> bool {
        self.references
            .as_deref()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
            .is_some_and(|value| {
                let proposes = |reference: &serde_json::Value| {
                    let is_equivalence = reference
                        .get("same_entity")
                        .and_then(serde_json::Value::as_bool)
                        == Some(true)
                        || reference
                            .get("relation")
                            .and_then(serde_json::Value::as_str)
                            == Some("same_entity");
                    is_equivalence
                        && include_mention(
                            reference.get("name").and_then(serde_json::Value::as_str),
                        )
                };
                value
                    .as_array()
                    .map_or_else(|| proposes(&value), |items| items.iter().any(proposes))
            })
    }

    /// These are search hints only. Every name requires an independently
    /// positioned mention and a registered source declaration before review.
    pub(super) fn proposed_owner_names(&self) -> std::collections::BTreeSet<String> {
        fn objects(raw: Option<&str>) -> impl Iterator<Item = serde_json::Value> {
            raw.and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
                .into_iter()
                .flat_map(|value| match value {
                    serde_json::Value::Array(items) => items,
                    value => vec![value],
                })
        }
        objects(self.declaration.as_deref())
            .chain(objects(self.owners.as_deref()))
            .filter_map(|value| value.get("name")?.as_str().map(str::to_owned))
            .chain(
                objects(self.owner_mentions.as_deref())
                    .filter_map(|value| value.as_str().map(str::to_owned)),
            )
            .collect()
    }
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

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct StagingRejection {
    request_prefix: String,
    window: std::ops::Range<usize>,
    response_entry: usize,
    proposed_segment: Option<String>,
    pub reason: StagingRejectionReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum StagingRejectionReason {
    EntryIsNotObject,
    MalformedEntry,
    EmptyOrOversizedStatement,
    UnknownEvidenceSegment,
}

pub(super) type StagedAssertions = Result<(Vec<AssertionCandidate>, Vec<StagingRejection>), String>;

/// Extract only a search location from a rejected entry. Deserializing
/// into a JSON object here would overwrite earlier duplicate fields.
fn recovery_locator(raw: &str) -> Option<String> {
    use serde::de::{Error, IgnoredAny, MapAccess, Visitor};

    struct Locator;
    impl<'de> Visitor<'de> for Locator {
        type Value = Option<String>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("an assertion object with an unambiguous segment ID")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut locator = None;
            while let Some(key) = map.next_key::<String>()? {
                if key == "segment_id" {
                    let id = map.next_value::<String>()?;
                    if locator.as_ref().is_some_and(|previous| previous != &id) {
                        return Err(Error::custom("conflicting segment IDs"));
                    }
                    locator = Some(id);
                } else {
                    map.next_value::<IgnoredAny>()?;
                }
            }
            Ok(locator)
        }
    }

    serde::Deserializer::deserialize_map(&mut serde_json::Deserializer::from_str(raw), Locator)
        .ok()
        .flatten()
}

/// A malformed interpretation can still identify a real source segment.
pub(super) fn schema_recovery_segments(
    window: &str,
    rejected: &[StagingRejection],
) -> Vec<super::EvidenceSegment> {
    let ids = rejected
        .iter()
        .filter(|entry| entry.reason == StagingRejectionReason::MalformedEntry)
        .filter_map(|entry| entry.proposed_segment.as_deref())
        .collect::<std::collections::BTreeSet<_>>();
    if ids.is_empty() {
        return Vec::new();
    }
    super::evidence_segments(window)
        .into_iter()
        .filter(|segment| ids.contains(segment.id.as_str()))
        .take(8)
        .collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceQuote {
    segment_id: String,
    statement: String,
}

/// Restage only literal text from the indicated segment. Earlier rejected
/// ownership, applicability and semantic qualifications never enter this path.
pub(super) fn recover_verbatim(
    response: &str,
    segments: &[super::EvidenceSegment],
    found: &[AssertionCandidate],
) -> Option<String> {
    let response = crate::utils::stringutils::strip_code_fences(response.trim());
    let selection: WindowAssertions<'_> = serde_json::from_str(response.trim()).ok()?;
    let quoted: Vec<SourceQuote> = selection
        .facts
        .into_iter()
        .take(24)
        .filter_map(|raw| serde_json::from_str(raw.get()).ok())
        .collect();
    let mut existing = found
        .iter()
        .flat_map(|candidate| &candidate.facts)
        .map(|fact| (fact.segment_id.as_str(), fact.statement.as_str()))
        .collect::<std::collections::BTreeSet<_>>();
    let facts = quoted
        .iter()
        .filter_map(|entry| {
            let quote = entry.statement.trim();
            if quote.is_empty()
                || !segments
                    .iter()
                    .any(|segment| segment.id == entry.segment_id && segment.text.contains(quote))
                || !existing.insert((&entry.segment_id, quote))
            {
                return None;
            }
            Some(serde_json::json!({"segment_id":entry.segment_id,"statement":quote}))
        })
        .collect::<Vec<_>>();
    Some(serde_json::json!({"facts":facts}).to_string())
}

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
    let mut rejected = Vec::new();
    use StagingRejectionReason as StageReject;
    for (index, value) in envelope.facts.into_iter().enumerate() {
        let mut proposed_segment = None;
        let mut stage = || -> Result<_, (StagingRejectionReason, String)> {
            if !value.get().starts_with('{') {
                return Err((
                    StageReject::EntryIsNotObject,
                    "Assertion entry must be a JSON object".into(),
                ));
            }
            let entry: WindowAssertion<'_> = serde_json::from_str(value.get()).map_err(|err| {
                proposed_segment = recovery_locator(value.get());
                (
                    StageReject::MalformedEntry,
                    format!("Invalid assertion fields: {err}"),
                )
            })?;
            proposed_segment = Some(entry.segment_id.clone());
            let statement = entry.statement.trim();
            if statement.is_empty() || statement.chars().count() > 4_000 {
                return Err((
                    StageReject::EmptyOrOversizedStatement,
                    "Empty or oversized assertion".into(),
                ));
            }
            let segment = by_id.get(entry.segment_id.as_str()).ok_or_else(|| {
                (
                    StageReject::UnknownEvidenceSegment,
                    format!("Unknown segment locator {:?}", entry.segment_id),
                )
            })?;
            let retain = |raw: &serde_json::value::RawValue| raw.get().to_owned();
            let mut original = OriginalProposal {
                scope: entry.scope.map(retain),
                declaration: entry.declaration.map(retain),
                owners: entry.owners.map(retain),
                owner_mentions: entry.owner_mentions.map(retain),
                aliases: entry.aliases.map(retain),
                references: entry.references.map(retain),
                issues: Vec::new(),
            };
            use ProposalField as Field;
            use ProposalRejection as Reject;
            let mut issues = Vec::new();
            let mut locate = |field, segment_id: &str, name: String| {
                let result = (|| {
                    let evidence = by_id.get(segment_id).ok_or(Reject::UnknownSegment)?;
                    let mut matches = name_offsets(&evidence.text, &name);
                    let relative = matches.next().ok_or(Reject::NameAbsent)?;
                    if matches.next().is_some() {
                        return Err(Reject::AmbiguousName);
                    }
                    drop(matches);
                    Ok(EntityLocator {
                        name,
                        offset: range.start + evidence.byte_offset + relative,
                    })
                })();
                result
                    .map_err(|reason| issues.push(ProposalIssue { field, reason }))
                    .ok()
            };
            let scope = entry.scope.map_or(AssertionScope::Unspecified, |raw| {
                serde_json::from_str(raw.get()).unwrap_or(AssertionScope::Invalid)
            });
            let mut entity = EntityProposal::default();
            let mut invalid_fields = Vec::new();
            if scope == AssertionScope::Invalid {
                invalid_fields.push(Field::Scope);
            }
            let adjacent_aliases = entry.aliases.map_or_else(
                || Ok(Vec::<String>::new()),
                |raw| serde_json::from_str(raw.get()),
            );
            if let Some(raw) = entry.declaration {
                let proposal = (|| {
                    let fields: DeclarationFields = serde_json::from_str(raw.get()).ok()?;
                    let primary = locate(Field::Declaration, &entry.segment_id, fields.name)?;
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
                                    .then(|| locate(Field::Aliases, &entry.segment_id, name))
                                    .flatten()
                            })
                            .collect::<Option<Vec<_>>>()
                    } else {
                        None
                    };
                    if aliases.is_none() {
                        invalid_fields.push(Field::Aliases);
                        entity.invalid = true;
                    }
                    Some(DeclarationProposal {
                        primary,
                        category: category.to_owned(),
                        aliases: aliases.unwrap_or_default(),
                    })
                })();
                if proposal.is_none() {
                    invalid_fields.push(Field::Declaration);
                    entity.invalid = true;
                }
                entity.declaration = proposal;
            } else {
                if !adjacent_aliases.is_ok_and(|aliases| aliases.is_empty()) {
                    invalid_fields.push(Field::Aliases);
                    entity.invalid = true;
                }
            }
            if let Some(raw) = entry.owners {
                let owners = (|| {
                    let owners: Vec<OwnerFields> = serde_json::from_str(raw.get()).ok()?;
                    owners
                        .into_iter()
                        .map(|owner| locate(Field::Owners, &owner.segment_id, owner.name))
                        .collect::<Option<Vec<_>>>()
                })();
                match owners {
                    Some(mut owners) if !owners.is_empty() => {
                        owners.sort_unstable();
                        owners.dedup();
                        entity.owners = owners;
                    }
                    _ => {
                        invalid_fields.push(Field::Owners);
                        entity.invalid = true;
                    }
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
                        .map(|name| locate(Field::OwnerMentions, &entry.segment_id, name))
                        .collect::<Option<Vec<_>>>()
                })();
                match mentions {
                    Some(mut mentions) => {
                        mentions.sort_unstable();
                        mentions.dedup();
                        entity.owner_mentions = mentions;
                    }
                    None => {
                        invalid_fields.push(Field::OwnerMentions);
                        entity.invalid = true;
                    }
                }
            }
            if let Some(raw) = entry.references {
                if let Ok(references) =
                    serde_json::from_str::<Vec<&serde_json::value::RawValue>>(raw.get())
                {
                    for reference in references {
                        let Ok(reference) =
                            serde_json::from_str::<ReferenceFields>(reference.get())
                        else {
                            entity.invalid_reference = true;
                            continue;
                        };
                        // A source mention can request document-wide retrieval.
                        let mention =
                            locate(Field::References, &entry.segment_id, reference.name.clone());
                        let valid_target_name = reference.target_name.as_ref().is_none_or(|name| {
                            !name.is_empty()
                                && name.trim() == name
                                && !name.chars().any(char::is_control)
                        });
                        let target = reference.segment_id.as_ref().and_then(|segment| {
                            locate(
                                Field::References,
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
            if entity.invalid_reference
                && !issues.iter().any(|issue| issue.field == Field::References)
            {
                invalid_fields.push(Field::References);
            }
            for field in invalid_fields {
                if !issues.iter().any(|issue| issue.field == field) {
                    let reason = if field == Field::OwnerMentions
                        && (!entity.owners.is_empty() || entity.declaration.is_some())
                    {
                        Reject::ConflictingProposals
                    } else {
                        Reject::InvalidFields
                    };
                    issues.push(ProposalIssue { field, reason });
                }
            }
            original.issues = issues;
            if original != OriginalProposal::default() {
                entity.original = Some(original);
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
            Err((kind, reason)) => {
                rejected.push(StagingRejection {
                    request_prefix: id_prefix.to_owned(),
                    window: range.clone(),
                    response_entry: index,
                    proposed_segment,
                    reason: kind,
                });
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
#[path = "../../../tests/workflows/assertion_staging_test.rs"]
mod tests;
