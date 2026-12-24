// SPDX-License-Identifier: Apache-2.0

use super::{
    consumer,
    field_history::{master_folder, snapshot_independent_metadata, verified_scopes},
    fixtures::{Result, document, inventory, output_directory, read, write},
    ledger::linked_record,
    metrics::{Master, entries, load_master, text, values},
    source_prose::fixture,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

struct Publication {
    directory: PathBuf,
    master: PathBuf,
    report: Value,
    package: PathBuf,
    collection: Master,
}

impl Publication {
    fn open(run: &Path) -> Result<Self> {
        let directory = run.join("document");
        let markdown = document(&directory)?;
        let master = master_folder(&directory)?;
        let collection = load_master(&master)?;
        let audit = read(&run.join("audit.json.semantic-ir.json"))?;
        if audit["message_semantics"] != collection.ir["message_semantics"]
            || fs::read(&markdown)? != collection.source.as_bytes()
        {
            return Err(format!("IR or original bytes differ for {}", directory.display()).into());
        }
        let report = read(&directory.join("generated/manifest.json"))?;
        let package = directory
            .join("generated")
            .join(text(&report["cargo_crate"]["path"])?);
        Ok(Self {
            directory,
            master,
            report,
            package,
            collection,
        })
    }

    fn supported(&self) -> BTreeMap<&str, &Value> {
        entries(&self.collection.ir["message_semantics"])
            .filter_map(|(id, record)| {
                matches!(
                    record["finding"]["status"].as_str(),
                    Some("structural" | "model_supported" | "reviewed")
                )
                .then_some((id.as_str(), record))
            })
            .collect()
    }
}

fn inspect(tool: &str, source: &Path, ir: &Path) -> Result<Output> {
    Ok(Command::new(tool)
        .arg("--inspect-ir")
        .arg(source)
        .arg(ir)
        .stdout(Stdio::null())
        .output()?)
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [tool, previous, current, output] = args else {
        return Err("Usage: field-conditions CONTEXT_BIN PREVIOUS_RUN CURRENT_RUN OUTPUT".into());
    };
    let output = output_directory(Path::new(output))?;
    let previous = Publication::open(Path::new(previous))?;
    let current_run = Path::new(current);
    let current = Publication::open(current_run)?;
    let source = &current.collection.source;
    let ir = &current.collection.ir;
    let scopes = verified_scopes(&current.report);
    if previous.collection.source != *source
        || scopes != verified_scopes(&previous.report)
        || snapshot_independent_metadata(&previous.package, &previous.master.join("manifest.json"))?
            != snapshot_independent_metadata(
                &current.package,
                &current.master.join("manifest.json"),
            )?
    {
        return Err("Source, verified scopes or stable package metadata changed".into());
    }
    let old = previous.supported();
    let new = current.supported();
    if old.iter().any(|(key, value)| new.get(key) != Some(value)) {
        return Err("A previously admitted property changed".into());
    }
    let additions: BTreeMap<_, _> = new
        .into_iter()
        .filter(|(key, _)| !old.contains_key(key))
        .collect();
    let w = "message_semantic:entity:120709";
    let r = "message_semantic:entity:81733";
    let q = "message_semantic:entity:111839";
    let unit = |subject, label, name| json!({"kind":"documented_field_unit","message":subject,"label":label,"unit":name});
    let time = format!("{w}:source_field_unit:time");
    let interval = format!("{r}:source_named_unit:reportingInterval");
    let once = format!("{r}:single_response_on_omission:reportingInterval:entity:111839");
    let expectations = [
        (
            format!("{w}:location_valid"),
            "entity:120709",
            json!({"kind":"parameter","message":w,"binding":{"kind":"position","index":0},"value":{"kind":"integer_enumeration","values":[0,1]},
            "presence":{"kind":"required"},"unit":null}),
            &["binary Location Valid:1 - valid0 - invalid"][..],
        ),
        (
            time.clone(),
            "entity:120709",
            unit(w, "time", "seconds since the GPS epoch"),
            &[
                "4 (minimum)",
                "float time (GPS seconds) time in seconds since the GPS epoch.",
            ][..],
        ),
        (
            interval.clone(),
            "entity:81733",
            unit(r, "reportingInterval", "seconds"),
            &[
                "Max ESD Reporting Interval (reportingInterval)",
                "reportingInterval=",
                "Interval (in seconds)",
            ][..],
        ),
        (
            once.clone(),
            "entity:81733",
            json!({"kind":"single_response_on_omission","request":r,"key":"reportingInterval","response":q}),
            &[
                "If no reporting interval (reportingInterval) is specified, the antenna will report back only once.",
                "If this parameter is omitted, the antenna will respond only once.",
                "reportingInterval=",
                "The reporting interval of this message from the Antenna is configured with the",
            ][..],
        ),
    ];
    if additions.keys().copied().collect::<BTreeSet<_>>()
        != expectations
            .iter()
            .map(|(key, _, _, _)| key.as_str())
            .collect()
    {
        return Err(format!("Unexpected source fact additions: {:?}", additions.keys()).into());
    }
    let manifest = read(&current.master.join("manifest.json"))?;
    for (key, owner, expected, witnesses) in &expectations {
        let component = read(&current.master.join(text(&manifest["messages"][owner])?))?;
        let fact = linked_record(ir, &component, key, source)?;
        let mut excerpts = Vec::new();
        for reference in values(&fact["evidence"]) {
            let reference = text(reference)?;
            let (start, end) = reference
                .strip_prefix("evidence:")
                .and_then(|span| span.split_once(':'))
                .ok_or("Malformed evidence offset")?;
            excerpts.push(
                source
                    .get(start.parse::<usize>()?..end.parse::<usize>()?)
                    .ok_or("Invalid UTF-8 evidence range")?,
            );
        }
        if fact["finding"]["fact"] != *expected
            || !witnesses
                .iter()
                .all(|witness| excerpts.iter().any(|quote| quote.contains(witness)))
        {
            return Err(format!("Original field fact or evidence changed: {key}").into());
        }
    }
    let old = inventory(&previous.package)?;
    let new = inventory(&current.package)?;
    let changed: BTreeSet<_> = old
        .keys()
        .chain(new.keys())
        .filter(|key| old.get(*key) != new.get(*key))
        .collect();
    if changed
        .iter()
        .any(|path| !matches!(path.as_str(), "README.md" | "generation.json"))
    {
        return Err(format!("Unexpected package changes: {changed:?}").into());
    }
    let markdown = document(&current.directory)?;
    if !inspect(
        tool,
        &markdown,
        &current_run.join("audit.json.semantic-ir.json"),
    )?
    .status
    .success()
    {
        return Err("Candidate reader rejected the untouched IR".into());
    }
    let mutations = [
        (&time, Some("unit"), "seconds", "short_epoch"),
        (
            &interval,
            Some("label"),
            "ReportingInterval",
            "case_changed_key",
        ),
        (&once, Some("response"), w, "different_operative_response"),
        (
            &once,
            None,
            "evidence:82862:83092",
            "missing_omission_witness",
        ),
        (
            &time,
            None,
            "evidence:121243:121789",
            "missing_timestamp_column",
        ),
    ];
    let mut negative = BTreeMap::new();
    for (key, property, value, name) in mutations {
        let mut mutated = ir.clone();
        let record = &mut mutated["message_semantics"][key];
        if let Some(property) = property {
            record["finding"]["fact"][property] = json!(value);
        } else {
            let evidence = record["evidence"]
                .as_array_mut()
                .ok_or("Missing emission evidence")?;
            let position = evidence
                .iter()
                .position(|item| item == value)
                .ok_or("Missing original mutation target")?;
            evidence.remove(position);
        }
        let path = output.join(format!("{name}.json"));
        write(&path, &mutated)?;
        let result = inspect(tool, &markdown, &path)?;
        let stderr = String::from_utf8(result.stderr)?;
        if result.status.success() || !stderr.contains(key) {
            return Err(format!("{name}: validator did not reject {key}: {stderr}").into());
        }
        negative.insert(name, stderr.trim().to_owned());
    }
    let tests = output_directory(&output.join("oracles"))?;
    fs::copy(
        fixture("semantic-field-controls.rs"),
        tests.join("source.rs"),
    )?;
    consumer::execute(&[
        tests.display().to_string(),
        output.join("consumer").display().to_string(),
        "3".into(),
        format!(
            "open_amip_standard_version_1_17_revision_f_messages={}",
            current.directory.join("generated").display()
        ),
    ])?;
    write(
        &output.join("results.json"),
        &json!({"additions":additions,"verified_scopes":scopes,"crate_files":new.len(),
        "changed_crate_files":changed,"mutations":negative,"external_consumer":"3 passed"}),
    )
}
