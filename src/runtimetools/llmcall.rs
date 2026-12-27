// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use crate::agenttools::{
    aitooltype::AIToolType,
    all_tools::{ToolOutput, execute_tool},
    failed::*,
    load_file_by_symbol::LoadFileBySymbol,
    pathguard::can_read_resolved,
    save_file_replace_part::{SaveFilePartError, SaveFilePartErrorType},
};
use crate::aimessageid::AIMessageId;
use crate::config::AIProvider;
use crate::config::Config;
use crate::generated_tasks::Tasks;
use crate::runtimetools::aimessage::{AIMessageList, AIMessageListData, AIMessageType};
use crate::utils::{
    source_excerpt::source_excerpt,
    stringutils::{raw_fence_to_string, strip_code_fences},
};
use fsscanner::{
    fileentry::FileEntry, fsscanner_base::collect_files_all_filtered, pathfilter::Pathfilter,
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

#[cfg(all(test, unix))]
#[path = "../../tests/runtimetools/llmcall_source_context_test.rs"]
mod source_context_tests;

#[derive(Clone)]
pub struct LlmCall<'a> {
    config: &'a Config,
    provider: &'a AIProvider,
    projdir: PathBuf,
    filter: &'a Pathfilter,
    messages: RefCell<AIMessageList>,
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
            context: String::new(),
            files: Self::create_files_info(
                config,
                &projdir,
                workspacedir.as_deref(),
                filter,
                selected,
            ),
            focus: "".into(),
            faults: None,
        };
        if dump {
            println!(
                "## [LLM] PROJECT DIR: {}",
                normalize_path(&projdir).display()
            );
        }

        Self {
            config,
            provider,
            projdir: normalize_path(&projdir),
            filter,
            messages: RefCell::new(AIMessageList::new(data)),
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

    fn create_files_info(
        config: &Config,
        projdir: &Path,
        workspacedir: Option<&Path>,
        filter: &Pathfilter,
        selected: &[PathBuf],
    ) -> Vec<FileEntry> {
        let mut paths = vec![projdir.join("AGENTS.md")];
        if let Some(workspace) = workspacedir {
            paths.push(workspace.join("AGENTS.md"));
        }
        for path in selected {
            if !can_read_resolved(filter, path) {
                eprintln!(
                    "Selected input is unavailable or denied: {}",
                    path.display()
                );
                continue;
            }
            if path.is_file() {
                paths.push(path.clone());
                continue;
            }

            // Directory selection is explicit. Keep its discovery scoped to configured
            // project files and check access before loading any contents.
            let mut discovered = Vec::new();
            collect_files_all_filtered(path, filter, &mut discovered);
            discovered.retain(|file| {
                !file.starts_with(projdir.join("build"))
                    && !file.starts_with(projdir.join("target"))
                    && config
                        .scanfullfilter
                        .iter()
                        .any(|name| file.file_name().is_some_and(|part| part == name.as_str()))
                    && config
                        .scanendfilter
                        .iter()
                        .any(|suffix| file.to_string_lossy().ends_with(suffix))
            });
            discovered.sort();
            paths.extend(discovered);
        }

        let mut seen = std::collections::BTreeSet::new();
        paths
            .into_iter()
            .filter_map(|path| {
                if !can_read_resolved(filter, &path) {
                    return None;
                }
                let path = path.canonicalize().ok()?;
                if !path.is_file() || !seen.insert(path.clone()) {
                    return None;
                }
                match FileEntry::from_path(&path) {
                    Ok(entry) => Some(entry),
                    Err(error) => {
                        eprintln!(
                            "Failed to load initial file context {}: {error}",
                            path.display()
                        );
                        None
                    }
                }
            })
            .collect()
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

    fn reload_mismatched_save_file(&self, messages: &mut AIMessageList, json: &Value) -> bool {
        let Some(file) = json.get("file").and_then(Value::as_str) else {
            return false;
        };

        let file = Path::new(file);
        let resolved = if file.is_absolute() {
            file.to_path_buf()
        } else {
            self.projdir.join(file)
        };
        let path = normalize_path(&resolved);
        if !can_read_resolved(self.filter, &path) {
            messages.files.retain(|entry| entry.path != path);
            return false;
        }
        let Ok(path) = path.canonicalize() else {
            return false;
        };
        let Some(entry) = messages.files.iter_mut().find(|entry| entry.path == path) else {
            return false;
        };

        if let Err(err) = entry.load() {
            eprintln!("Failed to reload file after original mismatch: {err}");
            messages.files.retain(|entry| entry.path != path);
            return false;
        }
        true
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

    /// Use exact locations from compiler output without walking the repository.
    pub(crate) fn diagnostic_source_excerpts(
        &self,
        diagnostic: &str,
        max_files: usize,
    ) -> (String, usize) {
        let mut paths = Vec::new();
        let mut output = String::new();
        for line in diagnostic.lines() {
            let line = line.trim();
            let line = ["--> ", "::: ", "[ERROR] ", "[WARNING] "]
                .iter()
                .find_map(|prefix| line.strip_prefix(prefix))
                .unwrap_or(line);
            // Accept path:line:column and Maven's path:[line,column] formats.
            let Some((file, row)) = line.match_indices(':').find_map(|(offset, _)| {
                let row = line[offset + 1..]
                    .trim_start_matches('[')
                    .split([':', ',', ']'])
                    .next()?
                    .parse::<usize>()
                    .ok()?;
                Some((&line[..offset], row.checked_sub(1)?))
            }) else {
                continue;
            };
            let path = self.projdir.join(file);
            if !can_read_resolved(self.filter, &path) {
                continue;
            }
            let Ok(path) = path.canonicalize() else {
                continue;
            };
            if !path.is_file() || paths.contains(&path) {
                continue;
            }
            if paths.len() == max_files {
                output.push_str("Additional diagnostic source locations omitted. Use a file tool to inspect them.\n");
                break;
            }
            let display = path.strip_prefix(&self.projdir).unwrap_or(&path);
            match fs::read_to_string(&path) {
                Ok(source) => output.push_str(&source_excerpt(display, &source, row)),
                Err(error) => output.push_str(&format!(
                    "Cannot read diagnostic source {}: {error}\n",
                    display.display()
                )),
            }
            paths.push(path);
        }
        (output, paths.len())
    }

    pub(crate) fn symbol_source_context(&self, symbol: &str, max_excerpts: usize) -> String {
        let query = serde_json::json!({"symbol": symbol});
        match LoadFileBySymbol::from_json(&self.projdir, self.filter, &query)
            .and_then(|lookup| lookup.execute_with_excerpt_limit(max_excerpts))
        {
            Ok(result) => result.data,
            Err(error) => error.to_string(),
        }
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
                messages.files.clear();
            }
            messages.context = context.to_string();
            messages.note.clear();
            messages.focus.clear();

            if self.dump && keep_source_context {
                println!(
                    "## [LLM] ANALYZE SOURCE CONTEXT: {} files",
                    messages.files.len()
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

    pub fn run_fix_step(&self, request: &str) -> LlmCallResult {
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
            let result = self.analyze(&mut air, if applied_edit { "" } else { request });

            match &result {
                LlmCallResult::ToolResult(tool_result)
                    if tool_result.to_base().is_load()
                        || tool_result.to_base().is_save()
                        || tool_result.to_base() == AIToolType::ListDir =>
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

                // TODO FIXME update only saved file
                if let Err(err) = messages.update(self.filter) {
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
                let refreshed = self.reload_mismatched_save_file(&mut messages, &json);
                messages.clear_history();
                messages.context.push_str(
                    "\n\n=== APPLY RECOVERY ===\n\
                     The previous save_file_part failed because its original block no longer matches the file.\n",
                );
                messages.context.push_str(if refreshed {
                    "The attached file was refreshed. Use its current source for the next edit."
                } else {
                    "Reload the target with load_file_part or load_file before retrying the edit."
                });
            }
        }

        result
    }
}
