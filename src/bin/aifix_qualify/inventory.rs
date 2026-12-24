// SPDX-License-Identifier: Apache-2.0

use super::fixtures::Result;
use serde_json::json;
use std::{fs, io::Read, path::Path, process::Command};

pub fn execute(args: &[String], strict: bool) -> Result<()> {
    let [root] = args else {
        return Err("Usage: aifix_qualify <inventory|guard> REPOSITORY".into());
    };
    let root = Path::new(root);
    let output = Command::new("git")
        .current_dir(root)
        .args(["ls-files", "-z"])
        .output()?;
    if !output.status.success() {
        return Err("Could not read the Git tracked tree".into());
    }
    let names = std::str::from_utf8(&output.stdout)?;
    let mut interpreter_sources = Vec::new();
    let mut invocations = Vec::new();
    for file in names.split_terminator('\0') {
        let path = Path::new(file);
        let extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default();
        if matches!(extension, "py" | "pyw" | "pyi") {
            interpreter_sources.push(file);
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        let executable_text = matches!(
            extension,
            "rs" | "sh" | "bash" | "zsh" | "toml" | "yaml" | "yml" | "py"
        ) || matches!(
            name,
            "Justfile" | "Makefile" | "README.md" | "TODO.md" | "BACKLOG_AGENT_TASK.md"
        );
        let dependency_file = matches!(
            name,
            "pyproject.toml" | "Pipfile" | "Pipfile.lock" | "poetry.lock" | "uv.lock"
        ) || (name.starts_with("requirements") && extension == "txt");
        if dependency_file {
            invocations.push(json!({"path":file,"line":null,"kind":"dependency_manifest"}));
        }
        if !root.join(path).is_file() {
            if strict {
                return Err(format!("Missing tracked file {file}").into());
            }
            continue;
        }
        if !executable_text {
            let mut shebang = [0; 2];
            if fs::File::open(root.join(path))?.read(&mut shebang)? != 2 || shebang != *b"#!" {
                continue;
            }
        }
        let bytes = fs::read(root.join(path))?;
        let Ok(source) = std::str::from_utf8(&bytes) else {
            continue;
        };
        let mut rust_invocation = false;
        for (index, line) in source.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
            let rust_line = extension == "rs";
            let starts_rust_invocation = rust_line && rust_command(line);
            let report_line = !rust_line || rust_invocation || starts_rust_invocation;
            if report_line && invocation(line, extension) {
                invocations.push(json!({"path": file, "line": index + 1, "kind":"interpreter"}));
            }
            if rust_line {
                rust_invocation =
                    (starts_rust_invocation || rust_invocation) && !line.contains([')', ';']);
            }
        }
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "interpreter_sources": interpreter_sources, "interpreter_dependencies": invocations,
        }))?
    );
    if strict && (!interpreter_sources.is_empty() || !invocations.is_empty()) {
        Err("Tracked interpreter sources or active dependencies remain".into())
    } else {
        Ok(())
    }
}

fn rust_command(line: &str) -> bool {
    let mut quoted = false;
    let mut escaped = false;
    for (offset, character) in line.char_indices() {
        if quoted {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                quoted = false;
            }
        } else if character == '"' {
            quoted = true;
        } else if line[offset..].starts_with("//") {
            break;
        } else if ["Command::new(", ".args(", ".arg("]
            .iter()
            .any(|call| line[offset..].starts_with(call))
        {
            return true;
        }
    }
    false
}

fn invocation(line: &str, extension: &str) -> bool {
    let line = line.trim();
    if line.starts_with('#') && !line.starts_with("#!") || line.starts_with("//") {
        return false;
    }
    if extension == "md"
        && !line.starts_with("python")
        && !line.starts_with("pytest")
        && !line.starts_with("#!")
    {
        return false;
    }
    line.split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '-' | '.'))
        .any(|token| {
            let token = token.strip_suffix(".exe").unwrap_or(token);
            token == "pytest"
                || token == "pip"
                || token == "pip3"
                || token.strip_prefix("python").is_some_and(|version| {
                    version.is_empty()
                        || (version.starts_with(|c: char| c.is_ascii_digit())
                            && version.bytes().all(|c| c.is_ascii_digit() || c == b'.'))
                })
                || matches!(token, "actions" if line.contains("actions/setup-python"))
        })
}
