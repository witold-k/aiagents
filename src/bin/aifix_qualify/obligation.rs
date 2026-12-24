// SPDX-License-Identifier: Apache-2.0

use super::{
    consumer,
    fixtures::{Result, output_directory, read, run, write},
    metrics::{entries, load_master, sha_bytes, text, values},
    source_contracts::one,
    source_prose::fixture,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::Command,
};

fn rust_identifier(identifier: &str, first: fn(&u8) -> bool) -> bool {
    let bytes = identifier.as_bytes();
    bytes.first().is_some_and(first)
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
}

pub(super) fn api(args: &[String]) -> Result<()> {
    let [batch, output] = args else {
        return Err("Usage: obligation-api BATCH OUTPUT".into());
    };
    let batch = Path::new(batch).canonicalize()?;
    let output = output_directory(Path::new(output))?;
    let report = read(&batch.join("manifest.json"))?;
    let package = &report["cargo_crate"];
    let library = batch.join(text(&package["path"])?).canonicalize()?;
    let metadata = read(&library.join("generation.json"))?;
    let scopes = &metadata["scopes"];
    let by_name = |name| {
        one(
            entries(scopes)
                .map(|(_, scope)| scope)
                .filter(move |scope| {
                    scope["scope"] == "text_frame_codec" && scope["wire_selector"]["value"] == name
                }),
            "text frame selector",
        )
    };
    let mut imports = String::new();
    for (name, alias) in [
        ("M", "mute"),
        ("a", "interval"),
        ("c", "timing"),
        ("B", "frequency"),
        ("P", "polarization"),
    ] {
        let path = text(&by_name(name)?["public_api"])?;
        if path
            .split("::")
            .any(|part| !rust_identifier(part, u8::is_ascii_alphabetic))
        {
            return Err(format!("Invalid public Rust path for {name}").into());
        }
        imports.push_str(&format!("use protocol::{path} as {alias};\n"));
    }
    let polarization = by_name("P")?;
    let primary: BTreeMap<_, _> = entries(&polarization["parameter_types"])
        .filter(|(_, field)| field["wire_binding"]["kind"] == "position")
        .map(|(_, field)| {
            Ok((
                field["wire_binding"]["index"]
                    .as_u64()
                    .ok_or("Missing positional index")?,
                text(&field["outgoing_rust_type"])?,
            ))
        })
        .collect::<Result<_>>()?;
    if primary.keys().copied().collect::<Vec<_>>() != [0, 1]
        || !primary
            .values()
            .all(|kind| rust_identifier(kind, u8::is_ascii_uppercase))
    {
        return Err("Unexpected primary polarization type bindings".into());
    }
    imports.push_str(&format!(
        "use polarization::{{{} as PrimaryRx, {} as PrimaryTx}};\n",
        primary[&0], primary[&1]
    ));
    let frequency = by_name("B")?;
    let getter = one(
        entries(&frequency["parameter_types"])
            .filter(|(_, field)| {
                field["wire_binding"]["prefix"] == "rx"
                    && field["wire_binding"]["kind"] == "indexed_key"
            })
            .map(|(id, _)| id.rsplit("::").next().unwrap()),
        "indexed frequency accessor",
    )?;
    if !rust_identifier(getter, u8::is_ascii_lowercase) {
        return Err("Invalid indexed accessor".into());
    }
    let original = fs::read_to_string(fixture("obligation_typed_api.rs"))?;
    let tests = output_directory(&output.join("oracles"))?;
    fs::write(
        tests.join("source.rs"),
        format!(
            "{imports}{}",
            original.replace("decoded.rx().get", &format!("decoded.{getter}().get"))
        ),
    )?;
    let consumer = output.join("consumer");
    consumer::execute(&[
        tests.display().to_string(),
        consumer.display().to_string(),
        "5".into(),
        format!("protocol={}", batch.display()),
    ])?;
    fs::create_dir(consumer.join("src"))?;
    let module = text(&by_name("M")?["public_api"])?;
    let controls = [
        ("missing-mute-operand", "mute::Message::new(None)", "E0061"),
        ("wrong-mute-type", "mute::Message::new(None, None)", "E0308"),
        (
            "invented-mute-variant",
            "mute::TxMuteState::Enable",
            "E0599",
        ),
    ];
    let mut results = BTreeMap::new();
    for (name, expr, error) in controls {
        let source =
            format!("use protocol::{module} as mute;\npub fn invalid() {{ let _ = {expr}; }}\n");
        let control = output_directory(&output.join(name))?;
        fs::copy(consumer.join("Cargo.toml"), control.join("Cargo.toml"))?;
        fs::create_dir(control.join("src"))?;
        fs::write(control.join("src/lib.rs"), source)?;
        let log = control.join("cargo.log");
        let exit = run(
            Command::new("cargo")
                .current_dir(&control)
                .env("CARGO_TARGET_DIR", consumer.join("target"))
                .args(["check", "--offline", "--color", "never"]),
            &log,
        )?;
        if exit == 0 || !fs::read_to_string(log)?.contains(&format!("error[{error}]")) {
            return Err(format!("{expr} must fail with {error}").into());
        }
        results.insert(name, json!({"expression":expr,"error":error,"exit":exit}));
    }
    write(
        &output.join("results.json"),
        &json!({"runtime_checks":5,"compile_fail":results}),
    )
}

fn source_spans<'a>(record: &Value, source: &'a str) -> Result<Vec<(usize, usize, &'a str)>> {
    values(&record["evidence"])
        .map(|reference| {
            let tag = text(reference)?;
            let (a, b) = tag
                .strip_prefix("evidence:")
                .and_then(|span| span.split_once(':'))
                .ok_or("Invalid source evidence reference")?;
            let (a, b) = (a.parse::<usize>()?, b.parse::<usize>()?);
            Ok((
                a,
                b,
                source
                    .get(a..b)
                    .filter(|quote| !quote.is_empty())
                    .ok_or("Invalid source evidence range")?,
            ))
        })
        .collect()
}

fn witnesses(record: &Value, source: &str) -> Result<String> {
    Ok(source_spans(record, source)?
        .into_iter()
        .map(|(_, _, quote)| quote)
        .collect::<Vec<_>>()
        .join(" "))
}

pub(super) fn records(args: &[String]) -> Result<()> {
    let [master, batch, validator, output] = args else {
        return Err("Usage: obligation-records MASTER BATCH CONTEXT_BIN OUTPUT".into());
    };
    let master = Path::new(master);
    let output = output_directory(Path::new(output))?;
    let manifest = read(&master.join("manifest.json"))?;
    let collection = load_master(master)?;
    let source = &collection.source;
    let original = &collection.ir;
    let report = read(&Path::new(batch).join("manifest.json"))?;
    let records = &original["message_semantics"];
    let mut subjects = BTreeMap::new();
    for (id, row) in entries(&report["messages"]) {
        for name in values(&row["names"]) {
            subjects.insert(text(name)?, format!("message_semantic:{id}:"));
        }
    }
    let owned = |name, kind| -> Result<Vec<_>> {
        let prefix: &String = subjects.get(name).ok_or("Missing source owner")?;
        Ok(entries(records)
            .filter(|(id, record)| {
                id.starts_with(prefix) && record["finding"]["fact"]["kind"] == kind
            })
            .collect())
    };
    let times = owned("c", "time_quantity")?;
    let mut indices = BTreeSet::new();
    let mut disputed = BTreeSet::new();
    for (_, record) in &times {
        let fact = &record["finding"]["fact"];
        let id = text(&fact["parameter"])?;
        disputed.insert(id);
        let parameter = &records[id]["finding"]["fact"];
        indices.insert(
            parameter["binding"]["index"]
                .as_u64()
                .ok_or("Missing time index")?,
        );
        if !parameter["unit"].is_null()
            || fact["epoch_based"] != true
            || fact["source_reference"] != "UTC or GPS epochal"
            || !witnesses(record, source)?.contains("UTC or GPS epochal")
        {
            return Err(format!("Invalid original timestamp: {id}").into());
        }
    }
    if times.len() != 4 || indices != BTreeSet::from([0, 1, 2, 3]) {
        return Err("Unexpected original timestamp positions".into());
    }
    let rate = one(
        owned("c", "parameter")?
            .into_iter()
            .map(|(_, r)| &r["finding"]["fact"])
            .filter(|field| field["binding"]["index"] == 4),
        "defaulted time rate",
    )?;
    if rate["value"]["kind"] != "logical_integer"
        || rate["unit"] != "Hertz"
        || rate["default"] != json!({"kind":"integer","value":0})
        || rate["presence"]["kind"] != "optional"
    {
        return Err("Defaulted time rate differs".into());
    }
    let (meaning_id, meaning) = one(
        owned("M", "enumeration_meanings")?.into_iter(),
        "mute state meanings",
    )?;
    let example = "M txMuteState=enable";
    let example_start = source
        .find(example)
        .ok_or("Missing original illustrative frame")?;
    let field_offset = example_start + example.find("enable").unwrap();
    let (observation_id, observation) = owned("M", "illustrative_field_spellings")?
        .into_iter()
        .next()
        .ok_or("Missing illustrative mute spelling")?;
    let quote = witnesses(meaning, source)?;
    if meaning["finding"]["fact"]["labels"] != json!({"0":"unmuted","1":"muted"})
        || !["0 (unmuted)", "1 (muted)"]
            .iter()
            .all(|label| quote.contains(label))
        || source_spans(meaning, source)?
            .iter()
            .any(|&(a, b, _)| a <= example_start && example_start < b)
        || !values(&observation["finding"]["fact"]["observations"])
            .any(|row| *row == json!({"start_byte":field_offset,"spelling":"enable"}))
        || !values(&observation["requires"]).any(|item| item == meaning_id)
    {
        return Err("Mute meanings and illustrative wire spelling were conflated".into());
    }
    let (domain_id, domain) = owned("w", "named_value_domain")?
        .into_iter()
        .find(|(_, row)| row["finding"]["fact"]["key"] == "leapNotify")
        .ok_or("Missing lowercase named-value domain")?;
    if !values(&domain["finding"]["fact"]["values"]).any(|item| item == "notInSync")
        || !witnesses(domain, source)?.contains("notInSync = Not in sync")
        || !owned("W", "named_value_domain")?.is_empty()
    {
        return Err("Case-sensitive named-value domain changed".into());
    }
    let uppercase = subjects.get("W").ok_or("Missing uppercase W")?;
    let mut conflict = None;
    for (_, record) in entries(records).filter(|(key, row)| {
        key.starts_with(uppercase) && row["finding"]["status"] == "conflicting"
    }) {
        let quote = witnesses(record, source)?;
        if quote.contains("notinSync") {
            conflict = Some((record, quote));
            break;
        }
    }
    let (conflict, quote) = conflict.ok_or("Missing uppercase named value conflict")?;
    if !quote.contains("notInSync") {
        return Err("Uppercase conflict lacks the alternate spelling".into());
    }
    let name = Path::new(text(&manifest["document"]["name"])?)
        .file_name()
        .ok_or("Missing document filename")?;
    let document = output.join(name);
    fs::write(&document, source)?;
    let inspect = |ir: &Value, label: &str| -> Result<(i32, String)> {
        let snapshot = output.join(format!("{label}.json"));
        write(&snapshot, ir)?;
        let log = output.join(format!("{label}.log"));
        let exit = run(
            Command::new(validator)
                .arg("--inspect-ir")
                .arg(&document)
                .arg(snapshot),
            &log,
        )?;
        Ok((exit, fs::read_to_string(log)?))
    };
    if inspect(original, "unchanged")?.0 != 0 {
        return Err("Original IR failed validation".into());
    }
    let overrides = [
        (meaning_id, "labels", json!({"0":"muted","1":"unmuted"})),
        (domain_id, "key", json!("LeapNotify")),
        (domain_id, "values", json!(["notinSync", "unlisted"])),
        (
            observation_id,
            "observations",
            json!([{"start_byte":field_offset+1,"spelling":"enable"}]),
        ),
        (domain_id, "evidence", meaning["evidence"].clone()),
    ];
    let mut rejected = Vec::new();
    for (id, property, wrong) in overrides {
        let mut ir = original.clone();
        let record = &mut ir["message_semantics"][id];
        if property == "evidence" {
            record["evidence"] = wrong;
        } else {
            record["finding"]["fact"][property] = wrong;
        }
        let (exit, log) = inspect(&ir, property)?;
        if exit == 0 || !log.contains(id) {
            return Err(format!("Altered {id}/{property} was not rejected by the importer").into());
        }
        rejected.push(json!([id, property]));
    }
    let mut ir = original.clone();
    for &id in &disputed {
        ir["message_semantics"][id]["finding"]["fact"]["unit"] = json!("degrees");
    }
    let altered = output.join("altered-units.json");
    write(&altered, &ir)?;
    let copied = output.join("master");
    let generated = output.join("generated");
    if run(
        Command::new(validator)
            .arg("--batch-json")
            .arg(&document)
            .arg(&altered)
            .arg(&copied),
        &output.join("publication.log"),
    )? != 0
        || run(
            Command::new(validator)
                .arg("--generate-from-json")
                .arg(copied.join("manifest.json"))
                .arg("--output")
                .arg(&generated),
            &output.join("generation.log"),
        )? != 0
    {
        return Err("Unit conflict did not reach the publication gate".into());
    }
    let generated = read(&generated.join("manifest.json"))?;
    let withheld = &one(
        entries(&generated["messages"])
            .map(|(_, row)| row)
            .filter(|row| row["names"] == json!(["c"])),
        "withheld lowercase c",
    )?["scopes"]["text_frame_codec"];
    let reason = one(
        values(&withheld["blockers"]).filter(|row| row["requirement"] == "source_payload_units"),
        "source payload units blocker",
    )?;
    if withheld["status"] != "blocked"
        || !withheld["artifact"].is_null()
        || text(&reason["detail"])?
            .split(", ")
            .collect::<BTreeSet<_>>()
            != disputed
    {
        return Err("Altered angular timestamp units did not withhold the exact codec".into());
    }
    write(
        &output.join("results.json"),
        &json!({"source_sha256":sha_bytes(source.as_bytes())?,
        "mute_example_byte_span":[example_start,example_start+example.len()],"mute_normative_witnesses":meaning["evidence"],"time_positions":indices,
        "lowercase_domain_witnesses":domain["evidence"],"uppercase_conflict_witnesses":conflict["evidence"],"rejected_mutations":rejected,
        "blocked_angular_time_parameters":disputed}),
    )
}
