// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use crate::agenttools::aitooltype::{ResultToJson, ResultToString, Validatable};
use crate::agenttools::pathguard::can_read_resolved;
use crate::aimessageid::AIMessageId;
use crate::utils::source_excerpt::source_excerpt;
use fsscanner::pathfilter::Pathfilter;
use serde_json::{Value, json};
use std::fmt;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use symbol_to_source_resolver::Backend;

#[derive(Debug)]
pub struct LoadFileBySymbol<'a> {
    project_dir: PathBuf,
    filter: &'a Pathfilter,
    symbol: String,
}

#[derive(Debug, Clone)]
pub struct LoadFileBySymbolError(String);

#[derive(Debug, Clone)]
pub struct LoadFileBySymbolResult {
    pub data: String,
}

impl<'a> LoadFileBySymbol<'a> {
    pub fn from_json(
        projroot: &Path,
        filter: &'a Pathfilter,
        payload: &Value,
    ) -> Result<Self, LoadFileBySymbolError> {
        let symbol = payload
            .get("symbol")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 256)
            .ok_or_else(|| {
                LoadFileBySymbolError("expected a non-empty 'symbol' of at most 256 bytes".into())
            })?;

        Ok(Self {
            project_dir: projroot.to_path_buf(),
            filter,
            symbol: symbol.to_string(),
        })
    }

    pub fn resolve_paths(&self) -> Result<Vec<PathBuf>, LoadFileBySymbolError> {
        let backend = match (
            self.project_dir.join("Cargo.toml").exists(),
            self.project_dir.join("pom.xml").exists(),
            self.project_dir.join("compile_commands.json").exists(),
            self.project_dir.join("build/compile_commands.json").exists(),
        ) {
            (true, _, _, _) => Backend::CargoRust,
            (_, true, _, _) => Backend::MavenJava,
            (_, _, true, _) | (_, _, _, true) => Backend::CompileCommandsClang,
            _ => return Err(LoadFileBySymbolError(
                "no supported symbol resolver backend (Cargo.toml, pom.xml or compile_commands.json)".into()
            )),
        };

        // The resolver returns candidate file paths; it does not provide line ranges.
        // Access is checked before reading, including symlink resolution.
        let candidates = match backend {
            Backend::CargoRust => {
                symbol_to_source_resolver::cargo_rust::CargoRustResolver::new(&self.project_dir)
                    .map_err(|err| LoadFileBySymbolError(err.to_string()))?
                    .resolve_files(&self.symbol)
                    .map_err(|err| LoadFileBySymbolError(err.to_string()))?
            }
            Backend::MavenJava => {
                symbol_to_source_resolver::maven_java::MavenJavaResolver::new(&self.project_dir)
                    .map_err(|err| LoadFileBySymbolError(err.to_string()))?
                    .resolve_files(&self.symbol)
                    .map_err(|err| LoadFileBySymbolError(err.to_string()))?
            }
            Backend::CompileCommandsClang => {
                symbol_to_source_resolver::compile_commands_clang::CompileCommandsClangResolver::new(if self.project_dir.join("compile_commands.json").exists() {
                    self.project_dir.join("compile_commands.json")
                } else {
                    self.project_dir.join("build/compile_commands.json")
                })
                    .map_err(|err| LoadFileBySymbolError(err.to_string()))?
                    .resolve_files(&self.symbol)
            }
        };
        let mut readable = std::collections::BTreeSet::new();
        for path in candidates {
            if !self.filter.contains(&path) {
                continue;
            }
            let path = path
                .canonicalize()
                .map_err(|err| LoadFileBySymbolError(format!("{}: {err}", path.display())))?;
            if can_read_resolved(self.filter, &path) {
                readable.insert(path);
            }
        }
        Ok(readable.into_iter().collect())
    }

    pub fn execute(&self) -> Result<LoadFileBySymbolResult, LoadFileBySymbolError> {
        self.execute_with_excerpt_limit(2)
    }

    pub(crate) fn execute_with_excerpt_limit(
        &self,
        max_excerpts: usize,
    ) -> Result<LoadFileBySymbolResult, LoadFileBySymbolError> {
        const MAX_CANDIDATES: usize = 8;
        let paths = self.resolve_paths()?;
        if paths.is_empty() {
            return Ok(LoadFileBySymbolResult {
                data: format!(
                    "No readable source files found for symbol '{}'",
                    self.symbol
                ),
            });
        }

        let count = paths.len();
        let mut content = format!(
            "{count} candidate source file(s). Verify the relevant declaration before editing.\n"
        );
        if count > 1 {
            content.push_str("Multiple candidates may be distinct declarations or separate parts of one declaration.\n");
        }
        let name = self
            .symbol
            .rsplit([':', '.'])
            .next()
            .unwrap_or(&self.symbol);
        for path in paths.iter().take(MAX_CANDIDATES) {
            let display = path.strip_prefix(&self.project_dir).unwrap_or(path);
            if count > max_excerpts {
                let _ = writeln!(content, "{}", display.display());
                continue;
            }
            match std::fs::read_to_string(path) {
                Ok(source) => {
                    // This is a text anchor for the excerpt, not a resolver location.
                    let center = source
                        .lines()
                        .position(|line| {
                            line.split(|c: char| !c.is_alphanumeric() && c != '_')
                                .any(|word| word == name)
                        })
                        .unwrap_or(0);
                    content.push_str(&source_excerpt(display, &source, center));
                }
                Err(error) => {
                    let _ = writeln!(
                        content,
                        "Cannot read candidate {}: {error}",
                        display.display()
                    );
                }
            }
        }
        if count > MAX_CANDIDATES {
            let _ = writeln!(
                content,
                "Candidate list truncated to {MAX_CANDIDATES} paths."
            );
        }
        if count > max_excerpts {
            content.push_str("Refine with a qualified symbol or inspect a named candidate with load_file_part.\n");
        }
        Ok(LoadFileBySymbolResult { data: content })
    }
}

impl fmt::Display for LoadFileBySymbolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[load_file_by_symbol] ERROR: {}", self.0)
    }
}
impl std::error::Error for LoadFileBySymbolError {}

impl ResultToJson for Result<LoadFileBySymbolResult, LoadFileBySymbolError> {
    fn to_json(&self, msg_id: AIMessageId) -> Value {
        let data = match self {
            Ok(result) => result.data.clone(),
            Err(err) => err.to_string(),
        };
        json!({"role":"tool", "tool_call_id":msg_id, "content":data})
    }
}
impl ResultToString for Result<LoadFileBySymbolResult, LoadFileBySymbolError> {
    fn to_msg_string(&self, msg_id: AIMessageId) -> String {
        match self {
            Ok(result) => format!("{}: {}", msg_id, result.data),
            Err(err) => err.to_string(),
        }
    }
}
impl Validatable for Result<LoadFileBySymbolResult, LoadFileBySymbolError> {
    fn is_valid(&self) -> bool {
        self.is_ok()
    }
}
