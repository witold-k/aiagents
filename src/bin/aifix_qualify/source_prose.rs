// SPDX-License-Identifier: Apache-2.0

use super::{
    fixtures::{Result, output_directory, read, sha, write},
    ledger::linked_record,
    metrics::{entries, load_master, text, values},
    replay,
};
use serde::Deserialize as _;
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

const CONTEXT: &str = "\n=== CONTEXT ===\n";
const SCOPED: &str =
    "\nSelected declaration and scoped original passages for ownership and qualifications\n";

pub(super) fn xz_json(path: &Path) -> Result<Value> {
    let output = Command::new("xz").args(["-dc", "--"]).arg(path).output()?;
    if !output.status.success() {
        return Err(format!("Cannot unpack {}", path.display()).into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

pub(super) fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/qualification/fixtures")
        .join(name)
}

fn context(input: &str) -> Result<Value> {
    Ok(Value::deserialize(
        &mut serde_json::Deserializer::from_str(input),
    )?)
}

fn check_document(output: &Path, receipts: &Path, source: &Path) -> Result<()> {
    let document = output.join("document");
    let master = document.join("extraction-matrix-synthetic_messages-json-ir");
    let collection = load_master(&master)?;
    let original = &collection.source;
    if original.as_bytes() != fs::read(source)? {
        return Err("Archived prose publication source bytes changed".into());
    }
    let manifests = read(&master.join("manifest.json"))?;
    let generation = read(&document.join("generated/manifest.json"))?;
    if generation["counts"]["complete_directional_payload_contracts"] != 2 {
        return Err("Both case-sensitive directional contracts must be complete".into());
    }
    let cases = [
        (
            "entity:60",
            "reading",
            "evidence:43:128",
            128,
            203,
            16,
            17,
            json!("millikelvin"),
            Value::Null,
        ),
        (
            "entity:248",
            "state",
            "evidence:231:299",
            299,
            377,
            23,
            24,
            Value::Null,
            json!(["high", "low"]),
        ),
    ];
    for (owner, field, declaration, start, end, proposal, review, unit, domain) in cases {
        let passage = original
            .get(start..end)
            .ok_or("Invalid prose witness range")?;
        let evidence = format!("evidence:{start}:{end}");
        for turn in [proposal, review] {
            let request = read(&receipts.join(format!("{turn:05}.request.json")))?;
            let (_, body) = text(&request["messages"][0]["content"])?
                .split_once(CONTEXT)
                .ok_or("Missing source context marker")?;
            let body = if turn == review {
                if !body
                    .split_once("\nClaim\n")
                    .map_or(body, |(prefix, _)| prefix)
                    .contains(passage.trim())
                {
                    return Err("The independent review lost its original passage".into());
                }
                body.split_once(SCOPED)
                    .ok_or("Missing scope review context")?
                    .1
            } else {
                body
            };
            let context = context(body)?;
            if context["scoped_prose"]
                != json!({"owner":owner,"passages":[{"declaration":declaration,"fragment":evidence,"n":3,
                "role":"possible_payload_continuation","selection":"contiguous_staged_prose"}]})
                || !values(&context["numbered_excerpts"])
                    .any(|row| *row == json!({"n":3,"text":passage}))
            {
                return Err(format!(
                    "Case-sensitive prose context differs for {owner} at turn {turn}"
                )
                .into());
            }
        }
        let message = read(&master.join(text(&manifests["messages"][owner])?))?;
        let subject = format!("message_semantic:{owner}");
        let record_id = format!("{subject}:{field}");
        let record = linked_record(&collection.ir, &message, &record_id, original)?;
        let fact = &record["finding"]["fact"];
        if !values(&record["evidence"]).any(|item| item == declaration)
            || !values(&record["evidence"]).any(|item| item == &evidence)
            || fact["unit"] != unit
            || fact["value"]["values"] != domain
            || fact["presence"] != json!({"kind":"required"})
            || message["message_semantics"][format!("{subject}:payload_contract")]["finding"]["fact"]
                ["parameters"]
                != json!([record_id])
        {
            return Err(
                format!("Published prose contract or witnesses changed for {owner}").into(),
            );
        }
    }
    Ok(())
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let (tool, output, baseline) = match args {
        [tool, output] => (tool, output, None),
        [tool, output, flag, baseline] if flag == "--baseline" => (tool, output, Some(baseline)),
        _ => return Err("Usage: source-prose AIFIX OUTPUT [--baseline AIFIX]".into()),
    };
    let source = fixture("extraction-matrix-synthetic.md");
    let history = xz_json(&fixture("source-driven-prose.json.xz"))?;
    if history["source_sha256"] != sha(&source)? {
        return Err("Prose source bytes differ from the archive".into());
    }
    let output = output_directory(Path::new(output))?;
    let fixtures = output.join("receipts");
    fs::create_dir(&fixtures)?;
    for (label, responses) in entries(&history["runs"]) {
        if !matches!(label.as_str(), "pre_change" | "scoped_context") {
            return Err("Invalid prose archive scenario".into());
        }
        let directory = output_directory(&fixtures.join(label))?;
        for (name, body) in entries(responses) {
            if Path::new(name).file_name().and_then(|name| name.to_str()) != Some(name) {
                return Err("Invalid prose receipt name".into());
            }
            write(&directory.join(name), body)?;
        }
    }
    let mut cases = vec![("candidate", "scoped_context", tool, "27")];
    if let Some(baseline) = baseline {
        cases.insert(0, ("baseline", "pre_change", baseline, "25"));
    }
    let mut results = serde_json::Map::new();
    for (name, scenario, tool, last) in cases {
        let case = output.join(name);
        let receipts = fixtures.join(scenario);
        replay::execute(&[
            tool.clone(),
            source.display().to_string(),
            receipts.display().to_string(),
            case.display().to_string(),
            "1".into(),
            last.into(),
            "--cache-model".into(),
            text(&history["cache_model"])?.into(),
            "--fresh".into(),
        ])?;
        let report = read(&case.join("document/generated/manifest.json"))?;
        if name == "baseline" && report["counts"]["complete_directional_payload_contracts"] != 1 {
            return Err("Legacy prose control must have one complete directional contract".into());
        }
        if name == "candidate" {
            check_document(&case, &receipts, &source)?;
        }
        results.insert(name.into(),json!({"complete_directional_payload_contracts":report["counts"]["complete_directional_payload_contracts"],
            "replayed":read(&case.join("result.json"))?["replayed"]}));
    }
    write(&output.join("results.json"), &Value::Object(results))
}
