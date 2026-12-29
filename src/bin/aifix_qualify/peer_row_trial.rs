// SPDX-License-Identifier: Apache-2.0

//! Replay the actual catalogue verifier's request against paired local model
//! inputs. Only the neighboring-row list differs within a live pair.
use super::{
    atomic_two_stage::{call, content, safe_label, transport},
    experiment_receipts::Receipts,
    fixtures::{Result, output_directory, read, sha, write},
    metrics::{sha_bytes, text},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path};

#[derive(Deserialize)]
struct Cases {
    source_sha256: String,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
struct Case {
    id: String,
    turn: usize,
    row: [usize; 2],
    proposed: String,
    operative: bool,
}

fn selected_only(body: &Value, case: &Case, source: &str) -> Result<Option<Value>> {
    let input = text(&body["messages"][0]["content"])?;
    let (question, raw) = input
        .split_once("\n=== CONTEXT ===\n")
        .ok_or("Missing verifier boundary")?;
    let mut context: Value = serde_json::from_str(raw)?;
    let [start, end] = case.row;
    let original = source.get(start..end).ok_or("Invalid frozen row")?;
    if !question.starts_with("Independently verify the proposed case-sensitive message name")
        || context["selected_row_span"] != json!({"start":start,"end":end})
        || context["proposed_name"] != case.proposed
        || !original.contains(text(&context["candidate_cell"])?)
    {
        return Err("Archived request differs from the frozen source/verifier input".into());
    }
    let serialized = serde_json::to_string(&context)?;
    let ending = raw
        .strip_prefix(&serialized)
        .filter(|tail| tail.trim().is_empty())
        .ok_or("Cannot change the neighboring rows without reformatting the original request")?;
    let neighbors = context["neighboring_rows_for_context"]
        .as_array_mut()
        .ok_or("Missing original neighboring rows")?;
    if neighbors.is_empty() {
        return Ok(None);
    }
    neighbors.clear();
    let mut changed = body.clone();
    changed["messages"][0]["content"] =
        json!(format!("{question}\n=== CONTEXT ===\n{context}{ending}"));
    Ok(Some(changed))
}

fn verdict(choice: &Value, case: &Case) -> Value {
    let parsed = content(choice).and_then(|s| serde_json::from_str::<Value>(s).ok());
    let expected = if case.operative {
        json!({"role":"operative_row","name":case.proposed})
    } else {
        json!({"role":"other"})
    };
    json!({"expected":expected,"actual":parsed,"matched":parsed.as_ref()==Some(&expected)})
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [source, archive, cases, out, mode, endpoint] = args else {
        return Err(
            "Usage: peer-row-trial SOURCE RECEIPTS CASES OUTPUT --port PORT|--replay DIR".into(),
        );
    };
    let source = Path::new(source);
    let freeze = Path::new(cases);
    let cases: Cases = serde_json::from_value(read(freeze)?)?;
    if sha(source)? != cases.source_sha256 {
        return Err("Source differs from frozen catalogue reference".into());
    }
    let original = fs::read_to_string(source)?;
    let mut ids = BTreeSet::new();
    let mut examples = Vec::new();
    for case in &cases.cases {
        if !safe_label(&case.id) || !ids.insert(&case.id) || case.turn == 0 {
            return Err("Invalid or duplicate catalogue trial case".into());
        }
        let request = read(&Path::new(archive).join(format!("{:05}.request.json", case.turn)))?;
        let changed = selected_only(&request, case, &original)?;
        let reply = read(&Path::new(archive).join(format!("{:05}.reply.json", case.turn)))?;
        examples.push((case, request, changed, verdict(&reply["choices"][0], case)));
    }
    let output = output_directory(Path::new(out))?;
    let receipts = Receipts {
        output: &output,
        source: transport(mode, endpoint)?,
    };
    let mut results = Vec::new();
    for (case, control, changed, archived) in examples {
        let mut arms = Vec::new();
        for (arm, body) in [("control", Some(control)), ("selected_row", changed)] {
            if let Some(mut body) = body {
                body["seed"] = json!(1);
                let hash = sha_bytes(&serde_json::to_vec(&body)?)?;
                let (choice, details) = call(&receipts, &format!("{}-{arm}", case.id), body)?;
                arms.push(json!({"arm":arm,"input_before_cache_setting_sha256":hash,"grade":verdict(&choice,case),"call":details}));
            } else {
                arms.push(
                    json!({"arm":arm,"shares_control_request":true,"grade":arms[0]["grade"]}),
                );
            }
        }
        results.push(
            json!({"id":case.id,"turn":case.turn,"row":case.row,"archived":archived,"arms":arms}),
        );
    }
    write(
        &output.join("result.json"),
        &json!({"source_sha256":cases.source_sha256,"freeze_sha256":sha(freeze)?,"cases":results}),
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/peer_row_trial_test.rs"]
mod tests;
