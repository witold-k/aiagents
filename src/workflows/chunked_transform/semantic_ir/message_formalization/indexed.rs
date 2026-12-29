// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Focused interpretation of numbered key families with explicitly open domains.

use super::*;
use crate::workflows::message_semantics::IndexDomain;

const INTERPRET: &str = r#"Extract the outgoing payload of the selected declaration. The supplied indexed_patterns maps each exact literal prefix to the smallest displayed numeric index. Verify this structure against the original rows. Include a group for EACH source-supported prefix, with its exact spelling, first index, value type and evidence. An open index domain requires operative prose describing no upper bound. Add exactly mandatory_position_count_hint required positional fields before the indexed keys, in wire order, restarting at index 0. A position describes an on-wire parameter, never a table column, selector, description, or count label. Keep exact case and every explicitly listed wire value. If another slot, conditional layout, upper bound, or required value type remains uncertain, return null.
Return JSON with keys positions (array), groups (array), cardinality_evidence (array of excerpt numbers). Each position object has index (integer), value, unit (string or null), evidence (array of excerpt numbers). Each group instead has prefix (string) and minimum_index (integer), plus value, unit and evidence. The value object has kind logical_integer, logical_decimal, or logical_text, or kind canonical_enumeration and values (array of exact strings). Each indexed group is optional, with at most one value per unsigned decimal index. Derive fields from the actual original excerpts and use their given numbers."#;
const RECOVER_PROPOSAL: &str = r#"Reconstruct only the malformed indexed-payload response. Return one JSON object with exactly three keys: positions, groups, cardinality_evidence. A primary entry is {"index":0,"value":{"kind":"logical_integer"},"unit":null,"evidence":[1]}. A group entry is {"prefix":"sensor","minimum_index":2,"value":{"kind":"canonical_enumeration","values":["A","B"]},"unit":null,"evidence":[1]}. Use original excerpt numbers, literal prefixes and domains. These example values illustrate the response format and provide no evidence. Other permitted value kinds are logical_decimal and logical_text. If any material fact is unresolved, return null."#;
const VERIFY: &str = r#"Independently verify all of the proposed indexed payload contract against the numbered excerpts. In particular verify exact value domains for the positional and indexed fields, the ordering and number of mandatory positions, the exact case of prefixes, the lower numeric index and explicit lack of an upper limit, and the optionality of the indexed values. Distinguish a pattern from a finite list and reject inferred entries that would require example-only evidence. The declared frame syntax has positional fields before key/value fields. Reject an omitted layout, required slot, applicable ordering or conditional constraint. Constraints involving agreement with another message or a runtime configuration are outside this frame scope. Return exactly {"entailed":true} or {"entailed":false}."#;

const VERIFY_LAYOUT: &str = r#"Independently verify the proposed shape only. Does the original definition require the proposed number of positional fields in the given order, followed by exactly these optional indexed key families with their exact prefixes and numeric lower bounds and no stated finite upper bound? Require explicit support for all slots, bounds and optionality. Do not review value types or cross-message runtime rules. Reply exactly {"entailed":true} or {"entailed":false}."#;
const VERIFY_DOMAINS: &str = r#"Independently verify only the exact domain and units of each proposed value, for both the mandatory positions and the optional indexed keys. Additional instances of a field may use the same domain when the source explicitly describes them as additional values of that very field. Reject names or literals taken solely from examples or from an unrelated command. Do not review counts, indexes, framing, or the execution policy. Reply exactly {"entailed":true} or {"entailed":false}."#;
const VERIFY_FRAGMENT: &str = r#"Independently review this one parameter in the current outgoing declaration. Check its exact binding, type, value domain, unit and presence. For an indexed binding, require original evidence for the exact prefix and first index, an explicitly open upper bound, and the applicability of the value domain to the whole family. For a primary position, require original evidence for its position and required presence. A locally confirmed parameter does not settle overall layout or exhaustiveness. Reply exactly {"entailed":true} or {"entailed":false}."#;
const VERIFY_ASSEMBLY: &str = r#"Independently review the assembly of these previously supported primary and indexed parameters into a complete outgoing payload. Check the original required count, positions, optional groups, boundaries and every applicable alternative or condition. Reject an omitted field or any wire-level incompatibility. Existing individual domains and units need not be re-extracted. A relationship that constrains runtime configuration does not by itself change the wire layout. Reply exactly {"entailed":true} or {"entailed":false}."#;
const RECONCILE: &str = r#"Compare every earlier typed fact to the proposed complete payload, including any concrete indexed keys replaced by a general pattern, using the numbered original clauses. Return {"entailed":true} only if the cited current definition specifically supports each change, excludes the old incompatible interpretation, and preserves all old supported restrictions, including units and defaults. Missing or competing evidence requires {"entailed":false}. Do not prefer a proposal for convenience."#;
const RECONCILE_POSITION: &str = "Check only the contested positional field against its original definition. Distinguish the required primary count and type from optional additional indexed fields. Does the source establish the revised field presence and domain and exclude the earlier optional or unrestricted interpretation, with no loss of any source-supported unit, default, or qualification? Reply 1 if the revised interpretation is established, 2 if the earlier interpretation remains possible or the source is unclear.";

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

pub(in super::super) const MEMBER_REVIEW: &str = r#"Adjudicate one previously accepted literal key against the proposed indexed declaration. Read both original sets of numbered citations. Check exact member ownership, index, domain, unit, required or optional presence, fixed values, omission default and conditional exceptions. Return {"decision":"covered","member_evidence":[1],"family_evidence":[2]} only if the earlier discrepancy is an illustrative instance or an incorrect extraction and the normative declaration establishes the general rule for this exact index. Cite original excerpts for both claims. For an operative exception return {"decision":"special_case"} and for insufficient or contradictory evidence return {"decision":"unresolved"}."#;

pub(in super::super) const MEMBER_CITATIONS: &str = r#"Adjudicate one previously accepted literal key against the proposed indexed declaration. Read the original member and family excerpts. Check exact ownership, index, domain, unit, required or optional presence, fixed values, omission default and conditional exceptions. Return a JSON object with decision "covered" and two arrays: member_evidence drawn from member_citations, and family_evidence drawn from family_citations. Choose supporting excerpt numbers separately for each claim. Coverage requires the operative rule to apply to this particular member and explicitly accounts for any discrepancy in earlier facts. If there is a specific exception return {"decision":"special_case"}. If either claim lacks adequate evidence return {"decision":"unresolved"}."#;

pub(in super::super) const MEMBER_CITATION_GRAMMAR: &str = r#"
root ::= ws "{" ws "\"decision\"" ws ":" ws (covered | "\"special_case\"" | "\"unresolved\"") ws "}" ws
covered ::= "\"covered\"" ws "," ws "\"member_evidence\"" ws ":" ws citations ws "," ws "\"family_evidence\"" ws ":" ws citations
citations ::= "[" ws number (ws "," ws number)* ws "]"
number ::= [1-9] [0-9]*
ws ::= [ \t\r\n]*
"#;

pub(in super::super) const INCOMPLETE_MEMBER_JSON: &str = "invalid_indexed_member_json_after_retry";

struct MemberCheck {
    context: String,
    original: BTreeSet<usize>,
    family: BTreeSet<usize>,
}

pub(in super::super) struct FamilyDraft {
    candidate: Review,
    context: String,
    conflicts: Vec<MemberCheck>,
}

/// A named parameter can be the operand of a different rule. Its numeric
/// family does not identify that particular member for the dependent rule.
pub(in super::super) fn external_member_reference<'a>(
    records: &'a BTreeMap<String, Record>,
    prior: &Review,
    candidate: &Review,
) -> Option<(&'a str, &'a str)> {
    let removed: BTreeSet<_> = prior.records.iter().filter_map(|(id, record)| {
        if candidate.records.contains_key(id) {
            return None;
        }
        let Fact::Parameter { binding: Binding::Key { name, separator }, message, .. } = record.finding.supported_fact()? else {
            return None;
        };
        candidate.records.values().any(|r| matches!(r.finding.supported_fact(),
            Some(Fact::Parameter { message: owner, binding: Binding::IndexedKey{prefix, separator: delimiter, domain}, .. })
            if owner == message && separator == delimiter && name.strip_prefix(prefix).is_some_and(|s| domain.contains(s))
        )).then_some(id.as_str())
    }).collect();
    records
        .iter()
        .filter(|(id, _)| !prior.records.contains_key(*id))
        .find_map(|(id, record)| {
            let member = record
                .requires
                .iter()
                .find(|r| removed.contains(r.as_str()))?;
            Some((id.as_str(), member.as_str()))
        })
}

impl FamilyDraft {
    pub(in super::super) fn has_external_dependents(
        &self,
        records: &BTreeMap<String, Record>,
        prior: &Review,
    ) -> bool {
        external_member_reference(records, prior, &self.candidate).is_some()
    }

    pub(in super::super) fn reconcile<E>(
        self,
        mut review: impl FnMut(&str) -> Result<String, E>,
    ) -> Result<Result<(Review, String), &'static str>, E> {
        #[derive(Deserialize)]
        #[serde(tag = "decision", rename_all = "snake_case", deny_unknown_fields)]
        enum Decision {
            Covered {
                member_evidence: BTreeSet<usize>,
                family_evidence: BTreeSet<usize>,
            },
            SpecialCase,
            Unresolved,
        }
        for conflict in self.conflicts {
            let classify = |raw: &str| match parse_stage_response::<Decision>(raw) {
                Ok(Decision::Covered {
                    member_evidence,
                    family_evidence,
                }) if !member_evidence.is_empty()
                    && member_evidence.is_subset(&conflict.original)
                    && !family_evidence.is_empty()
                    && family_evidence.is_subset(&conflict.family) =>
                {
                    Ok(())
                }
                Ok(Decision::Covered { .. }) => Err("invalid_indexed_member_citation"),
                Ok(Decision::SpecialCase) => Err("operative_indexed_member_exception"),
                Ok(Decision::Unresolved) => Err("unresolved_concrete_indexed_member"),
                Err(reason) => Err(reason),
            };
            let first = review(&conflict.context)?;
            let mut result = classify(&first);
            if matches!(
                result,
                Err("invalid_indexed_member_citation" | "invalid_response_schema" | "invalid_json")
            ) {
                let context = format!(
                    "{}\nThe previous response failed validation: {}. Re-evaluate the evidence. Use the actual member and family excerpt numbers, or return unresolved. Previous response: {}",
                    conflict.context,
                    result.unwrap_err(),
                    serde_json::json!(first)
                );
                result = classify(&review(&context)?);
                if result == Err("invalid_json") {
                    result = Err(INCOMPLETE_MEMBER_JSON);
                }
            }
            if let Err(reason) = result {
                return Ok(Err(reason));
            }
        }
        Ok(Ok((self.candidate, self.context)))
    }
}

pub(in super::super) struct Offer<'a, 'doc> {
    base: &'a super::Offer<'doc>,
    selected: BTreeSet<String>,
    patterns: BTreeMap<String, u64>,
    position_count: Option<usize>,
    context: String,
}

impl<'a, 'doc> Offer<'a, 'doc> {
    pub(super) fn new(base: &'a super::Offer<'doc>, prior: &Review) -> Option<Self> {
        let subject = base.subject();
        if prior
            .records
            .contains_key(&format!("{subject}:payload_alternatives"))
        {
            return None;
        }
        let selected = base.recovery_scope(prior);
        let patterns = open_patterns(
            selected
                .iter()
                .map(|id| &base.source[base.excerpts[id].clone()]),
        );
        if patterns.is_empty() {
            return None;
        }
        if let Some(Fact::PayloadContract { parameters, .. }) = prior
            .records
            .get(&format!("{subject}:payload_contract"))
            .and_then(|record| record.finding.supported_fact())
            && patterns.iter().all(|(prefix, &minimum)| {
                parameters.iter().any(|id| {
                    matches!(
                        prior.records.get(id).and_then(|record| record.finding.supported_fact()),
                        Some(Fact::Parameter {
                            binding: Binding::IndexedKey { prefix: known, separator, domain },
                            ..
                        }) if prefix == known && separator == "="
                            && domain.minimum == minimum && domain.maximum.is_none()
                    )
                })
            })
        {
            return None;
        }
        let quotes = selected
            .iter()
            .map(|id| &base.source[base.excerpts[id].clone()]);
        let position_count = minimum_count_hint(quotes);
        let context = format!(
            "{}\n{}",
            serde_json::json!({"indexed_patterns": patterns, "mandatory_position_count_hint": position_count}),
            base.context(Some(&selected))
        );
        (context.len() <= 16_000).then(|| Self {
            base,
            selected,
            patterns,
            position_count,
            context: crate::utils::stringutils::mask_embedded_data_uris(&context),
        })
    }

    pub(in super::super) fn fingerprint(&self, prior: &Review) -> String {
        extraction_fingerprint(
            &self.context,
            &[
                INTERPRET,
                RECOVER_PROPOSAL,
                VERIFY,
                VERIFY_LAYOUT,
                VERIFY_DOMAINS,
                VERIFY_FRAGMENT,
                VERIFY_ASSEMBLY,
                RECONCILE,
                RECONCILE_POSITION,
                &serde_json::json!(prior.records).to_string(),
                "indexed payload review with independent alternative after draft rejection",
            ],
        )
    }

    pub(in super::super) fn interpret(
        &self,
        prior: &Review,
        llm: &LlmCall<'_>,
        issues: &mut Vec<String>,
    ) -> Result<Option<Review>, LlmCallResult> {
        self.interpret_with(prior, issues, |prompt, context, max_tokens, review| {
            let answer = if prompt == RECONCILE_POSITION {
                llm.evidence_review(|| llm.run_text_choice_step(prompt, context, 2))
            } else {
                llm.run_semantic_text_step(
                    prompt,
                    context,
                    llm.max_tokens().min(max_tokens),
                    review,
                )
            };
            match answer {
                Err(LlmCallResult::BlankTextCompletion) => Ok(String::new()),
                result => result,
            }
        })
    }

    fn interpret_with<E>(
        &self,
        prior: &Review,
        issues: &mut Vec<String>,
        mut request: impl FnMut(&str, &str, u32, bool) -> Result<String, E>,
    ) -> Result<Option<Review>, E> {
        let drafts = [
            self.draft_from_prior(prior),
            self.draft_from_enum(),
            self.draft_from_numbered_families(),
        ];
        let mut rejected = Vec::<Review>::new();
        for mut draft in drafts.into_iter().flatten() {
            self.attach_open_evidence(&mut draft);
            let Some(candidate) = self.admit(prior, &draft) else {
                continue;
            };
            if rejected
                .iter()
                .any(|review| review.records == candidate.records)
            {
                continue;
            }
            if self.verify(prior, &draft, &candidate, &mut request)? {
                return Ok(Some(candidate));
            }
            rejected.push(candidate);
            issues.push("indexed_draft_review_rejected".into());
        }
        let answer = request(INTERPRET, &self.context, 900, false)?;
        let mut proposal = match parse_stage_response::<Proposal>(&answer) {
            Ok(proposal) => proposal,
            Err(reason) => {
                issues.push(format!("indexed_proposal/1/{reason}"));
                if reason == "incomplete_response" {
                    return self.review_fragment(prior, &rejected, issues, &mut request);
                }
                let context = format!(
                    "{}\nNormal response failed validation: {reason}",
                    self.context
                );
                let recovered = request(RECOVER_PROPOSAL, &context, 900, false)?;
                match parse_stage_response::<Proposal>(&recovered) {
                    Ok(proposal) => proposal,
                    Err(reason) => {
                        issues.push(format!("indexed_proposal/2/{reason}"));
                        return self.review_fragment(prior, &rejected, issues, &mut request);
                    }
                }
            }
        };
        self.attach_open_evidence(&mut proposal);
        let Some(candidate) = self.admit(prior, &proposal) else {
            issues.push("indexed_proposal_does_not_bind".into());
            return self.review_fragment(prior, &rejected, issues, &mut request);
        };
        if rejected
            .iter()
            .any(|review| review.records == candidate.records)
        {
            issues.push("indexed_proposal_repeats_rejected_draft".into());
            return self.review_fragment(prior, &rejected, issues, &mut request);
        }
        if !self.verify(prior, &proposal, &candidate, &mut request)? {
            issues.push("indexed_proposal_review_rejected".into());
            rejected.push(candidate);
            return self.review_fragment(prior, &rejected, issues, &mut request);
        }
        Ok(Some(candidate))
    }

    fn review_fragment<E>(
        &self,
        prior: &Review,
        rejected: &[Review],
        issues: &mut Vec<String>,
        request: &mut impl FnMut(&str, &str, u32, bool) -> Result<String, E>,
    ) -> Result<Option<Review>, E> {
        let subject = self.base.subject();
        let operative = format!("{subject}:operative");
        let mut seen = BTreeSet::new();
        let mut available = rejected
            .iter()
            .flat_map(|review| &review.records)
            .filter(|(id, record)| {
                !prior.records.contains_key(*id)
                    && matches!(
                        record.finding.supported_fact(),
                        Some(Fact::Parameter {
                            binding: Binding::Position { .. } | Binding::IndexedKey { .. },
                            ..
                        })
                    )
            })
            .collect::<Vec<_>>();
        // Prefer a whole family over an isolated position.
        available.sort_by_key(|(id, record)| {
            (
                !matches!(
                    record.finding.supported_fact(),
                    Some(Fact::Parameter {
                        binding: Binding::IndexedKey { .. },
                        ..
                    })
                ),
                *id,
            )
        });
        for (id, field) in available {
            if seen.len() >= 12 {
                break;
            }
            if !seen.insert(serde_json::json!([id, field]).to_string()) {
                continue;
            }
            let original = &prior.records[&operative].evidence;
            let selected = field.evidence.union(original).cloned().collect();
            let context = format!(
                "{}\nProposed single parameter: {}",
                self.base.context(Some(&selected)),
                serde_json::json!(field)
            );
            let answer = request(VERIFY_FRAGMENT, &context, 96, true)?;
            if !parse_stage_response::<Entailment>(&answer).is_ok_and(|verdict| verdict.entailed) {
                continue;
            }
            if let Some(partial) = self.with_fragment(prior, id, field) {
                issues.push("indexed_parameter_fragment_independently_reviewed".into());
                return Ok(Some(partial));
            }
        }
        Ok(None)
    }

    fn with_fragment(&self, prior: &Review, id: &str, field: &Record) -> Option<Review> {
        let subject = self.base.subject();
        let contract = format!("{subject}:payload_contract");
        if prior.records.contains_key(id)
            || prior
                .records
                .get(&contract)
                .is_some_and(|record| record.finding.is_reviewed())
        {
            return None;
        }
        let mut partial = prior.clone();
        partial.records.insert(id.to_owned(), field.clone());
        if partial.records.remove(&contract).is_some() {
            record_issue(
                &mut partial.records,
                &subject,
                "payload",
                "A source-backed indexed parameter reopens outgoing payload coverage",
            );
        }
        validate_records(&partial.records, |id| self.base.excerpts.contains_key(id)).ok()?;
        Some(partial)
    }

    /// Keep a family eligible even when no complete draft could bind the other
    /// families or the primary positional fields.
    pub(in super::super) fn family_bindings(&self, prior: &Review) -> Vec<(String, String)> {
        let mut bindings = Vec::new();
        for (prefix, minimum) in &self.patterns {
            let open = self.open_evidence(prefix);
            let established = prior.records.values().any(|record| matches!(
                record.finding.supported_fact(), Some(Fact::Parameter { binding: Binding::IndexedKey { prefix: known, .. }, .. }) if known == prefix
            ));
            if open.is_empty() || established {
                continue;
            }
            let shape = serde_json::json!({
                "prefix":prefix,"separator":"=","minimum_index":minimum,"maximum_index":null,
                "presence":"optional", "open_domain_passages":open
            });
            bindings.push((
                prefix.clone(),
                format!("{}\nProposed family binding: {shape}", self.context),
            ));
        }
        bindings
    }

    /// Independent review material for a rejected combined binding. Index
    /// spelling and starting index are checked against the declaration, and
    /// open extent and applicability against the clauses that describe them.
    pub(in super::super) fn binding_witnesses(&self, prefix: &str) -> Option<(String, String)> {
        let minimum = self.patterns.get(prefix)?;
        let open = self.open_evidence(prefix);
        if open.is_empty() {
            return None;
        }
        let mut keys = BTreeSet::new();
        let mut coverage = BTreeSet::new();
        for (i, (id, span)) in self.base.ordered().into_iter().enumerate() {
            if !self.selected.contains(id) {
                continue;
            }
            let quote = &self.base.source[span.clone()];
            // Example tokens can show spelling but cannot certify a lower bound.
            let operative = quote
                .split_once("Example:")
                .map_or(quote, |(before, _)| before);
            if indexed_assignments(operative).any(|(name, n)| name == prefix && n == *minimum) {
                keys.insert(id.to_owned());
            }
            if open.contains(&(i + 1)) {
                coverage.insert(id.to_owned());
            }
        }
        if keys.is_empty() {
            return None;
        }
        keys.extend(coverage.iter().cloned());
        let shape = serde_json::json!({"key_prefix":prefix,"separator":"=","first_index":minimum});
        let key = format!(
            "{}\nOperative key declarations: {}\nProposed key: {shape}",
            self.context,
            self.base.context(Some(&keys))
        );
        // Include all owned definition fragments in this second review. A
        // locally supported spelling must not hide a finite or special case.
        let scope = format!(
            "{}\n{}",
            self.base.context(Some(&self.selected)),
            serde_json::json!({
                "key":shape,"open_clauses":open,"proposal":{"optional":true,"upper_bound":null}
            })
        );
        Some((key, scope))
    }

    /// Reconsider a disputed lower bound only when the owned declaration
    /// actually prints a continuing sequence and the named configuration
    /// independently establishes the numbering of that same channel.
    pub(in super::super) fn configured_binding(
        &self,
        ir: &SemanticIr,
        relationships: &BTreeMap<String, Record>,
        prefix: &str,
    ) -> Option<String> {
        use crate::workflows::message_semantics::Relation;
        let first = *self.patterns.get(prefix)?;
        let second = first.checked_add(1)?;
        let subject = self.base.subject();
        let local = self
            .selected
            .iter()
            .filter(|id| {
                let quote = &self.base.source[self.base.excerpts[*id].clone()];
                let before = quote
                    .split_once("Example:")
                    .map_or(quote, |(before, _)| before);
                let mut keys = indexed_assignments(before)
                    .filter(|(p, _)| *p == prefix)
                    .map(|(_, n)| n);
                (before.contains("...") || before.contains('…'))
                    && keys.next() == Some(first)
                    && keys.next() == Some(second)
            })
            .cloned()
            .collect::<BTreeSet<_>>();
        if local.is_empty() {
            return None;
        }
        let mut peers = BTreeMap::new();
        for r in relationships.values() {
            let Finding::Structural {
                fact:
                    Fact::Relationship {
                        from,
                        to,
                        relation: Relation::UsesConfigurationOf,
                    },
            } = &r.finding
            else {
                continue;
            };
            if from != &subject {
                continue;
            }
            for field in ir.message_semantics.values() {
                let Some(Fact::Parameter {
                    message,
                    binding:
                        Binding::IndexedKey {
                            prefix: other,
                            separator,
                            domain,
                        },
                    ..
                }) = field.finding.supported_fact()
                else {
                    continue;
                };
                if message != to
                    || other != prefix
                    || separator != "="
                    || domain.minimum != first
                    || domain.maximum.is_some()
                {
                    continue;
                }
                let evidence = r.evidence.union(&field.evidence).collect::<BTreeSet<_>>();
                let quotes = ir
                    .graph
                    .nodes
                    .iter()
                    .filter_map(|node| {
                        let NodeData::Evidence { quote, .. } = &node.data else {
                            return None;
                        };
                        evidence.contains(&node.id).then(|| {
                            (
                                node.id.clone(),
                                crate::utils::stringutils::compact_embedded_data_uris(quote),
                            )
                        })
                    })
                    .collect::<BTreeMap<_, _>>();
                if quotes.len() == evidence.len() {
                    peers.insert(to, quotes);
                }
            }
        }
        if peers.len() != 1 {
            return None;
        }
        let context = format!(
            "{}\n{}",
            self.base.context(Some(&local)),
            serde_json::json!({
                "source_of_configuration_and_relationship":peers,"local_key_prefix":prefix,
                "first_additional_index":first,"local_open_declaration":self.open_evidence(prefix)
            })
        );
        (context.len() <= 20_000).then_some(context)
    }

    /// The whole-layout draft may have failed for an unrelated field. Its
    /// single-family domain can still be submitted for independent review.
    pub(in super::super) fn source_family_value(
        &self,
        prior: &Review,
        prefix: &str,
    ) -> Option<String> {
        let drafts = [self.draft_from_enum(), self.draft_from_numbered_families()];
        let mut groups = drafts
            .into_iter()
            .flatten()
            .flat_map(|draft| draft.groups)
            .filter(|group| group.prefix == prefix)
            .chain(self.prior_group(prior, prefix, *self.patterns.get(prefix)?));
        let mut candidate = groups.next()?;
        for next in groups {
            if next.value != candidate.value || next.unit != candidate.unit {
                return None;
            }
            candidate.evidence.extend(next.evidence);
        }
        Some(serde_json::json!({"value":candidate.value, "unit":candidate.unit, "evidence":candidate.evidence}).to_string())
    }

    fn concrete_members<'r>(
        &self,
        prior: &'r Review,
        prefix: &str,
    ) -> BTreeMap<&'r String, &'r Record> {
        prior.records.iter().filter(|(_,record)| {
            matches!(record.finding.supported_fact(),Some(Fact::Parameter { binding: Binding::Key { name, .. }, .. })
                if name.strip_prefix(prefix).is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())))
        }).collect()
    }

    pub(in super::super) fn family_value_context(&self, prior: &Review, prefix: &str) -> String {
        format!(
            "{}\nReview only the values of the exact key prefix {}. Earlier concrete members: {}",
            self.context,
            serde_json::json!(prefix),
            serde_json::json!(self.concrete_members(prior, prefix))
        )
    }

    /// A literal assignment alone cannot establish a closed domain. When
    /// that same literal is enumerated by the source and used on this exact
    /// key, a proposed domain which cannot express it needs adjudication.
    fn contradicts_declared_literal(&self, prefix: &str, proposed: &ValueType) -> bool {
        let Some(declaration) = self.draft_from_enum() else {
            return false;
        };
        let Some(ValueType::CanonicalEnumeration { values }) = declaration
            .groups
            .iter()
            .find(|group| group.prefix == prefix)
            .map(|g| &g.value)
        else {
            return false;
        };
        self.selected.iter().any(|id| {
            let quote = &self.base.source[self.base.excerpts[id].clone()];
            quote.match_indices('=').any(|(at, _)| {
                let Some(key) = assigned_key(quote, at) else {
                    return false;
                };
                if !key.strip_prefix(prefix).is_some_and(|suffix| {
                    !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
                }) {
                    return false;
                }
                let tail = &quote[at + 1..];
                let token = tail
                    .split(|ch: char| !ch.is_ascii_alphanumeric() && !matches!(ch, '_' | '-'))
                    .next()
                    .unwrap_or_default();
                if !values.contains(token) {
                    return false;
                }
                match proposed {
                    ValueType::CanonicalEnumeration { values: proposed } => {
                        !proposed.contains(token)
                    }
                    ValueType::LogicalInteger {}
                    | ValueType::LogicalDecimal {}
                    | ValueType::IntegerEnumeration { .. } => {
                        token.starts_with(|ch: char| ch.is_ascii_alphabetic())
                    }
                    _ => false,
                }
            })
        })
    }

    pub(in super::super) fn family_draft(
        &self,
        prior: &Review,
        prefix: &str,
        reply: &str,
    ) -> Result<FamilyDraft, &'static str> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Answer {
            value: ValueType,
            unit: Option<String>,
            evidence: BTreeSet<usize>,
        }
        let answer = parse_stage_response::<Answer>(reply)?;
        if answer.evidence.is_empty()
            || !matches!(
                answer.value,
                ValueType::CanonicalEnumeration { .. }
                    | ValueType::IntegerEnumeration { .. }
                    | ValueType::LogicalInteger {}
                    | ValueType::LogicalDecimal {}
                    | ValueType::LogicalText {}
            )
        {
            return Err("unsupported_family_value_domain");
        }
        let minimum = *self.patterns.get(prefix).ok_or("missing_indexed_binding")?;
        let domain = IndexDomain {
            minimum,
            maximum: None,
        };
        let ordered = self.base.ordered();
        let mut proof = self.open_evidence(prefix);
        if proof.is_empty() {
            return Err("missing_explicit_open_index_clause");
        }
        proof.extend(answer.evidence);
        proof.extend(
            ordered
                .iter()
                .enumerate()
                .filter(|(_, (id, span))| {
                    self.selected.contains(*id)
                        && indexed_assignments(&self.base.source[(**span).clone()])
                            .any(|(name, index)| name == prefix && index == minimum)
                })
                .map(|(index, _)| index + 1),
        );
        let mut evidence = proof
            .into_iter()
            .map(|number| {
                let (id, _) = ordered.get(number.checked_sub(1)?)?;
                self.selected.contains(*id).then(|| (*id).to_owned())
            })
            .collect::<Option<BTreeSet<_>>>()
            .ok_or("invalid_family_source_citation")?;
        let witnessed = |literal: &str| {
            evidence.iter().any(|id| {
                contains_token(&self.base.source[self.base.excerpts[id].clone()], literal)
            })
        };
        if answer.unit.as_deref().is_some_and(|unit| !witnessed(unit))
            || match &answer.value {
                ValueType::CanonicalEnumeration { values } => {
                    values.iter().any(|value| !witnessed(value))
                }
                ValueType::IntegerEnumeration { values } => {
                    values.iter().any(|value| !witnessed(&value.to_string()))
                }
                _ => false,
            }
        {
            return Err("unwitnessed_indexed_value_qualification");
        }
        if self.contradicts_declared_literal(prefix, &answer.value) {
            return Err("indexed_value_conflicts_with_declared_literals");
        }
        let subject = self.base.subject();
        let mut revised = prior.clone();
        let concrete = self.concrete_members(prior, prefix);
        let mut conflicts = Vec::new();
        let mut requires = BTreeSet::from([subject.clone(), format!("{subject}:operative")]);
        let family_numbers: BTreeSet<_> = ordered
            .iter()
            .enumerate()
            .filter(|(_, (id, _))| evidence.contains(*id))
            .map(|(index, _)| index + 1)
            .collect();
        let mut owned = self.selected.clone();
        if let Some(record) = prior.records.get(&format!("{subject}:operative")) {
            for anchor in &record.evidence {
                if let Some(occurrence) = self.base.occurrences.get(anchor) {
                    owned.extend(occurrence.iter().cloned());
                }
            }
        }
        for (id, field) in &concrete {
            let Finding::ModelSupported {
                fact:
                    Fact::Parameter {
                        message,
                        binding: Binding::Key { name, separator },
                        value,
                        unit,
                        presence,
                        default,
                    },
            } = &field.finding
            else {
                return Err("indexed_member_assurance_or_binding_conflict");
            };
            if message != &subject
                || separator != "="
                || !name
                    .strip_prefix(prefix)
                    .is_some_and(|suffix| domain.contains(suffix))
            {
                return Err("indexed_member_outside_declared_binding");
            }
            if field.evidence.is_empty() || !field.evidence.is_subset(&owned) {
                return Err("indexed_member_evidence_outside_operative_definition");
            }
            if value != &answer.value
                || unit != &answer.unit
                || !matches!(presence, Presence::Optional {})
                || default.is_some()
                || !field.evidence.is_subset(&self.selected)
            {
                let original = ordered
                    .iter()
                    .enumerate()
                    .filter(|(_, (id, _))| field.evidence.contains(*id))
                    .map(|(index, _)| index + 1)
                    .collect::<BTreeSet<_>>();
                let passages = evidence.union(&field.evidence).cloned().collect();
                let context = format!(
                    "{}\n{}",
                    self.base.context(Some(&passages)),
                    serde_json::json!({
                        "original_member":field,"member_citations":original,"family_citations":family_numbers,
                        "family":{"prefix":prefix,"separator":"=","minimum":minimum,"maximum":null,
                            "domain":answer.value,"unit":answer.unit,"optional":true,"default":null},
                    })
                );
                conflicts.push(MemberCheck {
                    context,
                    original,
                    family: family_numbers.clone(),
                });
            }
            evidence.extend(field.evidence.iter().cloned());
            requires.extend(field.requires.iter().cloned());
            revised.records.remove(*id);
        }
        let id = format!("{subject}:indexed_layout:key:{prefix}");
        let record = Record {
            requires,
            evidence,
            finding: Finding::ModelSupported {
                fact: Fact::Parameter {
                    message: subject,
                    binding: Binding::IndexedKey {
                        prefix: prefix.into(),
                        separator: "=".into(),
                        domain,
                    },
                    presence: Presence::Optional {},
                    default: None,
                    unit: answer.unit,
                    value: answer.value,
                },
            },
        };
        let candidate = self
            .with_fragment(&revised, &id, &record)
            .ok_or("incompatible_family_fragment")?;
        let context = format!(
            "{}\nProposed single family: {}\nExact cited passages:\n{}",
            self.family_value_context(prior, prefix),
            serde_json::json!(record),
            self.base.context(Some(&record.evidence))
        );
        Ok(FamilyDraft {
            candidate,
            context,
            conflicts,
        })
    }

    fn attach_open_evidence(&self, proposal: &mut Proposal) {
        for group in &mut proposal.groups {
            let open = self.open_evidence(&group.prefix);
            if open.is_empty() {
                continue;
            }
            group.evidence.extend(open);
            group.evidence.extend(
                self.base
                    .ordered()
                    .into_iter()
                    .enumerate()
                    .filter(|(_, (id, span))| {
                        self.selected.contains(*id)
                            && indexed_assignments(&self.base.source[(**span).clone()])
                                .any(|(prefix, _)| prefix == group.prefix)
                    })
                    .map(|(index, _)| index + 1),
            );
        }
    }

    fn verify<E>(
        &self,
        prior: &Review,
        proposal: &Proposal,
        candidate: &Review,
        request: &mut impl FnMut(&str, &str, u32, bool) -> Result<String, E>,
    ) -> Result<bool, E> {
        let input = format!(
            "{}\n{}",
            self.context,
            serde_json::json!({"proposal": proposal})
        );
        let accepted = |answer: String| {
            serde_json::from_str::<Entailment>(&strip_code_fences(&answer))
                .is_ok_and(|decision| decision.entailed)
        };
        let assembled = match candidate
            .records
            .get(&format!("{}:payload_contract", self.base.subject()))
            .and_then(|record| record.finding.supported_fact())
        {
            Some(Fact::PayloadContract { parameters, .. }) => parameters.iter().all(|id| {
                prior
                    .records
                    .get(id)
                    .is_some_and(|earlier| Some(earlier) == candidate.records.get(id))
            }),
            _ => false,
        };
        let supported = if assembled {
            accepted(request(VERIFY_ASSEMBLY, &input, 96, true)?)
        } else {
            accepted(request(VERIFY, &input, 96, true)?)
                || (accepted(request(VERIFY_LAYOUT, &input, 96, true)?)
                    && accepted(request(VERIFY_DOMAINS, &input, 96, true)?))
        };
        if !supported {
            return Ok(false);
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
            let position_only = prior
                .records
                .iter()
                .filter(|(id, record)| {
                    record.finding.supported_fact().is_some()
                        && candidate.records.get(*id) != Some(*record)
                })
                .all(|(id, previous)| {
                    matches!(
                        previous.finding.supported_fact(),
                        Some(Fact::Parameter {
                            binding: Binding::Position { .. },
                            ..
                        })
                    ) && candidate.records.contains_key(id)
                });
            let reconciled = if position_only {
                request(RECONCILE_POSITION, &input, 2, true)?.trim() == "1"
            } else {
                accepted(request(RECONCILE, &input, 96, true)?)
            };
            if !reconciled {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn excerpt_indices(&self, predicate: impl Fn(&str, &str) -> bool) -> BTreeSet<usize> {
        self.base
            .ordered()
            .iter()
            .enumerate()
            .filter(|(_, (id, span))| {
                self.selected.contains(*id) && predicate(id, &self.base.source[(**span).clone()])
            })
            .map(|(index, _)| index + 1)
            .collect::<BTreeSet<_>>()
    }

    fn prior_group(&self, prior: &Review, prefix: &str, minimum_index: u64) -> Option<Group> {
        if let Some((record, value, unit)) = prior.records.values().find_map(|record| {
            let Fact::Parameter {
                binding:
                    Binding::IndexedKey {
                        prefix: known,
                        separator,
                        domain,
                    },
                presence: Presence::Optional {},
                default: None,
                value,
                unit,
                ..
            } = record.finding.supported_fact()?
            else {
                return None;
            };
            (known == prefix
                && separator == "="
                && domain.minimum == minimum_index
                && domain.maximum.is_none())
            .then_some((record, value, unit))
        }) {
            let evidence = self.excerpt_indices(|evidence, _| record.evidence.contains(evidence));
            if !evidence.is_empty() {
                return Some(Group {
                    prefix: prefix.to_owned(),
                    minimum_index,
                    value: value.clone(),
                    unit: unit.clone(),
                    evidence,
                });
            }
        }
        let domain = IndexDomain {
            minimum: minimum_index,
            maximum: None,
        };
        let matching: Vec<_> = prior
            .records
            .values()
            .filter_map(|record| {
                let Fact::Parameter {
                    binding: Binding::Key { name, .. },
                    value,
                    unit,
                    ..
                } = record.finding.supported_fact()?
                else {
                    return None;
                };
                name.strip_prefix(prefix)
                    .filter(|suffix| domain.contains(suffix))?;
                Some((record, value, unit))
            })
            .collect();
        let (_, value, unit) = matching.first()?;
        if matching.len() < 2
            || !matching
                .iter()
                .all(|(_, other, other_unit)| other == value && other_unit == unit)
        {
            return None;
        }
        let evidence = self.excerpt_indices(|id, quote| {
            matching
                .iter()
                .any(|(record, _, _)| record.evidence.contains(id))
                || open_patterns(std::iter::once(quote)).get(prefix) == Some(&minimum_index)
        });
        Some(Group {
            prefix: prefix.to_owned(),
            minimum_index,
            value: (*value).clone(),
            unit: (*unit).clone(),
            evidence,
        })
    }

    fn draft_from_prior(&self, prior: &Review) -> Option<Proposal> {
        let count = self.position_count?;
        let cardinality_evidence = self
            .excerpt_indices(|_, quote| minimum_count_hint(std::iter::once(quote)) == Some(count));
        let positions = (0..count)
            .map(|index| {
                let (record, value, unit) = prior.records.values().find_map(|record| {
                    let Fact::Parameter {
                        binding: Binding::Position { index: slot },
                        value,
                        unit,
                        ..
                    } = record.finding.supported_fact()?
                    else {
                        return None;
                    };
                    (*slot == index).then_some((record, value, unit))
                })?;
                let evidence = self.excerpt_indices(|id, _| record.evidence.contains(id));
                (!evidence.is_empty()).then(|| Position {
                    index,
                    value: value.clone(),
                    unit: unit.clone(),
                    evidence,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let groups = self
            .patterns
            .iter()
            .map(|(prefix, &minimum_index)| self.prior_group(prior, prefix, minimum_index))
            .collect::<Option<Vec<_>>>()?;
        (!cardinality_evidence.is_empty()).then_some(Proposal {
            positions,
            groups,
            cardinality_evidence,
        })
    }

    fn draft_from_enum(&self) -> Option<Proposal> {
        let count = self.position_count?;
        if count == 0 || count > 12 {
            return None;
        }
        let mut domains = BTreeMap::<BTreeSet<String>, BTreeSet<usize>>::new();
        let mut cardinality_evidence = BTreeSet::new();
        for (index, (id, span)) in self.base.ordered().into_iter().enumerate() {
            if !self.selected.contains(id) {
                continue;
            }
            let quote = &self.base.source[span.clone()];
            if minimum_count_hint(std::iter::once(quote)) == Some(count) {
                cardinality_evidence.insert(index + 1);
            }
            for values in comma_enumerations(quote) {
                domains.entry(values).or_default().insert(index + 1);
            }
        }
        if domains.len() != 1 || cardinality_evidence.is_empty() {
            return None;
        }
        let (values, enum_evidence) = domains.into_iter().next()?;
        let positions = (0..count)
            .map(|index| Position {
                index,
                value: ValueType::CanonicalEnumeration {
                    values: values.clone(),
                },
                unit: None,
                evidence: enum_evidence
                    .union(&cardinality_evidence)
                    .copied()
                    .collect(),
            })
            .collect();
        let groups = self
            .patterns
            .iter()
            .map(|(prefix, &minimum_index)| {
                let evidence = self
                    .base
                    .ordered()
                    .into_iter()
                    .enumerate()
                    .filter(|(_, (id, span))| {
                        self.selected.contains(*id)
                            && open_patterns(std::iter::once(&self.base.source[(**span).clone()]))
                                .get(prefix)
                                == Some(&minimum_index)
                    })
                    .map(|(index, _)| index + 1)
                    .chain(enum_evidence.iter().copied())
                    .collect();
                Group {
                    prefix: prefix.clone(),
                    minimum_index,
                    value: ValueType::CanonicalEnumeration {
                        values: values.clone(),
                    },
                    unit: None,
                    evidence,
                }
            })
            .collect();
        Some(Proposal {
            positions,
            groups,
            cardinality_evidence,
        })
    }

    fn open_evidence(&self, prefix: &str) -> BTreeSet<usize> {
        self.base
            .ordered()
            .into_iter()
            .enumerate()
            .filter(|(_, (id, span))| {
                self.selected.contains(*id)
                    && explicit_open_prefixes(
                        &self.base.source[(**span).clone()],
                        self.patterns.keys().map(String::as_str),
                    )
                    .contains(prefix)
            })
            .map(|(index, _)| index + 1)
            .collect()
    }

    fn draft_from_numbered_families(&self) -> Option<Proposal> {
        let count = self.position_count?;
        if count != self.patterns.len() || count == 0 || count > 12 {
            return None;
        }
        let selected = self.base.ordered();
        let selected = selected
            .iter()
            .enumerate()
            .filter(|(_, (id, _))| self.selected.contains(*id))
            .map(|(index, (_, span))| (index + 1, &self.base.source[(*span).clone()]))
            .collect::<Vec<_>>();
        let cardinality_evidence = selected
            .iter()
            .filter(|(_, quote)| minimum_count_hint(std::iter::once(*quote)) == Some(count))
            .map(|(index, _)| *index)
            .collect::<BTreeSet<_>>();
        if cardinality_evidence.is_empty() {
            return None;
        }
        let mut definitions = selected.iter().filter_map(|(index, quote)| {
            let positions = typed_family_positions(quote)?;
            (positions.len() == count).then_some((*index, positions))
        });
        let (type_evidence, fields) = definitions
            .next()
            .filter(|_| definitions.next().is_none())?;
        let mut groups = Vec::new();
        let mut positions = Vec::new();
        for (index, (label, value, unit)) in fields.into_iter().enumerate() {
            let mut matching = self
                .patterns
                .iter()
                .filter(|(prefix, _)| prefix.eq_ignore_ascii_case(label));
            let (prefix, &minimum_index) = matching.next().filter(|_| matching.next().is_none())?;
            if groups.iter().any(|group: &Group| &group.prefix == prefix) {
                return None;
            }
            let mut proof = self.open_evidence(prefix);
            if proof.is_empty() {
                return None;
            }
            proof.extend(selected.iter().filter_map(|(evidence, quote)| {
                (open_patterns(std::iter::once(*quote)).get(prefix) == Some(&minimum_index))
                    .then_some(*evidence)
            }));
            proof.insert(type_evidence);
            groups.push(Group {
                prefix: prefix.clone(),
                minimum_index,
                value: value.clone(),
                unit: Some(unit.to_owned()),
                evidence: proof,
            });
            positions.push(Position {
                index,
                value,
                unit: Some(unit.to_owned()),
                evidence: BTreeSet::from([type_evidence]),
            });
        }
        Some(Proposal {
            positions,
            groups,
            cardinality_evidence,
        })
    }

    fn admit(&self, prior: &Review, proposal: &Proposal) -> Option<Review> {
        let indexed: BTreeMap<_, _> = proposal
            .groups
            .iter()
            .map(|group| (group.prefix.clone(), group.minimum_index))
            .collect();
        if indexed != self.patterns
            || proposal
                .groups
                .iter()
                .any(|g| self.contradicts_declared_literal(&g.prefix, &g.value))
            || indexed.len() != proposal.groups.len()
            || self
                .position_count
                .is_some_and(|count| count != proposal.positions.len())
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
                let Fact::Parameter {
                    binding: previous, ..
                } = prior
                else {
                    return None;
                };
                let same_slot = previous == &binding
                    || matches!(
                        (previous, &binding),
                        (
                            Binding::IndexedKey { prefix: a, separator: left, .. },
                            Binding::IndexedKey { prefix: b, separator: right, .. }
                        ) if a == b && left == right
                    );
                same_slot.then_some((id, prior, record))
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
            let declared_open = self.open_evidence(&group.prefix);
            if declared_open.is_disjoint(&group.evidence) {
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
            if record.finding.is_reviewed() {
                return true;
            }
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
        let cardinality = Fact::OpenCardinality {
            message: subject.clone(),
            minimum: proposal.positions.len(),
        };
        if let Some(record) = candidate
            .records
            .get(&count)
            .filter(|record| record.finding.is_reviewed())
        {
            if record.finding.supported_fact() != Some(&cardinality) {
                return None;
            }
        } else {
            candidate.records.insert(
                count.clone(),
                Record {
                    evidence: bind(&proposal.cardinality_evidence)?,
                    requires,
                    finding: Finding::ModelSupported { fact: cardinality },
                },
            );
        }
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
        let contract = format!("{subject}:payload_contract");
        if let Some(record) = candidate
            .records
            .get(&contract)
            .filter(|record| record.finding.is_reviewed())
        {
            if record.finding.supported_fact() != Some(&fact) {
                return None;
            }
        } else {
            candidate.records.insert(
                contract,
                Record {
                    evidence,
                    requires,
                    finding: Finding::ModelSupported { fact },
                },
            );
        }
        candidate
            .records
            .remove(&format!("{subject}:payload_issue"));
        validate_records(&candidate.records, |id| self.base.excerpts.contains_key(id)).ok()?;
        Some(candidate)
    }
}

fn typed_family_positions(quote: &str) -> Option<Vec<(&str, ValueType, &str)>> {
    let quote = quote.trim();
    let (marker, value) = [
        ("float ", ValueType::LogicalDecimal {}),
        ("decimal ", ValueType::LogicalDecimal {}),
        ("int ", ValueType::LogicalInteger {}),
        ("integer ", ValueType::LogicalInteger {}),
    ]
    .into_iter()
    .find(|(marker, _)| quote.starts_with(marker))?;
    let quote = quote.strip_prefix(marker)?;
    let quote = quote.strip_suffix("(Optional)").unwrap_or(quote);
    quote
        .split(marker)
        .map(|part| {
            let (description, unit) = part.trim().rsplit_once(',')?;
            let label = description.split_whitespace().next()?;
            let unit = unit.trim();
            (!unit.is_empty()
                && unit
                    .bytes()
                    .all(|byte| byte.is_ascii_alphabetic() || matches!(byte, b'/' | b'%')))
            .then(|| (label, value.clone(), unit))
        })
        .collect()
}

/// Extract short, punctuated lists as candidates for independent review.
/// A suffix joined to a type word during document conversion is not a literal.
fn comma_enumerations(quote: &str) -> Vec<BTreeSet<String>> {
    let literal = |ch: char| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-');
    let mut found = Vec::new();
    for (end, _) in quote.match_indices(", or ") {
        let tail = &quote[end + ", or ".len()..];
        let last = tail.split(|ch| !literal(ch)).next().unwrap_or("");
        if last.is_empty()
            || last.len() > 24
            || !tail[last.len()..].starts_with(['(', '<', '.', ';', '"'])
        {
            continue;
        }
        let mut values = BTreeSet::from([last.to_owned()]);
        for part in quote[..end].rsplit(',').take(12) {
            let part = part.trim();
            let token = part.rsplit(|ch| !literal(ch)).next().unwrap_or("");
            if token.is_empty() || token.len() > 24 || !values.insert(token.to_owned()) {
                break;
            }
            if token != part {
                break;
            }
        }
        if values.len() >= 3 {
            found.push(values);
        }
    }
    found
}

/// A retrieval cue for an explicit minimum. The review establishes that it
/// counts mandatory positions and that the named groups are optional.
fn minimum_count_hint<'a>(quotes: impl Iterator<Item = &'a str>) -> Option<usize> {
    let mut hints = BTreeSet::new();
    for quote in quotes {
        let lower = quote.to_ascii_lowercase();
        for cue in ["minimum of ", "at least "] {
            for (start, clue) in lower.match_indices(cue) {
                let suffix = &lower[start + clue.len()..];
                let Some((number, rest)) = suffix.split_once(' ') else {
                    continue;
                };
                if rest.starts_with("parameter") || rest.starts_with("field") {
                    hints.extend(
                        message_wire::unsigned_number(number)
                            .and_then(|value| usize::try_from(value).ok()),
                    );
                }
            }
        }
        for (end, _) in lower.match_indices("(minimum)") {
            let digits = lower[..end]
                .trim_end()
                .rsplit(|ch: char| !ch.is_ascii_digit())
                .next()
                .unwrap_or("");
            hints.extend(digits.parse::<usize>().ok());
        }
    }
    (hints.len() == 1).then(|| *hints.first().expect("checked minimum cue"))
}

/// Lexically retrieve repeated adjacent decimal suffixes followed by an ellipsis.
/// The semantic review determines whether the source defines an open group.
pub(in super::super) fn open_patterns<'a>(
    quotes: impl Iterator<Item = &'a str>,
) -> BTreeMap<String, u64> {
    observed_indexed_ranges(quotes)
        .into_iter()
        .map(|(prefix, indexes)| (prefix, *indexes.start()))
        .collect()
}

/// Locate an explicit unbounded-domain clause, and bind it to a family
/// mentioned in that clause or its immediately preceding index definition.
pub(in super::super) fn explicit_open_prefixes<'a>(
    quote: &str,
    prefixes: impl IntoIterator<Item = &'a str> + Clone,
) -> BTreeSet<&'a str> {
    let lower = quote
        .replace("...", " ")
        .replace('…', " ")
        .to_ascii_lowercase();
    let mut previous = "";
    let mut matched = BTreeSet::new();
    for clause in lower
        .split_terminator('.')
        .map(|clause| {
            clause
                .trim_start_matches(|ch: char| ch.is_whitespace() || ch == ')')
                .trim_end()
        })
        .filter(|clause| !clause.is_empty())
    {
        if clause.starts_with("example") || clause.starts_with("command format") {
            break;
        }
        let open = [
            "no upper limit on the number of",
            "no maximum number of",
            "no maximum index",
            "indices are unbounded",
        ]
        .iter()
        .any(|cue| {
            clause
                .strip_prefix("there is ")
                .unwrap_or(clause)
                .starts_with(cue)
        });
        let directly_unbounded = [
            "have no upper limit",
            "has no upper limit",
            "without an upper limit",
            "are unbounded",
        ]
        .iter()
        .any(|cue| clause.contains(cue));
        if open || directly_unbounded {
            // A folded descriptive label is unambiguous only when one exact
            // case-sensitive prefix has that spelling.
            for prefix in prefixes.clone() {
                if prefixes
                    .clone()
                    .into_iter()
                    .filter(|other| other.eq_ignore_ascii_case(prefix))
                    .count()
                    != 1
                {
                    continue;
                }
                let name = prefix.to_ascii_lowercase();
                let indexed = |fragment: &str| {
                    fragment
                        .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                        .any(|token| {
                            token.strip_prefix(&name).is_some_and(|suffix| {
                                !suffix.is_empty()
                                    && suffix.bytes().all(|byte| byte.is_ascii_digit())
                            })
                        })
                };
                if contains_token(clause, &name)
                    || (directly_unbounded && indexed(clause))
                    || (directly_unbounded
                        && clause.starts_with("both sequences ")
                        && prefixes.clone().into_iter().count() == 2
                        && indexed(previous))
                    || (previous.contains("index")
                        && contains_token(previous, &name)
                        && indexed(previous))
                {
                    matched.insert(prefix);
                }
            }
        }
        previous = clause;
    }
    matched
}

pub(in super::super) fn observed_indexed_ranges<'a>(
    quotes: impl Iterator<Item = &'a str>,
) -> BTreeMap<String, std::ops::RangeInclusive<u64>> {
    let quotes = quotes.collect::<Vec<_>>();
    let mut collected = BTreeMap::<&str, BTreeSet<u64>>::new();
    let mut result = BTreeMap::<_, std::ops::RangeInclusive<_>>::new();
    let mut remember = |prefix: &str, indexes: &BTreeSet<u64>| {
        if let Some((&first, &last)) = indexes.first().zip(indexes.last())
            && first
                .checked_add(1)
                .is_some_and(|second| indexes.contains(&second))
        {
            result
                .entry(prefix.to_owned())
                .and_modify(|previous| {
                    *previous = first.min(*previous.start())..=last.max(*previous.end());
                })
                .or_insert(first..=last);
        }
    };
    for &quote in &quotes {
        let mut adjacent = BTreeMap::<&str, BTreeSet<u64>>::new();
        let ellipsis = quote.contains("...") || quote.contains('…');
        for (prefix, index) in indexed_assignments(quote) {
            collected.entry(prefix).or_default().insert(index);
            if ellipsis {
                adjacent.entry(prefix).or_default().insert(index);
            }
        }
        for (prefix, indexes) in adjacent {
            remember(prefix, &indexes);
        }
    }
    let explicit = quotes
        .iter()
        .flat_map(|quote| explicit_open_prefixes(quote, collected.keys().copied()))
        .collect::<BTreeSet<_>>();
    for prefix in explicit {
        remember(prefix, &collected[prefix]);
    }
    result
}

fn indexed_assignments(quote: &str) -> impl Iterator<Item = (&str, u64)> {
    quote.match_indices('=').filter_map(|(offset, _)| {
        let token = assigned_key(quote, offset)?;
        let prefix = token.trim_end_matches(|ch: char| ch.is_ascii_digit());
        let digits = &token[prefix.len()..];
        let index = digits.parse::<u64>().ok()?;
        (index.to_string() == digits).then_some((prefix, index))
    })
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
#[path = "../../../../../tests/workflows/message_indexed_formalization_test.rs"]
mod tests;
