// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Reuse the primary behavior validator when a scalar operand is admitted later.

use super::*;

const CONDITION_EFFECT: &str = r#"For the quoted numeric condition on the bound scalar operand, determine only its effect and modality using the original sender definition. Return {"effect":"disable_periodic_sending","modality":"must"} or use execute_immediately and the exact supported modality must, will, should or may. Return null if neither effect applies, the condition depends on another operand, or another restriction is necessary. A zero value alone establishes no effect."#;

pub(in super::super) struct ScalarCondition {
    literal: i64,
    quote: String,
    citation: usize,
}

impl ScalarCondition {
    pub(in super::super) fn fingerprint(&self, context: &str) -> String {
        extraction_fingerprint(
            context,
            &[
                CONDITION_EFFECT,
                RULE_REVIEW,
                &self.quote,
                &self.citation.to_string(),
            ],
        )
    }
}

impl Rule {
    pub(super) fn record(
        self,
        root: &str,
        field: &Record,
        parameter: String,
        evidence: BTreeSet<String>,
    ) -> Option<(String, Record)> {
        let id = local_id(&format!("{root}:rule"), &self.id)?;
        let copy_request = matches!(self.effect, RuleEffect::RequestValueChange);
        let effect = match (self.effect, self.state, self.state_value) {
            (RuleEffect::DisablePeriodicSending, None, None) => {
                Some(Effect::DisablePeriodicSending {})
            }
            (RuleEffect::ExecuteImmediately, None, None) => Some(Effect::ExecuteImmediately {}),
            (RuleEffect::SetState, Some(state), Some(value)) => Some(Effect::SetState {
                state,
                value: value.into(),
            }),
            (RuleEffect::RequestValueChange, Some(state), None)
                if self.equals.is_none() && !self.absent && self.before_context.is_none() =>
            {
                Some(Effect::RequestValueChange {
                    state,
                    parameter: parameter.clone(),
                })
            }
            _ => None,
        };
        let predicate = match (
            &field.finding,
            self.equals,
            self.absent,
            self.before_context,
        ) {
            (
                Finding::ModelSupported {
                    fact: Fact::Parameter { value: domain, .. },
                },
                Some(value),
                false,
                None,
            ) => {
                let value = value.into();
                domain
                    .contains_literal(&value)
                    .then(|| Predicate::ParameterEquals {
                        parameter: parameter.clone(),
                        value,
                    })
            }
            (
                Finding::ModelSupported {
                    fact:
                        Fact::Parameter {
                            presence: Presence::Optional {} | Presence::Conditional { .. },
                            ..
                        },
                },
                None,
                true,
                None,
            ) => Some(Predicate::Absent {
                parameter: parameter.clone(),
            }),
            (
                Finding::ModelSupported {
                    fact:
                        Fact::Parameter {
                            value,
                            unit,
                            presence,
                            ..
                        },
                },
                None,
                optional_absence,
                Some(context),
            ) if value.is_numeric()
                && (!optional_absence || !matches!(presence, Presence::Required {})) =>
            {
                let before = Predicate::LessThan {
                    parameter: parameter.clone(),
                    context,
                    unit: unit.clone(),
                };
                Some(if optional_absence {
                    Predicate::Any {
                        terms: vec![
                            Predicate::Absent {
                                parameter: parameter.clone(),
                            },
                            before,
                        ],
                    }
                } else {
                    before
                })
            }
            _ => None,
        };
        let context = self.context_flag.map(|input| Predicate::RuntimeFlag {
            input,
            enabled: true,
            source_condition: self.scope_witness,
        });
        let predicate = match (context, predicate, copy_request) {
            (Some(context), Some(predicate), false) => Some(Predicate::All {
                terms: vec![context, predicate],
            }),
            (Some(context), None, true) => Some(context),
            (None, predicate, false) => predicate,
            _ => None,
        };
        let fact = Fact::BehaviorRule {
            message: root.into(),
            modality: self.modality,
            applicability: Applicability::When {
                predicate: predicate?,
            },
            effect: effect?,
        };
        Some((
            id,
            Record {
                evidence,
                requires: [root.to_owned(), format!("{root}:operative"), parameter].into(),
                finding: Finding::ModelSupported { fact },
            },
        ))
    }
}

impl Offer<'_> {
    pub(super) fn witnessed_rule(
        &self,
        mut rule: Rule,
        ordered: &[(&str, &Range<usize>)],
        selected: &BTreeSet<String>,
        accepted: &BTreeSet<String>,
    ) -> Option<Rule> {
        let copy_request = matches!(rule.effect, RuleEffect::RequestValueChange);
        let trigger = match (&rule.equals, rule.absent, &rule.before_context) {
            (Some(value), false, None) => {
                !copy_request && contains_token(&rule.witness, &value.spelling())
            }
            (None, true, None) => !copy_request,
            (None, _, Some(context)) => !copy_request && !context.trim().is_empty(),
            (None, false, None) => copy_request && rule.context_flag.is_some(),
            _ => false,
        };
        if !trigger
            || !accepted.contains(&rule.parameter)
            || rule.evidence.is_empty()
            || !rule.evidence.iter().all(|&n| {
                n.checked_sub(1)
                    .and_then(|i| ordered.get(i))
                    .is_some_and(|(id, _)| selected.contains(*id))
            })
        {
            return None;
        }
        let witness = self.bind_rule_quote(ordered, selected, &rule.evidence, &rule.witness)?;
        rule.evidence.insert(witness);
        match (&rule.context_flag, &rule.scope_witness) {
            (Some(input), Some(quote)) if !input.trim().is_empty() => {
                let scope = self.bind_rule_quote(ordered, selected, &rule.evidence, quote)?;
                rule.evidence.insert(scope);
            }
            (None, None) => {}
            _ => return None,
        }
        Some(rule)
    }

    /// The condition is a retrieval signal only. Both the proposed effect
    /// and its exact operand still require the regular scoped behavior audit.
    pub(in super::super) fn scalar_behavior_context(
        &self,
        prior: &Review,
    ) -> Option<(String, String)> {
        let root = self.subject();
        if self.direction != PayloadDirection::Outgoing
            || !matches!(
                prior
                    .records
                    .get(&format!("{root}:behavior_issue"))?
                    .finding,
                Finding::Unknown { .. }
            )
        {
            return None;
        }
        let Fact::PayloadContract { parameters, .. } = prior
            .records
            .get(&format!("{root}:payload_contract"))?
            .finding
            .supported_fact()?
        else {
            return None;
        };
        if parameters.len() != 1 {
            return None;
        }
        let id = parameters.first()?;
        let local = id.strip_prefix(&format!("{root}:"))?;
        if local_id(&root, local).as_ref() != Some(id) {
            return None;
        }
        let field = prior.records.get(id)?;
        if !matches!(
            field.finding.supported_fact(),
            Some(Fact::Parameter {
                value: ValueType::LogicalInteger {},
                ..
            })
        ) {
            return None;
        }
        let selected = self.recovery_scope(prior);
        let explicit_meaning = selected.iter().any(|key| {
            let quote = &self.source[self.excerpts[key].clone()];
            let mut words = quote.split_whitespace();
            let mut last_numeric = false;
            words.any(|word| {
                let signal = last_numeric
                    && ["means", "denotes", "indicates", "suppresses", "disables"]
                        .iter()
                        .any(|verb| word.eq_ignore_ascii_case(verb));
                last_numeric = word
                    .trim_matches(|c: char| matches!(c, '\'' | '"' | '(' | ')'))
                    .parse::<i64>()
                    .is_ok();
                signal
            })
        });
        explicit_meaning.then(|| {
            (
                local.to_owned(),
                format!(
                    "{}\nApproved local field: {}",
                    self.context(Some(&selected)),
                    serde_json::json!({"id":local,"record":field})
                ),
            )
        })
    }

    pub(in super::super) fn scalar_behavior_fingerprint(context: &str) -> String {
        extraction_fingerprint(
            context,
            &[RULE_PROPOSE, RULE_REVIEW, "existing scalar behavior 1"],
        )
    }

    pub(in super::super) fn scalar_condition(&self, prior: &Review) -> Option<ScalarCondition> {
        let scope = self.recovery_scope(prior);
        let mut clauses = BTreeMap::new();
        for (index, (id, span)) in self.ordered().into_iter().enumerate() {
            if !scope.contains(id) {
                continue;
            }
            let text = &self.source[span.clone()];
            let mut offset = span.start;
            for part in text.split_inclusive(['.', ';', '<', '>', '\n']) {
                let start = offset + part.len() - part.trim_start().len();
                offset += part.len();
                let quote = part
                    .trim()
                    .trim_end_matches(['.', ';', '<', '>'])
                    .trim_end();
                let mut words = quote.split_whitespace();
                let Some(literal) = words.next().and_then(|w| w.parse::<i64>().ok()) else {
                    continue;
                };
                if !words.next().is_some_and(|verb| {
                    ["means", "denotes", "indicates", "suppresses", "disables"]
                        .iter()
                        .any(|v| verb.eq_ignore_ascii_case(v))
                }) || words.next().is_none()
                {
                    continue;
                }
                let candidate = ScalarCondition {
                    literal,
                    quote: quote.to_owned(),
                    citation: index + 1,
                };
                let (length, condition) = clauses
                    .entry((start, quote))
                    .or_insert_with(|| (usize::MAX, candidate));
                if span.len() < *length {
                    *length = span.len();
                    condition.citation = index + 1;
                }
            }
        }
        let mut clauses = clauses.into_values();
        let (_, only) = clauses.next()?;
        clauses.next().is_none().then_some(only)
    }

    pub(in super::super) fn recover_condition_effect(
        &self,
        prior: &Review,
        local: &str,
        context: &str,
        condition: &ScalarCondition,
        llm: &LlmCall<'_>,
    ) -> Result<Result<Review, &'static str>, LlmCallResult> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Answer {
            effect: RuleEffect,
            modality: Modality,
        }
        let input = format!(
            "{context}\nBound source condition: {}",
            serde_json::json!({"field":local,"equals":condition.literal,"witness":condition.quote,"excerpt":condition.citation})
        );
        let answer = blank_as_empty(llm.run_semantic_text_step(
            CONDITION_EFFECT,
            &input,
            llm.max_tokens().min(90),
            false,
        ))?;
        let answer = match parse_stage_response::<Option<Answer>>(&answer) {
            Ok(Some(a))
                if matches!(
                    a.effect,
                    RuleEffect::DisablePeriodicSending | RuleEffect::ExecuteImmediately
                ) =>
            {
                a
            }
            Ok(_) => return Ok(Err("source_condition_effect_not_established")),
            Err(reason) => return Ok(Err(reason)),
        };
        let rule = Rule {
            id: format!("when_{}", condition.literal),
            parameter: local.to_owned(),
            equals: Some(Scalar::Integer(condition.literal)),
            absent: false,
            before_context: None,
            context_flag: None,
            scope_witness: None,
            modality: answer.modality,
            effect: answer.effect,
            state: None,
            state_value: None,
            witness: condition.quote.clone(),
            evidence: [condition.citation].into(),
        };
        self.check_scalar_rule(prior, local, context, rule, |review_context| {
            blank_as_empty(llm.run_semantic_text_step(
                RULE_REVIEW,
                review_context,
                llm.max_tokens().min(100),
                true,
            ))
        })
    }

    pub(in super::super) fn recover_scalar_behavior(
        &self,
        prior: &Review,
        local: &str,
        context: &str,
        llm: &LlmCall<'_>,
    ) -> Result<Result<Review, &'static str>, LlmCallResult> {
        self.scalar_behavior_with(prior, local, context, |prompt, context, limit, audit| {
            blank_as_empty(llm.run_semantic_text_step(
                prompt,
                context,
                llm.max_tokens().min(limit),
                audit,
            ))
        })
    }

    pub(super) fn scalar_behavior_with<E>(
        &self,
        prior: &Review,
        local: &str,
        context: &str,
        mut ask: impl FnMut(&str, &str, u32, bool) -> Result<String, E>,
    ) -> Result<Result<Review, &'static str>, E> {
        let reply = ask(RULE_PROPOSE, context, 360, false)?;
        let rule = match parse_stage_response::<Option<Rule>>(&reply) {
            Ok(Some(rule)) => rule,
            Ok(None) => return Ok(Err("no_supported_scalar_behavior")),
            Err(reason) => return Ok(Err(reason)),
        };
        self.check_scalar_rule(prior, local, context, rule, |input| {
            ask(RULE_REVIEW, input, 100, true)
        })
    }

    fn check_scalar_rule<E>(
        &self,
        prior: &Review,
        local: &str,
        context: &str,
        rule: Rule,
        audit: impl FnOnce(&str) -> Result<String, E>,
    ) -> Result<Result<Review, &'static str>, E> {
        let ordered = self.ordered();
        let Some(rule) = self.witnessed_rule(
            rule,
            &ordered,
            &self.recovery_scope(prior),
            &[local.into()].into(),
        ) else {
            return Ok(Err("scalar_behavior_condition_or_binding_unwitnessed"));
        };
        let review_context = format!(
            "{context}\nExact source condition: {}\nCapability clause: {}\nProposed behavior: {}",
            rule.witness,
            rule.scope_witness.as_deref().unwrap_or("none proposed"),
            rule.claim()
        );
        let root = self.subject();
        let Some(parameter) = local_id(&root, local) else {
            return Ok(Err("unknown_behavior_operand"));
        };
        let Some(field) = prior.records.get(&parameter) else {
            return Ok(Err("unknown_behavior_operand"));
        };
        let evidence = rule
            .evidence
            .iter()
            .map(|n| ordered[n - 1].0.to_owned())
            .collect();
        let Some((id, rule)) = rule.record(&root, field, parameter, evidence) else {
            return Ok(Err("unsupported_scalar_behavior_predicate"));
        };
        if prior.records.contains_key(&id) {
            return Ok(Err("existing_behavior_rule_conflicts"));
        }
        let audit = audit(&review_context)?;
        match parse_stage_response::<Entailment>(&audit) {
            Ok(Entailment { entailed: true }) => {}
            Ok(_) => return Ok(Err("independent_behavior_review_rejected")),
            Err(reason) => return Ok(Err(reason)),
        }
        let mut candidate = prior.clone();
        candidate.records.remove(&format!("{root}:behavior_issue"));
        candidate.records.insert(id, rule);
        Ok(Ok(candidate))
    }
}
