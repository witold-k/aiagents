// SPDX-License-Identifier: Apache-2.0

use super::{Experiment, owner_rows};
use crate::{
    atomic_two_stage::{call, content, safe_label, transport},
    experiment_receipts::{ReceiptSource, Receipts},
    fixtures::{Result, output_directory, read, sha, write},
    metrics::{load_master, sha_bytes, text},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub(crate) fn execute(args: &[String]) -> Result<()> {
    let [directory, cases, targets, original, output, mode, endpoint] = args else {
        return Err("Usage: atomic-review-linked-clauses MASTER_DIR CASES TARGET_NAMES ORIGINAL_RECEIPTS OUTPUT --port PORT | --replay DIR".into());
    };
    let master = load_master(Path::new(directory))?;
    let hash = sha_bytes(master.source.as_bytes())?;
    let experiment: Experiment = serde_json::from_value(read(Path::new(cases))?)?;
    let target_file = read(Path::new(targets))?;
    let targets: BTreeMap<String, String> =
        serde_json::from_value(target_file["source_targets"][&hash].clone())?;
    if experiment.source_sha256 != hash {
        return Err("Field case source and master differ".into());
    }
    let names: Vec<_> = targets.values().cloned().collect();
    let owners = owner_rows::registered_owners(&master, &names)?;
    let output = output_directory(Path::new(output))?;
    let original = Path::new(original);
    let transport = transport(mode, endpoint)?;
    let mut ids = BTreeSet::new();
    let mut results = Vec::new();
    for case in experiment.cases {
        if !safe_label(&case.id) || !ids.insert(case.id.clone()) || case.synthetic.is_some() {
            return Err("Unexpected minimal premise case".into());
        }
        let [first, second] = case.spans.as_slice() else {
            return Err("Expected exactly two original excerpts".into());
        };
        let (group, _) = case.id.split_once('-').ok_or("Missing case group")?;
        let name = targets.get(group).ok_or("Missing case target")?;
        let owner = owners[name]
            .as_ref()
            .filter(|o| o.declaration == [first.start, first.end]);
        let cell = owner_rows::clause_cell(owner, &case, Some([second.start, second.end]));
        let request_path = original.join(format!("{}.request.json", case.id));
        let original_request = read(&request_path)?;
        let mut body = original_request["body"].clone();
        let excerpts = case
            .spans
            .iter()
            .map(|span| {
                master
                    .source
                    .get(span.clone())
                    .ok_or("Invalid source interval")
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut data: Value = serde_json::from_str(text(&body["messages"][1]["content"])?)?;
        if original_request["endpoint"] != "/v1/chat/completions"
            || data != json!({"proposition":case.claim,"excerpts":excerpts})
        {
            return Err("Original request and frozen claim or excerpts differ".into());
        }
        let (source, origin) = if cell.is_some() {
            data["source_structure"] = json!({"registered_name":name,"declaration_excerpt":1,"text_excerpt":2,
                "relationship":"The cell containing excerpt 2 lies in the same original table row or explicit rowspan as the declaration cell in excerpt 1."});
            body["messages"][1]["content"] = json!(data.to_string());
            (
                transport,
                if mode == "--replay" {
                    "changed_exact_replay"
                } else {
                    "changed_live_loopback"
                },
            )
        } else {
            (
                ReceiptSource::Archive(original),
                "unchanged_original_replay",
            )
        };
        let (choice, details) = call(
            &Receipts {
                output: &output,
                source,
            },
            &case.id,
            body,
        )?;
        let review = content(&choice).and_then(|s| serde_json::from_str::<Value>(s).ok());
        results.push(json!({"case":case.id,"target":name,"source_cell":cell,"origin":origin,
            "original_request_sha256":sha(&request_path)?,"request_sha256":sha(&output.join(format!("{}.request.json",case.id)))?,
            "expected":case.expected,"review":review,"call":details}));
    }
    write(
        &output.join("result.json"),
        &json!({"source_sha256":hash,"master_manifest_sha256":sha(&Path::new(directory).join("manifest.json"))?,"cases":results}),
    )
}
