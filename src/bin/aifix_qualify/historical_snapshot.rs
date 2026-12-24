// SPDX-License-Identifier: Apache-2.0

use super::{
    field_history::verified_scopes,
    fixtures::{Result, inventory, read},
    historical_records::Policy,
    metrics::{entries, load_master, text, values},
    source_contracts::one,
    typed_codegen::audit_package,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

type Counts = BTreeMap<String, i64>;

fn require(condition: bool, label: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(format!("Unexpected historical snapshot change: {label}").into())
    }
}

fn object(value: &mut Value) -> Result<&mut serde_json::Map<String, Value>> {
    value
        .as_object_mut()
        .ok_or("Expected snapshot report object".into())
}

fn array(value: &mut Value) -> Result<&mut Vec<Value>> {
    value
        .as_array_mut()
        .ok_or("Expected snapshot report array".into())
}

fn amount(counts: &Counts, key: &str) -> i64 {
    counts.get(key).copied().unwrap_or_default()
}

fn bump(counts: &mut Counts, key: &str, delta: i64) {
    *counts.entry(key.into()).or_default() += delta;
}

fn subtract(value: &mut Value, delta: i64) -> Result<i64> {
    let count = value.as_i64().ok_or("Missing numeric snapshot counter")? - delta;
    require(count >= 0, "negative snapshot counter")?;
    *value = json!(count);
    Ok(count)
}

fn totals(old: &Value, new: &mut Value, counts: &Counts) -> Result<()> {
    for (key, delta) in counts {
        let map = object(&mut new["blockers_by_requirement_and_status"])?;
        let value = map.entry(key).or_insert(json!(0));
        if subtract(value, *delta)? == 0
            && old["blockers_by_requirement_and_status"].get(key).is_none()
        {
            map.remove(key);
        }
    }
    Ok(())
}

fn span<'a>(source: &'a str, value: &Value) -> Result<&'a str> {
    let a: usize = serde_json::from_value(value["start"].clone())?;
    let b: usize = serde_json::from_value(value["end"].clone())?;
    source
        .get(a..b)
        .filter(|text| !text.is_empty())
        .ok_or("Unexpected snapshot source range".into())
}

fn witness<'a>(source: &'a str, address: &str) -> Result<&'a str> {
    let (a, b) = address
        .strip_prefix("evidence:")
        .and_then(|id| id.split_once(':'))
        .ok_or("Invalid snapshot evidence reference")?;
    source
        .get(a.parse::<usize>()?..b.parse::<usize>()?)
        .filter(|text| !text.is_empty())
        .ok_or("Unexpected snapshot source witness".into())
}

fn obligation_findings(old: &Value, new: &mut Value, source: &str) -> Result<(Counts, Counts)> {
    let mut blockers = BTreeMap::new();
    let mut obligations = BTreeMap::new();
    for (owner, current) in object(&mut new["messages"])? {
        let previous = &old["messages"][owner];
        let Some([name]) = current["names"].as_array().map(Vec::as_slice) else {
            continue;
        };
        let (category, requirement, status) = match name.as_str() {
            Some("I" | "i") => (
                "open_key_extensions",
                "open_key_extension_namespace",
                "unsupported_representation",
            ),
            Some("W" | "w") => (
                "named_enumerations",
                "source_named_enumerations",
                "unresolved",
            ),
            _ => continue,
        };
        let prior = previous["source_payload_gaps"]
            .get(category)
            .cloned()
            .unwrap_or_else(|| json!([]));
        let gaps = current["source_payload_gaps"]
            .get(category)
            .cloned()
            .unwrap_or_else(|| json!([]));
        if prior == gaps {
            continue;
        }
        let prior_set: BTreeSet<_> = values(&prior).map(text).collect::<Result<_>>()?;
        let gap_set: BTreeSet<_> = values(&gaps).map(text).collect::<Result<_>>()?;
        require(prior_set.is_subset(&gap_set), category)?;
        let detail = one(
            gap_set.difference(&prior_set).copied(),
            "new source obligation",
        )?;
        if category == "open_key_extensions" {
            require(
                witness(source, detail)?
                    .to_lowercase()
                    .contains("vendor specific keys may be defined"),
                detail,
            )?;
        } else {
            require(
                detail == "leapNotify"
                    && [
                        "lastMinOfDay61Sec,lastMinOfDay59Sec,notInSync}",
                        "notinSync = Not in sync",
                        "notInSync = Not in sync",
                    ]
                    .iter()
                    .all(|text| source.contains(text)),
                detail,
            )?;
        }
        bump(&mut obligations, category, 1);
        let map = object(&mut current["source_payload_gaps"])?;
        if previous["source_payload_gaps"].get(category).is_some() {
            map.insert(category.into(), prior.clone());
        } else {
            map.remove(category);
        }
        let blocker = json!({"requirement":requirement,"status":status,"detail":detail});
        for (scope, row) in object(&mut current["scopes"])? {
            if !values(&previous["scopes"][scope]["blockers"]).any(|item| *item == blocker) {
                let items = array(&mut row["blockers"])?;
                if let Some(position) = items.iter().position(|item| *item == blocker) {
                    items.remove(position);
                    if row["status"] == "blocked" {
                        bump(&mut blockers, &format!("{requirement}/{status}"), 1);
                    }
                }
            }
        }
    }
    totals(old, new, &blockers)?;
    subtract(
        &mut new["counts"]["unsupported_open_key_extension_contracts"],
        amount(&obligations, "open_key_extensions"),
    )?;
    subtract(
        &mut new["counts"]["unresolved_source_named_enumerations"],
        amount(&obligations, "named_enumerations"),
    )?;
    Ok((blockers, obligations))
}

fn source_findings(old: &Value, new: &mut Value, source: &str) -> Result<Counts> {
    let mut counts = BTreeMap::new();
    let fragmented = object(&mut new["catalogue"])?
        .remove("fragmented_source_occurrences")
        .ok_or("Missing fragmented occurrences")?;
    for row in values(&fragmented) {
        let entry = &row["occurrence"];
        let frame = text(&entry["frame"])?;
        let items: Vec<_> = frame.split_whitespace().collect();
        let selector = text(&entry["selector"])?;
        require(
            items.first().copied() == Some(selector)
                && entry["count"] == values(&entry["fields"]).count()
                && entry["count"] == items.len().saturating_sub(1),
            "fragmented original frame shape",
        )?;
        let mut frame_found = false;
        for cell in values(&entry["cells"]) {
            let quote = span(source, &cell["span"])?;
            require(cell["quote"] == quote, "fragmented original cell")?;
            frame_found |= quote.contains(&format!("\"{frame}\""));
        }
        require(frame_found, "quoted original frame")?;
        bump(&mut counts, &format!("joined_{}", text(&row["status"])?), 1);
    }
    let supplemental = object(&mut new["catalogue"])?
        .remove("supplemental_source_occurrences")
        .ok_or("Missing supplemental occurrences")?;
    for row in values(&supplemental) {
        let name = text(&row["name"])?;
        require(
            span(source, &row["introduction"])?.contains(name),
            "original supplemental introduction",
        )?;
        for witness in values(&row["witnesses"]) {
            span(source, &witness["primary"])?;
            span(source, &witness["explanation"])?;
        }
        if row["status"] == "associated" {
            let owner = text(one(values(&row["candidates"]), "supplemental owner")?)?;
            require(
                values(&new["messages"][owner]["names"]).any(|item| item == name)
                    && values(&row["witnesses"]).next().is_some(),
                "supplemental association",
            )?;
        }
        bump(
            &mut counts,
            &format!("supplemental_{}", text(&row["status"])?),
            1,
        );
    }
    require(
        verified_scopes(old) == verified_scopes(new),
        "source inventory scopes",
    )?;
    Ok(counts)
}

fn interval_findings(old: &Value, new: &mut Value, source: &str, records: &Value) -> Result<i64> {
    let mut added = 0;
    let mut counted = 0;
    let domain = "statusCode = 0..=65535";
    let category = "source_integer_interval";
    let status = "unsupported_representation";
    for (owner, current) in object(&mut new["messages"])? {
        let previous = &old["messages"][owner];
        let Some(mut gaps) =
            object(&mut current["source_payload_gaps"])?.remove("interval_conflicts")
        else {
            continue;
        };
        require(
            current["names"] == json!(["g"])
                && previous["source_payload_gaps"]
                    .get("interval_conflicts")
                    .is_none(),
            "new interval gap owner",
        )?;
        let subject = format!("message_semantic:{owner}");
        let record = one(
            entries(records)
                .map(|(_, record)| &record["finding"]["fact"])
                .filter(|fact| {
                    fact["message"] == subject && fact["binding"]["name"] == "statusCode"
                }),
            "status code source declaration",
        )?;
        require(
            record["value"] == json!({"kind":"integer_enumeration","values":[0,65535]})
                && entries(&gaps).count() == 1,
            "archived endpoint-only enumeration",
        )?;
        let citations = object(&mut gaps)?
            .remove(domain)
            .ok_or("Missing exact interval")?;
        let id = text(one(values(&citations), "original interval witness")?)?;
        require(
            witness(source, id)?.contains("statusCode=&lt;int 0 to 65535&gt;"),
            "original interval source",
        )?;
        let blocker = json!({"requirement":category,"status":status,"detail":format!("{domain}; endpoint-only enumeration, source {{\"{id}\"}}")});
        let mut hits = 0;
        for (scope, row) in object(&mut current["scopes"])? {
            let blockers = array(&mut row["blockers"])?;
            if let Some(index) = blockers.iter().position(|item| *item == blocker) {
                require(
                    !values(&previous["scopes"][scope]["blockers"]).any(|item| *item == blocker),
                    "new interval blocker",
                )?;
                blockers.remove(index);
                counted += i64::from(row["status"] == "blocked");
                hits += 1;
            }
        }
        require(hits > 0, "witnessed interval blocked its qualified scope")?;
        added += 1;
    }
    if counted > 0 {
        require(
            object(&mut new["blockers_by_requirement_and_status"])?
                .remove(&format!("{category}/{status}"))
                == Some(json!(counted)),
            "interval blocker count",
        )?;
    }
    Ok(added)
}

fn reliable_findings(
    old: &Value,
    new: &mut Value,
    source: &str,
    records: &Value,
) -> Result<Counts> {
    let mut accepted = Counts::new();
    let intervals = interval_findings(old, new, source, records)?;
    if intervals > 0 {
        bump(&mut accepted, "source_integer_interval", intervals);
    }
    let mut scope_counts = Counts::new();
    let mut count_changes = Counts::new();
    for (owner, current) in object(&mut new["messages"])? {
        let previous = &old["messages"][owner];
        if current["names"] != json!(["L"]) || *current == *previous {
            continue;
        }
        require(
            [
                "networkStatus={online, offline}faultStatus={fault, ready}",
                "Network Status (networkStatus)",
                "Fault Status (faultStatus)",
            ]
            .iter()
            .all(|witness| source.contains(witness)),
            "mixed-presence L original witnesses",
        )?;
        let names = BTreeSet::from(["networkStatus", "faultStatus"]);
        let mut details = BTreeMap::new();
        for (gap, requirement, counter) in [
            (
                "named",
                "literal_named_payload_bindings",
                "unresolved_source_named_slots",
            ),
            (
                "named_enumerations",
                "source_named_enumerations",
                "unresolved_source_named_enumerations",
            ),
        ] {
            let old = &previous["source_payload_gaps"][gap];
            let new = &current["source_payload_gaps"][gap];
            let old_list: Vec<_> = values(old).map(text).collect::<Result<_>>()?;
            let new_list: Vec<_> = values(new).map(text).collect::<Result<_>>()?;
            let old_set: BTreeSet<_> = old_list.iter().copied().collect();
            let new_set: BTreeSet<_> = new_list.iter().copied().collect();
            require(
                old_set.is_subset(&new_set)
                    && new_set
                        .difference(&old_set)
                        .all(|item| names.contains(item)),
                gap,
            )?;
            if new != old {
                details.insert(requirement, (old_list.join(", "), new_list.join(", ")));
                let change = i64::try_from(new_list.len())? - i64::try_from(old_list.len())?;
                current["source_payload_gaps"][gap] = old.clone();
                bump(&mut count_changes, counter, change);
                bump(&mut accepted, &format!("{gap}_paired_braces"), change);
            }
        }
        for (scope, row) in object(&mut current["scopes"])? {
            let old = &previous["scopes"][scope];
            require(
                row["status"] == old["status"] && row["artifact"] == old["artifact"],
                scope,
            )?;
            if row["requirements"].is_object()
                && row["requirements"]["payload_contract"]
                    != old["requirements"]["payload_contract"]
            {
                require(
                    row["requirements"]["payload_contract"] == "conflicting"
                        && matches!(
                            old["requirements"]["payload_contract"].as_str(),
                            Some("missing" | "unresolved" | "resolved")
                        ),
                    "source presence readiness",
                )?;
                row["requirements"]["payload_contract"] =
                    old["requirements"]["payload_contract"].clone();
            }
            let blocked = row["status"] == "blocked";
            let blockers = array(&mut row["blockers"])?;
            let mut adjusted = Vec::new();
            for blocker in blockers.drain(..) {
                if values(&old["blockers"]).any(|item| *item == blocker) {
                    adjusted.push(blocker);
                    continue;
                }
                let requirement = text(&blocker["requirement"])?;
                let status = text(&blocker["status"])?;
                let replacement = if let Some((before, expected)) = details.get(requirement) {
                    require(
                        status == "unresolved" && blocker["detail"] == *expected,
                        requirement,
                    )?;
                    (!before.is_empty())
                        .then(|| json!({"requirement":requirement,"status":status,"detail":before}))
                } else {
                    require(
                        requirement == "payload_contract"
                            && status == "conflicting"
                            && blocker["detail"].is_null(),
                        requirement,
                    )?;
                    let prior =
                        values(&old["blockers"]).find(|item| item["requirement"] == requirement);
                    require(
                        prior.is_none_or(|item| item["status"] == "unresolved"),
                        requirement,
                    )?;
                    prior.cloned()
                };
                if blocked {
                    bump(&mut scope_counts, &format!("{requirement}/{status}"), 1);
                }
                if let Some(replacement) = replacement {
                    require(
                        values(&old["blockers"]).any(|item| *item == replacement),
                        requirement,
                    )?;
                    if blocked {
                        bump(
                            &mut scope_counts,
                            &format!("{requirement}/{}", text(&replacement["status"])?),
                            -1,
                        );
                    }
                    adjusted.push(replacement);
                }
            }
            *blockers = adjusted;
        }
    }
    for (key, count) in count_changes {
        subtract(&mut new["counts"][key], count)?;
    }
    totals(old, new, &scope_counts)?;
    Ok(accepted)
}

pub(super) fn case(folder: &Path, policy: Policy) -> Result<Value> {
    let master = folder.join("master");
    require(
        json!(inventory(&master)?) == read(&folder.join("input-hashes.json"))?,
        "immutable archived master",
    )?;
    let load = |side: &str| -> Result<_> {
        let saved: BTreeMap<String, String> =
            serde_json::from_value(read(&folder.join(format!("{side}-output-hashes.json")))?)?;
        let output = folder.join(side);
        let actual = if output.exists() {
            inventory(&output)?
        } else {
            BTreeMap::new()
        };
        require(actual == saved, side)?;
        Ok(actual)
    };
    let before = load("baseline")?;
    let after = load("candidate")?;
    let changed: BTreeSet<_> = before
        .keys()
        .chain(after.keys())
        .filter(|key| before.get(*key) != after.get(*key))
        .collect();
    require(
        changed.iter().all(|key| key.as_str() == "manifest.json"),
        "only generated manifest can differ",
    )?;
    if !before.contains_key("manifest.json") {
        let prior = fs::read_to_string(folder.join("baseline.log"))?;
        let next = fs::read_to_string(folder.join("candidate.log"))?;
        let prior = prior.lines().last().unwrap_or_default();
        require(
            prior.contains("Invalid original payload obligation witnesses")
                && next.lines().last() == Some(prior),
            "expected original obligation rejection",
        )?;
        return Ok(json!({"rejected":prior}));
    }
    let old = read(&folder.join("baseline/manifest.json"))?;
    let mut new = read(&folder.join("candidate/manifest.json"))?;
    let scopes = verified_scopes(&new);
    require(
        verified_scopes(&old) == scopes
            && new["counts"]["failed_verification_scopes"] == 0
            && new["counts"]["llm_code_generation_calls"] == 0,
        "offline independently verified scopes",
    )?;
    if !scopes.is_empty() {
        let package = folder
            .join("candidate")
            .join(text(&new["cargo_crate"]["path"])?);
        if !package.join("Cargo.toml").is_file() {
            return Err("Missing candidate Cargo library".into());
        }
        audit_package(&package, &master.join("manifest.json"), &new)?;
    }
    let collection = load_master(&master)?;
    let (blockers, mut obligations) = obligation_findings(&old, &mut new, &collection.source)?;
    let additional = match policy {
        Policy::Obligation => Counts::new(),
        Policy::Reliable => reliable_findings(
            &old,
            &mut new,
            &collection.source,
            &collection.ir["message_semantics"],
        )?,
        Policy::Source => source_findings(&old, &mut new, &collection.source)?,
    };
    for (key, value) in additional {
        bump(&mut obligations, &key, value);
    }
    require(old == new, "all remaining semantic and readiness fields")?;
    Ok(
        json!({"verified_scopes":scopes.len(),"additional_scope_blockers":blockers,"additional_source_obligations":obligations,"changed_files":changed}),
    )
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [policy, cases, masters] = args else {
        return Err(
            "Usage: historical-master <obligation|reliable|source> CASES MASTERS_JSON".into(),
        );
    };
    let policy = Policy::parse(policy)?;
    let cases = Path::new(cases);
    let inputs = read(Path::new(masters))?;
    let results = entries(&inputs)
        .map(|(label, _)| {
            if label.is_empty()
                || !label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
            {
                return Err("Invalid corpus label".into());
            }
            Ok((
                label.clone(),
                case(&cases.join(label), policy).map_err(|error| format!("{label}: {error}"))?,
            ))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    println!("{}", serde_json::to_string_pretty(&results)?);
    Ok(())
}
