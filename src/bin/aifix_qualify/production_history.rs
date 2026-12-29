// SPDX-License-Identifier: Apache-2.0

use super::{
    field_history::{master_folder, verified_scopes},
    fixtures::{Result, document, inventory, output_directory, read, run, sha, write},
    metrics::{entries, load_master, sha_bytes},
};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path, process::Command};

fn changed_catalogue_entries(before: &Value, after: &Value) -> Vec<String> {
    differing_members(&before["messages"], &after["messages"])
        .into_iter()
        .collect()
}

pub(super) fn crate_files(
    root: &Path,
    report: &Value,
) -> Result<std::collections::BTreeMap<String, String>> {
    let path = report["cargo_crate"]["path"]
        .as_str()
        .ok_or("Missing generated crate path")?;
    let path = root.join(path).canonicalize()?;
    if path == root || !path.starts_with(root) {
        return Err("Generated crate is outside the output directory".into());
    }
    inventory(&path)
}

fn changed_verified_owners(before: &Value, after: &Value) -> BTreeSet<String> {
    verified_scopes(before)
        .into_iter()
        .filter_map(|(owner, _)| {
            let owner = owner?;
            let old = &before["messages"][&owner];
            let new = &after["messages"][&owner];
            (old["names"] != new["names"]
                || old["wire_selector"] != new["wire_selector"]
                || old["wire_selector_namespace"] != new["wire_selector_namespace"]
                || old["canonical_wire_identity"] != new["canonical_wire_identity"])
                .then_some(owner)
        })
        .collect()
}

fn scope_report<'a>(report: &'a Value, owner: Option<&str>, scope: &str) -> &'a Value {
    match owner {
        Some(owner) => &report["messages"][owner]["scopes"][scope],
        None => &report["shared_transport_scopes"][scope],
    }
}

fn generated(report: &Value, ir: &Value) -> Value {
    let scopes: Vec<_> = verified_scopes(report)
        .into_iter()
        .map(|(owner, scope)| {
            let names = owner.as_deref().map(|id| &report["messages"][id]["names"]);
            json!({"owner":owner, "names":names, "scope":scope})
        })
        .collect();
    let shared_contracts = entries(&report["shared_contract_consumers"])
        .map(|(id, _)| (id.clone(), ir["message_semantics"][id].clone()))
        .collect::<serde_json::Map<_, _>>();
    json!({"verified":scopes,"catalogue":report["catalogue"],"counts":report["counts"],
        "shared_wire_contracts":shared_contracts})
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [snapshot, output, flag, bin, options @ ..] = args else {
        return Err(
            "Usage: production-history SNAPSHOT OUTPUT --bin-dir DIR [--reviewed-output FILE]"
                .into(),
        );
    };
    if flag != "--bin-dir" {
        return Err("Expected --bin-dir DIR".into());
    }
    let snapshot = Path::new(snapshot).canonicalize().map_err(|error| {
        format!("Production history unmeasured. Cannot open {snapshot}: {error}")
    })?;
    let output_path = Path::new(output);
    if output_path
        .parent()
        .ok_or("Missing output parent")?
        .canonicalize()?
        .starts_with(&snapshot)
    {
        return Err("Output must be outside the frozen snapshot".into());
    }
    let bin = Path::new(bin).canonicalize()?;
    let input_before = inventory(&snapshot)?;
    let input_digest = sha_bytes(&serde_json::to_vec(&input_before)?)?;
    let reviewed = match options {
        [] => None,
        [option, path] if option == "--reviewed-output" => {
            let reference = read(Path::new(path))?;
            if reference["original_inventory"] != input_digest {
                return Err("Reviewed output belongs to a different frozen input".into());
            }
            Some(reference)
        }
        _ => return Err("Expected optional --reviewed-output FILE".into()),
    };
    let source = document(&snapshot)?;
    let master = master_folder(&snapshot)?;
    let original = read(&snapshot.join("generated/manifest.json"))?;
    let original_master = load_master(&master)?;
    if original_master.source.as_bytes() != fs::read(&source)? {
        return Err("The saved master embeds different source bytes".into());
    }
    let expected_scopes = verified_scopes(&original);
    if expected_scopes.is_empty() || original["counts"]["failed_verification_scopes"] != 0 {
        return Err(
            "Expected a complete production measurement with verified scopes and zero failures"
                .into(),
        );
    }
    let cache = original["completion"]["model"]
        .as_str()
        .ok_or("Missing original model label")?;
    let output = output_directory(output_path)?;
    let saved_ir_master = output.join("from-ir-master");
    let context = bin.join("aifix_message_context");
    if run(
        Command::new(&context).arg("--batch-json").args([
            &source,
            &snapshot.join("coverage-audit.json.semantic-ir.json"),
            &saved_ir_master,
        ]),
        &output.join("from-ir-master.log"),
    )? != 0
    {
        return Err("Saved IR publication failed. See from-ir-master.log".into());
    }
    let replay = output.join("offline");
    let argv = [
        source.to_string_lossy().into_owned(),
        replay.to_string_lossy().into_owned(),
        "--bin-dir".to_owned(),
        bin.to_string_lossy().into_owned(),
        "--cache-model".to_owned(),
        cache.into(),
    ];
    super::checkpoint::execute(&argv)?;
    let replay_master = master_folder(&replay.join("document"))?;
    let original_measurement = generated(&original, &original_master.ir);
    let mut measurements = vec![("original", original_measurement.clone())];
    let mut failures = Vec::new();
    let original_files = crate_files(&snapshot.join("generated"), &original)?;
    for (mode, collection, destination) in [
        ("saved_master", &master, output.join("from-master")),
        ("saved_ir", &saved_ir_master, output.join("from-ir")),
        ("offline", &replay_master, replay.join("document/generated")),
    ] {
        if mode != "offline"
            && run(
                Command::new(&context)
                    .arg("--generate-from-json")
                    .arg(collection.join("manifest.json"))
                    .arg("--output")
                    .arg(&destination),
                &output.join(format!("{mode}.log")),
            )? != 0
        {
            return Err(format!("Generation failed for {mode}. See {mode}.log").into());
        }
        let report = read(&destination.join("manifest.json"))?;
        let scopes = verified_scopes(&report);
        let removed: Vec<_> = expected_scopes.difference(&scopes).collect();
        let changed_owners = changed_verified_owners(&original, &report);
        let changed_contracts: Vec<_> = expected_scopes
            .intersection(&scopes)
            .filter(|(owner, scope)| {
                let contract = |report| {
                    &scope_report(report, owner.as_deref(), scope)["artifact"]["contract_fingerprint"]
                };
                contract(&original) != contract(&report)
            })
            .collect();
        let published = load_master(collection)?;
        let mut stats = generated(&report, &published.ir);
        let source_matches = published.source == original_master.source;
        let shared_contracts_match =
            stats["shared_wire_contracts"] == original_measurement["shared_wire_contracts"];
        stats["lost_scopes"] = json!(removed);
        stats["gained_scopes"] = json!(scopes.difference(&expected_scopes).collect::<Vec<_>>());
        stats["changed_verified_owners"] = json!(changed_owners);
        stats["changed_verified_contracts"] = json!(changed_contracts);
        stats["source_matches"] = json!(source_matches);
        stats["shared_contracts_match"] = json!(shared_contracts_match);
        stats["changed_projection_entries"] = json!(changed_catalogue_entries(&original, &report));
        stats["changed_record_ids"] = json!({
            "semantic": differing_members(&original_master.ir["message_semantics"], &published.ir["message_semantics"]),
            "positional_review_receipts_changed":original_master.ir["position_reviews"] != published.ir["position_reviews"],
        });
        let files = crate_files(&destination, &report)?;
        let changed_files = original_files
            .keys()
            .chain(files.keys())
            .filter(|key| original_files.get(*key) != files.get(*key))
            .collect::<BTreeSet<_>>();
        let changed_code: Vec<_> = changed_files
            .iter()
            .filter(|path| {
                path.ends_with(".rs") || matches!(path.as_str(), "Cargo.toml" | "Cargo.lock")
            })
            .collect();
        stats["changed_crate_files"] = json!(changed_files);
        stats["changed_code_files"] = json!(changed_code);
        let boundary = json!({
            "master_inventory":sha_bytes(&serde_json::to_vec(&inventory(collection)?)?)?,
            "crate_inventory":sha_bytes(&serde_json::to_vec(&files)?)?,
        });
        let output_matches = match &reviewed {
            Some(reference) => {
                reference["boundaries"][mode] == boundary && scopes == expected_scopes
            }
            None => {
                changed_contracts.is_empty() && shared_contracts_match && changed_code.is_empty()
            }
        };
        stats["output_identity"] = boundary;
        if !removed.is_empty()
            || !changed_owners.is_empty()
            || !source_matches
            || !output_matches
            || report["counts"]["failed_verification_scopes"] != 0
        {
            failures.push(mode);
        }
        stats["master_files"] = json!(inventory(collection)?.len());
        stats["master_manifest_sha256"] = json!(sha(&collection.join("manifest.json"))?);
        stats["generation_manifest_sha256"] = json!(sha(&destination.join("manifest.json"))?);
        measurements.push((mode, stats));
    }
    let source_unchanged = inventory(&snapshot)? == input_before;
    write(
        &output.join("results.json"),
        &json!({
            "snapshot":snapshot,"original_inventory":input_digest,"reviewed_output":reviewed.is_some(),"source_sha256":sha(&source)?,"source_unchanged":source_unchanged,
            "original_files":input_before.len(),"model_label":cache,
            "binary_sha256":{"aifix":sha(&bin.join("aifix"))?, "aifix_message_context":sha(&context)?},
            "measurements":measurements, "offline":read(&replay.join("results.json"))?,
            "failed_modes":failures,
        }),
    )?;
    if !source_unchanged || !failures.is_empty() {
        return Err("Frozen-history qualification failed. See results.json for the changed inputs, contracts, scopes or code".into());
    }
    Ok(())
}

fn differing_members(before: &Value, after: &Value) -> BTreeSet<String> {
    entries(before)
        .chain(entries(after))
        .filter_map(|(id, _)| (before[id] != after[id]).then_some(id.clone()))
        .collect()
}
