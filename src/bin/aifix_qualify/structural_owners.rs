// SPDX-License-Identifier: Apache-2.0
use super::{
    atomic_two_stage::{call, content, safe_label, transport},
    experiment_receipts::{ReceiptSource, Receipts},
    fixtures::{Result, output_directory, read, sha, write},
    metrics::{entries, load_master, text, values},
};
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
struct Window {
    id: String,
    region: [usize; 2],
    reuse: bool,
}

fn catalogue(ir: &Value, source: &str) -> Result<BTreeMap<String, Vec<Value>>> {
    let nodes: BTreeMap<_, _> = values(&ir["graph"]["nodes"])
        .map(|n| Ok((text(&n["id"])?, n)))
        .collect::<Result<_>>()?;
    let mut names = BTreeMap::<String, Vec<Value>>::new();
    for (entity, projection) in entries(&ir["message_index"]) {
        for decl in values(&projection["declarations"]) {
            let id = text(decl)?;
            let node = nodes.get(id).ok_or("Missing catalogue declaration")?;
            if node["kind"] != "declaration" {
                return Err("Archived projection references a non-declaration".into());
            }
            for alt in values(&node["alternatives"])
                .filter(|a| a["origin"] == "reviewed_original_catalogue")
            {
                let name = text(&alt["name"])?;
                let evidence = text(&alt["name_evidence"])?;
                let witness = nodes
                    .get(evidence)
                    .ok_or("Missing catalogue name evidence")?;
                let span = &witness["span"];
                let start = span["start"].as_u64().ok_or("Missing name start")? as usize;
                let end = span["end"].as_u64().ok_or("Missing name end")? as usize;
                if name.is_empty()
                    || source.get(start..end) != Some(name)
                    || witness["quote"] != name
                    || witness["kind"] != "evidence"
                    || evidence != format!("evidence:{start}:{end}")
                {
                    return Err("Unbound archived name".into());
                }
                names.entry(name.into()).or_default().push(json!({"entity":entity,"declaration":id,"original":span,"identity_status":projection["identity"],"identity_conflict":node["identity_conflict"],"category_disagreement":node["category_disagreement"]}));
            }
        }
    }
    Ok(names)
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [
        source,
        master,
        windows,
        previous,
        output,
        mode,
        endpoint,
        model,
        seed,
        cap,
    ] = args
    else {
        return Err("Usage: structural-owners SOURCE MASTER_DIR WINDOWS ORIGINAL_RECEIPTS OUTPUT --port PORT|--replay DIR MODEL SEED CAP".into());
    };
    let hash = sha(Path::new(source))?;
    let source = fs::read_to_string(source)?;
    let saved = load_master(Path::new(master))?;
    if saved.source != source {
        return Err("Archived and current source differ".into());
    }
    let names = catalogue(&saved.ir, &source)?;
    let mut frozen: BTreeMap<String, Vec<Window>> =
        serde_json::from_value(read(Path::new(windows))?)?;
    let selected = frozen
        .remove(&hash)
        .ok_or("Source absent from frozen windows")?;
    let output = output_directory(Path::new(output))?;
    let collected = Receipts {
        output: &output,
        source: transport(mode, endpoint)?,
    };
    let prior = Receipts {
        output: &output,
        source: ReceiptSource::Archive(Path::new(previous)),
    };
    let mut results = Vec::new();
    let mut seen = BTreeSet::new();
    for case in selected {
        if !safe_label(&case.id) || !seen.insert(case.id.clone()) {
            return Err("Invalid or repeated window".into());
        }
        let [a, b] = case.region;
        let menu = Menu::from_source(&source, a..b)?;
        let origins: BTreeMap<_, _> = menu
            .occurrences
            .iter()
            .filter_map(|e| names.get(e.text).map(|origins| (&e.id, origins)))
            .collect();
        let allowed: BTreeSet<_> = std::iter::once("none")
            .chain(origins.keys().map(|id| id.as_str()))
            .collect();
        let full = menu.request(&source, None, true, model, seed.parse()?, cap.parse()?);
        let mut restricted = full.clone();
        let slots=restricted.pointer_mut("/response_format/json_schema/schema/properties/findings/items/properties/owner/enum").ok_or("No owner enumeration")?;
        // Use the original relative order, including for two-digit IDs.
        let options = slots.as_array_mut().ok_or("Invalid owner enumeration")?;
        options.retain(|v| v.as_str().is_some_and(|id| allowed.contains(id)));
        let mut result = json!({"id":case.id,"menu":menu,"question":null,"archived_name_matches":origins,"reused_control":case.reuse});
        for (arm, label, body, receipts) in [
            (
                "control",
                "candidate",
                full,
                if case.reuse { &prior } else { &collected },
            ),
            ("candidate", "owner", restricted, &collected),
        ] {
            let (choice, usage) = call(receipts, &format!("{}-{label}", case.id), body)?;
            result[arm] = json!({"call":usage});
            let bound = content(&choice)
                .ok_or("Incomplete provider response".to_owned())
                .and_then(|raw| {
                    if arm == "candidate" {
                        let parsed: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
                        if !parsed["findings"].as_array().is_some_and(|fs| {
                            fs.iter()
                                .all(|f| f["owner"].as_str().is_some_and(|id| allowed.contains(id)))
                        }) {
                            return Err("Owner choice outside the role enumeration".into());
                        }
                    }
                    menu.bind(&source, raw, true)
                });
            match bound {
                Ok(f) => result[arm]["findings"] = f,
                Err(e) => result[arm]["error"] = json!(e),
            }
        }
        results.push(result);
    }
    write(
        &output.join("result.json"),
        &json!({"source_sha256":hash,"catalogue_manifest_sha256":sha(&Path::new(master).join("manifest.json"))?,"windows_sha256":sha(Path::new(windows))?,"model":model,"seed":seed,"cap":cap,"origin":if mode=="--replay"{"exact_request_replay"}else{"loopback_plus_exact_controls"},"cases":results}),
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/structural_owners_test.rs"]
mod tests;
