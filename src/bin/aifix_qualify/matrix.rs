// SPDX-License-Identifier: Apache-2.0

use super::{
    corpus, extraction,
    field_history::verified_scopes,
    fixtures::*,
    historical_records::{Policy, compare_graph, compare_records},
    historical_snapshot,
    metrics::{Master, entries, load_master, text, values},
    provider::*,
    provider_config,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
    process::Command,
    thread,
    time::Instant,
};

pub fn execute(args: &[String]) -> Result<()> {
    let [kind, baseline, candidate, inputs, output, options @ ..] = args else {
        return Err("Usage: matrix <master|checkpoint> BASELINE CANDIDATE INPUTS OUTPUT [--jobs N] [--cache-model MODEL]".into());
    };
    if !matches!(kind.as_str(), "master" | "checkpoint") {
        return Err("Matrix kind must be master or checkpoint".into());
    }
    let baseline = Path::new(baseline).canonicalize()?;
    let candidate = Path::new(candidate).canonicalize()?;
    let inputs = read(Path::new(inputs))?;
    let mut jobs = 1;
    let mut cache_model = "offline";
    let mut policy = None;
    let mut typed_corpus = false;
    let mut remaining = options;
    while let Some((flag, arguments)) = remaining.split_first() {
        if flag == "--typed-corpus" && kind == "master" {
            typed_corpus = true;
            remaining = arguments;
            continue;
        }
        let (value, arguments) = arguments
            .split_first()
            .ok_or_else(|| format!("Missing matrix value for {flag}"))?;
        match flag.as_str() {
            "--jobs" => jobs = value.parse::<usize>()?.max(1),
            "--cache-model" => cache_model = value,
            "--historical-policy" => {
                policy = Some(Policy::parse(value)?);
            }
            _ => return Err(format!("Invalid matrix option: {flag}").into()),
        }
        remaining = arguments;
    }
    if typed_corpus && policy.is_some() {
        return Err("Select either the typed corpus or a historical obligation policy".into());
    }
    let mut cases = BTreeMap::new();
    if kind == "master" {
        for (label, path) in inputs
            .as_object()
            .ok_or("Expected labels mapped to master manifests")?
        {
            if label.is_empty()
                || !label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            {
                return Err(format!("Invalid matrix label: {label}").into());
            }
            cases.insert(
                label.clone(),
                Path::new(path.as_str().ok_or("Invalid manifest path")?).canonicalize()?,
            );
        }
    } else {
        for source in inputs
            .as_array()
            .ok_or("Expected an array of checkpoint source paths")?
        {
            let source = Path::new(source.as_str().ok_or("Invalid source path")?).canonicalize()?;
            let checkpoint = source.with_file_name(format!("{}.json", checkpoint_prefix(&source)?));
            let label = sha(&checkpoint)?;
            if cases.insert(label.clone(), source).is_some() {
                return Err(format!("Duplicate checkpoint case: {label}").into());
            }
        }
    }
    if cases.is_empty() {
        return Err("No matrix inputs".into());
    }
    let output = output_directory(Path::new(output))?;
    let jobs = jobs.min(cases.len());
    let tools = [baseline, candidate];
    let entries: Vec<_> = cases.iter().collect();
    let results = thread::scope(|scope| {
        let workers: Vec<_> = (0..jobs)
            .map(|worker| {
                let (entries, output, tools) = (&entries, &output, &tools);
                scope.spawn(move || {
                    entries
                        .iter()
                        .skip(worker)
                        .step_by(jobs)
                        .map(|(label, path)| {
                            let case = output.join(label);
                            let result = if kind == "master" {
                                master_case(path, &case, tools, policy, typed_corpus)
                            } else {
                                checkpoint_case(path, &case, tools, cache_model, policy)
                            };
                            (
                                label.to_string(),
                                result.unwrap_or_else(|error| json!({"error": error.to_string()})),
                            )
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("Matrix worker panicked"))
            .collect::<BTreeMap<_, _>>()
    });
    write(&output.join("results.json"), &json!(results))?;
    if typed_corpus {
        write(
            &output.join("summary.json"),
            &json!({
                "executables_sha256": {"baseline":sha(&tools[0])?, "candidate":sha(&tools[1])?},
                "cases":results
            }),
        )?;
    }
    if results.values().any(|case| case.get("error").is_some()) {
        return Err("One or more matrix cases failed. Inspect results.json.".into());
    }
    println!("{} matched {kind} cases", results.len());
    Ok(())
}

fn archive_master(manifest: &Path, destination: &Path) -> Result<()> {
    let data = read(manifest)?;
    let parent = manifest.parent().ok_or("Invalid manifest directory")?;
    let mut members = BTreeSet::from([
        data["source"].as_str().ok_or("Missing source member")?,
        data["semantic_ir"].as_str().ok_or("Missing IR member")?,
    ]);
    for member in data["messages"]
        .as_object()
        .ok_or("Missing message members")?
        .values()
    {
        members.insert(member.as_str().ok_or("Invalid message member")?);
    }
    fs::create_dir(destination)?;
    fs::copy(manifest, destination.join("manifest.json"))?;
    for member in members {
        let relative = Path::new(member);
        if !relative
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(format!("Invalid master member: {member}").into());
        }
        let source = parent.join(relative).canonicalize()?;
        if !source.starts_with(parent) {
            return Err(format!("Master member escapes collection: {member}").into());
        }
        let target = destination.join(relative);
        fs::create_dir_all(target.parent().ok_or("Missing member directory")?)?;
        fs::copy(source, target)?;
    }
    Ok(())
}

fn master_case(
    manifest: &Path,
    case: &Path,
    tools: &[PathBuf; 2],
    policy: Option<Policy>,
    typed_corpus: bool,
) -> Result<Value> {
    fs::create_dir(case)?;
    let input = case.join("master");
    archive_master(manifest, &input)?;
    let hashes = inventory(&input)?;
    if policy.is_some() || typed_corpus {
        write(&case.join("input-hashes.json"), &json!(hashes))?;
    }
    let mut reports = Vec::new();
    let mut inventories = Vec::new();
    for (revision, tool) in ["baseline", "candidate"].into_iter().zip(tools) {
        let output = case.join(revision);
        let log = case.join(format!("{revision}.log"));
        let start = Instant::now();
        let exit = run(
            Command::new(tool)
                .arg("--generate-from-json")
                .arg(input.join("manifest.json"))
                .arg("--output")
                .arg(&output),
            &log,
        )?;
        let files = if output.exists() {
            inventory(&output)?
        } else {
            BTreeMap::new()
        };
        write(
            &case.join(format!("{revision}-output-hashes.json")),
            &json!(files),
        )?;
        let mut report = json!({"exit": exit, "seconds": start.elapsed().as_secs_f64(), "output_files": files.len()});
        if exit != 0 {
            report["diagnostic"] = json!(
                fs::read_to_string(log)?
                    .trim_end()
                    .lines()
                    .last()
                    .unwrap_or("")
            );
        } else {
            let counts = &read(&output.join("manifest.json"))?["counts"];
            check_counts(counts)?;
            report["counts"] = counts.clone();
        }
        inventories.push(files);
        reports.push(report);
    }
    if reports[0]["exit"] != reports[1]["exit"]
        || reports[0]["diagnostic"] != reports[1]["diagnostic"]
    {
        return Err("Master exits or diagnostics differed".into());
    }
    if let Some(policy) = policy {
        return historical_snapshot::case(case, policy);
    }
    if typed_corpus {
        if hashes != inventory(&input)? {
            return Err("Saved master input changed".into());
        }
        return corpus::summarize(case, reports);
    }
    if hashes != inventory(&input)? || inventories[0] != inventories[1] {
        return Err("Master input changed or publication files differed".into());
    }
    if reports[0]["exit"] != 0
        && !reports[0]["diagnostic"]
            .as_str()
            .is_some_and(|s| s.contains("Invalid original payload obligation witnesses"))
    {
        return Err("Unexpected master rejection".into());
    }
    Ok(json!({"input_hashes": hashes, "baseline": reports[0], "candidate": reports[1]}))
}

fn checkpoint_case(
    source: &Path,
    case: &Path,
    tools: &[PathBuf; 2],
    cache_model: &str,
    policy: Option<Policy>,
) -> Result<Value> {
    fs::create_dir(case)?;
    let mut reports = Vec::new();
    let mut inventories = Vec::new();
    let mut historical = Vec::new();
    for (revision, tool) in ["baseline", "candidate"].into_iter().zip(tools) {
        let output = case.join(revision);
        let inputs = copy_input(source, &output, true, false)?;
        let document = output.join(source.file_name().ok_or("Missing source name")?);
        let provider = Provider::start(|_| Response::error(503, "Offline inference attempted"))?;
        let config_dir = output.join("config");
        fs::create_dir(&config_dir)?;
        let config = config_dir.join("offline.json");
        write(
            &config,
            &provider_config(&provider.endpoint(), "offline", "offline"),
        )?;
        let audit = output.join("audit.json");
        let mut command = extraction(tool, &document, &config, &audit, cache_model, true);
        command
            .env("AIFIX_ANALYSIS_ONLY", "0")
            .args(["--document-wide", "generated"]);
        let start = Instant::now();
        let exit = run(&mut command, &output.join("run.log"))?;
        if exit != 0 || provider.requests() != 0 {
            return Err(format!(
                "{revision} checkpoint exit {exit}, provider requests {}",
                provider.requests()
            )
            .into());
        }
        for (name, hash) in &inputs {
            if sha(&output.join(name))? != *hash || sha(&source.with_file_name(name))? != *hash {
                return Err(format!("Checkpoint input changed: {name}").into());
            }
        }
        let manifest = read(&output.join("generated/manifest.json"))?;
        let counts = &manifest["counts"];
        check_counts(counts)?;
        let master_name = format!(
            "{}_messages-json-ir",
            source
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or("Invalid source name")?
        );
        if policy.is_some() {
            historical.push((manifest.clone(), load_master(&output.join(master_name))?));
        } else {
            inventories.push((
                inventory(&output.join("generated"))?,
                inventory(&output.join(master_name))?,
                sha(&output.join("audit.json.semantic-ir.json"))?,
            ));
        }
        reports.push(
            json!({"counts": counts, "seconds": start.elapsed().as_secs_f64(),
            "provider_calls": provider.requests(), "input_hashes": inputs}),
        );
    }
    if let Some(policy) = policy {
        return historical_checkpoint(
            policy,
            &historical,
            &fs::read_to_string(source)?,
            &reports[0]["input_hashes"],
        );
    }
    if inventories[0] != inventories[1] {
        return Err("Checkpoint IR, JSON master or verified publication files differed".into());
    }
    Ok(json!({"baseline": reports[0], "candidate": reports[1]}))
}

fn historical_checkpoint(
    policy: Policy,
    historical: &[(Value, Master)],
    source: &str,
    hashes: &Value,
) -> Result<Value> {
    let [(before, old), (after, new)] = historical else {
        return Err("Both historical checkpoint publications are required".into());
    };
    let scopes = verified_scopes(after);
    if old.source != source
        || new.source != source
        || verified_scopes(before) != scopes
        || old.ir["message_index"] != new.ir["message_index"]
    {
        return Err("Historical checkpoint changed source, owners or verified scopes".into());
    }
    compare_graph(policy, &old.ir, &new.ir, source)?;
    let old = &old.ir["message_semantics"];
    let new = &new.ir["message_semantics"];
    let changes = compare_records(policy, old, new, after, source)?;
    let old = old.as_object().ok_or("Missing baseline records")?;
    let new = new.as_object().ok_or("Missing candidate records")?;
    let mut codecs: Vec<_> = entries(&after["messages"])
        .map(|(_, row)| row)
        .filter(|row| row["scopes"]["text_frame_codec"]["independent_verification"] == "verified")
        .flat_map(|row| values(&row["names"]).filter_map(Value::as_str))
        .collect();
    codecs.sort_unstable();
    Ok(json!({
        "input_hashes": hashes,
        "verified_scopes": scopes.len(),
        "verified_codecs": codecs,
        "previous_records": old.len(),
        "candidate_records": new.len(),
        "added_records": new.keys().filter(|key| !old.contains_key(*key)).collect::<Vec<_>>(),
        "revised_findings": changes,
        "withdrawn_records": [],
        "provider_calls": 0,
        "provider_calls_by_revision": {"baseline":0, "candidate":0}
    }))
}

pub(super) fn archived_checkpoints(args: &[String]) -> Result<()> {
    let [policy, cases, original_report] = args else {
        return Err("Usage: historical-checkpoints POLICY CASES ORIGINAL_REPORT".into());
    };
    let policy = Policy::parse(policy)?;
    let cases = Path::new(cases);
    let originals = read(Path::new(original_report))?;
    let mut results = BTreeMap::new();
    for (name, original) in entries(&originals) {
        if name.len() != 64 || !name.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("Invalid checkpoint archive case label".into());
        }
        let mut publications = Vec::new();
        let mut source = String::new();
        for side in ["baseline", "candidate"] {
            let folder = cases.join(name).join(side);
            let document = document(&folder)?;
            let checkpoint =
                document.with_file_name(format!("{}.json", checkpoint_prefix(&document)?));
            if sha(&checkpoint)? != *name || original["provider_calls"] != 0 {
                return Err(
                    format!("Original checkpoint or offline evidence differs for {name}").into(),
                );
            }
            for (file, digest) in entries(&original["input_hashes"]) {
                if Path::new(file).file_name().and_then(|name| name.to_str()) != Some(file)
                    || sha(&folder.join(file))? != text(digest)?
                {
                    return Err(
                        format!("Original archived input hash differs for {name}/{file}").into(),
                    );
                }
            }
            let report = read(&folder.join("generated/manifest.json"))?;
            check_counts(&report["counts"])?;
            let master = super::field_history::master_folder(&folder)?;
            publications.push((report, load_master(&master)?));
            source = fs::read_to_string(document)?;
        }
        let result =
            historical_checkpoint(policy, &publications, &source, &original["input_hashes"])
                .map_err(|error| format!("{name}: {error}"))?;
        results.insert(name, result);
    }
    println!("{}", serde_json::to_string_pretty(&results)?);
    Ok(())
}

fn check_counts(counts: &Value) -> Result<()> {
    if counts["failed_verification_scopes"] != 0 || counts["llm_code_generation_calls"] != 0 {
        return Err(
            "Independent verification failed or code generation contacted a provider".into(),
        );
    }
    Ok(())
}
