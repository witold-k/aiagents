// SPDX-License-Identifier: Apache-2.0

use super::fixtures::{Result, write};
use serde::Serialize;
use serde_json::json;
use std::{fs, path::Path};

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
struct Tests {
    passed: u64,
    failed: u64,
    ignored: u64,
}

fn strip_color(line: &str) -> String {
    let mut plain = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' || chars.next_if_eq(&'[').is_none() {
            plain.push(c);
            continue;
        }
        for code in chars.by_ref() {
            if ('@'..='~').contains(&code) {
                break;
            }
        }
    }
    plain
}

fn count(value: &str, suffix: &str) -> Result<u64> {
    Ok(value
        .trim()
        .strip_suffix(suffix)
        .ok_or("Malformed test count")?
        .parse()?)
}

fn tests(log: &str) -> Result<Tests> {
    let mut totals = Tests::default();
    let mut suites = 0;
    for line in log.lines() {
        let line = strip_color(line);
        let Some(result) = line.trim_start().strip_prefix("test result: ") else {
            continue;
        };
        let (status, numbers) = result.split_once(". ").ok_or("Malformed test result")?;
        if status != "ok" {
            return Err(format!("Unsuccessful Cargo test suite: {status}").into());
        }
        let mut fields = numbers.split(';');
        let mut field = |suffix| -> Result<u64> {
            count(fields.next().ok_or("Incomplete test result")?, suffix)
        };
        let mut add = |total: &mut u64, suffix| -> Result<()> {
            *total = total
                .checked_add(field(suffix)?)
                .ok_or("Test count overflow")?;
            Ok(())
        };
        add(&mut totals.passed, " passed")?;
        add(&mut totals.failed, " failed")?;
        add(&mut totals.ignored, " ignored")?;
        suites += 1;
    }
    if suites == 0 || totals.passed == 0 || totals.failed != 0 {
        return Err("Test profile has no passing tests or reports failures".into());
    }
    Ok(totals)
}

pub(super) fn passed_tests(log: &str) -> Result<u64> {
    Ok(tests(log)?.passed)
}

fn coverage(trace: &str) -> Result<(u64, u64)> {
    let (mut hit, mut found) = (0_u64, 0_u64);
    let mut record = (None, None);
    for line in trace.lines() {
        if let Some(n) = line.strip_prefix("LH:") {
            if record.0.replace(n.parse::<u64>()?).is_some() {
                return Err("Repeated LH in LCOV record".into());
            }
        } else if let Some(n) = line.strip_prefix("LF:") {
            if record.1.replace(n.parse::<u64>()?).is_some() {
                return Err("Repeated LF in LCOV record".into());
            }
        } else if line == "end_of_record" {
            match record {
                (Some(covered), Some(total)) if covered <= total => {
                    hit = hit.checked_add(covered).ok_or("LCOV line count overflow")?;
                    found = found.checked_add(total).ok_or("LCOV line count overflow")?;
                }
                (None, None) => {}
                _ => return Err("Invalid LCOV line counts".into()),
            }
            record = (None, None);
        }
    }
    if found == 0 || record != (None, None) {
        return Err("LCOV has no complete line coverage totals".into());
    }
    Ok((hit, found))
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [debug, release, coverage_log, lcov, output] = args else {
        return Err("Usage: verify-cargo-results DEBUG RELEASE COVERAGE LCOV OUTPUT".into());
    };
    let load = |path| -> Result<Tests> {
        tests(&fs::read_to_string(path)?).map_err(|error| format!("{path}: {error}").into())
    };
    let debug = load(debug)?;
    let release = load(release)?;
    let instrumented = load(coverage_log)?;
    if debug != release || debug != instrumented {
        return Err("Test counts differ across debug, release and instrumented logs".into());
    }
    let (hit, found) = coverage(&fs::read_to_string(lcov)?)?;
    write(
        Path::new(output),
        &json!({
            "debug_release_coverage":{"debug":debug,"release":release,"coverage":instrumented},
            "coverage":{"covered_lines":hit,"instrumented_lines":found,"percent":100.0 * hit as f64 / found as f64},
        }),
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/cargo_results_test.rs"]
mod tests;
