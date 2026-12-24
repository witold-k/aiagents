// SPDX-License-Identifier: Apache-2.0

use super::{
    field_history::{generation_fingerprint, verified_scopes},
    fixtures::*,
    metrics::{entries, integer, load_master, text, values},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn require(test: bool, message: impl FnOnce() -> String) -> Result<()> {
    if test { Ok(()) } else { Err(message().into()) }
}

pub(super) fn semantic_summary(report: &Value) -> Result<Value> {
    fn scope_contract(scope: &mut Value) -> Result<()> {
        let fingerprint = match scope.get("artifact").filter(|item| !item.is_null()) {
            Some(artifact) => artifact["contract_fingerprint"].clone(),
            None => scope["diagnostic_artifact"]["contract_fingerprint"].clone(),
        };
        let object = scope.as_object_mut().ok_or("Invalid generation scope")?;
        for key in [
            "artifact",
            "diagnostic_artifact",
            "source_example_spans",
            "independent_verification",
        ] {
            object.remove(key);
        }
        object.insert("contract_fingerprint".into(), fingerprint);
        Ok(())
    }
    let mut result = report.clone();
    let object = result.as_object_mut().ok_or("Invalid generation report")?;
    for key in ["cargo_crate", "coverage_report", "rust_collection"] {
        object.remove(key);
    }
    result["counts"]
        .as_object_mut()
        .ok_or("Invalid counts")?
        .retain(|key, _| {
            !key.contains("verification") && !key.starts_with("independently_verified")
        });
    for row in result["messages"]
        .as_object_mut()
        .ok_or("Invalid generation owners")?
        .values_mut()
    {
        for scope in row["scopes"]
            .as_object_mut()
            .ok_or("Invalid owner scopes")?
            .values_mut()
        {
            scope_contract(scope)?;
        }
    }
    for scope in result["shared_transport_scopes"]
        .as_object_mut()
        .ok_or("Invalid transport scopes")?
        .values_mut()
    {
        scope_contract(scope)?;
    }
    Ok(result)
}

type SourceVectors = BTreeSet<(Option<String>, String, u64, u64)>;

pub(super) fn source_vectors(report: &Value) -> Result<SourceVectors> {
    let mut vectors = BTreeSet::new();
    for (entity, scopes) in entries(&report["messages"])
        .map(|(key, row)| (Some(key.clone()), &row["scopes"]))
        .chain(std::iter::once((None, &report["shared_transport_scopes"])))
    {
        for (name, scope) in entries(scopes) {
            for span in values(&scope["source_example_spans"]) {
                vectors.insert((
                    entity.clone(),
                    name.clone(),
                    integer(&span["start"])?,
                    integer(&span["end"])?,
                ));
            }
        }
    }
    Ok(vectors)
}

fn tokens(source: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut start = None;
    for (index, character) in source.char_indices() {
        if character.is_alphanumeric() || character == '_' {
            start.get_or_insert(index);
        } else {
            if let Some(start) = start.take() {
                words.push(&source[start..index]);
            }
            if !character.is_whitespace() {
                words.push(&source[index..index + character.len_utf8()]);
            }
        }
    }
    if let Some(start) = start {
        words.push(&source[start..]);
    }
    words
}

fn qualified_type(words: &[&str], name: &str) -> Option<usize> {
    let mut index = 0;
    while words.get(index + 1..index + 3) == Some([":", ":"].as_slice()) {
        index += 3;
    }
    (words.get(index) == Some(&name)).then_some(index + 1)
}

fn dynamic_collection(words: &[&str]) -> bool {
    for index in 0..words.len().saturating_sub(2) {
        if words[index + 1] != "<" {
            continue;
        }
        let parameters = &words[index + 2..];
        let value = match words[index] {
            "Vec" => parameters,
            "BTreeMap" | "HashMap" => {
                let Some(key) = qualified_type(parameters, "String") else {
                    continue;
                };
                if parameters.get(key) != Some(&",") {
                    continue;
                }
                &parameters[key + 1..]
            }
            _ => continue,
        };
        if qualified_type(value, "Value").is_some_and(|end| value.get(end) == Some(&">")) {
            return true;
        }
    }
    false
}

fn fixed_storage(words: &[&str], label: &str) -> Result<()> {
    for (index, pair) in words.windows(2).enumerate() {
        if pair[0] != "pub" || !matches!(pair[1], "struct" | "enum" | "fn" | "type") {
            continue;
        }
        let tail = &words[index + 2..];
        let mut depth = 0;
        let mut end = tail.len();
        for (index, word) in tail.iter().enumerate() {
            match *word {
                "{" if matches!(pair[1], "fn" | "type") => {
                    end = index;
                    break;
                }
                "{" => depth += 1,
                "}" if depth == 1 => {
                    end = index;
                    break;
                }
                "}" => depth -= 1,
                ";" if depth == 0 => {
                    end = index;
                    break;
                }
                _ => {}
            }
        }
        require(!dynamic_collection(&tail[..end]), || {
            format!("{label} exposes dynamic fixed-layout storage")
        })?;
    }
    Ok(())
}

fn validate_parameter(field: &Value, scope: &Value, records: &Value) -> Result<()> {
    let key = text(&field["record"])?;
    let fact = &records[key]["finding"]["fact"];
    if fact["kind"] == "packet_header_roles" {
        let role = &field["wire_binding"];
        let header = &records[text(&fact["header"])?]["finding"]["fact"];
        let widths: BTreeMap<_, _> = values(&header["fields"])
            .map(|segment| Ok((text(&segment["evidence"])?, integer(&segment["width"])?)))
            .collect::<Result<_>>()?;
        let mut width = 0;
        for segment in values(&role["segments"]) {
            width += widths
                .get(text(segment)?)
                .ok_or("Unknown packet header segment")?;
        }
        require(
            values(&fact["roles"]).any(|item| item == role)
                && field["header_record"] == fact["header"]
                && field["width_bits"] == width,
            || format!("Packet header role differs from its record: {key}"),
        )?;
    } else if field.get("wire_literals").is_some() {
        let rule = values(&scope["semantic_records"])
            .filter_map(Value::as_str)
            .any(|id| {
                let frame = &records[id]["finding"]["fact"];
                frame["kind"] == "length_delimited_payload"
                    && frame["terminator"] == field["terminator"]
                    && frame["length_includes_terminator"] == field["length_includes_terminator"]
            });
        let case_sensitive = fact["value"]["case_sensitive"].as_bool().unwrap_or(true);
        require(
            field["wire_literals"] == fact["value"]["values"]
                && field["presence"] == fact["presence"]
                && field["case_sensitive"] == case_sensitive
                && rule,
            || format!("Literal wire contract differs from its record: {key}"),
        )?;
    } else {
        let default = fact["default"]
            .get("value")
            .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned));
        require(
            fact["binding"] == field["wire_binding"]
                && fact["presence"] == field["presence"]
                && fact["unit"] == field["unit"]
                && json!(default) == field["omission_default"],
            || format!("Parameter contract differs from its record: {key}"),
        )?;
    }
    Ok(())
}

pub(super) fn audit_package(work: &Path, master_path: &Path, report: &Value) -> Result<Value> {
    let crate_report = &report["cargo_crate"];
    let metadata_name = text(&crate_report["manifest"])?;
    let metadata_path = work.join(metadata_name).canonicalize()?;
    let work = work.canonicalize()?;
    if !metadata_path.starts_with(&work) {
        return Err("Generation metadata escapes the package".into());
    }
    let metadata = read(&metadata_path)?;
    let members = inventory(&work)?;
    let mut fingerprints = BTreeMap::new();
    let mut sources = BTreeMap::new();
    for path in members.keys().filter(|path| *path != metadata_name) {
        let bytes = fs::read(work.join(path))?;
        fingerprints.insert(path, generation_fingerprint(&bytes));
        if path.starts_with("src/") && path.ends_with(".rs") {
            sources.insert(path.as_str(), String::from_utf8(bytes)?);
        }
    }
    let index = read(master_path)?;
    let master_path_name = Path::new(text(&index["semantic_ir"])?)
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .ok_or("Missing master snapshot name")?;
    require(
        metadata["runtime_api_version"] == 1
            && metadata["fingerprint_algorithm"] == "aifix_length_prefixed_fnv1a64"
            && metadata["file_fingerprints"] == json!(fingerprints)
            && crate_report["path"]
                == format!(
                    "crate_{}",
                    generation_fingerprint(&fs::read(&metadata_path)?)
                )
            && metadata["master_snapshot"] == master_path_name
            && !work.join("target").exists(),
        || "Generated package identity or file fingerprints differ".into(),
    )?;
    let metadata_scopes = &metadata["scopes"];
    let ids = entries(metadata_scopes)
        .map(|(_, scope)| {
            Ok((
                scope["entity"].as_str().map(str::to_owned),
                text(&scope["scope"])?.into(),
            ))
        })
        .collect::<Result<BTreeSet<_>>>()?;
    require(ids == verified_scopes(report), || {
        "Generated package scope inventory differs".into()
    })?;
    let master_folder = master_path.parent().ok_or("Missing master directory")?;
    let master = load_master(master_folder)?;
    let records = &master.ir["message_semantics"];
    let evidence: BTreeMap<_, _> = values(&master.ir["graph"]["nodes"])
        .filter(|node| node["kind"] == "evidence")
        .map(|node| Ok((text(&node["id"])?, node)))
        .collect::<Result<_>>()?;
    let (mut cited_records, mut source_spans, mut parameter_contracts) = (0, 0, 0);
    for (name, scope) in entries(metadata_scopes) {
        let profile = text(&scope["scope"])?;
        let owner_scopes = if let Some(owner) = scope["entity"].as_str() {
            &report["messages"][owner]["scopes"]
        } else {
            &report["shared_transport_scopes"]
        };
        let artifact = &owner_scopes[profile]["artifact"];
        let source = text(&scope["source"])?;
        let test = text(&scope["test"])?;
        require(
            members.contains_key(source)
                && members.contains_key(test)
                && scope["verification"] == "cargo_contract_passed"
                && artifact["verified_crate"] == crate_report["path"]
                && artifact["qualified_scope"]
                    == json!({"module":name,"source":source,"test":test})
                && scope["executable_test"]
                    == format!("{}::contract", name.rsplit("::").next().unwrap()),
            || format!("Executable qualification differs for {name}"),
        )?;
        if let Some(path) = scope["api_tests"].as_str() {
            require(
                members.contains_key(path)
                    && fs::read_to_string(work.join(path))?
                        .matches("```compile_fail")
                        .count() as u64
                        == integer(&scope["compile_fail_cases"])?,
                || format!("Missing compile-fail coverage for {name}"),
            )?;
        }
        for reference in values(&scope["semantic_records"]).map(text) {
            let reference = reference?;
            require(records.get(reference).is_some(), || {
                format!("Unknown semantic record {reference}")
            })?;
            cited_records += 1;
        }
        for (id, span) in entries(&scope["source_evidence"]) {
            let node = evidence
                .get(id.as_str())
                .ok_or_else(|| format!("Unknown scope source evidence {id}"))?;
            let start: usize = integer(&span["start"])?.try_into()?;
            let end: usize = integer(&span["end"])?.try_into()?;
            require(
                node["span"] == *span && master.source.get(start..end) == node["quote"].as_str(),
                || format!("Scope evidence differs from original bytes for {id}"),
            )?;
            source_spans += 1;
        }
        for (_, field) in entries(&scope["parameter_types"]) {
            validate_parameter(field, scope, records)?;
            parameter_contracts += 1;
        }
        if matches!(profile, "text_frame_encoder" | "text_frame_codec") {
            fixed_storage(
                &tokens(
                    sources
                        .get(source)
                        .ok_or("Scope source outside generated Rust")?,
                ),
                name,
            )?;
        }
    }
    let mut definitions = BTreeMap::<&str, Vec<&str>>::new();
    let types = [
        "Integer",
        "UnsignedInteger",
        "Decimal",
        "ParseError",
        "EncodeError",
        "DecodeError",
    ];
    for (path, code) in &sources {
        for pair in tokens(code).windows(2) {
            if matches!(pair[0], "struct" | "enum") && types.contains(&pair[1]) {
                definitions.entry(pair[1]).or_default().push(path);
            }
        }
    }
    for (name, paths) in definitions {
        require(
            paths.len() == 1 && paths[0].split('/').any(|part| part == "runtime"),
            || format!("Duplicate or local shared type {name}: {paths:?}"),
        )?;
    }
    Ok(
        json!({"scopes":ids.len(),"cited_records":cited_records,"source_spans":source_spans,"parameter_contracts":parameter_contracts}),
    )
}

pub fn execute(args: &[String]) -> Result<()> {
    let [tool, master, output, options @ ..] = args else {
        return Err(
            "Usage: typed-codegen TOOL MASTER_MANIFEST OUTPUT [--baseline BATCH] [--message ID]"
                .into(),
        );
    };
    let tool = Path::new(tool).canonicalize()?;
    let master = Path::new(master).canonicalize()?;
    let mut baseline = None;
    let mut message = None;
    for pair in options.chunks(2) {
        match pair {
            [flag, value] if flag == "--baseline" => baseline = Some(Path::new(value)),
            [flag, value] if flag == "--message" => message = Some(value),
            _ => return Err(format!("Invalid typed generation options: {pair:?}").into()),
        }
    }
    let output = output_directory(Path::new(output))?;
    let root = master.parent().ok_or("Missing master parent")?;
    let before = inventory(root)?;
    for folder in ["first", "second"] {
        let mut command = Command::new(&tool);
        command
            .arg("--generate-from-json")
            .arg(&master)
            .arg("--output")
            .arg(output.join(folder));
        if let Some(message) = message {
            command.args(["--message", message]);
        }
        if run(&mut command, &output.join(format!("{folder}.log")))? != 0 {
            return Err(format!("Generation failed for {folder}").into());
        }
    }
    let first = output.join("first");
    require(
        before == inventory(root)? && inventory(&first)? == inventory(&output.join("second"))?,
        || "Master changed or repeated output differs".into(),
    )?;
    let report = read(&first.join("manifest.json"))?;
    if let Some(baseline) = baseline {
        let original = read(&baseline.join("manifest.json"))?;
        require(
            semantic_summary(&original)? == semantic_summary(&report)?
                && source_vectors(&original)?.is_subset(&source_vectors(&report)?)
                && verified_scopes(&original).is_subset(&verified_scopes(&report)),
            || "Saved publication regressed".into(),
        )?;
    }
    let counts = &report["counts"];
    let generated = &report["cargo_crate"];
    require(counts["failed_verification_scopes"] == 0, || {
        "Generated scope verification failed".into()
    })?;
    if generated["status"] == "no_verified_scopes" {
        require(counts["independently_verified_scopes"] == 0, || {
            "Unpublished verified scope".into()
        })?;
        write(&output.join("results.json"), generated)?;
        return Ok(());
    }
    require(
        generated["status"] == "integration_tests_passed"
            && generated["verified_modules"] == counts["independently_verified_scopes"],
        || "Generated Cargo library is unqualified".into(),
    )?;
    let relocated = output.join("relocated");
    copy_tree(&first.join(text(&generated["path"])?), &relocated)?;
    let evidence = audit_package(&relocated, &master, &report)?;
    let target: PathBuf = output.join("cargo-target");
    for (stage, args) in [
        ("fmt", vec!["fmt", "--all", "--", "--check"]),
        ("check", vec!["check", "--all-targets"]),
        (
            "clippy",
            vec!["clippy", "--all-targets", "--", "-D", "warnings"],
        ),
        ("debug", vec!["test", "--all-targets"]),
        ("release", vec!["test", "--release", "--all-targets"]),
        ("doctests", vec!["test", "--doc"]),
    ] {
        let mut command = Command::new("cargo");
        command
            .current_dir(&relocated)
            .env("CARGO_TARGET_DIR", &target)
            .arg(args[0]);
        if stage != "fmt" {
            command.args(["--offline", "--locked"]);
        }
        command.args(&args[1..]);
        if run(&mut command, &output.join(format!("{stage}.log")))? != 0 {
            return Err(format!("Relocated package failed {stage}").into());
        }
    }
    write(
        &output.join("results.json"),
        &json!({"cargo_crate":generated,"source_provenance_audit":evidence}),
    )
}
