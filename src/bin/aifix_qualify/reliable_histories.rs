// SPDX-License-Identifier: Apache-2.0

use super::{
    field_history::master_folder,
    fixtures::{
        Result, checkpoint_prefix, document, inventory, output_directory, read, run, sha, write,
    },
    metrics::{entries, load_master, text, values},
    obligation, replay,
    source_contracts::{facts, one, recovery_fields},
    source_prose::fixture,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
    process::Command,
};

const SOURCE: &str = "03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81";
const EVENTS: [&str; 4] = [
    "azimuth_negative",
    "elevation_positive",
    "azimuth_positive",
    "elevation_negative",
];
const RETAINED_NEGATIVES: [&str; 4] = [
    "indexed_binding:entity:67679:tx",
    "indexed_binding:entity:80403:rx",
    "indexed_binding:entity:80403:tx",
    "indexed_value:entity:67679:rx",
];

fn require(condition: bool, label: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(format!("Archived reliable history differs: {label}").into())
    }
}

fn inside_member(path: &str) -> bool {
    !path.is_empty()
        && Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn extract(archive: &Path, directory: &Path) -> Result<()> {
    let list = Command::new("tar")
        .args(["--list", "--xz", "--verbose", "--file"])
        .arg(archive)
        .output()?;
    if !list.status.success() {
        return Err(format!("Cannot list {}", archive.display()).into());
    }
    for line in String::from_utf8(list.stdout)?.lines() {
        let member = line
            .split_whitespace()
            .last()
            .ok_or("Malformed tar listing")?;
        if !line.starts_with('-') || !inside_member(member) {
            return Err(format!("Invalid or non-file member in {}", archive.display()).into());
        }
    }
    let directory = output_directory(directory)?;
    if run(
        Command::new("tar")
            .arg("-xJf")
            .arg(archive)
            .arg("-C")
            .arg(&directory),
        &directory.with_extension("unpack.log"),
    )? != 0
    {
        return Err(format!("Cannot unpack {}", archive.display()).into());
    }
    let manifest = fs::read_to_string(directory.join("SHA256SUMS"))?;
    let expected: BTreeMap<_, _> = manifest
        .lines()
        .map(|line| {
            let (digest, path) = line.split_once("  ").ok_or("Malformed fixture checksum")?;
            Ok((path.to_owned(), digest.to_owned()))
        })
        .collect::<Result<_>>()?;
    let mut actual = inventory(&directory)?;
    actual.retain(|name, _| {
        Path::new(name)
            .file_name()
            .is_none_or(|name| name != "SHA256SUMS")
    });
    require(expected == actual, "complete immutable input archive")
}

fn checkpoint(dir: &Path) -> Result<(PathBuf, Value)> {
    let source = document(dir)?;
    let checkpoint = source.with_file_name(format!("{}.json", checkpoint_prefix(&source)?));
    Ok((source, read(&checkpoint)?))
}

fn degraded(directory: &Path, legacy: bool) -> Result<PathBuf> {
    let (source, data) = checkpoint(directory)?;
    require(
        sha(&source)? == SOURCE
            && data["version"] == 36
            && data["next_chunk"] == 23
            && data["coverage_next_chunk"] == 23
            && data["source_fingerprint"] == "caff48f3efbfad3b",
        "source and checkpoint identity",
    )?;
    let reviews = &data["message_formalization_reviews"];
    let decisions = &data["message_completion_attempts"];
    require(
        decisions["indexed_binding:entity:67679:rx"]["outcome"]["status"] == "admitted",
        "original indexed admission",
    )?;
    for task in &RETAINED_NEGATIVES[..3] {
        require(
            decisions[task]["outcome"]
                == json!({"status":"exhausted","reason":"independent_payload_review_rejected"}),
            task,
        )?;
    }
    let reason = if legacy {
        "concrete_indexed_key_needs_reconciliation"
    } else {
        "invalid_response_schema"
    };
    require(
        decisions[RETAINED_NEGATIVES[3]]["outcome"]["reason"] == reason,
        "original indexed value outcome",
    )?;
    let frequency = facts(&reviews["entity:67679"]["records"], "parameter");
    let positions: BTreeSet<_> = frequency
        .values()
        .filter(|row| row["binding"]["kind"] == "position")
        .filter_map(|row| row["binding"]["index"].as_u64())
        .collect();
    let names: BTreeSet<_> = frequency
        .values()
        .filter(|row| row["binding"]["kind"] == "key")
        .filter_map(|row| row["binding"]["name"].as_str())
        .collect();
    let polarization = one(
        facts(&reviews["entity:80403"]["records"], "parameter").into_values(),
        "degraded polarization field",
    )?;
    require(
        positions == BTreeSet::from([0, 1])
            && names == BTreeSet::from(["rx2", "rx3", "rx4", "tx2", "tx3", "tx4"])
            && polarization["binding"] == json!({"kind":"key","name":"tx2","separator":"="}),
        "degraded concrete indexed fields",
    )?;
    let events = &reviews["entity:91782"]["records"];
    require(
        facts(events, "payload_contract").is_empty(),
        "degraded event payload contract",
    )?;
    let mut fields: Vec<_> = facts(events, "parameter").into_iter().collect();
    fields.sort_by_key(|(_, field)| field["binding"]["index"].as_u64());
    require(
        fields
            .iter()
            .filter_map(|(id, _)| id.rsplit_once(':').map(|(_, name)| name))
            .collect::<Vec<_>>()
            == EVENTS
            && fields.iter().all(|(_, field)| {
                field["presence"]["kind"] == "optional"
                    && field["unit"] == "degrees"
                    && field["value"] == json!({"kind":"logical_decimal"})
            }),
        "degraded angular timestamp fields",
    )?;
    Ok(source)
}

fn review_history(output: &Path, starting: &Path, legacy: bool) -> Result<()> {
    let (_, old) = checkpoint(starting)?;
    let (_, current) = checkpoint(output)?;
    for key in [
        "version",
        "source_fingerprint",
        "next_chunk",
        "coverage_next_chunk",
        "candidates",
    ] {
        require(old[key] == current[key], key)?;
    }
    let reviews = &current["message_formalization_reviews"];
    for owner in ["entity:67679", "entity:80403"] {
        let previous = &old["message_formalization_reviews"][owner]["records"];
        let prefix = format!("superseded_automatic_review:{owner}:");
        for (key, fact) in facts(previous, "parameter") {
            if fact["binding"]["kind"] != "key" {
                continue;
            }
            require(
                entries(reviews).any(|(id, row)| {
                    id.starts_with(&prefix) && row["records"][key] == previous[key]
                }),
                key,
            )?;
        }
    }
    for key in RETAINED_NEGATIVES {
        let old = &old["message_completion_attempts"][key];
        let attempt = &current["message_completion_attempts"][key];
        let decisions = [attempt]
            .into_iter()
            .chain(entries(&attempt["previous_decisions"]).map(|(_, row)| row));
        require(
            decisions.into_iter().any(|row| {
                row["outcome"] == old["outcome"] && row["fingerprint"] == old["fingerprint"]
            }),
            key,
        )?;
    }
    if legacy {
        require(
            old["message_completion_attempts"][RETAINED_NEGATIVES[3]]["outcome"]["reason"]
                == "concrete_indexed_key_needs_reconciliation",
            "legacy reconciliation reason",
        )?;
    }
    Ok(())
}

struct Replay<'a> {
    source: &'a Path,
    receipts: &'a Path,
    output: &'a Path,
    cache: Option<&'a Path>,
    recorded: &'a Value,
    turns: usize,
    interrupt: bool,
}

impl Replay<'_> {
    fn run(&self, tool: &str) -> Result<()> {
        let mut args = vec![
            tool.into(),
            self.source.display().to_string(),
            self.receipts.display().to_string(),
            self.output.display().to_string(),
            "1".into(),
            self.turns.to_string(),
            "--cache-model".into(),
            text(&self.recorded["cache_model"])?.into(),
            "--provider-name".into(),
            text(&self.recorded["provider"])?.into(),
        ];
        if let Some(cache) = self.cache {
            args.extend(["--audit-cache-from".into(), cache.display().to_string()]);
        }
        if self.interrupt {
            args.push("--interrupt-at-end".into());
        }
        replay::execute(&args)
    }
}

fn active(document: &Path) -> Result<(Vec<u8>, BTreeMap<String, String>, Value)> {
    let master = master_folder(document)?;
    let manifest = read(&master.join("manifest.json"))?;
    let graph = fs::read(master.join(text(&manifest["semantic_ir"])?))?;
    let generated = document.join("generated");
    let report = read(&generated.join("manifest.json"))?;
    let package = generated.join(text(&report["cargo_crate"]["path"])?);
    Ok((
        graph,
        inventory(&package)?,
        report["counts"]["independently_verified_scopes"].clone(),
    ))
}

fn interrupted_continuation(tool: &str, output: &Path, seven: &Value) -> Result<Value> {
    let starting = output.join("initial/seven/input");
    let source = degraded(&starting, false)?;
    let receipts = output.join("continuations");
    let instructions = read(&receipts.join("interruption.json"))?;
    let interrupted = output.join("interrupted");
    let resumed = output.join("resumed");
    Replay {
        source: &source,
        receipts: &receipts.join("seven"),
        output: &interrupted,
        cache: None,
        recorded: seven,
        turns: serde_json::from_value(instructions["cut_after"].clone())?,
        interrupt: true,
    }
    .run(tool)?;
    let partial = interrupted.join("document");
    let early = read(&partial.join("generated/manifest.json"))?;
    require(
        early["counts"]["independently_verified_scopes"] == instructions["interrupted_scopes"]
            && early["counts"]["failed_verification_scopes"] == 0,
        "scopes preserved during disconnect",
    )?;
    let (_, before) = checkpoint(&starting)?;
    let (source, saved) = checkpoint(&partial)?;
    require(
        before["candidates"] == saved["candidates"]
            && saved["next_chunk"] == 23
            && saved["coverage_next_chunk"] == 23,
        "pristine extraction cursor and candidates after disconnect",
    )?;
    let sequence = output_directory(&output.join("resumption-receipts"))?;
    let receipts = receipts.canonicalize()?;
    for (index, reference) in values(&instructions["resume_order"]).enumerate() {
        let reference = text(reference)?;
        for suffix in ["request.json", "reply.json"] {
            let path = receipts
                .join(format!("{reference}.{suffix}"))
                .canonicalize()?;
            if !path.starts_with(&receipts) || !path.is_file() {
                return Err("Archived resumption reference escaped fixture".into());
            }
            fs::copy(path, sequence.join(format!("{:05}.{suffix}", index + 1)))?;
        }
    }
    let turns = values(&instructions["resume_order"]).count();
    Replay {
        source: &source,
        receipts: &sequence,
        output: &resumed,
        cache: Some(&interrupted),
        recorded: seven,
        turns,
        interrupt: false,
    }
    .run(tool)?;
    let (graph, inventory, _) = active(&output.join("seven/document"))?;
    let (next_graph, next_inventory, scopes) = active(&resumed.join("document"))?;
    require(
        graph == next_graph && inventory == next_inventory && scopes == seven["scope_count"],
        "resumed IR and full crate byte identity",
    )?;
    Ok(
        json!({"status":"passed","interrupted_scopes":early["counts"]["independently_verified_scopes"],"resumed_scopes":scopes,
        "resumed_receipts":turns,"active_crate_files":inventory.len()}),
    )
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [tool, output] = args else {
        return Err("Usage: reliable-histories AIFIX OUTPUT".into());
    };
    let output = output_directory(Path::new(output))?;
    for (archive, folder) in [
        ("reliable-semantic-histories.tar.xz", "initial"),
        ("legacy-indexed-member-history.tar.xz", "legacy-input"),
        ("reliable-semantic-continuations.tar.xz", "continuations"),
    ] {
        extract(&fixture(archive), &output.join(folder))?;
    }
    let receipts = output.join("continuations");
    let histories = read(&receipts.join("runs.json"))?;
    let mut results = BTreeMap::new();
    for (label, recorded) in entries(&histories) {
        if !matches!(label.as_str(), "legacy" | "seven" | "fresh") && !inside_member(label) {
            return Err("Unsafe history label".into());
        }
        let legacy = label == "legacy";
        let initial = if legacy {
            output.join("legacy-input/input")
        } else {
            output.join("initial").join(label).join("input")
        };
        let source = degraded(&initial, legacy)?;
        let cp = source.with_file_name(format!("{}.json", checkpoint_prefix(&source)?));
        require(
            recorded["input_checkpoint_sha256"] == sha(&cp)? && recorded["source_sha256"] == SOURCE,
            "original continuation input digest",
        )?;
        let dest = output.join(label);
        Replay {
            source: &source,
            receipts: &receipts.join(label),
            output: &dest,
            cache: None,
            recorded,
            turns: serde_json::from_value(recorded["count"].clone())?,
            interrupt: false,
        }
        .run(tool)?;
        let document = dest.join("document");
        review_history(&document, &initial, legacy)?;
        let generated = document.join("generated");
        let report = read(&generated.join("manifest.json"))?;
        require(
            report["counts"]["independently_verified_scopes"] == recorded["scope_count"],
            "archived verified scope count",
        )?;
        let master = load_master(&master_folder(&document)?)?;
        let verified = recovery_fields(&master.source, &master.ir, &report, &EVENTS)?;
        obligation::api(&[
            generated.display().to_string(),
            output
                .join(format!("{label}-consumer"))
                .display()
                .to_string(),
        ])?;
        results.insert(label.clone(),json!({"scopes":recorded["scope_count"],"verified_text_identities":verified,"receipts":recorded["count"]}));
    }
    results.insert(
        "interruption".into(),
        interrupted_continuation(tool, &output, &histories["seven"])?,
    );
    write(&output.join("results.json"), &json!(results))
}
