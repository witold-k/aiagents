// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

// This file contains functions for building, linting, and testing a project.

use crate::config::Config;
use crate::generated_workflowsteps::WorkflowSteps;
use crate::runtimetools::{
    buildresult::Buildresult,
    buildsystem::Buildsystem,
    generic_work_step::from_stage_result,
    llmcall::{LlmCall, LlmCallResult},
};
use crate::utils::stringutils::{
    extract_standalone_choice, extract_standalone_keyword, strip_ansi_sgr,
};
use crate::workflows::{workflow::Workflow, workflow::WorkflowResult};
use build_wrapper::{BltRunner, BuildCommands};
use std::cell::RefCell;
use std::path::Path;

#[expect(dead_code)]
pub struct BLTWorkflow<'a> {
    config: &'a Config,
    llm_call: LlmCall<'a>,
    bc: BuildCommands,
    projdir: &'a Path,
    targetdir: &'a Path,
    previous_repair: RefCell<Option<String>>,
}

impl<'a> BLTWorkflow<'a> {
    pub fn new(
        config: &'a Config,
        llm_call: LlmCall<'a>,
        bs: Buildsystem,
        projdir: &'a Path,
        targetdir: &'a Path,
    ) -> Self {
        BLTWorkflow {
            config,
            llm_call,
            bc: bs.build_cmd(projdir, targetdir),
            projdir,
            targetdir,
            previous_repair: RefCell::new(None),
        }
    }

    fn debug(&self, message: impl std::fmt::Display) {
        if self.llm_call.debug_enabled() {
            println!("{message}");
        }
    }

    /// One external BLT validation pass. aiagents only owns repair policy.
    pub fn build(&self) -> Buildresult {
        let mut runner = BltRunner::new(self.projdir, self.bc.clone());
        // Setup remains a separate aiagents task, as before migration.
        runner.run_setup = false;
        match runner.run_with_observer(|stage| {
            println!("## [BLT] {}", format!("{stage:?}").to_uppercase());
        }) {
            Ok(report) => match report.first_failure() {
                Some(failure) => from_stage_result(self.projdir, failure),
                None => Buildresult::new(
                    0,
                    self.projdir.to_path_buf(),
                    self.projdir.to_path_buf(),
                    vec![],
                ),
            },
            Err(err) => Buildresult::new(
                -1,
                self.projdir.to_path_buf(),
                self.projdir.to_path_buf(),
                vec![format!("BLT configuration error: {err}")],
            ),
        }
    }
}

impl<'a> Workflow for BLTWorkflow<'a> {
    fn execute(&self) -> WorkflowResult {
        let buildresult = self.build();
        if !buildresult.has_error() {
            return WorkflowResult::Ok;
        }

        let report = buildresult.limit_lines(100).to_string();
        // Cargo can style diagnostics even when its output is captured.
        let diagnostic = strip_ansi_sgr(&report);

        let previous_repair = self.previous_repair.borrow().clone();
        let diagnostic_context = match &previous_repair {
            Some(previous) => format!(
                "=== PREVIOUS REPAIR ===\n{previous}\n\n=== CURRENT BUILD RESULT ===\n{diagnostic}"
            ),
            None => diagnostic.to_string(),
        };

        const MAX_SOURCE_FILES: usize = 2;
        let (source_excerpts, excerpt_count) = self
            .llm_call
            .diagnostic_source_excerpts(&diagnostic, MAX_SOURCE_FILES);
        let mut diagnostic_context = format!("{diagnostic_context}\n\n{source_excerpts}");

        self.debug("## [BLT] DIAGNOSE FIX");
        let prompt = WorkflowSteps::FixCodeDiagnose.get_prompt();
        let mut diagnosis = match self.llm_call.run_context_step_limited_with_temperature(
            &format!("{prompt}\nIf diagnosing the error requires a declaration whose path is unknown, return one line in the form SYMBOL: qualified_name. Use a symbol named in the supplied evidence."),
            &diagnostic_context,
            1024,
            0.1,
        ) {
            Ok(diagnosis) => diagnosis,
            Err(result) => return WorkflowResult::LlmCallResult(result),
        };
        if let Some(symbol) = diagnosis.trim().strip_prefix("SYMBOL:") {
            let symbol = symbol.trim();
            if !symbol.is_empty() && symbol.len() <= 256 && !symbol.contains(char::is_whitespace) {
                let context = self
                    .llm_call
                    .symbol_source_context(symbol, MAX_SOURCE_FILES - excerpt_count);
                diagnostic_context
                    .push_str(&format!("\n=== SYMBOL LOOKUP: {symbol} ===\n{context}"));
                diagnosis = match self.llm_call.run_context_step_limited_with_temperature(
                    prompt,
                    &diagnostic_context,
                    1024,
                    0.1,
                ) {
                    Ok(diagnosis) => diagnosis,
                    Err(result) => return WorkflowResult::LlmCallResult(result),
                };
            }
        }

        self.debug("## [BLT] DIAGNOSIS");
        self.debug(&diagnosis);

        self.debug("## [BLT] DESIGN FIX");
        const MAX_ANALYSIS_ATTEMPTS: usize = 3;
        let mut design_request = format!(
            "=== DIAGNOSIS AND CONSTRAINTS ===\n{diagnosis}\n\n=== REPAIR CONTEXT ===\n{diagnostic_context}"
        );
        let mut fix_history = Vec::new();
        let mut fix_designs = Vec::new();

        for attempt in 1..=MAX_ANALYSIS_ATTEMPTS {
            let analysis = match self.llm_call.run_text_step_limited_with_temperature(
                WorkflowSteps::FixCodeAnalyze.get_prompt(),
                &design_request,
                2048,
                0.2,
            ) {
                Ok(analysis) => analysis,
                Err(result) => return WorkflowResult::LlmCallResult(result),
            };

            self.debug(format!("## [BLT] FIX DESIGN {attempt}"));
            self.debug(&analysis);

            self.debug(format!("## [BLT] CRITIQUE FIX {attempt}"));
            let critique_request = format!(
                "=== DIAGNOSIS AND CONSTRAINTS ===\n{diagnosis}\n\n=== CANDIDATE FIX DESIGN ===\n{analysis}\n\n=== REPAIR CONTEXT ===\n{diagnostic_context}"
            );
            let critique = match self.llm_call.run_text_step_limited_with_temperature(
                WorkflowSteps::FixCodeCritique.get_prompt(),
                &critique_request,
                1024,
                0.1,
            ) {
                Ok(critique) => critique,
                Err(result) => return WorkflowResult::LlmCallResult(result),
            };

            self.debug(format!("## [BLT] CRITIQUE RESULT {attempt}"));
            self.debug(&critique);

            let decision =
                match extract_standalone_keyword(&critique, &["ACCEPT", "REJECT"]).as_deref() {
                    Some("ACCEPT") => "ACCEPT",
                    Some("REJECT") => "REJECT",
                    _ => {
                        println!("## [BLT] CRITIQUE INVALID RESPONSE");
                        return WorkflowResult::LlmCallResult(LlmCallResult::RetryFailed);
                    }
                };

            fix_designs.push(analysis.clone());
            fix_history.push(format!(
                "=== FIX DESIGN {attempt} [{decision}] ===\n{analysis}\n\n=== CRITIQUE {attempt} ===\n{critique}"
            ));

            if decision == "ACCEPT" {
                break;
            }

            design_request = format!(
                "=== DIAGNOSIS AND CONSTRAINTS ===\n{diagnosis}\n\n=== REPAIR CONTEXT ===\n{diagnostic_context}\n\n=== REJECTED DESIGN CRITIQUE ===\n{critique}\n\nProduce a different repair mechanism that satisfies the same diagnosis and constraints."
            );
        }

        self.debug("## [BLT] SYNTHESIZE FIX");
        let synthesis_request = format!(
            "=== DIAGNOSIS AND CONSTRAINTS ===\n{diagnosis}\n\n=== REPAIR CONTEXT ===\n{diagnostic_context}\n\n=== FIX DESIGN HISTORY ===\n{}",
            fix_history.join("\n\n")
        );
        let synthesis = match self.llm_call.run_text_choice_step(
            WorkflowSteps::FixCodeSynthesize.get_prompt(),
            &synthesis_request,
            fix_designs.len(),
        ) {
            Ok(selection) => selection,
            Err(result) => return WorkflowResult::LlmCallResult(result),
        };

        let Some(choice) = extract_standalone_choice(&synthesis, fix_designs.len()) else {
            println!("## [BLT] SYNTHESIS INVALID RESPONSE");
            return WorkflowResult::LlmCallResult(LlmCallResult::RetryFailed);
        };
        let final_plan = &fix_designs[choice - 1];

        self.debug(format!("## [BLT] FINAL FIX PLAN: DESIGN {choice}"));
        self.debug(final_plan);

        self.debug("## [BLT] APPLY FIX");
        self.llm_call.set_context(format!(
            "=== FINAL FIX PLAN ===\n{final_plan}\n\n\
             === APPLY INSTRUCTIONS ===\n\
             Apply this fix plan completely before returning done.\n\
             A successful save clears tool history.\n\
             If another edit requires source that is no longer loaded, use load_file to reload only the file needed for that edit.\n\
             Do not start unrelated repairs or reconsider rejected alternatives."
        ));

        let result = self.llm_call.run_fix_step(&diagnostic);
        self.debug(format!("## [BLT] APPLY RESULT: {result}"));

        if result.is_valid() {
            let completed_edits = self.llm_call.completed_edits();
            if !completed_edits.is_empty() {
                *self.previous_repair.borrow_mut() = Some(format!(
                    "Selected plan:\n{final_plan}\n\nApplied edits:\n{}",
                    completed_edits.join("\n\n")
                ));
            }
        }

        if result.is_valid() {
            WorkflowResult::BuildResult(buildresult)
        } else {
            WorkflowResult::LlmCallResult(result)
        }
    }
}
