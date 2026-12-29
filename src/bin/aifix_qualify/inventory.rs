// SPDX-License-Identifier: Apache-2.0

use super::fixtures::Result;
use serde_json::json;
use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};

fn git_files(root: &Path, args: &[&str]) -> Result<BTreeSet<PathBuf>> {
    let output = Command::new("git").current_dir(root).args(args).output()?;
    if !output.status.success() {
        return Err("Could not read the Git working tree".into());
    }
    Ok(std::str::from_utf8(&output.stdout)?
        .split_terminator('\0')
        .map(PathBuf::from)
        .collect())
}

fn scoped_files(dir: &Path, files: &mut BTreeSet<PathBuf>) -> Result<()> {
    if !dir.is_dir() {
        return Err(format!("Missing explicit interpreter scan root {}", dir.display()).into());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_name() == ".git" {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            scoped_files(&entry.path(), files)?;
        } else if kind.is_file() {
            files.insert(entry.path());
        }
    }
    Ok(())
}

pub fn execute(args: &[String], strict: bool) -> Result<()> {
    let [root, scopes @ ..] = args else {
        return Err(
            "Usage: aifix_qualify <inventory|guard> REPOSITORY [--scope DIRECTORY]...".into(),
        );
    };
    let root = Path::new(root).canonicalize()?;
    let tracked = git_files(&root, &["ls-files", "-z"])?;
    let untracked = git_files(&root, &["ls-files", "-z", "--others", "--exclude-standard"])?;
    let mut files: BTreeSet<_> = tracked.union(&untracked).map(|p| root.join(p)).collect();
    let mut scan_roots = Vec::new();
    let mut scopes = scopes.iter();
    while let Some(flag) = scopes.next() {
        if flag != "--scope" {
            return Err("Expected --scope DIRECTORY".into());
        }
        let dir = Path::new(scopes.next().ok_or("Missing --scope directory")?).canonicalize()?;
        scoped_files(&dir, &mut files)?;
        scan_roots.push(dir);
    }
    let mut interpreter_sources = Vec::new();
    let mut interpreter_source_details = Vec::new();
    let mut invocations = Vec::new();
    for path in &files {
        let display = path.strip_prefix(&root).unwrap_or(path);
        let file = display.to_string_lossy();
        let ownership = if tracked.contains(display) {
            "tracked"
        } else if untracked.contains(display) {
            "untracked"
        } else {
            "explicit_scope"
        };
        let kind = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata.file_type(),
            Err(error) if !strict && error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(format!("{}: {error}", path.display()).into()),
        };
        if !kind.is_file() {
            continue;
        }
        let extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default();
        if matches!(extension, "py" | "pyw" | "pyi" | "ipynb" | "pyc" | "pyo") {
            interpreter_sources.push(file.clone());
            interpreter_source_details.push(json!({"path":file,"discovered_by":ownership}));
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        let executable_text =
            matches!(
                extension,
                "rs" | "sh"
                    | "bash"
                    | "zsh"
                    | "fish"
                    | "toml"
                    | "yaml"
                    | "yml"
                    | "py"
                    | "ps1"
                    | "cmd"
                    | "bat"
                    | "md"
            ) || matches!(name, "Justfile" | "justfile" | "Makefile" | "Dockerfile");
        let dependency_file = matches!(
            name,
            "pyproject.toml" | "Pipfile" | "Pipfile.lock" | "poetry.lock" | "uv.lock"
        ) || (name.starts_with("requirements") && extension == "txt");
        if dependency_file {
            invocations.push(json!({"path":file,"line":null,"kind":"dependency_manifest","discovered_by":ownership}));
        }
        if !executable_text {
            let mut shebang = [0; 2];
            if fs::File::open(path)?.read(&mut shebang)? != 2 || shebang != *b"#!" {
                continue;
            }
        }
        let bytes = fs::read(path)?;
        let Ok(source) = std::str::from_utf8(&bytes) else {
            continue;
        };
        let mut rust_invocation = false;
        let mut interpreter_aliases = BTreeSet::new();
        let mut fence = None;
        for (index, line) in source.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
            if extension == "md" && index != 0 && !markdown_command(line, &mut fence) {
                continue;
            }
            if extension == "md" && index == 0 && !line.starts_with("#!") {
                markdown_command(line, &mut fence);
                continue;
            }
            let rust_line = extension == "rs";
            if rust_line && let Some((name, value)) = rust_binding(line) {
                if value {
                    interpreter_aliases.insert(name);
                } else {
                    interpreter_aliases.remove(name);
                }
            }
            let starts_rust_invocation = rust_line && rust_command(line);
            let report_line = !rust_line || rust_invocation || starts_rust_invocation;
            if report_line
                && (invocation(line)
                    || (rust_line
                        && rust_arguments(line, starts_rust_invocation)
                            .any(|token| interpreter_aliases.contains(token))))
            {
                invocations.push(json!({"path": file, "line": index + 1, "kind":"interpreter","discovered_by":ownership}));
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
            "interpreter_source_details":interpreter_source_details,
            "explicit_roots":scan_roots, "files_considered":files.len(),
        }))?
    );
    if strict && (!interpreter_sources.is_empty() || !invocations.is_empty()) {
        Err("Interpreter sources or active dependencies remain in the scanned paths".into())
    } else {
        Ok(())
    }
}

fn rust_binding(line: &str) -> Option<(&str, bool)> {
    let binding = line.strip_prefix("let ")?;
    let binding = binding.strip_prefix("mut ").unwrap_or(binding);
    let (name, value) = binding.split_once('=')?;
    let name = name.trim().split(':').next()?.trim();
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return None;
    }
    let value = value.trim().strip_suffix(';')?.trim();
    let interpreter = value
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .is_some_and(|literal| !literal.contains([' ', '"', '\\']) && invocation(literal));
    Some((name, interpreter))
}

fn rust_arguments(line: &str, starts: bool) -> impl Iterator<Item = &str> {
    let tail = if starts {
        line.split_once('(').map_or("", |(_, tail)| tail)
    } else {
        line
    };
    tail.split("//")
        .next()
        .unwrap_or("")
        .split('"')
        .step_by(2)
        .flat_map(|part| part.split(|c: char| !c.is_ascii_alphanumeric() && c != '_'))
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

fn markdown_command(line: &str, fence: &mut Option<(u8, usize, bool)>) -> bool {
    let Some(mark @ (b'`' | b'~')) = line.as_bytes().first().copied() else {
        return fence.is_some_and(|(_, _, commands)| commands);
    };
    let count = line.bytes().take_while(|byte| *byte == mark).count();
    if let Some((open, length, commands)) = *fence {
        if mark == open && count >= length && line[count..].trim().is_empty() {
            *fence = None;
            return false;
        }
        return commands;
    }
    if count >= 3 {
        let language = line[count..].split_whitespace().next().unwrap_or("");
        let commands = matches!(
            language,
            "sh" | "bash"
                | "zsh"
                | "fish"
                | "shell"
                | "shell-session"
                | "console"
                | "powershell"
                | "pwsh"
                | "cmd"
                | "bat"
                | "make"
                | "just"
        );
        *fence = Some((mark, count, commands));
    }
    false
}

fn invocation(line: &str) -> bool {
    let line = line.trim();
    if line.starts_with('#') && !line.starts_with("#!") || line.starts_with("//") {
        return false;
    }
    line.split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '-' | '.'))
        .any(|token| {
            let token = token.strip_suffix(".exe").unwrap_or(token);
            token == "pytest"
                || token == "pip"
                || token == "pip3"
                || matches!(token, "pypy" | "pypy3" | "pipx" | "conda" | "virtualenv")
                || token.strip_prefix("python").is_some_and(|version| {
                    version.is_empty()
                        || (version.starts_with(|c: char| c.is_ascii_digit())
                            && version.bytes().all(|c| c.is_ascii_digit() || c == b'.'))
                })
                || matches!(token, "actions" if line.contains("actions/setup-python"))
        })
}
