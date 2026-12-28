// SPDX-License-Identifier: Apache-2.0

use super::{extraction, fixtures::*, provider::*, provider_config};
use serde_json::json;
use std::{fs, path::Path, process::Command};

pub fn execute(args: &[String]) -> Result<()> {
    let [source, output, options @ ..] = args else {
        return Err("Usage: checkpoint SOURCE OUTPUT [--bin-dir DIR] [--cache-model MODEL] [--expect-incompatible | --expect-invalid-reviews]".into());
    };
    let source = Path::new(source).canonicalize()?;
    let mut bin = Path::new("target/release");
    let mut cache_model = None;
    let mut incompatible = false;
    let mut invalid_reviews = false;
    let mut options = options.iter().map(String::as_str);
    while let Some(option) = options.next() {
        match option {
            "--bin-dir" => bin = Path::new(options.next().ok_or("Missing binary directory")?),
            "--cache-model" => cache_model = Some(options.next().ok_or("Missing cache model")?),
            "--expect-incompatible" => incompatible = true,
            "--expect-invalid-reviews" => invalid_reviews = true,
            _ => return Err(format!("Unknown checkpoint option: {option}").into()),
        }
    }
    if incompatible && invalid_reviews {
        return Err("Choose one expected checkpoint failure".into());
    }
    let bin = bin.canonicalize()?;
    let output = output_directory(Path::new(output))?;
    let work = output.join("document");
    let hashes = copy_input(&source, &work, true, false)?;
    let document = work.join(source.file_name().ok_or("Missing source name")?);
    let provider = Provider::start(|_| Response::error(503, "Offline inference attempted"))?;
    let config_dir = output.join("config");
    fs::create_dir(&config_dir)?;
    let config = config_dir.join("offline.json");
    write(
        &config,
        &provider_config(&provider.endpoint(), "offline", "offline"),
    )?;
    let mut replay = extraction(
        &bin.join("aifix"),
        &document,
        &config,
        &work.join("audit.json"),
        cache_model.unwrap_or_default(),
        true,
    );
    if cache_model.is_none() {
        // Preserve the inherited model namespace when the legacy option is omitted.
        if let Some(value) = std::env::var_os("AIFIX_ASSERTION_CACHE_MODEL") {
            replay.env("AIFIX_ASSERTION_CACHE_MODEL", value);
        } else {
            replay.env_remove("AIFIX_ASSERTION_CACHE_MODEL");
        }
    }
    replay
        .env("AIFIX_ANALYSIS_ONLY", "0")
        .args(["--document-wide", "generated"]);
    for name in [
        "AIFIX_LLM_STRUCTURE",
        "AIFIX_LLM_TABLE_ROLES",
        "AIFIX_SEMANTIC_VERIFY",
        "AIFIX_ASSERTION_VERIFY",
        "AIFIX_RELATION_EXTRACT",
    ] {
        replay.env(name, "1");
    }
    let log = output.join("checkpoint.log");
    let exit = run(&mut replay, &log)?;
    let stem = document
        .file_stem()
        .and_then(|v| v.to_str())
        .ok_or("Invalid source name")?;
    let master = work.join(format!("{stem}_messages-json-ir"));
    let generated = work.join("generated");
    let mut result =
        json!({"input_hashes": hashes, "incompatible_checkpoint_rejected": incompatible});
    if invalid_reviews {
        let diagnostic = fs::read_to_string(&log)?;
        let reasons = [
            "Checkpoint positional review receipts differ from saved decisions",
            "Missing checkpoint positional review receipts",
            "Invalid checkpoint positional review receipts:",
            "Invalid checkpoint positional review fingerprint:",
            "Unbound checkpoint positional review receipts for",
        ];
        let reason = reasons.iter().find(|reason| diagnostic.contains(**reason));
        if exit == 0 || reason.is_none() || generated.exists() || master.exists() {
            return Err(
                "Expected rejection of incomplete positional reviews before publication".into(),
            );
        }
        result["invalid_review_diagnostic"] = json!(reason);
    } else if incompatible {
        let diagnostic = fs::read_to_string(&log)?;
        if exit == 0
            || !diagnostic.contains("FAIL: Checkpoint ")
            || !diagnostic.contains("has schema")
        {
            return Err("Expected an incompatible checkpoint diagnostic".into());
        }
    } else {
        if exit != 0 {
            return Err(
                format!("Checkpoint failed with exit {exit}. Inspect checkpoint.log.").into(),
            );
        }
        let ir = work.join("audit.json.semantic-ir.json");
        let republished = work.join("republished");
        let regenerated = work.join("regenerated");
        let tool = bin.join("aifix_message_context");
        let mut context = Command::new(tool);
        context
            .current_dir(&work)
            .args(["--batch-json"])
            .args([&document, &ir, &republished]);
        if run(&mut context, &output.join("publish.log"))? != 0
            || inventory(&master)? != inventory(&republished)?
        {
            return Err("Saved IR produced different master bytes".into());
        }
        let tool = bin.join("aifix_message_context");
        let mut generation = Command::new(tool);
        generation
            .current_dir(&work)
            .arg("--generate-from-json")
            .arg(master.join("manifest.json"))
            .arg("--output")
            .arg(&regenerated);
        if run(&mut generation, &output.join("generate.log"))? != 0 {
            return Err("Saved master generation failed".into());
        }
        let generated_files = inventory(&generated)?;
        let rust: Vec<_> = generated_files
            .iter()
            .filter(|(name, _)| name.ends_with(".rs"))
            .collect();
        let regenerated_files = inventory(&regenerated)?;
        if rust
            != regenerated_files
                .iter()
                .filter(|(name, _)| name.ends_with(".rs"))
                .collect::<Vec<_>>()
        {
            return Err("Saved master produced different Rust bytes".into());
        }
        let ir_hash = sha(&ir)?;
        let master_files = inventory(&master)?;
        if run(&mut replay, &output.join("repeat.log"))? != 0
            || ir_hash != sha(&ir)?
            || generated_files != inventory(&generated)?
            || master_files != inventory(&master)?
        {
            return Err("Repeated publication changed the IR, master, or output collection".into());
        }
        result["rust_source_files"] = json!(rust.len());
        result["master_manifest_sha256"] = json!(sha(&master.join("manifest.json"))?);
        result["semantic_ir_sha256"] = json!(ir_hash);
        result["repeated_publication_identical"] = json!(true);
    }
    for (name, hash) in hashes {
        if sha(&work.join(&name))? != hash || sha(&source.with_file_name(&name))? != hash {
            return Err(format!("Input changed during qualification: {name}").into());
        }
    }
    result["provider_requests"] = json!(provider.requests());
    write(&output.join("results.json"), &result)?;
    if provider.requests() != 0 {
        return Err("Offline qualification attempted inference".into());
    }
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
