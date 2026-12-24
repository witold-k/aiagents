// SPDX-License-Identifier: Apache-2.0

use super::{
    extraction::Reference,
    field_history::master_folder,
    fixtures::{Result, read, sha, write},
    ledger::linked_record,
    metrics::{Master, entries, load_master, sha_bytes, text, values},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const PROJECTIONS: &[&str] = &[
    "first_type",
    "first_unit",
    "first_default",
    "rolloff_default",
    "min_count",
    "first_extra_rx",
    "max_rx",
    "interval_unit",
    "serial_key",
    "omission_default",
    "rate_unit",
    "epoch_key",
    "search_default",
    "count",
    "printed_count",
    "second_type",
    "second_values",
    "first_rx_extension",
    "first_tx_extension",
    "time_epoch",
    "minimum_omission",
    "unit",
    "latitude_unit",
    "mute_key",
    "unmute_value",
    "request_key",
    "response_key",
];

fn at_path<'a>(mut item: &'a Value, path: &[&str]) -> Option<&'a Value> {
    for key in path {
        item = item.get(key)?;
    }
    Some(item)
}

pub(super) fn primary_value(owner: &str, property: &str, fact: &Value) -> Option<Value> {
    let kind = fact["kind"].as_str()?;
    let binding = &fact["binding"];
    let name = binding["name"].as_str().unwrap_or_default();
    let position = (binding["kind"] == "position")
        .then(|| binding["index"].as_u64())
        .flatten();
    let path = match (kind, property, position, name) {
        ("cardinality" | "open_cardinality", "min_count", _, _) => fact.get("minimum"),
        ("named_omission_default", "rolloff_default", _, _) if fact["key"] == "rof" => {
            fact.get("spelling")
        }
        ("parameter", "first_type", Some(0), _) => {
            return Some(match fact["value"]["kind"].as_str() {
                Some("logical_integer") => json!("int"),
                Some("logical_decimal") => json!("float"),
                Some("logical_text") => json!("string"),
                _ => Value::Null,
            });
        }
        ("parameter", "first_unit" | "interval_unit", Some(0), _) => fact.get("unit"),
        ("parameter", "first_default", Some(0), _) => Some(&fact["default"]["value"]),
        ("parameter", "rate_unit", Some(4), _) if owner == "c" => fact.get("unit"),
        ("parameter", "omission_default", Some(4), _) if owner == "c" => {
            at_path(fact, &["default", "value"])
        }
        ("parameter", "first_extra_rx" | "max_rx", _, _)
            if binding["prefix"] == "rx" && binding["kind"] == "indexed_key" =>
        {
            at_path(
                binding,
                &[
                    "domain",
                    if property == "first_extra_rx" {
                        "minimum"
                    } else {
                        "maximum"
                    },
                ],
            )
        }
        ("parameter", "serial_key", _, "modemSerialNo") | ("parameter", "epoch_key", _, "time") => {
            binding.get("name")
        }
        ("parameter", "search_default", Some(2), _)
        | ("parameter", "rolloff_default", _, "rof") => at_path(fact, &["default", "value"]),
        _ => None,
    };
    path.cloned()
}

fn extra_value(property: &str, subject: &str, id: &str, fact: &Value) -> Option<Value> {
    let binding = &fact["binding"];
    let kind = fact["kind"].as_str()?;
    let position = (binding["kind"] == "position")
        .then(|| binding["index"].as_u64())
        .flatten();
    let mapped = match property {
        "mute_key" => Some("txMuteState"),
        "request_key" => Some("extCmd"),
        "response_key" => Some("replyTo"),
        _ => None,
    };
    if let Some(name) = mapped {
        return (kind == "parameter"
            && (binding["name"] == name || id == format!("{subject}:{name}")))
        .then(|| binding.get("name").unwrap_or(binding).clone());
    }
    match (kind, property, position) {
        ("cardinality", "count" | "printed_count", _) if fact["minimum"] == fact["maximum"] => {
            Some(fact["minimum"].clone())
        }
        ("documented_field_unit", "latitude_unit", _) if fact["label"] == "Latitude" => {
            Some(fact["unit"].clone())
        }
        ("parameter", "time_epoch", _) if binding["name"] == "time" => {
            Some(if fact["unit"] == "seconds since GPS epoch" {
                json!("GPS")
            } else {
                fact["unit"].clone()
            })
        }
        ("parameter", "unit", Some(0)) => Some(fact["unit"].clone()),
        ("parameter", "minimum_omission", Some(1)) if fact["default"].is_object() => {
            Some(fact["default"]["value"].clone())
        }
        ("parameter", "second_values", Some(1))
            if fact["value"]["kind"] == "canonical_enumeration" =>
        {
            Some(fact["value"]["values"].clone())
        }
        ("parameter", "second_type", Some(1))
            if matches!(
                fact["value"]["kind"].as_str(),
                Some("canonical_enumeration" | "logical_text")
            ) =>
        {
            Some(json!("string"))
        }
        ("parameter", "first_rx_extension" | "first_tx_extension", _)
            if binding["kind"] == "indexed_key" =>
        {
            let prefix = if property == "first_rx_extension" {
                "rx"
            } else {
                "tx"
            };
            (binding["prefix"] == prefix && !binding["domain"]["minimum"].is_null())
                .then(|| json!(format!("{prefix}{}", binding["domain"]["minimum"])))
        }
        _ => None,
    }
}

fn projection<'a>(
    owner: &str,
    property: &str,
    subject: &str,
    records: &'a Value,
) -> Result<Option<(&'a str, Value)>> {
    let mut hits = Vec::new();
    for (id, record) in entries(records) {
        let fact = &record["finding"]["fact"];
        if property == "unmute_value"
            && fact["kind"] == "enumeration_meanings"
            && fact["parameter"] == format!("{subject}:txMuteState")
        {
            hits.extend(
                entries(&fact["labels"])
                    .filter(|&(_, meaning)| meaning == "unmuted")
                    .map(|(literal, _)| (id.as_str(), json!(literal))),
            );
        }
        if fact["message"] == subject
            && let Some(value) = extra_value(property, subject, id, fact)
                .or_else(|| primary_value(owner, property, fact))
        {
            hits.push((id.as_str(), value));
        }
    }
    match hits.len() {
        0 => Ok(None),
        1 => Ok(hits.pop()),
        _ => Err(format!("Competing typed bindings for {subject}/{property}").into()),
    }
}

fn offsets(span: &Value) -> Result<(usize, usize)> {
    Ok((
        serde_json::from_value(span["start"].clone())?,
        serde_json::from_value(span["end"].clone())?,
    ))
}

fn excerpt<'a>(source: &'a str, span: &Value) -> Result<&'a str> {
    let (a, b) = offsets(span)?;
    source
        .get(a..b)
        .ok_or_else(|| format!("Invalid original source span {a}..{b}").into())
}

fn equivalent(property: &str, reported: &Value, expected: &str) -> bool {
    if property == "second_values" {
        let mut words = expected.split(',').collect::<Vec<_>>();
        let mut values: Vec<_> = values(reported).filter_map(Value::as_str).collect();
        words.sort_unstable();
        values.sort_unstable();
        return words == values;
    }
    reported.as_str().map_or_else(
        || serde_json::from_str::<Value>(expected).is_ok_and(|value| &value == reported),
        |value| value == expected,
    )
}

fn publication(document: &Path, config: &Reference) -> Result<Value> {
    let master = master_folder(document)?;
    let Master { source, ir } = load_master(&master)?;
    let generation = read(&document.join("generated/manifest.json"))?;
    if sha_bytes(source.as_bytes())? != config.source_sha256
        || generation["source_fingerprint"] != ir["document"]["source_fingerprint"]
    {
        return Err(format!(
            "Unmatched source or generation manifest in {}",
            document.display()
        )
        .into());
    }
    let manifest = read(&master.join("manifest.json"))?;
    let nodes: BTreeMap<_, _> = values(&ir["graph"]["nodes"])
        .map(|node| Ok((text(&node["id"])?, node)))
        .collect::<Result<_>>()?;
    let mut owners: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
    for (entity, item) in entries(&generation["messages"]) {
        for declaration_id in values(&item["declarations"]) {
            let declaration = nodes
                .get(text(declaration_id)?)
                .ok_or("Missing declaration in published IR")?;
            for alternative in values(&declaration["alternatives"]) {
                let name = text(&alternative["name"])?;
                let Some(row) = config.cases.get(name).and_then(|case| case.row) else {
                    continue;
                };
                let node = nodes
                    .get(text(&alternative["name_evidence"])?)
                    .ok_or("Missing name evidence")?;
                let (start, end) = offsets(&node["span"])?;
                if row.0 <= start
                    && start < end
                    && end <= row.1
                    && source.get(start..end) == Some(name)
                {
                    owners.entry(name).or_default().insert(entity);
                }
            }
        }
    }
    let mut by_case = BTreeMap::new();
    for (name, case) in &config.cases.0 {
        let owners = owners.remove(name.as_str()).unwrap_or_default();
        if owners.len() != 1 {
            by_case.insert(name, json!({"candidates":owners, "properties":{}}));
            continue;
        }
        let entity = owners.into_iter().next().unwrap();
        let component = read(&master.join(text(&manifest["messages"][entity])?))?;
        let subject = format!("message_semantic:{entity}");
        let mut properties = BTreeMap::new();
        for (key, target) in case
            .targets
            .0
            .iter()
            .filter(|(key, _)| PROJECTIONS.contains(&key.as_str()))
        {
            let Some((id, value)) = projection(name, key, &subject, &ir["message_semantics"])?
            else {
                properties.insert(key, json!({"status":"record_absent"}));
                continue;
            };
            let record = linked_record(&ir, &component, id, &source)?;
            let status = match target.1.as_deref() {
                None if value.is_null() => "no_value_recorded",
                None => "value_requires_source_review",
                Some(_) if value.is_object() => "different_binding",
                Some(expected) if equivalent(key, &value, expected) => "consistent",
                Some(_) => "different_value",
            };
            properties.insert(
                key,
                json!({"status":status, "record_id":id, "value":value,
                "evidence":record["evidence"], "finding_status":record["finding"]["status"]}),
            );
        }
        let entry = &generation["messages"][entity];
        by_case.insert(name, json!({"owner":entity, "operative_outgoing":entry["operative"]["outgoing"],
            "outgoing_payload_ready":entry["scopes"]["payload"]["ready"],
            "text_codec_verified":entry["scopes"]["text_frame_codec"]["independent_verification"] == "verified",
            "properties":properties}));
    }
    Ok(serde_json::to_value(by_case)?)
}

fn source_inventory(source: &str, plan: &Value, config: &Reference) -> Result<Vec<Value>> {
    if plan["coordinate_space"] != "original_source_utf8_bytes"
        || plan["document"]["source_bytes"] != source.len()
    {
        return Err("Source plan does not report the expected original byte spans".into());
    }
    let mut counts = Vec::new();
    for (owner, case) in &config.cases.0 {
        let (start, end) = case.row.ok_or("Missing source row for pilot case")?;
        let mut rows = Vec::new();
        for item in values(&plan["source_occurrences"])
            .map(|item| &item["source"])
            .filter(|item| item["role"] == "declaration_candidate" && item["token"] == *owner)
        {
            let (a, b) = offsets(&item["span"])?;
            if start <= a && a < b && b <= end {
                rows.push(item);
            }
        }
        let mut keys: Vec<_> = case
            .targets
            .0
            .iter()
            .filter(|(key, _)| ["count", "printed_count", "min_count"].contains(&key.as_str()))
            .collect();
        keys.sort_by_key(|(key, _)| key);
        for (key, expected) in keys {
            let mut candidates = Vec::new();
            if let [row] = &rows[..] {
                for bound in values(&row["printed_bounds"]) {
                    let minimum = &bound["bound"]["minimum"];
                    if key == "min_count" || *minimum == bound["bound"]["maximum"] {
                        candidates.push(json!({"value":minimum, "cell":bound["cell"], "cell_text":excerpt(source, &bound["cell"])?,
                            "heading":bound["heading"], "heading_text":excerpt(source, &bound["heading"])?}));
                    }
                }
            }
            let expected_integer: Option<i64> =
                expected.1.as_deref().map(str::parse).transpose()?;
            let status = if rows.len() != 1 {
                "source_candidate_absent"
            } else if candidates.is_empty() {
                "no_matching_printed_bound"
            } else if candidates
                .iter()
                .all(|row| row["value"].as_i64() == expected_integer)
            {
                "consistent_candidate"
            } else {
                "different_or_conflicting_candidate"
            };
            counts.push(json!({"owner":owner, "property":key, "expected":expected.1, "candidates":candidates,"status":status}));
        }
    }
    Ok(counts)
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [reference, pilot, output, arguments @ ..] = args else {
        return Err("Usage: extraction-trace REFERENCE PILOT OUTPUT --publication LABEL DOCUMENT [...] [--source-plan PLAN]".into());
    };
    let mut source_plan = None;
    let mut publications = Vec::new();
    let mut rest = arguments;
    while let Some((flag, args)) = rest.split_first() {
        rest = match (flag.as_str(), args) {
            ("--source-plan", [file, args @ ..]) => {
                source_plan = Some(Path::new(file));
                args
            }
            ("--publication", [label, document, args @ ..]) => {
                publications.push((label, Path::new(document)));
                args
            }
            _ => return Err(format!("Invalid extraction trace option {flag}").into()),
        };
    }
    let (_, first) = publications
        .first()
        .ok_or("At least one --publication is required")?;
    let pilot = Path::new(pilot);
    let inputs = read(&pilot.join("inputs.json"))?;
    let config = Reference::load(Path::new(reference))?;
    if inputs["source_sha256"] != config.source_sha256
        || inputs["reference_sha256"] != sha(Path::new(reference))?
    {
        return Err("Pilot inputs differ from the frozen source or reference".into());
    }
    let snapshots: BTreeMap<_, _> = publications
        .iter()
        .map(|(label, document)| Ok((*label, publication(document, &config)?)))
        .collect::<Result<_>>()?;
    let mut results = Vec::new();
    for line in fs::read_to_string(pilot.join("calls.jsonl"))?.lines() {
        let call: Value = serde_json::from_str(line)?;
        for claim in values(&call["claims"]) {
            let owner = text(&claim["owner"])?;
            let key = text(&claim["property"])?;
            let stages: BTreeMap<_, _> = snapshots
                .iter()
                .map(|(label, snapshot)| {
                    (
                        *label,
                        snapshot[owner]["properties"]
                            .get(key)
                            .cloned()
                            .unwrap_or_else(|| json!({"status":"projection_not_mapped"})),
                    )
                })
                .collect();
            results.push(json!({"call":call["label"], "mode":call["mode"], "owner":owner, "property":key,
                "proposal":claim,"production_projection":stages,"pilot_proposal_admission":"separate_validator_trial_required"}));
        }
    }
    let structural = if let Some(source_plan) = source_plan {
        let Master { source, ir } = load_master(&master_folder(first)?)?;
        let plan = read(source_plan)?;
        if plan["document"]["source_fingerprint"] != ir["document"]["source_fingerprint"] {
            return Err("Source plan and publication identify different documents".into());
        }
        Some(source_inventory(&source, &plan, &config)?)
    } else {
        None
    };
    write(
        Path::new(output),
        &json!({"source_sha256":config.source_sha256, "publications":snapshots, "property_traces":results,
        "deterministic_printed_bound_candidates":structural}),
    )
}
