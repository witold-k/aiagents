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
    pub catalogue_tables: usize,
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
            max_calls: 256,
            max_passes: 3,
            max_seconds: 900,
            catalogue_tables: 8,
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
                    if seen.contains("--allow-model-supported") && seen.contains("--reviewed-only") {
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
                "--catalogue-tables" => result.catalogue_tables = number()?,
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
    stage_calls: BTreeMap<String, usize>,
    blocked: BTreeMap<String, String>,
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
        let mut completion = Completion {
            ir: self,
            checkpoint,
            checkpoint_path,
            llm: &llm,
            source,
            source_analysis: DocumentAnalysis::parse(source),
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
            "unavailable_stages": completion.blocked,
        }))
    }
}

impl Completion<'_, '_> {
    fn progress(&self) -> (usize, usize) {
        let facts = self
            .ir
            .message_semantics
            .values()
            .filter(|record| {
                record.finding.supported_fact().is_some()
                    || matches!(
                        record.finding,
                        crate::workflows::message_semantics::Finding::Structural { .. }
                    )
            })
            .count();
        let selectors = self
            .ir
            .message_index
            .iter()
            .flat_map(|index| index.values())
            .filter(|projection| {
                matches!(
                    projection.wire_discriminator,
                    Some(message_identifier::IdentifierAssessment::ModelSupported { .. })
                )
            })
            .count();
        (facts, selectors)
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
                entities.push(id.clone());
            }
        }
        if entities.is_empty() {
            return Ok(());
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
        if binary {
            let selected: BTreeSet<_> = entities.iter().map(String::as_str).collect();
            let before = self.calls();
            let prior_count = self.checkpoint.message_identifier_reviews.len();
            let result = self.ir.interpret_identifiers_matching(
                &mut self.checkpoint.message_identifier_reviews,
                self.llm,
                self.source,
                entities.len(),
                |id| selected.contains(id),
            );
            *self.stage_calls.entry("discriminators".into()).or_default() += self.calls() - before;
            if self.calls() != before
                || self.checkpoint.message_identifier_reviews.len() != prior_count
            {
                self.persist()?;
            }
            result.map_err(WorkflowResult::LlmCallResult)?;
        }
        for entity in &entities {
            self.stage(entity)?;
            if text {
                self.refine_complex(entity)?;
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
            let complex = text && authority && self.refine_complex(&entity)?;
            let payload = text
                && self.ir.payload_alternatives(&subject).is_none()
                && self.refine(&entity, &subject, false)?;
            if text && (authority || complex || payload) {
                self.text_bindings(&entity)?;
            }
        }
        Ok(())
    }

    fn text_bindings(&mut self, entity: &str) -> Result<(), super::super::WorkflowResult> {
        let subject = message_formalization::subject(entity);
        if message_wire_rust::positional_integer(self.ir, &subject).is_some() {
            self.stage(&format!("wire:{entity}"))?;
        }
        if message_wire_rust::text_payload(self.ir, &subject).is_some() {
            self.stage(&format!("{}{entity}", message_wire::CODEC_PREFIX))?;
        }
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
        if self
            .checkpoint
            .message_formalization_reviews
            .get(&attempt)
            .is_some_and(|review| review.fingerprint == fingerprint)
        {
            return Ok(false);
        }
        let before = self.calls();
        println!("## [CHUNKED] DOCUMENT MESSAGE STAGE: {attempt}");
        let result = match (indexed, variants) {
            (Some(offer), _) => offer.interpret(&prior, self.llm),
            (_, Some(offer)) => offer.interpret(&prior, self.llm),
            _ => unreachable!("checked optional offers above"),
        };
        *self.stage_calls.entry(attempt.clone()).or_default() += self.calls() - before;
        let candidate = result.map_err(WorkflowResult::LlmCallResult)?;
        self.checkpoint.message_formalization_reviews.insert(
            attempt.clone(),
            FormalizationReview {
                fingerprint,
                records: BTreeMap::new(),
            },
        );
        let mut admitted = false;
        if let Some(candidate) = candidate {
            for id in prior.records.keys() {
                self.ir.message_semantics.remove(id);
            }
            match self.admit(entity, &candidate) {
                Ok(()) => {
                    admitted = true;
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
                    self.ir.message_semantics.extend(prior.records);
                    self.ir.schema_version = self.ir.expected_schema();
                    self.blocked.insert(attempt, reason);
                }
            }
        }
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
        if !self
            .ir
            .message_semantics
            .contains_key(&format!("{subject}:{issue}"))
        {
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
        let authority_rows = authority.then(|| offer.authority_rows(&self.source_analysis));
        if authority_rows.as_ref().is_some_and(BTreeMap::is_empty) {
            return Ok(false);
        }
        let attempt = format!("{attempt_kind}:{entity}");
        let fingerprint = authority_rows.as_ref().map_or_else(
            || offer.refinement_fingerprint(prior),
            |rows| offer.authority_fingerprint(rows),
        );
        if self
            .checkpoint
            .message_formalization_reviews
            .get(&attempt)
            .is_some_and(|review| review.fingerprint == fingerprint)
        {
            return Ok(false);
        }
        let before = self.calls();
        println!("## [CHUNKED] DOCUMENT MESSAGE STAGE: {attempt}");
        let result = match &authority_rows {
            Some(rows) => offer.refine_authority(self.llm, rows),
            None => offer.refine(prior, self.llm),
        };
        *self.stage_calls.entry(attempt.clone()).or_default() += self.calls() - before;
        let mut candidate = result.map_err(WorkflowResult::LlmCallResult)?;
        let complete = candidate
            .records
            .get(&format!("{subject}:{objective}"))
            .and_then(|record| record.finding.supported_fact())
            .is_some();
        let prior = prior.clone();
        let saved = FormalizationReview {
            records: BTreeMap::new(),
            fingerprint,
        };
        self.checkpoint
            .message_formalization_reviews
            .insert(attempt.clone(), saved);
        if complete && preserve_prior_facts(&prior, &mut candidate) {
            for id in prior.records.keys() {
                self.ir.message_semantics.remove(id);
            }
            match self.admit(entity, &candidate) {
                Ok(()) => {
                    self.checkpoint
                        .message_formalization_reviews
                        .insert(entity.into(), candidate);
                    self.persist()?;
                    return Ok(true);
                }
                Err(issue) => {
                    self.ir.message_semantics.extend(prior.records);
                    self.ir.schema_version = self.ir.expected_schema();
                    self.blocked.insert(attempt, issue);
                    self.persist()?;
                    return Ok(false);
                }
            }
        }
        self.blocked
            .insert(attempt, "no_complete_compatible_refinement".into());
        self.persist()?;
        Ok(false)
    }

    fn stage(&mut self, target: &str) -> Result<(), super::super::WorkflowResult> {
        use super::super::WorkflowResult;
        use message_wire::WireOffer;
        let cached = |fingerprint: String| {
            self.checkpoint
                .message_formalization_reviews
                .get(target)
                .is_some_and(|review| review.fingerprint == fingerprint)
        };
        let before = self.calls();
        let result = if target == message_framing::TARGET {
            if self
                .ir
                .message_semantics
                .contains_key(message_framing::RECORD)
            {
                return Ok(());
            }
            let Some(offer) = message_framing::Offer::new(self.ir, self.source) else {
                self.blocked
                    .insert(target.into(), "no_source_context".into());
                return Ok(());
            };
            if cached(offer.fingerprint()) {
                return Ok(());
            }
            println!("## [CHUNKED] DOCUMENT MESSAGE STAGE: {target}");
            offer.interpret(self.llm)
        } else if target.starts_with("wire:") {
            if self
                .ir
                .message_semantics
                .contains_key(&message_wire::record_id(target))
            {
                return Ok(());
            }
            let Some(offer) = WireOffer::new(self.ir, self.source, target) else {
                self.blocked
                    .insert(target.into(), "no_source_context_or_prerequisite".into());
                return Ok(());
            };
            if !offer.has_dependencies() {
                self.blocked
                    .insert(target.into(), "prerequisite_missing".into());
                return Ok(());
            }
            if cached(offer.fingerprint()) {
                return Ok(());
            }
            println!("## [CHUNKED] DOCUMENT MESSAGE STAGE: {target}");
            offer.interpret(target, self.llm)
        } else {
            let Some(offer) = FormalizationOffer::new(self.ir, target, self.source) else {
                self.blocked
                    .insert(target.into(), "no_source_context".into());
                return Ok(());
            };
            if self.ir.has_formalized_subject(&offer.subject()) || cached(offer.fingerprint()) {
                return Ok(());
            }
            println!("## [CHUNKED] DOCUMENT MESSAGE STAGE: {target}");
            offer.interpret_document(self.llm)
        };
        *self.stage_calls.entry(target.into()).or_default() += self.calls() - before;
        let mut review = result.map_err(WorkflowResult::LlmCallResult)?;
        self.blocked.remove(target);
        if review.records.is_empty() {
            self.blocked
                .insert(target.into(), "no_admissible_result".into());
        } else if let Err(reason) = self.admit(target, &review) {
            self.blocked.insert(target.into(), reason);
            review.records.clear();
        }
        self.checkpoint
            .message_formalization_reviews
            .insert(target.into(), review);
        self.persist()
    }

    fn persist(&self) -> Result<(), super::super::WorkflowResult> {
        super::super::save_checkpoint(self.checkpoint_path, self.checkpoint)
            .map_err(super::super::WorkflowResult::Error)
    }

    fn admit(&mut self, target: &str, review: &FormalizationReview) -> Result<(), String> {
        if review.records.iter().any(|(id, proposal)| {
            self.ir
                .message_semantics
                .get(id)
                .is_some_and(|current| current != proposal)
        }) {
            return Err("would_replace_existing_evidence_or_fact".into());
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
