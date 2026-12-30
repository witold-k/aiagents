// SPDX-License-Identifier: Apache-2.0

//! Compare ordinary live traces by ordinal, preserving the acquisition boundary
//! where either the submitted request or the model's completion first differs.

use super::{
    field_history::master_folder,
    fixtures::{Result, document, inventory, output_directory, read, sha, write},
    metrics::{integer, sha_bytes},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

fn comparable_choice(reply: &Value) -> Result<Value> {
    let choices = reply["choices"].as_array().ok_or("Missing model choices")?;
    if choices.len() != 1 || !choices[0]["message"]["content"].is_string() {
        return Err("Expected one completed model reply".into());
    }
    Ok(json!({"finish_reason":choices[0]["finish_reason"],"message":choices[0]["message"]}))
}

fn parsed_choice(choice: &Value) -> Value {
    let mut interpreted = choice.clone();
    if let Some(text) = choice["message"]["content"].as_str()
        && let Ok(value) = serde_json::from_str::<Value>(text)
    {
        interpreted["message"]["content"] = value;
    }
    interpreted
}

fn receipt_path(path: &Path, turn: u64, suffix: &str) -> PathBuf {
    path.join("receipts")
        .join(format!("{turn:05}.{suffix}.json"))
}

fn load_run(path: &Path) -> Result<Value> {
    let result = read(&path.join("results.json"))?;
    if result["child_exit"] != 0
        || result["http_failures"] != 0
        || result["source_copy_equal"] != true
        || result["source_sha256"] != sha(&document(&path.join("document"))?)?
    {
        return Err("Incomplete ordinary recording or different source copy".into());
    }
    let count = integer(&result["requests"])?;
    if count == 0 {
        return Err("Expected actual model calls".into());
    }
    let mut requests = 0;
    for entry in std::fs::read_dir(path.join("receipts"))? {
        let entry = entry?;
        let name = entry.file_name();
        if let Some(number) = name.to_str().and_then(|n| n.strip_suffix(".request.json")) {
            let turn = number.parse::<u64>()?;
            if !(1..=count).contains(&turn) || number != format!("{turn:05}") {
                return Err("Unexpected receipt number".into());
            }
            requests += 1;
        }
    }
    if requests != count {
        return Err("Recording is missing expected requests".into());
    }
    Ok(result)
}

fn difference(turn: u64, left: &Value, right: &Value) -> Result<Value> {
    Ok(
        json!({"turn":turn,"control_sha256":sha_bytes(&serde_json::to_vec(left)?)?,
        "candidate_sha256":sha_bytes(&serde_json::to_vec(right)?)?}),
    )
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [control, candidate, out] = args else {
        return Err("Usage: compare-recordings CONTROL CANDIDATE OUTPUT".into());
    };
    let (a, b) = (Path::new(control), Path::new(candidate));
    let (base, new) = (load_run(a)?, load_run(b)?);
    for key in [
        "source_sha256",
        "model",
        "cache_identity",
        "mode",
        "starting_input_hashes",
    ] {
        if base[key] != new[key] {
            return Err(format!("Ordinary recordings differ in {key}").into());
        }
    }
    let (n, m) = (integer(&base["requests"])?, integer(&new["requests"])?);
    let mut same_requests = 0;
    let mut same_choices = 0;
    let mut same_request_bytes = 0;
    let mut same_full_choices = 0;
    let mut candidate_temperatures = BTreeMap::<String, usize>::new();
    let mut same_parsed_choices = 0;
    let mut answer_changed_on_same_request = 0;
    let mut request = None;
    let mut answer = None;
    for turn in 1..=n.max(m) {
        let load = |path, count| -> Result<_> {
            if turn > count {
                return Ok((Vec::new(), Value::Null, Value::Null, Value::Null));
            }
            let bytes = fs::read(receipt_path(path, turn, "request"))?;
            let input: Value = serde_json::from_slice(&bytes)?;
            if input["model"] != base["model"] {
                return Err("Unexpected model in recorded request".into());
            }
            let reply = read(&receipt_path(path, turn, "reply"))?;
            let choice = comparable_choice(&reply)?;
            Ok((bytes, input, choice, reply["choices"].clone()))
        };
        let (left_bytes, left, choice, full_choice) = load(a, n)?;
        let (right_bytes, right, other, full_other) = load(b, m)?;
        if turn <= n.min(m) {
            same_request_bytes += usize::from(left_bytes == right_bytes);
            same_full_choices += usize::from(full_choice == full_other);
            let temperature = right
                .get("temperature")
                .map_or_else(|| "server_default".to_owned(), Value::to_string);
            *candidate_temperatures.entry(temperature).or_default() += 1;
        }
        if left == right {
            same_requests += 1;
        } else if request.is_none() {
            request = Some(difference(turn, &left, &right)?);
        }
        if choice == other {
            same_choices += 1;
        } else {
            if answer.is_none() {
                answer = Some(difference(turn, &choice, &other)?);
            }
            if left == right {
                answer_changed_on_same_request += 1;
            }
        }
        if parsed_choice(&choice) == parsed_choice(&other) {
            same_parsed_choices += 1;
        }
    }
    let out = output_directory(Path::new(out))?;
    write(
        &out.join("results.json"),
        &json!({"source_sha256":base["source_sha256"],"mode":base["mode"],
        "control_binary":base["binary_sha256"],"candidate_binary":new["binary_sha256"],
        "control_requests":n,"candidate_requests":m,"common_ordinals":n.min(m),"identical_requests":same_requests,
        "identical_choices":same_choices,"equivalent_json_or_text_choices":same_parsed_choices,
        "identical_request_bytes":same_request_bytes,"identical_full_choice_arrays":same_full_choices,
        "candidate_request_temperatures":candidate_temperatures,
        "changed_choices_on_identical_requests":answer_changed_on_same_request,
        "first_changed_request":request,"first_changed_choice":answer}),
    )
}

pub(super) fn replay_publication(args: &[String]) -> Result<()> {
    let [ordinary, replay, out] = args else {
        return Err("Usage: compare-replay-publication ORDINARY_RUN EXACT_REPLAY OUTPUT".into());
    };
    let (ordinary, replay) = (Path::new(ordinary), Path::new(replay));
    let live = load_run(ordinary)?;
    let receipt = read(&replay.join("result.json"))?;
    let count = integer(&live["requests"])?;
    if count == 0
        || receipt["first"] != 1
        || receipt["last"] != count
        || receipt["replayed"] != count
        || receipt["exit"] != 0
        || receipt["inference_calls"] != 0
        || receipt["mismatches"] != json!([])
    {
        return Err("Expected complete, zero-inference exact receipt replay".into());
    }
    let (a, b) = (ordinary.join("document"), replay.join("document"));
    let source = sha(&document(&b)?)?;
    if source != live["source_sha256"] || source != sha(&document(&a)?)? {
        return Err("Replay source differs from the original recording".into());
    }
    let master = inventory(&master_folder(&a)?)?;
    if master != inventory(&master_folder(&b)?)? {
        return Err("Replayed JSON master differs".into());
    }
    let (a, b) = (a.join("generated"), b.join("generated"));
    let mut before = inventory(&a)?;
    let mut after = inventory(&b)?;
    let reports = [
        before.remove("manifest.json"),
        after.remove("manifest.json"),
    ];
    if before != after {
        return Err("Replayed generated files differ".into());
    }
    super::field_publication::check_generation(&a, &b, 0)?;
    write(
        Path::new(out),
        &json!({"source_sha256":source,"recorded_requests":count,
        "replay_inference_calls":0,"master_files":master.len(),"master_inventory_sha256":sha_bytes(&serde_json::to_vec(&master)?)?,
        "generated_files_excluding_report":before.len(),"generated_inventory_sha256":sha_bytes(&serde_json::to_vec(&before)?)?,
        "generation_report_sha256":reports,"report_comparison":"original catalogue and formalization elapsed milliseconds can differ"}),
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/recording_comparison_test.rs"]
mod tests;
