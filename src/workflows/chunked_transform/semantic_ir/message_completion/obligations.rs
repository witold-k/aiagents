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
    PositionQualifications,
    Defaults,
    NamedDomains,
    NamedPresence,
    Alternatives,
    Indexed,
    Assembly,
    Behavior,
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
            Self::PositionQualifications => "position_qualifications",
            Self::Defaults => "defaults",
            Self::NamedDomains => "named_domains",
            Self::NamedPresence => "named_presence",
            Self::Alternatives => "alternatives",
            Self::Indexed => "indexed",
            Self::Assembly => "assembly",
            Self::Behavior => "behavior",
        }
    }

    fn attempts(self) -> &'static [&'static str] {
        match self {
            Self::Authority => &[
                "authority_refinement",
                "counted_declaration_authority",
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
                "source_named_epoch_unit:message_semantic",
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
            Self::PositionQualifications => &["position_qualification", "position_property"],
            Self::Defaults => &["positional_default_review"],
            Self::NamedBinding => &[
                "named_parameter_refinement",
                "bound_named_field_value",
                "source_typed_named_field",
            ],
            Self::NamedDomains => &[
                "named_enumeration_review",
                "named_integer_enumeration_review:message_semantic",
                "named_parameter_qualification",
            ],
            Self::NamedPresence => &[
                "source_named_presence_review",
                "source_partitioned_presence",
                "source_presence_counterexamples",
                "source_presence_marker_scope",
            ],
            Self::Alternatives => &["variant_review"],
            Self::Indexed => &[
                "indexed_payload_review",
                "indexed_value",
                "indexed_binding",
                "indexed_key_spelling",
                "indexed_configuration_binding",
                "indexed_optional_extent",
                "indexed_source_domain",
                "indexed_member_citation_repair",
            ],
            Self::Behavior => &["scalar_behavior", "scalar_condition_effect"],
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
        // A foreign use of a concrete indexed key can block consolidation.
        // Include both adding and withdrawing such a use in local readiness.
        if owned(id)
            || record.requires.iter().any(|required| {
                owned(required)
                    && matches!(
                        records
                            .get(required)
                            .and_then(|r| r.finding.supported_fact()),
                        Some(Fact::Parameter {
                            binding: crate::workflows::message_semantics::Binding::Key { .. },
                            ..
                        })
                    )
            })
        {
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
            if let Fact::Relationship {
                relation: crate::workflows::message_semantics::Relation::UsesConfigurationOf,
                ..
            } = fact
                && owned(from)
            {
                pending.extend(records.iter().filter_map(|(id, field)| {
                    matches!(field.finding.supported_fact(), Some(Fact::Parameter {
                        message, binding: crate::workflows::message_semantics::Binding::IndexedKey{..}, ..
                    }) if message == to).then_some(id.as_str())
                }));
            }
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

/// Publication also derives these source links. During completion an admitted
/// peer family is actionable before its enclosing payload is complete.
pub(super) fn configuration_inputs<'a>(
    records: &'a BTreeMap<String, Record>,
    relationships: &'a BTreeMap<String, Record>,
    subject: &str,
) -> BTreeMap<&'a str, &'a Record> {
    let mut inputs = BTreeMap::new();
    for (id, rel) in relationships {
        let Finding::Structural {
            fact:
                Fact::Relationship {
                    from,
                    to,
                    relation: crate::workflows::message_semantics::Relation::UsesConfigurationOf,
                },
        } = &rel.finding
        else {
            continue;
        };
        if from != subject {
            continue;
        }
        inputs.insert(id.as_str(), rel);
        inputs.extend(records.iter().filter_map(|(id,r)| {
            matches!(r.finding.supported_fact(), Some(Fact::Parameter {message,binding:crate::workflows::message_semantics::Binding::IndexedKey{..},..}) if message == to).then_some((id.as_str(),r))
        }));
    }
    inputs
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

pub(super) fn remaining_dispositions(outcomes: &Value) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for row in outcomes
        .as_object()
        .into_iter()
        .flatten()
        .map(|(_, row)| row)
    {
        for (_, item) in row["focused_property_work"]
            .as_object()
            .into_iter()
            .flatten()
        {
            if let Some(state) = item["disposition"].as_str() {
                *counts.entry(state.to_owned()).or_default() +=
                    item["properties"].as_array().map_or(0, Vec::len);
            }
        }
    }
    counts
}

pub(super) fn scoped_stop_class<'a>(
    base: &'a str,
    pending: usize,
    states: &BTreeMap<String, usize>,
) -> &'a str {
    if base != "strategy_fixed_point" {
        return base;
    }
    if pending > 0 {
        return "actionable_strategies_remaining";
    }
    if !states.is_empty()
        && states.keys().all(|s| {
            matches!(
                s.as_str(),
                "waiting_for_operative_declaration" | "waiting_for_source_or_prerequisite"
            )
        })
    {
        return "waiting_for_semantic_prerequisites";
    }
    base
}

type Properties = BTreeMap<Strategy, BTreeSet<String>>;

/// A dispatcher scan is an observation about scheduling, never a semantic
/// interpretation. Scoped reviews persist separately in the checkpoint. Each
/// continuation can cheaply rediscover new strategies without repeating a
/// previously executed review against identical evidence.
#[derive(Default)]
pub(super) struct Scans(BTreeMap<String, (String, ScanDisposition)>);

#[derive(Clone, Copy, Serialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
enum ScanDisposition {
    PriorScopedDecisionsAvailable,
    WaitingForSourceOrPrerequisite,
}

impl Scans {
    fn get(&self, target: &str, fingerprint: &str) -> Option<ScanDisposition> {
        let (previous, disposition) = self.0.get(target)?;
        (previous == fingerprint).then_some(*disposition)
    }

    fn observe(&mut self, target: String, fingerprint: String, has_decisions: bool) {
        let disposition = if has_decisions {
            ScanDisposition::PriorScopedDecisionsAvailable
        } else {
            ScanDisposition::WaitingForSourceOrPrerequisite
        };
        self.0.insert(target, (fingerprint, disposition));
    }
}

/// A dispatcher receipt belongs to the unit the strategy actually examined.
struct Work {
    strategy: Strategy,
    binding: Option<String>,
    properties: BTreeSet<String>,
}

impl Work {
    fn target(&self, entity: &str) -> String {
        let group = self.strategy.target(entity);
        match &self.binding {
            Some(binding) => format!("{group}:{binding}"),
            None => group,
        }
    }

    fn position(&self) -> Option<usize> {
        let binding = self.binding.as_deref()?;
        if let Some(ordinal) = binding.strip_prefix("position ") {
            ordinal.parse::<usize>().ok()?.checked_sub(1)
        } else if binding.starts_with("optional unnamed ") {
            Some(0)
        } else {
            binding.parse().ok()
        }
    }

    fn includes_attempt(&self, entity: &str, id: &str) -> bool {
        let id = id.strip_prefix("structured_verdict:").unwrap_or(id);
        self.strategy.attempts().iter().any(|stage| {
            let prefix = format!("{}:{entity}", stage.trim_end_matches(':'));
            let Some(tail) = id.strip_prefix(&prefix) else {
                return false;
            };
            tail.is_empty()
                || tail.strip_prefix(':').is_some_and(|field| {
                    self.binding.as_ref().is_none_or(|binding| {
                        field == binding
                            || self.strategy == Strategy::PositionQualifications
                                && field.split_once(':').is_some_and(|(n, _)| n == binding)
                            || self.strategy == Strategy::Positions
                                && self
                                    .position()
                                    .is_some_and(|n| field.parse().ok() == Some(n))
                    })
                })
        })
    }

    /// Reopen a no-op scan when a prerequisite review changes even if the
    /// authoritative records do not. Invocation counts do not change meaning.
    fn decision_material(
        &self,
        entity: &str,
        attempts: &BTreeMap<String, CompletionAttempt>,
    ) -> String {
        let mut decisions = BTreeMap::new();
        for stage in self.strategy.attempts() {
            for namespace in ["", "structured_verdict:"] {
                let key = format!("{namespace}{}:{entity}", stage.trim_end_matches(':'));
                for (id, attempt) in attempts
                    .range(key.clone()..)
                    .take_while(|(id, _)| id.starts_with(&key))
                {
                    if self.includes_attempt(entity, id) {
                        decisions.insert(
                            id,
                            (
                                &attempt.fingerprint,
                                &attempt.inference_profile,
                                &attempt.outcome,
                            ),
                        );
                    }
                }
            }
        }
        json!(decisions).to_string()
    }

    fn describes_field(
        &self,
        id: &str,
        binding: &crate::workflows::message_semantics::Binding,
    ) -> bool {
        use crate::workflows::message_semantics::Binding;
        self.properties.iter().any(|key| {
            id == key
                || match binding {
                    Binding::Position { index } => {
                        self.position() == Some(*index) || key.parse::<usize>().ok() == Some(*index)
                    }
                    Binding::Key { name, .. } => {
                        name == key
                            || self.strategy == Strategy::Indexed
                                && name.strip_prefix(key).is_some_and(|suffix| {
                                    !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
                                })
                    }
                    Binding::IndexedKey { prefix, .. } => prefix == key,
                    Binding::Payload {} => false,
                }
        })
    }

    fn from_properties(properties: Properties) -> Vec<Self> {
        let mut work = Vec::new();
        for (strategy, properties) in properties {
            if !matches!(
                strategy,
                Strategy::Positions | Strategy::PositionQualifications | Strategy::Indexed
            ) {
                work.push(Self {
                    strategy,
                    binding: None,
                    properties,
                });
                continue;
            }
            let mut fields = BTreeMap::<String, BTreeSet<String>>::new();
            for property in properties {
                let key = if matches!(
                    strategy,
                    Strategy::Positions | Strategy::PositionQualifications
                ) {
                    property
                        .split_once(':')
                        .map_or(property.as_str(), |(n, _)| n)
                } else {
                    &property
                };
                fields.entry(key.to_owned()).or_default().insert(property);
            }
            for (binding, properties) in fields {
                work.push(Self {
                    strategy,
                    binding: Some(binding),
                    properties,
                });
            }
        }
        work
    }
}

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
        Strategy::Positions,
        gaps.fragmented_properties.iter().filter_map(|key| {
            key.strip_prefix("position:")
                .and_then(|property| property.split_once(':'))
                .filter(|(_, property)| *property != "in_contract")
                .map(|(index, property)| format!("{index}:fragment:{property}"))
        }),
    );
    if gaps
        .fragmented_properties
        .iter()
        .any(|key| key == "fixed_outgoing_count" || key.ends_with(":in_contract"))
    {
        add(
            &mut tasks,
            Strategy::Assembly,
            gaps.fragmented_properties
                .iter()
                .filter(|key| {
                    key.as_str() == "fixed_outgoing_count" || key.ends_with(":in_contract")
                })
                .cloned(),
        );
    }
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
            if let Some((operand, _)) = offer.scalar_behavior_context(&prior) {
                add(&mut properties, Strategy::Behavior, [operand]);
            }
            if facts.contains_key(&format!("{subject}:payload_issue"))
                && let Some(count) = catalogue.counted_size(message)
            {
                let measured = catalogue
                    .counted_position_column(message)
                    .map_or(0, |(_, count, column)| {
                        offer.measured_prefix_length(count, column)
                    });
                add(
                    &mut properties,
                    Strategy::Positions,
                    offer
                        .missing_positions(&prior, count)
                        .into_iter()
                        .map(|index| {
                            if index < measured {
                                format!("{index}:measured_prefix")
                            } else {
                                index.to_string()
                            }
                        }),
                );
            }
            if let Some((_, count_span, column)) = catalogue.counted_position_column(message) {
                let units = catalogue.unit_conflict(message, &prior.records, &subject);
                for work in
                    offer.position_corrections(&prior, count_span, column, units.as_ref(), |n| {
                        catalogue.observes_optional_position(message, n)
                    })
                {
                    add(
                        &mut properties,
                        Strategy::PositionQualifications,
                        work.properties
                            .iter()
                            .map(|property| format!("{}:{property}", work.index)),
                    );
                }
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

    fn obligation_material(&self, entity: &str, work: &Work, material: &str) -> String {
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
                &json!(work.properties).to_string(),
                &work.decision_material(entity, &self.checkpoint.message_completion_attempts),
                if work.properties.iter().any(|p| p.contains(":fragment:")) {
                    message_formalization::position::JOINED_REVIEW
                } else if work.strategy == Strategy::Indexed {
                    "indexed binding components and source domain v1"
                } else {
                    "source obligations v1"
                },
            ],
        )
    }

    pub(super) fn has_pending_properties(
        &self,
        entity: &str,
        message: &MessageProjection,
        catalogue: &message_catalogue::Catalogue<'_>,
    ) -> bool {
        !self
            .pending_properties(entity, message, catalogue)
            .is_empty()
    }

    fn pending_properties(
        &self,
        entity: &str,
        message: &MessageProjection,
        catalogue: &message_catalogue::Catalogue<'_>,
    ) -> Vec<(Work, String)> {
        let material = self.local_material(entity);
        Work::from_properties(self.properties(catalogue, entity, message))
            .into_iter()
            .filter_map(|work| {
                let fingerprint = self.obligation_material(entity, &work, &material);
                self.scans
                    .get(&work.target(entity), &fingerprint)
                    .is_none()
                    .then_some((work, fingerprint))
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
        for (work, fingerprint) in tasks {
            let strategy = work.strategy;
            let position = work.position();
            let material = self.local_material(entity);
            let revision = self.decision_revision;
            let calls = self.calls();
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
                    self.resolve_declaration(entity, &subject)?;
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
                    if !self.recover_position(entity, position)? {
                        self.refine(entity, &subject, false)?;
                    }
                }
                Strategy::PositionQualifications => self.correct_position(entity, position)?,
                Strategy::Alternatives => {
                    self.refine_complex(entity)?;
                }
                Strategy::Indexed => {
                    if !self.refine_complex(entity)? {
                        self.refine_indexed_family(entity, work.binding.as_deref())?;
                    }
                }
                Strategy::Behavior => self.review_scalar_behavior(entity)?,
                Strategy::Assembly => {
                    self.compose_recovered_fields(entity, &subject)?;
                }
            }
            // A strategy may consume only one field. Give the next entity a turn and
            // reconsider the remaining fields before marking this strategy exhausted.
            // Admission from a stored positive review, a deterministic repair
            // and an executed negative review can all cost zero provider calls.
            // Recompute the queue after any of these transitions.
            if self.calls() != calls
                || self.decision_revision != revision
                || self.local_material(entity) != material
            {
                break;
            }
            let cached = self
                .checkpoint
                .message_completion_attempts
                .keys()
                .any(|id| work.includes_attempt(entity, id));
            self.scans.observe(work.target(entity), fingerprint, cached);
        }
        self.persist()
    }

    fn review_scalar_behavior(
        &mut self,
        entity: &str,
    ) -> Result<(), super::super::super::WorkflowResult> {
        let Some((offer, prior)) = self.current_formalization(entity) else {
            return Ok(());
        };
        let Some((operand, context)) = offer.scalar_behavior_context(&prior) else {
            return Ok(());
        };
        let mut target = format!("scalar_behavior:{entity}:{operand}");
        let mut fingerprint = FormalizationOffer::scalar_behavior_fingerprint(&context);
        let before = self.calls();
        let reply = if self.refinement_finished(&target, &fingerprint) {
            if !matches!(
                self.exhausted_reason(&target, &fingerprint).as_deref(),
                Some(
                    "invalid_response_schema"
                        | "scalar_behavior_condition_or_binding_unwitnessed"
                        | "unknown_behavior_operand"
                )
            ) {
                return Ok(());
            }
            let Some(condition) = offer.scalar_condition(&prior) else {
                return Ok(());
            };
            target = format!("scalar_condition_effect:{entity}:{operand}");
            fingerprint = condition.fingerprint(&context);
            if self.refinement_finished(&target, &fingerprint) {
                return Ok(());
            }
            offer.recover_condition_effect(&prior, &operand, &context, &condition, self.llm)
        } else {
            offer.recover_scalar_behavior(&prior, &operand, &context, self.llm)
        };
        let calls = self.calls() - before;
        *self.stage_calls.entry(target.clone()).or_default() += calls;
        let (issues, outcome) = match reply {
            Ok(Ok(candidate)) => self.accept_payload_change(
                entity,
                prior,
                candidate,
                "reviewed_behavior_of_recovered_operand",
            ),
            Ok(Err(reason)) => (
                Vec::new(),
                AttemptOutcome::Exhausted {
                    reason: reason.into(),
                },
            ),
            Err(error) => {
                self.interrupt_attempt(&target, fingerprint, calls, Vec::new(), &error, None)?;
                return Err(super::super::super::WorkflowResult::LlmCallResult(error));
            }
        };
        self.finish_refinement(&target, fingerprint, calls, issues, outcome);
        self.persist()
    }

    fn correct_position(
        &mut self,
        entity: &str,
        only_position: Option<usize>,
    ) -> Result<(), super::super::super::WorkflowResult> {
        const REVIEW: &str = r#"Adjudicate the proposed corrections to one positional operand using the original sender declaration. Check the indicated index against the ordered type column. Distinguish applicability of the whole message from presence inside a transmitted message. Identify what the transmitted value measures separately from any related physical action. Check the original count, explicit omission clauses and competing qualifications. Reply {"entailed":true} only when the cited source supports every proposed change and excludes the competing interpretation. Otherwise reply {"entailed":false}."#;
        let Some((offer, prior)) = self.current_formalization(entity) else {
            return Ok(());
        };
        let Some(message) = self
            .ir
            .message_index
            .as_ref()
            .and_then(|index| index.get(entity))
        else {
            return Ok(());
        };
        let catalogue = message_catalogue::Catalogue::from_graph(&self.ir.graph);
        let Some((_, count, column)) = catalogue.counted_position_column(message) else {
            return Ok(());
        };
        let units = catalogue.unit_conflict(message, &prior.records, &offer.subject());
        let work = offer.position_corrections(&prior, count, column, units.as_ref(), |n| {
            catalogue.observes_optional_position(message, n)
        });
        for correction in work {
            if only_position.is_some_and(|n| n != correction.index) {
                continue;
            }
            let mut target = format!("position_qualification:{entity}:{}", correction.index);
            let fingerprint = extraction_fingerprint(&correction.context, &[REVIEW]);
            let (field, context) = if self.refinement_finished(&target, &fingerprint) {
                if !matches!(
                    self.exhausted_reason(&target, &fingerprint).as_deref(),
                    Some("independent_payload_review_rejected" | "invalid_payload_review_response")
                ) {
                    continue;
                }
                let original = &prior.records[&correction.id];
                let Some((next, field, context)) =
                    correction.properties.iter().find_map(|property| {
                        let (field, context) = correction.single_property(original, property)?;
                        let key =
                            format!("position_property:{entity}:{}:{property}", correction.index);
                        let material = extraction_fingerprint(&context, &[REVIEW]);
                        (!self.refinement_finished(&key, &material))
                            .then_some((key, field, context))
                    })
                else {
                    continue;
                };
                target = next;
                (field, context)
            } else {
                (correction.field, correction.context)
            };
            let mut candidate = prior.clone();
            candidate.records.insert(correction.id, field);
            self.audit_payload_change(
                entity,
                prior,
                PayloadAudit {
                    target,
                    context,
                    prompt: REVIEW,
                    note: "reviewed_existing_position_qualifications",
                    candidate,
                },
            )?;
            break;
        }
        Ok(())
    }

    fn recover_position(
        &mut self,
        entity: &str,
        only_position: Option<usize>,
    ) -> Result<bool, super::super::super::WorkflowResult> {
        use message_formalization::position::{EXTRACT, JOINED_REVIEW, REVIEW};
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
        let columns = catalogue.counted_position_column(message);
        let joined = columns
            .is_none()
            .then(|| catalogue.joined_contract(message))
            .flatten();
        let Some(count) = columns
            .map(|(count, _, _)| count)
            .or_else(|| joined.as_ref().map(|entry| entry.count))
        else {
            return Ok(false);
        };
        let review_prompt = if joined.is_some() {
            JOINED_REVIEW
        } else {
            REVIEW
        };
        let positions = joined.as_ref().map_or_else(
            || offer.missing_positions(&prior, count),
            |entry| {
                message_catalogue::fragmented::needed_positions(
                    entry,
                    &offer.subject(),
                    &prior.records,
                )
            },
        );
        for index in positions {
            if only_position.is_some_and(|n| n != index) {
                continue;
            }
            let task = match (&joined, columns) {
                (Some(entry), _) => offer.joined_position_task(&prior, index, entry),
                (_, Some((_, count_span, column))) => {
                    offer.position_task(&prior, index, count, count_span, column)
                }
                _ => None,
            };
            let Some(task) = task else { continue };
            let target = format!("positional_field:{entity}:{index}");
            let mut profile = vec![
                task.source_proposal.as_deref().unwrap_or(EXTRACT),
                review_prompt,
            ];
            if joined.is_some() || task.measured_prefix {
                profile.push(message_framing::REVIEW_JSON);
            }
            let fingerprint = extraction_fingerprint(&task.context, &profile);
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
            let result = result.and_then(|(candidate, context)| {
                let subject = offer.subject();
                if joined.is_some()
                    && prior
                        .records
                        .contains_key(&format!("{subject}:payload_contract"))
                    && candidate
                        .records
                        .keys()
                        .any(|id| !prior.records.contains_key(id))
                {
                    // Preserve the independently reviewed new binding. A stale
                    // aggregate must pass source coverage and layout review again.
                    let reopened = partial_parameter_refinement(&prior, candidate)
                        .ok_or("cannot_reopen_reviewed_or_dependent_payload")?;
                    Ok((reopened, context))
                } else {
                    Ok((candidate, context))
                }
            });
            let calls = self.calls() - before;
            *self.stage_calls.entry(target.clone()).or_default() += calls;
            let (issues, outcome) = match result {
                Ok((candidate, context)) => {
                    if self.review_payload_change(
                        entity,
                        prior.clone(),
                        PayloadAudit {
                            target: format!("positional_field_audit:{entity}:{index}"),
                            prompt: review_prompt,
                            context,
                            note: "independently_reviewed_positional_field",
                            candidate,
                        },
                        joined.is_some() || task.measured_prefix,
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
        for work in Work::from_properties(self.properties(catalogue, entity, message)) {
            let target = work.target(entity);
            let strategy = work.strategy;
            let bindings = &work.properties;
            let fingerprint = self.obligation_material(entity, &work, &material);
            let outcome = self.scans.get(&target, &fingerprint);
            let attempts: BTreeMap<_, _> = self
                .checkpoint
                .message_completion_attempts
                .iter()
                .filter(|(id, _)| work.includes_attempt(entity, id))
                .collect();
            let details:BTreeMap<_,_>=attempts.iter().map(|(id,attempt)|(*id,json!({
                "outcome":attempt.outcome, "issues":attempt.issues, "attempt_fingerprint":attempt.fingerprint,
                "profile_compatible":attempt.matches_inference_profile(&self.inference_profile), "prior_outcomes":attempt.previous_decisions,
                "previous_decisions":attempt.previous_decisions.keys().collect::<Vec<_>>(),
                "source":if self.updated_decisions.contains(*id) {"this_invocation"} else {"checkpoint"},
                "current_provider_calls":self.stage_calls.get(*id).copied().unwrap_or_default(),
                "audit_cache_hits":self.audit_reuse.get(*id).copied().unwrap_or_default()
            }))).collect();
            let receipts: BTreeMap<_, _> = attempts
                .iter()
                .map(|(id, attempt)| (*id, &attempt.outcome))
                .collect();
            let subject = message_formalization::subject(entity);
            let existing:BTreeMap<_,_>=self.ir.message_semantics.iter().filter(|(id,r)|
                matches!(r.finding.supported_fact(),Some(Fact::Parameter{message,binding,..}) if message==&subject && work.describes_field(id,binding))).collect();
            let statuses = attempts
                .values()
                .filter_map(|a| match &a.outcome {
                    AttemptOutcome::Exhausted { reason }
                    | AttemptOutcome::Interrupted { reason }
                    | AttemptOutcome::Invalidated { reason } => Some(reason.as_str()),
                    _ => None,
                })
                .collect::<BTreeSet<_>>();
            let properties: BTreeMap<_, _> = bindings
                .iter()
                .map(|binding| {
                    let key = format!("{target}:{binding}");
                    (key, json!({"binding":binding, "strategy":strategy}))
                })
                .collect();
            let disposition = if message.resolved_declarations().is_none()
                || catalogue.authority_gap(message).is_some()
            {
                "waiting_for_operative_declaration"
            } else {
                match outcome {
                    Some(ScanDisposition::PriorScopedDecisionsAvailable) => {
                        "prior_scoped_decisions_available"
                    }
                    Some(ScanDisposition::WaitingForSourceOrPrerequisite) => {
                        "waiting_for_source_or_prerequisite"
                    }
                    None => "unexamined_on_current_material",
                }
            };
            report.insert(target, json!({"properties":bindings,"obligations":properties,
                "dependency_fingerprint":fingerprint, "scan_outcome":outcome, "disposition":disposition,
                "remaining_review_reasons":statuses, "existing_fields":existing, "attempt_details":details,
                "attempts":receipts, "source_cells":source_cells, "source_declarations":message.declarations}));
        }
        json!(report)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/workflows/message_completion_obligations_test.rs"]
mod tests;
