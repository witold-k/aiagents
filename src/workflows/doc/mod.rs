// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

// This file contains functions for building, linting, and testing a project.

use crate::config::Config;
use crate::repostate::{RepoState, gitstate::GitState};
use crate::runtimetools::{
    buildsystem::Buildsystem,
    generic_work_step::run_validation,
    llmcall::{LlmCall, LlmCallResult},
};
use crate::workflows::{workflow::Workflow, workflow::WorkflowResult};
use build_wrapper::BuildCommands;
use std::path::Path;

#[expect(dead_code)]
pub struct DocWorkflow<'a> {
    config: &'a Config,
    llm_call: LlmCall<'a>,
    bc: BuildCommands,
    projdir: &'a Path,
    targetdir: &'a Path,
    state: GitState,
}

impl<'a> DocWorkflow<'a> {
    pub fn new(
        config: &'a Config,
        llm_call: LlmCall<'a>,
        bs: Buildsystem,
        projdir: &'a Path,
        targetdir: &'a Path,
    ) -> Self {
        DocWorkflow {
            config,
            llm_call,
            bc: bs.build_cmd(projdir, targetdir),
            projdir,
            targetdir,
            state: GitState::from_path(projdir),
        }
    }
}

impl<'a> Workflow for DocWorkflow<'a> {
    fn execute(&self) -> WorkflowResult {
        // Check build and lint, but don't add a test stage to documentation.
        // Documents without a configured build system remain supported.
        if self.bc.build.is_some() {
            let mut commands = self.bc.clone();
            commands.test = None;
            let br = run_validation(self.projdir, commands, |_| {});
            if br.has_error() {
                self.state.restore();
            }
        }

        // no errors occured => commit current state
        self.state.commit();

        let res: LlmCallResult = self.llm_call.run("");
        if res.is_valid() {
            WorkflowResult::Ok
        } else {
            WorkflowResult::LlmCallResult(res)
        }
    }
}
