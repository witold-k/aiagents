// SPDX-License-Identifier: Apache-2.0

//! Execute independent, pre-Cargo Rust oracles against a frozen standalone batch.

use super::{
    batch_fingerprints::member,
    cargo_results::passed_tests,
    fixtures::{Result, output_directory, read, run, sha, write},
    historical_consumer::{AMIP, BMIP, Scopes, module, saved_scope_files},
    metrics::{entries, text},
};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

type Libraries = BTreeMap<String, PathBuf>;

fn add_scope(
    libraries: &mut Libraries,
    directory: &Path,
    scopes: &Scopes,
    alias: &str,
    selector: Option<&str>,
    kind: &str,
) -> Result<()> {
    libraries.insert(
        alias.into(),
        member(directory, module(scopes, selector, kind)?)?,
    );
    Ok(())
}

fn compile(command: &mut Command, log: &Path) -> Result<()> {
    let code = run(command, log)?;
    if code != 0 {
        return Err(format!("Rust oracle command exited {code}; see {}", log.display()).into());
    }
    Ok(())
}

fn suite(work: &Path, name: &str, oracle: &Path, libraries: &Libraries) -> Result<u64> {
    let output = output_directory(&work.join(name))?;
    let rustc = || {
        let mut command = Command::new("rustc");
        command.args(["--edition", "2024", "-D", "warnings"]);
        command
    };
    let mut test = rustc();
    test.arg("--test").arg(oracle);
    for (alias, source) in libraries {
        let rlib = output.join(format!("lib{alias}.rlib"));
        compile(
            rustc()
                .args(["--crate-name", alias, "--crate-type", "lib"])
                .arg(source)
                .arg("-o")
                .arg(&rlib),
            &output.join(format!("compile-{alias}.log")),
        )?;
        test.arg("--extern")
            .arg(format!("{alias}={}", rlib.display()));
    }
    let binary = output.join("oracle");
    compile(test.arg("-o").arg(&binary), &output.join("compile.log"))?;
    let log = output.join("results.log");
    compile(&mut Command::new(&binary), &log)?;
    passed_tests(&fs::read_to_string(log)?)
}

fn include_generated(
    work: &Path,
    oracle: &Path,
    placeholder: &str,
    real: &Path,
) -> Result<PathBuf> {
    let source = fs::read_to_string(oracle)?;
    let placeholder = format!("\"{placeholder}\"");
    if source.matches(&placeholder).count() != 1 {
        return Err("Archived include placeholder differs".into());
    }
    let adapted = work.join(oracle.file_name().ok_or("Oracle path has no filename")?);
    fs::write(&adapted, source.replace(&placeholder, &format!("{real:?}")))?;
    Ok(adapted)
}

fn success_pairs(source: &str) -> Result<Vec<(&str, &str, &str)>> {
    source
        .lines()
        .filter_map(|line| {
            let alias = line.strip_prefix("extern crate ")?.strip_suffix(';')?;
            let (prefix, selector) =
                alias.split_at(alias.trim_end_matches(|c: char| c.is_ascii_digit()).len());
            if selector.is_empty() {
                return None;
            }
            let kind = match prefix {
                "reply" => "application_success_response_codec",
                "encode" => "application_success_response",
                "request" => "application_request_codec",
                "request_encoder" => "application_request",
                _ => return Some(Err("Unknown archived success-pair role".into())),
            };
            Some(Ok((alias, selector, kind)))
        })
        .collect()
}

fn refers_to(source: &str, alias: &str) -> bool {
    source
        .match_indices(&format!("{alias}::"))
        .any(|(start, _)| {
            !source[..start]
                .bytes()
                .next_back()
                .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [archive, amip, bmip, out, expected] = args else {
        return Err("Usage: legacy-consumers ORACLES AMIP_BATCH BMIP_BATCH OUTPUT EXPECTED".into());
    };
    let expected: u64 = expected.parse()?;
    let archive = Path::new(archive).canonicalize()?;
    let amip = Path::new(amip).canonicalize()?;
    let bmip = Path::new(bmip).canonicalize()?;
    let work = output_directory(Path::new(out))?.canonicalize()?;
    let amip_scopes: Scopes = saved_scope_files(&amip)?.into_iter().collect();
    let bmip_scopes: Scopes = saved_scope_files(&bmip)?.into_iter().collect();
    let mut results = BTreeMap::new();
    for &(selector, alias, filename) in AMIP {
        let mut libs = Libraries::new();
        add_scope(
            &mut libs,
            &amip,
            &amip_scopes,
            alias,
            Some(selector),
            "text_frame_codec",
        )?;
        let name = format!("amip-{selector}");
        results.insert(
            name.clone(),
            suite(&work, &name, &member(&archive, filename)?, &libs)?,
        );
    }
    let oracle = member(&archive, "amip-original/amip-interval-acceptance.rs")?;
    let interval = member(&amip, module(&amip_scopes, Some("a"), "wire")?)?;
    let adapted = include_generated(&work, &oracle, "amip-interval-generated.rs", &interval)?;
    results.insert(
        "amip-interval".into(),
        suite(&work, "amip-interval", &adapted, &Libraries::new())?,
    );

    let active = bmip_scopes
        .values()
        .map(|name| {
            let path = member(&bmip, name)?;
            Ok((sha(&path)?, path))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    let metadata = read(&member(&archive, "bmip-original/verification.json")?)?;
    let recorded = entries(&metadata["artifacts_sha256"])
        .map(|(alias, digest)| Ok((alias.as_str(), text(digest)?)))
        .collect::<Result<BTreeMap<_, _>>>()?;
    let named_artifact = |alias: &str| -> Result<PathBuf> {
        recorded
            .get(alias)
            .and_then(|hash| active.get(*hash))
            .cloned()
            .ok_or_else(|| format!("Missing pinned Rust artifact {alias}").into())
    };
    for &name in BMIP {
        let folder = if name == "success-pairs" {
            "bmip-responses"
        } else {
            "bmip-original"
        };
        let mut oracle = member(&archive, &format!("{folder}/{name}.rs"))?;
        let mut libraries = Libraries::new();
        match name {
            "success-pairs" => {
                let source = fs::read_to_string(&oracle)?;
                for (alias, selector, kind) in success_pairs(&source)? {
                    add_scope(
                        &mut libraries,
                        &bmip,
                        &bmip_scopes,
                        alias,
                        Some(selector),
                        kind,
                    )?;
                }
            }
            "bmip-stream-frame-acceptance" | "bmip-stream-acceptance" => {
                let (alias, transport, request, kind) = if name == "bmip-stream-frame-acceptance" {
                    (
                        "bmip_stream_frame",
                        "escaped_stream_frame_codec",
                        "bmip_request_codec",
                        "application_request_codec",
                    )
                } else {
                    (
                        "bmip_stream",
                        "escaped_stream_envelope",
                        "bmip_request",
                        "application_request",
                    )
                };
                add_scope(&mut libraries, &bmip, &bmip_scopes, alias, None, transport)?;
                add_scope(
                    &mut libraries,
                    &bmip,
                    &bmip_scopes,
                    request,
                    Some("23"),
                    kind,
                )?;
            }
            _ => {
                let explicit = match name {
                    "bmip-request-acceptance" => {
                        oracle = include_generated(
                            &work,
                            &oracle,
                            "bmip-request-generated.rs",
                            &named_artifact("bmip_request")?,
                        )?;
                        None
                    }
                    "bmip-request-codec-acceptance" | "bmip-exhaustive-acceptance" => {
                        Some("bmip_request_codec")
                    }
                    "bmip-empty-request-acceptance" => Some("bmip_empty_request"),
                    "bmip-empty-request-codec-acceptance" => Some("bmip_empty_request_codec"),
                    "bmip-success-response-acceptance" => Some("bmip_success_response"),
                    _ => None,
                };
                let source = fs::read_to_string(&oracle)?;
                let aliases: BTreeSet<_> = recorded
                    .keys()
                    .copied()
                    .filter(|alias| {
                        refers_to(&source, alias)
                            || (name == "bmip-additional-requests"
                                && !alias.starts_with("bmip_")
                                && (alias.ends_with("_codec") || alias.ends_with("_enc")))
                    })
                    .chain(explicit)
                    .collect();
                for alias in aliases {
                    libraries.insert(alias.into(), named_artifact(alias)?);
                }
            }
        }
        results.insert(name.into(), suite(&work, name, &oracle, &libraries)?);
    }
    let passed: u64 = results.values().sum();
    if passed != expected {
        return Err(format!("Expected {expected} legacy consumer tests, observed {passed}").into());
    }
    write(
        &work.join("results.json"),
        &json!({"expected":expected,"passed":passed,"suites":results}),
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/legacy_consumers_test.rs"]
mod tests;
