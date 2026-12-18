// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Schedule source-bound formalization from the document's projected identities.

use super::*;
use crate::runtimetools::llmcall::TextBudgetStatus;
use crate::workflows::message_semantics::Fact;
use serde_json::{Value, json};
use simplelexer::tablelexer::DocumentAnalysis;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug)]
pub(in super::super) struct DocumentMessageOptions {
    pub destination: PathBuf,
    pub allow_model_supported: bool,
    pub generate: bool,
    pub request_status: Option<RequestStatusPolicy>,
    pub max_calls: usize,
    pub max_passes: usize,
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
                "--message-passes" => result.max_passes = number()?,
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

struct Completion<'a, 'llm> {
    ir: &'a mut SemanticIr,
    checkpoint: &'a mut ExtractionCheckpoint,
    checkpoint_path: &'a Path,
    llm: &'a LlmCall<'llm>,
    source: &'a str,
    source_analysis: DocumentAnalysis<'a>,
    source_layout: Vec<super::super::logical_rows::LogicalTable<'a>>,
    inference_profile: String,
    stage_calls: BTreeMap<String, usize>,
    blocked: BTreeMap<String, String>,
}

#[derive(PartialEq, Eq)]
struct CompletionProgress {
    records: BTreeMap<String, Record>,
    discriminators: BTreeMap<String, message_identifier::IdentifierAssessment>,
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
    outcome: AttemptOutcome,
}

#[derive(Debug, Deserialize, Serialize)]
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

impl CompletionAttempt {
    fn matches_inference_profile(&self, profile: &str) -> bool {
        self.inference_profile
            .as_deref()
            .is_none_or(|saved| saved == profile)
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

impl SemanticIr {
    pub(in super::super) fn complete_document_messages(
        &mut self,
        checkpoint: &mut ExtractionCheckpoint,
        checkpoint_path: &Path,
        source: &str,
        llm: &LlmCall<'_>,
        settings: &DocumentMessageOptions,
        catalogue: Option<TextBudgetStatus>,
    ) -> Result<Value, super::super::WorkflowResult> {
        use super::super::WorkflowResult;
        let catalogue_time = catalogue
            .map(|status| {
                Duration::from_millis(u64::try_from(status.elapsed_ms).unwrap_or(u64::MAX))
            })
            .unwrap_or_default();
        let duration = settings.inference_duration().saturating_sub(catalogue_time);
        let llm = llm.bounded_text(settings.max_calls, duration);
        let inference_profile =
            extraction_fingerprint(llm.text_model(), &[&llm.max_tokens().to_string()]);
        let source_analysis = DocumentAnalysis::parse(source);
        let source_layout = super::super::logical_rows::reconstruct(&source_analysis);
        let mut completion = Completion {
            ir: self,
            checkpoint,
            checkpoint_path,
            llm: &llm,
            source,
            source_analysis,
            source_layout,
            inference_profile,
            stage_calls: BTreeMap::new(),
            blocked: BTreeMap::new(),
        };
        let before = completion.ir.message_semantics.len();
        let cached = completion.checkpoint.message_formalization_reviews.len()
            + completion.checkpoint.message_identifier_reviews.len();
        let mut passes = 0;
        let mut stop = "pass_limit";
        while passes < settings.max_passes {
            let before_pass = completion.progress();
            passes += 1;
            match completion.pass() {
                Ok(()) => {}
                Err(WorkflowResult::LlmCallResult(LlmCallResult::TextBudgetExhausted(reason))) => {
                    stop = reason;
                    break;
                }
                Err(error) => return Err(error),
            }
            if completion.progress() == before_pass {
                stop = "no_progress";
                break;
            }
        }
        completion
            .ir
            .validate_graph(source, None)
            .map_err(WorkflowResult::Error)?;
        Ok(json!({
            "stop": stop,
            "passes": passes,
            "typed_records_before": before,
            "typed_records_after": completion.ir.message_semantics.len(),
            "checkpointed_review_attempts_at_start": cached,
            "catalogue_admission": catalogue,
            "model": completion.llm.text_model(),
            "formalization": completion.llm.text_budget_status(),
            "calls_by_stage": completion.stage_calls,
            "attempts": completion.checkpoint.message_completion_attempts,
            "unavailable_stages": completion.blocked,
        }))
    }
}

impl Completion<'_, '_> {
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
        }
    }

    fn pass(&mut self) -> Result<(), super::super::WorkflowResult> {
        use super::super::WorkflowResult;
        let catalogue = message_catalogue::Catalogue::from_graph(&self.ir.graph);
        let mut entities = Vec::new();
        for (id, projection) in self.ir.message_index.iter().flatten() {
            if projection.resolved_declarations().is_none() {
                self.blocked
                    .insert(id.clone(), "unresolved_local_identity".into());
            } else if let Some(role) = catalogue.authority_gap(projection) {
                self.blocked.insert(id.clone(), format!("{role:?}"));
            } else {
                self.blocked.remove(id);
                entities.push(id.clone());
            }
        }
        entities.sort_by_key(|id| {
            id.split(':')
                .nth(1)
                .and_then(|offset| offset.parse::<usize>().ok())
        });

        // Shared contracts run once and become prerequisites of local stages.
        for stage in [
            message_framing::TARGET,
            message_wire::SYNTAX_TARGET,
            message_packet_payload::TARGET,
            message_packet_header::TARGET,
            message_packet_roles::TARGET,
            message_packet_rules::SHARED,
            message_packet_rules::STREAM_TARGET,
            message_packet_rules::TRANSACTION_TARGET,
        ] {
            self.stage(stage)?;
        }
        let binary = matches!(
            message_wire_rust::fact(self.ir, message_packet_payload::RECORD),
            Some(Fact::LengthDelimitedPayload { .. })
        );
        let text = matches!(
            message_wire_rust::fact(self.ir, message_wire::SYNTAX_RECORD),
            Some(Fact::TextWireSyntax { .. })
        );
        // A reviewed selector column is original local evidence even when
        // neither document-wide format has been established.
        let selected: BTreeSet<_> = entities.iter().map(String::as_str).collect();
        let before = self.calls();
        let prior_count = self.checkpoint.message_identifier_reviews.len();
        let result = self.ir.interpret_identifiers_matching(
            &mut self.checkpoint.message_identifier_reviews,
            self.llm,
            self.source,
            entities.len(),
            !binary && !text,
            |id| selected.contains(id),
        );
        *self.stage_calls.entry("discriminators".into()).or_default() += self.calls() - before;
        if self.calls() != before || self.checkpoint.message_identifier_reviews.len() != prior_count
        {
            self.persist()?;
        }
        result.map_err(WorkflowResult::LlmCallResult)?;
        // Local source reviews establish payload shape. Wire offers establish
        // format applicability and check their own lowering prerequisites.
        for entity in &entities {
            self.stage(entity)?;
            self.refine_complex(entity)?;
            if text {
                self.text_bindings(entity)?;
            }
            let code = self
                .ir
                .message_index
                .as_ref()
                .and_then(|index| index.get(entity))
                .and_then(|projection| projection.wire_discriminator.as_ref());
            if binary
                && matches!(
                    code,
                    Some(message_identifier::IdentifierAssessment::ModelSupported {
                        value: Literal::Integer(_),
                        ..
                    })
                )
            {
                self.stage(&format!("{}{entity}", message_packet_payload::PREFIX))?;
                self.stage(&format!("{}{entity}", message_packet_rules::REQUEST_PREFIX))?;
                self.stage(&format!("{entity}@response"))?;
                self.stage(&format!(
                    "{}{entity}",
                    message_packet_payload::RESPONSE_PREFIX
                ))?;
                self.stage(&format!("{}{entity}", message_packet_rules::TARGET_PREFIX))?;
                self.stage(&format!("wire:packet:transaction:{entity}"))?;
            }
        }
        if text {
            let catalogue = message_catalogue::Catalogue::from_graph(&self.ir.graph);
            if let Some(index) = &self.ir.message_index {
                entities.sort_by_cached_key(|id| {
                    std::cmp::Reverse(catalogue.numeric_shape_signal(&index[id]))
                });
            }
        }
        for entity in entities {
            let subject = message_formalization::subject(&entity);
            let authority = self.refine(&entity, &subject, true)?;
            let complex = authority && self.refine_complex(&entity)?;
            let payload = self.ir.payload_alternatives(&subject).is_none()
                && self.refine(&entity, &subject, false)?;
            if text && (authority || complex || payload) {
                self.text_bindings(&entity)?;
            }
        }
        Ok(())
    }

    fn text_bindings(&mut self, entity: &str) -> Result<(), super::super::WorkflowResult> {
        let subject = message_formalization::subject(entity);
        if matches!(
            message_wire_rust::fact(self.ir, message_framing::RECORD),
            Some(Fact::Framing { .. })
        ) && message_wire_rust::positional_integer(self.ir, &subject).is_some()
        {
            self.stage(&format!("wire:{entity}"))?;
        }
        self.stage(&format!("{}{entity}", message_wire::CODEC_PREFIX))?;
        Ok(())
    }

    fn calls(&self) -> usize {
        self.llm
            .text_budget_status()
            .map_or(0, |status| status.calls)
    }

    fn refine_complex(&mut self, entity: &str) -> Result<bool, super::super::WorkflowResult> {
        use super::super::WorkflowResult;
        let Some(prior) = self
            .checkpoint
            .message_formalization_reviews
            .get(entity)
            .cloned()
        else {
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
        let indexed = offer.indexed_offer(&prior);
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
            (Some(offer), _) => offer.interpret(&prior, self.llm),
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
        if let Some(candidate) = candidate {
            match self.admit_refinement(entity, &prior, &candidate) {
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
        if !self
            .ir
            .message_semantics
            .contains_key(&format!("{subject}:{issue}"))
        {
            self.blocked.remove(&attempt);
            return Ok(false);
        }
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
        let authority_rows =
            authority.then(|| offer.authority_rows(&self.source_analysis, &self.source_layout));
        if authority_rows.as_ref().is_some_and(BTreeMap::is_empty) {
            return Ok(false);
        }
        let fingerprint = authority_rows.as_ref().map_or_else(
            || offer.refinement_fingerprint(prior),
            |rows| offer.authority_fingerprint(rows),
        );
        if self.refinement_finished(&attempt, &fingerprint) {
            return Ok(false);
        }
        let before = self.calls();
        println!("## [CHUNKED] DOCUMENT MESSAGE STAGE: {attempt}");
        let result = match &authority_rows {
            Some(rows) => offer.refine_authority(self.llm, rows),
            None => offer.refine(prior, self.llm),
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
        let saved = FormalizationReview {
            records: BTreeMap::new(),
            fingerprint: fingerprint.clone(),
        };
        self.checkpoint
            .message_formalization_reviews
            .insert(attempt.clone(), saved);
        if complete && preserve_prior_facts(&prior, &mut candidate) {
            match self.admit_refinement(entity, &prior, &candidate) {
                Ok(()) => {
                    self.checkpoint
                        .message_formalization_reviews
                        .insert(entity.into(), candidate);
                    self.finish_refinement(
                        &attempt,
                        fingerprint,
                        calls,
                        Vec::new(),
                        AttemptOutcome::Admitted { binding: None },
                    );
                    self.persist()?;
                    return Ok(true);
                }
                Err(issue) => {
                    self.finish_refinement(
                        &attempt,
                        fingerprint,
                        calls,
                        Vec::new(),
                        AttemptOutcome::Exhausted {
                            reason: format!("review_admission_rejected:{issue}"),
                        },
                    );
                    self.persist()?;
                    return Ok(false);
                }
            }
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
            if matches!(
                message_wire_rust::fact(self.ir, message_framing::RECORD),
                Some(Fact::EmptyTextOutboundFraming { .. })
            ) || self
                .ir
                .message_semantics
                .keys()
                .any(|id| message_framing::is_property(id))
            {
                if self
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
            if let Some(reason) = self.exhausted_reason(target, &fingerprint) {
                self.blocked.insert(target.into(), reason);
                return Ok(());
            }
            println!("## [CHUNKED] DOCUMENT MESSAGE STAGE: {target}");
            let mut progress = self
                .checkpoint
                .message_completion_attempts
                .get(target)
                .filter(|attempt| {
                    attempt.fingerprint == fingerprint
                        && attempt.matches_inference_profile(&self.inference_profile)
                })
                .and_then(|attempt| attempt.pending_framing.clone())
                .unwrap_or_default();
            let review = offer.interpret_resumable(self.llm, &mut progress, &mut issues);
            pending_framing = Some(progress);
            (fingerprint, None, review)
        } else if target.starts_with("wire:") {
            if self.current_wire_result(target)? {
                self.blocked.remove(target);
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
            let fingerprint = offer.attempt_fingerprint(self.ir);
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
            let Some(offer) = FormalizationOffer::new(self.ir, target, self.source) else {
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
            self.admit_refinement(target, prior, &review)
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
        self.persist()
    }

    fn record_attempt(
        &mut self,
        target: &str,
        fingerprint: String,
        calls: usize,
        new_issues: Vec<String>,
        outcome: AttemptOutcome,
    ) {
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
        self.checkpoint.message_completion_attempts.insert(
            target.into(),
            CompletionAttempt {
                fingerprint,
                inference_profile: Some(self.inference_profile.clone()),
                invocations,
                provider_calls,
                issues,
                pending_framing: None,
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
        candidate: &FormalizationReview,
    ) -> Result<(), String> {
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
        result
    }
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

fn preserve_prior_facts(prior: &FormalizationReview, candidate: &mut FormalizationReview) -> bool {
    use crate::workflows::message_semantics::Finding;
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
