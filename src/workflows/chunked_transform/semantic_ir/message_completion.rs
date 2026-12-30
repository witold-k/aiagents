// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Schedule source-bound formalization from the document's projected identities.

use super::super::message_discovery::CatalogueRun;
use super::*;
use crate::workflows::message_semantics::{Fact, Finding, Literal};
use serde_json::{Value, json};
use simplelexer::tablelexer::DocumentAnalysis;
use std::path::PathBuf;
use std::time::Duration;

#[path = "message_completion/obligations.rs"]
mod obligations;

const MAX_ADDITIONAL_LOCAL_PASSES: usize = 32;

#[derive(Debug)]
pub(in super::super) struct DocumentMessageOptions {
    pub destination: PathBuf,
    pub allow_model_supported: bool,
    pub generate: bool,
    pub request_status: Option<RequestStatusPolicy>,
    pub max_calls: usize,
    pub max_passes: usize,
    continue_focused: bool,
    pub max_seconds: u64,
    pub catalogue_tables: Option<usize>,
    pub catalogue_calls: usize,
}

impl DocumentMessageOptions {
    pub(in super::super) fn parse(options: &[String]) -> Result<Option<Self>, String> {
        if options.len() == 1 && options[0] == "--extract-only" {
            return Ok(None);
        }
        let mut result = Self {
            destination: PathBuf::from("generated"),
            allow_model_supported: true,
            generate: true,
            request_status: None,
            max_calls: 1024,
            max_passes: 3,
            continue_focused: true,
            max_seconds: 900,
            catalogue_tables: None,
            catalogue_calls: 64,
        };
        let mut args = options.iter().map(String::as_str);
        let mut seen = BTreeSet::new();
        while let Some(flag) = args.next() {
            if !seen.insert(flag) {
                return Err(format!("Repeated document workflow option {flag}"));
            }
            match flag {
                "--allow-model-supported" | "--reviewed-only" => {
                    if seen.contains("--allow-model-supported") && seen.contains("--reviewed-only")
                    {
                        return Err("Choose one assurance policy".into());
                    }
                    result.allow_model_supported = flag == "--allow-model-supported";
                    continue;
                }
                "--no-codegen" => {
                    result.generate = false;
                    continue;
                }
                _ => {}
            }
            let value = args
                .next()
                .ok_or_else(|| format!("Missing value for {flag}"))?;
            let number = || {
                value
                    .parse::<usize>()
                    .map_err(|error| format!("{flag}: {error}"))
            };
            match flag {
                "--document-wide" if !value.is_empty() && !value.starts_with("--") => {
                    result.destination = PathBuf::from(value);
                }
                "--message-calls" => result.max_calls = number()?,
                "--message-passes" => {
                    result.max_passes = number()?;
                    result.continue_focused = false;
                }
                "--message-seconds" => {
                    result.max_seconds = value
                        .parse::<u64>()
                        .map_err(|error| format!("{flag}: {error}"))?
                }
                "--catalogue-tables" => result.catalogue_tables = Some(number()?),
                "--catalogue-calls" => result.catalogue_calls = number()?,
                "--request-status-policy" => {
                    let value = value
                        .parse::<u64>()
                        .map_err(|error| format!("{flag}: {error}"))?;
                    let reason = args
                        .next()
                        .filter(|reason| !reason.trim().is_empty())
                        .ok_or("Supply a reason for the outgoing request status policy")?
                        .into();
                    result.request_status = Some(RequestStatusPolicy { value, reason });
                }
                _ => return Err(format!("Unknown document workflow option {flag}")),
            }
        }
        Ok(Some(result))
    }

    pub(in super::super) fn inference_duration(&self) -> Duration {
        Duration::from_secs(self.max_seconds)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PayloadAuditVerdict {
    entailed: bool,
}

struct PayloadAudit {
    target: String,
    prompt: &'static str,
    context: String,
    note: &'static str,
    candidate: FormalizationReview,
}

struct Completion<'a, 'llm> {
    ir: &'a mut SemanticIr,
    checkpoint: &'a mut ExtractionCheckpoint,
    checkpoint_path: &'a Path,
    llm: &'a LlmCall<'llm>,
    source: &'a str,
    source_analysis: DocumentAnalysis<'a>,
    source_layout: Vec<super::super::logical_rows::LogicalTable<'a>>,
    inference_profile: String,
    source_relationships: BTreeMap<String, Record>,
    decision_revision: usize,
    updated_decisions: BTreeSet<String>,
    scans: obligations::Scans,
    audit_reuse: BTreeMap<String, usize>,
    stage_calls: BTreeMap<String, usize>,
    blocked: BTreeMap<String, String>,
    last_local_material: BTreeMap<String, String>,
    last_shared_material: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
enum LocalPriority {
    Authority,
    WireCloseToReady,
    PayloadCloseToReady,
    StructuredPayload,
    LocalContract,
}

fn local_priority(
    ir: &SemanticIr,
    catalogue: &message_catalogue::Catalogue<'_>,
    entity: &str,
    message: &MessageProjection,
) -> LocalPriority {
    use message_projection::RequirementStatus;
    let subject = message_formalization::subject(entity);
    let ownership = message_projection::ownership_status(ir, entity, true);
    let operative = message_wire_rust::fact(ir, &format!("{subject}:operative")).is_some();
    if ir
        .message_semantics
        .contains_key(&format!("{subject}:authority_issue"))
    {
        LocalPriority::Authority
    } else if operative
        && ownership == RequirementStatus::Resolved
        && matches!(
            message_wire_rust::fact(ir, message_wire::SYNTAX_RECORD),
            Some(Fact::TextWireSyntax {
                layout: Some(_),
                ..
            })
        )
        && message_wire_rust::fact(
            ir,
            &message_wire::record_id(&format!("{}{entity}", message_wire::CODEC_PREFIX)),
        )
        .is_none()
    {
        LocalPriority::WireCloseToReady
    } else if matches!(
        message.wire_discriminator,
        Some(message_identifier::IdentifierAssessment::ModelSupported { .. })
    ) && operative
        && matches!(
            ownership,
            RequirementStatus::Missing | RequirementStatus::Unresolved
        )
    {
        LocalPriority::PayloadCloseToReady
    } else if !catalogue.indexed_slots(message).is_empty()
        || !catalogue.named_slots(message).is_empty()
        || catalogue.numeric_shape_signal(message).0
    {
        LocalPriority::StructuredPayload
    } else {
        LocalPriority::LocalContract
    }
}

#[derive(PartialEq, Eq)]
struct CompletionProgress {
    records: BTreeMap<String, Record>,
    discriminators: BTreeMap<String, message_identifier::IdentifierAssessment>,
    attempts: BTreeMap<String, (String, AttemptOutcome)>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct PriorDecision {
    fingerprint: String,
    inference_profile: Option<String>,
    outcome: AttemptOutcome,
    issues: Vec<String>,
    provider_calls: usize,
}

#[derive(Debug, Deserialize, Serialize)]
pub(in super::super) struct CompletionAttempt {
    fingerprint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inference_profile: Option<String>,
    invocations: usize,
    provider_calls: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    issues: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending_framing: Option<message_framing::FramingProgress>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    previous_decisions: BTreeMap<String, PriorDecision>,
    outcome: AttemptOutcome,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "status", rename_all = "snake_case")]
enum AttemptOutcome {
    Admitted {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        binding: Option<String>,
    },
    Exhausted {
        reason: String,
    },
    Interrupted {
        reason: String,
    },
    Invalidated {
        reason: String,
    },
}

#[derive(Default, Serialize)]
struct AttemptCounts {
    admitted: usize,
    exhausted: usize,
    interrupted: usize,
    invalidated: usize,
}

impl AttemptCounts {
    fn from_outcomes<'a>(outcomes: impl IntoIterator<Item = &'a AttemptOutcome>) -> Self {
        let mut counts = Self::default();
        for outcome in outcomes {
            match outcome {
                AttemptOutcome::Admitted { .. } => counts.admitted += 1,
                AttemptOutcome::Exhausted { .. } => counts.exhausted += 1,
                AttemptOutcome::Interrupted { .. } => counts.interrupted += 1,
                AttemptOutcome::Invalidated { .. } => counts.invalidated += 1,
            }
        }
        counts
    }
}

fn compatible_profile(stored: &str, current: &str) -> bool {
    stored == current
        || current
            .strip_prefix("v2/")
            .and_then(|tail| tail.split_once('/'))
            .is_some_and(|(legacy, _)| stored == legacy)
}

impl CompletionAttempt {
    fn matches_inference_profile(&self, profile: &str) -> bool {
        self.inference_profile
            .as_deref()
            .is_none_or(|saved| compatible_profile(saved, profile))
    }

    fn exhausted_reason(&self, fingerprint: &str, profile: &str) -> Option<&str> {
        match &self.outcome {
            AttemptOutcome::Exhausted { reason }
                if self.fingerprint == fingerprint && self.matches_inference_profile(profile) =>
            {
                Some(reason)
            }
            _ => None,
        }
    }

    pub(super) fn admits(
        &self,
        offer: &message_wire::WireOffer<'_>,
        ir: &SemanticIr,
        record: Option<&Record>,
    ) -> bool {
        match &self.outcome {
            AttemptOutcome::Admitted {
                binding: Some(binding),
            } => {
                *binding == offer.admission_fingerprint(ir)
                    || *binding == offer.previous_admission_fingerprint()
                    || offer.matches_legacy_codec_binding(record, binding, true)
            }
            AttemptOutcome::Admitted { binding: None } => {
                self.fingerprint == offer.previous_attempt_fingerprint()
                    || offer.matches_legacy_codec_binding(record, &self.fingerprint, false)
            }
            _ => false,
        }
    }

    pub(super) fn admitted(&self) -> bool {
        matches!(self.outcome, AttemptOutcome::Admitted { .. })
    }
}

fn refinement_finished(
    attempt: Option<&CompletionAttempt>,
    legacy: Option<&FormalizationReview>,
    fingerprint: &str,
    profile: &str,
) -> bool {
    match attempt {
        Some(attempt) => {
            attempt.fingerprint == fingerprint
                && (attempt.admitted() || attempt.exhausted_reason(fingerprint, profile).is_some())
        }
        None => legacy.is_some_and(|review| review.fingerprint == fingerprint),
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub(in super::super) struct PendingCompletion {
    inference_profile: String,
    responses: Vec<crate::runtimetools::llmcall::TextResponseReceipt>,
}

pub(super) fn inference_profile(llm: &LlmCall<'_>) -> String {
    let model = extraction_fingerprint(llm.text_model(), &[&llm.max_tokens().to_string()]);
    let provider = extraction_fingerprint(llm.text_provider(), &[]);
    format!("v2/{model}/{provider}")
}

impl SemanticIr {
    pub(in super::super) fn complete_document_messages(
        &mut self,
        checkpoint: &mut ExtractionCheckpoint,
        checkpoint_path: &Path,
        source: &str,
        llm: &LlmCall<'_>,
        settings: &DocumentMessageOptions,
        catalogue: CatalogueRun,
    ) -> Result<(Value, Option<LlmCallResult>), super::super::WorkflowResult> {
        use super::super::WorkflowResult;
        let catalogue_time = catalogue
            .budget
            .map(|status| {
                Duration::from_millis(u64::try_from(status.elapsed_ms).unwrap_or(u64::MAX))
            })
            .unwrap_or_default();
        let duration = settings.inference_duration().saturating_sub(catalogue_time);
        let llm = llm.bounded_text(settings.max_calls, duration);
        let inference_profile = inference_profile(&llm);
        if let Some(pending) = &checkpoint.pending_message_completion
            && compatible_profile(&pending.inference_profile, &inference_profile)
        {
            llm.restore_text_responses(&pending.responses);
        }
        let source_analysis = DocumentAnalysis::parse(source);
        let source_layout = super::super::logical_rows::reconstruct(&source_analysis);
        let source_relationships = message_wire::source_relationships(self);
        let mut completion = Completion {
            source_relationships,
            ir: self,
            checkpoint,
            checkpoint_path,
            llm: &llm,
            source,
            source_analysis,
            source_layout,
            inference_profile,
            decision_revision: 0,
            updated_decisions: BTreeSet::new(),
            scans: obligations::Scans::default(),
            audit_reuse: BTreeMap::new(),
            stage_calls: BTreeMap::new(),
            blocked: BTreeMap::new(),
            last_local_material: BTreeMap::new(),
            last_shared_material: None,
        };
        let before_records: BTreeSet<_> = completion.ir.message_semantics.keys().cloned().collect();
        let before = before_records.len();
        let coverage_before = completion.semantic_coverage();
        let cached = completion.checkpoint.message_formalization_reviews.len()
            + completion.checkpoint.message_identifier_reviews.len();
        let mut passes = 0;
        let mut semantic_passes = 0;
        let mut strategy_only_passes = 0;
        let mut focused_passes = 0;
        let mut local_rescans = 0;
        let mut adaptive_passes = 0;
        let mut added_records = 0;
        let mut changed_records = 0;
        let mut removed_records = 0;
        let mut interruption = catalogue.interruption;
        let mut stop = if interruption.is_some() {
            "catalogue_interrupted"
        } else {
            "pass_limit"
        };
        while interruption.is_none() {
            let focused = if passes < settings.max_passes {
                None
            } else if settings.continue_focused {
                let pending = completion.pending_focused_entities();
                let affected =
                    completion.affected_local_entities(&completion.focused_entities(false));
                if pending.is_empty() && affected.is_empty() && !completion.shared_needs_review() {
                    if adaptive_passes > 0 {
                        stop = "focused_strategies_at_fixed_point";
                    } else {
                        stop = "no_progress";
                    }
                    break;
                }
                if adaptive_passes == MAX_ADDITIONAL_LOCAL_PASSES {
                    break;
                }
                adaptive_passes += 1;
                focused_passes += usize::from(!pending.is_empty());
                local_rescans += usize::from(!affected.is_empty());
                Some((pending, affected))
            } else {
                break;
            };
            let before_pass = completion.progress();
            passes += 1;
            let result = match focused {
                Some((pending, affected)) => completion
                    .run_focused_pass(pending)
                    .and_then(|()| completion.pass(Some(&affected))),
                None => completion.pass(None),
            };
            match result {
                Ok(()) => {}
                Err(WorkflowResult::LlmCallResult(LlmCallResult::TextBudgetExhausted(reason))) => {
                    completion.save_pending_responses();
                    stop = reason;
                    break;
                }
                Err(WorkflowResult::LlmCallResult(error @ LlmCallResult::RequestError(_))) => {
                    completion.save_pending_responses();
                    stop = "inference_interrupted";
                    interruption = Some(error);
                    break;
                }
                Err(error) => {
                    completion.save_pending_responses();
                    return Err(error);
                }
            }
            let after_pass = completion.progress();
            for (id, current) in &after_pass.records {
                match before_pass.records.get(id) {
                    None => added_records += 1,
                    Some(previous) if previous != current => changed_records += 1,
                    _ => {}
                }
            }
            removed_records += before_pass
                .records
                .keys()
                .filter(|id| !after_pass.records.contains_key(*id))
                .count();
            if before_pass.records != after_pass.records
                || before_pass.discriminators != after_pass.discriminators
            {
                semantic_passes += 1;
            } else if before_pass.attempts != after_pass.attempts {
                strategy_only_passes += 1;
            } else {
                let more_work = !completion.pending_focused_entities().is_empty()
                    || !completion.affected_local_entities(&[]).is_empty()
                    || completion.shared_needs_review();
                if !more_work {
                    stop = if adaptive_passes > 0 {
                        "focused_strategies_at_fixed_point"
                    } else {
                        "no_progress"
                    };
                    break;
                }
                if !settings.continue_focused && passes >= settings.max_passes {
                    stop = "pass_limit";
                    break;
                }
            }
        }
        if matches!(
            stop,
            "no_progress" | "pass_limit" | "focused_strategies_at_fixed_point"
        ) {
            completion.checkpoint.pending_message_completion = None;
        }
        completion
            .ir
            .validate_graph(source, None)
            .map_err(WorkflowResult::Error)?;
        if completion.checkpoint.catalogue_discovery.stop
            != Some(super::super::message_discovery::DiscoveryStop::Complete)
        {
            let catalogue = message_catalogue::Catalogue::from_graph(&completion.ir.graph);
            completion.checkpoint.catalogue_discovery.priority_tables =
                catalogue.discovery_priorities(source, completion.ir);
        }
        let remaining = completion.message_outcomes(&before_records);
        let mut blockers = BTreeMap::<_, usize>::new();
        for outcome in remaining
            .as_object()
            .into_iter()
            .flatten()
            .map(|(_, outcome)| outcome)
        {
            if let Some(reason) = outcome["primary_blocker"].as_str() {
                *blockers.entry(reason).or_default() += 1;
            }
        }
        let termination = match stop {
            "no_progress" => "scheduled_strategies_at_fixed_point",
            "focused_strategies_at_fixed_point" => "focused_strategies_at_fixed_point",
            "pass_limit" if settings.continue_focused => "adaptive_pass_budget_exhausted",
            "pass_limit" => "pass_budget_exhausted",
            "catalogue_interrupted" | "inference_interrupted" => "provider_interrupted",
            _ => "inference_budget_exhausted",
        };
        let unresolved_messages: usize = blockers
            .iter()
            .filter(|(reason, _)| {
                !matches!(
                    **reason,
                    "reserved_declaration" | "illustrative_occurrence" | "supplemental_reference"
                )
            })
            .map(|(_, count)| count)
            .sum();
        let mut requirement_statuses = BTreeMap::<&str, usize>::new();
        let mut findings_by_state = BTreeMap::<&str, usize>::new();
        for row in remaining
            .as_object()
            .into_iter()
            .flatten()
            .map(|(_, row)| row)
        {
            for (_, status) in row["operative_requirements"]
                .as_object()
                .into_iter()
                .flatten()
            {
                if let Some(status) = status.as_str() {
                    *requirement_statuses.entry(status).or_default() += 1;
                }
            }
            for (state, ids) in row["open_findings"].as_object().into_iter().flatten() {
                *findings_by_state.entry(state).or_default() += ids.as_array().map_or(0, Vec::len);
            }
        }
        let open_requirements: usize = requirement_statuses
            .iter()
            .filter(|(state, _)| !matches!(**state, "resolved" | "not_applicable"))
            .map(|(_, count)| count)
            .sum();
        let tracked_state = if requirement_statuses.is_empty() {
            "no_applicable_requirements_measured"
        } else if open_requirements > 0 {
            "open_requirements"
        } else {
            "tracked_operative_requirements_resolved"
        };
        let mut exhausted_reasons = BTreeMap::<_, usize>::new();
        let mut review_diagnostics = BTreeMap::<_, usize>::new();
        for attempt in completion.checkpoint.message_completion_attempts.values() {
            if let AttemptOutcome::Exhausted { reason } = &attempt.outcome
                && let Some(kind) = reason.split([':', ',']).next()
            {
                *exhausted_reasons.entry(kind).or_default() += 1;
            }
            for issue in &attempt.issues {
                *review_diagnostics.entry(issue).or_default() += 1;
            }
        }
        let mut failure_classes = BTreeMap::<_, usize>::new();
        for (target, attempt) in &completion.checkpoint.message_completion_attempts {
            let AttemptOutcome::Exhausted { reason } = &attempt.outcome else {
                continue;
            };
            let category = if reason.contains("invalid_response_schema")
                || reason.contains("invalid_payload_review_response")
                || attempt
                    .issues
                    .iter()
                    .any(|issue| issue.contains("response_schema"))
            {
                "response_schema_failure"
            } else if reason.contains("review_reject")
                || attempt
                    .issues
                    .iter()
                    .any(|issue| issue.contains("review_reject"))
            {
                "independent_review_rejection"
            } else if reason.contains("missing_source_evidence") {
                "missing_source_evidence"
            } else if reason.contains("unsupported_family_value_domain")
                || reason.contains("unsupported_layout")
            {
                "unsupported_representation"
            } else if target.starts_with("source_cardinality") {
                "unresolved_cardinality_repair"
            } else {
                "strategy_exhausted"
            };
            *failure_classes.entry(category).or_default() += 1;
        }
        let admitted_with_note = |note: &str| {
            completion
                .checkpoint
                .message_completion_attempts
                .values()
                .filter(|attempt| {
                    matches!(attempt.outcome, AttemptOutcome::Admitted { .. })
                        && attempt.issues.iter().any(|issue| issue == note)
                })
                .count()
        };
        let pending_properties = completion.pending_focused_entities();
        let coverage_after = completion.semantic_coverage();
        let termination_class = obligations::stop_class(
            termination,
            open_requirements,
            &findings_by_state,
            &coverage_after,
        );
        let dispositions = obligations::remaining_dispositions(&remaining);
        let termination_class = obligations::scoped_stop_class(
            termination_class,
            pending_properties.len(),
            &dispositions,
        );
        let syntax = completion
            .ir
            .message_semantics
            .get(message_wire::SYNTAX_RECORD);
        let (short, tail, comment) = match syntax.and_then(|record| record.finding.supported_fact())
        {
            Some(Fact::TextWireSyntax {
                short,
                tail,
                comment,
                ..
            }) => (
                *short,
                *tail,
                super::message_comment_grammar::effective(
                    &completion.ir.message_semantics,
                    *comment,
                ),
            ),
            _ => (None, None, None),
        };
        let receive_attempt = completion
            .checkpoint
            .message_completion_attempts
            .get(message_wire::SYNTAX_TARGET);
        let report = json!({
            "stop": stop,
            "passes": passes,
            "termination": {
                "kind": termination,
                "classification":termination_class,
                "tracked_requirement_state": tracked_state,
                "operative_requirements_by_status": requirement_statuses,
                "open_operative_requirements": open_requirements,
                "message_findings_by_state": findings_by_state,
                "explicit_resource_exhaustion": matches!(termination, "adaptive_pass_budget_exhausted" | "pass_budget_exhausted" | "inference_budget_exhausted"),
                "pending_focused_entities": pending_properties,
                "property_dispositions":dispositions,
                "messages_by_primary_blocker": blockers,
                "messages_with_open_requirements": unresolved_messages,
                "semantic_change_passes": semantic_passes,
                "strategy_only_passes": strategy_only_passes,
                "focused_continuation_passes": focused_passes,
                "local_dependency_rescan_passes": local_rescans,
                "exhausted_attempts_by_reason": exhausted_reasons,
                "exhausted_attempts_by_failure_class": failure_classes,
                "shared_text_framing": {
                    "complete": matches!(message_wire_rust::fact(completion.ir,message_framing::RECORD), Some(Fact::Framing { .. })),
                    "retained_properties": completion.ir.message_semantics.keys().filter(|id|message_framing::is_property(id)).collect::<Vec<_>>(),
                    "receive_policies": {
                        "complete": short.is_some() && tail.is_some() && comment.is_some(),
                        "short_message": short,
                        "trailing_fields": tail,
                        "comment_body": comment,
                        "syntax_evidence": syntax.map(|record| &record.evidence),
                        "shared_syntax_attempt": receive_attempt.map(|attempt| json!({
                            "fingerprint": attempt.fingerprint,
                            "outcome": attempt.outcome,
                            "issues": attempt.issues,
                        })),
                    },
                },
            },
            "semantic_record_changes_across_completed_passes": {
                "added": added_records,
                "revised": changed_records,
                "withdrawn": removed_records,
            },
            "typed_records_before": before,
            "typed_records_after": completion.ir.message_semantics.len(),
            "semantic_coverage": {
                "before": coverage_before,
                "after": coverage_after,
            },
            "checkpointed_review_attempts_at_start": cached,
            "catalogue_admission": catalogue.budget,
            "catalogue_progress": completion.checkpoint.catalogue_discovery.summary(),
            "model": completion.llm.text_model(),
            "formalization": completion.llm.text_budget_status(),
            "calls_by_stage": completion.stage_calls,
            "source_grounded_repairs": {
                "propagated_text_selectors": admitted_with_note("selector_propagated_from_catalogue_and_grammar"),
                "named_layouts": admitted_with_note("source_bound_named_layout_repair"),
                "reconciled_named_positions": admitted_with_note("source_reconciled_named_position"),
                "positional_qualifications": admitted_with_note("source_bound_positional_qualification_repair"),
                "positional_defaults": admitted_with_note("source_bound_positional_default_repair"),
                "optional_positions": admitted_with_note("source_bound_optional_positions_repair"),
                "numeric_positions": admitted_with_note("source_bound_numeric_positions_repair"),
                "units": admitted_with_note("source_bound_unit_repair"),
                "required_presence": admitted_with_note("source_bound_required_presence_repair"),
                "partitioned_presence": admitted_with_note("source_partitioned_presence_repair") + admitted_with_note("independently_confirmed_primary_field_list") + admitted_with_note("independently_reviewed_presence_counterexamples"),
                "explicit_named_presence": admitted_with_note("source_bound_named_presence_repair"),
                "named_qualifications": admitted_with_note("source_bound_named_qualification_repair"),
                "named_enumerations": admitted_with_note("source_bound_named_enumeration_repair"),
                "structurally_bound_field_values": admitted_with_note("value_interpreted_for_structurally_bound_field"),
                "indexed_family_fragments": admitted_with_note("independently_reviewed_indexed_family"),
                "composed_payloads": admitted_with_note("independently_reviewed_payload_composition") + admitted_with_note("composed_from_independent_field_domains"),
            },
            "checkpointed_attempts_by_status": AttemptCounts::from_outcomes(
                completion.checkpoint.message_completion_attempts.values().map(|attempt| &attempt.outcome)
            ),
            "attempts": completion.checkpoint.message_completion_attempts,
            "decisions_updated_this_invocation": completion.updated_decisions,
            "independent_audit_cache_hits": completion.audit_reuse,
            "review_diagnostics": review_diagnostics,
            "unavailable_stages": completion.blocked,
            "message_outcomes": remaining,
        });
        Ok((report, interruption))
    }
}

impl<'document> Completion<'document, '_> {
    fn save_pending_responses(&mut self) {
        let responses = self.llm.resumable_text_responses();
        self.checkpoint.pending_message_completion =
            (!responses.is_empty()).then(|| PendingCompletion {
                inference_profile: self.inference_profile.clone(),
                responses,
            });
    }

    fn progress(&self) -> CompletionProgress {
        CompletionProgress {
            records: self.ir.message_semantics.clone(),
            discriminators: self
                .ir
                .message_index
                .iter()
                .flatten()
                .filter_map(|(id, projection)| {
                    Some((id.clone(), projection.wire_discriminator.clone()?))
                })
                .collect(),
            attempts: self
                .checkpoint
                .message_completion_attempts
                .iter()
                .map(|(key, attempt)| {
                    (
                        key.clone(),
                        (attempt.fingerprint.clone(), attempt.outcome.clone()),
                    )
                })
                .collect(),
        }
    }

    fn pending_focused_entities(&self) -> Vec<String> {
        self.focused_entities(true)
    }

    fn focused_entities(&self, include_properties: bool) -> Vec<String> {
        let catalogue = message_catalogue::Catalogue::from_graph(&self.ir.graph);
        let mut pending = self
            .ir
            .message_index
            .iter()
            .flatten()
            .filter_map(|(entity, message)| {
                let qualification = format!("named_parameter_qualification:{entity}:");
                if message.resolved_declarations().is_none()
                    || catalogue.authority_gap(message).is_some()
                {
                    return None;
                }
                let variants = self
                    .ir
                    .payload_alternatives(&message_formalization::subject(entity));
                if matches!(
                    variants,
                    Some((
                        _,
                        _,
                        crate::workflows::message_semantics::VariantResolution::Disjoint
                    ))
                ) {
                    return None;
                }
                let untried = variants.is_none()
                    && self
                        .current_formalization(entity)
                        .is_some_and(|(offer, prior)| {
                            offer
                                .named_fields_needing_review(&prior)
                                .into_iter()
                                .any(|key| {
                                    self.named_field_task(entity, key, &offer, &prior).is_some()
                                        || offer.named_qualification(&prior, key).is_some_and(
                                            |(context, _)| {
                                                let fingerprint = extraction_fingerprint(
                                                &context,
                                                &[message_formalization::NAMED_QUALIFICATION_AUDIT],
                                            );
                                                !self.refinement_finished(
                                                    &format!("{qualification}{key}"),
                                                    &fingerprint,
                                                )
                                            },
                                        )
                                })
                        });
                let turns = self
                    .checkpoint
                    .local_completion_turns
                    .get(entity)
                    .copied()
                    .unwrap_or_default();
                (untried
                    || include_properties
                        && self.has_pending_properties(entity, message, &catalogue))
                .then(|| {
                    (
                        turns,
                        local_priority(self.ir, &catalogue, entity, message),
                        entity.clone(),
                    )
                })
            })
            .collect::<Vec<_>>();
        pending.sort_unstable();
        pending.into_iter().map(|(_, _, entity)| entity).collect()
    }

    fn local_material(&self, entity: &str) -> String {
        let subject = message_formalization::subject(entity);
        let response = message_formalization::subject_for(
            entity,
            crate::workflows::message_semantics::PayloadDirection::Response,
        );
        let records =
            obligations::dependency_records(&self.ir.message_semantics, [&subject, &response]);
        let selector = self
            .ir
            .message_index
            .as_ref()
            .and_then(|index| index.get(entity))
            .and_then(|projection| projection.wire_discriminator.as_ref());
        let shared = [
            message_framing::RECORD,
            message_wire::SYNTAX_RECORD,
            message_packet_payload::RECORD,
            message_packet_header::RECORD,
        ]
        .map(|id| self.ir.message_semantics.get(id));
        let peers = obligations::configuration_inputs(
            &self.ir.message_semantics,
            &self.source_relationships,
            &subject,
        );
        let local = extraction_fingerprint(&json!([records, selector, shared]).to_string(), &[]);
        if peers.is_empty() {
            local
        } else {
            extraction_fingerprint(&local, &[&json!(peers).to_string()])
        }
    }

    // Shared offers depend on original graph witnesses (immutable during
    // completion), shared records and any retained framing properties.
    fn shared_material(&self) -> String {
        let dependencies: BTreeMap<_, _> = self
            .ir
            .message_semantics
            .iter()
            .filter(|(id, _)| {
                id.starts_with("message_semantic:document_") || message_framing::is_property(id)
            })
            .collect();
        extraction_fingerprint(&json!(dependencies).to_string(), &[])
    }

    fn shared_needs_review(&self) -> bool {
        self.last_shared_material
            .as_ref()
            .is_none_or(|last| *last != self.shared_material())
    }

    fn affected_local_entities(&self, focused: &[String]) -> BTreeSet<String> {
        self.last_local_material
            .iter()
            .filter(|(entity, material)| {
                !focused.contains(entity) && **material != self.local_material(entity)
            })
            .map(|(entity, _)| entity.clone())
            .collect()
    }

    /// Local semantic changes and new review decisions can be productive
    /// even when the exact provider response was already available.
    fn turn_mark(&self, entity: &str) -> (usize, usize, String) {
        (
            self.calls(),
            self.decision_revision,
            self.local_material(entity),
        )
    }

    fn run_focused_pass(
        &mut self,
        entities: Vec<String>,
    ) -> Result<(), super::super::WorkflowResult> {
        for entity in entities {
            let before = self.turn_mark(&entity);
            // Only a full local scan consumes the dirty dependency snapshot.
            let subject = message_formalization::subject(&entity);
            if self.ir.payload_alternatives(&subject).is_some() {
                let result = self.run_obligations(&entity);
                self.save_local_turn(entity, before)?;
                result?;
                continue;
            }
            let result = self.next_local_strategy(&entity, &subject);
            self.save_local_turn(entity, before)?;
            result?;
        }
        Ok(())
    }

    /// One recovery strategy (including its independent review) per turn.
    /// Cached and inapplicable strategies do not spend another entity's turn.
    fn next_local_strategy(
        &mut self,
        entity: &str,
        subject: &str,
    ) -> Result<(), super::super::WorkflowResult> {
        let before = self.turn_mark(entity);
        self.refine_named_qualification(entity)?;
        if self.turn_mark(entity) == before {
            self.refine_named_field(entity)?;
        }
        if self.turn_mark(entity) == before
            && !self.refine_complex(entity)?
            && self.turn_mark(entity) == before
        {
            self.refine_indexed_family(entity, None)?;
        }
        if self.turn_mark(entity) == before {
            self.refine_cardinality(entity, subject)?;
        }
        if self.turn_mark(entity) == before {
            self.compose_recovered_fields(entity, subject)?;
        }
        if self.turn_mark(entity) == before {
            self.run_obligations(entity)?;
        }
        Ok(())
    }

    fn pass(
        &mut self,
        selected: Option<&BTreeSet<String>>,
    ) -> Result<(), super::super::WorkflowResult> {
        use message_batch::ApplicationWireFormat::{Binary, Text};
        let exclusions = message_batch::format_exclusions(&self.ir.graph);
        let text_excluded = exclusions.contains_key(&(None, Text));
        let binary_excluded = exclusions.contains_key(&(None, Binary));
        let review_shared = selected.is_none() || self.shared_needs_review();
        if review_shared {
            self.last_shared_material = Some(self.shared_material());
        }
        for stage in [
            message_framing::TARGET,
            message_wire::SYNTAX_TARGET,
            message_packet_payload::TARGET,
            message_packet_header::TARGET,
            message_packet_roles::TARGET,
            message_packet_rules::SHARED,
            message_packet_rules::STREAM_TARGET,
            message_packet_rules::TRANSACTION_TARGET,
        ]
        .into_iter()
        .filter(|_| review_shared)
        {
            let excluded = match stage {
                message_framing::TARGET | message_packet_rules::STREAM_TARGET => false,
                message_wire::SYNTAX_TARGET => text_excluded,
                _ => binary_excluded,
            };
            if excluded {
                self.blocked
                    .insert(stage.into(), "source_format_not_applicable".into());
            } else {
                self.stage(stage)?;
            }
        }

        if selected.is_some_and(BTreeSet::is_empty) {
            return Ok(());
        }

        let catalogue = message_catalogue::Catalogue::from_graph(&self.ir.graph);
        let exclusions = message_batch::format_exclusions(&self.ir.graph);
        let binary = !binary_excluded
            && matches!(
                message_wire_rust::fact(self.ir, message_packet_payload::RECORD),
                Some(Fact::LengthDelimitedPayload { .. })
            );
        let text = !text_excluded
            && matches!(
                message_wire_rust::fact(self.ir, message_wire::SYNTAX_RECORD),
                Some(Fact::TextWireSyntax { .. })
            );
        let mut work = Vec::new();
        let mut eligible = BTreeSet::new();
        for (id, projection) in self.ir.message_index.iter().flatten() {
            if projection.resolved_declarations().is_none() {
                self.blocked
                    .insert(id.clone(), "unresolved_local_identity".into());
            } else if let Some(role) = catalogue.authority_gap(projection) {
                self.blocked.insert(id.clone(), format!("{role:?}"));
            } else {
                self.blocked.remove(id);
                eligible.insert(id.clone());
                if selected.is_some_and(|ids| !ids.contains(id)) {
                    continue;
                }
                let priority = local_priority(self.ir, &catalogue, id, projection);
                let turns = self
                    .checkpoint
                    .local_completion_turns
                    .get(id)
                    .copied()
                    .unwrap_or(0);
                let offset = id
                    .split(':')
                    .nth(1)
                    .and_then(|offset| offset.parse::<usize>().ok());
                work.push((
                    turns,
                    priority,
                    offset,
                    id.clone(),
                    text && !exclusions.contains_key(&(Some(id), Text)),
                    binary && !exclusions.contains_key(&(Some(id), Binary)),
                ));
            }
        }
        // Spend a turn on source evidence for less-served entries first.
        work.sort_unstable();
        for (_, _, _, entity, local_text, local_binary) in work {
            let before = self.turn_mark(&entity);
            self.last_local_material
                .insert(entity.clone(), before.2.clone());
            let result = self.complete_local(&entity, local_text, local_binary, &eligible);
            self.save_local_turn(entity, before)?;
            result?;
        }
        Ok(())
    }

    fn save_local_turn(
        &mut self,
        entity: String,
        before: (usize, usize, String),
    ) -> Result<(), super::super::WorkflowResult> {
        if self.turn_mark(&entity) != before {
            let turns = self
                .checkpoint
                .local_completion_turns
                .entry(entity)
                .or_default();
            *turns = turns.saturating_add(1);
            self.persist()?;
        }
        Ok(())
    }

    fn review_disputed_selector(
        &mut self,
        entity: &str,
    ) -> Result<(), super::super::WorkflowResult> {
        const AUDIT: &str = r#"An earlier independent classification called this exact row non-operative. Check its actual original caption, the definition in the selected row, all owned continuation cells, and the shared first-field grammar. Does this row explicitly allocate a current operative message with this exact case-sensitive selector in the identified column? Check the prior adverse finding. Reject a reserved identity, illustrative table, historical assignment, parameter value, or unresolved scope. A peer in this column alone cannot establish that this row is operative. Reply exactly {"entailed":true} or {"entailed":false}."#;
        let evidence = self
            .ir
            .message_index
            .as_ref()
            .and_then(|index| index.get(entity))
            .filter(|message| {
                matches!(
                    message.wire_discriminator,
                    Some(message_identifier::IdentifierAssessment::Unresolved {
                        issue: message_identifier::IdentifierIssue::SourceAuthority { .. }
                    })
                )
            })
            .and_then(|message| {
                message
                    .identifier_offer(&self.ir.graph, self.source)?
                    .disputed_catalogue_cell(self.ir, self.source, message)
            });
        let Some((context, review)) = evidence else {
            return Ok(());
        };
        let target = format!("disputed_selector_authority:{entity}");
        if !self.confirm_payload_check(&target, AUDIT, &context)? {
            if !matches!(
                self.exhausted_reason(&target, &extraction_fingerprint(&context, &[AUDIT]))
                    .as_deref(),
                Some("independent_payload_review_rejected" | "invalid_payload_review_response")
            ) {
                return Ok(());
            }
            let comparison = self
                .ir
                .message_index
                .as_ref()
                .and_then(|index| index.get(entity))
                .and_then(|msg| {
                    message_catalogue::Catalogue::from_graph(&self.ir.graph)
                        .allocation_comparison(msg, self.source)
                });
            let Some((context, expected)) = comparison else {
                return Ok(());
            };
            if !self.confirm_row_allocations(entity, &context, &expected)? {
                return Ok(());
            }
        }
        let reviews = &mut self.checkpoint.message_identifier_reviews;
        if let Some(prior) = reviews.insert(entity.into(), review.clone()) {
            let digest = extraction_fingerprint(&serde_json::json!(prior).to_string(), &[]);
            reviews.insert(format!("superseded_discriminator:{entity}:{digest}"), prior);
        }
        if let Some(message) = self
            .ir
            .message_index
            .as_mut()
            .and_then(|index| index.get_mut(entity))
        {
            message.wire_discriminator = Some(review.assessment);
        }
        self.persist()
    }

    /// Reopen a disputed classification using other independently identified
    /// rows in the physical table. The model sees only the original table data.
    fn confirm_row_allocations(
        &mut self,
        entity: &str,
        context: &str,
        expected: &BTreeMap<usize, String>,
    ) -> Result<bool, super::super::WorkflowResult> {
        use super::super::message_discovery::{ALLOCATION_CROSSCHECK, row_allocations};
        let target = format!("catalogue_allocation_crosscheck:{entity}");
        let fingerprint = extraction_fingerprint(
            context,
            &[ALLOCATION_CROSSCHECK, &json!(expected).to_string()],
        );
        if self.refinement_finished(&target, &fingerprint) {
            if self.exhausted_reason(&target, &fingerprint).as_deref()
                == Some("catalogue_row_name_includes_description")
            {
                return self.confirm_allocation_roles(entity, context, expected);
            }
            return Ok(self
                .checkpoint
                .message_completion_attempts
                .get(&target)
                .is_some_and(CompletionAttempt::admitted));
        }
        let before = self.calls();
        let reply = row_allocations(self.llm, context);
        let calls = self.calls() - before;
        *self.stage_calls.entry(target.clone()).or_default() += calls;
        let (accepted, outcome) = match reply {
            Ok(Some(actual)) if &actual == expected => {
                (true, AttemptOutcome::Admitted { binding: None })
            }
            Ok(Some(actual)) if descriptive_allocation_labels(&actual, expected) => (
                false,
                AttemptOutcome::Exhausted {
                    reason: "catalogue_row_name_includes_description".into(),
                },
            ),
            Ok(Some(_)) => (
                false,
                AttemptOutcome::Exhausted {
                    reason: "original_table_allocations_disagree".into(),
                },
            ),
            Ok(None) => (
                false,
                AttemptOutcome::Exhausted {
                    reason: "invalid_allocation_review_response".into(),
                },
            ),
            Err(error) => {
                self.interrupt_attempt(&target, fingerprint, calls, Vec::new(), &error, None)?;
                return Err(super::super::WorkflowResult::LlmCallResult(error));
            }
        };
        let retry_roles = matches!(&outcome,AttemptOutcome::Exhausted{reason} if reason=="catalogue_row_name_includes_description");
        self.finish_refinement(&target, fingerprint, calls, Vec::new(), outcome);
        self.persist()?;
        if retry_roles {
            return self.confirm_allocation_roles(entity, context, expected);
        }
        Ok(accepted)
    }

    /// The earlier review returned description words inside an identifier.
    /// Keep the exact cell binding fixed and independently classify all rows.
    fn confirm_allocation_roles(
        &mut self,
        entity: &str,
        context: &str,
        expected: &BTreeMap<usize, String>,
    ) -> Result<bool, super::super::WorkflowResult> {
        use super::super::message_discovery::{
            ALLOCATION_ROLES as REVIEW, ALLOCATION_ROLES_GRAMMAR as GRAMMAR,
        };
        let target = format!("catalogue_allocation_roles:{entity}");
        let fingerprint =
            extraction_fingerprint(context, &[REVIEW, GRAMMAR, &json!(expected).to_string()]);
        if self.refinement_finished(&target, &fingerprint) {
            return Ok(self
                .checkpoint
                .message_completion_attempts
                .get(&target)
                .is_some_and(CompletionAttempt::admitted));
        }
        let rows: Value = serde_json::from_str(context).expect("catalogue comparison is JSON");
        let labels = rows["candidates"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| {
                Some(
                    if expected.contains_key(&usize::try_from(row["row"].as_u64()?).ok()?) {
                        "allocated"
                    } else {
                        "reserved"
                    },
                )
            })
            .collect::<Vec<_>>();
        let before = self.calls();
        let reply = self.llm.evidence_review(|| {
            self.llm
                .run_text_grammar_step(REVIEW, context, self.llm.max_tokens().min(128), GRAMMAR)
        });
        let calls = self.calls() - before;
        *self.stage_calls.entry(target.clone()).or_default() += calls;
        let accepted = match reply {
            Ok(raw) => parse_stage_response::<[String; 3]>(&raw)
                .ok()
                .is_some_and(|roles| roles.as_slice() == labels.as_slice()),
            Err(LlmCallResult::BlankTextCompletion) => false,
            Err(error) => {
                self.interrupt_attempt(&target, fingerprint, calls, Vec::new(), &error, None)?;
                return Err(super::super::WorkflowResult::LlmCallResult(error));
            }
        };
        let outcome = if accepted {
            AttemptOutcome::Admitted { binding: None }
        } else {
            AttemptOutcome::Exhausted {
                reason: "source_row_roles_disagree".into(),
            }
        };
        self.finish_refinement(&target, fingerprint, calls, Vec::new(), outcome);
        self.persist()?;
        Ok(accepted)
    }

    fn review_local_selector(
        &mut self,
        entity: &str,
        wire_constrained: bool,
        eligible: &BTreeSet<String>,
    ) -> Result<(), super::super::WorkflowResult> {
        use super::super::WorkflowResult;
        // A reviewed selector column is original local evidence even without shared framing.
        let before = self.calls();
        let prior_count = self.checkpoint.message_identifier_reviews.len();
        let previous = self
            .checkpoint
            .message_identifier_reviews
            .get(entity)
            .cloned();
        let result = self.ir.interpret_identifiers_matching(
            &mut self.checkpoint.message_identifier_reviews,
            self.llm,
            self.source,
            1,
            !wire_constrained,
            |id| id == entity,
        );
        let current = self.checkpoint.message_identifier_reviews.get(entity);
        let new_column = current
            .and_then(|review| review.catalogue.as_ref())
            .filter(|decision| decision.column.is_some())
            .is_some_and(|decision| {
                previous
                    .as_ref()
                    .and_then(|review| review.catalogue.as_ref())
                    != Some(decision)
            });
        let review_changed = previous.as_ref().map(|review| &review.context_fingerprint)
            != current.map(|review| &review.context_fingerprint);
        let result = result.and_then(|()| {
            if !new_column {
                return Ok(());
            }
            self.ir.interpret_identifiers_matching(
                &mut self.checkpoint.message_identifier_reviews,
                self.llm,
                self.source,
                0,
                true,
                |id| eligible.contains(id),
            )
        });
        *self.stage_calls.entry("discriminators".into()).or_default() += self.calls() - before;
        if review_changed || self.checkpoint.message_identifier_reviews.len() != prior_count {
            self.persist()?;
        }
        result.map_err(WorkflowResult::LlmCallResult)?;

        self.review_disputed_selector(entity)
    }

    fn complete_local(
        &mut self,
        entity: &str,
        text: bool,
        binary: bool,
        eligible: &BTreeSet<String>,
    ) -> Result<(), super::super::WorkflowResult> {
        self.review_local_selector(entity, text || binary, eligible)?;
        self.stage(entity)?;
        let subject = message_formalization::subject(entity);
        self.resolve_declaration(entity, &subject)?;
        self.refine_named_presence(entity, &subject)?;
        self.refine_cardinality(entity, &subject)?;
        self.refine_units(entity, &subject)?;
        self.refine_named_domain(entity, &subject)?;
        self.refine_positional_default(entity, &subject)?;
        self.refine_named_qualification(entity)?;
        let complex = self.refine_complex(entity)? || self.refine_indexed_family(entity, None)?;
        if !complex
            && self.ir.payload_alternatives(&subject).is_none()
            && !self.compose_recovered_fields(entity, &subject)?
            && !self.refine(entity, &subject, false)?
        {
            self.refine_named_field(entity)?;
            self.compose_recovered_fields(entity, &subject)?;
        }
        if text {
            self.text_bindings(entity)?;
        }
        let code = self
            .ir
            .message_index
            .as_ref()
            .and_then(|index| index.get(entity))
            .and_then(|projection| projection.wire_discriminator.as_ref());
        let response = format!("{entity}@response");
        let packet_ready = binary
            && matches!(
                code,
                Some(message_identifier::IdentifierAssessment::ModelSupported {
                    value: Literal::Integer(_),
                    ..
                })
            );
        if packet_ready {
            self.stage(&format!("{}{entity}", message_packet_payload::PREFIX))?;
            self.stage(&format!("{}{entity}", message_packet_rules::REQUEST_PREFIX))?;
            self.stage(&response)?;
            self.stage(&format!(
                "{}{entity}",
                message_packet_payload::RESPONSE_PREFIX
            ))?;
            self.stage(&format!("{}{entity}", message_packet_rules::TARGET_PREFIX))?;
            self.stage(&format!("wire:packet:transaction:{entity}"))?;
        } else if FormalizationOffer::new(self.ir, &response, self.source)
            .is_some_and(|offer| offer.has_explicit_response_payload())
        {
            self.stage(&response)?;
        }
        Ok(())
    }

    fn semantic_coverage(&self) -> Value {
        use message_projection::RequirementStatus;
        let catalogue = message_catalogue::Catalogue::from_graph(&self.ir.graph);
        let messages: Vec<_> = self
            .ir
            .message_index
            .iter()
            .flatten()
            .map(|(_, entry)| entry)
            .collect();
        let mut obligations = BTreeMap::from([
            ("named_slots", 0),
            ("open_key_extensions", 0),
            ("named_presence_groups", 0),
            ("indexed_families", 0),
            ("integer_interval_conflicts", 0),
            ("fixed_values", 0),
            ("positional_defaults", 0),
            ("named_defaults", 0),
            ("optional_positions", 0),
            ("numeric_positions", 0),
            ("named_enumerations", 0),
            ("named_presence", 0),
            ("units", 0),
            ("cardinality_conflicts", 0),
        ]);
        for (entity, entry) in self.ir.message_index.iter().flatten() {
            let gaps = catalogue.payload_gaps(self.ir, entity, entry);
            let subject = message_formalization::subject(entity);
            let units = catalogue
                .unit_conflict(entry, &self.ir.message_semantics, &subject)
                .map_or(0, |conflict| conflict.fields.len());
            for (name, count) in [
                ("named_slots", gaps.named.len()),
                ("integer_interval_conflicts", gaps.interval_conflicts.len()),
                ("named_presence_groups", gaps.named_presence_groups.len()),
                (
                    "open_key_extensions",
                    usize::from(!gaps.open_key_extensions.is_empty()),
                ),
                ("indexed_families", gaps.indexed.len()),
                ("fixed_values", gaps.fixed.len()),
                ("positional_defaults", gaps.positional_defaults.len()),
                ("named_defaults", gaps.named_defaults.len()),
                ("optional_positions", gaps.optional_positions.len()),
                ("numeric_positions", gaps.numeric_positions.len()),
                ("named_enumerations", gaps.named_enumerations.len()),
                ("named_presence", gaps.named_presence.len()),
                ("units", units),
                (
                    "cardinality_conflicts",
                    usize::from(
                        catalogue
                            .cardinality_issue(entry, &self.ir.message_semantics, &subject)
                            .is_some(),
                    ),
                ),
            ] {
                *obligations.get_mut(name).expect("known obligation") += count;
            }
        }
        let facts = self
            .ir
            .message_semantics
            .values()
            .filter_map(|record| record.finding.supported_fact());
        json!({
            "projected_identities": messages.len(),
            "resolved_identities": messages.iter().filter(|entry| entry.resolved_declarations().is_some()).count(),
            "conflicting_identities": messages.iter().filter(|entry| entry.identity_status() == RequirementStatus::Conflicting).count(),
            "unresolved_identities": messages.iter().filter(|entry| entry.identity_status() == RequirementStatus::Unresolved).count(),
            "declaration_authority_gaps": messages.iter().filter(|entry| catalogue.authority_gap(entry).is_some()).count(),
            "unresolved_source_obligations": obligations,
            "supported_discriminators": messages.iter().filter(|entry| matches!(
                entry.wire_discriminator, Some(message_identifier::IdentifierAssessment::ModelSupported { .. })
            )).count(),
            "typed_payload_contracts": facts.clone().filter(|fact| matches!(fact, Fact::PayloadContract { .. })).count(),
            "typed_parameters": facts.clone().filter(|fact| matches!(fact, Fact::Parameter { .. })).count(),
            "conditional_parameters": facts.clone().filter(|fact| matches!(fact, Fact::Parameter {
                presence: crate::workflows::message_semantics::Presence::Conditional { .. }, ..
            })).count(),
            "typed_text_frame_bindings": facts.clone().filter(|fact| matches!(fact, Fact::TextWireUse { .. })).count(),
            "unresolved_findings": self.ir.message_semantics.values().filter(|record| matches!(
                record.finding, Finding::Unknown { .. } | Finding::Missing { .. }
            )).count(),
            "conflicting_findings": self.ir.message_semantics.values().filter(|record| matches!(
                record.finding, Finding::Conflicting { .. }
            )).count(),

            "indexed_parameters": facts.clone().filter(|fact| matches!(fact, Fact::Parameter {
                binding: crate::workflows::message_semantics::Binding::IndexedKey { .. }, ..
            })).count(),
            "typed_variant_sets": facts.filter(|fact| matches!(fact, Fact::PayloadAlternatives { .. })).count(),
        })
    }

    fn message_outcomes(&self, before: &BTreeSet<String>) -> Value {
        use message_projection::RequirementStatus;
        let catalogue = message_catalogue::Catalogue::from_graph(&self.ir.graph);
        json!(self.ir.message_index.iter().flatten().map(|(id, projection)| {
            let subject = message_formalization::subject(id);
            let marker = format!(":{id}");
            let belongs = |record: &str| record == id || record == format!("{id}@response")
                || record.match_indices(&marker).any(|(start, _)| {
                    let remainder = &record[start + marker.len()..];
                    remainder.is_empty() || remainder.starts_with(':') || remainder == "@response"
                });
            let records: Vec<_> = self.ir.message_semantics.keys()
                .filter(|record| !before.contains(*record) && belongs(record)).collect();
            let attempts: BTreeMap<_, _> = self.checkpoint.message_completion_attempts.iter()
                .filter(|(target, _)| belongs(target))
                .map(|(target, attempt)| (target, &attempt.outcome)).collect();
            let response = message_formalization::subject_for(
                id, crate::workflows::message_semantics::PayloadDirection::Response,
            );
            let has = |record: &str| message_wire_rust::fact(self.ir, record).is_some();
            let text_binding = message_wire::record_id(&format!("{}{id}", message_wire::CODEC_PREFIX));
            let effective_text_selector = match message_wire_rust::fact(self.ir, &text_binding) {
                Some(Fact::TextWireUse { selector, .. }) if message_wire_rust::selector_agrees(self.ir, id, selector) => Some(selector),
                _ => None,
            };
            let ownership = message_projection::ownership_status(self.ir, id, true);
            let priority = local_priority(self.ir, &catalogue, id, projection);
            let authority = catalogue.authority_gap(projection);
            let identity = projection.identity_status();
            let cardinality=catalogue.cardinality_issue(projection,&self.ir.message_semantics,&subject);
            let gap = match identity {
                RequirementStatus::Conflicting => Some("conflicting_local_identity"),
                RequirementStatus::Unresolved => Some("unresolved_local_identity"),
                _ if authority == Some(message_catalogue::DeclarationRole::Reserved) => Some("reserved_declaration"),
                _ if authority == Some(message_catalogue::DeclarationRole::SupplementalReference) => Some("supplemental_reference"),
                _ if authority == Some(message_catalogue::DeclarationRole::Illustrative) => Some("illustrative_occurrence"),
                _ if authority.is_some() => Some("operative_declaration_authority"),
                _ => None,
            }.or_else(|| {
                if priority == LocalPriority::Authority {
                    Some("operative_declaration_authority")
                } else if matches!(ownership, RequirementStatus::Missing | RequirementStatus::Unresolved) {
                    Some("payload_contract")
                } else if ownership == RequirementStatus::Conflicting
                    && cardinality.is_some()
                {
                    Some("source_cardinality_conflict")
                } else if ownership == RequirementStatus::Conflicting {
                    Some("conflicting_payload_evidence")
                } else if effective_text_selector.is_none() && !matches!(
                    projection.wire_discriminator,
                    Some(message_identifier::IdentifierAssessment::ModelSupported { .. })
                ) {
                    Some("wire_discriminator")
                } else {
                    None
                }
            }).or_else(|| self.blocked.get(id).map(String::as_str));
            let mut requirements = BTreeMap::new();
            if !matches!(authority,Some(message_catalogue::DeclarationRole::Reserved | message_catalogue::DeclarationRole::SupplementalReference | message_catalogue::DeclarationRole::Illustrative | message_catalogue::DeclarationRole::Historical | message_catalogue::DeclarationRole::Header)) {
                let operative = has(&format!("{subject}:operative"));
                requirements.insert("local_identity", identity);
                requirements.insert("operative_declaration", if authority.is_none() && operative { RequirementStatus::Resolved } else { RequirementStatus::Unresolved });
                requirements.insert("outgoing_payload", ownership);
                let selector = if effective_text_selector.is_some() || matches!(projection.wire_discriminator, Some(message_identifier::IdentifierAssessment::ModelSupported { .. })) {
                    RequirementStatus::Resolved
                } else if projection.wire_discriminator.is_none() {
                    RequirementStatus::Missing
                } else {
                    RequirementStatus::Unresolved
                };
                requirements.insert("wire_selector", selector);
            }
            let mut findings = BTreeMap::<_,Vec<_>>::new();
            for (record_id,record) in &self.ir.message_semantics {
                if !belongs(record_id) {continue;}
                let state = match record.finding {
                    Finding::Missing { .. } => "missing",
                    Finding::Unknown { .. } => "unresolved",
                    Finding::UnsupportedAssumption { .. } => "unsupported_assumption",
                    Finding::ImplementationDecision { .. } => "implementation_decision",
                    Finding::Conflicting { .. } if record_id.ends_with(":source_payload_issue") => "contradictory_source_clauses",
                    Finding::Conflicting { .. } if record_id.ends_with(message_payload_cardinality::ISSUE_SUFFIX) => "source_cardinality_disagreement",
                    Finding::Conflicting { .. } => "conflicting",
                    _ => continue,
                };
                findings.entry(state).or_default().push(record_id.clone());
            }
            // The final publication materializes these derived records after
            // this report has been computed. Use the same source assessment.
            if cardinality.is_some() {
                let key=format!("{subject}{}",message_payload_cardinality::ISSUE_SUFFIX);
                let ids=findings.entry("source_cardinality_disagreement").or_default();
                if !ids.contains(&key) { ids.push(key); }
            }
            if catalogue.payload_issue(self.ir, id, projection).is_some_and(|r| matches!(r.finding, Finding::Conflicting { .. })) {
                let key = format!("{subject}:source_payload_issue");
                let ids = findings.entry("contradictory_source_clauses").or_default();
                if !ids.contains(&key) { ids.push(key); }
            }
            let gaps=catalogue.contract_gaps(&self.ir.message_semantics,&subject,projection);
            if !gaps.interval_conflicts.is_empty() {
                findings.entry("unsupported_representation").or_default().extend(gaps.interval_conflicts.keys().cloned());
            }
            if !gaps.open_key_extensions.is_empty() {
                findings.entry("unsupported_representation").or_default().extend(gaps.open_key_extensions);
            }
            (id, json!({
                "source_declarations": projection.declarations,
                "locally_resolved": projection.resolved_declarations().is_some(),
                "identity_status": identity,
                "declaration_authority_gap": authority,
                "discriminator": projection.wire_discriminator,
                "outgoing": {
                    "operative": has(&format!("{subject}:operative")),
                    "payload_ownership": ownership,
                    "text_binding": has(&text_binding),
                    "effective_text_selector": effective_text_selector,
                    "packet_binding": has(&message_packet_payload::record_id(&format!("{}{id}", message_packet_payload::PREFIX))),
                },
                "response": {
                    "operative": has(&format!("{response}:operative")),
                    "payload_contract": has(&format!("{response}:payload_contract")),
                    "packet_binding": has(&message_packet_payload::record_id(&format!("{}{id}", message_packet_payload::RESPONSE_PREFIX))),
                },
                "operative_requirements": requirements,
                "open_findings": findings,
                "source_obligations_still_open": catalogue.payload_gaps(self.ir,id,projection),
                "focused_property_work": self.property_report(id, projection, &catalogue),
                "local_priority": priority,
                "primary_blocker": gap,
                "local_turns": self.checkpoint.local_completion_turns.get(id).copied().unwrap_or_default(),
                "new_records": records,
                "checkpointed_attempts_by_status": AttemptCounts::from_outcomes(attempts.values().copied()),
                "recovery_attempts": attempts,
            }))
        }).collect::<BTreeMap<_, _>>())
    }

    fn text_bindings(&mut self, entity: &str) -> Result<(), super::super::WorkflowResult> {
        // A lexical frame binding can be complete even when endpoint behavior is unresolved.
        self.stage(&format!("{}{entity}", message_wire::CODEC_PREFIX))?;
        let subject = message_formalization::subject(entity);
        if matches!(
            message_wire_rust::fact(self.ir, message_framing::RECORD),
            Some(Fact::Framing { .. })
        ) && message_wire_rust::positional_integer(self.ir, &subject).is_some()
        {
            self.stage(&format!("wire:{entity}"))?;
        }
        Ok(())
    }

    fn calls(&self) -> usize {
        self.llm
            .text_budget_status()
            .map_or(0, |status| status.calls)
    }

    fn refine_indexed_family(
        &mut self,
        entity: &str,
        only_prefix: Option<&str>,
    ) -> Result<bool, super::super::WorkflowResult> {
        const BINDING: &str = r#"Independently verify one indexed family's outgoing binding, without considering the value type. Check the exact case-sensitive prefix, equals separator, numeric first index, explicit open upper bound and optional presence against the original declaration. An example sequence cannot establish either bound. Reject contradictory specifications and example-only occurrences. Reply exactly {"entailed":true} or {"entailed":false}."#;
        const VALUE: &str = r#"Extract only the values of this one outgoing indexed family. Return {"value":{"kind":"logical_decimal"},"unit":null,"evidence":[1]} using actual citation numbers. Use logical_integer, logical_decimal, logical_text, canonical_enumeration with all literal string values, or integer_enumeration with all literal integers. Preserve documented units. If a distinct restriction or omission default cannot be represented, or the value is uncertain, return null. Do not reconstruct the primary fields or the whole contract."#;
        const DOMAIN: &str = r#"Independently verify the proposed single family's value and citations. Is that exact domain exhaustive for the indicated prefix in the original outgoing declaration? Check all enumerated values, unit, operative ownership and any applicable default or further restriction. Check that every earlier concrete member is an instance of this family with identical qualifications and no special case. Examples or another family's primary field alone are insufficient. Answer exactly {"entailed":true} or {"entailed":false}."#;
        const KEY: &str = r#"Independently check only the proposed indexed key spelling, separator and first index. Use the exact operative field definition and its ordering or explicit starting rule. A sample by itself cannot establish a lower bound. Return {"entailed":true} only if each part is established, otherwise {"entailed":false}."#;
        const EXTENT: &str = r#"Independently check applicability and extent for the indicated binding. Do the original operative clauses allow omission and explicitly permit additional members without a finite upper bound? Account for any contradictory bound, exception or condition. Examples do not establish this policy. Reply {"entailed":true} or {"entailed":false}."#;
        const CONFIGURED: &str = r#"Independently compare the local operative indexed notation and the referenced configuration. Do both apply to the same numbered devices, with the local definition showing its first optional key and the configuration explicitly establishing that starting index? Check exact case and separator. Shared device counts alone do not prove shared numbering. Reject an example-only notation, an independent numbering scheme, incompatible definitions, or an unspecified origin. Reply exactly {"entailed":true} or {"entailed":false}."#;
        const SOURCE_DOMAIN: &str = r#"Review the proposed domain of this one indexed field in the original definition. Verify the logical type, exact literals for a closed domain, unit, omission semantics and applicability to additional numbered members. Check older concrete members and reject any lost exception or restriction. The separately reviewed binding establishes its index and optional extent. Reply {"entailed":true} or {"entailed":false}."#;
        use message_formalization::indexed::{INCOMPLETE_MEMBER_JSON, MEMBER_CITATION_GRAMMAR};
        let target = format!("indexed_payload_review:{entity}");
        if !self
            .checkpoint
            .message_completion_attempts
            .get(&target)
            .is_some_and(|attempt| matches!(attempt.outcome, AttemptOutcome::Exhausted { .. }))
        {
            return Ok(false);
        }
        let Some((base, prior)) = self.current_formalization(entity) else {
            return Ok(false);
        };
        if base.variant_offer(&prior).is_some_and(|offer| {
            !self.refinement_finished(
                &format!("variant_review:{entity}"),
                &offer.fingerprint(&prior),
            )
        }) {
            return Ok(false);
        }
        let Some(offer) = base.indexed_offer(&prior) else {
            return Ok(false);
        };
        if self
            .exhausted_reason(&target, &offer.fingerprint(&prior))
            .is_none()
        {
            return Ok(false);
        }
        for (prefix, binding) in offer.family_bindings(&prior) {
            if only_prefix.is_some_and(|selected| selected != prefix) {
                continue;
            }
            let shape = format!("indexed_binding:{entity}:{prefix}");
            if !self.confirm_payload_check(&shape, BINDING, &binding)? {
                let Some((spelling, extent)) = offer.binding_witnesses(&prefix) else {
                    continue;
                };
                let spelling_confirmed = self.confirm_payload_check(
                    &format!("indexed_key_spelling:{entity}:{prefix}"),
                    KEY,
                    &spelling,
                )?;
                if !spelling_confirmed {
                    let Some(context) =
                        offer.configured_binding(self.ir, &self.source_relationships, &prefix)
                    else {
                        continue;
                    };
                    if !self.confirm_payload_check(
                        &format!("indexed_configuration_binding:{entity}:{prefix}"),
                        CONFIGURED,
                        &context,
                    )? {
                        continue;
                    }
                }
                if !self.confirm_payload_check(
                    &format!("indexed_optional_extent:{entity}:{prefix}"),
                    EXTENT,
                    &extent,
                )? {
                    continue;
                }
            }
            let mut target = format!("indexed_value:{entity}:{prefix}");
            let context = offer.family_value_context(&prior, &prefix);
            let mut fingerprint = extraction_fingerprint(
                &context,
                &[VALUE, DOMAIN, message_formalization::indexed::MEMBER_REVIEW],
            );
            let mut domain_review = DOMAIN;
            let mut constrain_citations = false;
            let source_value = if self.refinement_finished(&target, &fingerprint) {
                // A source-reviewed exception survives a change in proposal strategy.
                // Its unchanged member and family evidence is part of this fingerprint.
                if self.exhausted_reason(&target, &fingerprint).as_deref()
                    == Some("operative_indexed_member_exception")
                {
                    continue;
                }
                let Some(proposal) = offer.source_family_value(&prior, &prefix) else {
                    continue;
                };
                target = format!("indexed_source_domain:{entity}:{prefix}");
                domain_review = SOURCE_DOMAIN;
                fingerprint = extraction_fingerprint(
                    &context,
                    &[
                        &proposal,
                        SOURCE_DOMAIN,
                        message_formalization::indexed::MEMBER_CITATIONS,
                    ],
                );
                if self.refinement_finished(&target, &fingerprint) {
                    // This path uses a locally serialized family proposal. A
                    // syntax failure here came from the member review, before
                    // the domain verdict. Do not retry a substantive decision.
                    fingerprint = match self.exhausted_reason(&target, &fingerprint).as_deref() {
                        Some(INCOMPLETE_MEMBER_JSON) => {
                            constrain_citations = true;
                            extraction_fingerprint(&fingerprint, &[MEMBER_CITATION_GRAMMAR])
                        }
                        Some("invalid_json") => extraction_fingerprint(
                            &fingerprint,
                            &["repair malformed member citation response"],
                        ),
                        _ => continue,
                    };
                    target = format!("indexed_member_citation_repair:{entity}:{prefix}");
                    if self.refinement_finished(&target, &fingerprint) {
                        continue;
                    }
                }
                Some(proposal)
            } else {
                None
            };
            let before = self.calls();
            let request = |prompt, context: &str, tokens, audit| match self
                .llm
                .run_semantic_text_step(prompt, context, self.llm.max_tokens().min(tokens), audit)
            {
                Err(LlmCallResult::BlankTextCompletion) => Ok(String::new()),
                result => result,
            };
            let result = (|| {
                let member_prompt = if source_value.is_some() {
                    message_formalization::indexed::MEMBER_CITATIONS
                } else {
                    message_formalization::indexed::MEMBER_REVIEW
                };
                let value = match source_value {
                    Some(value) => value,
                    None => request(VALUE, &context, 260, false)?,
                };
                let reconciled = match offer.family_draft(&prior, &prefix, &value) {
                    Ok(draft)
                        if draft.has_external_dependents(&self.ir.message_semantics, &prior) =>
                    {
                        Err("indexed_member_has_external_dependents")
                    }
                    Ok(draft) => draft.reconcile(|context| {
                        if !constrain_citations {
                            return request(member_prompt, context, 200, true);
                        }
                        match self.llm.evidence_review(|| {
                            self.llm.run_text_grammar_step(
                                member_prompt,
                                context,
                                self.llm.max_tokens().min(200),
                                MEMBER_CITATION_GRAMMAR,
                            )
                        }) {
                            Err(LlmCallResult::BlankTextCompletion) => Ok(String::new()),
                            result => result,
                        }
                    })?,
                    Err(reason) => Err(reason),
                };
                let checked = match reconciled {
                    Ok((candidate, context)) => {
                        let answer = request(domain_review, &context, 96, true)?;
                        match parse_stage_response::<PayloadAuditVerdict>(&answer) {
                            Ok(verdict) if verdict.entailed => Ok(candidate),
                            Ok(_) => Err("indexed_value_domain_rejected"),
                            Err(_) => Err("invalid_family_domain_review"),
                        }
                    }
                    Err(reason) => Err(reason),
                };
                Ok(checked)
            })();
            let calls = self.calls() - before;
            *self.stage_calls.entry(target.clone()).or_default() += calls;
            let (issues, outcome) = match result {
                Ok(Ok(candidate)) => self.accept_payload_change(
                    entity,
                    prior.clone(),
                    candidate,
                    "independently_reviewed_indexed_family",
                ),
                Ok(Err(reason)) => (
                    Vec::new(),
                    AttemptOutcome::Exhausted {
                        reason: reason.into(),
                    },
                ),
                Err(error) => {
                    self.interrupt_attempt(&target, fingerprint, calls, Vec::new(), &error, None)?;
                    return Err(super::super::WorkflowResult::LlmCallResult(error));
                }
            };
            let advanced = matches!(outcome, AttemptOutcome::Admitted { .. });
            self.finish_refinement(&target, fingerprint, calls, issues, outcome);
            self.persist()?;
            if advanced {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn refine_complex(&mut self, entity: &str) -> Result<bool, super::super::WorkflowResult> {
        use super::super::WorkflowResult;
        let Some((offer, prior)) = self.current_formalization(entity) else {
            return Ok(false);
        };
        let indexed = offer.indexed_offer(&prior).filter(|candidate| {
            !self.refinement_finished(
                &format!("indexed_payload_review:{entity}"),
                &candidate.fingerprint(&prior),
            )
        });
        let variants = indexed
            .is_none()
            .then(|| offer.variant_offer(&prior))
            .flatten();
        let (kind, fingerprint) = match (&indexed, &variants) {
            (Some(offer), _) => ("indexed_payload_review", offer.fingerprint(&prior)),
            (_, Some(offer)) => ("variant_review", offer.fingerprint(&prior)),
            _ => return Ok(false),
        };
        let attempt = format!("{kind}:{entity}");
        if self.refinement_finished(&attempt, &fingerprint) {
            return Ok(false);
        }
        let before = self.calls();
        println!("## [CHUNKED] DOCUMENT MESSAGE STAGE: {attempt}");
        let mut issues = Vec::new();
        let result = match (indexed, variants) {
            (Some(offer), _) => offer.interpret(&prior, self.llm, &mut issues),
            (_, Some(offer)) => offer.interpret(&prior, self.llm, &mut issues),
            _ => unreachable!("checked optional offers above"),
        };
        let calls = self.calls() - before;
        *self.stage_calls.entry(attempt.clone()).or_default() += calls;
        let candidate = match result {
            Ok(candidate) => candidate,
            Err(error) => {
                self.interrupt_attempt(&attempt, fingerprint, calls, issues, &error, None)?;
                return Err(WorkflowResult::LlmCallResult(error));
            }
        };
        self.checkpoint.message_formalization_reviews.insert(
            attempt.clone(),
            FormalizationReview {
                position_reviews: Vec::new(),
                fingerprint: fingerprint.clone(),
                records: BTreeMap::new(),
            },
        );
        let mut outcome = AttemptOutcome::Exhausted {
            reason: if issues.is_empty() {
                "no_complete_compatible_refinement".into()
            } else {
                issues.join(",")
            },
        };
        if let Some(mut candidate) = candidate {
            match self.admit_refinement(entity, &prior, &mut candidate) {
                Ok(()) => {
                    outcome = AttemptOutcome::Admitted { binding: None };
                    if prior.records.iter().any(|(id, previous)| {
                        previous.finding.supported_fact().is_some()
                            && candidate.records.get(id) != Some(previous)
                    }) {
                        let evidence = serde_json::json!(prior.records).to_string();
                        let digest = extraction_fingerprint(&evidence, &[]);
                        self.checkpoint.message_formalization_reviews.insert(
                            format!("superseded_automatic_review:{entity}:{digest}"),
                            prior,
                        );
                    }
                    self.checkpoint
                        .message_formalization_reviews
                        .insert(entity.into(), candidate);
                }
                Err(reason) => {
                    outcome = AttemptOutcome::Exhausted {
                        reason: format!("review_admission_rejected:{reason}"),
                    };
                }
            }
        }
        let admitted = matches!(outcome, AttemptOutcome::Admitted { .. });
        self.finish_refinement(&attempt, fingerprint, calls, issues, outcome);
        self.persist()?;
        Ok(admitted)
    }

    fn resolve_declaration(
        &mut self,
        entity: &str,
        subject: &str,
    ) -> Result<(), super::super::WorkflowResult> {
        const REVIEW: &str = r#"Independently decide whether the selected row presently declares a message and explicitly specifies parameters for that exact identity. Compare the table's column headings, operative sender description, count and parameter type cells. Check surrounding rows for reserved assignments and the table introduction for examples or non-operative scope. A wire discriminator alone is insufficient. Verify only ownership and declaration authority; payload exhaustiveness needs a separate review. Reply exactly {"entailed":true} or {"entailed":false}."#;
        const CONTINUED_REVIEW: &str = r#"Review declaration authority only. Does the exact selected catalogue cell bind a current message whose operative definition continues in the rows explicitly covered by that cell? Read the table headings and all supplied owned rows. Identify an affirmative normative operation for the exact identifier. A title, worked frame, placeholder or statement about a different identifier cannot establish authority. Reject competing or unclear applicability. Do not review the completeness of any field list. Reply exactly {"entailed":true} or {"entailed":false}."#;
        self.refine(entity, subject, true)?;
        if !self
            .ir
            .message_semantics
            .contains_key(&format!("{subject}:authority_issue"))
        {
            return Ok(());
        }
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
        if !matches!(
            message.wire_discriminator,
            Some(message_identifier::IdentifierAssessment::ModelSupported { .. })
        ) || catalogue.authority_gap(message).is_some()
        {
            return Ok(());
        }
        let rows = offer.authority_rows(&self.source_analysis, &self.source_layout);
        let Some((candidate, counted_context)) = offer.unresolved_declaration(&prior, &rows) else {
            return Ok(());
        };
        let continuation = rows
            .values()
            .find_map(|row| row.continued_catalogue_context.clone());
        let audit = if let Some(context) = continuation {
            Some(PayloadAudit {
                target: format!("continued_catalogue_authority:{entity}"),
                context,
                prompt: CONTINUED_REVIEW,
                note: "independently_reviewed_continued_catalogue_declaration",
                candidate,
            })
        } else if catalogue.counted_size(message).is_some() {
            Some(PayloadAudit {
                target: format!("counted_declaration_authority:{entity}"),
                context: counted_context,
                prompt: REVIEW,
                note: "independently_reviewed_counted_declaration",
                candidate,
            })
        } else {
            None
        };
        if let Some(audit) = audit {
            self.audit_payload_change(entity, prior, audit)?;
        }
        Ok(())
    }

    fn refine(
        &mut self,
        entity: &str,
        subject: &str,
        authority: bool,
    ) -> Result<bool, super::super::WorkflowResult> {
        use super::super::WorkflowResult;
        let (issue, attempt_kind, objective) = if authority {
            ("authority_issue", "authority_refinement", "operative")
        } else {
            ("payload_issue", "refinement", "payload_contract")
        };
        let attempt = format!("{attempt_kind}:{entity}");
        let has_issue = self
            .ir
            .message_semantics
            .contains_key(&format!("{subject}:{issue}"));
        let Some(prior) = self.checkpoint.message_formalization_reviews.get(entity) else {
            return Ok(false);
        };
        let Some(offer) = FormalizationOffer::new(self.ir, entity, self.source) else {
            return Ok(false);
        };
        if prior.fingerprint != offer.fingerprint()
            || prior
                .records
                .iter()
                .any(|(id, record)| self.ir.message_semantics.get(id) != Some(record))
        {
            return Ok(false);
        }
        let missing_named = if !authority {
            offer.unbound_explicit_keys(prior)
        } else {
            BTreeSet::new()
        };
        let source_slots = (!authority)
            .then(|| self.ir.message_index.as_ref()?.get(entity))
            .flatten()
            .map(|message| {
                (
                    message_catalogue::Catalogue::from_graph(&self.ir.graph),
                    message,
                )
            });
        let optional_positions =
            source_slots
                .as_ref()
                .map_or_else(BTreeSet::new, |(catalogue, message)| {
                    catalogue.uncovered_optional_positions(message, &prior.records, subject)
                });
        let numeric_positions =
            source_slots
                .as_ref()
                .map_or_else(BTreeSet::new, |(catalogue, message)| {
                    catalogue.uncovered_numeric_positions(message, &prior.records, subject)
                });
        let positional_defaults = if !has_issue
            && missing_named.is_empty()
            && let Some((catalogue, message)) = source_slots.as_ref()
            && matches!(
                message_wire_rust::fact(self.ir, &format!("{subject}:payload_contract")),
                Some(Fact::PayloadContract { .. })
            ) {
            let gaps = catalogue
                .payload_gaps(self.ir, entity, message)
                .positional_defaults;
            catalogue
                .positional_defaults(message)
                .into_iter()
                .filter(|(index, _)| gaps.contains(index))
                .map(|(index, witnesses)| {
                    (
                        index,
                        witnesses.into_iter().map(|witness| witness.value).collect(),
                    )
                })
                .collect::<BTreeMap<_, Vec<_>>>()
        } else {
            BTreeMap::new()
        };
        if !has_issue
            && missing_named.is_empty()
            && positional_defaults.is_empty()
            && optional_positions.is_empty()
            && numeric_positions.is_empty()
        {
            self.blocked.remove(&attempt);
            return Ok(false);
        }
        let authority_rows =
            authority.then(|| offer.authority_rows(&self.source_analysis, &self.source_layout));
        if authority_rows.as_ref().is_some_and(BTreeMap::is_empty) {
            return Ok(false);
        }
        let fingerprint = authority_rows.as_ref().map_or_else(
            || {
                let mut base = offer.refinement_fingerprint(prior);
                if !numeric_positions.is_empty() {
                    base = extraction_fingerprint(
                        &base,
                        &[
                            "source numeric positions",
                            &serde_json::json!(numeric_positions).to_string(),
                        ],
                    );
                }
                if !optional_positions.is_empty() {
                    extraction_fingerprint(
                        &base,
                        &[
                            "source optional positions",
                            &serde_json::json!(optional_positions).to_string(),
                        ],
                    )
                } else if positional_defaults.is_empty() {
                    base
                } else {
                    extraction_fingerprint(
                        &base,
                        &[
                            "source positional defaults",
                            &serde_json::json!(positional_defaults).to_string(),
                        ],
                    )
                }
            },
            |rows| offer.authority_fingerprint(rows),
        );
        if self.refinement_finished(&attempt, &fingerprint) {
            return Ok(false);
        }
        let before = self.calls();
        println!("## [CHUNKED] DOCUMENT MESSAGE STAGE: {attempt}");
        let result = match &authority_rows {
            Some(rows) => offer.refine_authority(self.llm, rows),
            None if !positional_defaults.is_empty() => offer
                .refine_positional_qualifications(prior, self.llm)
                .map(|candidate| candidate.unwrap_or_else(|| prior.clone())),
            None => offer.refine(prior, &optional_positions, self.llm),
        };
        let calls = self.calls() - before;
        *self.stage_calls.entry(attempt.clone()).or_default() += calls;
        let mut candidate = match result {
            Ok(candidate) => candidate,
            Err(error) => {
                self.interrupt_attempt(&attempt, fingerprint, calls, Vec::new(), &error, None)?;
                return Err(WorkflowResult::LlmCallResult(error));
            }
        };
        let complete = candidate
            .records
            .get(&format!("{subject}:{objective}"))
            .and_then(|record| record.finding.supported_fact())
            .is_some();
        let prior = prior.clone();
        // A numbered tuple has an independent exhaustive review. Compare
        // that result with the narrowly permitted field-level corrections.
        // Every other previously admitted fact must survive unchanged.
        let corrected_prior = source_slots.as_ref().and_then(|(catalogue, message)| {
            if !complete || authority {
                return None;
            }
            let (_, count, column) = catalogue.counted_position_column(message)?;
            let units = catalogue.unit_conflict(message, &prior.records, subject);
            let corrections =
                offer.position_corrections(&prior, count, column, units.as_ref(), |index| {
                    catalogue.observes_optional_position(message, index)
                });
            if corrections.is_empty() {
                return None;
            }
            let mut expected = prior.clone();
            for correction in corrections {
                expected.records.insert(correction.id, correction.field);
            }
            let mut repaired = candidate.clone();
            (preserve_prior_facts(&expected, &mut repaired)
                && refresh_contract_evidence(&mut repaired, subject))
            .then_some(repaired)
        });
        let recovered = if let Some(repaired) = corrected_prior {
            Some((repaired, vec!["source_bound_counted_qualifications".into()]))
        } else if complete
            && positional_defaults.is_empty()
            && !(optional_positions.is_empty()
                && numeric_positions.is_empty()
                && missing_named.is_empty())
        {
            let applicable_position = |index| {
                source_slots.as_ref().is_some_and(|(catalogue, message)| {
                    catalogue.observes_optional_position(message, index)
                })
            };
            let compatible = repair_payload_fields(
                &prior,
                &mut candidate,
                &missing_named,
                &offer,
                applicable_position,
                |index| numeric_positions.contains(&index),
            );
            let covered = source_slots.as_ref().is_none_or(|(catalogue, message)| {
                catalogue
                    .uncovered_optional_positions(message, &candidate.records, subject)
                    .is_empty()
                    && catalogue
                        .uncovered_numeric_positions(message, &candidate.records, subject)
                        .is_empty()
            });
            (compatible && covered).then(|| {
                let mut issues = Vec::new();
                if !optional_positions.is_empty() {
                    issues.push("source_bound_optional_positions_repair".into());
                }
                if !numeric_positions.is_empty() {
                    issues.push("source_bound_numeric_positions_repair".into());
                }
                if !missing_named.is_empty() {
                    issues.push("source_bound_named_layout_repair".into());
                }
                (candidate, issues)
            })
        } else if complete && !positional_defaults.is_empty() {
            repair_positional_qualifications(&prior, &candidate, subject, &positional_defaults).map(
                |candidate| {
                    (
                        candidate,
                        vec!["source_bound_positional_qualification_repair".into()],
                    )
                },
            )
        } else if complete && preserve_prior_facts(&prior, &mut candidate) {
            Some((candidate, Vec::new()))
        } else if !authority && !complete {
            partial_parameter_refinement(&prior, candidate)
                .map(|review| (review, vec!["partial_parameter_progress".into()]))
        } else {
            None
        };
        let saved = FormalizationReview {
            position_reviews: Vec::new(),
            records: BTreeMap::new(),
            fingerprint: fingerprint.clone(),
        };
        self.checkpoint
            .message_formalization_reviews
            .insert(attempt.clone(), saved);
        if let Some((mut candidate, issues)) = recovered {
            let admitted = match self.admit_refinement(entity, &prior, &mut candidate) {
                Ok(()) => {
                    if issues
                        .iter()
                        .any(|s| s == "source_bound_counted_qualifications")
                        || !missing_named.is_empty()
                        || !positional_defaults.is_empty()
                        || !optional_positions.is_empty()
                        || !numeric_positions.is_empty()
                        || (prior
                            .records
                            .contains_key(&format!("{subject}:payload_contract"))
                            && !candidate
                                .records
                                .contains_key(&format!("{subject}:payload_contract")))
                    {
                        let evidence = serde_json::json!(prior.records).to_string();
                        let digest = extraction_fingerprint(&evidence, &[]);
                        self.checkpoint.message_formalization_reviews.insert(
                            format!("superseded_automatic_review:{entity}:{digest}"),
                            prior,
                        );
                    }
                    self.checkpoint
                        .message_formalization_reviews
                        .insert(entity.into(), candidate);
                    AttemptOutcome::Admitted { binding: None }
                }
                Err(issue) => AttemptOutcome::Exhausted {
                    reason: format!("review_admission_rejected:{issue}"),
                },
            };
            let advanced = matches!(admitted, AttemptOutcome::Admitted { .. });
            self.finish_refinement(&attempt, fingerprint, calls, issues, admitted);
            self.persist()?;
            return Ok(advanced);
        }
        self.finish_refinement(
            &attempt,
            fingerprint,
            calls,
            Vec::new(),
            AttemptOutcome::Exhausted {
                reason: "no_complete_compatible_refinement".into(),
            },
        );
        self.persist()?;
        Ok(false)
    }

    fn refine_named_presence(
        &mut self,
        entity: &str,
        subject: &str,
    ) -> Result<(), super::super::WorkflowResult> {
        const AUDIT: &str = r#"Independently verify the explicit presence marker for this exact named outgoing field. Confirm that the marker applies to this key in the current layout, that it is unconditional, and that this change leaves binding, default and value domain unchanged. Sender requirements are separate from parser tolerance. Reply exactly {"entailed":true} or {"entailed":false}."#;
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
        let audit = catalogue
            .bound_named_presence(message, &prior.records, subject)
            .into_iter()
            .find_map(|(key, witnesses)| {
                let &(optional, _) = witnesses
                    .first()
                    .filter(|(optional, _)| witnesses.iter().all(|(other, _)| other == optional))?;
                let evidence = witnesses
                    .into_iter()
                    .map(|(_, span)| format!("evidence:{}:{}", span.start, span.end))
                    .collect();
                let (id, candidate) = message_payload_cardinality::revise_key_presence(
                    &prior, subject, key, optional, &evidence,
                )?;
                let context = offer.field_repair_context(&prior, &candidate, &id, &evidence)?;
                let target = format!("source_named_presence_review:{entity}:{key}");
                (!self.refinement_finished(&target, &extraction_fingerprint(&context, &[AUDIT])))
                    .then_some(PayloadAudit {
                        target,
                        prompt: AUDIT,
                        context,
                        note: "source_bound_named_presence_repair",
                        candidate,
                    })
            });
        if let Some(audit) = audit {
            self.audit_payload_change(entity, prior, audit)?;
        }
        Ok(())
    }

    fn refine_cardinality(
        &mut self,
        entity: &str,
        subject: &str,
    ) -> Result<(), super::super::WorkflowResult> {
        const PROPOSE: &str = r#"The original document gives an outgoing payload count that disagrees with the accepted field presence. Identify precisely which currently optional fields the source independently establishes as unconditionally required. Inspect the original field list, mandatory and optional sections, and the ownership of each occurrence. A minimum count alone does not identify a required field. Alternative or conditional requirements cannot be reported as unconditional. Do not change any field's value, default, binding or ownership. Return {"required":["exact earlier record ID"]}, or null if a presence-only correction is unsupported."#;
        const AUDIT: &str = r#"Independently verify the proposed repair to outgoing required field presence. Use the original count, field list, exact required/optional wording and applicable qualifications. Check each selected field, reject arbitrary choices that merely satisfy the count, and distinguish outgoing construction from receive tolerance. Confirm that there is no missing alternative or qualification. Reply exactly {"entailed":true} or {"entailed":false}."#;
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct PresenceRepair {
            required: BTreeSet<String>,
        }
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
        if !catalogue.named_presence_groups(message, subject).is_empty() {
            return Ok(());
        }
        let contract = format!("{subject}:payload_contract");
        let partial_layout = if prior.records.contains_key(&contract) {
            None
        } else {
            message_payload_composition::compose(&prior, subject)
        };
        let layout = partial_layout.as_ref().unwrap_or(&prior);
        let Some(issue) = catalogue.cardinality_issue(message, &layout.records, subject) else {
            return Ok(());
        };
        if issue.minimum.is_none() {
            return Ok(());
        }
        let proof = self
            .ir
            .graph
            .nodes
            .iter()
            .filter_map(|node| match &node.data {
                NodeData::Evidence { quote, .. } if issue.evidence.contains(&node.id) => {
                    Some(quote)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let input = format!(
            "{}\nSource count witnesses: {}\nEarlier records: {}",
            offer.cardinality_repair_context(&prior),
            json!(proof),
            json!(layout.records)
        );
        if input.len() > 20_000 {
            return Ok(());
        }
        let target = format!("source_cardinality_review:{entity}");
        let fingerprint = extraction_fingerprint(&input, &[PROPOSE, AUDIT]);
        if self.refinement_finished(&target, &fingerprint) {
            if let Some(reason) = self.exhausted_reason(&target, &fingerprint) {
                self.review_partitioned_presence(
                    entity,
                    subject,
                    &issue,
                    &prior,
                    layout,
                    reason == "presence_audit_did_not_admit",
                )?;
            }
            return Ok(());
        }
        let before = self.calls();
        let proposal =
            self.llm
                .run_semantic_text_step(PROPOSE, &input, self.llm.max_tokens().min(384), false);
        let calls = self.calls() - before;
        *self.stage_calls.entry(target.clone()).or_default() += calls;
        let mut failure = "no_supported_presence_only_repair";
        let candidate = match proposal {
            Ok(answer) => match parse_stage_response::<PresenceRepair>(&answer) {
                Ok(proposal) => message_payload_cardinality::require_fields(
                    layout,
                    subject,
                    &proposal.required,
                    &issue,
                )
                .filter(|candidate| {
                    catalogue
                        .cardinality_issue(message, &candidate.records, subject)
                        .is_none()
                        && catalogue
                            .uncovered_named_presence(message, &candidate.records, subject)
                            .is_subset(&catalogue.uncovered_named_presence(
                                message,
                                &prior.records,
                                subject,
                            ))
                }),
                Err(reason) => {
                    failure = reason;
                    None
                }
            },
            Err(LlmCallResult::BlankTextCompletion) => {
                failure = "empty_model_response";
                None
            }
            Err(error) => {
                self.interrupt_attempt(&target, fingerprint, calls, Vec::new(), &error, None)?;
                return Err(super::super::WorkflowResult::LlmCallResult(error));
            }
        };
        let proposed = candidate.is_some();
        let accepted = if let Some(mut candidate) = candidate {
            let context = format!("{input}\nProposed records: {}", json!(candidate.records));
            keep_unreviewed_envelope(&prior, &mut candidate, subject);
            self.audit_payload_change(
                entity,
                prior.clone(),
                PayloadAudit {
                    target: format!("source_cardinality_audit:{entity}"),
                    prompt: AUDIT,
                    context,
                    note: "source_bound_required_presence_repair",
                    candidate,
                },
            )?
        } else {
            false
        };
        let outcome = if accepted {
            AttemptOutcome::Admitted { binding: None }
        } else {
            AttemptOutcome::Exhausted {
                reason: if proposed {
                    "presence_audit_did_not_admit"
                } else {
                    failure
                }
                .into(),
            }
        };
        self.finish_refinement(&target, fingerprint, calls, Vec::new(), outcome);
        self.persist()?;
        if !accepted {
            self.review_partitioned_presence(entity, subject, &issue, &prior, layout, proposed)?;
        }
        Ok(())
    }

    /// The count does not identify a mandatory slot. A complete named inventory
    /// with explicit optional markers can, however, isolate a hypothesis for
    /// independent review without asking for internal record identifiers.
    fn review_partitioned_presence(
        &mut self,
        entity: &str,
        subject: &str,
        issue: &message_payload_cardinality::Issue,
        prior: &FormalizationReview,
        layout: &FormalizationReview,
        prior_audit_rejected: bool,
    ) -> Result<(), super::super::WorkflowResult> {
        use crate::workflows::message_semantics::{Binding, Presence};
        const AUDIT: &str = r#"Independently decide whether the original outgoing declaration requires the proposed literal keys on every transmission. Check the actual division between the primary field list and the explicitly optional fields, the count and the meanings of all fields. A minimum alone cannot identify any field. Reject alternative groups, conditional presence, examples, incomplete inventories, or ambiguous wording. Ignore receiver tolerance. Reply exactly {"entailed":true} or {"entailed":false}."#;
        let Some(message) = self
            .ir
            .message_index
            .as_ref()
            .and_then(|index| index.get(entity))
        else {
            return Ok(());
        };
        let catalogue = message_catalogue::Catalogue::from_graph(&self.ir.graph);
        let mut keys = catalogue.named_slots(message);
        let annotations = catalogue.bound_named_presence(message, &prior.records, subject);
        let mut primary = BTreeSet::new();
        let mut proposed = BTreeSet::new();
        let mut field_ids = BTreeSet::new();
        let mut optional = BTreeSet::new();
        let Some(Fact::PayloadContract { parameters, .. }) = layout
            .records
            .get(&format!("{subject}:payload_contract"))
            .and_then(|record| record.finding.supported_fact())
        else {
            return Ok(());
        };
        for id in parameters {
            let Some(Fact::Parameter {
                binding: Binding::Key { name, .. },
                presence,
                ..
            }) = prior
                .records
                .get(id)
                .and_then(|record| record.finding.supported_fact())
            else {
                return Ok(());
            };
            if !keys.remove(name.as_str()) {
                return Ok(());
            }
            match (presence, annotations.get(name.as_str())) {
                (Presence::Optional {}, Some(marks))
                    if marks.iter().all(|(optional, _)| *optional) =>
                {
                    optional.insert(name.clone());
                }
                (Presence::Optional {}, None) => {
                    primary.insert(name.clone());
                    proposed.insert(name.clone());
                    field_ids.insert(id.clone());
                }
                (Presence::Required {}, None) => {
                    primary.insert(name.clone());
                }
                _ => return Ok(()),
            }
        }
        if !keys.is_empty() || optional.is_empty() {
            return Ok(());
        }
        let Some(mut candidate) =
            message_payload_cardinality::require_fields(layout, subject, &field_ids, issue)
        else {
            return Ok(());
        };
        if catalogue
            .cardinality_issue(message, &candidate.records, subject)
            .is_some()
        {
            return Ok(());
        }
        keep_unreviewed_envelope(prior, &mut candidate, subject);
        let partition = catalogue.partition_witnesses(message, &primary, &optional);
        // After a broad adverse audit, reconsider only the two independently
        // located source boundaries. Keep the adverse receipt in the checkpoint.
        if !prior_audit_rejected {
            let cells = catalogue
                .payload_quotes(message)
                .map(|(span, quote)| (format!("evidence:{}:{}", span.start, span.end), quote))
                .collect::<BTreeMap<_, _>>();
            let count = self
                .ir
                .graph
                .nodes
                .iter()
                .filter_map(|node| match &node.data {
                    NodeData::Evidence { quote, .. } if issue.evidence.contains(&node.id) => {
                        Some((&node.id, quote))
                    }
                    _ => None,
                })
                .collect::<BTreeMap<_, _>>();
            let context = json!({"declaration_cells": cells, "source_count": count,
                "proposed_required_keys": proposed, "explicit_optional_keys": optional,
                "earlier_fields": parameters.iter().map(|id| (id, &prior.records[id])).collect::<BTreeMap<_,_>>()}).to_string();
            if context.len() > 20_000 {
                return Ok(());
            }
            let target = format!("source_partitioned_presence:{entity}");
            let fingerprint = extraction_fingerprint(&context, &[AUDIT]);
            if self.audit_payload_change(
                entity,
                prior.clone(),
                PayloadAudit {
                    target: target.clone(),
                    prompt: AUDIT,
                    context,
                    note: "source_partitioned_presence_repair",
                    candidate: candidate.clone(),
                },
            )? || !matches!(
                self.exhausted_reason(&target, &fingerprint).as_deref(),
                Some("independent_payload_review_rejected" | "invalid_payload_review_response")
            ) {
                return Ok(());
            }
        }
        let Some(partition) = partition else {
            return Ok(());
        };
        const CLASSIFY: &str = "Classify the outgoing construction rule using the two original source columns. Before, marker and after are exact consecutive substrings in one cell. Decide the role of the keys printed before the optional marker in both the field list and the descriptions. Reply 1 if these are required primary keys and the remaining keys are optional additions. Reply 2 if the source requires a choice but allows different keys to satisfy it. Reply 3 if any primary key may be omitted or the definition is unclear. Do not treat receive-side tolerance or an example as a construction rule. Check the purpose of the command as well as the minimum count.";
        let context = json!({"columns":partition,"declared_minimum":issue.minimum}).to_string();
        let fingerprint = extraction_fingerprint(&context, &[CLASSIFY]);
        let target = format!("source_presence_marker_scope:{entity}");
        let cases = (issue.minimum == Some(1))
            .then(|| {
                message_payload_cardinality::PresenceCases::for_disputed_choice(
                    &prior.records,
                    subject,
                    &primary,
                    &optional,
                    &partition,
                )
            })
            .flatten();
        if self.refinement_finished(&target, &fingerprint) {
            if self.exhausted_reason(&target, &fingerprint).as_deref()
                == Some("source_requires_alternative_group")
                && let Some(cases) = cases
            {
                self.review_presence_cases(entity, prior, candidate, cases)?;
            }
            return Ok(());
        }
        let before = self.calls();
        let answer = self
            .llm
            .evidence_review(|| self.llm.run_text_choice_step(CLASSIFY, &context, 3));
        let calls = self.calls() - before;
        *self.stage_calls.entry(target.clone()).or_default() += calls;
        let verdict = match answer {
            Ok(raw) => raw.trim().to_owned(),
            Err(LlmCallResult::BlankTextCompletion) => String::new(),
            Err(error) => {
                self.interrupt_attempt(&target, fingerprint, calls, Vec::new(), &error, None)?;
                return Err(super::super::WorkflowResult::LlmCallResult(error));
            }
        };
        let (issues, outcome) = if verdict == "1" {
            self.accept_payload_change(
                entity,
                prior.clone(),
                candidate.clone(),
                "independently_confirmed_primary_field_list",
            )
        } else {
            let reason = match verdict.as_str() {
                "2" => "source_requires_alternative_group",
                "3" => "source_primary_membership_unclear",
                _ => "invalid_presence_scope_review",
            };
            (
                Vec::new(),
                AttemptOutcome::Exhausted {
                    reason: reason.into(),
                },
            )
        };
        self.finish_refinement(&target, fingerprint, calls, issues, outcome);
        self.persist()?;
        if verdict == "2"
            && let Some(cases) = cases
        {
            self.review_presence_cases(entity, prior, candidate, cases)?;
        }
        Ok(())
    }

    fn review_presence_cases(
        &mut self,
        entity: &str,
        prior: &FormalizationReview,
        candidate: FormalizationReview,
        cases: message_payload_cardinality::PresenceCases,
    ) -> Result<(), super::super::WorkflowResult> {
        const REVIEW: &str = r#"Independently check the listed hypothetical outgoing payloads against the original declaration, including what the primary field selects and what the optional section qualifies. For each supplied set of fields, can a sender construct that command? Treat the sample values as hypothetical, not defaults. Determine what the choice in the declaration is between: values_of_one_field, different_fields or unclear. Classify every numbered set exactly once as valid, invalid or uncertain. Use uncertain if the field selection or completeness is not established by the source. Receiver tolerance is a separate rule. Reply only {"choice_role":"...","valid":[numbers],"invalid":[numbers],"uncertain":[numbers]}."#;
        let target = format!("source_presence_counterexamples:{entity}");
        let fingerprint = extraction_fingerprint(&cases.context, &[REVIEW]);
        if self.refinement_finished(&target, &fingerprint) {
            if self.exhausted_reason(&target, &fingerprint).as_deref()
                == Some("key_choice_not_resolved_by_counterexamples")
            {
                self.review_labelled_operand(entity, prior, candidate, cases.labelled_choice)?;
            }
            return Ok(());
        }
        let before = self.calls();
        let answer = self.llm.run_semantic_text_step(
            REVIEW,
            &cases.context,
            self.llm.max_tokens().min(384),
            true,
        );
        let calls = self.calls() - before;
        *self.stage_calls.entry(target.clone()).or_default() += calls;
        let verdict = match answer {
            Ok(raw) => cases.assess(&raw),
            Err(LlmCallResult::BlankTextCompletion) => Err("empty_model_response"),
            Err(error) => {
                self.interrupt_attempt(&target, fingerprint, calls, Vec::new(), &error, None)?;
                return Err(super::super::WorkflowResult::LlmCallResult(error));
            }
        };
        let disputed = verdict == Err("key_choice_not_resolved_by_counterexamples");
        let (issues, outcome) = match verdict {
            Ok(()) => self.accept_payload_change(
                entity,
                prior.clone(),
                candidate.clone(),
                "independently_reviewed_presence_counterexamples",
            ),
            Err(reason) => (
                Vec::new(),
                AttemptOutcome::Exhausted {
                    reason: reason.into(),
                },
            ),
        };
        self.finish_refinement(&target, fingerprint, calls, issues, outcome);
        self.persist()?;
        if disputed {
            self.review_labelled_operand(entity, prior, candidate, cases.labelled_choice)?;
        }
        Ok(())
    }

    fn review_labelled_operand(
        &mut self,
        entity: &str,
        prior: &FormalizationReview,
        candidate: FormalizationReview,
        labelled_choice: Option<serde_json::Value>,
    ) -> Result<(), super::super::WorkflowResult> {
        const REVIEW: &str = r#"Independently assess the disputed single-operand construction. Read the original wire column, descriptive column and any shared omission rule. Check the exact left-hand key, the alternatives printed on its right, and what the separately optional argument supplies. Does the command require its operand even when the optional argument is present? A preceding reviewer accepted the optional argument alone. Reject the correction if the source permits that construction, supplies an implicit operand, allows a choice of keys, or the general rule conflicts with the specific declaration. A minimum count and the list of literal values alone cannot establish presence. Reply only {"entailed":true} or {"entailed":false}."#;
        let Some(mut evidence) = labelled_choice else {
            return Ok(());
        };
        let rules: Vec<_> = self
            .source
            .lines()
            .filter(|line| {
                let lower = line.to_ascii_lowercase();
                line.len() <= 1500
                    && lower.contains("transmit")
                    && lower.contains("mandatory")
                    && lower.contains("optional")
                    && lower.contains("omit")
            })
            .take(5)
            .collect();
        if rules.len() > 4 {
            return Ok(());
        }
        evidence["shared_omission_passages"] = json!(rules);
        evidence["source_minimum"] = json!(1);
        let target = format!("source_labelled_operand:{entity}");
        let context = evidence.to_string();
        if self.audit_payload_change(
            entity,
            prior.clone(),
            PayloadAudit {
                target: target.clone(),
                prompt: REVIEW,
                context: context.clone(),
                note: "independently_reviewed_labelled_operand",
                candidate: candidate.clone(),
            },
        )? {
            return Ok(());
        }
        if self
            .exhausted_reason(&target, &extraction_fingerprint(&context, &[REVIEW]))
            .is_some()
        {
            self.review_sender_partition(entity, prior, candidate, &evidence)?;
        }
        Ok(())
    }

    /// Reconstruct outgoing field roles without asking the model to endorse
    /// either competing answer. Receive tolerance belongs to a different contract.
    fn review_sender_partition(
        &mut self,
        entity: &str,
        prior: &FormalizationReview,
        candidate: FormalizationReview,
        evidence: &Value,
    ) -> Result<(), super::super::WorkflowResult> {
        use crate::workflows::message_semantics::{Binding, Presence};
        const ROLES: &str = r#"Extract only the outgoing wire key roles from these original definition columns. List the exact keys required on every transmission and the additional optional keys. Parenthesized labels on the right of an assignment describe possible values of its left-hand key. Check whether transmitting only the optional block would be a defined command; a tolerant receiver's behavior does not determine the sending contract. If a choice between different keys is permitted or anything is unresolved return null. Reply {"required":["key"],"optional":["key"],"optional_block_alone_valid":false} using the actual key names."#;
        const AUDIT: &str = r#"Check the extracted sender contract against the original description and wire list. Does the declaration require a selection for the indicated primary operand, with only the separately marked keys omittable? Check whether an optional-only command would leave its operation undefined. Reject if a missing primary selection has an implicit value or if another permitted combination contradicts this interpretation. Reply exactly {"entailed":true} or {"entailed":false}."#;
        let mut required = BTreeSet::new();
        let mut optional = BTreeSet::new();
        for record in candidate.records.values() {
            if let Some(Fact::Parameter {
                binding: Binding::Key { name, .. },
                presence,
                ..
            }) = record.finding.supported_fact()
            {
                match presence {
                    Presence::Required {} => {
                        required.insert(name.to_owned());
                    }
                    Presence::Optional {} => {
                        optional.insert(name.to_owned());
                    }
                    Presence::Conditional { .. } => return Ok(()),
                }
            }
        }
        if required.len() != 1 || optional.len() != 1 {
            return Ok(());
        }
        let columns = &evidence["original_columns"];
        let column_text = |name: &str| {
            let cell = &columns[name];
            format!(
                "{}{}{}",
                cell["before"].as_str().unwrap_or_default(),
                cell["marker"].as_str().unwrap_or_default(),
                cell["after"].as_str().unwrap_or_default()
            )
        };
        let names = required.union(&optional).collect::<BTreeSet<_>>();
        let original = json!({"descriptive_column":column_text("descriptions"),"wire_column":column_text("wire_list"),"accepted_wire_key_names":names,"shared_omission_passages":evidence["shared_omission_passages"],"declared_minimum":evidence["source_minimum"]});
        let context = original.to_string();
        let expected =
            json!({"required":required,"optional":optional,"optional_block_alone_valid":false});
        let target = format!("source_sender_key_roles:{entity}");
        let fingerprint = extraction_fingerprint(&context, &[ROLES, &expected.to_string()]);
        if !self.refinement_finished(&target, &fingerprint) {
            let before = self.calls();
            let reply = self.llm.run_semantic_text_step(
                ROLES,
                &context,
                self.llm.max_tokens().min(160),
                false,
            );
            let calls = self.calls() - before;
            *self.stage_calls.entry(target.clone()).or_default() += calls;
            #[derive(Deserialize, Serialize)]
            #[serde(deny_unknown_fields)]
            struct Roles {
                required: Vec<String>,
                optional: Vec<String>,
                optional_block_alone_valid: bool,
            }
            let result = match reply {
                Ok(raw) => parse_stage_response::<Roles>(&raw).and_then(|result| {
                    if result
                        .required
                        .iter()
                        .chain(&result.optional)
                        .any(|name| !names.contains(name))
                    {
                        Err("unknown_source_field_locator")
                    } else if json!(result) == expected {
                        Ok(())
                    } else {
                        Err("outgoing_key_roles_not_established")
                    }
                }),
                Err(LlmCallResult::BlankTextCompletion) => Err("empty_model_response"),
                Err(error) => {
                    self.interrupt_attempt(&target, fingerprint, calls, Vec::new(), &error, None)?;
                    return Err(super::super::WorkflowResult::LlmCallResult(error));
                }
            };
            let outcome = match result {
                Ok(()) => AttemptOutcome::Admitted { binding: None },
                Err(reason) => AttemptOutcome::Exhausted {
                    reason: reason.into(),
                },
            };
            self.finish_refinement(&target, fingerprint.clone(), calls, Vec::new(), outcome);
            self.persist()?;
        }
        let mut established = self
            .checkpoint
            .message_completion_attempts
            .get(&target)
            .is_some_and(|attempt| attempt.fingerprint == fingerprint && attempt.admitted());
        if self.exhausted_reason(&target, &fingerprint).as_deref()
            == Some("unknown_source_field_locator")
        {
            const BINDING: &str = r#"Independently check only the indicated key's outgoing presence in the supplied original definitions. Does the command require its operand selection on every transmission, including when a supplemental key is present? Check the actual assignment, its listed values and the scope of the optional marker in both columns. A minimum count or accepted incoming truncation is insufficient. Reply {"entailed":true} only if the specific outgoing field is mandatory, otherwise {"entailed":false}."#;
            let source = json!({"field":required.first(),"source":original});
            established = self.confirm_payload_check(
                &format!("sender_operand_presence:{entity}"),
                BINDING,
                &source.to_string(),
            )?;
        }
        if established {
            self.audit_payload_change(
                entity,
                prior.clone(),
                PayloadAudit {
                    target: format!("source_sender_key_roles_audit:{entity}"),
                    prompt: AUDIT,
                    context: json!({"source":original,"outgoing_roles":expected}).to_string(),
                    note: "independently_recovered_sender_key_roles",
                    candidate,
                },
            )?;
        }
        Ok(())
    }

    fn refine_units(
        &mut self,
        entity: &str,
        subject: &str,
    ) -> Result<(), super::super::WorkflowResult> {
        const AUDIT: &str = r#"Independently review these proposed changes to the units of the indicated payload positions. Check the original declaration, count, order and prose. Distinguish the quantity represented by each value from the units of related quantities, axis names and events. When two scales could apply, a null replacement means an exact unit cannot be assigned from the source. Keep all other qualifications. Affirm only when each previous unit is contradicted and the proposed replacement follows from the original definition. Reply exactly {"entailed":true} or {"entailed":false}."#;
        const EPOCH_AUDIT: &str = r#"Review only the dimension and unit of the listed outgoing fields using the exact normative cells. Confirm that these positions carry epoch-based times of the events, that the earlier angular units describe other quantities, and that the cited text establishes no specific unit of the timestamps. The proposed change keeps the epoch-based meaning and removes the unsupported unit. It does not change cardinality, defaults or unrelated properties. Reply exactly {"entailed":true} or {"entailed":false}."#;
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
        let target = format!("source_unit_review:{entity}");
        let catalogue = message_catalogue::Catalogue::from_graph(&self.ir.graph);
        let Some(mut conflict) = catalogue.unit_conflict(message, &prior.records, subject) else {
            self.blocked.remove(&target);
            return self.refine_named_epoch_units(entity, subject);
        };
        conflict
            .fields
            .retain(|id| matches!(prior.records[*id].finding, Finding::ModelSupported { .. }));
        if conflict.fields.is_empty() {
            self.blocked
                .insert(target, "source_unit_conflict_with_reviewed_field".into());
            return Ok(());
        }
        let Some(candidate) = conflict.correction(&prior) else {
            self.blocked
                .insert(target, "source_unit_conflict_with_reviewed_field".into());
            return Ok(());
        };
        if let Some(context) = offer.unit_repair_context(&prior, &conflict, &candidate) {
            if self.audit_payload_change(
                entity,
                prior.clone(),
                PayloadAudit {
                    target: target.clone(),
                    prompt: AUDIT,
                    context,
                    note: "source_bound_unit_repair",
                    candidate: candidate.clone(),
                },
            )? {
                return Ok(());
            }
        } else {
            self.blocked
                .insert(target, "missing_local_unit_evidence".into());
        }
        if conflict.epoch_based && conflict.documented_unit.is_none() {
            let cells = self
                .ir
                .graph
                .nodes
                .iter()
                .filter_map(|node| match &node.data {
                    NodeData::Evidence { quote, .. } if conflict.evidence.contains(&node.id) => {
                        Some(quote)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            let fields = conflict
                .fields
                .iter()
                .filter_map(|id| {
                    let Fact::Parameter { binding, unit, .. } =
                        prior.records[*id].finding.supported_fact()?
                    else {
                        return None;
                    };
                    Some(json!({"field": id, "binding": binding, "earlier_unit": unit}))
                })
                .collect::<Vec<_>>();
            if cells.len() == conflict.evidence.len()
                && fields.len() == conflict.fields.len()
                && self.audit_payload_change(
                    entity,
                    prior.clone(),
                    PayloadAudit {
                        target: format!("source_epoch_unit_review:{entity}"),
                        prompt: EPOCH_AUDIT,
                        context: format!(
                            "Exact source cells: {}\nAffected fields: {}",
                            json!(cells),
                            json!(fields)
                        ),
                        note: "source_bound_unit_repair",
                        candidate,
                    },
                )?
            {
                return Ok(());
            }
        }
        if conflict.fields.len() > 1
            && !prior
                .records
                .contains_key(&format!("{subject}:payload_contract"))
        {
            const SINGLE_UNIT: &str = r#"Independently compare the unit of this one outgoing position to its exact ordinal and the quantity represented in the original definition. Is its previous unit contradicted by the source, and does the replacement retain every established qualification? A null unit means the source establishes no particular scale for this field. Do not decide the units of any other position or infer payload completeness. Reply {"entailed":true} or {"entailed":false}."#;
            for &id in &conflict.fields {
                let single = message_payload_quality::UnitConflict {
                    fields: [id].into(),
                    evidence: conflict.evidence.clone(),
                    documented_unit: conflict.documented_unit,
                    epoch_based: conflict.epoch_based,
                };
                let Some(candidate) = single.correction(&prior) else {
                    continue;
                };
                let Some(context) = offer.unit_repair_context(&prior, &single, &candidate) else {
                    continue;
                };
                let target = format!("source_field_unit:{id}");
                if self
                    .refinement_finished(&target, &extraction_fingerprint(&context, &[SINGLE_UNIT]))
                {
                    continue;
                }
                self.audit_payload_change(
                    entity,
                    prior.clone(),
                    PayloadAudit {
                        target,
                        prompt: SINGLE_UNIT,
                        context,
                        note: "source_bound_unit_repair",
                        candidate,
                    },
                )?;
                break;
            }
        }
        Ok(())
    }

    fn refine_named_epoch_units(
        &mut self,
        entity: &str,
        subject: &str,
    ) -> Result<(), super::super::WorkflowResult> {
        use crate::workflows::message_semantics::{Binding, ValueType};
        const AUDIT: &str = r#"Independently verify the proposed unit of this one named wire operand. Check its exact binding, the statement defining the time and reference epoch, and the original operand declaration. Verify that both describe this exact quantity and scale. Reject alternate or conditional units, an example-only unit or a different field's unit. Keep the existing type, presence and other qualifications. Reply exactly {"entailed":true} or {"entailed":false}."#;
        let Some((offer, prior)) = self.current_formalization(entity) else {
            return Ok(());
        };
        if prior
            .records
            .contains_key(&format!("{subject}:payload_alternatives"))
        {
            return Ok(());
        }
        let Some(message) = self
            .ir
            .message_index
            .as_ref()
            .and_then(|index| index.get(entity))
        else {
            return Ok(());
        };
        let catalogue = message_catalogue::Catalogue::from_graph(&self.ir.graph);
        for (id, field) in &prior.records {
            let Finding::ModelSupported {
                fact:
                    Fact::Parameter {
                        message: owner,
                        binding: Binding::Key { name, .. },
                        value: ValueType::LogicalDecimal {} | ValueType::LogicalInteger {},
                        unit: None,
                        ..
                    },
            } = &field.finding
            else {
                continue;
            };
            if owner != subject {
                continue;
            }
            let Some((unit, evidence)) = catalogue.named_epoch_unit(message, name) else {
                continue;
            };
            let Some(candidate) = message_payload_quality::qualify_named_epoch_unit(
                &prior, subject, id, unit, &evidence,
            ) else {
                continue;
            };
            let Some(mut context) = offer.field_repair_context(&prior, &candidate, id, &evidence)
            else {
                continue;
            };
            // A comparison inherits the scale of its wire operand. Include the
            // changed comparison in the scoped receipt so a prior verdict for
            // the field alone cannot be reused for a different repair.
            for (record_id, record) in &candidate.records {
                if matches!(
                    record.finding.supported_fact(),
                    Some(Fact::BehaviorRule { .. })
                ) && prior.records.get(record_id) != Some(record)
                {
                    context.push_str(&format!(
                        "\nExisting comparison with its operand's scale: {}",
                        json!(record)
                    ));
                }
            }
            let target = format!("source_named_epoch_unit:{id}");
            if self.refinement_finished(&target, &extraction_fingerprint(&context, &[AUDIT])) {
                continue;
            }
            return self
                .audit_payload_change(
                    entity,
                    prior,
                    PayloadAudit {
                        target,
                        prompt: AUDIT,
                        context,
                        note: "source_bound_unit_repair",
                        candidate,
                    },
                )
                .map(|_| ());
        }
        Ok(())
    }

    fn refine_positional_default(
        &mut self,
        entity: &str,
        subject: &str,
    ) -> Result<(), super::super::WorkflowResult> {
        const AUDIT: &str = r#"Independently verify the proposed default on this one positional field. Locate the field by its explicit ordinal or its label in the ordered declaration, verify the wire position and source clause that gives a default on omission, and confirm the draft changes only presence on omission and the effective default. Reply exactly {"entailed":true} or {"entailed":false}."#;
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
        let audit =
            catalogue
                .positional_defaults(message)
                .into_iter()
                .find_map(|(index, witnesses)| {
                    let first = witnesses
                        .first()
                        .filter(|first| witnesses.iter().all(|other| other.value == first.value))?;
                    let evidence = witnesses
                        .iter()
                        .flat_map(|witness| &witness.evidence)
                        .map(|span| format!("evidence:{}:{}", span.start, span.end))
                        .collect::<BTreeSet<_>>();
                    let (id, candidate) = message_payload_quality::restore_positional_default(
                        &prior,
                        subject,
                        index,
                        &first.value,
                        &evidence,
                    )?;
                    let context = offer.field_repair_context(&prior, &candidate, &id, &evidence)?;
                    let target = format!("positional_default_review:{entity}:{index}");
                    if self
                        .refinement_finished(&target, &extraction_fingerprint(&context, &[AUDIT]))
                    {
                        return None;
                    }
                    Some(PayloadAudit {
                        target,
                        prompt: AUDIT,
                        context,
                        note: "source_bound_positional_default_repair",
                        candidate,
                    })
                });
        if let Some(audit) = audit {
            self.audit_payload_change(entity, prior, audit)?;
        }
        Ok(())
    }

    fn refine_named_domain(
        &mut self,
        entity: &str,
        subject: &str,
    ) -> Result<(), super::super::WorkflowResult> {
        const AUDIT: &str = r#"Independently verify the proposed exact enumeration for this one named field. Check that the selected operative clauses define a closed exhaustive value set for this exact wire key. Confirm that examples, alternative layouts and later extension rules do not change the domain. Confirm all other field qualifications are preserved. Reply exactly {"entailed":true} or {"entailed":false}."#;
        const NEW_FIELD_AUDIT: &str = r#"Independently verify the proposed new sender field using the original declaration and its owned continuation cells. Judge this field in isolation from the completeness of the payload. Check the exact wire key, separator, outgoing presence, defaults and applicable conditions. Follow a presence heading into its continuation rows only where the heading still applies. Read the wire value list and accompanying descriptions together. Compare every literal with its exact case and check for additional allowed values, conflicting definitions and any qualifications missing from the proposal. Reply exactly {"entailed":true} or {"entailed":false}."#;
        const INTEGER_AUDIT: &str = r#"Verify the proposed integer enumeration against the original description and the labelled wire value list for this exact named field. Are these values integers with the stated meanings, and do they exhaust the allowed values? Reject opaque codes that merely look numeric, different spellings or aliases, open extensions, examples and any change to presence or omission. Reply exactly {"entailed":true} or {"entailed":false}."#;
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
        let audit =
            catalogue
                .named_enumerations(message)
                .into_iter()
                .find_map(|(name, witnesses)| {
                    let first = witnesses.first().filter(|first| {
                        witnesses.iter().all(|other| other.values == first.values)
                    })?;
                    let evidence = witnesses
                        .iter()
                        .map(|witness| {
                            format!("evidence:{}:{}", witness.span.start, witness.span.end)
                        })
                        .collect::<BTreeSet<_>>();
                    let (id, candidate, evidence) = message_payload_quality::restore_named_domain(
                        &prior,
                        subject,
                        name,
                        &first.values,
                        &evidence,
                    )
                    .map(|(id, candidate)| (id, candidate, evidence))
                    .or_else(|| {
                        offer.missing_named_domain(&prior, name, &first.values, &witnesses)
                    })?;
                    let context = offer.field_repair_context(&prior, &candidate, &id, &evidence)?;
                    let target = format!("named_enumeration_review:{entity}:{name}");
                    let prompt = if prior.records.contains_key(&id) {
                        AUDIT
                    } else {
                        NEW_FIELD_AUDIT
                    };
                    (!self
                        .refinement_finished(&target, &extraction_fingerprint(&context, &[prompt])))
                    .then_some(PayloadAudit {
                        target,
                        prompt,
                        context,
                        note: "source_bound_named_enumeration_repair",
                        candidate,
                    })
                });
        let audit = audit.or_else(|| {
            catalogue
                .enumeration_meanings(message, subject, &prior.records)
                .into_values()
                .find_map(|meanings| {
                    let Finding::Structural {
                        fact: Fact::EnumerationMeanings { parameter, .. },
                    } = &meanings.finding
                    else {
                        return None;
                    };
                    let candidate = message_payload_quality::named_integer_enumeration(
                        &prior, subject, parameter, &meanings,
                    )?;
                    let context = offer.field_repair_context(
                        &prior,
                        &candidate,
                        parameter,
                        &meanings.evidence,
                    )?;
                    let target = format!("named_integer_enumeration_review:{parameter}");
                    (!self.refinement_finished(
                        &target,
                        &extraction_fingerprint(&context, &[INTEGER_AUDIT]),
                    ))
                    .then_some(PayloadAudit {
                        target,
                        prompt: INTEGER_AUDIT,
                        context,
                        note: "source_bound_named_enumeration_repair",
                        candidate,
                    })
                })
        });
        if let Some(audit) = audit {
            self.audit_payload_change(entity, prior, audit)?;
        }
        Ok(())
    }

    fn current_formalization<'scope>(
        &self,
        entity: &'scope str,
    ) -> Option<(FormalizationOffer<'scope>, FormalizationReview)>
    where
        'document: 'scope,
    {
        let prior = self.checkpoint.message_formalization_reviews.get(entity)?;
        let offer = FormalizationOffer::new(self.ir, entity, self.source)?;
        (prior.fingerprint == offer.fingerprint()
            && prior
                .records
                .iter()
                .all(|(id, record)| self.ir.message_semantics.get(id) == Some(record)))
        .then(|| (offer, prior.clone()))
    }

    fn refine_named_qualification(
        &mut self,
        entity: &str,
    ) -> Result<(), super::super::WorkflowResult> {
        let Some((offer, prior)) = self.current_formalization(entity) else {
            return Ok(());
        };
        for key in offer.named_fields_needing_review(&prior) {
            let Some((context, candidate)) = offer.named_qualification(&prior, key) else {
                continue;
            };
            let target = format!("named_parameter_qualification:{entity}:{key}");
            let prompt = message_formalization::NAMED_QUALIFICATION_AUDIT;
            if self.refinement_finished(&target, &extraction_fingerprint(&context, &[prompt])) {
                continue;
            }
            return self
                .audit_payload_change(
                    entity,
                    prior,
                    PayloadAudit {
                        target,
                        prompt,
                        context,
                        note: "source_bound_named_qualification_repair",
                        candidate,
                    },
                )
                .map(|_| ());
        }
        Ok(())
    }

    fn compose_recovered_fields(
        &mut self,
        entity: &str,
        subject: &str,
    ) -> Result<bool, super::super::WorkflowResult> {
        const AUDIT: &str = r#"Independently verify that the supplied already reviewed fields exhaust the outgoing logical payload. Do not propose or re-extract any fields. Check all original current declaration passages and their surrounding context for omitted fields, ordering, counts, units, defaults, constants, ranges, enumerations, indexed repetitions and conditions. Check the actual presence and domains in the supplied fields. Reject an unknown or incomplete layout, including an omitted optional field. Ignore higher-level behavior with no effect on the wire payload. Reply exactly {"entailed":true} or {"entailed":false}."#;
        const LAYOUT_AUDIT: &str = r#"Independently audit only outgoing layout and exhaustiveness. Match all owned normative rows and continuations to the supplied positions and exact named slots. Confirm the original count, order, unconditional and optional presence, and any material alternative or conditional layout. Reject any omitted slot or unsupported membership. Value domains are reviewed separately. Reply exactly {"entailed":true} or {"entailed":false}."#;
        const DOMAIN_AUDIT: &str = r#"Independently audit only the proposed outgoing field domains and qualifications. Compare the exact field ownership, normative type, units, enumeration, range, constant and omission default of each supplied field to the original source. Leave layout and exhaustiveness to the separate layout review. Reject any undocumented or missing material property. Reply exactly {"entailed":true} or {"entailed":false}."#;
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
        let mut counted_complete = None;
        // A broad partial proposal plus its exhausted refinement can leave a
        // single position from a counted list. Review the original column once.
        if self
            .checkpoint
            .message_completion_attempts
            .get(&format!("refinement:{entity}"))
            .is_some_and(|attempt| matches!(attempt.outcome, AttemptOutcome::Exhausted { .. }))
            && let Some(prefix) = catalogue.counted_numeric_prefix(message)
            && let Some((candidate, context)) = offer.counted_position_candidate(&prior, &prefix)
        {
            if prior.records != candidate.records {
                const PREFIX_AUDIT: &str = r#"Independently verify these outgoing positional fields against the original count, type column and descriptions. Check each label, wire order, type, unit, required presence and all value restrictions. Does the count and position list require exactly this prefix? A minimum count alone cannot identify required fields. Reject alternatives, swapped fields, an omitted unit or constraint, or an optional position mistaken for required. Named extensions and complete contract coverage are assessed separately. Reply exactly {"entailed":true} or {"entailed":false}."#;
                return self.audit_payload_change(
                    entity,
                    prior,
                    PayloadAudit {
                        target: format!("counted_position_prefix:{entity}"),
                        prompt: PREFIX_AUDIT,
                        context,
                        note: "source_counted_position_prefix",
                        candidate,
                    },
                );
            }
            if prefix.exact {
                counted_complete =
                    message_payload_composition::compose_counted_positions(&prior, subject);
            }
        }
        // A numbered type column can ground reassembly after separate field
        // reviews. Keep both exhaustive layout and domain audits below.
        if counted_complete.is_none()
            && let Some(count)=catalogue.counted_size(message)
            && (0..count).all(|n| prior.records.values().any(|r| matches!(r.finding.supported_fact(),Some(Fact::Parameter{message,binding:crate::workflows::message_semantics::Binding::Position{index},..}) if *index==n && message==subject)))
            {
            counted_complete=message_payload_composition::compose_counted_positions(&prior,subject);
        }
        if counted_complete.is_none()
            && catalogue.joined_contract(message).is_some()
            && let Some(record) = prior.records.get(&format!("{subject}:payload_contract"))
            && !record.finding.is_reviewed()
            && !catalogue
                .joined_contract_gaps(message, subject, &prior.records)
                .is_empty()
        {
            let mut fields = prior.clone();
            fields
                .records
                .remove(&format!("{subject}:payload_contract"));
            counted_complete =
                message_payload_composition::compose_counted_positions(&fields, subject);
        }
        let counted_layout = counted_complete.is_some();
        let Some(candidate) =
            counted_complete.or_else(|| message_payload_composition::compose(&prior, subject))
        else {
            const BINDING_AUDIT: &str = r#"Independently decide whether these two earlier records describe one outgoing wire field. Check every original owned row and the exact slot and column. Does the source define only this named key, exclude a separate positional field here, and entail the proposed presence, units, value domain, default and qualifications? Check any differences in time reference or unit explicitly. A missing position number alone proves nothing. Reject unclear ownership, a second role, alternative layouts, competing unit interpretations or omitted restrictions. Reply exactly {"entailed":true} or {"entailed":false}."#;
            for (id, context, candidate) in offer.misplaced_named_positions(&prior) {
                if self.audit_payload_change(
                    entity,
                    prior.clone(),
                    PayloadAudit {
                        target: format!("duplicate_named_position:{id}"),
                        prompt: BINDING_AUDIT,
                        context,
                        candidate,
                        note: "source_reconciled_named_position",
                    },
                )? {
                    return Ok(true);
                }
            }
            return Ok(false);
        };
        let focused_prefixes = [
            format!("named_parameter_refinement:{entity}:"),
            format!("named_parameter_qualification:{entity}:"),
        ];
        let has_field_review = || {
            self.checkpoint
                .message_completion_attempts
                .iter()
                .any(|(target, attempt)| {
                    attempt.admitted()
                        && focused_prefixes
                            .iter()
                            .any(|prefix| target.starts_with(prefix))
                })
        };
        let structured_slots = !catalogue.named_slots(message).is_empty();
        if (!counted_layout && !structured_slots && !has_field_review())
            || !offer.named_fields_needing_review(&candidate).is_empty()
            || catalogue
                .cardinality_issue(message, &candidate.records, subject)
                .is_some()
            || !catalogue
                .contract_gaps(&candidate.records, subject, message)
                .is_empty()
            || catalogue
                .unit_conflict(message, &candidate.records, subject)
                .is_some()
        {
            return Ok(false);
        }
        let Some(context) = offer.payload_composition_context(&prior, &candidate) else {
            return Ok(false);
        };
        let target = format!("payload_composition:{entity}");
        let note = "independently_reviewed_payload_composition";
        if self.audit_payload_change(
            entity,
            prior.clone(),
            PayloadAudit {
                target: target.clone(),
                prompt: AUDIT,
                context: context.clone(),
                note,
                candidate: candidate.clone(),
            },
        )? {
            return Ok(true);
        }
        let fingerprint = extraction_fingerprint(&context, &[AUDIT]);
        if !self
            .exhausted_reason(&target, &fingerprint)
            .is_some_and(|reason| {
                matches!(
                    reason.as_str(),
                    "independent_payload_review_rejected" | "invalid_payload_review_response"
                )
            })
            || !self.confirm_payload_check(
                &format!("payload_composition_layout:{entity}"),
                LAYOUT_AUDIT,
                &context,
            )?
        {
            return Ok(false);
        }
        let domains = format!("payload_composition_domains:{entity}");
        let domain_fingerprint = extraction_fingerprint(&context, &[DOMAIN_AUDIT]);
        if self.audit_payload_change(
            entity,
            prior.clone(),
            PayloadAudit {
                target: domains.clone(),
                prompt: DOMAIN_AUDIT,
                context,
                note,
                candidate: candidate.clone(),
            },
        )? {
            return Ok(true);
        }
        if !matches!(
            self.exhausted_reason(&domains, &domain_fingerprint)
                .as_deref(),
            Some("independent_payload_review_rejected" | "invalid_payload_review_response")
        ) {
            return Ok(false);
        }
        const FIELD_AUDIT: &str = r#"Independently verify one field against its original citations and the owned declaration. Are the proposed binding, value type, unit, presence, full enumeration, range, constant and omission default all justified? Reject any missing material qualification, contradictory source clause or mismatched citation. The layout and other fields are reviewed separately. Reply exactly {"entailed":true} or {"entailed":false}."#;
        let Some(Fact::PayloadContract { parameters, .. }) = candidate
            .records
            .get(&format!("{subject}:payload_contract"))
            .and_then(|record| record.finding.supported_fact())
        else {
            return Ok(false);
        };
        if !(2..=16).contains(&parameters.len()) {
            return Ok(false);
        }
        // Audit all fields even after one rejection: a continuation can reuse
        // the unaffected decisions when a disputed field is later repaired.
        let mut supported = true;
        for id in parameters {
            let Some(context) = offer.field_domain_context(&prior, id) else {
                self.blocked.insert(
                    format!("composed_field_domain:{id}"),
                    "missing_owned_field_evidence".into(),
                );
                supported = false;
                continue;
            };
            supported &= self.confirm_payload_check(
                &format!("composed_field_domain:{id}"),
                FIELD_AUDIT,
                &context,
            )?;
        }
        if !supported {
            return Ok(false);
        }
        let target = format!("payload_composition_from_fields:{entity}");
        let fingerprint = extraction_fingerprint(&domain_fingerprint, &[FIELD_AUDIT]);
        if self.refinement_finished(&target, &fingerprint) {
            return Ok(false);
        }
        let (issues, outcome) = self.accept_payload_change(
            entity,
            prior,
            candidate,
            "composed_from_independent_field_domains",
        );
        let advanced = matches!(outcome, AttemptOutcome::Admitted { .. });
        self.finish_refinement(&target, fingerprint, 0, issues, outcome);
        self.persist()?;
        Ok(advanced)
    }

    fn confirm_payload_check(
        &mut self,
        target: &str,
        prompt: &str,
        context: &str,
    ) -> Result<bool, super::super::WorkflowResult> {
        let fingerprint = extraction_fingerprint(context, &[prompt]);
        let malformed = if self.refinement_finished(target, &fingerprint) {
            *self.audit_reuse.entry(target.to_owned()).or_default() += 1;
            self.exhausted_reason(target, &fingerprint).as_deref()
                == Some("invalid_payload_review_response")
        } else {
            let (verdict, calls) =
                self.request_payload_audit(target, &fingerprint, prompt, context)?;
            let malformed = verdict.is_none();
            self.save_verdict(target, fingerprint, calls, verdict)?;
            malformed
        };
        if !malformed {
            return Ok(self
                .checkpoint
                .message_completion_attempts
                .get(target)
                .is_some_and(CompletionAttempt::admitted));
        }
        // An unreadable reply contains no negative semantic judgment. Request
        // the same independent decision with a constrained output channel.
        let retry = format!("structured_verdict:{target}");
        let fingerprint = extraction_fingerprint(context, &[prompt, message_framing::REVIEW_JSON]);
        if self.refinement_finished(&retry, &fingerprint) {
            *self.audit_reuse.entry(retry.clone()).or_default() += 1;
            return Ok(self
                .checkpoint
                .message_completion_attempts
                .get(&retry)
                .is_some_and(CompletionAttempt::admitted));
        }
        let before = self.calls();
        let reply = self.llm.evidence_review(|| {
            self.llm.run_text_grammar_step(
                prompt,
                context,
                self.llm.max_tokens().min(64),
                message_framing::REVIEW_JSON,
            )
        });
        let calls = self.calls() - before;
        *self.stage_calls.entry(retry.clone()).or_default() += calls;
        let verdict = match reply {
            Ok(raw) => parse_stage_response::<PayloadAuditVerdict>(&raw).ok(),
            Err(LlmCallResult::BlankTextCompletion) => None,
            Err(error) => {
                self.interrupt_attempt(&retry, fingerprint, calls, Vec::new(), &error, None)?;
                return Err(super::super::WorkflowResult::LlmCallResult(error));
            }
        };
        self.save_verdict(&retry, fingerprint, calls, verdict)
    }

    fn save_verdict(
        &mut self,
        target: &str,
        fingerprint: String,
        calls: usize,
        verdict: Option<PayloadAuditVerdict>,
    ) -> Result<bool, super::super::WorkflowResult> {
        let (accepted, outcome) = match verdict {
            Some(PayloadAuditVerdict { entailed: true }) => {
                (true, AttemptOutcome::Admitted { binding: None })
            }
            Some(_) => (
                false,
                AttemptOutcome::Exhausted {
                    reason: "independent_payload_review_rejected".into(),
                },
            ),
            None => (
                false,
                AttemptOutcome::Exhausted {
                    reason: "invalid_payload_review_response".into(),
                },
            ),
        };
        self.finish_refinement(target, fingerprint, calls, Vec::new(), outcome);
        self.persist()?;
        Ok(accepted)
    }

    fn request_payload_audit(
        &mut self,
        target: &str,
        fingerprint: &str,
        prompt: &str,
        context: &str,
    ) -> Result<(Option<PayloadAuditVerdict>, usize), super::super::WorkflowResult> {
        let before = self.calls();
        let reply =
            self.llm
                .run_semantic_text_step(prompt, context, self.llm.max_tokens().min(120), true);
        let calls = self.calls() - before;
        *self.stage_calls.entry(target.into()).or_default() += calls;
        let verdict = match reply {
            Ok(reply) => parse_stage_response::<PayloadAuditVerdict>(&reply).ok(),
            Err(LlmCallResult::BlankTextCompletion) => None,
            Err(error) => {
                self.interrupt_attempt(
                    target,
                    fingerprint.into(),
                    calls,
                    Vec::new(),
                    &error,
                    None,
                )?;
                return Err(super::super::WorkflowResult::LlmCallResult(error));
            }
        };
        Ok((verdict, calls))
    }

    fn audit_payload_change(
        &mut self,
        entity: &str,
        prior: FormalizationReview,
        audit: PayloadAudit,
    ) -> Result<bool, super::super::WorkflowResult> {
        self.review_payload_change(entity, prior, audit, false)
    }

    fn review_payload_change(
        &mut self,
        entity: &str,
        prior: FormalizationReview,
        audit: PayloadAudit,
        constrained_verdict: bool,
    ) -> Result<bool, super::super::WorkflowResult> {
        let PayloadAudit {
            target,
            prompt,
            context,
            note,
            candidate,
        } = audit;
        let fingerprint = if constrained_verdict {
            extraction_fingerprint(&context, &[prompt, message_framing::REVIEW_JSON])
        } else {
            extraction_fingerprint(&context, &[prompt])
        };
        if self.refinement_finished(&target, &fingerprint) {
            return Ok(false);
        }
        let (verdict, calls) = if constrained_verdict {
            let before = self.calls();
            let reply = self.llm.evidence_review(|| {
                self.llm.run_text_grammar_step(
                    prompt,
                    &context,
                    self.llm.max_tokens().min(64),
                    message_framing::REVIEW_JSON,
                )
            });
            let calls = self.calls() - before;
            *self.stage_calls.entry(target.clone()).or_default() += calls;
            let verdict = match reply {
                Ok(raw) => parse_stage_response::<PayloadAuditVerdict>(&raw).ok(),
                Err(LlmCallResult::BlankTextCompletion) => None,
                Err(error) => {
                    self.interrupt_attempt(&target, fingerprint, calls, Vec::new(), &error, None)?;
                    return Err(super::super::WorkflowResult::LlmCallResult(error));
                }
            };
            (verdict, calls)
        } else {
            self.request_payload_audit(&target, &fingerprint, prompt, &context)?
        };
        let (issues, outcome) = match verdict {
            Some(PayloadAuditVerdict { entailed: true }) => {
                self.accept_payload_change(entity, prior, candidate, note)
            }
            Some(PayloadAuditVerdict { entailed: false }) => (
                Vec::new(),
                AttemptOutcome::Exhausted {
                    reason: "independent_payload_review_rejected".into(),
                },
            ),
            None => (
                Vec::new(),
                AttemptOutcome::Exhausted {
                    reason: "invalid_payload_review_response".into(),
                },
            ),
        };
        let advanced = matches!(outcome, AttemptOutcome::Admitted { .. });
        self.finish_refinement(&target, fingerprint, calls, issues, outcome);
        self.persist()?;
        Ok(advanced)
    }

    fn accept_payload_change(
        &mut self,
        entity: &str,
        prior: FormalizationReview,
        mut candidate: FormalizationReview,
        note: &str,
    ) -> (Vec<String>, AttemptOutcome) {
        match self.admit_refinement(entity, &prior, &mut candidate) {
            Ok(()) => {
                let digest =
                    extraction_fingerprint(&serde_json::json!(prior.records).to_string(), &[]);
                self.checkpoint.message_formalization_reviews.insert(
                    format!("superseded_automatic_review:{entity}:{digest}"),
                    prior,
                );
                self.checkpoint
                    .message_formalization_reviews
                    .insert(entity.into(), candidate);
                (
                    vec![note.into()],
                    AttemptOutcome::Admitted { binding: None },
                )
            }
            Err(reason) => (
                Vec::new(),
                AttemptOutcome::Exhausted {
                    reason: format!("review_admission_rejected:{reason}"),
                },
            ),
        }
    }

    fn named_field_task(
        &self,
        entity: &str,
        key: &str,
        offer: &FormalizationOffer<'_>,
        prior: &FormalizationReview,
    ) -> Option<message_formalization::NamedFieldTask> {
        use message_formalization::{NamedFieldStrategy, NamedFieldTask};
        let (selected, context) = offer.named_field_context(prior, key)?;
        let target = format!("named_parameter_refinement:{entity}:{key}");
        let fingerprint = FormalizationOffer::named_field_fingerprint(&context);
        if !self.refinement_finished(&target, &fingerprint) {
            return Some(NamedFieldTask {
                target,
                fingerprint,
                selected,
                context,
                strategy: NamedFieldStrategy::Focused,
            });
        }
        let attempt = self.checkpoint.message_completion_attempts.get(&target)?;
        attempt.exhausted_reason(&fingerprint, &self.inference_profile)?;
        if attempt
            .issues
            .iter()
            .any(|issue| issue == "named_constant_candidate_from_source")
            && attempt.issues.iter().any(|issue| {
                matches!(
                    issue.as_str(),
                    "named_parameter_review_rejected" | "named_parameter_review_invalid_response"
                )
            })
            && let Some((context, fingerprint)) =
                offer.optional_constant_context(key, &selected, &context)
        {
            let target = format!("source_optional_constant:{entity}:{key}");
            return (!self.refinement_finished(&target, &fingerprint)).then_some(NamedFieldTask {
                target,
                fingerprint,
                selected,
                context,
                strategy: NamedFieldStrategy::SourceConstant,
            });
        }
        if !attempt.issues.iter().any(|issue| {
            matches!(
                issue.as_str(),
                "named_parameter_proposal_unbound_or_unsupported"
                    | "named_parameter_response_schema"
                    | "named_parameter_proposal_invalid_evidence"
            )
        }) {
            return None;
        }
        let (context, fingerprint) = offer.bound_field_context(key, &selected, &context)?;
        let target = format!("bound_named_field_value:{entity}:{key}");
        if !self.refinement_finished(&target, &fingerprint) {
            return Some(NamedFieldTask {
                target,
                fingerprint,
                selected,
                context,
                strategy: NamedFieldStrategy::BoundValue,
            });
        }
        let prior = self.checkpoint.message_completion_attempts.get(&target)?;
        prior.exhausted_reason(&fingerprint, &self.inference_profile)?;
        if !prior.issues.iter().any(|issue| {
            matches!(
                issue.as_str(),
                "named_parameter_review_rejected"
                    | "bound_field_domain_literal_missing_from_citations"
                    | "named_parameter_proposal_invalid_evidence"
            )
        }) {
            return None;
        }
        let fingerprint = offer.source_text_fingerprint(key, &selected, &context)?;
        let target = format!("source_typed_named_field:{entity}:{key}");
        (!self.refinement_finished(&target, &fingerprint)).then_some(NamedFieldTask {
            target,
            fingerprint,
            selected,
            context,
            strategy: NamedFieldStrategy::SourceText,
        })
    }

    fn refine_named_field(&mut self, entity: &str) -> Result<(), super::super::WorkflowResult> {
        use super::super::WorkflowResult;
        let Some((offer, prior)) = self.current_formalization(entity) else {
            return Ok(());
        };
        let keys = offer.named_fields_needing_review(&prior);
        if keys.is_empty() {
            let prefix = format!("named_parameter_refinement:{entity}:");
            self.blocked
                .retain(|attempt, _| !attempt.starts_with(&prefix));
        }
        for key in keys {
            let Some(task) = self.named_field_task(entity, key, &offer, &prior) else {
                continue;
            };
            let before = self.calls();
            let mut issues = Vec::new();
            let candidate = offer.recover_named_field(key, &prior, &task, self.llm, &mut issues);
            let attempt = task.target;
            let fingerprint = task.fingerprint;
            let calls = self.calls() - before;
            *self.stage_calls.entry(attempt.clone()).or_default() += calls;
            let candidate = match candidate {
                Ok(candidate) => {
                    candidate.and_then(|candidate| partial_parameter_refinement(&prior, candidate))
                }
                Err(error) => {
                    self.interrupt_attempt(&attempt, fingerprint, calls, issues, &error, None)?;
                    return Err(WorkflowResult::LlmCallResult(error));
                }
            };
            let contract = format!("{}:payload_contract", offer.subject());
            let outcome = match candidate {
                Some(mut candidate) => {
                    match self.admit_refinement(entity, &prior, &mut candidate) {
                        Ok(()) => {
                            if prior.records.contains_key(&contract)
                                && !candidate.records.contains_key(&contract)
                            {
                                let digest = extraction_fingerprint(
                                    &serde_json::json!(prior.records).to_string(),
                                    &[],
                                );
                                self.checkpoint.message_formalization_reviews.insert(
                                    format!("superseded_automatic_review:{entity}:{digest}"),
                                    prior,
                                );
                            }
                            self.checkpoint
                                .message_formalization_reviews
                                .insert(entity.into(), candidate);
                            AttemptOutcome::Admitted { binding: None }
                        }
                        Err(reason) => AttemptOutcome::Exhausted {
                            reason: format!("review_admission_rejected:{reason}"),
                        },
                    }
                }
                None => AttemptOutcome::Exhausted {
                    reason: "focused_named_parameter_not_supported".into(),
                },
            };
            self.finish_refinement(&attempt, fingerprint, calls, issues, outcome);
            // Give remaining messages a chance before another local inference turn.
            return self.persist();
        }
        Ok(())
    }

    fn refinement_finished(&self, target: &str, fingerprint: &str) -> bool {
        let attempt = self.checkpoint.message_completion_attempts.get(target);
        refinement_finished(
            attempt,
            self.checkpoint.message_formalization_reviews.get(target),
            fingerprint,
            &self.inference_profile,
        )
    }

    fn finish_refinement(
        &mut self,
        target: &str,
        fingerprint: String,
        calls: usize,
        issues: Vec<String>,
        outcome: AttemptOutcome,
    ) {
        if let AttemptOutcome::Exhausted { reason } = &outcome {
            self.blocked.insert(target.into(), reason.clone());
        } else {
            self.blocked.remove(target);
        }
        self.record_attempt(target, fingerprint, calls, issues, outcome);
    }

    fn exhausted_reason(&self, target: &str, fingerprint: &str) -> Option<String> {
        self.checkpoint
            .message_completion_attempts
            .get(target)
            .and_then(|attempt| attempt.exhausted_reason(fingerprint, &self.inference_profile))
            .map(str::to_owned)
    }

    fn recover_receive_rules(&mut self) -> Result<(), super::super::WorkflowResult> {
        use super::super::WorkflowResult;
        use message_wire::{Offer, ReceiveRule, SYNTAX_RECORD, SYNTAX_TARGET};

        for rule in ReceiveRule::ALL {
            let target = rule.target();
            if !self
                .checkpoint
                .message_completion_attempts
                .get(SYNTAX_TARGET)
                .is_some_and(|attempt| {
                    attempt
                        .issues
                        .iter()
                        .any(|issue| issue == rule.rejected_audit())
                })
            {
                continue;
            }
            let Some(current) = self.ir.message_semantics.get(SYNTAX_RECORD) else {
                return Ok(());
            };
            let Some(offer) = Offer::new(self.ir, self.source, SYNTAX_TARGET) else {
                return Ok(());
            };
            let Some((context, fingerprint)) = offer.receive_rule_context(rule, current) else {
                continue;
            };
            if let Some(reason) = self.exhausted_reason(target, &fingerprint) {
                self.blocked.insert(target.into(), reason);
                continue;
            }
            let before = self.calls();
            let llm = self.llm.scoped_text_cache(&fingerprint);
            let result = offer.review_receive_rule(rule, current, &context, &llm);
            let calls = self.calls() - before;
            *self.stage_calls.entry(target.into()).or_default() += calls;
            let outcome = match result {
                Ok(Ok(candidate)) => {
                    // This adds one formerly absent policy. The existing
                    // syntax, authority and dependents remain applicable.
                    let old = self.ir.message_semantics.remove(SYNTAX_RECORD).unwrap();
                    match self.admit(SYNTAX_TARGET, &candidate) {
                        Ok(()) => {
                            let reviews = &mut self.checkpoint.message_formalization_reviews;
                            if let Some(prior) = reviews.insert(SYNTAX_TARGET.into(), candidate) {
                                let digest =
                                    extraction_fingerprint(&json!(prior.records).to_string(), &[]);
                                reviews.insert(
                                    format!("superseded_automatic_review:{SYNTAX_TARGET}:{digest}"),
                                    prior,
                                );
                            }
                            AttemptOutcome::Admitted { binding: None }
                        }
                        Err(reason) => {
                            self.ir.message_semantics.insert(SYNTAX_RECORD.into(), old);
                            self.ir.schema_version = self.ir.expected_schema();
                            AttemptOutcome::Exhausted {
                                reason: format!("review_admission_rejected:{reason}"),
                            }
                        }
                    }
                }
                Ok(Err(reason)) => AttemptOutcome::Exhausted {
                    reason: reason.into(),
                },
                Err(error) => {
                    self.interrupt_attempt(target, fingerprint, calls, Vec::new(), &error, None)?;
                    return Err(WorkflowResult::LlmCallResult(error));
                }
            };
            self.finish_refinement(target, fingerprint, calls, Vec::new(), outcome);
            self.persist()?;
        }
        Ok(())
    }

    fn stage(&mut self, target: &str) -> Result<(), super::super::WorkflowResult> {
        use super::super::WorkflowResult;
        use message_wire::WireOffer;
        let before = self.calls();
        let mut issues = Vec::new();
        let mut pending_framing = None;
        let mut prior_outbound = None;
        let (fingerprint, binding, result) = if target == message_framing::TARGET {
            if matches!(
                message_wire_rust::fact(self.ir, message_framing::RECORD),
                Some(Fact::Framing { .. })
            ) {
                self.blocked.remove(target);
                return Ok(());
            }
            let Some(offer) = message_framing::Offer::new(self.ir, self.source) else {
                self.blocked
                    .insert(target.into(), "missing_framing_source_evidence".into());
                return Ok(());
            };
            let fingerprint = offer.attempt_fingerprint();
            let pending = self
                .checkpoint
                .message_completion_attempts
                .get(target)
                .filter(|attempt| {
                    attempt.fingerprint == fingerprint
                        && attempt.matches_inference_profile(&self.inference_profile)
                })
                .and_then(|attempt| attempt.pending_framing.as_ref());
            let resume_atom = pending.is_some_and(|progress| offer.pending_atom_review(progress));
            if matches!(
                message_wire_rust::fact(self.ir, message_framing::RECORD),
                Some(Fact::EmptyTextOutboundFraming { .. })
            ) || self
                .ir
                .message_semantics
                .keys()
                .any(|id| message_framing::is_property(id))
            {
                if !resume_atom
                    && self
                        .checkpoint
                        .message_completion_attempts
                        .get(target)
                        .is_some_and(|attempt| {
                            attempt.fingerprint == fingerprint
                                && attempt.matches_inference_profile(&self.inference_profile)
                                && attempt.admitted()
                        })
                {
                    self.blocked.remove(target);
                    return Ok(());
                }
                prior_outbound = self
                    .checkpoint
                    .message_formalization_reviews
                    .get(target)
                    .cloned();
            }
            if !resume_atom && let Some(reason) = self.exhausted_reason(target, &fingerprint) {
                self.blocked.insert(target.into(), reason);
                return Ok(());
            }
            println!("## [CHUNKED] DOCUMENT MESSAGE STAGE: {target}");
            let mut progress = pending.cloned().unwrap_or_default();
            let review = offer.interpret_resumable(self.llm, &mut progress, &mut issues);
            pending_framing = Some(progress);
            (fingerprint, None, review)
        } else if target.starts_with("wire:") {
            if self.current_wire_result(target)? {
                self.blocked.remove(target);
                if target == message_wire::SYNTAX_TARGET {
                    return self.recover_receive_rules();
                }
                return Ok(());
            }
            let shared_dependency = match target {
                message_wire::SYNTAX_TARGET => Some(message_framing::RECORD),
                message_packet_header::TARGET => Some(message_packet_payload::RECORD),
                message_packet_roles::TARGET
                | message_packet_rules::SHARED
                | message_packet_rules::STREAM_TARGET
                | message_packet_rules::TRANSACTION_TARGET => Some(message_packet_header::RECORD),
                _ => None,
            };
            if let Some(dependency) = shared_dependency
                && message_wire_rust::fact(self.ir, dependency).is_none()
            {
                let name = dependency
                    .strip_prefix("message_semantic:")
                    .unwrap_or(dependency);
                self.blocked
                    .insert(target.into(), format!("prerequisite_missing:{name}"));
                return Ok(());
            }
            let Some(offer) = WireOffer::new(self.ir, self.source, target) else {
                let reason =
                    if shared_dependency.is_some() || target == message_packet_payload::TARGET {
                        "missing_source_evidence"
                    } else {
                        "no_source_context_or_prerequisite"
                    };
                self.blocked.insert(target.into(), reason.into());
                return Ok(());
            };
            if !offer.has_dependencies() {
                self.blocked
                    .insert(target.into(), "prerequisite_missing".into());
                return Ok(());
            }
            let previous = offer.attempt_fingerprint(self.ir);
            let fingerprint = if target == message_wire::SYNTAX_TARGET {
                if let Some(reason) = self.exhausted_reason(target, &previous)
                    && !message_wire::missed_shared_audit_retry(&reason)
                {
                    self.blocked.insert(target.into(), reason);
                    return Ok(());
                }
                extraction_fingerprint(
                    &previous,
                    &["structured verdict after unanswered shared audit"],
                )
            } else {
                previous
            };
            if let Some(reason) = self.exhausted_reason(target, &fingerprint) {
                self.blocked.insert(target.into(), reason);
                return Ok(());
            }
            println!("## [CHUNKED] DOCUMENT MESSAGE STAGE: {target}");
            let binding = offer.admission_fingerprint(self.ir);
            let scoped_llm = (binding != offer.previous_admission_fingerprint())
                .then(|| self.llm.scoped_text_cache(&binding));
            let llm = scoped_llm.as_ref().unwrap_or(self.llm);
            (
                fingerprint,
                Some(binding),
                offer.interpret_with_issues(target, llm, &mut issues),
            )
        } else {
            let offer = FormalizationOffer::new(self.ir, target, self.source);
            if let Some(prior) = self.checkpoint.message_formalization_reviews.get(target)
                && !prior.records.is_empty()
                && prior
                    .records
                    .iter()
                    .all(|(id, record)| self.ir.message_semantics.get(id) == Some(record))
                && offer
                    .as_ref()
                    .is_none_or(|o| o.fingerprint() != prior.fingerprint)
            {
                let affected = stale_automatic_records(&self.ir.message_semantics, prior)
                    .map_err(WorkflowResult::Error)?;
                self.ir
                    .message_semantics
                    .retain(|id, _| !affected.contains(id));
                self.ir.schema_version = self.ir.expected_schema();
                self.invalidate_wire_reviews(&affected);
            }
            let Some(offer) = offer else {
                self.blocked
                    .insert(target.into(), "missing_operative_source_evidence".into());
                return Ok(());
            };
            if self.ir.has_formalized_subject(&offer.subject()) {
                self.blocked.remove(target);
                return Ok(());
            }
            let fingerprint = offer.document_attempt_fingerprint();
            if let Some(reason) = self.exhausted_reason(target, &fingerprint) {
                self.blocked.insert(target.into(), reason);
                return Ok(());
            }
            println!("## [CHUNKED] DOCUMENT MESSAGE STAGE: {target}");
            (
                fingerprint,
                None,
                offer.interpret_document(self.llm, &mut issues),
            )
        };
        let calls = self.calls() - before;
        *self.stage_calls.entry(target.into()).or_default() += calls;
        let mut review = match result {
            Ok(review) => review,
            Err(error) => {
                self.interrupt_attempt(
                    target,
                    fingerprint,
                    calls,
                    issues,
                    &error,
                    pending_framing,
                )?;
                return Err(WorkflowResult::LlmCallResult(error));
            }
        };
        let admission = if review.records.is_empty() {
            Ok(())
        } else if let Some(prior) = &prior_outbound
            && matches!(
                review
                    .records
                    .get(message_framing::RECORD)
                    .and_then(|record| record.finding.supported_fact()),
                Some(Fact::Framing { .. })
            )
        {
            self.admit_refinement(target, prior, &mut review)
        } else {
            self.admit(target, &review)
        };
        let outcome = if review.records.is_empty() {
            let reason = if issues.is_empty() {
                "no_admissible_result".into()
            } else {
                issues.join(",")
            };
            self.blocked.insert(target.into(), reason.clone());
            AttemptOutcome::Exhausted { reason }
        } else if let Err(reason) = admission {
            let reason = format!("review_admission_rejected:{reason}");
            self.blocked.insert(target.into(), reason.clone());
            review.records.clear();
            AttemptOutcome::Exhausted { reason }
        } else {
            self.blocked.remove(target);
            AttemptOutcome::Admitted { binding }
        };
        self.record_attempt(target, fingerprint, calls, issues, outcome);
        if !matches!(
            review
                .records
                .get(message_framing::RECORD)
                .and_then(|record| record.finding.supported_fact()),
            Some(Fact::Framing { .. })
        ) && let Some(progress) = pending_framing
        {
            self.checkpoint
                .message_completion_attempts
                .get_mut(target)
                .expect("recorded framing attempt")
                .pending_framing = Some(progress);
        }
        if !review.records.is_empty() {
            if let Some(prior) = self
                .checkpoint
                .message_formalization_reviews
                .get(target)
                .filter(|prior| !prior.records.is_empty() && prior.records != review.records)
            {
                let digest =
                    extraction_fingerprint(&serde_json::json!(prior.records).to_string(), &[]);
                self.checkpoint.message_formalization_reviews.insert(
                    format!("superseded_automatic_review:{target}:{digest}"),
                    prior.clone(),
                );
            }
            self.checkpoint
                .message_formalization_reviews
                .insert(target.into(), review);
        }
        self.persist()?;
        if target == message_wire::SYNTAX_TARGET {
            self.recover_receive_rules()?;
        }
        Ok(())
    }

    fn record_attempt(
        &mut self,
        target: &str,
        fingerprint: String,
        calls: usize,
        new_issues: Vec<String>,
        outcome: AttemptOutcome,
    ) {
        let current = self.checkpoint.message_completion_attempts.get(target);
        if current.is_none_or(|a| {
            a.fingerprint != fingerprint
                || a.outcome != outcome
                || !a.matches_inference_profile(&self.inference_profile)
        }) {
            self.decision_revision = self.decision_revision.saturating_add(1);
        }
        self.updated_decisions.insert(target.to_owned());
        let prior = self
            .checkpoint
            .message_completion_attempts
            .get(target)
            .filter(|attempt| {
                attempt.fingerprint == fingerprint
                    && attempt.matches_inference_profile(&self.inference_profile)
            });
        let invocations = prior.map_or(1, |attempt| attempt.invocations.saturating_add(1));
        let provider_calls = prior.map_or(calls, |attempt| {
            attempt.provider_calls.saturating_add(calls)
        });
        let mut issues = prior.map_or_else(Vec::new, |attempt| attempt.issues.clone());
        for issue in new_issues {
            if !issues.contains(&issue) {
                issues.push(issue);
            }
        }
        let mut previous_decisions = BTreeMap::new();
        if let Some(old) = self.checkpoint.message_completion_attempts.get_mut(target) {
            previous_decisions = std::mem::take(&mut old.previous_decisions);
            if matches!(old.outcome, AttemptOutcome::Exhausted { .. })
                && (old.fingerprint != fingerprint
                    || old.outcome != outcome
                    || !old.matches_inference_profile(&self.inference_profile))
            {
                let key = extraction_fingerprint(
                    &old.fingerprint,
                    &[
                        old.inference_profile.as_deref().unwrap_or_default(),
                        &json!(old.outcome).to_string(),
                    ],
                );
                previous_decisions.insert(
                    key,
                    PriorDecision {
                        fingerprint: old.fingerprint.clone(),
                        inference_profile: old.inference_profile.clone(),
                        outcome: old.outcome.clone(),
                        issues: old.issues.clone(),
                        provider_calls: old.provider_calls,
                    },
                );
            }
        }
        self.checkpoint.message_completion_attempts.insert(
            target.into(),
            CompletionAttempt {
                fingerprint,
                inference_profile: Some(self.inference_profile.clone()),
                invocations,
                provider_calls,
                issues,
                pending_framing: None,
                previous_decisions,
                outcome,
            },
        );
    }

    fn interrupt_attempt(
        &mut self,
        target: &str,
        fingerprint: String,
        calls: usize,
        issues: Vec<String>,
        error: &LlmCallResult,
        pending_framing: Option<message_framing::FramingProgress>,
    ) -> Result<(), super::super::WorkflowResult> {
        let reason = match error {
            LlmCallResult::TextBudgetExhausted(limit) => {
                format!("inference_budget_exhausted:{limit}")
            }
            _ => "inference_infrastructure_failure".into(),
        };
        self.blocked.insert(target.into(), reason.clone());
        self.record_attempt(
            target,
            fingerprint,
            calls,
            issues,
            AttemptOutcome::Interrupted { reason },
        );
        self.checkpoint
            .message_completion_attempts
            .get_mut(target)
            .expect("recorded interrupted attempt")
            .pending_framing = pending_framing;
        self.persist()
    }

    fn persist(&self) -> Result<(), super::super::WorkflowResult> {
        super::super::save_checkpoint(self.checkpoint_path, self.checkpoint)
            .map_err(super::super::WorkflowResult::Error)
    }

    fn current_wire_result(&mut self, target: &str) -> Result<bool, super::super::WorkflowResult> {
        let id = message_wire::record_id(target);
        let Some(record) = self.ir.message_semantics.get(&id) else {
            return Ok(false);
        };
        if record.finding.supported_fact().is_none() {
            return Ok(false);
        }
        let Some(attempt) = self.checkpoint.message_completion_attempts.get(target) else {
            return Ok(true);
        };
        if record.finding.is_reviewed()
            || message_wire::WireOffer::new(self.ir, self.source, target)
                .is_some_and(|offer| attempt.admits(&offer, self.ir, Some(record)))
        {
            return Ok(true);
        }
        let affected = dependent_records(&self.ir.message_semantics, [id.as_str()].into_iter());
        self.ir
            .message_semantics
            .retain(|record, _| !affected.contains(record));
        self.ir.schema_version = self.ir.expected_schema();
        self.invalidate_wire_reviews(&affected);
        self.persist()?;
        Ok(false)
    }

    fn invalidate_wire_reviews(&mut self, affected: &BTreeSet<String>) {
        for (target, review) in &self.checkpoint.message_formalization_reviews {
            if !target.starts_with("wire:")
                || !review.records.keys().any(|id| affected.contains(id))
            {
                continue;
            }
            let attempt = self
                .checkpoint
                .message_completion_attempts
                .entry(target.clone())
                .or_insert_with(|| CompletionAttempt {
                    fingerprint: review.fingerprint.clone(),
                    inference_profile: None,
                    invocations: 0,
                    provider_calls: 0,
                    issues: Vec::new(),
                    pending_framing: None,
                    previous_decisions: BTreeMap::new(),
                    outcome: AttemptOutcome::Admitted { binding: None },
                });
            attempt.outcome = AttemptOutcome::Invalidated {
                reason: "changed_prerequisite".into(),
            };
            self.blocked
                .insert(target.clone(), "changed_prerequisite".into());
        }
    }

    fn admit_refinement(
        &mut self,
        target: &str,
        prior: &FormalizationReview,
        candidate: &mut FormalizationReview,
    ) -> Result<(), String> {
        if let Some((dependent, member)) = message_formalization::indexed::external_member_reference(
            &self.ir.message_semantics,
            prior,
            candidate,
        ) {
            return Err(format!(
                "indexed_member_has_external_dependents:{member}:{dependent}"
            ));
        }
        let changed = prior.records.iter().filter_map(|(id, record)| {
            (candidate.records.get(id) != Some(record)).then_some(id.as_str())
        });
        let mut affected = dependent_records(&self.ir.message_semantics, changed);
        affected.extend(prior.records.keys().cloned());
        let mut removed = BTreeMap::new();
        for id in affected {
            if let Some(record) = self.ir.message_semantics.remove(&id) {
                removed.insert(id, record);
            }
        }
        let result = self.admit(target, candidate);
        if result.is_err() {
            self.ir.message_semantics.extend(removed);
            self.ir.schema_version = self.ir.expected_schema();
        } else {
            candidate.retain_position_reviews(prior);
            self.invalidate_wire_reviews(&removed.into_keys().collect());
        }
        result
    }

    fn admit(&mut self, target: &str, review: &FormalizationReview) -> Result<(), String> {
        for (id, proposal) in &review.records {
            if let Some(current) = self.ir.message_semantics.get(id)
                && current != proposal
            {
                return Err(format!(
                    "contradictory_interpretation:{id}:current={:?}:proposed={:?}",
                    current.evidence, proposal.evidence
                ));
            }
        }
        // Keep the last valid graph and checkpoint if a proposed stage is rejected.
        let prior_records: BTreeSet<_> = self.ir.message_semantics.keys().cloned().collect();
        let prior_nodes: BTreeSet<_> = self
            .ir
            .graph
            .nodes
            .iter()
            .map(|node| node.id.clone())
            .collect();
        let prior_schema = self.ir.schema_version;
        let result = self
            .ir
            .apply_formalization(
                &BTreeMap::from([(target.into(), review.clone())]),
                self.source,
            )
            .and_then(|()| {
                if review
                    .records
                    .iter()
                    .any(|(id, proposed)| self.ir.message_semantics.get(id) != Some(proposed))
                {
                    return Err("formalization_review_did_not_bind".into());
                }
                self.ir.validate_graph(self.source, None)
            });
        if result.is_err() {
            self.ir
                .message_semantics
                .retain(|id, _| prior_records.contains(id));
            self.ir
                .graph
                .nodes
                .retain(|node| prior_nodes.contains(&node.id));
            self.ir.schema_version = prior_schema;
        }
        if result.is_ok() {
            self.source_relationships = message_wire::source_relationships(self.ir);
        }
        result
    }
}

fn descriptive_allocation_labels(
    actual: &BTreeMap<usize, String>,
    expected: &BTreeMap<usize, String>,
) -> bool {
    let mut descriptive = false;
    for (row, label) in actual {
        let Some(name) = expected.get(row) else {
            return false;
        };
        if name != label {
            if !label
                .strip_prefix(name)
                .is_some_and(|rest| rest.starts_with(char::is_whitespace))
            {
                return false;
            }
            descriptive = true;
        }
    }
    descriptive
}

/// Remove only records that still originate from the stale automatic receipt and
/// their dependents. Never withdraw independent evidence to make a review fit.
fn stale_automatic_records(
    records: &BTreeMap<String, Record>,
    prior: &FormalizationReview,
) -> Result<BTreeSet<String>, String> {
    let owned = prior
        .records
        .iter()
        .filter(|(id, record)| records.get(*id) == Some(*record) && !record.finding.is_reviewed())
        .map(|(id, _)| id.as_str());
    let affected = dependent_records(records, owned);
    if let Some(id) = affected
        .iter()
        .find(|id| records[*id].finding.is_reviewed())
    {
        return Err(format!(
            "Independent review {id} requires a superseded automatic interpretation"
        ));
    }
    Ok(affected)
}

fn dependent_records<'a>(
    records: &'a BTreeMap<String, Record>,
    changed: impl Iterator<Item = &'a str>,
) -> BTreeSet<String> {
    let mut consumers = BTreeMap::<_, Vec<_>>::new();
    for (id, record) in records {
        for required in &record.requires {
            consumers
                .entry(required.as_str())
                .or_default()
                .push(id.as_str());
        }
    }
    let mut pending = changed.collect::<Vec<_>>();
    let mut affected = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if affected.insert(id.to_owned()) {
            pending.extend(consumers.get(id).into_iter().flatten().copied());
        }
    }
    affected
}

/// Accept independently reviewed field repairs backed by the particular
/// source obligation. Preserve unrelated semantics and qualifications.
fn repair_payload_fields(
    prior: &FormalizationReview,
    candidate: &mut FormalizationReview,
    missing: &BTreeSet<&str>,
    offer: &FormalizationOffer<'_>,
    optional_position: impl Fn(usize) -> bool,
    numeric_position: impl Fn(usize) -> bool,
) -> bool {
    use crate::workflows::message_semantics::{Binding, Presence};
    let Some(Fact::PayloadContract { parameters, .. }) = candidate
        .records
        .get(&format!("{}:payload_contract", offer.subject()))
        .and_then(|record| record.finding.supported_fact())
    else {
        return false;
    };
    if missing.iter().any(|name| {
        !parameters
            .iter()
            .filter_map(|id| candidate.records.get(id))
            .filter_map(|record| record.finding.supported_fact())
            .any(|fact| offer.covers_key_obligations(name, fact))
    }) {
        return false;
    }
    for (id, current) in &prior.records {
        if matches!(current.finding, Finding::Unknown { .. }) {
            continue;
        }
        let Some(proposed) = candidate.records.get_mut(id) else {
            return false;
        };
        if proposed.finding == current.finding && proposed.requires == current.requires {
            *proposed = current.clone();
            continue;
        }
        match (
            current.finding.supported_fact(),
            proposed.finding.supported_fact(),
        ) {
            (Some(Fact::PayloadContract { .. }), Some(Fact::PayloadContract { .. }))
            | (Some(Fact::Cardinality { .. }), Some(Fact::Cardinality { .. }))
                if !current.finding.is_reviewed() => {}
            (
                Some(previous),
                Some(
                    next @ Fact::Parameter {
                        binding: Binding::Key { name, .. },
                        ..
                    },
                ),
            ) if missing.contains(name.as_str())
                && current.requires == proposed.requires
                && !current.finding.is_reviewed()
                && offer.preserves_other_named_qualifications(name, previous, next) =>
            {
                proposed.evidence.extend(current.evidence.iter().cloned());
            }
            (
                Some(
                    previous @ Fact::Parameter {
                        binding: Binding::Position { index },
                        presence: Presence::Required {},
                        ..
                    },
                ),
                Some(
                    next @ Fact::Parameter {
                        presence: Presence::Optional {},
                        ..
                    },
                ),
            ) if optional_position(*index)
                && current.requires == proposed.requires
                && !current.finding.is_reviewed() =>
            {
                let mut expected = previous.clone();
                let Fact::Parameter { presence, .. } = &mut expected else {
                    unreachable!()
                };
                *presence = Presence::Optional {};
                if &expected != next {
                    return false;
                }
                proposed.evidence.extend(current.evidence.iter().cloned());
            }
            (
                Some(
                    previous @ Fact::Parameter {
                        binding: Binding::Position { index },
                        ..
                    },
                ),
                Some(next @ Fact::Parameter { value: revised, .. }),
            ) if numeric_position(*index)
                && current.requires == proposed.requires
                && !current.finding.is_reviewed() =>
            {
                let mut expected = previous.clone();
                let Fact::Parameter { value, .. } = &mut expected else {
                    unreachable!()
                };
                *value = revised.clone();
                if &expected != next {
                    return false;
                }
                proposed.evidence.extend(current.evidence.iter().cloned());
            }
            _ => return false,
        }
    }
    refresh_contract_evidence(candidate, &offer.subject())
}

/// The contract's evidence is the union of the retained field and count
/// witnesses. Recompute that derived set after merging independently reviewed
/// fields, checking that the proposal still describes precisely those fields.
fn refresh_contract_evidence(candidate: &mut FormalizationReview, subject: &str) -> bool {
    let Some((count, fields, proof)) = message_formalization::payload_parts(&candidate.records)
    else {
        return false;
    };
    let Some(contract) = candidate
        .records
        .get_mut(&format!("{subject}:payload_contract"))
    else {
        return false;
    };
    if !matches!(contract.finding.supported_fact(), Some(Fact::PayloadContract {
        cardinality, parameters, ..
    }) if cardinality == &count && parameters == &fields)
    {
        return false;
    }
    if contract.finding.is_reviewed() && proof != contract.evidence {
        return false;
    }
    contract.evidence = proof;
    true
}

/// Keep the same typed positions and independent semantic records during a
/// qualification repair. The new review must cover the exact observed default.
fn repair_positional_qualifications(
    prior: &FormalizationReview,
    candidate: &FormalizationReview,
    subject: &str,
    required: &BTreeMap<usize, Vec<Literal>>,
) -> Option<FormalizationReview> {
    use crate::workflows::message_semantics::{Binding, Presence};
    let read = |review: &FormalizationReview, id: &str| {
        review
            .records
            .get(id)
            .and_then(|record| record.finding.supported_fact())
            .cloned()
    };
    let id = format!("{subject}:payload_contract");
    let contract = read(prior, &id)?;
    let Fact::PayloadContract {
        parameters,
        cardinality,
        ..
    } = &contract
    else {
        return None;
    };
    if read(candidate, &id).as_ref() != Some(&contract) {
        return None;
    }
    let mut repaired = prior.clone();
    let mut covered = BTreeSet::new();
    for parameter in parameters {
        let previous = read(prior, parameter)?;
        let next = read(candidate, parameter)?;
        let Fact::Parameter {
            binding: Binding::Position { index },
            presence: prior_presence,
            default: prior_default,
            ..
        } = &previous
        else {
            return None;
        };
        let Fact::Parameter {
            presence,
            default,
            unit,
            ..
        } = &next
        else {
            return None;
        };
        if let Some(values) = required.get(index) {
            if !matches!(presence, Presence::Optional {})
                || !values.iter().all(|value| default.as_ref() == Some(value))
            {
                return None;
            }
            covered.insert(*index);
        } else if (presence, default) != (prior_presence, prior_default) {
            return None;
        }
        let mut expected = previous.clone();
        let Fact::Parameter {
            unit: expected_unit,
            presence: expected_presence,
            default: expected_default,
            ..
        } = &mut expected
        else {
            unreachable!()
        };
        *expected_unit = unit.clone();
        *expected_presence = presence.clone();
        *expected_default = default.clone();
        if expected != next || (previous != next && prior.records[parameter].finding.is_reviewed())
        {
            return None;
        }
        if previous != next {
            let mut record = candidate.records.get(parameter)?.clone();
            record
                .evidence
                .extend(prior.records[parameter].evidence.iter().cloned());
            repaired.records.insert(parameter.clone(), record);
        }
    }
    if covered.len() != required.len() || repaired.records == prior.records {
        return None;
    }
    if prior.records[cardinality].finding.is_reviewed()
        && read(prior, cardinality) != read(candidate, cardinality)
    {
        return None;
    }
    repaired.records.insert(
        cardinality.clone(),
        candidate.records.get(cardinality)?.clone(),
    );
    repaired
        .records
        .insert(id.clone(), candidate.records[&id].clone());
    Some(repaired)
}

/// Admit independently affirmed fields even when the evidence does not yet
/// establish the whole payload. Leave the unresolved contract in place.
/// A presence audit approves field changes only. Whole-layout coverage must
/// still be reviewed if the original receipt contained only partial fields.
fn keep_unreviewed_envelope(
    prior: &FormalizationReview,
    candidate: &mut FormalizationReview,
    subject: &str,
) {
    let contract = format!("{subject}:payload_contract");
    if prior.records.contains_key(&contract) {
        return;
    }
    candidate.records.remove(&contract);
    for id in [
        format!("{subject}:cardinality"),
        format!("{subject}:payload_issue"),
    ] {
        candidate.records.remove(&id);
        if let Some(record) = prior.records.get(&id) {
            candidate.records.insert(id, record.clone());
        }
    }
}

fn partial_parameter_refinement(
    prior: &FormalizationReview,
    candidate: FormalizationReview,
) -> Option<FormalizationReview> {
    let mut merged = prior.clone();
    if prior.fingerprint != candidate.fingerprint {
        return None;
    }
    let mut owner = None;
    for (id, proposed) in candidate.records {
        let Some(Fact::Parameter {
            message, binding, ..
        }) = proposed.finding.supported_fact()
        else {
            continue;
        };
        // One disputed field does not invalidate distinct, independently accepted bindings.
        if merged.records.contains_key(&id)
            || merged.records.values().any(|record| {
                matches!(
                    record.finding.supported_fact(),
                    Some(Fact::Parameter { message: owner, binding: existing, .. })
                        if owner == message && existing == binding
                )
            })
        {
            continue;
        }
        if owner.as_ref().is_some_and(|owner| owner != message) {
            return None;
        }
        owner = Some(message.clone());
        merged.records.insert(id, proposed);
    }
    let owner = owner?;
    let contract = format!("{owner}:payload_contract");
    if let Some(record) = prior.records.get(&contract) {
        let Fact::PayloadContract { cardinality, .. } = record.finding.supported_fact()? else {
            return None;
        };
        let affected = dependent_records(
            &prior.records,
            [contract.as_str(), cardinality.as_str()].into_iter(),
        );
        if affected
            .iter()
            .any(|id| prior.records[id].finding.is_reviewed())
        {
            return None;
        }
        merged.records.retain(|id, _| !affected.contains(id));
        let operative = format!("{owner}:operative");
        merged.records.insert(format!("{owner}:payload_issue"), Record {
            evidence: merged.records.get(&operative)?.evidence.clone(),
            requires: BTreeSet::from([owner]),
            finding: Finding::Unknown {
                issue: "Previously accepted payload reopened after discovery of an additional independently supported field".into(),
            },
        });
    }
    Some(merged)
}

fn preserve_prior_facts(prior: &FormalizationReview, candidate: &mut FormalizationReview) -> bool {
    for (id, current) in &prior.records {
        if matches!(current.finding, Finding::Unknown { .. }) {
            continue;
        }
        let Some(proposal) = candidate.records.get_mut(id) else {
            return false;
        };
        if proposal.finding != current.finding || proposal.requires != current.requires {
            return false;
        }
        *proposal = current.clone();
    }
    true
}

#[cfg(test)]
#[path = "../../../../tests/workflows/message_completion_test.rs"]
mod tests;
