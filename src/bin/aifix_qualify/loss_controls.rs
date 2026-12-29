// SPDX-License-Identifier: Apache-2.0

//! Independently observe reservations, optional dictionary examples and
//! source-silent properties. Missing acquisition is distinct from abstention.
use super::{
    fixtures::{Result, read, sha, write},
    loss_records::{Records, binding},
    loss_reference::Reference,
    metrics::{entries, load_master, sha_bytes, values},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

fn field_rows<'a>(records: &'a Value, owners: &[&str], key: &str) -> Vec<(&'a String, &'a Value)> {
    entries(records)
        .filter(|(_, r)| {
            let f = &r["finding"]["fact"];
            matches!(
                r["finding"]["status"].as_str(),
                Some("structural" | "model_supported" | "reviewed")
            ) && f["kind"] == "parameter"
                && binding(f).as_deref() == Some(key)
                && owners.iter().any(|owner| {
                    f["message"]
                        .as_str()
                        .and_then(|s| s.strip_prefix("message_semantic:"))
                        == Some(*owner)
                })
        })
        .collect()
}

fn dictionary(records: &Value, owners: &[&str], key: &str) -> Value {
    let fields = field_rows(records, owners, key);
    let status = match (owners.len(), fields.is_empty()) {
        (0, _) => "owner unavailable",
        (1, true) => "no bound wire field",
        (1, false) => "bound wire field; inspect branch and presence",
        _ => "ambiguous owner",
    };
    json!({"status":status,"fields":fields.into_iter().map(|(id,r)|json!({"id":id,"presence":r["finding"]["fact"]["presence"],"evidence":r["evidence"]})).collect::<Vec<_>>()})
}

fn negative(records: &Value, owners: &[&str], scope: &str, property: &str) -> Value {
    if owners.len() != 1 {
        return json!({"result":"owner absent or ambiguous"});
    }
    let fields = field_rows(records, owners, scope);
    let identifiers: Vec<_> = fields.iter().map(|(id, _)| id).collect();
    match property {
        "default" => {
            let defaults: Vec<_> = entries(records)
                .filter(|(_, r)| {
                    let f = &r["finding"]["fact"];
                    f["kind"] == "named_omission_default"
                        && f["key"] == scope
                        && f["message"]
                            .as_str()
                            .and_then(|s| s.strip_prefix("message_semantic:"))
                            == Some(owners[0])
                })
                .map(|(id, _)| id)
                .chain(
                    fields
                        .iter()
                        .filter(|(_, r)| !r["finding"]["fact"]["default"].is_null())
                        .map(|(id, _)| *id),
                )
                .collect();
            let status = if !defaults.is_empty() {
                "inspect added omission default"
            } else if fields.is_empty() {
                "field unavailable; no default"
            } else {
                "default withheld on a retained field"
            };
            json!({"result":status,"candidates":defaults,"fields":identifiers})
        }
        "positional binding" => {
            json!({"result":if fields.is_empty(){"no such positional field"}else{"inspect positional attribution"},"fields":identifiers})
        }
        "unconditional presence" => {
            json!({"result":"partial field observation","presence":fields.iter().map(|(_,r)|&r["finding"]["fact"]["presence"]).collect::<Vec<_>>(),"fields":identifiers})
        }
        "minimum" | "getConfigB minimum" => {
            let variants: Vec<_> = entries(records)
                .filter(|(_, r)| {
                    r["finding"]["fact"]["message"]
                        .as_str()
                        .and_then(|s| s.strip_prefix("message_semantic:"))
                        == Some(owners[0])
                })
                .flat_map(|(_, r)| values(&r["finding"]["fact"]["variants"]))
                .filter(|v| v["selector"]["equals"]["value"] == scope)
                .map(|v| json!({"selector":v["selector"],"contract":v["contract"]}))
                .collect();
            json!({"result":"branch contract observation","variants":variants})
        }
        _ => json!({"result":"requires source interpretation"}),
    }
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [reference, coverage, history, master, out] = args else {
        return Err("Usage: loss-controls REFERENCE COVERAGE HISTORY MASTER OUTPUT".into());
    };
    let hash = sha(Path::new(reference))?;
    let reference: Reference = serde_json::from_value(read(Path::new(reference))?)?;
    let coverage = read(Path::new(coverage))?;
    let history = read(Path::new(history))?;
    let master = Path::new(master);
    if history["reference_sha256"] != hash
        || coverage["source_sha256"] != reference.source_sha256
        || history["master_manifest_sha256"] != sha(&master.join("manifest.json"))?
    {
        return Err("Inputs do not match trace".into());
    }
    let master = load_master(master)?;
    if sha_bytes(master.source.as_bytes())? != reference.source_sha256 {
        return Err("Different original source".into());
    }
    let typed = Records::new(&master.ir, &master.source);
    let mut keys = Vec::new();
    for p in &reference.properties {
        if p.subject.property == "dictionary_role" && p.subject.expected == "suggested metric" {
            let owners = typed.owners(
                p.declaration.ok_or("Missing dictionary scope")?,
                &p.subject.owner,
            );
            keys.push(json!({"owner":p.subject.owner,"branch":p.subject.branch,"key":p.subject.binding,"witness":p.witnesses,"assessment":dictionary(typed.records,&owners,&p.subject.binding)}));
        }
    }
    let mut catalogue = Vec::new();
    let mut claims = Vec::new();
    for c in reference
        .candidates
        .iter()
        .filter(|c| matches!(c.role.as_str(), "declaration" | "disputed" | "reserved"))
    {
        let turns:Vec<_>=entries(&history["turns"]).filter(|(_,t)|matches!(t["stage"].as_str(),Some("catalogue proposal"|"catalogue assessment"))&&values(&t["owners"]).count()==1&&values(&t["owners"]).any(|n|n.as_u64()==Some(c.span[0] as u64))).map(|(n,t)|json!({"turn":n,"role":t["stage"],"answer":t["outcome"],"request":t["request_sha256"],"reply":t["reply_sha256"]})).collect();
        let owners = typed.owners(c.span, &c.token);
        catalogue.push(json!({"source":c.span,"name":c.token,"role":c.role,"owners":owners,"catalogue_turns":(history["receipts_observed"]==true).then_some(turns)}));
        for n in values(&coverage["nonclaims"]).filter(|n| n["owner"] == c.token) {
            let observation = negative(
                typed.records,
                &owners,
                n["scope"].as_str().unwrap_or(""),
                n["property"].as_str().unwrap_or(""),
            );
            claims.push(json!({"source":n,"assessment":observation}));
        }
    }
    let mut decisions = BTreeMap::<_, Vec<_>>::new();
    for (owner, rows) in entries(&master.ir["position_reviews"]["owners"]) {
        for r in values(rows) {
            let verdict = r["reply"]
                .as_str()
                .and_then(|s| serde_json::from_str::<Value>(s).ok());
            if verdict.as_ref().is_some_and(|v| v["entailed"] == false) {
                decisions.entry(owner).or_default().push(json!({"position":r["position"],"field":r["proposal"]["id"],"profile":r["inference_profile"],"proposal_evidence":r["proposal"]["evidence"],"numbered_evidence":r["numbered_evidence"]}));
            }
        }
    }
    write(
        Path::new(out),
        &json!({"source_sha256":reference.source_sha256,"reference_sha256":hash,"catalogue":catalogue,"advisory_dictionary":keys,"reviewed_negative_controls":claims,"persisted_explicit_position_denials":decisions}),
    )
}
#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/loss_controls_test.rs"]
mod tests;
