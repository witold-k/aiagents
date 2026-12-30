// SPDX-License-Identifier: Apache-2.0
//! Restore a pinned input from a completed recording that still contains the
//! original document members alongside later diagnostic reviews.
use super::{
    fixtures::{Result, inventory, output_directory, read, sha, write},
    metrics::{entries, text},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    path::{Component, Path},
};

#[derive(Ord, PartialOrd, Eq, PartialEq)]
struct Review {
    kind: String,
    instruction: String,
    context: String,
    budget: u64,
}

impl Review {
    fn new(kind: &str, instruction: &Value, context: &Value, budget: &Value) -> Result<Self> {
        Ok(Self {
            kind: kind.into(),
            instruction: text(instruction)?.into(),
            context: text(context)?.into(),
            budget: budget.as_u64().ok_or("Missing review budget")?,
        })
    }
}

fn original_cache(
    cache: &Value,
    kind: &str,
    profile: &Value,
    reviews: &BTreeSet<Review>,
) -> Result<Value> {
    let mut original = serde_json::Map::new();
    for (key, value) in cache.as_object().ok_or("Invalid review cache")? {
        let parts: Value = serde_json::from_str(key)?;
        if parts[1] != *profile || parts[4].as_f64() != Some(0.0) {
            return Err("Foreign cached review profile".into());
        }
        let review = Review::new(kind, &parts[2], &parts[5], &parts[3])?;
        if reviews.contains(&review) {
            original.insert(key.clone(), value.clone());
        }
    }
    Ok(Value::Object(original))
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [base, freeze, dest] = args else {
        return Err("Usage: restore-continuation-input COMPLETED_RUN PINNED_RUN OUTPUT".into());
    };
    let (base, freeze) = (Path::new(base), Path::new(freeze));
    let prior = read(&base.join("results.json"))?;
    let pin = read(&freeze.join("results.json"))?;
    for key in ["source_sha256", "model", "cache_identity"] {
        if prior[key] != pin[key] || pin[key].as_str().is_none() {
            return Err(format!("Original runs differ in {key}").into());
        }
    }
    let dest = output_directory(Path::new(dest))?;
    let source = base.join("document").canonicalize()?;
    let document = output_directory(&dest.join("document"))?;
    let mut reviews = BTreeSet::new();
    for (name, digest) in entries(&pin["starting_input_hashes"]) {
        let rel = Path::new(name);
        if !rel.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err("Unsafe document member".into());
        }
        let from = source.join(rel).canonicalize()?;
        if !from.starts_with(&source) || sha(&from)? != text(digest)? {
            return Err(format!("Missing original bytes for {name}").into());
        }
        let to = document.join(rel);
        fs::create_dir_all(to.parent().ok_or("Invalid destination")?)?;
        fs::copy(from, &to)?;
        if let Some((kind, _)) = rel
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.split_once('-'))
            && matches!(kind, "relation" | "assertion")
        {
            let r = read(&to)?;
            let req = &r["request"];
            reviews.insert(Review::new(
                kind,
                &req["instruction"],
                &req["context"],
                &req["max_tokens"],
            )?);
        }
    }
    let initial = inventory(&document)?;
    if initial.is_empty() || json!(initial) != pin["starting_input_hashes"] {
        return Err("Document input inventory differs from the original capture".into());
    }
    let mut caches = serde_json::Map::new();
    for f in fs::read_dir(base)? {
        let f = f?;
        let name = f.file_name();
        let name = name.to_str().ok_or("Invalid sidecar name")?;
        if !f.file_type()?.is_file() || !(name == "audit.json" || name.starts_with("audit.json.")) {
            continue;
        }
        let to = dest.join(name);
        let kind = match name {
            "audit.json.assertion-cache.json" => "assertion",
            "audit.json.relation-cache.json" => "relation",
            _ => {
                fs::copy(f.path(), to)?;
                continue;
            }
        };
        let cache = read(&f.path())?;
        let original = original_cache(&cache, kind, &pin["cache_identity"], &reviews)?;
        caches.insert(
            kind.into(),
            json!({"available":entries(&cache).count(),"restored":entries(&original).count()}),
        );
        write(&to, &original)?;
    }
    fs::copy(base.join("results.json"), dest.join("results.json"))?;
    write(
        &dest.join("restoration.json"),
        &json!({"source_sha256":pin["source_sha256"],"document_members":initial.len(),"pinned_manifest":sha(&freeze.join("results.json"))?,"caches":caches}),
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/continuation_input_test.rs"]
mod tests;
