// SPDX-License-Identifier: Apache-2.0

use super::{
    fixtures::{Result, inventory, output_directory, read, run, sha, write},
    metrics::{entries, text},
};
use serde_json::json;
use std::{collections::BTreeMap, fs, path::Path, process::Command};

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [tool, inputs, output] = args else {
        return Err("Usage: saved-ir CONTEXT_BIN INPUTS_JSON OUTPUT".into());
    };
    let tool = Path::new(tool).canonicalize()?;
    let inputs = read(Path::new(inputs))?;
    let cases: Vec<_> = entries(&inputs).collect();
    if cases.is_empty() {
        return Err("Expected case labels and saved source and IR paths".into());
    }
    let output = output_directory(Path::new(output))?;
    let mut results = BTreeMap::new();
    for (name, input) in cases {
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return Err(format!("Invalid saved IR case {name}").into());
        }
        let source = Path::new(text(&input["source"])?).canonicalize()?;
        let ir = Path::new(text(&input["ir"])?).canonicalize()?;
        let (source_hash, ir_hash) = (sha(&source)?, sha(&ir)?);
        let case = output_directory(&output.join(name))?;
        let master = case.join("master");
        let generated = case.join("generated");
        let log = case.join("publication.log");
        let mut command = Command::new(&tool);
        command.arg("--batch-json").args([&source, &ir, &master]);
        if let Some(policy) = input.get("request_status_policy") {
            let status = policy["value"]
                .as_u64()
                .ok_or("Missing request status value")?;
            command
                .arg("--request-status-policy")
                .arg(status.to_string())
                .arg(text(&policy["rationale"])?);
        }
        let exit = run(&mut command, &log)?;
        let mut result = json!({"source":source_hash, "ir":ir_hash, "publication_exit":exit});
        if exit != 0 {
            result["reason"] = json!(fs::read_to_string(&log)?.trim_end().lines().last());
        } else {
            let exit = run(
                Command::new(&tool)
                    .arg("--generate-from-json")
                    .arg(master.join("manifest.json"))
                    .arg("--output")
                    .arg(&generated),
                &case.join("generation.log"),
            )?;
            if exit != 0 {
                return Err(format!("Saved IR generation failed for {name}").into());
            }
            let report = read(&generated.join("manifest.json"))?;
            if report["counts"]["llm_code_generation_calls"] != 0 {
                return Err(format!("IR generation contacted a provider for {name}").into());
            }
            result["master_files"] = json!(inventory(&master)?);
            result["generated_files"] = json!(inventory(&generated)?);
            result["counts"] = report["counts"].clone();
        }
        if sha(&source)? != source_hash || sha(&ir)? != ir_hash {
            return Err(format!("Saved IR inputs changed for {name}").into());
        }
        results.insert(name, result);
    }
    write(&output.join("results.json"), &json!(results))
}
