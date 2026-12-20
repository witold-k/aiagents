// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use crate::agenttools::{
    aitooltype::AIToolType,
    all_tools::{ToolOutput, execute_tool},
    failed::*,
    load_file_by_symbol::LoadFileBySymbol,
    save_file_replace_part::{SaveFilePartError, SaveFilePartErrorType},
};
use crate::aimessageid::AIMessageId;
use crate::config::AIProvider;
use crate::config::Config;
use crate::generated_tasks::Tasks;
use crate::runtimetools::aimessage::{AIMessageList, AIMessageListData, AIMessageType};
use crate::utils::{
    scan_dir::scan_with_suffix_and_filter,
    stringutils::{extract_known_paths, raw_fence_to_string, strip_code_fences},
};
use fsscanner::{
    fileentry::FileEntry, fsscanner_base::collect_files_all, pathfilter::Pathfilter,
    pathutils::normalize_path,
};
use llmhttpclient::{AIRequest, AIRequestResult};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(test)]
#[path = "../../tests/runtimetools/llmcall_cache_test.rs"]
mod cache_tests;

#[expect(dead_code)]
#[derive(Clone)]
pub struct LlmCall<'a> {
    config: &'a Config,
    provider: &'a AIProvider,
    projdir: PathBuf,
    workspacedir: Option<PathBuf>,
    filter: &'a Pathfilter,
    messages: RefCell<AIMessageList>,
    transient_source_files: RefCell<Vec<PathBuf>>,
    completed_edits: RefCell<Vec<String>>,
    dump: bool,
    max_tokens: u32,
    text_budget: Option<Rc<RefCell<TextBudget>>>,
    text_cache_scope: Option<String>,
}

struct TextBudget {
    started: Instant,
    duration: Duration,
    remaining: usize,
    calls: usize,
    evidence_reviews: usize,
    cache_hits: usize,
    usage: TextUsage,
    responses: BTreeMap<TextRequestKey, (usize, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize, serde::Serialize)]
struct TextRequestKey {
    messages: String,
    tokens: u32,
    temperature_bits: u32,
    grammar: Option<String>,
    scope: Option<String>,
}

#[derive(Debug, serde::Deserialize, serde::Serialize)]
pub(crate) struct TextResponseReceipt {
    key: TextRequestKey,
    response: String,
}

const MAX_RESUMABLE_RESPONSES: usize = 48;
const MAX_RESUMABLE_BYTES: usize = 2 * 1024 * 1024;

impl TextRequestKey {
    fn receipt_size(&self, response: &str) -> usize {
        self.messages.len()
            + self.grammar.as_ref().map_or(0, String::len)
            + self.scope.as_ref().map_or(0, String::len)
            + response.len()
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub(crate) struct TextBudgetStatus {
    pub calls: usize,
    pub interpretation_calls: usize,
    pub evidence_review_calls: usize,
    pub cache_hits: usize,
    pub usage: TextUsage,
    pub elapsed_ms: u128,
    pub exhausted: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub(crate) struct TextUsage {
    responses_with_usage: usize,
    prompt_tokens: u64,
    completion_tokens: u64,
}

impl TextUsage {
    fn record(&mut self, response: &Value) {
        let Some(usage) = response.get("usage") else {
            return;
        };
        let (Some(prompt), Some(completion)) = (
            usage.get("prompt_tokens").and_then(Value::as_u64),
            usage.get("completion_tokens").and_then(Value::as_u64),
        ) else {
            return;
        };
        self.responses_with_usage += 1;
        self.prompt_tokens = self.prompt_tokens.saturating_add(prompt);
        self.completion_tokens = self.completion_tokens.saturating_add(completion);
    }
}

impl TextBudget {
    fn status(&self) -> TextBudgetStatus {
        let elapsed = self.started.elapsed();
        TextBudgetStatus {
            calls: self.calls,
            interpretation_calls: self.calls - self.evidence_reviews,
            evidence_review_calls: self.evidence_reviews,
            cache_hits: self.cache_hits,
            usage: self.usage,
            elapsed_ms: elapsed.as_millis(),
            exhausted: if self.remaining == 0 {
                Some("inference_calls")
            } else if elapsed >= self.duration {
                Some("elapsed_time")
            } else {
                None
            },
        }
    }
}

fn text_content(content: String) -> Result<String, LlmCallResult> {
    if content.is_empty() {
        Err(LlmCallResult::BlankTextCompletion)
    } else {
        Ok(content)
    }
}

pub enum LlmCallResult {
    Ok,
    Done,
    RetryFailed,
    ToolResult(ToolOutput),
    RequestError(Box<AIRequestResult>),
    /// An otherwise valid completion explicitly supplied whitespace-only text.
    BlankTextCompletion,
    TextBudgetExhausted(&'static str),
    ToolError(ToolOutput),
}

impl LlmCallResult {
    pub fn is_valid(&self) -> bool {
        matches!(self, Self::Ok | Self::Done | Self::ToolResult(_))
    }

    pub fn is_request_error(&self) -> bool {
        matches!(self, Self::RequestError(_) | Self::BlankTextCompletion)
    }

    pub fn is_done(&self) -> bool {
        matches!(self, Self::Done)
    }
}

impl fmt::Display for LlmCallResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ok => write!(f, "Ok"),
            Self::Done => write!(f, "Done"),
            Self::RetryFailed => write!(f, "RetryFailed"),
            Self::ToolResult(result) => write!(f, "{result}"),
            Self::RequestError(result) => write!(f, "{result}"),
            Self::BlankTextCompletion => write!(f, "Model returned a blank text completion"),
            Self::TextBudgetExhausted(reason) => {
                write!(f, "Text inference budget reached: {reason}")
            }
            Self::ToolError(result) => write!(f, "{result}"),
        }
    }
}

impl<'a> LlmCall<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        config: &'a Config,
        provider: &'a AIProvider,
        projdir: PathBuf,
        workspacedir: Option<PathBuf>,
        task_id: Tasks,
        task_description: String,
        subtask: Vec<String>,
        filter: &'a Pathfilter,
        selected: &'a [PathBuf],
        dump: bool,
        max_tokens: u32,
    ) -> Self {
        let data = AIMessageListData {
            messages: Vec::new(),
            message_id: AIMessageId { val: 1 },
            depth: config.queue_length_max,
            task_id,
            task_description,
            subtask,
            structureinfo: String::new(),
            context: String::new(),
            filelist: Self::create_file_list(config, &projdir, filter),
            files: Self::create_files_info(
                config,
                &projdir,
                workspacedir.as_deref(),
                task_id,
                filter,
                selected,
            )
            .unwrap_or_else(|err| {
                eprintln!("Failed to load initial file context: {err}");
                Vec::new()
            }),
            focus: "".into(),
            faults: None,
        };
        if dump {
            println!(
                "## [LLM] PROJECT DIR: {}",
                normalize_path(&projdir).display()
            );
            println!("## [LLM] FILE LIST COUNT: {}", data.filelist.len());
        }

        Self {
            config,
            provider,
            projdir: normalize_path(&projdir),
            workspacedir,
            filter,
            messages: RefCell::new(AIMessageList::new(data)),
            transient_source_files: RefCell::new(Vec::new()),
            completed_edits: RefCell::new(Vec::new()),
            dump,
            max_tokens,
            text_budget: None,
            text_cache_scope: None,
        }
    }

    pub(crate) fn bounded_text(&self, calls: usize, duration: Duration) -> Self {
        let mut bounded = self.clone();
        bounded.text_budget = Some(Rc::new(RefCell::new(TextBudget {
            started: Instant::now(),
            duration,
            remaining: calls,
            calls: 0,
            evidence_reviews: 0,
            cache_hits: 0,
            usage: TextUsage::default(),
            responses: BTreeMap::new(),
        })));
        bounded
    }

    pub(crate) fn text_budget_status(&self) -> Option<TextBudgetStatus> {
        self.text_budget
            .as_ref()
            .map(|budget| budget.borrow().status())
    }

    pub(crate) fn restore_text_responses(&self, receipts: &[TextResponseReceipt]) {
        let Some(budget) = &self.text_budget else {
            return;
        };
        let mut budget = budget.borrow_mut();
        let mut bytes = 0;
        for receipt in receipts.iter().take(MAX_RESUMABLE_RESPONSES) {
            bytes += receipt.key.receipt_size(&receipt.response);
            if bytes > MAX_RESUMABLE_BYTES {
                break;
            }
            let order = budget.responses.len();
            budget
                .responses
                .insert(receipt.key.clone(), (order, receipt.response.clone()));
        }
    }

    pub(crate) fn resumable_text_responses(&self) -> Vec<TextResponseReceipt> {
        let Some(budget) = &self.text_budget else {
            return Vec::new();
        };
        let budget = budget.borrow();
        let mut bytes = 0;
        let mut receipts = Vec::new();
        let mut ordered: Vec<_> = budget.responses.iter().collect();
        ordered.sort_unstable_by_key(|(_, (order, _))| std::cmp::Reverse(*order));
        for (key, (_, response)) in ordered.into_iter().take(MAX_RESUMABLE_RESPONSES) {
            bytes += key.receipt_size(response);
            if bytes > MAX_RESUMABLE_BYTES {
                break;
            }
            receipts.push(TextResponseReceipt {
                key: key.clone(),
                response: response.clone(),
            });
        }
        receipts.reverse();
        receipts
    }

    pub(crate) fn scoped_text_cache(&self, scope: &str) -> Self {
        let mut call = self.clone();
        call.text_cache_scope = Some(scope.into());
        call
    }

    pub(crate) fn text_provider(&self) -> &str {
        &self.provider.name
    }

    pub(crate) fn text_model(&self) -> &str {
        &self.provider.model
    }

    pub(crate) fn evidence_review<T>(&self, review: impl FnOnce() -> T) -> T {
        let Some(budget) = &self.text_budget else {
            return review();
        };
        let (before, reviews) = {
            let budget = budget.borrow();
            (budget.calls, budget.evidence_reviews)
        };
        let result = review();
        let mut budget = budget.borrow_mut();
        budget.evidence_reviews = reviews + budget.calls - before;
        result
    }

    pub(crate) fn run_semantic_text_step(
        &self,
        prompt: &str,
        context: &str,
        max_tokens: u32,
        is_evidence_review: bool,
    ) -> Result<String, LlmCallResult> {
        let run = || self.run_text_step_limited_with_temperature(prompt, context, max_tokens, 0.0);
        if is_evidence_review {
            self.evidence_review(run)
        } else {
            run()
        }
    }

    fn bounded_request(
        &self,
        request: &AIRequest,
        messages: String,
    ) -> Result<AIRequestResult, LlmCallResult> {
        let budget = self
            .text_budget
            .as_ref()
            .expect("bounded request has a budget");
        let available = {
            let budget = budget.borrow();
            budget.duration.saturating_sub(budget.started.elapsed())
        };
        if available.is_zero() {
            return Err(LlmCallResult::TextBudgetExhausted("elapsed_time"));
        }
        let (sender, receiver) = mpsc::sync_channel(1);
        let request = request.clone();
        thread::Builder::new()
            .name("bounded-text-request".into())
            .spawn(move || {
                let _ = sender.send(request.request(&messages));
            })
            .map_err(|error| {
                eprintln!("Cannot start bounded text request: {error}");
                LlmCallResult::RetryFailed
            })?;
        {
            let mut budget = budget.borrow_mut();
            budget.remaining -= 1;
            budget.calls += 1;
        }
        receiver
            .recv_timeout(available)
            .map_err(|error| match error {
                RecvTimeoutError::Timeout => LlmCallResult::TextBudgetExhausted("elapsed_time"),
                RecvTimeoutError::Disconnected => LlmCallResult::RetryFailed,
            })
    }

    /// Build a small navigation map. Detailed AST and source remain available via tools.
    fn source_navigation(filelist: &[PathBuf], diagnostic: &str, projdir: &Path) -> String {
        use std::collections::{BTreeMap, BTreeSet};

        let mut files = filelist.to_vec();
        files.sort();
        files.dedup();

        // Match Rust module names against known files, never guess dependencies.
        let mut modules: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for file in &files {
            let name = file.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if !name.is_empty() && name != "mod" && name != "lib" && name != "main" {
                modules
                    .entry(name.to_string())
                    .or_default()
                    .push(file.to_string_lossy().replace('\\', "/"));
            }
        }

        let mut result = String::from(
            "SOURCE NAVIGATION (file -> local dependencies; request detailed AST/source as needed):\n",
        );
        for file in &files {
            let relative = file.to_string_lossy().replace('\\', "/");
            let path = projdir.join(file);
            let mut dependencies = BTreeSet::new();
            if file.extension().is_some_and(|ext| ext == "rs")
                && let Ok(source) = fs::read_to_string(&path)
            {
                // Inspect only Rust import paths; avoid transmitting signatures or bodies.
                // Handles nested use trees because every crate module path starts at
                // `crate::`, `super::` or `self::`.
                for statement in source.split(';') {
                    let trimmed = statement.trim_start();
                    if !trimmed.starts_with("use ")
                        && !trimmed.contains("\nuse ")
                        && !trimmed.contains("\npub use ")
                        && !trimmed.starts_with("pub use ")
                    {
                        continue;
                    }
                    for prefix in ["crate::", "super::", "self::"] {
                        for fragment in statement.split(prefix).skip(1) {
                            let module = fragment
                                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                                .next()
                                .unwrap_or("");
                            if let Some(targets) = modules.get(module) {
                                for target in targets {
                                    if target != &relative {
                                        dependencies.insert(target.clone());
                                    }
                                }
                            }
                        }
                    }
                }
            }
            let priority = if diagnostic.contains(&relative) {
                "* "
            } else {
                "  "
            };
            result.push_str(priority);
            result.push_str(&relative);
            if !dependencies.is_empty() {
                result.push_str(" -> ");
                result.push_str(&dependencies.into_iter().collect::<Vec<_>>().join(", "));
            }
            result.push('\n');
        }
        result
    }

    pub fn update_structure_info(&self, diagnostic: &str) {
        let filelist = self.messages.borrow().filelist.clone();
        let structureinfo = Self::source_navigation(&filelist, diagnostic, &self.projdir);
        if self.dump {
            println!(
                "## [LLM] SOURCE NAVIGATION: {} files, {} bytes",
                filelist.len(),
                structureinfo.len()
            );
        }
        self.messages.borrow_mut().structureinfo = structureinfo;
    }

    pub fn create_file_list(config: &Config, projdir: &Path, filter: &Pathfilter) -> Vec<PathBuf> {
        let projdir = normalize_path(projdir);
        let build_path = projdir.join("build");
        let target_path = projdir.join("target");

        let suffixes = config
            .scanendfilter
            .iter()
            .filter_map(|suffix| suffix.strip_prefix('.'))
            .collect::<Vec<_>>();

        let scanned = scan_with_suffix_and_filter(&projdir, &suffixes, filter);
        scanned
            .into_iter()
            .filter(|path| !path.starts_with(&build_path) && !path.starts_with(&target_path))
            .map(|path| path.strip_prefix(&projdir).unwrap_or(&path).to_path_buf())
            .collect::<Vec<_>>()
    }

    // FIXME should be moved to utils and used in workflow (eg. BLT)
    pub fn create_files_info(
        config: &Config,
        projdir: &Path,
        workspacedir: Option<&Path>,
        _task_id: Tasks,
        filter: &'a Pathfilter,
        selected: &'a [PathBuf],
    ) -> fsscanner::Result<Vec<FileEntry>> {
        let proj_str = normalize_path(projdir).display().to_string();
        let build_path = format!("{}/build/", proj_str);
        let target_path = format!("{}/target/", proj_str);
        let mut selected_paths = Vec::<PathBuf>::with_capacity(256);
        for sel in selected {
            collect_files_all(sel, &mut selected_paths);
        }
        let mut selected_entries =
            FileEntry::vec_from_filtered_pathbufvec(None, selected_paths.to_vec())?;
        selected_entries.retain(|entry| {
            let path = entry.to_string();
            let Some(filename) = entry
                .path
                .file_name()
                .and_then(|f| f.to_str())
                .map(String::from)
            else {
                return false;
            };
            let Some(suffix) = entry
                .path
                .extension()
                .and_then(|s| s.to_str())
                .map(String::from)
            else {
                return false;
            };

            !path.contains(&build_path)
                && !path.contains(&target_path)
                && config.scanfullfilter.contains(&filename)
                && config.scanendfilter.contains(&suffix)
        });

        match workspacedir {
            Some(ws) => {
                let mut all_entries = Vec::<FileEntry>::with_capacity(128);

                for path in scan_with_suffix_and_filter(ws, &[".md", ".txt"], filter) {
                    all_entries.push(FileEntry::from_path(&path)?);
                }

                for path in scan_with_suffix_and_filter(ws, &[], filter) {
                    all_entries.push(FileEntry::from_path(&path)?);
                }
                all_entries.append(&mut selected_entries);
                Ok(all_entries)
            }
            None => Ok(selected_entries),
        }
    }

    pub fn max_workflow_attempts(&self) -> usize {
        self.config.max_try_count.max_workflow_fail
    }

    pub fn debug_enabled(&self) -> bool {
        self.dump
    }

    pub fn set_context(&self, context: impl Into<String>) {
        self.messages.borrow_mut().context = context.into();
    }

    pub fn set_task_description(&self, task_description: impl Into<String>) {
        self.messages.borrow_mut().task_description = task_description.into();
    }

    pub fn clear_context(&self) {
        self.messages.borrow_mut().context.clear();
    }

    fn completed_edit_summary(json: &Value) -> Option<String> {
        let file = json.get("file").and_then(Value::as_str)?;
        let original = json.get("original").and_then(Value::as_str)?;
        let content = json.get("content").and_then(Value::as_str)?;
        Some(format!(
            "File: {file}\nBEFORE:\n{original}\nAFTER:\n{content}"
        ))
    }

    fn record_completed_edit(messages: &mut AIMessageList, json: &Value) {
        let Some(file) = json.get("file").and_then(Value::as_str) else {
            return;
        };
        let Some(original) = json.get("original").and_then(Value::as_str) else {
            return;
        };
        let Some(content) = json.get("content").and_then(Value::as_str) else {
            return;
        };

        let reverse_edit = format!(
            "\n\n=== COMPLETED EDIT ===\n\\
             File: {file}\n\\
             This edit was successfully applied. Do not revert it while completing the remaining fix plan.\n\\
             BEFORE:\n{content}\n\\
             AFTER:\n{original}"
        );

        if let Some(pos) = messages.context.rfind(&reverse_edit) {
            messages
                .context
                .replace_range(pos..pos + reverse_edit.len(), "");
            return;
        }

        messages.context.push_str(&format!(
            "\n\n=== COMPLETED EDIT ===\n\\
             File: {file}\n\\
             This edit was successfully applied. Do not revert it while completing the remaining fix plan.\n\\
             BEFORE:\n{original}\n\\
             AFTER:\n{content}"
        ));
    }

    fn reload_mismatched_save_file(&self, messages: &mut AIMessageList, json: &Value) {
        let Some(file) = json.get("file").and_then(Value::as_str) else {
            return;
        };

        let file = Path::new(file);
        let resolved = if file.is_absolute() {
            file.to_path_buf()
        } else {
            self.projdir.join(file)
        };
        let path = normalize_path(&resolved);
        let Some(entry) = messages.files.iter_mut().find(|entry| entry.path == path) else {
            return;
        };

        if let Err(err) = entry.load() {
            eprintln!("Failed to reload file after original mismatch: {err}");
        }
    }

    pub fn load_selected_source_files(
        &self,
        selection: &str,
        max_files: usize,
    ) -> fsscanner::Result<usize> {
        if self.dump {
            println!("## [LLM] SOURCE SELECT RAW:");
            println!("{selection}");
            println!("## [LLM] SOURCE SELECT FILE LIST:");
            for path in &self.messages.borrow().filelist {
                println!("{}", path.display());
            }
        }

        let mut messages = self.messages.borrow_mut();
        let selected_paths = extract_known_paths(selection, &messages.filelist, max_files);
        let mut paths: Vec<PathBuf> = selected_paths
            .into_iter()
            .map(|relative| normalize_path(&self.projdir.join(relative)))
            .collect();

        // A source-selection step may return SYMBOL: <name> when the diagnostic
        // names a declaration but does not identify its source file.
        // Explicit paths take priority; symbol lookup fills only remaining slots.
        for line in selection.lines() {
            if paths.len() >= max_files {
                break;
            }
            let Some(symbol) = line.trim().strip_prefix("SYMBOL:") else {
                continue;
            };
            let symbol = symbol.trim();
            if symbol.is_empty() {
                continue;
            }
            let payload = serde_json::json!({"symbol": symbol});
            let resolver = match LoadFileBySymbol::from_json(&self.projdir, self.filter, &payload) {
                Ok(resolver) => resolver,
                Err(err) => {
                    if self.dump {
                        eprintln!("## [LLM] SYMBOL SELECT: {err}");
                    }
                    continue;
                }
            };
            match resolver.resolve_paths() {
                Ok(candidates) => {
                    for path in candidates {
                        if paths.len() >= max_files {
                            break;
                        }
                        if !paths.contains(&path) {
                            paths.push(path);
                        }
                    }
                }
                Err(err) => {
                    if self.dump {
                        eprintln!("## [LLM] SYMBOL SELECT: {err}");
                    }
                }
            }
        }
        let mut loaded = 0;

        for path in paths {
            if messages.files.iter().any(|file| file.path == path) {
                continue;
            }

            let mut entry = FileEntry::from_path(&path)?;
            entry.load()?;
            if self.dump {
                println!("## [LLM] SOURCE SELECT loaded: {}", path.display());
            }
            messages.files.push(entry);
            self.transient_source_files.borrow_mut().push(path);
            loaded += 1;
        }

        Ok(loaded)
    }

    /// Maximum output tokens configured by -k/--tokens.
    pub fn max_tokens(&self) -> u32 {
        self.max_tokens
    }

    /// Retry only a gateway timeout, not malformed responses or application errors.
    /// The HTTP client currently exposes status failures as text.
    pub fn is_gateway_timeout(result: &AIRequestResult) -> bool {
        match result {
            AIRequestResult::RequestFailed(_, message) => {
                message.contains("status: 504")
                    || message.contains("status 504")
                    || message.contains("504 Gateway Timeout")
            }
            _ => false,
        }
    }

    fn request_with_504_retry(&self, request: &AIRequest, messages: &str) -> AIRequestResult {
        for attempt in 0..self.config.http_retry.count {
            let result = request.request(messages);
            if !Self::is_gateway_timeout(&result) {
                return result;
            }
            eprintln!(
                "LLM HTTP 504: retry {}/{} in {} seconds",
                attempt + 1,
                self.config.http_retry.count,
                self.config.http_retry.delay_seconds,
            );
            thread::sleep(Duration::from_secs(self.config.http_retry.delay_seconds));
        }
        request.request(messages)
    }

    pub fn run_text_step(&self, prompt: &str, context: &str) -> Result<String, LlmCallResult> {
        self.run_text_step_limited(prompt, context, self.max_tokens)
    }

    pub fn run_context_step_limited(
        &self,
        prompt: &str,
        context: &str,
        max_tokens: u32,
    ) -> Result<String, LlmCallResult> {
        self.run_context_step_limited_with_temperature(prompt, context, max_tokens, 0.6)
    }

    /// Build a bounded, diagnostic-centered source excerpt for code-fix analysis.
    /// Unlike a full FileEntry, this never serializes an entire large source file.
    pub fn diagnostic_source_excerpts(&self, diagnostic: &str) -> String {
        const MAX_FILES: usize = 2;
        const MAX_LINES_PER_FILE: usize = 100;
        const MAX_CHARS: usize = 16_000;
        let paths = self.transient_source_files.borrow();
        let mut output = String::new();
        for path in paths.iter().take(MAX_FILES) {
            let Ok(source) = fs::read_to_string(path) else {
                continue;
            };
            let lines: Vec<&str> = source.lines().collect();
            let relative = path.strip_prefix(&self.projdir).unwrap_or(path);
            let path_text = relative.to_string_lossy().replace('\\', "/");
            let mut target = None;
            for line in diagnostic.lines() {
                if !line.contains(&path_text)
                    && !line.contains(path.file_name().and_then(|n| n.to_str()).unwrap_or(""))
                {
                    continue;
                }
                if let Some((_, tail)) = line.rsplit_once(".rs:") {
                    target = tail.split(':').next().and_then(|n| n.parse::<usize>().ok());
                    if target.is_some() {
                        break;
                    }
                }
            }
            let center = target.unwrap_or(1).saturating_sub(1);
            let start = center.saturating_sub(MAX_LINES_PER_FILE / 2);
            let end = (start + MAX_LINES_PER_FILE).min(lines.len());
            let header = format!(
                "\n=== SOURCE EXCERPT: {} (lines {}..{}, total {}) ===\n",
                path_text,
                start + 1,
                end,
                lines.len()
            );
            if output.len() + header.len() > MAX_CHARS {
                break;
            }
            output.push_str(&header);
            for (index, line) in lines.iter().enumerate().take(end).skip(start) {
                let numbered = format!("{:>6}: {}\n", index + 1, line);
                if output.len() + numbered.len() > MAX_CHARS {
                    break;
                }
                output.push_str(&numbered);
            }
            output.push_str("Further source context can be loaded with load_file/load_file_part during the apply phase.\n");
        }
        output
    }

    pub fn run_context_step_limited_with_temperature(
        &self,
        prompt: &str,
        context: &str,
        max_tokens: u32,
        temperature: f32,
    ) -> Result<String, LlmCallResult> {
        self.run_text_step_with_context(prompt, context, max_tokens, true, temperature, None)
    }

    pub fn run_context_choice_step(
        &self,
        prompt: &str,
        context: &str,
        choice_count: usize,
    ) -> Result<String, LlmCallResult> {
        if choice_count == 0 {
            return Err(LlmCallResult::RetryFailed);
        }

        let grammar = format!(
            "root ::= {}",
            (1..=choice_count)
                .map(|choice| format!("\"{choice}\""))
                .collect::<Vec<_>>()
                .join(" | ")
        );
        self.run_text_step_with_context(prompt, context, 8, true, 0.0, Some(&grammar))
    }

    pub fn run_text_choice_step(
        &self,
        prompt: &str,
        context: &str,
        choice_count: usize,
    ) -> Result<String, LlmCallResult> {
        if choice_count == 0 {
            return Err(LlmCallResult::RetryFailed);
        }
        let grammar = format!(
            "root ::= {}",
            (1..=choice_count)
                .map(|choice| format!("\"{choice}\""))
                .collect::<Vec<_>>()
                .join(" | ")
        );
        self.run_text_step_with_context(prompt, context, 8, false, 0.0, Some(&grammar))
    }

    pub fn run_text_step_limited(
        &self,
        prompt: &str,
        context: &str,
        max_tokens: u32,
    ) -> Result<String, LlmCallResult> {
        self.run_text_step_limited_with_temperature(prompt, context, max_tokens, 0.6)
    }

    pub fn run_text_step_limited_with_temperature(
        &self,
        prompt: &str,
        context: &str,
        max_tokens: u32,
        temperature: f32,
    ) -> Result<String, LlmCallResult> {
        self.run_text_step_with_context(prompt, context, max_tokens, false, temperature, None)
    }

    pub(crate) fn run_text_grammar_step(
        &self,
        prompt: &str,
        context: &str,
        max_tokens: u32,
        grammar: &str,
    ) -> Result<String, LlmCallResult> {
        self.run_text_step_with_context(prompt, context, max_tokens, false, 0.0, Some(grammar))
    }

    fn run_text_step_with_context(
        &self,
        prompt: &str,
        context: &str,
        max_tokens: u32,
        keep_source_context: bool,
        temperature: f32,
        grammar: Option<&str>,
    ) -> Result<String, LlmCallResult> {
        let endpoint = self.provider.endpoint.to_string();
        let mut air = AIRequest::new(
            &self.provider.model,
            endpoint,
            &self.provider.api_key,
            self.provider.insecure,
            max_tokens,
            temperature,
        );
        if let Some(grammar) = grammar {
            air = air.with_grammar(grammar);
        }

        let json_messages = {
            let mut messages = self.messages.borrow().clone();
            messages.clear();
            messages.task_description = prompt.to_string();
            messages.subtask.clear();
            if !keep_source_context {
                messages.structureinfo.clear();
                messages.filelist.clear();
                messages.files.clear();
            }
            messages.context = context.to_string();
            messages.note.clear();
            messages.focus.clear();

            if self.dump && keep_source_context {
                println!(
                    "## [LLM] ANALYZE SOURCE CONTEXT: {} files, AST {} bytes",
                    messages.files.len(),
                    messages.structureinfo.len()
                );
                for file in &messages.files {
                    println!("## [LLM] ANALYZE FILE: {}", file.path.display());
                }
            }

            let json = messages.to_json();
            if self.dump && keep_source_context {
                println!("## [LLM] ANALYZE REQUEST: {} bytes", json.to_string().len());
            }
            json
        };

        let messages = json_messages.to_string();
        let cache_key = self.text_budget.as_ref().map(|_| TextRequestKey {
            messages: messages.clone(),
            tokens: max_tokens,
            temperature_bits: temperature.to_bits(),
            grammar: grammar.map(str::to_owned),
            scope: self.text_cache_scope.clone(),
        });
        if let Some((budget, key)) = self.text_budget.as_ref().zip(cache_key.as_ref()) {
            let mut budget = budget.borrow_mut();
            if let Some((_, response)) = budget.responses.get(key).cloned() {
                budget.cache_hits += 1;
                return text_content(response);
            }
            if let Some(reason) = budget.status().exhausted {
                return Err(LlmCallResult::TextBudgetExhausted(reason));
            }
        }

        if self.dump {
            println!("### SEND");
            println!(
                "[run_text_step settings] {}",
                serde_json::json!({
                    "max_tokens": max_tokens,
                    "temperature": temperature,
                    "grammar": grammar,
                })
            );
            println!(
                "[run_text_step] {}",
                serde_json::to_string_pretty(&json_messages)
                    .unwrap_or_else(|_| "failed to encode json".to_string())
            );
            println!("### END");
        }

        // A bounded call is one request. A gateway error remains an infrastructure failure.
        let response = match if cache_key.is_some() {
            self.bounded_request(&air, messages)?
        } else {
            self.request_with_504_retry(&air, &messages)
        } {
            AIRequestResult::Ok(value) => value,
            err => return Err(LlmCallResult::RequestError(Box::new(err))),
        };
        if let Some(budget) = &self.text_budget {
            budget.borrow_mut().usage.record(&response);
        }

        if self.dump {
            println!("### RESPONSE");
            println!(
                "{}",
                serde_json::to_string_pretty(&response)
                    .unwrap_or_else(|_| "failed to decode json".to_string())
            );
        }

        let content = response
            .get("choices")
            .and_then(|value| value.get(0))
            .and_then(|choice| choice.get("message"))
            .and_then(|message| message.get("content"))
            .and_then(Value::as_str)
            .map(str::trim)
            .ok_or_else(|| {
                LlmCallResult::RequestError(Box::new(AIRequestResult::DecodeFailed(
                    air,
                    "Text response is missing nonempty choices[0].message.content".into(),
                )))
            })?;
        if let Some((budget, key)) = self.text_budget.as_ref().zip(cache_key) {
            let mut budget = budget.borrow_mut();
            let order = budget.responses.len();
            budget.responses.insert(key, (order, content.into()));
        }
        text_content(content.into())
    }

    pub fn run_until_done(&self, request: &str) -> LlmCallResult {
        let endpoint = self.provider.endpoint.to_string();
        let mut air = AIRequest::new(
            &self.provider.model,
            endpoint,
            &self.provider.api_key,
            self.provider.insecure,
            self.max_tokens,
            0.6,
        );

        for _ in 0..self.config.max_try_count.max_workflow_fail {
            let result = self.analyze(&mut air, request);
            if result.is_done() || !result.is_valid() {
                return result;
            }
        }

        LlmCallResult::RetryFailed
    }

    pub fn run_fix_step(&self, _request: &str) -> LlmCallResult {
        const MAX_TOOL_ACTIONS_AFTER_EDIT: usize = 4;

        self.completed_edits.borrow_mut().clear();

        let original_task_description = {
            let mut messages = self.messages.borrow_mut();
            let original = messages.task_description.clone();
            messages.clear_history();
            if let Some(start) = messages.task_description.find("# Code-Fixing Agent") {
                let apply_description = &messages.task_description[start..];
                let end = apply_description
                    .find("# 1. GENERAL RULES")
                    .unwrap_or(apply_description.len());
                messages.task_description = apply_description[..end].trim_end().to_string();
            }
            original
        };

        let endpoint = self.provider.endpoint.to_string();
        let mut air = AIRequest::new(
            &self.provider.model,
            endpoint,
            &self.provider.api_key,
            self.provider.insecure,
            self.max_tokens,
            0.2,
        );

        let mut final_result = LlmCallResult::RetryFailed;
        let mut applied_edit = false;
        let mut tool_actions_after_edit = 0;
        for _ in 0..self.config.max_try_count.max_workflow_fail {
            let result = self.analyze(&mut air, "");

            match &result {
                LlmCallResult::ToolResult(tool_result)
                    if tool_result.to_base().is_load() || tool_result.to_base().is_save() =>
                {
                    if tool_result.to_base().is_save() && tool_result.is_valid() {
                        applied_edit = true;
                        tool_actions_after_edit = 0;
                        self.messages.borrow_mut().context.push_str(
                            "\n\n=== APPLY STATUS ===\n\
                             At least one planned edit has been applied. If the selected fix plan is complete, return done now.\n\
                             Load or save another file only when the selected fix plan explicitly requires another edit."
                        );
                    } else if applied_edit {
                        tool_actions_after_edit += 1;
                        if tool_actions_after_edit >= MAX_TOOL_ACTIONS_AFTER_EDIT {
                            final_result = LlmCallResult::RetryFailed;
                            break;
                        }
                    }
                }
                LlmCallResult::Done if !applied_edit => {
                    final_result = LlmCallResult::RetryFailed;
                    break;
                }
                _ => {
                    final_result = result;
                    break;
                }
            }
        }

        {
            let mut messages = self.messages.borrow_mut();
            messages.task_description = original_task_description;
            messages.context.clear();
        }

        final_result
    }

    pub fn completed_edits(&self) -> Vec<String> {
        self.completed_edits.borrow().clone()
    }

    pub fn run(&self, request: &str) -> LlmCallResult {
        const OK_CONFIRM_COUNT: usize = 2;

        let endpoint = self.provider.endpoint.to_string();
        let mut air = AIRequest::new(
            &self.provider.model,
            endpoint,
            &self.provider.api_key,
            self.provider.insecure,
            self.max_tokens,
            0.6,
        );

        let max_attempts = self.config.max_try_count.max_workflow_fail;
        let mut ok_count = 0;
        let mut res = self.analyze(&mut air, request);

        for attempt in 1..max_attempts {
            if !res.is_valid() {
                ok_count = 0;
            } else {
                ok_count += 1;
                if ok_count >= OK_CONFIRM_COUNT {
                    break;
                }
            }

            res = self.analyze(&mut air, request);

            if attempt + 1 == max_attempts {
                break;
            }
        }

        res
    }

    // called by self.workflow => see workflows
    pub fn analyze(&self, air: &mut AIRequest, request: &str) -> LlmCallResult {
        {
            let mut messages = self.messages.borrow_mut();
            messages.cut_to_depth();
            messages.faults = Some(format!("=== PROBLEM ===\n{}", request));
        }
        for _ in 0..self.config.max_try_count.max_tool_call_fail {
            let response = {
                let messages = self.messages.borrow();
                let json_messages = messages.to_json();
                if self.dump {
                    println!("### SEND");
                    println!(
                        "[process_tool_chain] {}",
                        serde_json::to_string_pretty(&json_messages)
                            .unwrap_or("failed to decode json".to_string())
                    );
                    println!("### END");
                }

                match self.request_with_504_retry(air, &json_messages.to_string()) {
                    AIRequestResult::Ok(val) => val,
                    err => return LlmCallResult::RequestError(Box::new(err)),
                }
            };

            if self.dump {
                println!("### RESPONSE");
                println!(
                    "{}",
                    serde_json::to_string_pretty(&response)
                        .unwrap_or("failed to decode json".to_string())
                );
            }

            let choices = response.get("choices").and_then(|v| v.get(0));

            if let Some(choice) = choices {
                /*
                                let tool_calls = choice.get("tool_calls");
                                if let Some(tc) = tool_calls {
                                    let result = self.handle_native_tool_calls(tc);
                                    if result.is_valid() {
                                        return result;
                                    }
                                    continue;
                                }
                */
                let content = choice
                    .get("message")
                    .and_then(|m| m.get("content"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                if self.dump {
                    println!("### CONTENT: {}", content);
                }

                if !content.is_empty() {
                    let result = self.handle_text_action(content);
                    if result.to_base().is_failed() {
                        return LlmCallResult::ToolResult(result);
                    }
                    if result.is_valid() {
                        if result.to_base().is_done() {
                            return LlmCallResult::Done;
                        }
                        return LlmCallResult::ToolResult(result);
                    }
                    continue;
                }
            }

            return LlmCallResult::RetryFailed;
        }
        LlmCallResult::RetryFailed
    }
    /*
        pub fn handle_native_tool_calls(&self, tool_calls: &Value) -> ToolBridgeResult {
            let mut rng = self.rng.borrow_mut();
            for call in tool_calls.as_array().unwrap_or(&vec![]) {
                let args = &call["function"]["arguments"];
                let real_id = call["id"].to_string();
                let result = execute_toolbridge_payload(&real_id, args.clone(), self.filter);
                let mut messages = self.messages.borrow_mut();

                if result.is_valid() {
                    if result.tooltype.is_save() {
                        messages.clear();
                        messages.files = Self::create_files_info(
                            &self.config, self.projdir, self.workspacedir,
                            messages.task_id, self.filter, &mut rng
                        );
                        return result;
                    }
                    if result.tooltype.is_note() {
                        messages.note = result.toolresult["content"].to_string();
                    }
                    messages.append(&real_id, AIMessageType::Tool, result.tooltype, result.toolresult);
                } else {
                    messages.append(&real_id, AIMessageType::Tool, result.tooltype, json!({
                        "role": "tool",
                        "tool_call_id": call["id"],
                        "content": format!("Error occurred: {}", result.valueerror.clone().expect("REASON"))
                    }));
                    return result;
                }
            }
            ToolBridgeResult::new_valid()
        }
    */
    pub fn handle_text_action(&self, content: &str) -> ToolOutput {
        let mut messages = self.messages.borrow_mut();
        let fake_id = messages.inc_messageid();
        // must not panic, just skip and retry
        let cleancode = strip_code_fences(&raw_fence_to_string(content));
        let json_result: Result<Value, serde_json::Error> = serde_json::from_str(&cleancode);

        let mut json = match json_result {
            Ok(v) => v,
            Err(e) => {
                // Preserve the model response before adding user-side error feedback.
                // Chat templates that require alternating roles would otherwise see
                // consecutive user messages on the retry.
                messages.append(
                    fake_id,
                    AIMessageType::Model,
                    AIToolType::Failed,
                    &cleancode,
                );
                eprintln!(
                    "[handle_text_action] JSON parse error: {}\n>>>>CODE:\n{}\n<<<<",
                    e, cleancode
                );
                messages.append(
                    fake_id, AIMessageType::Tool, AIToolType::Failed,
                    &format!("Error occurred: JSON parse error, this should contain a valid JSON block: {}\n>>>>CODE:\n{}\n<<<<", e, cleancode)
                );
                return ToolOutput::Failed(Failed::from_string(
                    format!("Error occurred: JSON parse error, this should contain a valid JSON block: {}\n>>>>CODE:\n{}\n<<<<", e, cleancode)
                ).execute());
            }
        };

        json["role"] = "assistant".into();
        if self.dump {
            println!("### CONTENT FOR TOOL: {}", cleancode);
        }

        let result = if json.get("action").and_then(Value::as_str) == Some("save_file_part")
            && json.get("original").and_then(Value::as_str)
                == json.get("content").and_then(Value::as_str)
        {
            let file = json
                .get("file")
                .and_then(Value::as_str)
                .map(Path::new)
                .unwrap_or(&self.projdir);
            ToolOutput::SaveFilePart(Err(SaveFilePartError::new(
                SaveFilePartErrorType::NoChange,
                file,
                "original and content are identical; if the fix plan is complete, use done",
            )))
        } else {
            execute_tool(&json, &self.projdir, self.filter)
        };

        messages.append(fake_id, AIMessageType::Model, result.to_base(), &cleancode);

        if result.is_valid() {
            if result.to_base().is_save() || result.to_base().is_done() {
                if result.to_base().is_save() {
                    Self::record_completed_edit(&mut messages, &json);
                    if let Some(edit) = Self::completed_edit_summary(&json) {
                        self.completed_edits.borrow_mut().push(edit);
                    }
                }
                //println!("TOOL: {}", result.to_msg_string(fake_id));
                messages.clear();

                let transient_source_files = self.transient_source_files.borrow();
                messages
                    .files
                    .retain(|file| !transient_source_files.contains(&file.path));
                drop(transient_source_files);
                self.transient_source_files.borrow_mut().clear();

                // TODO FIXME update only saved file
                if let Err(err) = messages.update() {
                    eprintln!("Failed to refresh file context: {err}");
                }
            } else {
                if result.to_base().is_failed() {
                    println!("TOOL: {}", result.to_msg_string(fake_id));
                }
                messages.append(
                    fake_id,
                    AIMessageType::Tool,
                    result.to_base(),
                    &result.to_msg_string(fake_id),
                );
            }
        } else {
            let original_mismatch = matches!(
                &result,
                ToolOutput::SaveFilePart(Err(err)) if err.is_original_mismatch()
            );
            let error = format!("Error occurred: {}", result.to_json(fake_id));
            messages.append(fake_id, AIMessageType::Tool, result.to_base(), &error);

            if original_mismatch {
                self.reload_mismatched_save_file(&mut messages, &json);
                messages.clear_history();
                messages.context.push_str(
                    "\n\n=== APPLY RECOVERY ===\n\
                     The previous save_file_part was not applied because its original block no longer matches the file.\n\
                     The file has been reloaded with its current contents. Use that current source for the next edit."
                );
            }
        }

        result
    }
}
