// SPDX-License-Identifier: Apache-2.0

use super::{extraction, fixtures::*, provider::*};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command, time::Instant};

fn assess(manifest: &Value) -> Result<Value> {
    let mut owners = serde_json::Map::new();
    for (id, owner) in manifest["messages"]
        .as_object()
        .ok_or("Missing manifest messages")?
    {
        let mut scopes = serde_json::Map::new();
        for name in [
            "payload",
            "response_payload",
            "text_frame_codec",
            "text_frame_encoder",
            "wire",
        ] {
            if let Some(scope) = owner["scopes"].get(name) {
                scopes.insert(
                    name.into(),
                    json!({
                        "status": scope["status"],
                        "primary_blocker": scope["primary_blocker"],
                        "requirements": scope["requirements"],
                        "independent_verification": scope["independent_verification"],
                    }),
                );
            }
        }
        owners.insert(
            id.clone(),
            json!({
                "names": owner["names"], "operative": owner["operative"],
                "identity": owner["canonical_wire_identity"],
                "selector_namespace": owner["wire_selector_namespace"],
                "declarations": owner["declarations"], "roles": owner["declaration_roles"],
                "discriminator": owner["discriminator_assessment"], "scopes": scopes,
            }),
        );
    }
    Ok(json!({"counts": manifest["counts"], "owners": owners}))
}

pub fn execute(args: &[String]) -> Result<()> {
    let [bin, original, config, output, option, cache_model] = args else {
        return Err("Usage: boundaries BIN_DIR RUN_DIR CONFIG OUTPUT --cache-model MODEL".into());
    };
    if option != "--cache-model" {
        return Err("Expected --cache-model MODEL".into());
    }
    let bin = Path::new(bin).canonicalize()?;
    let original = Path::new(original).canonicalize()?;
    let output = output_directory(Path::new(output))?;
    let aifix = bin.join("aifix");
    let context = bin.join("aifix_message_context");
    let document_dir = output.join("document");
    let source = document(&original.join("document"))?;
    copy_input(&source, &document_dir, true, true)?;
    let document = document_dir.join(source.file_name().ok_or("Missing source name")?);
    let inputs = inventory(&document_dir)?;
    let saved_master = output.join("saved-master");
    let stem = document
        .file_stem()
        .and_then(|v| v.to_str())
        .ok_or("Invalid source name")?;
    copy_tree(
        &original
            .join("document")
            .join(format!("{stem}_messages-json-ir")),
        &saved_master,
    )?;
    let ir = output.join("saved-ir.json");
    fs::copy(original.join("audit.json.semantic-ir.json"), &ir)?;

    let provider = Provider::start(|request| {
        Response::error(
            503,
            format!(
                "Offline mode attempted an inference call: {} {}",
                request.method, request.path
            ),
        )
    })?;
    let config = super::offline_config(Path::new(config), &provider.endpoint())?;
    let config_dir = output.join("config");
    fs::create_dir(&config_dir)?;
    let config_path = config_dir.join("offline.json");
    write(&config_path, &config)?;
    let audit = output.join("audit.json");
    let mut stages = serde_json::Map::new();
    let mut invoke =
        |stage: &str, command: &mut Command, manifest: Option<&Path>| -> Result<bool> {
            let before = provider.requests();
            let started = Instant::now();
            command
                .current_dir(&document_dir)
                .env("AIFIX_OFFLINE_REPLAY", "1")
                .env("AIFIX_IDENTITY_REPLAY", "1")
                .env("AIFIX_ASSERTION_CACHE_MODEL", cache_model)
                .env("AIFIX_COVERAGE_AUDIT_JSON", &audit);
            let exit = run(command, &output.join(format!("{stage}.log")))?;
            let mut record = json!({
                "exit": exit, "provider_requests": provider.requests() - before,
                "elapsed_seconds": started.elapsed().as_secs_f64(),
            });
            if exit == 0
                && let Some(manifest) = manifest
            {
                let assessment = assess(&read(manifest)?)?;
                record["counts"] = assessment["counts"].clone();
                record["owners"] = assessment["owners"].clone();
            }
            println!(
                "{stage} {exit} {} {}",
                record["provider_requests"], record["counts"]["independently_verified_scopes"]
            );
            stages.insert(stage.into(), record);
            Ok(exit == 0)
        };
    let generate = |master: &Path, dir: &Path| {
        let mut command = Command::new(&context);
        command
            .arg("--generate-from-json")
            .arg(master.join("manifest.json"))
            .arg("--output")
            .arg(dir);
        command
    };
    let master_output = output.join("from-master");
    invoke(
        "from-master",
        &mut generate(&saved_master, &master_output),
        Some(&master_output.join("manifest.json")),
    )?;
    let ir_master = output.join("ir-master");
    if invoke(
        "publish-ir",
        Command::new(&context)
            .arg("--batch-json")
            .args([&document, &ir, &ir_master]),
        None,
    )? {
        let ir_output = output.join("from-ir");
        invoke(
            "from-ir",
            &mut generate(&ir_master, &ir_output),
            Some(&ir_output.join("manifest.json")),
        )?;
    }
    invoke(
        "from-checkpoint",
        &mut extraction(&aifix, &document, &config_path, &audit, cache_model, true),
        Some(&document_dir.join("generated/manifest.json")),
    )?;
    let preserved = inputs
        .iter()
        .all(|(name, digest)| sha(&document_dir.join(name)).is_ok_and(|hash| hash == *digest));
    let failed = stages
        .values()
        .any(|stage| stage["exit"] != 0 || stage["provider_requests"] != 0);
    write(
        &output.join("results.json"),
        &json!({
            "binaries": {"aifix": sha(&aifix)?, "aifix_message_context": sha(&context)?},
            "cache_model": cache_model, "input_run": original, "files": inputs,
            "ir_sha256": sha(&ir)?, "master_files": inventory(&saved_master)?,
            "stages": stages, "inputs_preserved": preserved,
        }),
    )?;
    if failed || !preserved {
        return Err(
            "Boundary failed, attempted inference, or changed an input. Inspect results.json."
                .into(),
        );
    }
    Ok(())
}
