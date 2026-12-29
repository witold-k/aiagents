// SPDX-License-Identifier: Apache-2.0

use super::fixtures::Result;
use serde_json::json;
use std::{
    env,
    ffi::{OsStr, OsString},
    fs::OpenOptions,
    io::Write,
    process::Command,
    time::Instant,
};

fn variable(key: &str) -> Result<OsString> {
    env::var_os(key)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("Missing {key} for tool timing").into())
}

pub(super) fn execute(arguments: impl Iterator<Item = OsString>) -> Result<u8> {
    let args: Vec<_> = arguments.collect();
    let [tool, forwarded @ ..] = args.as_slice() else {
        return Err("Usage: time-tool cargo|rustc|rustfmt [ARGS...]".into());
    };
    let (name, executable) = match tool.to_str() {
        Some("cargo") => ("cargo", "QUAL_REAL_CARGO"),
        Some("rustc") => ("rustc", "QUAL_REAL_RUSTC"),
        Some("rustfmt") => ("rustfmt", "QUAL_REAL_RUSTFMT"),
        _ => return Err("Unsupported timing tool alias".into()),
    };
    let operation = if name == "cargo" {
        forwarded
            .first()
            .ok_or("Missing Cargo operation")?
            .to_string_lossy()
    } else {
        OsStr::new(name).to_string_lossy()
    };
    let program = variable(executable)?;
    let path = variable("QUAL_REAL_PATH")?;
    let logfile = variable("QUAL_TOOL_LOG")?;
    let start = Instant::now();
    let status = Command::new(program)
        .args(forwarded)
        .env("PATH", path)
        .status()?;
    let seconds = (start.elapsed().as_secs_f64() * 1_000_000.0).round() / 1_000_000.0;
    let code = status
        .code()
        .or_else(|| {
            #[cfg(unix)]
            {
                use std::os::unix::process::ExitStatusExt;
                status.signal().map(|signal| -signal)
            }
            #[cfg(not(unix))]
            None
        })
        .ok_or("Missing child exit status")?;
    let mut line = serde_json::to_vec(&json!({
        "tool":name,"operation":operation,"seconds":seconds,"exit":code,
    }))?;
    line.push(b'\n');
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(logfile)?
        .write_all(&line)?;
    Ok(code.rem_euclid(256) as u8)
}
