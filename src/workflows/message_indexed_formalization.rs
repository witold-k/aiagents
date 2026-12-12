// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Focused interpretation of numbered key families with explicitly open domains.

use super::*;
use crate::workflows::message_semantics::IndexDomain;

const INTERPRET: &str = r#"Extract the outgoing payload of the selected declaration. The supplied indexed_patterns maps each exact literal prefix to the smallest displayed numeric index. Verify this structure against the original rows. Include a group for EACH source-supported prefix, with its exact spelling, first index, value type and evidence. An open index domain requires operative prose describing no upper bound. Add EVERY required positional field before the indexed keys, in wire order, restarting at index 0. Keep exact case and every explicitly listed wire value. If another slot, conditional layout, upper bound, or required value type remains uncertain, return null.
Return JSON with keys positions (array), groups (array), cardinality_evidence (array of excerpt numbers). Each position object has index (integer), value, unit (string or null), evidence (array of excerpt numbers). Each group instead has prefix (string) and minimum_index (integer), plus value, unit and evidence. The value object has kind logical_integer, logical_decimal, or logical_text, or kind canonical_enumeration and values (array of exact strings). Each indexed group is optional, with at most one value per unsigned decimal index. Derive fields from the actual original excerpts and use their given numbers."#;
const VERIFY: &str = r#"Independently verify all of the proposed indexed payload contract against the numbered excerpts. In particular verify exact value domains for the positional and indexed fields, the ordering and number of mandatory positions, the exact case of prefixes, the lower numeric index and explicit lack of an upper limit, and the optionality of the indexed values. Distinguish a pattern from a finite list and reject inferred entries that would require example-only evidence. The declared frame syntax has positional fields before key/value fields. Reject an omitted layout, required slot, applicable ordering or conditional constraint. Constraints involving agreement with another message or a runtime configuration are outside this frame scope. Return exactly {"entailed":true} or {"entailed":false}."#;

const RECONCILE: &str = r#"Compare every earlier typed fact to the proposed complete payload, including any concrete indexed keys replaced by a general pattern, using the numbered original clauses. Return {"entailed":true} only if the cited current definition specifically supports each change, excludes the old incompatible interpretation, and preserves all old supported restrictions, including units and defaults. Missing or competing evidence requires {"entailed":false}. Do not prefer a proposal for convenience."#;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Position {
    index: usize,
    value: ValueType,
    unit: Option<String>,
    evidence: BTreeSet<usize>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Group {
    prefix: String,
    minimum_index: u64,
    value: ValueType,
    unit: Option<String>,
    evidence: BTreeSet<usize>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    positions: Vec<Position>,
    groups: Vec<Group>,
    cardinality_evidence: BTreeSet<usize>,
}

pub(in super::super) struct Offer<'a, 'doc> {
    base: &'a super::Offer<'doc>,
    selected: BTreeSet<String>,
    patterns: BTreeMap<String, u64>,
    context: String,
}

impl<'a, 'doc> Offer<'a, 'doc> {
    pub(super) fn new(base: &'a super::Offer<'doc>, prior: &Review) -> Option<Self> {
        let subject = base.subject();
        if prior
            .records
            .contains_key(&format!("{subject}:payload_alternatives"))
            || prior.records.values().any(|record| {
                matches!(
                    record.finding.supported_fact(),
                    Some(Fact::Parameter {
                        binding: Binding::IndexedKey { .. },
                        ..
                    })
                )
            })
        {
            return None;
        }
        let operative = prior.records.get(&format!("{subject}:operative"))?;
        let selected = base
            .occurrences
            .iter()
            .filter(|(anchor, _)| operative.evidence.contains(*anchor))
            .flat_map(|(_, spans)| spans.iter().cloned())
            .collect::<BTreeSet<_>>();
        let patterns = open_patterns(
            selected
                .iter()
                .map(|id| &base.source[base.excerpts[id].clone()]),
        );
        if patterns.is_empty() {
            return None;
        }
        let context = format!(
            "{}\n{}",
            serde_json::json!({"indexed_patterns": patterns}),
            base.context(Some(&selected))
        );
        (context.len() <= 16_000).then(|| Self {
            base,
            selected,
            patterns,
            context: crate::utils::stringutils::mask_embedded_data_uris(&context),
        })
    }

    pub(in super::super) fn fingerprint(&self, prior: &Review) -> String {
        extraction_fingerprint(
            &self.context,
            &[
                INTERPRET,
                VERIFY,
                RECONCILE,
                &serde_json::json!(prior.records).to_string(),
            ],
        )
    }

    pub(in super::super) fn interpret(
        &self,
        prior: &Review,
        llm: &LlmCall<'_>,
    ) -> Result<Option<Review>, LlmCallResult> {
        let request = |prompt, context, max_tokens, review| match llm.run_semantic_text_step(
            prompt,
            context,
            llm.max_tokens().min(max_tokens),
            review,
        ) {
            Err(LlmCallResult::BlankTextCompletion) => Ok(String::new()),
            result => result,
        };
        let answer = request(INTERPRET, &self.context, 900, false)?;
        let Ok(proposal) = serde_json::from_str::<Proposal>(&strip_code_fences(&answer)) else {
            return Ok(None);
        };
        let Some(candidate) = self.admit(prior, &proposal) else {
            return Ok(None);
        };
        let input = format!(
            "{}\n{}",
            self.context,
            serde_json::json!({"proposal": proposal})
        );
        let accepted = |answer: String| {
            serde_json::from_str::<Entailment>(&strip_code_fences(&answer))
                .is_ok_and(|decision| decision.entailed)
        };
        if !accepted(request(VERIFY, &input, 96, true)?) {
            return Ok(None);
        }
        let changes: Vec<_> = prior
            .records
            .iter()
            .filter_map(|(id, previous)| {
                previous.finding.supported_fact()?;
                let current = candidate.records.get(id);
                (Some(previous) != current).then(|| {
                    serde_json::json!({
                        "previous": previous.finding,
                        "current": current.map(|record| &record.finding),
                    })
                })
            })
            .collect();
        if !changes.is_empty() {
            let input = format!(
                "{input}\n{}",
                serde_json::json!({"superseded_parameters": changes})
            );
            if !accepted(request(RECONCILE, &input, 96, true)?) {
                return Ok(None);
            }
        }
        Ok(Some(candidate))
    }

    fn admit(&self, prior: &Review, proposal: &Proposal) -> Option<Review> {
        let indexed: BTreeMap<_, _> = proposal
            .groups
            .iter()
            .map(|group| (group.prefix.clone(), group.minimum_index))
            .collect();
        if indexed != self.patterns
            || indexed.len() != proposal.groups.len()
            || !proposal
                .positions
                .iter()
                .map(|field| field.index)
                .eq(0..proposal.positions.len())
        {
            return None;
        }
        let ordered = self.base.ordered();
        let bind = |proof: &BTreeSet<usize>| {
            if proof.is_empty() {
                return None;
            }
            proof
                .iter()
                .map(|index| {
                    let (id, _) = ordered.get(index.checked_sub(1)?)?;
                    self.selected.contains(*id).then(|| (*id).to_owned())
                })
                .collect::<Option<BTreeSet<_>>>()
        };
        let subject = self.base.subject();
        let operative = format!("{subject}:operative");
        let mut candidate = prior.clone();
        let requires = BTreeSet::from([subject.clone(), operative.clone()]);
        let mut field = |id,
                         binding: Binding,
                         value: &ValueType,
                         unit,
                         presence,
                         evidence: &BTreeSet<usize>| {
            if !matches!(
                value,
                ValueType::CanonicalEnumeration { .. }
                    | ValueType::LogicalInteger {}
                    | ValueType::LogicalDecimal {}
                    | ValueType::LogicalText {}
            ) {
                return None;
            }
            let fact = Fact::Parameter {
                message: subject.clone(),
                binding: binding.clone(),
                value: value.clone(),
                presence,
                unit,
                default: None,
            };
            let existing = candidate.records.iter().find_map(|(id, record)| {
                let prior = record.finding.supported_fact()?;
                matches!(prior, Fact::Parameter { binding: previous, .. } if previous == &binding)
                    .then_some((id, prior, record))
            });
            let id = match existing {
                Some((_, previous, _)) if previous == &fact => return Some(()),
                Some((id, _, record))
                    if matches!(record.finding, Finding::ModelSupported { .. }) =>
                {
                    id.clone()
                }
                Some(_) => return None,
                None => id,
            };
            candidate.records.insert(
                id,
                Record {
                    evidence: bind(evidence)?,
                    requires: requires.clone(),
                    finding: Finding::ModelSupported { fact },
                },
            );
            Some(())
        };
        for position in &proposal.positions {
            field(
                format!("{subject}:indexed_layout:position:{}", position.index),
                Binding::Position {
                    index: position.index,
                },
                &position.value,
                position.unit.clone(),
                Presence::Required {},
                &position.evidence,
            )?;
        }
        for group in &proposal.groups {
            let proof = bind(&group.evidence)?;
            if open_patterns(
                proof
                    .iter()
                    .map(|id| &self.base.source[self.base.excerpts[id].clone()]),
            )
            .get(&group.prefix)
                != Some(&group.minimum_index)
            {
                return None;
            }
            field(
                format!("{subject}:indexed_layout:key:{}", group.prefix),
                Binding::IndexedKey {
                    prefix: group.prefix.clone(),
                    separator: "=".into(),
                    domain: IndexDomain {
                        minimum: group.minimum_index,
                        maximum: None,
                    },
                },
                &group.value,
                group.unit.clone(),
                Presence::Optional {},
                &group.evidence,
            )?;
        }
        // A verified pattern replaces the fixed examples for that same binding.
        // Reconciliation reviews every removed supported record before admission.
        candidate.records.retain(|_, record| {
            let Some(Fact::Parameter {
                binding: Binding::Key { name, .. },
                ..
            }) = record.finding.supported_fact()
            else {
                return true;
            };
            !proposal.groups.iter().any(|group| {
                name.strip_prefix(&group.prefix).is_some_and(|suffix| {
                    IndexDomain {
                        minimum: group.minimum_index,
                        maximum: None,
                    }
                    .contains(suffix)
                })
            })
        });
        let count = format!("{subject}:cardinality");
        candidate.records.insert(
            count.clone(),
            Record {
                evidence: bind(&proposal.cardinality_evidence)?,
                requires,
                finding: Finding::ModelSupported {
                    fact: Fact::OpenCardinality {
                        message: subject.clone(),
                        minimum: proposal.positions.len(),
                    },
                },
            },
        );
        let (cardinality, parameters, evidence) = payload_parts(&candidate.records)?;
        if cardinality != count
            || parameters.len() != proposal.groups.len() + proposal.positions.len()
        {
            return None;
        }
        let fact = Fact::PayloadContract {
            message: subject.clone(),
            parameters,
            cardinality,
        };
        let mut requires = fact.dependencies();
        requires.insert(operative);
        candidate.records.insert(
            format!("{subject}:payload_contract"),
            Record {
                evidence,
                requires,
                finding: Finding::ModelSupported { fact },
            },
        );
        candidate
            .records
            .remove(&format!("{subject}:payload_issue"));
        validate_records(&candidate.records, |id| self.base.excerpts.contains_key(id)).ok()?;
        Some(candidate)
    }
}

/// Lexically retrieve repeated adjacent decimal suffixes followed by an ellipsis.
/// The semantic review determines whether the source defines an open group.
pub(in super::super) fn open_patterns<'a>(
    quotes: impl Iterator<Item = &'a str>,
) -> BTreeMap<String, u64> {
    let mut result = BTreeMap::new();
    for quote in quotes.filter(|quote| quote.contains("...") || quote.contains('…')) {
        let mut observed = BTreeMap::<&str, BTreeSet<u64>>::new();
        for (at, _) in quote.match_indices('=') {
            let Some(token) = quote[..at]
                .rsplit(|ch: char| !ch.is_ascii_alphanumeric() && !matches!(ch, '_' | '-' | '.'))
                .next()
            else {
                continue;
            };
            let prefix = token.trim_end_matches(|ch: char| ch.is_ascii_digit());
            if prefix
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphabetic)
                && let Ok(index) = token[prefix.len()..].parse()
            {
                observed.entry(prefix).or_default().insert(index);
            }
        }
        for (prefix, indexes) in observed {
            if let Some(&first) = indexes.first()
                && first
                    .checked_add(1)
                    .is_some_and(|second| indexes.contains(&second))
            {
                result
                    .entry(prefix.to_owned())
                    .and_modify(|previous| *previous = first.min(*previous))
                    .or_insert(first);
            }
        }
    }
    result
}

pub(super) fn exact_binding(base: &super::Offer<'_>, record: &Record) -> bool {
    let Some(Fact::Parameter {
        binding:
            Binding::IndexedKey {
                prefix,
                separator,
                domain,
            },
        ..
    }) = record.finding.supported_fact()
    else {
        return true;
    };
    separator == "="
        && open_patterns(
            record
                .evidence
                .iter()
                .filter_map(|id| base.excerpts.get(id).map(|span| &base.source[span.clone()])),
        )
        .get(prefix)
            == Some(&domain.minimum)
}

#[cfg(test)]
#[path = "../../tests/workflows/message_indexed_formalization_test.rs"]
mod tests;
