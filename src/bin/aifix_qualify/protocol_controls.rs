// SPDX-License-Identifier: Apache-2.0

use super::{
    field_history::verified_scopes,
    fixtures::*,
    metrics::{entries, integer, load_master, sha_bytes, text, values},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::Command,
};

pub fn nested_offsets(args: &[String]) -> Result<()> {
    let (master, legacy) = match args {
        [master] => (master, false),
        [master, flag] if flag == "--expected-legacy-failure" => (master, true),
        _ => return Err("Usage: nested-offsets MASTER [--expected-legacy-failure]".into()),
    };
    let master = Path::new(master).canonicalize()?;
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../tests/qualification/fixtures/revision-f-nested-offsets.json"
    ))?;
    let index = read(&master.join("manifest.json"))?;
    let data = load_master(&master)?;
    if sha_bytes(data.source.as_bytes())? != text(&fixture["source_sha256"])? {
        return Err("Nested offset fixture refers to different source bytes".into());
    }
    let mut witnesses = BTreeSet::new();
    let mut rows = String::new();
    for span in values(&fixture["spans"]) {
        let start = usize::try_from(integer(&span[0])?)?;
        let end = usize::try_from(integer(&span[1])?)?;
        rows.push_str(
            data.source
                .get(start..end)
                .ok_or("Invalid nested source span")?,
        );
        witnesses.insert(format!("evidence:{start}:{end}"));
    }
    for key in values(&fixture["printed_keys"]) {
        if !rows.contains(&format!("{}=", text(key)?)) {
            return Err("Missing printed offset key".into());
        }
    }
    let owner = text(&fixture["owner"])?;
    let path = master
        .join(text(&index["messages"][owner])?)
        .canonicalize()?;
    if !path.starts_with(&master) {
        return Err("Offset component outside its master".into());
    }
    let message = read(&path)?;
    let mut rejected = Vec::new();
    for (label, _) in entries(&fixture["claims"]) {
        let key = format!("message_semantic:{owner}:{label}");
        let record = &data.ir["message_semantics"][&key];
        if &message["message_semantics"][&key] != record {
            return Err(format!("Message differs from shared offset record: {key}").into());
        }
        let finding = &record["finding"];
        if matches!(
            finding["status"].as_str(),
            Some("structural" | "reviewed" | "model_supported")
        ) && finding["fact"]["binding"]
            == json!({"kind":"position","index":fixture["unsupported_position"]})
        {
            let evidence = values(&record["evidence"])
                .map(|value| Ok(text(value)?.to_owned()))
                .collect::<Result<BTreeSet<_>>>()?;
            if evidence != witnesses {
                return Err(format!("Unexpected source witnesses for {key}").into());
            }
            rejected.push(label);
        }
    }
    let expected: Vec<_> = if legacy {
        entries(&fixture["claims"])
            .map(|(label, _)| label)
            .collect()
    } else {
        Vec::new()
    };
    if rejected != expected {
        return Err(format!("Unexpected positional offset bindings: {rejected:?}").into());
    }
    println!(
        "{}",
        json!({"expected_legacy_failure":legacy,"observed_unsupported_bindings":rejected})
    );
    Ok(())
}

pub fn mixed_presence(args: &[String]) -> Result<()> {
    let [tool, output] = args else {
        return Err("Usage: mixed-presence CONTEXT_BIN OUTPUT".into());
    };
    let tool = Path::new(tool).canonicalize()?;
    let output = output_directory(Path::new(output))?;
    let inputs = output.join("input");
    fs::create_dir(&inputs)?;
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/qualification/fixtures/fresh-mixed-presence.tar.xz");
    if run(
        Command::new("tar")
            .arg("-xJf")
            .arg(fixture)
            .arg("-C")
            .arg(&inputs),
        &output.join("extract.log"),
    )? != 0
    {
        return Err("Could not extract the historical mixed-presence fixture".into());
    }
    let document = document(&inputs)?;
    let source = fs::read_to_string(&document)?;
    if sha(&document)? != "03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81" {
        return Err("Mixed-presence fixture refers to different source bytes".into());
    }
    let published = output.join("master");
    let generated = output.join("generated");
    if run(
        Command::new(&tool).arg("--batch-json").args([
            &document,
            &inputs.join("semantic-ir.json"),
            &published,
        ]),
        &output.join("publish.log"),
    )? != 0
        || run(
            Command::new(&tool)
                .arg("--generate-from-json")
                .arg(published.join("manifest.json"))
                .arg("--output")
                .arg(&generated),
            &output.join("generate.log"),
        )? != 0
    {
        return Err("Cannot publish the historical mixed-presence fixture".into());
    }
    let report = read(&generated.join("manifest.json"))?;
    let entries_l: Vec<_> = entries(&report["messages"])
        .filter(|(_, row)| row["names"] == json!(["L"]))
        .collect();
    let [(entity, row)] = entries_l.as_slice() else {
        return Err("Expected one L projection".into());
    };
    let scope = &row["scopes"]["text_frame_codec"];
    if !scope["artifact"].is_null()
        || scope["status"] != "blocked"
        || row["source_payload_gaps"]["named_presence"] != json!(["faultStatus", "networkStatus"])
    {
        return Err("Mixed-presence conflict unexpectedly published a codec".into());
    }
    let data = load_master(&published)?;
    if data.source != source {
        return Err("Mixed-presence publication changed the original source".into());
    }
    let prefix = format!("message_semantic:{entity}:");
    let mut citations = Vec::new();
    for span in values(
        &data.ir["message_semantics"][format!("{prefix}source_named_presence_issue")]["evidence"],
    ) {
        let parts: Vec<_> = text(span)?.split(':').collect();
        let ["evidence", left, right] = parts.as_slice() else {
            return Err("Invalid presence issue evidence key".into());
        };
        let (start, end) = (left.parse::<usize>()?, right.parse::<usize>()?);
        let source = source
            .get(start..end)
            .filter(|s| !s.is_empty())
            .ok_or("Invalid original evidence range")?;
        citations.push(source);
    }
    for needed in [
        [
            "RX Lock State: binary",
            "binary TX Enable:",
            "(optional)networkStatus=",
            "faultStatus=",
        ]
        .as_slice(),
        [
            "(Optional key-value format parameters)",
            "(networkStatus)",
            "(faultStatus)",
        ]
        .as_slice(),
    ] {
        if !citations
            .iter()
            .any(|quote| needed.iter().all(|needle| quote.contains(needle)))
        {
            return Err("Missing original mixed-presence witness".into());
        }
    }
    for key in ["faultStatus", "networkStatus"] {
        if data.ir["message_semantics"][format!("{prefix}{key}")]["finding"]["fact"]["presence"]["kind"]
            != "required"
        {
            return Err(format!("Original rejected presence binding was rewritten: {key}").into());
        }
    }
    let scopes = verified_scopes(&report);
    let mut names = BTreeSet::new();
    for (owner, kind) in &scopes {
        if kind == "text_frame_codec"
            && let Some(owner) = owner
        {
            for name in values(&report["messages"][owner]["names"]) {
                names.insert(text(name)?);
            }
        }
    }
    if names != BTreeSet::from(["A", "B", "E", "F", "G", "K", "M", "P", "S", "a", "c"])
        || report["counts"]["failed_verification_scopes"] != 0
    {
        return Err("The mixed-presence fixture lost unaffected verification scopes".into());
    }
    write(
        &output.join("results.json"),
        &json!({"verified_codecs":names,"original_witnesses":citations,"affected_owner":entity}),
    )
}

pub fn interval_api(args: &[String]) -> Result<()> {
    let (batch, output, old) = match args {
        [batch, output] => (batch, output, false),
        [batch, output, flag] if flag == "--expect-old-api" => (batch, output, true),
        _ => return Err("Usage: interval-api BATCH OUTPUT [--expect-old-api]".into()),
    };
    let batch = Path::new(batch).canonicalize()?;
    let report = read(&batch.join("manifest.json"))?;
    let library = batch
        .join(text(&report["cargo_crate"]["path"])?)
        .canonicalize()?;
    if !library.starts_with(&batch) {
        return Err("Generated package escapes its batch".into());
    }
    let package = if let Some(name) = report["cargo_crate"]["package"].as_str() {
        name.to_owned()
    } else {
        let output = Command::new("cargo")
            .current_dir(&library)
            .args([
                "metadata",
                "--format-version",
                "1",
                "--offline",
                "--no-deps",
            ])
            .output()?;
        if !output.status.success() {
            return Err("Cannot read the legacy Cargo package name".into());
        }
        let metadata: Value = serde_json::from_slice(&output.stdout)?;
        text(&metadata["packages"][0]["name"])?.into()
    };
    let (entity, row) = entries(&report["messages"])
        .find(|(_, row)| {
            row["names"] == json!(["a"]) && !row["scopes"]["wire"]["artifact"].is_null()
        })
        .ok_or("Missing a wire scope")?;
    let generation_path = library.join("generation.json");
    let mut names = BTreeMap::new();
    if generation_path.is_file() {
        let generation = read(&generation_path)?;
        for (name, scope) in
            entries(&generation["scopes"]).filter(|(_, scope)| scope["entity"] == *entity)
        {
            names.insert(text(&scope["scope"])?.to_owned(), name.clone());
        }
    } else {
        for (name, scope) in
            entries(&row["scopes"]).filter(|(_, scope)| !scope["artifact"].is_null())
        {
            names.insert(
                name.clone(),
                format!("messages::{}", text(&scope["artifact"]["module"])?),
            );
        }
    }
    let frame = names
        .get("text_frame_codec")
        .ok_or("Missing a frame scope")?;
    let behavior = names.get("wire").ok_or("Missing a behavior scope")?;
    let output = output_directory(Path::new(output))?;
    let src = output.join("src");
    fs::create_dir(&src)?;
    fs::write(
        output.join("Cargo.toml"),
        format!(
            "[workspace]\n[package]\nname=\"interval_api_check\"\nversion=\"0.0.0\"\nedition=\"2024\"\n[dependencies.protocol]\npackage={}\npath={}\n",
            serde_json::to_string(&package)?,
            serde_json::to_string(&library)?
        ),
    )?;
    let checks = [
        (
            "required-outgoing",
            format!(
                "pub fn interval(m: &protocol::{frame}::Message) -> &protocol::{frame}::Integer {{ m.alive_interval() }}"
            ),
        ),
        (
            "directional-type-identity",
            format!(
                "pub fn same(m: protocol::{frame}::Message) -> protocol::{behavior}::Message {{ m }}"
            ),
        ),
    ];
    let mut outcomes = BTreeMap::new();
    for (name, code) in checks {
        fs::write(src.join("lib.rs"), format!("{code}\n"))?;
        let log = output.join(format!("{name}.log"));
        let exit = run(
            Command::new("cargo").current_dir(&output).args([
                "check",
                "--offline",
                "--color",
                "never",
            ]),
            &log,
        )?;
        if (!old && exit != 0)
            || (old && (exit == 0 || !fs::read_to_string(&log)?.contains("error[E0308]")))
        {
            return Err(format!("Unexpected outcome from {name} compile check").into());
        }
        outcomes.insert(name, exit);
    }
    write(
        &output.join("results.json"),
        &json!({"expected_old_api":old,"checks":outcomes}),
    )
}
