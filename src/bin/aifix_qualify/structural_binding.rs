// SPDX-License-Identifier: Apache-2.0
use super::atomic_two_stage::{call, content, safe_label, transport};
use super::experiment_receipts::Receipts;
use super::fixtures::{Result, output_directory, read, sha, write};
use aiagents::workflows::chunked_transform::atomic_diagnostic::structural_binding::Menu;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    region: [usize; 2],
    question: Option<String>,
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [source, cases, output, mode, endpoint, model, seed, cap] = args else {
        return Err("Usage: structural-binding SOURCE CASES OUTPUT --port PORT|--replay DIR MODEL SEED OUTPUT_TOKENS".into());
    };
    let hash = sha(Path::new(source))?;
    let source = fs::read_to_string(source)?;
    let case_hash = sha(Path::new(cases))?;
    let mut trial: BTreeMap<String, Vec<Case>> = serde_json::from_value(read(Path::new(cases))?)?;
    let cases = trial
        .remove(&hash)
        .ok_or("No frozen cases for source digest")?;
    let output = output_directory(Path::new(output))?;
    let receipts = Receipts {
        output: &output,
        source: transport(mode, endpoint)?,
    };
    let (seed, cap) = (seed.parse()?, cap.parse()?);
    let mut reports = Vec::new();
    let mut ids = BTreeSet::new();
    let start = std::time::Instant::now();
    for case in cases {
        if !safe_label(&case.id) || !ids.insert(case.id.clone()) {
            return Err("Invalid or duplicate case ID".into());
        }
        let [a, b] = case.region;
        let menu = Menu::from_source(&source, a..b)?;
        let mut report = json!({"id":case.id,"menu":menu,"question":case.question});
        for (arm, offered) in [("control", false), ("candidate", true)] {
            let body = menu.request(&source, case.question.as_deref(), offered, model, seed, cap);
            let (choice, usage) = call(&receipts, &format!("{}-{arm}", case.id), body)?;
            let bound = content(&choice)
                .ok_or("Incomplete provider response".to_owned())
                .and_then(|raw| menu.bind(&source, raw, offered));
            report[arm] = json!({"call":usage});
            match bound {
                Ok(facts) => report[arm]["findings"] = facts,
                Err(error) => report[arm]["error"] = Value::String(error),
            }
        }
        write(&output.join(format!("{}-binding.json", case.id)), &report)?;
        reports.push(report);
    }
    write(
        &output.join("result.json"),
        &json!({"source_sha256":hash,"source_bytes":source.len(),"cases_sha256":case_hash,"model":model,"seed":seed,"output_tokens":cap,
      "origin":if mode=="--replay" {"exact_request_replay"} else {"live_loopback"},"elapsed_seconds":start.elapsed().as_secs_f64(),"cases":reports}),
    )
}
