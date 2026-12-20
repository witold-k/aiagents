// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! A transient work list projected from the same source witnesses and IR used by admission.

use super::*;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Strategy {
    Authority,
    Discriminator,
    TextBinding,
    NamedBinding,
    Units,
    Cardinality,
    Positions,
    Defaults,
    NamedDomains,
    NamedPresence,
    Alternatives,
    Indexed,
    Assembly,
}

impl Strategy {
    fn key(self) -> &'static str {
        match self {
            Self::Authority => "authority",
            Self::Discriminator => "discriminator",
            Self::TextBinding => "text_binding",
            Self::NamedBinding => "named_binding",
            Self::Units => "units",
            Self::Cardinality => "cardinality",
            Self::Positions => "positions",
            Self::Defaults => "defaults",
            Self::NamedDomains => "named_domains",
            Self::NamedPresence => "named_presence",
            Self::Alternatives => "alternatives",
            Self::Indexed => "indexed",
            Self::Assembly => "assembly",
        }
    }

    fn attempts(self) -> &'static [&'static str] {
        match self {
            Self::Authority => &[
                "authority_refinement",
                "catalogue_allocation_crosscheck",
                "catalogue_allocation_roles",
            ],
            Self::Discriminator => &[
                "disputed_selector_authority",
                "catalogue_allocation_crosscheck",
                "catalogue_allocation_roles",
            ],
            Self::TextBinding => &[message_wire::CODEC_PREFIX],
            Self::Units => &[
                "source_unit_review",
                "source_epoch_unit_review",
                "source_field_unit:message_semantic",
            ],
            Self::Cardinality => &[
                "source_cardinality_review",
                "source_sender_key_roles",
                "source_sender_key_roles_audit",
            ],
            Self::Positions => &[
                "positional_field",
                "positional_field_audit",
                "counted_position_prefix",
                "duplicate_named_position:message_semantic",
                "refinement",
            ],
            Self::Defaults => &["positional_default_review"],
            Self::NamedBinding => &[
                "named_parameter_refinement",
                "bound_named_field_value",
                "source_typed_named_field",
            ],
            Self::NamedDomains => &["named_enumeration_review", "named_parameter_qualification"],
            Self::NamedPresence => &[
                "source_partitioned_presence",
                "source_presence_counterexamples",
                "source_presence_marker_scope",
            ],
            Self::Alternatives => &["variant_review"],
            Self::Indexed => &["indexed_payload_review", "indexed_value", "indexed_binding"],
            Self::Assembly => &["payload_composition", "payload_composition_from_fields"],
        }
    }

    fn target(self, entity: &str) -> String {
        format!("obligation_review:{entity}:{}", self.key())
    }
}

/// Include the referenced fact itself, not just its ID. Changing a remote
/// field or either side of an established relation reopens the local strategy.
pub(super) fn dependency_records<'a>(
    records: &'a BTreeMap<String, Record>,
    owners: [&str; 2],
) -> BTreeMap<&'a str, &'a Record> {
    let owned = |id: &str| {
        owners.iter().any(|owner| {
            id == *owner
                || id
                    .strip_prefix(owner)
                    .is_some_and(|tail| tail.starts_with(':'))
        })
    };
    let mut pending = Vec::new();
    for (id, record) in records {
        if owned(id) {
            pending.push(id.as_str());
        }
        let fact = match &record.finding {
            Finding::Structural { fact }
            | Finding::Reviewed { fact }
            | Finding::ModelSupported { fact } => fact,
            _ => continue,
        };
        if let Fact::Relationship { from, to, .. } = fact
            && (owned(from) || owned(to))
        {
            pending.push(id);
            for endpoint in [from, to] {
                for suffix in ["operative", "payload_contract", "payload_alternatives"] {
                    if let Some((id, _)) = records.get_key_value(&format!("{endpoint}:{suffix}")) {
                        pending.push(id);
                    }
                }
            }
        }
    }
    let mut dependencies = BTreeMap::new();
    while let Some(id) = pending.pop() {
        if let Some(record) = records.get(id)
            && dependencies.insert(id, record).is_none()
        {
            pending.extend(record.requires.iter().map(String::as_str));
        }
    }
    dependencies
}

/// Keep the historical scheduler reason, while reporting what actually
/// prevents remaining obligations from being resolved.
pub(super) fn stop_class<'a>(
    termination: &'a str,
    open: usize,
    findings: &BTreeMap<&str, usize>,
    coverage: &Value,
) -> &'a str {
    if termination == "provider_interrupted" {
        return "provider_interruption";
    }
    if termination.ends_with("budget_exhausted") {
        return "explicit_resource_exhaustion";
    }
    let gaps = coverage["unresolved_source_obligations"].as_object();
    let unresolved = gaps
        .into_iter()
        .flatten()
        .any(|(_, count)| count.as_u64().unwrap_or_default() > 0);
    if open == 0 && !unresolved && findings.is_empty() {
        return "all_actionable_requirements_resolved";
    }
    let only =
        |kinds: &[&str]| !findings.is_empty() && findings.keys().all(|kind| kinds.contains(kind));
    if only(&["unsupported_representation", "unsupported_assumption"]) {
        return "unsupported_semantic_representation";
    }
    if only(&[
        "conflicting",
        "contradictory_source_clauses",
        "source_cardinality_disagreement",
    ]) {
        return "contradictory_source_evidence";
    }
    if only(&["missing"]) && !unresolved {
        return "remaining_obligations_depend_on_unavailable_evidence";
    }
    "strategy_fixed_point"
}

type Properties = BTreeMap<Strategy, BTreeSet<String>>;

fn add(
    properties: &mut Properties,
    strategy: Strategy,
    bindings: impl IntoIterator<Item = String>,
) {
    for binding in bindings {
        properties.entry(strategy).or_default().insert(binding);
    }
}

fn from_gaps(gaps: &message_catalogue::PayloadGaps<'_>) -> Properties {
    let mut tasks = Properties::new();
    add(
        &mut tasks,
        Strategy::NamedBinding,
        gaps.named.iter().map(|name| (*name).to_owned()),
    );
    add(
        &mut tasks,
        Strategy::Positions,
        gaps.numeric_positions
            .iter()
            .map(usize::to_string)
            .chain(gaps.optional_positions.iter().cloned()),
    );
    add(
        &mut tasks,
        Strategy::Defaults,
        gaps.positional_defaults.iter().map(usize::to_string),
    );
    add(
        &mut tasks,
        Strategy::NamedDomains,
        gaps.named_enumerations
            .iter()
            .chain(&gaps.fixed)
            .chain(&gaps.named_defaults)
            .map(|name| (*name).to_owned()),
    );
    add(
        &mut tasks,
        Strategy::NamedPresence,
        gaps.named_presence
            .iter()
            .map(|name| (*name).to_owned())
            .chain(gaps.named_presence_groups.iter().cloned()),
    );
    add(&mut tasks, Strategy::Indexed, gaps.indexed.iter().cloned());
    tasks
}

impl Completion<'_, '_> {
    fn properties(
        &self,
        catalogue: &message_catalogue::Catalogue<'_>,
        entity: &str,
        message: &MessageProjection,
    ) -> Properties {
        let subject = message_formalization::subject(entity);
        let facts = &self.ir.message_semantics;
        let mut prerequisites = Properties::new();
        if !matches!(
            message.wire_discriminator,
            Some(message_identifier::IdentifierAssessment::ModelSupported { .. })
        ) && message
            .identifier_offer(&self.ir.graph, self.source)
            .is_some()
        {
            add(
                &mut prerequisites,
                Strategy::Discriminator,
                [entity.to_owned()],
            );
        }
        let text_binding =
            message_wire::record_id(&format!("{}{entity}", message_wire::CODEC_PREFIX));
        if message_wire_rust::fact(self.ir, message_wire::SYNTAX_RECORD).is_some()
            && message_wire_rust::fact(self.ir, &text_binding).is_none()
        {
            add(&mut prerequisites, Strategy::TextBinding, [text_binding]);
        }
        if self.ir.payload_alternatives(&subject).is_some() {
            if self
                .current_formalization(entity)
                .is_some_and(|(offer, prior)| offer.variant_offer(&prior).is_some())
            {
                add(
                    &mut prerequisites,
                    Strategy::Alternatives,
                    [format!("{subject}:payload_alternatives")],
                );
            }
            return prerequisites;
        }
        let mut properties = from_gaps(&catalogue.payload_gaps(self.ir, entity, message));
        properties.extend(prerequisites);
        if let Some(conflict) = catalogue.unit_conflict(message, facts, &subject) {
            add(
                &mut properties,
                Strategy::Units,
                conflict.fields.into_iter().map(str::to_owned),
            );
        }
        if catalogue
            .cardinality_issue(message, facts, &subject)
            .is_some()
        {
            add(
                &mut properties,
                Strategy::Cardinality,
                [format!("{subject}:cardinality")],
            );
        }
        if facts.contains_key(&format!("{subject}:authority_issue")) {
            add(
                &mut properties,
                Strategy::Authority,
                [format!("{subject}:operative")],
            );
        }
        if let Some((offer, prior)) = self.current_formalization(entity) {
            if facts.contains_key(&format!("{subject}:payload_issue"))
                && let Some((count, _, _)) = catalogue.counted_position_column(message)
            {
                add(
                    &mut properties,
                    Strategy::Positions,
                    offer
                        .missing_positions(&prior, count)
                        .into_iter()
                        .map(|index| index.to_string()),
                );
            }
            if offer.variant_offer(&prior).is_some() {
                add(
                    &mut properties,
                    Strategy::Alternatives,
                    [format!("{subject}:payload_alternatives")],
                );
            }
            if let Some(offer) = offer.indexed_offer(&prior) {
                add(
                    &mut properties,
                    Strategy::Indexed,
                    offer
                        .family_bindings(&prior)
                        .into_iter()
                        .map(|(prefix, _)| prefix),
                );
            }
            if facts.contains_key(&format!("{subject}:payload_issue"))
                && facts.contains_key(&format!("{subject}:operative"))
            {
                add(
                    &mut properties,
                    Strategy::Assembly,
                    [format!("{subject}:payload_contract")],
                );
            }
        }
        properties
    }

    fn obligation_material(
        &self,
        entity: &str,
        bindings: &BTreeSet<String>,
        material: &str,
    ) -> String {
        // The formalization fingerprint includes the exact selected source and declaration context.
        let source = self
            .checkpoint
            .message_formalization_reviews
            .get(entity)
            .map(|r| r.fingerprint.as_str())
            .unwrap_or_default();
        extraction_fingerprint(
            material,
            &[
                source,
                &json!(bindings).to_string(),
                "source obligations v1",
            ],
        )
    }

    pub(super) fn pending_properties(
        &self,
        entity: &str,
        message: &MessageProjection,
        catalogue: &message_catalogue::Catalogue<'_>,
    ) -> Vec<(Strategy, String)> {
        let material = self.local_material(entity);
        self.properties(catalogue, entity, message)
            .into_iter()
            .filter_map(|(strategy, bindings)| {
                let fingerprint = self.obligation_material(entity, &bindings, &material);
                (!self.refinement_finished(&strategy.target(entity), &fingerprint))
                    .then_some((strategy, fingerprint))
            })
            .collect()
    }

    pub(super) fn run_obligations(
        &mut self,
        entity: &str,
    ) -> Result<(), super::super::super::WorkflowResult> {
        let Some(message) = self
            .ir
            .message_index
            .as_ref()
            .and_then(|index| index.get(entity))
        else {
            return Ok(());
        };
        let catalogue = message_catalogue::Catalogue::from_graph(&self.ir.graph);
        let tasks = self.pending_properties(entity, message, &catalogue);
        let subject = message_formalization::subject(entity);
        for (strategy, fingerprint) in tasks {
            let before = self.calls();
            match strategy {
                Strategy::Discriminator | Strategy::TextBinding => {
                    use message_batch::ApplicationWireFormat::{Binary, Text};
                    let excluded = message_batch::format_exclusions(&self.ir.graph);
                    let permits = |format| {
                        !excluded.contains_key(&(None, format))
                            && !excluded.contains_key(&(Some(entity), format))
                    };
                    let text = permits(Text)
                        && message_wire_rust::fact(self.ir, message_wire::SYNTAX_RECORD).is_some();
                    let binary = permits(Binary)
                        && message_wire_rust::fact(self.ir, message_packet_payload::RECORD)
                            .is_some();
                    if strategy == Strategy::Discriminator {
                        let catalogue = message_catalogue::Catalogue::from_graph(&self.ir.graph);
                        let eligible = self
                            .ir
                            .message_index
                            .iter()
                            .flatten()
                            .filter(|(_, projection)| {
                                projection.resolved_declarations().is_some()
                                    && catalogue.authority_gap(projection).is_none()
                            })
                            .map(|(id, _)| id.clone())
                            .collect();
                        self.review_local_selector(entity, text || binary, &eligible)?;
                    } else if text {
                        self.text_bindings(entity)?;
                    }
                }
                Strategy::NamedBinding => self.refine_named_field(entity)?,
                Strategy::Authority => {
                    self.refine(entity, &subject, true)?;
                }
                Strategy::Units => self.refine_units(entity, &subject)?,
                Strategy::Cardinality => self.refine_cardinality(entity, &subject)?,
                Strategy::Defaults => self.refine_positional_default(entity, &subject)?,
                Strategy::NamedDomains => {
                    self.refine_named_domain(entity, &subject)?;
                    self.refine_named_qualification(entity)?;
                }
                Strategy::NamedPresence => self.refine_named_presence(entity, &subject)?,
                Strategy::Positions => {
                    if !self.recover_position(entity)? {
                        self.refine(entity, &subject, false)?;
                    }
                }
                Strategy::Alternatives => {
                    self.refine_complex(entity)?;
                }
                Strategy::Indexed => {
                    if !self.refine_complex(entity)? {
                        self.refine_indexed_family(entity)?;
                    }
                }
                Strategy::Assembly => {
                    self.compose_recovered_fields(entity, &subject)?;
                }
            }
            // A strategy may consume only one field. Give the next entity a turn and
            // reconsider the remaining fields before marking this strategy exhausted.
            if self.calls() != before {
                break;
            }
            self.record_attempt(
                &strategy.target(entity),
                fingerprint,
                0,
                Vec::new(),
                AttemptOutcome::Exhausted {
                    reason: "applicable_property_strategies_examined".into(),
                },
            );
        }
        self.persist()
    }

    fn recover_position(
        &mut self,
        entity: &str,
    ) -> Result<bool, super::super::super::WorkflowResult> {
        use message_formalization::position::{EXTRACT, REVIEW};
        let Some((offer, prior)) = self.current_formalization(entity) else {
            return Ok(false);
        };
        let Some(message) = self
            .ir
            .message_index
            .as_ref()
            .and_then(|index| index.get(entity))
        else {
            return Ok(false);
        };
        let catalogue = message_catalogue::Catalogue::from_graph(&self.ir.graph);
        let Some((count, count_span, column)) = catalogue.counted_position_column(message) else {
            return Ok(false);
        };
        for index in offer.missing_positions(&prior, count) {
            let Some(task) = offer.position_task(&prior, index, count, count_span, column) else {
                continue;
            };
            let target = format!("positional_field:{entity}:{index}");
            let fingerprint = extraction_fingerprint(
                &task.context,
                &[task.source_proposal.as_deref().unwrap_or(EXTRACT), REVIEW],
            );
            if self.refinement_finished(&target, &fingerprint) {
                continue;
            }
            let before = self.calls();
            let reply = match &task.source_proposal {
                Some(proposal) => Ok(proposal.clone()),
                None => self.llm.run_semantic_text_step(
                    EXTRACT,
                    &task.context,
                    self.llm.max_tokens().min(280),
                    false,
                ),
            };
            let result = match reply {
                Ok(raw) => offer.positional_field(&task, &prior, &raw),
                Err(LlmCallResult::BlankTextCompletion) => Err("empty_model_response"),
                Err(error) => {
                    self.interrupt_attempt(
                        &target,
                        fingerprint,
                        self.calls() - before,
                        Vec::new(),
                        &error,
                        None,
                    )?;
                    return Err(super::super::super::WorkflowResult::LlmCallResult(error));
                }
            };
            let calls = self.calls() - before;
            *self.stage_calls.entry(target.clone()).or_default() += calls;
            let (issues, outcome) = match result {
                Ok((candidate, context)) => {
                    if self.audit_payload_change(
                        entity,
                        prior.clone(),
                        PayloadAudit {
                            target: format!("positional_field_audit:{entity}:{index}"),
                            prompt: REVIEW,
                            context,
                            note: "independently_reviewed_positional_field",
                            candidate,
                        },
                    )? {
                        (Vec::new(), AttemptOutcome::Admitted { binding: None })
                    } else {
                        (
                            Vec::new(),
                            AttemptOutcome::Exhausted {
                                reason: "positional_field_review_did_not_admit".into(),
                            },
                        )
                    }
                }
                Err(reason) => (
                    Vec::new(),
                    AttemptOutcome::Exhausted {
                        reason: reason.into(),
                    },
                ),
            };
            self.finish_refinement(&target, fingerprint, calls, issues, outcome);
            self.persist()?;
            return Ok(true);
        }
        Ok(false)
    }

    pub(super) fn property_report(
        &self,
        entity: &str,
        message: &MessageProjection,
        catalogue: &message_catalogue::Catalogue<'_>,
    ) -> Value {
        let material = self.local_material(entity);
        let source_cells = catalogue
            .payload_quotes(message)
            .map(|(span, _)| message_formalization::evidence_id(span))
            .collect::<BTreeSet<_>>();
        let mut report = BTreeMap::new();
        for (strategy, bindings) in self.properties(catalogue, entity, message) {
            let target = strategy.target(entity);
            let fingerprint = self.obligation_material(entity, &bindings, &material);
            let outcome = self.exhausted_reason(&target, &fingerprint);
            let prefixes: Vec<_> = strategy
                .attempts()
                .iter()
                .map(|stage| format!("{}:{entity}", stage.trim_end_matches(':')))
                .collect();
            let attempts: BTreeMap<_, _> = self
                .checkpoint
                .message_completion_attempts
                .iter()
                .filter(|(id, _)| {
                    prefixes.iter().any(|prefix| {
                        id.strip_prefix(prefix)
                            .is_some_and(|tail| tail.is_empty() || tail.starts_with(':'))
                    })
                })
                .map(|(id, attempt)| (id, &attempt.outcome))
                .collect();
            let properties: BTreeMap<_, _> = bindings
                .iter()
                .map(|binding| {
                    let key = format!("{target}:{binding}");
                    (key, json!({"binding":binding, "strategy":strategy}))
                })
                .collect();
            report.insert(target, json!({"properties":bindings,"obligations":properties,
                "dependency_fingerprint":fingerprint, "scan_outcome":outcome,
                "attempts":attempts, "source_cells":source_cells, "source_declarations":message.declarations}));
        }
        json!(report)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/workflows/message_completion_obligations_test.rs"]
mod tests;
