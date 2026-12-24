// SPDX-License-Identifier: Apache-2.0

use super::fixtures::*;
use serde_json::json;
use std::{collections::BTreeMap, fs, path::Path, process::Command, time::Instant};

pub fn execute(args: &[String]) -> Result<()> {
    let [fixtures, output, expected, dependencies @ ..] = args else {
        return Err("Usage: consumer TESTS_DIR OUTPUT EXPECTED_TESTS ALIAS=BATCH_DIR [...]".into());
    };
    let expected = expected.parse::<usize>()?;
    if expected == 0 || dependencies.is_empty() {
        return Err("Specify a nonzero test count and at least one path dependency".into());
    }
    let fixtures = Path::new(fixtures).canonicalize()?;
    let input_hashes = inventory(&fixtures)?;
    let mut resolved = BTreeMap::new();
    for dependency in dependencies {
        let (alias, directory) = dependency
            .split_once('=')
            .ok_or("Expected ALIAS=BATCH_DIR")?;
        if alias.is_empty()
            || !alias
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        {
            return Err(format!("Invalid dependency alias: {alias}").into());
        }
        let directory = Path::new(directory).canonicalize()?;
        let report = read(&directory.join("manifest.json"))?;
        let entry = &report["cargo_crate"];
        if entry["status"] != "integration_tests_passed" {
            return Err(format!("Unqualified package for {alias}").into());
        }
        let crate_path = directory
            .join(entry["path"].as_str().ok_or("Missing package path")?)
            .canonicalize()?;
        if !crate_path.starts_with(&directory) {
            return Err(format!("Package path escapes the batch for {alias}").into());
        }
        let package = entry["package"].as_str().ok_or("Missing package name")?;
        if resolved
            .insert(alias, (package.to_owned(), crate_path))
            .is_some()
        {
            return Err(format!("Repeated dependency alias: {alias}").into());
        }
    }
    let output = output_directory(Path::new(output))?;
    copy_tree(&fixtures, &output.join("tests"))?;
    let mut manifest = String::from(
        "[workspace]\n[package]\nname = \"qualification_consumer\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[dependencies]\n",
    );
    for (alias, (package, path)) in &resolved {
        manifest.push_str(&format!(
            "{alias} = {{ package = {}, path = {} }}\n",
            serde_json::to_string(package)?,
            serde_json::to_string(path)?
        ));
    }
    fs::write(output.join("Cargo.toml"), manifest)?;
    let log = output.join("cargo.log");
    let started = Instant::now();
    let exit = run(
        Command::new("cargo")
            .current_dir(&output)
            .env("CARGO_TARGET_DIR", output.join("target"))
            .args([
                "test",
                "--offline",
                "--release",
                "--all-targets",
                "--color",
                "never",
            ]),
        &log,
    )?;
    let stdout = fs::read_to_string(&log)?;
    let passed = stdout
        .lines()
        .filter_map(|line| {
            line.strip_prefix("test result: ok. ")
                .and_then(|line| line.split_once(" passed;"))
                .and_then(|(count, _)| count.parse::<usize>().ok())
        })
        .sum::<usize>();
    let preserved =
        inventory(&fixtures)? == input_hashes && inventory(&output.join("tests"))? == input_hashes;
    write(
        &output.join("results.json"),
        &json!({
            "exit": exit, "expected": expected, "passed": passed, "fixtures_preserved": preserved,
            "elapsed_seconds": started.elapsed().as_secs_f64(), "dependencies": resolved,
            "fixture_hashes": input_hashes,
        }),
    )?;
    if exit == 0 && passed == expected && preserved {
        println!("{passed} independent consumer tests passed");
        Ok(())
    } else {
        Err("Consumer failed or test count differed. Inspect cargo.log and results.json.".into())
    }
}
