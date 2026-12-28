// SPDX-License-Identifier: Apache-2.0

use super::{
    experiment_receipts::{ReceiptSource, Receipts},
    fixtures::{Result, inventory, output_directory, read, sha, write},
    metrics::load_master,
};
use aiagents::utils::stringutils::strip_code_fences;
use aiagents::workflows::chunked_transform::atomic_diagnostic::{self, Layout, OmissionReview};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [
        master,
        diagnostic,
        region,
        entry,
        context,
        output,
        mode,
        location,
    ] = args
    else {
        return Err("Usage: atomic-review-omission MASTER DIAGNOSTIC REGION ENTRY CONTEXT_BIN OUTPUT --port PORT | --replay DIR".into());
    };
    let transport = match mode.as_str() {
        "--port" => ReceiptSource::Loopback(location.parse()?),
        "--replay" => ReceiptSource::Archive(Path::new(location)),
        _ => return Err("Select --port PORT or --replay DIR for the independent review".into()),
    };
    let region: usize = region.parse()?;
    let entry: usize = entry.parse()?;
    let master = load_master(Path::new(master))?;
    let output = output_directory(Path::new(output))?;
    let source_path = output.join("original.md");
    fs::write(&source_path, &master.source)?;
    let archive = Path::new(diagnostic);
    let plan = read(&archive.join("regions.json"))?;
    if plan["source_sha256"] != sha(&source_path)? || plan["response_contract"] != "explicit_owner"
    {
        return Err(
            "Expected the explicit-owner archive for these exact original source bytes".into(),
        );
    }
    let layout = match plan["layout"].as_str() {
        Some("lines") => Layout::Lines,
        Some("rows") => Layout::Rows,
        Some("blocks") => Layout::Blocks,
        _ => return Err("Unknown extraction layout".into()),
    };
    let budget = plan["byte_budget"].as_u64().ok_or("Missing byte budget")?;
    let model = plan["model"].as_str().ok_or("Missing recorded model")?;
    let seed = plan["seed"].as_u64().ok_or("Missing recorded seed")?;
    let cap = plan["output_tokens"].as_u64().ok_or("Missing output cap")?;
    let rebuilt = atomic_diagnostic::plan(&master.source, budget.try_into()?, layout)?;
    let selected = rebuilt
        .regions
        .get(region)
        .ok_or("Unknown extraction region")?;
    let endpoint = "/v1/chat/completions";
    let original_request = atomic_diagnostic::explicit_owner_request(
        &master.source,
        selected,
        model,
        seed,
        cap.try_into()?,
    );
    let extraction = Receipts {
        output: &output,
        source: ReceiptSource::Archive(archive),
    };
    let label = format!("{region:05}");
    let (reply, extraction_receipt) = extraction.request(&label, endpoint, &original_request)?;
    let choice = &reply["choices"][0];
    if choice["finish_reason"] != "stop" {
        return Err("The original extraction did not reach a complete response".into());
    }
    let original = choice["message"]["content"]
        .as_str()
        .ok_or("Missing original live content")?;
    let attempts = atomic_diagnostic::stage_explicit_owner(&master.source, selected, original)?;
    let candidate = attempts.get(entry).ok_or("Unknown extraction entry")?;
    write(&output.join("staged.json"), candidate)?;
    let prepare = |candidate: &Value| {
        OmissionReview::from_staged(&master.source, master.ir.clone(), candidate)
    };
    let review = prepare(candidate)?;

    let review_body = review.request(model, seed)?;
    let receipts = Receipts {
        output: &output,
        source: transport,
    };
    let (reply, review_receipt) = receipts.request("review", endpoint, &review_body)?;
    let choice = &reply["choices"][0];
    if choice["finish_reason"] != "stop" {
        return Err("The independent review did not reach a complete response".into());
    }
    let answer = choice["message"]["content"]
        .as_str()
        .ok_or("Missing independent review content")?;
    let admission = review.admit(answer)?;

    let mut negative = serde_json::Map::new();
    for (name, value) in [
        ("wrong_value", json!("unrecorded-default")),
        ("wrong_direction", json!("incoming")),
        (
            "wrong_condition",
            json!("when the field is explicitly present"),
        ),
        ("wrong_witness", json!("Contrary to the original source")),
        (
            "wrong_owner",
            json!([{"name":"unrelated case-sensitive owner","offset":0}]),
        ),
    ] {
        let mut variant = candidate.clone();
        match name {
            "wrong_value" => variant["value"] = value,
            "wrong_direction" => variant["direction"] = value,
            "wrong_condition" => variant["condition"] = value,
            "wrong_witness" => variant["witnesses"][0]["quote"] = value,
            _ => variant["staged"][0]["facts"][0]["entity"]["owners"] = value,
        }
        let Err(error) = prepare(&variant) else {
            return Err(
                format!("{name}: adverse extraction survived pre-review validation").into(),
            );
        };
        negative.insert(name.into(), json!(error));
    }
    let validated_review: Value = serde_json::from_str(&strip_code_fences(answer.trim()))?;
    let validated_review = match &validated_review {
        Value::Array(values) => &values[0],
        object => object,
    };
    for name in [
        "illustrative",
        "explicit_scope_rejection",
        "explicit_semantic_rejection",
    ] {
        let mut variant = validated_review.clone();
        match name {
            "illustrative" => variant["role"] = json!("illustrative"),
            "explicit_scope_rejection" => {
                for key in ["supports_all_entities", "supports_scope", "supports_target"] {
                    if let Some(value) = variant.get_mut(key) {
                        *value = json!(false);
                    }
                }
            }
            _ => variant["semantics"]["verdict"] = json!("unsupported"),
        }
        let Err(error) = prepare(candidate)?.admit(&serde_json::to_string(&variant)?) else {
            return Err(format!("{name}: adverse review allowed typed admission").into());
        };
        negative.insert(name.into(), json!(error));
    }

    let previous_path = output.join("original-ir.json");
    let candidate_path = output.join("admitted-ir.json");
    write(&previous_path, &master.ir)?;
    write(&candidate_path, &admission.ir)?;
    let owner = admission.report["owner"]["offset"]
        .as_u64()
        .ok_or("Missing admitted owner")?;
    let key = format!("entity:{owner}");
    let mut publication = serde_json::Map::new();
    for (label, ir) in [("baseline", previous_path), ("candidate", candidate_path)] {
        let published = output.join(format!("published-{label}"));
        let command = Command::new(context)
            .arg("--batch-json")
            .arg(&source_path)
            .arg(ir)
            .arg(&published)
            .output()?;
        fs::write(
            output.join(format!("publish-{label}.log")),
            [&command.stdout[..], &command.stderr].concat(),
        )?;
        if !command.status.success() {
            return Err(format!("{label} publication failed with {}", command.status).into());
        }
        let manifest = read(&published.join("manifest.json"))?;
        let message = manifest["messages"][&key]
            .as_str()
            .ok_or("Missing owner in published JSON")?;
        let message = read(&published.join(message))?;
        publication.insert(
            label.into(),
            json!({
                "files": inventory(&published)?,
                "retained_record": message["message_semantics"][&admission.record_id],
            }),
        );
    }
    if publication["candidate"]["retained_record"] != admission.report["typed_record"] {
        return Err("The independently admitted record was lost from per-message JSON".into());
    }
    let live = matches!(transport, ReceiptSource::Loopback(_));
    write(
        &output.join("results.json"),
        &json!({
            "source_sha256":plan["source_sha256"], "region":region, "entry":entry,
            "extraction_origin":plan["origin"], "extraction_receipt":extraction_receipt,
            "review_origin":if live {"live"} else {"exact_replay"},
            "incremental_provider_calls":usize::from(live),
            "review_receipt":review_receipt, "usage":reply["usage"], "timings":reply["timings"],
            "review":admission.report, "record_id":admission.record_id,
            "negative_controls":negative, "publication":publication,
        }),
    )
}
