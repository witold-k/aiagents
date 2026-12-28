// SPDX-License-Identifier: Apache-2.0

use super::extraction::{Reference, matches};
use super::fixtures::{Result, output_directory, sha, write};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// Freeze the old reviewed properties against source bytes before extraction.
/// This command has no access to model requests, IR or publication.
pub(super) fn execute(args: &[String]) -> Result<()> {
    let [source, output, references @ ..] = args else {
        return Err("Usage: atomic-reference SOURCE OUTPUT LEGACY_REFERENCE...".into());
    };
    if references.is_empty() {
        return Err("At least one reviewed reference is required".into());
    }
    let source_path = Path::new(source);
    let source = fs::read_to_string(source_path)?;
    let source_hash = sha(source_path)?;
    let mut inputs = BTreeMap::new();
    let mut properties = BTreeMap::new();
    let mut declarations = BTreeSet::new();
    for path in references {
        let path = Path::new(path);
        let reference = Reference::load(path)?;
        if reference.source_sha256 != source_hash {
            return Err(format!("Source digest differs from {}", path.display()).into());
        }
        reference.validate(&source)?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("Invalid reference name")?;
        if inputs.insert(name, sha(path)?).is_some() {
            return Err(format!("Duplicate input name {name}").into());
        }
        if reference.extends_pilot {
            inputs.insert(
                "extraction-pilot.json",
                sha(&super::extraction::pilot_path())?,
            );
        }
        for (owner, case) in &reference.cases.0 {
            if let Some(span) = case.row {
                declarations.insert((owner.clone(), span));
            }
            for (kind, property) in &case.targets.0 {
                let key = format!("{owner}/{kind}");
                let anchors: Vec<_> = property
                    .anchors()
                    .iter()
                    .map(|quote| {
                        let spans: BTreeSet<_> =
                            matches(&source, quote, &case.regions).into_iter().collect();
                        json!({"quote":quote, "spans":spans})
                    })
                    .collect();
                let record = json!({
                    "owner":owner, "occurrence":case.row, "section":case.section,
                    "kind":kind, "question":reference.question((owner, kind)),
                    "value":property.1, "anchors":anchors,
                });
                if properties.insert(key.clone(), record).is_some() {
                    return Err(format!("Duplicate reviewed property {key}").into());
                }
            }
        }
    }
    let declarations: Vec<_> = declarations.into_iter().map(|(owner, (start, end))| {
        json!({"owner":owner, "span":[start,end], "quote":&source[start..end]})
    }).collect();
    let positives = properties
        .values()
        .filter(|item: &&Value| !item["value"].is_null())
        .count();
    let output = output_directory(Path::new(output))?;
    write(
        &output.join("reference.json"),
        &json!({
            "source_sha256":source_hash, "source_bytes":source.len(), "reviewed_input_sha256":inputs,
            "declarations":declarations, "properties":properties,
            "counts":{"positive_properties":positives, "abstention_probes":properties.len()-positives},
        }),
    )?;
    Ok(())
}
