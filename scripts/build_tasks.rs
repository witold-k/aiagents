// SPDX-License-Identifier: Apache-2.0

use std::io;
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};

fn status(command: &mut Command) -> io::Result<i32> {
    Ok(command.status()?.code().unwrap_or(1))
}

fn git(args: &[&str]) -> Command {
    let mut command = Command::new("git");
    command.args(args);
    command
}

fn git_output(args: &[&str]) -> io::Result<String> {
    let output = git(args).output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!("git {args:?} failed")));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().into())
}

fn stash_head() -> Option<String> {
    git_output(&["rev-parse", "-q", "--verify", "refs/stash"]).ok()
}

fn rebase_in_progress() -> io::Result<bool> {
    for name in ["rebase-merge", "rebase-apply"] {
        if PathBuf::from(git_output(&["rev-parse", "--git-path", name])?).exists() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn pull() -> io::Result<i32> {
    let branch = git_output(&["branch", "--show-current"])?;
    if branch.is_empty() {
        return Err(io::Error::other("Cannot pull on a detached HEAD"));
    }
    let mut stash = None;
    if !git_output(&["status", "--porcelain", "--untracked-files=no"])?.is_empty() {
        let before = stash_head();
        let result = status(&mut git(&["stash", "push"]))?;
        if result != 0 {
            return Ok(result);
        }
        stash = stash_head();
        if stash.is_none() || stash == before {
            return Err(io::Error::other("Stash was not created"));
        }
    }
    let mut result = status(&mut git(&[
        "pull", "--prune", "--rebase", "github", &branch,
    ]))?;
    if result != 0 && rebase_in_progress()? && status(&mut git(&["rebase", "--abort"]))? != 0 {
        return Err(io::Error::other("Rebase abort failed. Stash preserved."));
    }
    if let Some(stash) = stash {
        let apply = status(&mut git(&["stash", "apply", "--index", &stash]))?;
        if apply != 0 {
            eprintln!("Stash apply failed. Stash preserved.");
            if result == 0 {
                result = apply;
            }
        } else if stash_head().as_ref() == Some(&stash)
            && status(&mut git(&["stash", "drop", "stash@{0}"]))? != 0
        {
            eprintln!("Warning: stash drop failed");
        }
    }
    if result == 0 {
        result = status(&mut git(&["branch"]))?;
    }
    Ok(result)
}

fn capture_pane() {
    let Ok(mut capture) = Command::new("tmux")
        .args(["capture-pane", "-p", "-S", "-"])
        .stdout(Stdio::piped())
        .spawn()
    else {
        return;
    };
    if let Some(output) = capture.stdout.take() {
        let _ = Command::new("xclip")
            .args(["-selection", "clipboard"])
            .stdin(output)
            .status();
    }
    let _ = capture.wait();
}

fn build(release: bool) -> io::Result<i32> {
    let _ = Command::new("clear").status();
    let mut build = Command::new("cargo");
    build.arg("build");
    let mut test = Command::new("cargo");
    test.arg("test").env("RUST_BACKTRACE", "1");
    if release {
        build.arg("--release");
        test.arg("--release");
    }
    let mut lint = Command::new("cargo");
    lint.arg("clippy");
    for mut command in [git(&["branch"]), build, test, lint] {
        let result = status(&mut command);
        if !matches!(result, Ok(0)) {
            capture_pane();
            return result;
        }
    }
    Ok(0)
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let result = match args.as_slice() {
        [arg] if arg == "github_pull" => pull(),
        [arg] if arg == "build-debug" => build(false),
        [arg] if arg == "build-release" => build(true),
        [arg] if arg == "test" => status(Command::new("cargo").arg("test")),
        _ => Err(io::Error::other(
            "Usage: build-tasks <github_pull|build-debug|build-release|test>",
        )),
    };
    match result {
        Ok(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
