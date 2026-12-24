// SPDX-License-Identifier: Apache-2.0

use super::fixtures::{Result, read, sha};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
    ops::RangeInclusive,
    path::Path,
    process::{Command, Stdio},
};

type Properties = BTreeMap<String, BTreeSet<(String, String)>>;
type Object = serde_json::Map<String, Value>;

pub(super) fn entries(value: &Value) -> impl Iterator<Item = (&String, &Value)> {
    value.as_object().into_iter().flatten()
}

pub(super) fn values(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn select(value: &Value, keys: &[&str]) -> Value {
    Value::Object(
        keys.iter()
            .map(|key| ((*key).into(), value[*key].clone()))
            .collect(),
    )
}

pub(super) fn text(value: &Value) -> Result<&str> {
    value
        .as_str()
        .ok_or_else(|| "Expected a string in the qualification input".into())
}

pub(super) fn integer(value: &Value) -> Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| "Expected a nonnegative integer in the qualification input".into())
}

fn gaps(manifest: &Value) -> Properties {
    entries(&manifest["messages"])
        .map(|(owner, row)| {
            let properties = entries(&row["source_payload_gaps"])
                .flat_map(|(kind, fields)| {
                    values(fields)
                        .map(|field| {
                            (
                                kind.clone(),
                                field
                                    .as_str()
                                    .map_or_else(|| field.to_string(), str::to_owned),
                            )
                        })
                        .chain(entries(fields).map(|(field, _)| (kind.clone(), field.clone())))
                })
                .collect();
            (owner.clone(), properties)
        })
        .collect()
}

fn compare(current: &Value, previous: &Value) -> Result<Value> {
    if current["source_fingerprint"] != previous["source_fingerprint"] {
        return Err("Source bytes differ".into());
    }
    let old = gaps(previous);
    let new = gaps(current);
    let shared: Vec<_> = new.keys().filter(|key| old.contains_key(*key)).collect();
    let delta = |a: &Properties, b: &Properties| -> BTreeMap<_, _> {
        shared
            .iter()
            .filter_map(|&key| {
                let removed: Vec<_> = a[key].difference(&b[key]).cloned().collect();
                (!removed.is_empty()).then_some((key.clone(), removed))
            })
            .collect()
    };
    Ok(json!({
        "retained_projection_identities": shared.len(),
        "previously_open_on_retained_identities": shared.iter().map(|key| old[*key].len()).sum::<usize>(),
        "currently_open_on_retained_identities": shared.iter().map(|key| new[*key].len()).sum::<usize>(),
        "new_identities": new.keys().filter(|key| !old.contains_key(*key)).collect::<Vec<_>>(),
        "withdrawn_identities": old.keys().filter(|key| !new.contains_key(*key)).collect::<Vec<_>>(),
        "no_longer_open_on_retained_identities": delta(&old, &new),
        "newly_open_on_retained_identities": delta(&new, &old),
    }))
}

fn measure(manifest: &Value) -> Result<Value> {
    let completion = &manifest["completion"];
    let mut attempts = BTreeMap::<_, BTreeMap<String, u64>>::new();
    for (task, attempt) in entries(&completion["attempts"]) {
        let strategy = task
            .split_once(":entity:")
            .or_else(|| task.split_once(':'))
            .map_or(task.as_str(), |(prefix, _)| prefix);
        let counts = attempts.entry(strategy).or_default();
        *counts
            .entry(text(&attempt["outcome"]["status"])?.into())
            .or_default() += 1;
        *counts
            .entry("cumulative_provider_calls".into())
            .or_default() += attempt["provider_calls"].as_u64().unwrap_or(0);
    }
    let mut open = BTreeMap::<String, usize>::new();
    for (kind, _) in gaps(manifest).into_values().flatten() {
        *open.entry(kind).or_default() += 1;
    }
    let mut codecs: Vec<_> = entries(&manifest["messages"])
        .filter_map(|(_, message)| {
            let scope = &message["scopes"]["text_frame_codec"];
            (!scope["artifact"].is_null() && scope["independent_verification"] == "verified")
                .then_some(values(&message["names"]))
        })
        .flatten()
        .map(text)
        .collect::<Result<_>>()?;
    codecs.sort_unstable();
    Ok(json!({
        "source_fingerprint": manifest["source_fingerprint"],
        "catalogue": select(&manifest["catalogue"], &["projected_entries", "operative_entries",
            "canonical_wire_identities", "entries_blocked_by_declaration_authority", "illustrative_occurrences"]),
        "counts": manifest["counts"], "open_source_properties_by_kind": open, "verified_text_codecs": codecs,
        "completion": select(completion, &["formalization", "catalogue_admission", "semantic_coverage",
            "source_grounded_repairs", "checkpointed_attempts_by_status", "termination", "model"]),
        "strategies": attempts,
    }))
}

fn source_accounting(manifest: &Value, plan: &Value) -> Result<Value> {
    let doc = &plan["document"];
    if doc["source_fingerprint"] != manifest["source_fingerprint"]
        || plan["coordinate_space"] != "original_source_utf8_bytes"
    {
        return Err("Source plan and manifest must identify the same original document".into());
    }
    let size = integer(&doc["source_bytes"])?;
    let byte_count = |spans: Vec<&Value>| -> Result<u64> {
        let mut ranges: Vec<_> = spans
            .into_iter()
            .map(|span| Ok((integer(&span["start"])?, integer(&span["end"])?)))
            .collect::<Result<_>>()?;
        ranges.sort_unstable();
        let mut total = 0;
        let mut end = 0;
        for (start, stop) in ranges {
            if start >= stop || stop > size {
                return Err(
                    format!("Invalid source range [{start}, {stop}) for {size} bytes").into(),
                );
            }
            total += stop.saturating_sub(start.max(end));
            end = end.max(stop);
        }
        Ok(total)
    };
    let rows: Vec<_> = values(&plan["source_occurrences"])
        .map(|item| &item["source"])
        .collect();
    let unclassified: Vec<_> = values(&plan["unclassified_tables"]).collect();
    Ok(json!({
        "source_bytes": size, "original_occurrences": rows.len(),
        "direct_occurrence_region_bytes": byte_count(rows.iter().map(|row| &row["region"]).collect())?,
        "regions_plus_owned_continuations_bytes": byte_count(rows.iter().flat_map(|row| {
            std::iter::once(&row["region"]).chain(values(&row["continuation"]))
        }).collect())?,
        "unclassified_table_count": unclassified.len(), "unclassified_table_bytes": byte_count(unclassified)?,
    }))
}

pub(super) struct Master {
    pub source: String,
    pub ir: Value,
}

pub(super) fn load_master(directory: &Path) -> Result<Master> {
    let root = directory.canonicalize()?;
    let manifest = read(&root.join("manifest.json"))?;
    let member = |key| -> Result<Value> {
        let path = root.join(text(&manifest[key])?).canonicalize()?;
        if !path.starts_with(&root) {
            return Err(format!("{key} is outside the master collection").into());
        }
        read(&path)
    };
    Ok(Master {
        source: text(&member("source")?)?.into(),
        ir: member("semantic_ir")?,
    })
}

fn keys<'a>(before: &'a Value, after: &'a Value) -> BTreeSet<&'a String> {
    entries(before)
        .chain(entries(after))
        .map(|(key, _)| key)
        .collect()
}

fn record_changes(before: &Value, after: &Value) -> Result<Value> {
    let supported = |row: &Value| {
        matches!(
            row["finding"]["status"].as_str(),
            Some("reviewed" | "model_supported" | "structural")
        )
    };
    let mut results = BTreeMap::<&str, BTreeMap<&str, Vec<&str>>>::new();
    for key in keys(before, after) {
        let previous = before.get(key).filter(|row| supported(row));
        let current = after.get(key).filter(|row| supported(row));
        if current == previous {
            continue;
        }
        let status = match (previous, current) {
            (None, Some(_)) => "newly_supported",
            (Some(_), None) => "support_withdrawn",
            (Some(old), Some(new)) if old["finding"] != new["finding"] => "finding_revised",
            _ => "witness_or_prerequisite_revised",
        };
        let row = current.or(previous).unwrap();
        results
            .entry(status)
            .or_default()
            .entry(text(&row["finding"]["fact"]["kind"])?)
            .or_default()
            .push(key);
    }
    Ok(json!(results))
}

pub(super) fn sha_bytes(bytes: &[u8]) -> Result<String> {
    let mut command = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    command
        .stdin
        .take()
        .ok_or("Hash input unavailable")?
        .write_all(bytes)?;
    let output = command.wait_with_output()?;
    let digest = output
        .stdout
        .get(..64)
        .filter(|bytes| output.status.success() && bytes.iter().all(u8::is_ascii_hexdigit))
        .ok_or("Unable to hash source bytes")?;
    Ok(std::str::from_utf8(digest)?.into())
}

type Contracts = BTreeMap<(String, String), Value>;

fn contracts<'a>(manifest: &'a Value, ir: &Value) -> Result<(Contracts, Option<&'a Value>)> {
    if manifest["source_fingerprint"] != ir["document"]["source_fingerprint"] {
        return Err("Generation manifest and master refer to different source bytes".into());
    }
    let mut contracts = BTreeMap::new();
    for (owner, row) in entries(&manifest["messages"]) {
        for name in ["payload", "response_payload"] {
            let scope = &row["scopes"][name];
            let direction = text(&scope["direction"])?;
            let marker = if direction == "response" {
                "response:"
            } else {
                ""
            };
            contracts.insert((owner.clone(), direction.into()), json!({
                "names":row["names"], "ready":scope["ready"], "status":scope["status"],
                "operative":row["operative"][direction], "blockers":scope["blockers"],
                "declaration_roles":row["declaration_roles"], "subject":format!("message_semantic:{marker}{owner}"),
            }));
        }
    }
    if contracts
        .values()
        .filter(|row| row["ready"] == true)
        .count() as u64
        != integer(&manifest["counts"]["complete_directional_payload_contracts"])?
    {
        return Err("Directional readiness does not reconcile with the manifest count".into());
    }
    if manifest["completion"].is_null() {
        return Ok((contracts, None));
    }
    let outcomes = &manifest["completion"]["message_outcomes"];
    let mut counts = BTreeMap::<&str, usize>::new();
    for (_, row) in entries(outcomes) {
        for (_, status) in entries(&row["operative_requirements"]) {
            *counts.entry(text(status)?).or_default() += 1;
        }
    }
    if json!(counts) != manifest["completion"]["termination"]["operative_requirements_by_status"] {
        return Err("Per-entity requirements do not reconcile with completion".into());
    }
    Ok((contracts, Some(outcomes)))
}

fn owned_records(records: &Value, subject: &str) -> BTreeSet<String> {
    let prefix = format!("{subject}:");
    entries(records)
        .filter(|(id, _)| *id == subject || id.starts_with(&prefix))
        .map(|(id, _)| id.clone())
        .collect()
}

fn dependencies(records: &Value, roots: impl IntoIterator<Item = String>) -> BTreeSet<String> {
    let mut pending: Vec<_> = roots.into_iter().collect();
    let mut seen = BTreeSet::new();
    while let Some(key) = pending.pop() {
        if let Some(record) = records.get(&key)
            && seen.insert(key)
        {
            pending.extend(
                values(&record["requires"])
                    .filter_map(Value::as_str)
                    .map(str::to_owned),
            );
        }
    }
    seen
}

fn continuation(
    current: &Value,
    previous: &Value,
    after: &Master,
    before: &Master,
) -> Result<Value> {
    let (old_contracts, old_outcomes) = contracts(previous, &before.ir)?;
    let (new_contracts, new_outcomes) = contracts(current, &after.ir)?;
    let old = &before.ir["message_semantics"];
    let new = &after.ir["message_semantics"];
    let mut readiness = Vec::new();
    let mut retained = Vec::new();
    let mut relevant = BTreeSet::new();
    let mut declarations = BTreeSet::new();
    for key in old_contracts
        .keys()
        .chain(new_contracts.keys())
        .collect::<BTreeSet<_>>()
    {
        let old_scope = old_contracts.get(key).unwrap_or(&Value::Null);
        let new_scope = new_contracts.get(key).unwrap_or(&Value::Null);
        let was_ready = old_scope["ready"] == true;
        let is_ready = new_scope["ready"] == true;
        if !(was_ready || is_ready) {
            continue;
        }
        let subject = text(if old_scope.is_null() {
            &new_scope["subject"]
        } else {
            &old_scope["subject"]
        })?;
        let record_ids = if was_ready && is_ready {
            let root = format!("{subject}:payload_contract");
            let mut ids = dependencies(old, [root.clone()]);
            ids.extend(dependencies(new, [root]));
            ids.retain(|id| old.get(id) != new.get(id));
            if ids.is_empty() {
                continue;
            }
            ids
        } else {
            let mut ids = owned_records(old, subject);
            ids.extend(owned_records(new, subject));
            ids
        };
        for scope in [old_scope, new_scope] {
            declarations.extend(entries(&scope["declaration_roles"]).map(|(id, _)| id.clone()));
        }
        relevant.extend(record_ids.iter().cloned());
        let change = json!({"owner":key.0,"direction":key.1,"before":old_scope,"after":new_scope,"record_ids":record_ids});
        if was_ready && is_ready {
            retained.push(change);
        } else {
            readiness.push(change);
        }
    }

    let requirements = if let (Some(old_outcomes), Some(new_outcomes)) =
        (old_outcomes, new_outcomes)
    {
        let mut changed = Vec::new();
        for owner in keys(old_outcomes, new_outcomes) {
            let before = &old_outcomes[owner];
            let after = &new_outcomes[owner];
            let previous = &before["operative_requirements"];
            let current = &after["operative_requirements"];
            let delta: Object = keys(previous, current)
                .into_iter()
                .filter(|key| previous[*key] != current[*key])
                .map(|key| {
                    (
                        key.clone(),
                        json!({"before":previous[key],"after":current[key]}),
                    )
                })
                .collect();
            if delta.is_empty() && before["primary_blocker"] == after["primary_blocker"] {
                continue;
            }
            for subject in [
                format!("message_semantic:{owner}"),
                format!("message_semantic:response:{owner}"),
            ] {
                relevant.extend(owned_records(old, &subject));
                relevant.extend(owned_records(new, &subject));
            }
            for outcome in [before, after] {
                for declaration in values(&outcome["source_declarations"]) {
                    declarations.insert(text(declaration)?.into());
                }
            }
            let fields = [
                "declaration_authority_gap",
                "primary_blocker",
                "source_declarations",
            ];
            changed.push(json!({"owner":owner,"requirements":delta,"before":select(before,&fields),"after":select(after,&fields)}));
        }
        json!(changed)
    } else {
        Value::Null
    };

    relevant.extend(
        keys(old, new)
            .into_iter()
            .filter(|id| old[*id] != new[*id])
            .cloned(),
    );
    let mut expanded = dependencies(old, relevant.iter().cloned());
    expanded.extend(dependencies(new, relevant.iter().cloned()));
    relevant.extend(expanded);
    let records: Object = relevant
        .into_iter()
        .map(|id| {
            let pair = json!({"before":old[&id],"after":new[&id]});
            (id, pair)
        })
        .collect();
    let mut witnessed = Object::new();
    let mut source_declarations = BTreeMap::<String, Object>::new();
    for (master, side) in [(before, "before"), (after, "after")] {
        let nodes: BTreeMap<_, _> = values(&master.ir["graph"]["nodes"])
            .map(|node| Ok((text(&node["id"])?, node)))
            .collect::<Result<_>>()?;
        let mut refs: BTreeSet<_> = records
            .values()
            .flat_map(|row| values(&row[side]["evidence"]))
            .map(text)
            .collect::<Result<_>>()?;
        for id in &declarations {
            if let Some(node) = nodes.get(id.as_str()) {
                source_declarations
                    .entry(id.clone())
                    .or_default()
                    .insert(side.into(), (*node).clone());
                for alternative in values(&node["alternatives"]) {
                    refs.insert(text(&alternative["name_evidence"])?);
                    refs.insert(text(&alternative["declaration_evidence"])?);
                }
            }
        }
        for reference in refs {
            let node = nodes
                .get(reference)
                .ok_or_else(|| format!("Missing witness {reference}"))?;
            let start = usize::try_from(integer(&node["span"]["start"])?)?;
            let end = usize::try_from(integer(&node["span"]["end"])?)?;
            let quote = text(&node["quote"])?;
            if start >= end || master.source.as_bytes().get(start..end) != Some(quote.as_bytes()) {
                return Err(format!(
                    "Witness {reference} does not match the original source bytes"
                )
                .into());
            }
            witnessed.insert(
                reference.into(),
                json!({"start":start,"end":end,"quote":quote}),
            );
        }
    }
    Ok(json!({
        "source_sha256":sha_bytes(before.source.as_bytes())?,"directional_readiness_changes":readiness,
        "retained_ready_contract_record_changes":retained,"operative_requirement_changes":requirements,
        "records":records,"source_declarations":source_declarations,"original_witnesses":witnessed,
    }))
}

type Signatures = (BTreeSet<(u64, String)>, BTreeSet<(u64, String, String)>);

fn signatures(checkpoint: &Value) -> Result<Signatures> {
    let mut spans = BTreeSet::new();
    let mut statements = BTreeSet::new();
    for fact in values(&checkpoint["candidates"]).flat_map(|candidate| values(&candidate["facts"]))
    {
        if let (Some(offset), Some(quote)) = (
            fact["source_byte_offset"].as_u64(),
            fact["evidence_quote"].as_str(),
        ) {
            spans.insert((offset, quote.into()));
            statements.insert((offset, quote.into(), text(&fact["statement"])?.into()));
        }
    }
    Ok((spans, statements))
}

fn set_counts<T: Ord>(current: &BTreeSet<T>, previous: &BTreeSet<T>) -> Value {
    json!({"previous":previous.len(),"current":current.len(),"shared":previous.intersection(current).count(),
        "previous_only":previous.difference(current).count(),"current_only":current.difference(previous).count()})
}

fn range(first: &str, last: &str) -> Result<RangeInclusive<u64>> {
    let (first, last) = (first.parse()?, last.parse()?);
    if first == 0 || last < first {
        return Err("Invalid receipt interval".into());
    }
    Ok(first..=last)
}

pub(super) fn usage(directory: &Path, turns: RangeInclusive<u64>) -> Result<Value> {
    let mut requests = 0;
    let mut available = 0;
    let mut prompt = 0;
    let mut completion = 0;
    for turn in turns {
        let reply = read(&directory.join(format!("{turn:05}.reply.json")))?;
        let usage = &reply["usage"];
        requests += 1;
        available += usize::from(usage.as_object().is_some_and(|object| !object.is_empty()));
        prompt += usage["prompt_tokens"].as_u64().unwrap_or(0);
        completion += usage["completion_tokens"].as_u64().unwrap_or(0);
    }
    Ok(
        json!({"requests":requests,"receipts_with_usage":available,"prompt_tokens":prompt,"completion_tokens":completion}),
    )
}

pub(super) fn request_overlap(
    directory: &Path,
    current: RangeInclusive<u64>,
    previous: RangeInclusive<u64>,
) -> Result<Value> {
    let body = |turn| read(&directory.join(format!("{turn:05}.request.json")));
    let previous: BTreeSet<_> = previous
        .map(|turn| Ok(body(turn)?.to_string()))
        .collect::<Result<_>>()?;
    let mut bodies = BTreeSet::new();
    let mut repeated = BTreeMap::<String, usize>::new();
    let mut requests = 0;
    for turn in current {
        let request = body(turn)?;
        let serialized = request.to_string();
        requests += 1;
        if previous.contains(&serialized) {
            let instruction = request["messages"][0]["content"]
                .as_str()
                .unwrap_or_default();
            *repeated
                .entry(
                    instruction
                        .split_whitespace()
                        .take(14)
                        .collect::<Vec<_>>()
                        .join(" "),
                )
                .or_default() += 1;
        }
        bodies.insert(serialized);
    }
    Ok(
        json!({"requests_in_current_run": requests,"requests_identical_to_a_previous_body": repeated.values().sum::<usize>(),
        "duplicates_within_current_run":requests-bodies.len(),"identical_by_instruction_prefix":repeated}),
    )
}

fn next<'a>(args: &mut impl Iterator<Item = &'a str>) -> Result<&'a str> {
    args.next()
        .ok_or_else(|| "Missing metrics option value".into())
}

pub fn execute(args: &[String]) -> Result<()> {
    let mut manifest = None;
    let mut plan = None;
    let mut checkpoint = None;
    let mut prior_checkpoint = None;
    let mut prior = None;
    let mut masters = None;
    let mut delta = false;
    let mut recording = None;
    let mut turns = None;
    let mut previous_turns = None;
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        match arg {
            "--source-plan" => plan = Some(Path::new(next(&mut args)?)),
            "--checkpoint" => checkpoint = Some(Path::new(next(&mut args)?)),
            "--against-checkpoint" => prior_checkpoint = Some(Path::new(next(&mut args)?)),
            "--against" => prior = Some(Path::new(next(&mut args)?)),
            "--masters" => {
                masters = Some((Path::new(next(&mut args)?), Path::new(next(&mut args)?)))
            }
            "--continuation-delta" => delta = true,
            "--recording" => recording = Some(Path::new(next(&mut args)?)),
            "--request-range" => turns = Some(range(next(&mut args)?, next(&mut args)?)?),
            "--previous-request-range" => {
                previous_turns = Some(range(next(&mut args)?, next(&mut args)?)?)
            }
            path if !path.starts_with('-') && manifest.is_none() => {
                manifest = Some(Path::new(path))
            }
            _ => return Err(format!("Unknown metrics option: {arg}").into()),
        }
    }
    let manifest = read(
        manifest.ok_or("Usage: metrics MANIFEST [--source-plan PLAN] [--checkpoint CHECKPOINT]")?,
    )?;
    let mut results = measure(&manifest)?;
    if let Some(plan) = plan {
        results["source_accounting"] = source_accounting(&manifest, &read(plan)?)?;
    }
    let previous = prior.map(read).transpose()?;
    if let Some(previous) = &previous {
        results["obligation_changes"] = compare(&manifest, previous)?;
    }
    if let Some(path) = checkpoint {
        let cp = read(path)?;
        results["checkpoint"] = json!({"sha256":sha(path)?,"schema":cp["version"],
            "candidates":values(&cp["candidates"]).count(),"staging_rejections":values(&cp["staging_rejections"]).count(),
            "extraction_cursor":cp["next_chunk"],"coverage_cursor":cp["coverage_next_chunk"]});
        if let Some(path) = prior_checkpoint {
            let previous = read(path)?;
            if cp["source_fingerprint"] != previous["source_fingerprint"] {
                return Err("Checkpoints concern different input bytes".into());
            }
            let (new_spans, new_statements) = signatures(&cp)?;
            let (old_spans, old_statements) = signatures(&previous)?;
            results["candidate_inventory_comparison"] = json!({
                "source_spans":set_counts(&new_spans,&old_spans),"statements_at_spans":set_counts(&new_statements,&old_statements),
            });
        }
    } else if prior_checkpoint.is_some() {
        return Err("--against-checkpoint requires --checkpoint".into());
    }
    if let Some((current, previous_master)) = masters {
        let after = load_master(current)?;
        let before = load_master(previous_master)?;
        if after.source != before.source {
            return Err("Cannot compare semantic records from different source bytes".into());
        }
        results["supported_record_changes"] = record_changes(
            &before.ir["message_semantics"],
            &after.ir["message_semantics"],
        )?;
        if delta {
            results["continuation_delta"] = continuation(
                &manifest,
                previous
                    .as_ref()
                    .ok_or("--continuation-delta requires --against")?,
                &after,
                &before,
            )?;
        }
    } else if delta {
        return Err("--continuation-delta requires --masters".into());
    }
    if recording.is_some() || turns.is_some() || previous_turns.is_some() {
        let recording = recording.ok_or("Receipt measurements require --recording")?;
        let turns = turns.ok_or("Receipt measurements require --request-range")?;
        results["recorded_usage"] = usage(recording, turns.clone())?;
        if let Some(previous) = previous_turns {
            results["request_overlap"] = request_overlap(recording, turns, previous)?;
        }
    }
    println!("{}", serde_json::to_string_pretty(&results)?);
    Ok(())
}
