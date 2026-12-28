// SPDX-License-Identifier: Apache-2.0

use super::experiment_receipts::{ReceiptSource, Receipts};
use super::fixtures::{Result, output_directory, read, sha, write};
use aiagents::workflows::chunked_transform::atomic_diagnostic::{
    self as atomic, Region, two_stage,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{fs, ops::Range, path::Path};

#[derive(Deserialize)]
struct Experiment {
    inputs: Vec<Input>,
}

#[derive(Deserialize)]
struct Input {
    source_sha256: String,
    windows: Vec<Window>,
}

#[derive(Deserialize)]
struct Window {
    id: String,
    source: Range<usize>,
    #[serde(default)]
    held_out: bool,
}

pub(super) fn call(
    receipts: &Receipts<'_>,
    label: &str,
    mut body: Value,
) -> Result<(Value, Value)> {
    // Both arms and their repeated held-out runs use cold prompt processing.
    // This is a new matched profile, independent of the historical profile.
    body["cache_prompt"] = json!(false);
    let request_bytes = serde_json::to_vec(&body)?.len();
    let (response, receipt) = receipts.request(label, "/v1/chat/completions", &body)?;
    let choice = &response["choices"][0];
    let details = json!({
        "usage": response["usage"], "timings": response["timings"], "finish_reason": choice["finish_reason"],
        "request_bytes": request_bytes, "receipt": receipt,
    });
    Ok((choice.clone(), details))
}

pub(super) fn content(choice: &Value) -> Option<&str> {
    (choice["finish_reason"] == "stop")
        .then(|| choice["message"]["content"].as_str())
        .flatten()
}

pub(super) fn transport<'a>(mode: &str, endpoint: &'a str) -> Result<ReceiptSource<'a>> {
    match mode {
        "--port" => Ok(ReceiptSource::Loopback(endpoint.parse()?)),
        "--replay" => Ok(ReceiptSource::Archive(Path::new(endpoint))),
        _ => Err("Expected --port PORT or --replay DIR".into()),
    }
}

pub(super) fn safe_label(label: &str) -> bool {
    !label.is_empty()
        && label
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let (args, scope_review) = match args {
        [args @ .., flag, archive] if flag == "--scope-review-from" => {
            (args, Some(Path::new(archive)))
        }
        _ => (args, None),
    };
    let [
        source_path,
        windows,
        output,
        phase,
        mode,
        endpoint,
        model,
        seed,
        cap,
    ] = args
    else {
        return Err("Usage: atomic-two-stage SOURCE WINDOWS OUTPUT primary|held-out --port PORT|--replay DIR MODEL SEED OUTPUT_TOKENS [--scope-review-from ARCHIVE]".into());
    };
    let phase = match phase.as_str() {
        "primary" => false,
        "held-out" => true,
        _ => return Err("Expected primary or held-out".into()),
    };
    let transport = transport(mode, endpoint)?;
    let source_path = Path::new(source_path);
    let source = fs::read_to_string(source_path)?;
    let source_hash = sha(source_path)?;
    let windows = Path::new(windows);
    let experiment: Experiment = serde_json::from_value(read(windows)?)?;
    let input = experiment
        .inputs
        .into_iter()
        .find(|input| input.source_sha256 == source_hash)
        .ok_or("Source SHA-256 does not match the frozen experiment")?;
    let windows_hash = sha(windows)?;
    let windows: Vec<_> = input
        .windows
        .into_iter()
        .filter(|window| window.held_out == phase)
        .collect();
    if windows.is_empty() {
        return Err("No frozen windows for this phase".into());
    }
    let mut ids = std::collections::BTreeSet::new();
    for window in &windows {
        if !safe_label(&window.id)
            || !ids.insert(&window.id)
            || source
                .get(window.source.clone())
                .is_none_or(|slice| slice.is_empty() || slice.len() > 4096)
        {
            return Err("Invalid, duplicate or unbounded experiment window".into());
        }
    }
    let profile = (seed.parse()?, cap.parse()?);
    let plan = atomic::plan(&source, 4096, atomic::Layout::Blocks)?;
    let output = output_directory(Path::new(output))?;
    let receipts = Receipts {
        output: &output,
        source: transport,
    };
    let discovery = Receipts {
        output: &output,
        source: scope_review.map_or(transport, ReceiptSource::Archive),
    };
    let experiment_start = std::time::Instant::now();
    let mut reports = Vec::new();
    for window in windows {
        let region = Region {
            source: window.source,
            context: Vec::new(),
        };
        let bridges = atomic::citation_bridges(&source, &plan, &region);
        let (control, control_details) = call(
            &discovery,
            &format!("{}-control", window.id),
            atomic::adjacent_citation_request(&source, &region, model, profile.0, profile.1),
        )?;
        let (candidate, interpretation_details) = call(
            &discovery,
            &format!("{}-interpretation", window.id),
            two_stage::interpretation_request(&source, &region, model, profile),
        )?;
        let mut report = json!({
            "id": window.id, "source": region.source, "source_bytes": region.source.len(),
            "control": control_details, "interpretation": interpretation_details
        });
        let discovery_origin = if scope_review.is_some() || mode == "--replay" {
            "exact_request_replay"
        } else {
            "live_loopback"
        };
        report["control"]["origin"] = json!(discovery_origin);
        report["interpretation"]["origin"] = json!(discovery_origin);
        if let Some(reply) = content(&control) {
            match atomic::stage_adjacent_citations(&source, &region, reply, &bridges) {
                Ok(attempts) => report["control"]["attempts"] = json!(attempts),
                Err(error) => report["control"]["response_error"] = json!(error.to_string()),
            }
        }
        if let Some(reply) = content(&candidate) {
            match two_stage::bind(&source, &region, &bridges, reply) {
                Ok(bound) => {
                    if let Some(review_request) =
                        bound.review_request(model, profile, scope_review.is_some())
                    {
                        let (review, review_details) =
                            call(&receipts, &format!("{}-review", window.id), review_request)?;
                        report["review"] = review_details;
                        report["review"]["origin"] = json!(if mode == "--replay" {
                            "exact_request_replay"
                        } else {
                            "live_loopback"
                        });
                        if let Some(reply) = content(&review) {
                            match bound.stage_review(reply) {
                                Ok(attempts) => report["review"]["attempts"] = json!(attempts),
                                Err(error) => {
                                    report["review"]["response_error"] = json!(error.to_string())
                                }
                            }
                        }
                    }
                    report["interpretation"]["binding"] = json!(bound);
                }
                Err(error) => report["interpretation"]["response_error"] = json!(error.to_string()),
            }
        }
        write(&output.join(format!("{}-window.json", window.id)), &report)?;
        reports.push(report);
    }
    write(
        &output.join("result.json"),
        &json!({
            "source_sha256": source_hash, "source_bytes": source.len(), "windows_sha256": windows_hash,
            "origin": if mode == "--replay" { "exact_request_replay" } else { "live_loopback" },
        "scope_review_ablation": scope_review.is_some(),
            "model": model, "seed": profile.0, "output_tokens": profile.1, "cache_prompt": false,
            "elapsed_seconds": experiment_start.elapsed().as_secs_f64(), "windows": reports
        }),
    )
}
