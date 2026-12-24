// SPDX-License-Identifier: Apache-2.0

use super::{extraction, field_history::verified_scopes, fixtures::*, metrics::text, provider::*};
use serde_json::{Map, Value, json};
use std::{fs, path::Path, process::Command, thread};

pub fn reuse(args: &[String]) -> Result<()> {
    let [tool, master, message, output] = args else {
        return Err("Usage: publication-reuse CONTEXT_BIN MASTER_MANIFEST MESSAGE OUTPUT".into());
    };
    let tool = Path::new(tool).canonicalize()?;
    let master = Path::new(master).canonicalize()?;
    let work = output_directory(Path::new(output))?;
    let project = work.join("existing-project");
    let src = project.join("src");
    fs::create_dir_all(&src)?;
    fs::write(
        project.join("Cargo.toml"),
        "[workspace]\n[package]\nname = \"owner_fixture\"\nversion = \"1.0.0\"\nedition = \"2024\"\n",
    )?;
    fs::write(src.join("lib.rs"), "pub const RETAINED: bool = true;\n")?;
    fs::write(project.join("notes.txt"), "user-owned notes\n")?;
    let original = inventory(&project)?;
    let publish = |name: &str, directory: &Path| -> Result<i32> {
        run(
            Command::new(&tool)
                .arg("--generate-from-json")
                .arg(&master)
                .args(["--message", message, "--output"])
                .arg(directory),
            &work.join(format!("{name}.log")),
        )
    };
    let initial = thread::scope(|scope| {
        let first =
            scope.spawn(|| publish("writer-one", &project).map_err(|error| error.to_string()));
        let second = publish("writer-two", &project).map_err(|error| error.to_string());
        (first.join().expect("Concurrent publisher panicked"), second)
    });
    if initial.0? != 0 || initial.1? != 0 {
        return Err("Concurrent publication failed".into());
    }
    let report = read(&project.join("manifest.json"))?;
    let crate_report = &report["cargo_crate"];
    if crate_report["status"] != "integration_tests_passed" {
        return Err("Concurrent output is not qualified".into());
    }
    let crate_name = text(&crate_report["path"])?;
    let crate_path = project.join(crate_name).canonicalize()?;
    if !crate_path.starts_with(&project) {
        return Err("Published crate escapes the user fixture".into());
    }
    let mut crates = Vec::new();
    for entry in fs::read_dir(&project)? {
        let entry = entry?;
        if entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with("crate_"))
        {
            crates.push(entry.path());
        }
    }
    if crates != [crate_path.clone()] {
        return Err("Concurrent writers produced multiple packages".into());
    }
    let before = inventory(&project)?;
    if publish("repeat", &project)? != 0 || before != inventory(&project)? {
        return Err("Repeated publication changed the project".into());
    }
    let cargo = crate_path.join("Cargo.toml");
    let mut edited = fs::read(&cargo)?;
    edited.extend_from_slice(b"\n# local edit\n");
    fs::write(&cargo, &edited)?;
    let exit = publish("edited", &project)?;
    let failed = read(&project.join("manifest.json"))?;
    let after = inventory(&project)?;
    if failed["cargo_crate"]["status"] != "qualification_failed"
        || failed["counts"]["generated_artifacts"] != 0
        || failed["cargo_crate"].get("path").is_some()
        || fs::read(cargo)? != edited
        || !original
            .iter()
            .all(|(name, hash)| after.get(name) == Some(hash))
    {
        return Err("Edited crate remained active or user files changed".into());
    }
    let foreign = work.join("foreign");
    fs::create_dir(&foreign)?;
    fs::write(foreign.join("manifest.json"), "{\"kind\":\"user-data\"}\n")?;
    let retained = inventory(&foreign)?;
    if publish("foreign", &foreign)? == 0 || inventory(&foreign)? != retained {
        return Err("Generation overwrote a foreign manifest".into());
    }
    let report = json!({"package":crate_name,"verified_scopes":report["counts"]["independently_verified_scopes"],
        "repeated_file_count":before.len(),"preserved_user_files":original.keys().collect::<Vec<_>>(),
        "edited_package":failed["cargo_crate"]["status"],"edited_exit":exit,"active_after_edit":0});
    write(&work.join("results.json"), &report)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

pub fn modes(args: &[String]) -> Result<()> {
    let [
        aifix,
        context,
        config,
        document_dir,
        incompatible_dir,
        output,
        flag,
        cache_model,
    ] = args
    else {
        return Err("Usage: modes AIFIX CONTEXT CONFIG DOCUMENT_DIR INCOMPATIBLE_DIR OUTPUT --cache-model MODEL".into());
    };
    if flag != "--cache-model" {
        return Err("Expected --cache-model MODEL".into());
    }
    let aifix = Path::new(aifix).canonicalize()?;
    let context = Path::new(context).canonicalize()?;
    let document_dir = Path::new(document_dir).canonicalize()?;
    let incompatible_dir = Path::new(incompatible_dir).canonicalize()?;
    let out = output_directory(Path::new(output))?;
    let provider =
        Provider::start(|_| Response::error(503, "Offline workflow attempted inference"))?;
    let config_file = out.join("config/aifix/config.json");
    fs::create_dir_all(config_file.parent().ok_or("Missing config parent")?)?;
    let cfg = super::offline_config(Path::new(config), &provider.endpoint())?;
    write(&config_file, &cfg)?;
    let audit = out.join("audit.json");
    let mut counter = Map::new();
    let mut invoke = |name: &str, command: &mut Command, expected: bool| -> Result<()> {
        let count = provider.requests();
        command
            .env("XDG_CONFIG_HOME", out.join("config"))
            .env("AIFIX_IDENTITY_REPLAY", "1")
            .env("AIFIX_OFFLINE_REPLAY", "1")
            .env("AIFIX_ASSERTION_CACHE_MODEL", cache_model)
            .env("AIFIX_COVERAGE_AUDIT_JSON", &audit);
        for key in [
            "AIFIX_LLM_STRUCTURE",
            "AIFIX_LLM_TABLE_ROLES",
            "AIFIX_SEMANTIC_VERIFY",
            "AIFIX_ASSERTION_VERIFY",
            "AIFIX_RELATION_EXTRACT",
            "AIFIX_STRUCTURE_LLM_REPLAY",
        ] {
            command.env(key, "1");
        }
        let exit = run(command, &out.join(format!("{name}.log")))?;
        let calls = provider.requests() - count;
        counter.insert(name.into(), json!({"exit":exit,"provider_requests":calls}));
        write(&out.join("results.json"), &json!(counter))?;
        if (exit == 0) != expected || calls != 0 {
            return Err(format!("Unexpected outcome or provider request in {name}").into());
        }
        Ok(())
    };
    let work = out.join("document");
    let original = document(&document_dir)?;
    copy_input(&original, &work, true, true)?;
    let doc = work.join(original.file_name().ok_or("Invalid source name")?);
    let inputs = inventory(&work)?;
    let stem = doc
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or("Invalid document stem")?;
    let master = work.join(format!("{stem}_messages-json-ir"));
    let generated = work.join("generated");
    let cli = |source: &Path| extraction(&aifix, source, &config_file, &audit, cache_model, true);
    invoke("graph", cli(&doc).arg("--graph-only"), true)?;
    if !out.join("audit.json.semantic-ir.json").is_file() || master.exists() {
        return Err("Graph only did not isolate publication".into());
    }
    invoke(
        "no-codegen",
        cli(&doc).args(["--document-wide", "generated", "--no-codegen"]),
        true,
    )?;
    if !master.join("manifest.json").is_file() || generated.exists() {
        return Err("No-codegen did not publish only the JSON master".into());
    }
    let before = inventory(&master)?;
    let mut publication = None;
    for name in ["offline", "repeat"] {
        invoke(name, cli(&doc).args(["--document-wide", "generated"]), true)?;
        if inventory(&master)? != before {
            return Err("Offline master differs from no-codegen".into());
        }
        let report = read(&generated.join("manifest.json"))?;
        let files = inventory(&generated.join(text(&report["cargo_crate"]["path"])?))?;
        if let Some((_, previous)) = &publication
            && *previous != files
        {
            return Err("Repeated offline Cargo package changed".into());
        }
        publication = Some((report, files));
    }
    let (report, files) = publication.unwrap();
    let mut replay_inputs = inventory(&work)?;
    let checkpoint = checkpoint_prefix(&doc)?;
    replay_inputs.retain(|name, _| {
        name == doc.file_name().and_then(|name| name.to_str()).unwrap()
            || name.starts_with(&checkpoint)
    });
    if replay_inputs != inputs {
        return Err("Offline mode changed saved inputs".into());
    }
    let standalone = out.join("standalone");
    fs::create_dir(&standalone)?;
    let collection = standalone.join("collection");
    copy_tree(&master, &collection)?;
    let mut regenerate = |name: &str, selection: Option<&str>| -> Result<Value> {
        let directory = standalone.join(name);
        let mut command = Command::new(&context);
        command
            .current_dir(&standalone)
            .arg("--generate-from-json")
            .arg(collection.join("manifest.json"))
            .arg("--output")
            .arg(&directory);
        if let Some(selection) = selection {
            command.args(["--message", selection]);
        }
        invoke(name, &mut command, true)?;
        read(&directory.join("manifest.json"))
    };
    let full = regenerate("json-only", None)?;
    if verified_scopes(&full) != verified_scopes(&report)
        || inventory(
            &standalone
                .join("json-only")
                .join(text(&full["cargo_crate"]["path"])?),
        )? != files
    {
        return Err("Standalone JSON generation changed the package".into());
    }
    for (name, owner) in [
        ("r", "entity:114705"),
        ("w", "entity:120709"),
        ("y", "entity:123964"),
        ("R", "entity:81733"),
        ("q", "entity:111839"),
        ("W", "entity:86518"),
        ("C", "entity:69003"),
        ("c", "entity:91782"),
    ] {
        let label = format!(
            "select-{}{name}",
            if name.as_bytes()[0].is_ascii_uppercase() {
                "uppercase-"
            } else {
                ""
            }
        );
        let named = regenerate(&label, Some(name))?;
        let by_id = regenerate(&format!("{label}-id"), Some(owner))?;
        if named != by_id
            || named["messages"]
                .as_object()
                .is_none_or(|messages| messages.len() != 1 || !messages.contains_key(owner))
            || verified_scopes(&named)
                != verified_scopes(&full)
                    .into_iter()
                    .filter(|(id, _)| id.as_deref() == Some(owner))
                    .collect()
        {
            return Err(format!("Exact identity selection differs for {name}").into());
        }
    }
    let incompatible = out.join("incompatible");
    let old = document(&incompatible_dir)?;
    copy_input(&old, &incompatible, true, true)?;
    let prior = inventory(&incompatible)?;
    let old = incompatible.join(old.file_name().ok_or("Invalid original name")?);
    invoke(
        "incompatible",
        cli(&old).args(["--document-wide", "generated"]),
        false,
    )?;
    if inventory(&incompatible)? != prior
        || !fs::read_to_string(out.join("incompatible.log"))?.contains("has schema 35; expected 36")
    {
        return Err("Schema rejection changed input or omitted its diagnostic".into());
    }
    Ok(())
}
