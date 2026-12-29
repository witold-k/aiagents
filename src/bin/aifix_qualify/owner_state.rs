// SPDX-License-Identifier: Apache-2.0

use super::{
    field_history::{master_folder, verified_scopes},
    fixtures::{Result, read, write},
    metrics::{load_master, sha_bytes, text, values},
};
use serde_json::{Value, json};
use std::path::Path;

fn snapshot(ir: &Value, report: &Value, owner: &str, spelling: &str) -> Result<Value> {
    let index = ir["message_index"]
        .as_object()
        .ok_or("Missing message index")?;
    let messages = report["messages"]
        .as_object()
        .ok_or("Missing generated owner inventory")?;
    let records = ir["message_semantics"]
        .as_object()
        .ok_or("Missing semantic inventory")?;
    let subject = format!("message_semantic:{owner}");
    let prefix = format!("{subject}:");
    let facts: serde_json::Map<_, _> = records
        .iter()
        .filter(|(id, _)| id.as_str() == subject || id.starts_with(&prefix))
        .map(|(id, record)| {
            let finding = &record["finding"];
            let mut item = json!({"status":text(&finding["status"])?,
                "record_sha256":sha_bytes(&serde_json::to_vec(record)?)?});
            if finding["fact"]["kind"] == "documented_frame_selector" {
                item["selector"] = finding["fact"].clone();
                item["evidence"] = record["evidence"].clone();
                item["requires"] = record["requires"].clone();
            }
            Ok((id.clone(), item))
        })
        .collect::<Result<_>>()?;
    let spelling_owners: Vec<_> = messages
        .iter()
        .filter(|(_, row)| values(&row["names"]).any(|name| name == spelling))
        .map(|(id, _)| id)
        .collect();
    let registered = index.contains_key(owner);
    if messages.contains_key(owner) != registered
        || registered != spelling_owners.iter().any(|id| id.as_str() == owner)
        || (!registered && !facts.is_empty())
    {
        return Err(format!("Inconsistent publication for {owner} ({spelling})").into());
    }
    let scopes: Vec<_> = verified_scopes(report)
        .into_iter()
        .filter_map(|(id, scope)| (id.as_deref() == Some(owner)).then_some(scope))
        .collect();
    Ok(
        json!({"owner":owner,"spelling":spelling,"registered":registered,
        "spelling_owners":spelling_owners,"declarations":ir["message_index"][owner]["declarations"],
        "wire_discriminator":ir["message_index"][owner]["wire_discriminator"]["value"],
        "verified_scopes":scopes,"record_count":facts.len(),"records":facts}),
    )
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [document, owner, spelling, output, rest @ ..] = args else {
        return Err("Usage: owner-state DOCUMENT OWNER SPELLING OUTPUT [--expect SNAPSHOT]".into());
    };
    let expected = match rest {
        [] => None,
        [flag, path] if flag == "--expect" => Some(read(Path::new(path))?),
        _ => return Err("Expected --expect SNAPSHOT".into()),
    };
    let document = Path::new(document);
    let master = load_master(&master_folder(document)?)?;
    let report = read(&document.join("generated/manifest.json"))?;
    let mut actual = snapshot(&master.ir, &report, owner, spelling)?;
    actual["source_sha256"] = json!(sha_bytes(master.source.as_bytes())?);
    write(Path::new(output), &actual)?;
    if expected.is_some_and(|expected| actual != expected) {
        return Err(format!("Owner snapshot differs for {owner} ({spelling})").into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/owner_state_test.rs"]
mod tests;
