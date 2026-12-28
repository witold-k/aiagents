// SPDX-License-Identifier: Apache-2.0

use super::{
    fixtures::{Result, inventory, read},
    metrics::{entries, load_master, sha_bytes, text, values},
    source_contracts::{one, supplemental_cases},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Clone, Copy)]
pub(super) enum Policy {
    Obligation,
    Reliable,
    Source,
}

impl Policy {
    pub(super) fn parse(text: &str) -> Result<Self> {
        match text {
            "obligation" => Ok(Self::Obligation),
            "reliable" => Ok(Self::Reliable),
            "source" => Ok(Self::Source),
            _ => Err("Expected obligation, reliable, or source comparison policy".into()),
        }
    }
}

fn require(condition: bool, label: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(format!("Historical publication mismatch: {label}").into())
    }
}

pub(super) fn evidence<'a>(source: &'a str, id: &str) -> Result<(usize, usize, &'a str)> {
    let (a, b) = id
        .strip_prefix("evidence:")
        .and_then(|span| span.split_once(':'))
        .ok_or("Malformed evidence address")?;
    let (a, b) = (a.parse::<usize>()?, b.parse::<usize>()?);
    Ok((
        a,
        b,
        source
            .get(a..b)
            .filter(|text| !text.is_empty())
            .ok_or("Invalid original witness range")?,
    ))
}

fn excerpts<'a>(source: &'a str, record: &Value) -> Result<Vec<&'a str>> {
    values(&record["evidence"])
        .map(|id| Ok(evidence(source, text(id)?)?.2))
        .collect()
}

fn keys(value: &Value) -> BTreeSet<&str> {
    entries(value).map(|(key, _)| key.as_str()).collect()
}

fn case_conflict(old: &Value, new: &Value, batch: &Value, source: &str) -> Result<Value> {
    let mut changes = BTreeMap::new();
    for (key, before) in entries(old).filter(|(key, before)| new[key] != **before) {
        let after = &new[key];
        let entity = key
            .strip_prefix("message_semantic:")
            .and_then(|id| id.strip_suffix(":source_payload_issue"))
            .ok_or("Unexpected revised finding")?;
        let left = &before["finding"];
        let right = &after["finding"];
        let before_evidence: BTreeSet<_> = values(&before["evidence"])
            .filter_map(Value::as_str)
            .collect();
        let after_evidence: BTreeSet<_> = values(&after["evidence"])
            .filter_map(Value::as_str)
            .collect();
        let witnesses = excerpts(source, after)?;
        let issue = text(&right["issue"])?;
        require(
            batch["messages"][entity]["names"] == json!(["W"])
                && before["requires"] == after["requires"]
                && before_evidence.is_subset(&after_evidence)
                && before_evidence.len() < after_evidence.len()
                && left["status"] == "unknown"
                && right["status"] == "conflicting"
                && issue.starts_with(text(&left["issue"])?)
                && issue.contains("leapNotify")
                && witnesses
                    .iter()
                    .any(|quote| quote.contains("lastMinOfDay59Sec,notInSync}"))
                && witnesses
                    .iter()
                    .any(|quote| quote.contains("notinSync = Not in sync")),
            key,
        )?;
        changes.insert(key, json!([left["status"], right["status"]]));
    }
    Ok(serde_json::to_value(changes)?)
}

fn reliable_records(old: &Value, new: &Value, batch: &Value, source: &str) -> Result<Value> {
    let (entity, _) = one(
        entries(&batch["messages"]).filter(|(_, row)| row["names"] == json!(["L"])),
        "mixed-presence L",
    )?;
    let local = format!("message_semantic:{entity}");
    let issue = format!("{local}:source_payload_issue");
    let mut proofs = BTreeSet::new();
    for (key, record) in entries(new).filter(|(key, _)| old.get(key).is_none() && **key != issue) {
        let name = key
            .strip_prefix(&format!("{local}:source_named_domain:"))
            .ok_or("Unexpected added record for reliable history")?;
        let (operands, set) = match name {
            "faultStatus" => (["fault", "ready"], "{fault, ready}"),
            "networkStatus" => (["offline", "online"], "{online, offline}"),
            _ => return Err(format!("Unknown original operand {name}").into()),
        };
        let witnesses = excerpts(source, record)?;
        require(
            record["finding"]
                == json!({"status":"structural","fact":{"kind":"named_value_domain","message":local,"key":name,"values":operands}})
                && record["requires"] == json!([local, format!("{local}:operative")])
                && witnesses.len() == 2
                && witnesses
                    .iter()
                    .any(|quote| quote.contains(&format!("{name}={set}")))
                && witnesses.iter().any(|quote| {
                    quote
                        .split_once(&format!("({name})"))
                        .is_some_and(|(_, quote)| quote.contains(set))
                }),
            key,
        )?;
        for proof in values(&record["evidence"]) {
            proofs.insert(text(proof)?);
        }
    }
    if new.get(&issue).is_some() && old.get(&issue).is_none() {
        let item = &new[&issue];
        require(
            item["requires"] == json!([local])
                && item["evidence"] == json!(proofs)
                && item["finding"]
                    == json!({"status":"unknown","issue":r#"Partial payload has unresolved source qualifications or missing fields (named: {"faultStatus", "networkStatus"}, indexed: {}, fixed value: {}, positional default: {}, named default: {}, optional position: {}). Missing or incompatible named enumerations: {"faultStatus", "networkStatus"}"#}),
            &issue,
        )?;
    }
    let mut changes = BTreeMap::new();
    for (key, before) in entries(old).filter(|(key, before)| new[key] != **before) {
        let owner = key
            .strip_suffix(":source_payload_issue")
            .ok_or("Unexpected revised reliable issue")?;
        let entity = owner
            .strip_prefix("message_semantic:")
            .ok_or("Invalid reliable issue owner")?;
        let row = &batch["messages"][entity];
        let gaps = &row["source_payload_gaps"]["interval_conflicts"];
        let domain = "statusCode = 0..=65535";
        require(
            row["names"] == json!(["g"]) && keys(gaps) == BTreeSet::from([domain]),
            key,
        )?;
        let citation = text(one(values(&gaps[domain]), "integer interval citation")?)?;
        require(
            evidence(source, citation)?
                .2
                .contains("statusCode=&lt;int 0 to 65535&gt;"),
            key,
        )?;
        let field = one(
            entries(old)
                .map(|(_, record)| &record["finding"]["fact"])
                .filter(|row| row["message"] == owner && row["binding"]["name"] == "statusCode"),
            "status code field",
        )?;
        require(
            field["value"] == json!({"kind":"integer_enumeration","values":[0,65535]}),
            key,
        )?;
        let evidence: BTreeSet<_> = values(&before["evidence"])
            .map(text)
            .chain([Ok(citation)])
            .collect::<Result<_>>()?;
        let mut expected = before.clone();
        expected["evidence"] = json!(evidence);
        let prefix = text(&before["finding"]["issue"])?;
        expected["finding"]["issue"] = json!(format!(
            "{prefix}. Endpoint-only enumerations omit the interior of a declared integer interval: [\"statusCode = 0..=65535\"]."
        ));
        require(expected == new[key], key)?;
        changes.insert(key, "witnessed endpoint-only enumeration");
    }
    Ok(serde_json::to_value(changes)?)
}

fn supplemental() -> BTreeMap<String, Value> {
    supplemental_cases().map(|(_,id,a,b,c,label)| {
        let subject = format!("message_semantic:{id}");
        let record = format!("{subject}:supplemental:{}:{}",a.0,c.0);
        let fact = if let Some(label) = label {
            json!({"kind":"documented_field_unit","message":subject,"label":label,"unit":"degrees"})
        } else {
            json!({"kind":"asynchronous_send_permitted","message":subject})
        };
        (record,json!({"requires":[subject,format!("{subject}:operative")],
            "evidence":([a,b,c].into_iter().map(|(a,b)|format!("evidence:{a}:{b}")).collect::<BTreeSet<_>>()),
            "finding":{"status":"structural","fact":fact}}))
    }).collect()
}

fn source_records(old: &Value, new: &Value, batch: &Value, source: &str) -> Result<Value> {
    require(
        entries(old).all(|(key, record)| new[key] == *record),
        "unchanged original facts",
    )?;
    let supplemental = supplemental();
    let mut additions = BTreeMap::new();
    for (key, item) in entries(new).filter(|(key, _)| old.get(key).is_none()) {
        require(item["finding"]["status"] == "structural", key)?;
        let fact = &item["finding"]["fact"];
        let kind = text(&fact["kind"])?;
        additions.insert(key, kind);
        if kind == "relationship" {
            let from = "message_semantic:entity:81733";
            let to = "message_semantic:entity:111839";
            let requires: BTreeSet<_> = values(&item["requires"])
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            require(
                *key == format!("{from}:relationship:controls_period_of:entity:111839")
                    && *fact
                        == json!({"kind":"relationship","from":from,"to":to,"relation":"controls_period_of"})
                    && requires
                        == BTreeSet::from([
                            from.into(),
                            format!("{from}:operative"),
                            to.into(),
                            format!("{to}:operative"),
                        ])
                    && evidence(source, "evidence:82826:82844")?.2 == "reportingInterval="
                    && values(&item["evidence"]).any(|row| row == "evidence:82826:82844")
                    && source.get(111895..112031)
                        == Some(
                            "The reporting interval of this message from the Antenna is configured with the ‘reportingInterval’ parameter of the ‘R’ message.",
                        )
                    && values(&item["evidence"])
                        .filter_map(Value::as_str)
                        .any(|id| {
                            evidence(source, id).is_ok_and(|(a, b, _)| a <= 111895 && b >= 112031)
                        }),
                key,
            )?;
            continue;
        }
        let owner = text(&fact["message"])?;
        let entity = owner
            .strip_prefix("message_semantic:")
            .ok_or("Missing source fact owner")?;
        let name = text(one(
            values(&batch["messages"][entity]["names"]),
            "original owner name",
        )?)?;
        let excerpts = excerpts(source, item)?;
        if kind == "named_value_meanings" {
            let domain = format!("{owner}:source_named_domain:leapNotify");
            require(
                name == "w"
                    && owner == "message_semantic:entity:120709"
                    && *key == format!("{owner}:source_named_meanings:leapNotify")
                    && item["requires"] == json!([owner, domain])
                    && item["evidence"]
                        == json!([
                            "evidence:123275:123407",
                            "evidence:123545:123637",
                            "evidence:123655:123751",
                            "evidence:123769:123880"
                        ]),
                key,
            )?;
            let labels: BTreeMap<_, _> = excerpts
                .iter()
                .map(|quote| {
                    let (token, label) = quote
                        .split_once('=')
                        .ok_or("Missing original named-value definition")?;
                    Ok((token.rsplit(',').next().unwrap().trim(), label.trim()))
                })
                .collect::<Result<_>>()?;
            require(
                *fact
                    == json!({"kind":"named_value_meanings","message":owner,"key":"leapNotify","labels":labels})
                    && labels.keys().copied().collect::<BTreeSet<_>>()
                        == values(&new[&domain]["finding"]["fact"]["values"])
                            .filter_map(Value::as_str)
                            .collect(),
                key,
            )?;
            continue;
        }
        require(
            item["requires"] == json!([owner, format!("{owner}:operative")]),
            key,
        )?;
        match kind {
            "documented_field_unit" if *key == format!("{owner}:source_named_unit:time") => {
                require(
                    name == "W"
                        && owner == "message_semantic:entity:86518"
                        && *fact
                            == json!({"kind":"documented_field_unit","message":owner,"label":"time","unit":"seconds since the GPS epoch"})
                        && item["evidence"]
                            == json!(["evidence:87383:87434", "evidence:87452:87457"])
                        && excerpts
                            == [
                                "GPS Time (time)Time in seconds since the GPS epoch.",
                                "time=",
                            ],
                    key,
                )?
            }
            "documented_field_unit" => {
                let label = text(&fact["label"])?;
                require(
                    supplemental.get(key) == Some(item)
                        && name == "w"
                        && ["Longitude", "Latitude"].contains(&label)
                        && fact["unit"] == "degrees"
                        && excerpts.iter().any(|quote| {
                            quote.contains(&format!("{label} in floating point degrees"))
                        })
                        && excerpts.iter().any(|quote| {
                            quote
                                .to_lowercase()
                                .contains(&format!("{} (degrees)", label.to_lowercase()))
                        })
                        && excerpts
                            .iter()
                            .any(|quote| quote.contains("\"w\" message parameters")),
                    key,
                )?;
            }
            "named_omission_default" => require(
                name == "H"
                    && owner == "message_semantic:entity:72362"
                    && *key == format!("{owner}:source_named_default:rof")
                    && fact["key"] == "rof"
                    && fact["spelling"] == "1.2"
                    && item["evidence"] == json!(["evidence:72907:73309", "evidence:73327:73331"])
                    && source.get(73327..73331) == Some("rof=")
                    && source.get(72907..73309).is_some_and(|quote| {
                        quote.contains(
                            "if the roll-off factor is not provided, it will be assumed to be 1.2.",
                        )
                    }),
                key,
            )?,
            _ => require(
                supplemental.get(key) == Some(item)
                    && name == "y"
                    && kind == "asynchronous_send_permitted"
                    && excerpts.len() == 2
                    && excerpts
                        .iter()
                        .all(|quote| quote.contains("asynchronously send")),
                key,
            )?,
        }
    }
    Ok(serde_json::to_value(additions)?)
}

pub(super) fn compare_records(
    policy: Policy,
    old: &Value,
    new: &Value,
    batch: &Value,
    source: &str,
) -> Result<Value> {
    require(
        keys(old).is_subset(&keys(new)),
        "preserved historical semantic records",
    )?;
    match policy {
        Policy::Obligation => case_conflict(old, new, batch, source),
        Policy::Reliable => reliable_records(old, new, batch, source),
        Policy::Source => source_records(old, new, batch, source),
    }
}

pub(super) fn compare_graph(policy: Policy, old: &Value, new: &Value, source: &str) -> Result<()> {
    if !matches!(policy, Policy::Source) {
        return require(old["graph"] == new["graph"], "exact saved graph");
    }
    let prior = &old["graph"];
    let current = &new["graph"];
    let left = entries(prior)
        .filter(|(key, _)| *key != "nodes")
        .collect::<BTreeMap<_, _>>();
    let right = entries(current)
        .filter(|(key, _)| *key != "nodes")
        .collect::<BTreeMap<_, _>>();
    require(left == right, "stable graph properties")?;
    let before: BTreeMap<_, _> = values(&prior["nodes"])
        .map(|node| Ok((text(&node["id"])?, node)))
        .collect::<Result<_>>()?;
    let after: BTreeMap<_, _> = values(&current["nodes"])
        .map(|node| Ok((text(&node["id"])?, node)))
        .collect::<Result<_>>()?;
    require(
        before.len() == values(&prior["nodes"]).count()
            && after.len() == values(&current["nodes"]).count()
            && before
                .iter()
                .all(|(key, node)| after.get(key) == Some(node)),
        "stable unique graph entries",
    )?;
    let refs: BTreeSet<_> = entries(&new["message_semantics"])
        .filter(|(key, _)| old["message_semantics"].get(key).is_none())
        .flat_map(|(_, item)| values(&item["evidence"]))
        .filter_map(Value::as_str)
        .collect();
    for (&id, node) in after.iter().filter(|(id, _)| !before.contains_key(*id)) {
        let (a, b, quote) = evidence(source, id)?;
        require(
            refs.contains(id)
                && node["kind"] == "evidence"
                && node["span"] == json!({"start":a,"end":b})
                && node["quote"] == quote,
            id,
        )?;
    }
    Ok(())
}

pub(super) fn ir_boundary(args: &[String]) -> Result<()> {
    let [policy, baseline, candidate] = args else {
        return Err(
            "Usage: historical-ir <reliable|source> BASELINE_OUTPUT CANDIDATE_OUTPUT".into(),
        );
    };
    let policy = Policy::parse(policy)?;
    let (baseline, candidate) = (Path::new(baseline), Path::new(candidate));
    let before = read(&baseline.join("results.json"))?;
    let after = read(&candidate.join("results.json"))?;
    require(keys(&before) == keys(&after), "saved IR input set")?;
    let mut result = BTreeMap::new();
    for name in keys(&before) {
        for key in ["source", "ir", "publication_exit"] {
            require(before[name][key] == after[name][key], key)?;
        }
        require(
            before[name]["publication_exit"] == 0,
            "original IR publication",
        )?;
        let paths = [baseline.join(name), candidate.join(name)];
        let old = load_master(&paths[0].join("master"))?;
        let new = load_master(&paths[1].join("master"))?;
        let om = read(&paths[0].join("master/manifest.json"))?;
        let nm = read(&paths[1].join("master/manifest.json"))?;
        require(
            old.source == new.source && after[name]["source"] == sha_bytes(new.source.as_bytes())?,
            "original source fingerprint",
        )?;
        for key in ["document", "generation_policy", "kind", "schema_version"] {
            require(om[key] == nm[key], key)?;
        }
        let components = |manifest: &Value| -> Result<BTreeMap<String, String>> {
            entries(&manifest["messages"])
                .map(|(id, component)| {
                    let name = Path::new(text(component)?)
                        .file_name()
                        .and_then(|name| name.to_str())
                        .ok_or("Invalid component filename")?;
                    Ok((id.clone(), name.into()))
                })
                .collect()
        };
        require(
            components(&om)? == components(&nm)? && keys(&old.ir) == keys(&new.ir),
            "stable manifest and IR keys",
        )?;
        for key in keys(&old.ir)
            .into_iter()
            .filter(|key| !matches!(*key, "schema_version" | "message_semantics"))
        {
            require(old.ir[key] == new.ir[key], key)?;
        }
        let ob = read(&paths[0].join("generated/manifest.json"))?;
        let nb = read(&paths[1].join("generated/manifest.json"))?;
        let (original, revised) = (&old.ir["message_semantics"], &new.ir["message_semantics"]);
        if original != revised {
            compare_records(policy, original, revised, &nb, &new.source)?;
        }
        let added: Vec<_> = keys(revised).difference(&keys(original)).copied().collect();
        if old.ir["schema_version"] != new.ir["schema_version"] {
            require(
                old.ir["schema_version"] == 14
                    && new.ir["schema_version"] == 15
                    && added
                        .iter()
                        .any(|key| key.contains(":source_named_domain:")),
                "witnessed historical IR version change",
            )?;
        }
        for (entity, row) in entries(&ob["messages"]) {
            let current = &nb["messages"][entity];
            require(
                row["names"] == current["names"]
                    && row["canonical_wire_identity"] == current["canonical_wire_identity"],
                entity,
            )?;
            for (scope, state) in entries(&row["scopes"]) {
                require(
                    state["independent_verification"]
                        == current["scopes"][scope]["independent_verification"],
                    scope,
                )?;
            }
        }
        let old_files = inventory(
            &paths[0]
                .join("generated")
                .join(text(&ob["cargo_crate"]["path"])?),
        )?;
        let new_files = inventory(
            &paths[1]
                .join("generated")
                .join(text(&nb["cargo_crate"]["path"])?),
        )?;
        require(
            old_files.keys().eq(new_files.keys()),
            "stable crate file paths",
        )?;
        let changed: Vec<_> = old_files
            .iter()
            .filter_map(|(name, digest)| (new_files[name] != *digest).then_some(name))
            .collect();
        require(
            changed
                .iter()
                .all(|name| matches!(name.as_str(), "README.md" | "generation.json")),
            "stable runtime and test bytes",
        )?;
        result.insert(name,json!({"source_sha256":after[name]["source"],"input_ir_sha256":after[name]["ir"],
            "independently_verified_scopes":nb["counts"]["independently_verified_scopes"],"verified_identities":nb["counts"]["independently_verified_message_identities"],
            "semantic_ir_schemas":[old.ir["schema_version"],new.ir["schema_version"]],"added_records":added,"changed_crate_files":changed,"crate_files":new_files.len()}));
    }
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
