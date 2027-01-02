// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

// This file contains functions for building, linting, and testing a project.

use crate::config::Config;
use crate::runtimetools::{
    buildresult::Buildresult, buildsystem::Buildsystem, generic_work_step::run_validation,
    llmcall::LlmCall,
};
use crate::workflows::{workflow::Workflow, workflow::WorkflowResult};
use build_wrapper::BuildCommands;
use std::path::Path;

#[expect(dead_code)]
pub struct WorkspaceWorkflow<'a> {
    config: &'a Config,
    llm_call: LlmCall<'a>,
    bc: BuildCommands,
    projdir: &'a Path,
    workspacedir: &'a Path,
    targetdir: &'a Path,
}

impl<'a> WorkspaceWorkflow<'a> {
    pub fn new(
        config: &'a Config,
        llm_call: LlmCall<'a>,
        bs: Buildsystem,
        projdir: &'a Path,
        workspacedir: &'a Path,
        targetdir: &'a Path,
    ) -> Self {
        WorkspaceWorkflow {
            config,
            llm_call,
            bc: bs.build_cmd(workspacedir, targetdir),
            projdir,
            workspacedir,
            targetdir,
        }
    }

    /// returns build error, if any
    pub fn build(&self) -> Buildresult {
        run_validation(self.projdir, self.bc.clone(), |stage| {
            println!("## [WS] {}", format!("{stage:?}").to_uppercase());
        })
    }
}

impl<'a> Workflow for WorkspaceWorkflow<'a> {
    fn execute(&self) -> WorkflowResult {
        self.execute_build_llm(&self.build(), &self.llm_call)
    }
}
