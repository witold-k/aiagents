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

/// Inspect a separately adjudicated row, including evidence on linked assertions.
/// An enclosing table excerpt is reported separately from an exact row or cell.
fn row_evidence(ir: &Value, source: &str, owner: &str, row: [usize; 2]) -> Result<Value> {
    use super::loss_records::{covers, span};
    use std::collections::{BTreeMap, BTreeSet};

    if row[0] >= row[1] || source.get(row[0]..row[1]).is_none() {
        return Err("Invalid original row bounds".into());
    }
    if ir["message_index"].get(owner).is_none() {
        return Err(format!("Missing projected owner {owner}").into());
    }
    let edges: Vec<_> = values(&ir["graph"]["edges"]).collect();
    let mut exact = BTreeSet::new();
    let mut enclosing = BTreeSet::new();
    for node in values(&ir["graph"]["nodes"]).filter(|n| n["kind"] == "evidence") {
        let s = span(&node["span"]).ok_or("Evidence lacks original span")?;
        if node["quote"].as_str() != Some(source.get(s[0]..s[1]).ok_or("Evidence outside source")?)
        {
            return Err("Stale original evidence".into());
        }
        let id = text(&node["id"])?;
        if s[0] < s[1] && covers(row, s) {
            exact.insert(id);
        } else if covers(s, row) {
            enclosing.insert(id);
        }
    }
    if !edges
        .iter()
        .any(|e| e["role"] == "table_row" && e["to"] == format!("evidence:{}:{}", row[0], row[1]))
    {
        return Err("Expected one original physical row".into());
    }
    let roots = [
        format!("message_semantic:{owner}"),
        format!("message_semantic:response:{owner}"),
    ];
    let mut records = BTreeMap::new();
    for (id, record) in super::metrics::entries(&ir["message_semantics"]) {
        if !roots.iter().any(|root| {
            id == root
                || id
                    .strip_prefix(root)
                    .is_some_and(|suffix| suffix.starts_with(':'))
        }) {
            continue;
        }
        let matches = |which: &BTreeSet<&str>| {
            values(&record["evidence"])
                .filter_map(Value::as_str)
                .filter(|id| which.contains(id))
                .collect::<Vec<_>>()
        };
        let (direct, broader) = (matches(&exact), matches(&enclosing));
        if !direct.is_empty() || !broader.is_empty() {
            records.insert(id,json!({"fact":record["finding"]["fact"]["kind"],"status":record["finding"]["status"],"within_row":direct,"encloses_row":broader}));
        }
    }
    let mut assertions = BTreeMap::new();
    for edge in &edges {
        if edge["kind"] != "applicability" || edge["to"] != owner || edge["verified"] != true {
            continue;
        }
        let assertion = text(&edge["from"])?;
        let cited: Vec<_> = edges
            .iter()
            .filter(|e| {
                e["from"] == assertion
                    && e["kind"] == "evidence"
                    && e["to"].as_str().is_some_and(|id| exact.contains(id))
            })
            .map(|e| json!({"evidence":e["to"],"role":e["role"]}))
            .collect();
        if !cited.is_empty() {
            assertions.insert(assertion, cited);
        }
    }
    Ok(
        json!({"owner":owner,"row_span":row,"records":records,"verified_applicability_assertions":assertions}),
    )
}

pub(super) fn evidence_at(args: &[String]) -> Result<()> {
    let [directory, owner, start, end, out, options @ ..] = args else {
        return Err(
            "Usage: owner-evidence-at DOCUMENT OWNER START END OUTPUT [--expect-no-attachment]"
                .into(),
        );
    };
    let strict = match options {
        [] => false,
        [option] if option == "--expect-no-attachment" => true,
        _ => return Err("Expected --expect-no-attachment".into()),
    };
    let master = load_master(&master_folder(Path::new(directory))?)?;
    let mut result = row_evidence(
        &master.ir,
        &master.source,
        owner,
        [start.parse()?, end.parse()?],
    )?;
    result["source_sha256"] = json!(sha_bytes(master.source.as_bytes())?);
    write(Path::new(out), &result)?;
    if strict
        && (!result["verified_applicability_assertions"]
            .as_object()
            .unwrap()
            .is_empty()
            || super::metrics::entries(&result["records"])
                .any(|(_, r)| !r["within_row"].as_array().unwrap().is_empty()))
    {
        return Err("Adjudicated row supplies evidence to this owner".into());
    }
    Ok(())
}
