// SPDX-License-Identifier: Apache-2.0

use super::{
    fixtures::{Result, read, write},
    metrics::text,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

type ArtifactMap<'a> = BTreeMap<(Option<&'a str>, &'a str), &'a Value>;

fn artifacts(manifest: &Value) -> Result<ArtifactMap<'_>> {
    let messages = manifest["messages"]
        .as_object()
        .ok_or("Missing batch messages")?;
    let transport = manifest["shared_transport_scopes"]
        .as_object()
        .ok_or("Missing batch transports")?;
    let mut result = BTreeMap::new();
    for (name, row) in messages {
        let scopes = row["scopes"].as_object().ok_or("Missing message scopes")?;
        for (scope, row) in scopes {
            if let Some(artifact) = row.get("artifact").filter(|item| !item.is_null()) {
                result.insert((Some(name.as_str()), scope.as_str()), artifact);
            }
        }
    }
    for (scope, row) in transport {
        if let Some(artifact) = row.get("artifact").filter(|item| !item.is_null()) {
            result.insert((None, scope.as_str()), artifact);
        }
    }
    Ok(result)
}

pub(super) fn member(directory: &Path, name: &str) -> Result<PathBuf> {
    let path = directory.join(name).canonicalize()?;
    if !path.starts_with(directory) || !path.is_file() {
        return Err(format!("Batch member must be a file inside its batch: {name}").into());
    }
    Ok(path)
}

fn compare(baseline: &Path, candidate: &Path) -> Result<Value> {
    let baseline = baseline.canonicalize()?;
    let candidate = candidate.canonicalize()?;
    let old = read(&baseline.join("manifest.json"))?;
    let new = read(&candidate.join("manifest.json"))?;
    let fingerprint = text(&old["source_fingerprint"])?;
    if new["source_fingerprint"] != fingerprint || new["counts"] != old["counts"] {
        return Err("Batch source fingerprint or publication counts differ".into());
    }
    if new["rust_collection"] != old["rust_collection"] {
        return Err("Batch collection filenames differ".into());
    }
    let before = artifacts(&old)?;
    let after = artifacts(&new)?;
    if before != after {
        return Err("Batch artifact maps differ".into());
    }
    let files: BTreeSet<_> = before
        .values()
        .map(|artifact| text(&artifact["file"]))
        .chain(std::iter::once(text(&old["rust_collection"])))
        .collect::<Result<_>>()?;
    for name in &files {
        if fs::read(member(&baseline, name)?)? != fs::read(member(&candidate, name)?)? {
            return Err(format!("Batch Rust bytes differ: {name}").into());
        }
    }
    let count = old["counts"]["generated_message_identities"]
        .as_u64()
        .ok_or("Missing generated identity count")?;
    Ok(json!({
        "source_fingerprint":fingerprint,"counts":new["counts"],"artifacts":before.len(),
        "generated_message_identities":count,"compared_files":files,
    }))
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [baseline, candidate, output] = args else {
        return Err("Usage: verify-batch-fingerprints BASELINE CANDIDATE OUTPUT".into());
    };
    write(
        Path::new(output),
        &compare(Path::new(baseline), Path::new(candidate))?,
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/batch_fingerprints_test.rs"]
mod tests;
