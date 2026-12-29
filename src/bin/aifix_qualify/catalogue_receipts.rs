// SPDX-License-Identifier: Apache-2.0

use super::{
    atomic_two_stage::safe_label,
    fixtures::{Result, read, sha, write},
    metrics::{text, values},
};
use aiagents::utils::stringutils::strip_code_fences;
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::Path};

fn introduction(body: &mut Value) -> Result<String> {
    let prompt = body["messages"]
        .as_array_mut()
        .and_then(|messages| messages.last_mut())
        .and_then(|message| message.get_mut("content"))
        .ok_or("Missing catalogue prompt")?;
    let (question, context) = text(prompt)?
        .split_once("\n=== CONTEXT ===\n")
        .ok_or("Missing catalogue context")?;
    let mut context: Value = serde_json::from_str(context)?;
    let table = if context.get("source").is_some() {
        &mut context["source"]
    } else {
        &mut context
    };
    let introduction = text(&table["table_introduction"])?.to_owned();
    table
        .as_object_mut()
        .ok_or("Expected table context")?
        .remove("table_introduction");
    *prompt = Value::String(format!("{question}\n=== CONTEXT ===\n{context}"));
    Ok(introduction)
}

fn check_pair(mut original: Value, mut cropped: Value, removed: u64) -> Result<()> {
    let before = introduction(&mut original)?;
    let after = introduction(&mut cropped)?;
    if original != cropped
        || after.is_empty()
        || !before.ends_with(&after)
        || before.len().checked_sub(after.len()).map(|n| n as u64) != Some(removed)
        || removed == 0
    {
        return Err("Catalogue request changed outside its recorded introduction cut".into());
    }
    Ok(())
}

fn response_role(reply: &Value) -> Result<String> {
    let choices = reply["choices"].as_array().ok_or("Missing model choices")?;
    let [choice] = choices.as_slice() else {
        return Err("Expected exactly one catalogue reply".into());
    };
    let content = strip_code_fences(text(&choice["message"]["content"])?);
    let parsed = serde_json::from_str::<Value>(content.trim()).unwrap_or_default();
    Ok(parsed["role"].as_str().unwrap_or("unparsed").into())
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [receipts, output] = args else {
        return Err("Usage: verify-catalogue-receipts RECEIPTS OUTPUT".into());
    };
    let root = Path::new(receipts);
    let report = read(&root.join("results.json"))?;
    let mut seen = BTreeSet::new();
    let mut calls = 0;
    for case in report["cases"]
        .as_array()
        .ok_or("Missing catalogue cases")?
    {
        let label = text(&case["case"])?;
        let expected = text(&case["expected"])?;
        if !safe_label(label) || !seen.insert(label) {
            return Err("Invalid or duplicate catalogue case".into());
        }
        let mut requests = Vec::new();
        for (i, arm) in values(&case["arms"]).enumerate() {
            let name = text(&arm["arm"])?;
            if [Some("recorded_body"), Some("local_introduction")].get(i) != Some(&Some(name)) {
                return Err("Unexpected catalogue receipt arm".into());
            }
            let request = root.join(format!("{label}-{name}.request.json"));
            let response = root.join(format!("{label}-{name}.response.json"));
            let reply = read(&response)?;
            let actual = response_role(&reply)?;
            if arm["request_sha256"] != sha(&request)?
                || arm["request_bytes"] != fs::metadata(&request)?.len()
                || arm["response_bytes"] != fs::metadata(&response)?.len()
                || arm["role"] != actual
                || arm["matches_reference"] != (expected == actual)
                || arm["usage"] != reply["usage"]
            {
                return Err(format!("Catalogue receipt disagrees with {label}/{name}").into());
            }
            requests.push(read(&request)?);
        }
        let removed = case["removed_intro_bytes"]
            .as_u64()
            .ok_or("Missing cut size")?;
        calls += requests.len();
        match requests.as_slice() {
            [_] if removed == 0 => (),
            [original, cropped] => check_pair(original.clone(), cropped.clone(), removed)?,
            _ => return Err("Missing catalogue receipt arm".into()),
        }
    }
    if calls == 0 || report["actual_calls"] != calls {
        return Err("Catalogue call count disagrees with receipts".into());
    }
    write(Path::new(output), &report)
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/catalogue_receipts_test.rs"]
mod tests;
