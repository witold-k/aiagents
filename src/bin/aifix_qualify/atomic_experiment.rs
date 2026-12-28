// SPDX-License-Identifier: Apache-2.0

use super::experiment_receipts::{ReceiptSource, Receipts};
use super::fixtures::{Result, output_directory, read, sha, write};
use aiagents::workflows::chunked_transform::atomic_diagnostic::{self, Layout};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::time::Instant;

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [source, output, layout, budget, arguments @ ..] = args else {
        return Err("Usage: atomic-extract SOURCE OUTPUT lines|rows|blocks BYTE_BUDGET [--port PORT|--replay DIR MODEL SEED OUTPUT_TOKENS] [--flat|--explicit-owner|--owner-guidance|--bridge] [--range START END]".into());
    };
    let mode = match layout.as_str() {
        "lines" => Layout::Lines,
        "rows" => Layout::Rows,
        "blocks" => Layout::Blocks,
        _ => return Err("Expected lines, rows or blocks layout".into()),
    };
    let source_path = Path::new(source);
    let source = fs::read_to_string(source_path)?;
    let source_hash = sha(source_path)?;
    let budget = budget.parse()?;
    let (arguments, selected) = match arguments {
        [arguments @ .., flag, begin, end] if flag == "--range" => {
            let begin: usize = begin.parse()?;
            let end: usize = end.parse()?;
            if begin >= end || source.get(begin..end).is_none() {
                return Err(
                    "The inspected range must be a nonempty original UTF-8 byte interval".into(),
                );
            }
            (arguments, begin..end)
        }
        _ => (arguments, 0..source.len()),
    };
    let (arguments, contract) = match arguments {
        [arguments @ .., flag] if flag == "--flat" => (arguments, "flat"),
        [arguments @ .., flag] if flag == "--explicit-owner" => (arguments, "explicit_owner"),
        [arguments @ .., flag] if flag == "--owner-guidance" => (arguments, "owner_guidance"),
        [arguments @ .., flag] if flag == "--bridge" => (arguments, "adjacent_citations"),
        _ => (arguments, "archived"),
    };
    let build_request: fn(&str, &atomic_diagnostic::Region, &str, u64, u32) -> Value =
        match contract {
            "adjacent_citations" => atomic_diagnostic::adjacent_citation_request,
            "explicit_owner" => atomic_diagnostic::explicit_owner_request,
            "owner_guidance" => atomic_diagnostic::owner_guidance_request,
            "flat" => atomic_diagnostic::flat_request,
            _ => atomic_diagnostic::request,
        };
    let (provider, model, seed, output_tokens) = match arguments {
        [] => (None, "planning-only", 0, 0),
        [flag, location, model, seed, tokens] if flag == "--port" => (
            Some(ReceiptSource::Loopback(location.parse()?)),
            model.as_str(),
            seed.parse()?,
            tokens.parse()?,
        ),
        [flag, location, model, seed, tokens] if flag == "--replay" => (
            Some(ReceiptSource::Archive(Path::new(location))),
            model.as_str(),
            seed.parse()?,
            tokens.parse()?,
        ),
        _ => {
            return Err(
                "Expected --port PORT or --replay DIR, followed by MODEL SEED OUTPUT_TOKENS".into(),
            );
        }
    };
    let plan = atomic_diagnostic::plan(&source, budget, mode)?;
    let output = output_directory(Path::new(output))?;
    let origin = match provider {
        None => "planned",
        Some(ReceiptSource::Archive(_)) => "exact_request_replay",
        Some(ReceiptSource::Loopback(_)) => "loopback",
    };
    let start = Instant::now();
    let mut regions = Vec::new();
    let mut complete_bytes = 0;
    let mut pending = Vec::new();
    let mut transport_error = None;
    for (index, region) in plan.regions.iter().enumerate() {
        let body = build_request(&source, region, model, seed, output_tokens);
        let source_message: Value = serde_json::from_str(
            body["messages"][1]["content"]
                .as_str()
                .ok_or("Missing source message")?,
        )?;
        let fragments: Vec<_> = source_message["SOURCE"]
            .as_array()
            .ok_or("Missing source fragments")?
            .iter()
            .map(|part| {
                let start = part["start_byte"].as_u64().unwrap() as usize;
                json!([start, start + part["text"].as_str().unwrap().len()])
            })
            .collect();
        let mut report = json!({
            "region":index,
            "source":region.source,
            "context":region.context,
            "fragments":fragments,
            "request_bytes":serde_json::to_vec(&body)?.len(),
        });
        let bridges = (contract == "adjacent_citations")
            .then(|| atomic_diagnostic::citation_bridges(&source, &plan, region));
        if let Some(bridges) = &bridges {
            report["citation_spans"] = json!(
                fragments
                    .iter()
                    .cloned()
                    .chain(
                        bridges
                            .iter()
                            .map(|bridge| json!([bridge.span.start, bridge.span.end]))
                    )
                    .collect::<Vec<_>>()
            );
        }
        if let Some(transport) = provider
            .filter(|_| region.source.start < selected.end && selected.start < region.source.end)
        {
            if transport_error.is_none() {
                let label = format!("{index:05}");
                let receipts = Receipts {
                    output: &output,
                    source: transport,
                };
                match receipts.request(&label, "/v1/chat/completions", &body) {
                    Ok((response, receipt)) => {
                        let choice = &response["choices"][0];
                        report["receipt"] = receipt;
                        report["usage"] = response["usage"].clone();
                        report["timings"] = response["timings"].clone();
                        report["finish_reason"] = choice["finish_reason"].clone();
                        if let Some(reply) = choice["message"]["content"].as_str() {
                            let staged = match (contract, &bridges) {
                                (_, Some(bridges)) => atomic_diagnostic::stage_adjacent_citations(
                                    &source, region, reply, bridges,
                                ),
                                ("explicit_owner" | "owner_guidance", None) => {
                                    atomic_diagnostic::stage_explicit_owner(&source, region, reply)
                                }
                                ("flat", None) => {
                                    atomic_diagnostic::stage_flat(&source, region, reply)
                                }
                                _ => atomic_diagnostic::stage(&source, region, reply),
                            };
                            match staged {
                                Ok(attempts) => report["attempts"] = json!(attempts),
                                Err(error) => report["response_error"] = json!(error.to_string()),
                            }
                        } else {
                            report["response_error"] = json!("No assistant reply content");
                        }
                    }
                    Err(error) => {
                        report["response_error"] = json!(error.to_string());
                        transport_error = Some(error);
                    }
                }
            }
            let requested =
                region.source.start.max(selected.start)..region.source.end.min(selected.end);
            if report["finish_reason"] == "stop" && report.get("response_error").is_none() {
                complete_bytes += requested.len();
            } else {
                pending.push(json!({"source":requested,"region":index,
                    "finish_reason":report["finish_reason"],
                    "response_error":report["response_error"].as_str().or_else(||
                        (report.get("receipt").is_none()).then_some("Unattempted after earlier receipt failure")
                    ),
                }));
            }
        }
        regions.push(report);
    }

    write(
        &output.join("regions.json"),
        &json!({
            "source_sha256":source_hash, "source_bytes":source.len(), "layout":layout, "byte_budget":budget,
            "response_contract":contract,
            "model":model, "seed":seed, "output_tokens":output_tokens, "origin":origin,
            "requested_byte_range": selected,
            "response_progress":provider.map(|_| json!({
                "bytes_in_complete_replies":complete_bytes,
                "pending_requested_bytes":selected.len() - complete_bytes,
                "pending":pending,
            })),
            "elapsed_seconds":start.elapsed().as_secs_f64(), "regions":regions,
            "structural_inventory":{
                "logical_rows":plan.logical_rows, "cell_spans":plan.cells, "heading_spans":plan.headings,
                "fenced_blocks":plan.fences,"prose_paragraphs":plan.prose_paragraphs,
            }
        }),
    )?;
    transport_error.map_or(Ok(()), Err)
}

fn entries(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn includes(span: &Value, other: &Value) -> bool {
    match (
        span[0].as_u64(),
        span[1].as_u64(),
        other[0].as_u64(),
        other[1].as_u64(),
    ) {
        (Some(start), Some(end), Some(a), Some(b)) => start <= a && a < b && b <= end,
        _ => false,
    }
}

fn anchor_matches(anchor: &Value, spans: &[Value]) -> bool {
    entries(&anchor["spans"]).any(|reference| spans.iter().any(|span| includes(span, reference)))
}

fn proposed_owner(attempt: &Value, owner: &Value) -> bool {
    let assertion = &attempt["proposed_assertion"];
    if owner == "@shared" {
        return assertion["scope"] == "document";
    }
    assertion["declaration"]["name"] == *owner
        || entries(&assertion["owners"]).any(|item| item["name"] == *owner)
}

fn locator_matches(
    locator: &Value,
    owner: &Value,
    occurrence: &Value,
    reviewed_offset: Option<u64>,
) -> bool {
    locator["name"] == *owner
        && locator["offset"].as_u64().is_some_and(|at| {
            reviewed_offset.is_none_or(|expected| at == expected)
                && includes(occurrence, &json!([at, at + 1]))
        })
}

fn bound_owner(attempt: &Value, property: &Value, reviewed_offset: Option<u64>) -> bool {
    if attempt["status"] == "invalid_entity_binding" {
        return false;
    }
    let staged = &attempt["staged"][0];
    if property["owner"] == "@shared" {
        return staged["scope"] == "document";
    }
    let entity = &staged["facts"][0]["entity"];
    entries(&entity["owners"])
        .chain(std::iter::once(&entity["declaration"]["primary"]))
        .any(|locator| {
            locator_matches(
                locator,
                &property["owner"],
                &property["occurrence"],
                reviewed_offset,
            )
        })
}

fn same_value(proposal: &Value, reference: &Value) -> bool {
    proposal == reference
        || proposal.as_number().is_some_and(|number| {
            reference
                .as_str()
                .is_some_and(|text| number.to_string() == text)
        })
}

fn unique_witness_match(
    attempt: &Value,
    property: &Value,
    witnesses: &[Value],
    properties: &serde_json::Map<String, Value>,
) -> bool {
    let matches = |entry: &Value| {
        entries(&entry["anchors"]).next().is_some()
            && same_value(&attempt["value"], &entry["value"])
            && proposed_owner(attempt, &entry["owner"])
            && entries(&entry["anchors"]).all(|anchor| anchor_matches(anchor, witnesses))
    };
    matches(property)
        && properties
            .values()
            .filter(|entry| matches(entry))
            .take(2)
            .count()
            == 1
}

fn disposition(
    regions: &[Value],
    property: &Value,
    qualifications: &Value,
    properties: &serde_json::Map<String, Value>,
    planned: bool,
    reviewed_offset: Option<u64>,
) -> Value {
    let containing = |citable| {
        regions
            .iter()
            .filter(|region| {
                let anchors = &property["anchors"];
                if citable {
                    let Some(fragments) = region
                        .get("citation_spans")
                        .unwrap_or(&region["fragments"])
                        .as_array()
                    else {
                        return false;
                    };
                    return entries(anchors).all(|anchor| anchor_matches(anchor, fragments));
                }
                let span = json!([region["source"]["start"], region["source"]["end"]]);
                entries(anchors).all(|anchor| anchor_matches(anchor, std::slice::from_ref(&span)))
            })
            .map(|region| &region["region"])
            .collect::<Vec<_>>()
    };
    let eligible = containing(true);
    let positive = !property["value"].is_null();
    let mut matched = Vec::new();
    let mut correct_value = false;
    let mut correct_witness = false;
    let mut correct_owner = false;
    let mut correct_qualification = false;
    for region in regions {
        for attempt in entries(&region["attempts"]) {
            let witnesses: Vec<_> = entries(&attempt["witnesses"])
                .map(|witness| json!([witness["span"]["start"], witness["span"]["end"]]))
                .collect();
            let anchors = &property["anchors"];
            let alignment = if attempt["property"] == property["kind"]
                && (proposed_owner(attempt, &property["owner"])
                    || entries(anchors).any(|anchor| anchor_matches(anchor, &witnesses)))
            {
                "property_label"
            } else if positive && unique_witness_match(attempt, property, &witnesses, properties) {
                "unique_exact_witness_and_value"
            } else {
                continue;
            };
            let qualified = qualifications.as_object().is_none_or(|fields| {
                fields
                    .iter()
                    .all(|(field, expected)| attempt[field] == *expected)
            });
            let value_matches = positive && same_value(&attempt["value"], &property["value"]);
            let exact =
                value_matches && entries(anchors).all(|anchor| anchor_matches(anchor, &witnesses));
            let owned = exact && bound_owner(attempt, property, reviewed_offset);
            correct_value |= value_matches;
            correct_witness |= exact;
            correct_owner |= owned;
            correct_qualification |= owned && qualified;
            matched.push(json!({"region":region["region"],"entry":attempt["entry"],
                "value":attempt["value"],"status":attempt["status"],"value_match":value_matches,
                "exact_witness_match":exact,"exact_owner_match":owned,"qualification_match": qualified,
                "alignment":alignment}));
        }
    }
    let status = if planned {
        if eligible.is_empty() {
            "witness_not_colocated"
        } else {
            "awaiting_interpretation"
        }
    } else if !positive {
        if matched.iter().any(|entry| !entry["value"].is_null()) {
            "false_claim_on_abstention_probe"
        } else {
            "no_positive_value_on_abstention_probe"
        }
    } else if correct_qualification {
        "staged_pending_independent_review"
    } else if correct_owner {
        "wrong_or_missing_qualification"
    } else if correct_witness {
        "missing_or_wrong_owner_locator"
    } else if correct_value {
        "value_without_exact_witness"
    } else if !matched.is_empty() {
        "wrong_value"
    } else if eligible.is_empty() {
        "witness_not_colocated"
    } else if !regions
        .iter()
        .any(|region| eligible.contains(&&region["region"]) && region.get("receipt").is_some())
    {
        "eligible_region_unexamined"
    } else if regions.iter().any(|region| {
        eligible.contains(&&region["region"])
            && (region.get("response_error").is_some() || region["finish_reason"] == "length")
    }) {
        "eligible_region_response_unavailable_or_truncated"
    } else {
        "no_matching_proposal"
    };
    json!({
        "first_observed_boundary":status, "witness_colocated_in_regions":eligible,
        "raw_span_colocated_in_regions":containing(false),
        "raw_proposal":(!planned).then_some(!matched.is_empty()),
        "correct_value":(!planned && positive).then_some(correct_value),
        "correct_witness":(!planned && positive).then_some(correct_witness),
        "correct_owner_locator":(!planned && positive).then_some(correct_owner),
        "qualification_match":(!planned && positive && qualifications.is_object()).then_some(correct_qualification),
        "matches":matched, "independent_review":null, "admitted":null, "published":null,
    })
}

fn evaluate(report: &Value, reference: &Value, controls: &Value) -> Result<Value> {
    let regions = report["regions"].as_array().ok_or("Missing regions")?;
    let planned = report["origin"] == "planned";
    let properties = reference["properties"]
        .as_object()
        .ok_or("Missing reference properties")?;
    let reviewed_offset = |owner: &Value| {
        owner
            .as_str()
            .and_then(|name| controls["declaration_offsets"][name].as_u64())
    };
    let ledger: serde_json::Map<String, Value> = properties
        .iter()
        .map(|(key, property)| {
            (
                key.clone(),
                disposition(
                    regions,
                    property,
                    &controls["properties"][key],
                    properties,
                    planned,
                    reviewed_offset(&property["owner"]),
                ),
            )
        })
        .collect();
    let positive_states: Vec<_> = ledger
        .iter()
        .filter(|(key, _)| !properties[*key]["value"].is_null())
        .map(|(_, state)| state)
        .collect();
    let count = |key| {
        positive_states
            .iter()
            .filter(|state| state[key] == true)
            .count()
    };
    let inspected: Vec<_> = regions
        .iter()
        .filter(|region| region.get("receipt").is_some())
        .collect();
    let region_bytes = |region: &Value| {
        region["source"]["end"].as_u64().unwrap() - region["source"]["start"].as_u64().unwrap()
    };
    let sent_source_bytes = inspected
        .iter()
        .map(|region| region_bytes(region))
        .sum::<u64>();
    let provider_tokens = |pointer| {
        let uses: Option<Vec<_>> = inspected
            .iter()
            .map(|region| region.pointer(pointer).and_then(Value::as_u64))
            .collect();
        uses.filter(|counts| !counts.is_empty())
            .map(|counts| counts.into_iter().sum::<u64>())
    };
    let provider_seconds = |pointer| {
        let times: Option<Vec<_>> = inspected
            .iter()
            .map(|region| region.pointer(pointer).and_then(Value::as_f64))
            .collect();
        times
            .filter(|times| !times.is_empty())
            .map(|times| times.into_iter().sum::<f64>())
    };
    let cached_prompt_tokens = provider_tokens("/usage/prompt_tokens_details/cached_tokens");
    let cache_hit_calls = cached_prompt_tokens.map(|_| {
        inspected
            .iter()
            .filter(|region| {
                region["usage"]["prompt_tokens_details"]["cached_tokens"]
                    .as_u64()
                    .is_some_and(|tokens| tokens > 0)
            })
            .count()
    });
    let declarations: Vec<_> = regions
        .iter()
        .flat_map(|region| {
            entries(&region["attempts"]).filter_map(|attempt| {
                let locator = &attempt["staged"][0]["facts"][0]["entity"]["declaration"]["primary"];
                Some(
                    json!({"name":locator["name"],"offset":locator["offset"].as_u64()?,
                "proposed_direction":attempt["direction"],"region":region["region"],"entry":attempt["entry"]}),
                )
            })
        })
        .collect();
    let matching = |reference: &Value, field, offset| {
        declarations
            .iter()
            .filter(|locator| {
                locator_matches(locator, &reference[field], &reference["span"], offset)
            })
            .cloned()
            .collect::<Vec<_>>()
    };
    let catalogue: Vec<_> = entries(&reference["declarations"])
        .map(|item| {
            let offset = reviewed_offset(&item["owner"]);
            json!({"owner":item["owner"],"span":item["span"],"reviewed_owner_offset":offset,"proposals":matching(item, "owner", offset)})
        })
        .collect();
    let matched = catalogue
        .iter()
        .filter(|item| entries(&item["proposals"]).next().is_some())
        .count();
    let exclusions: Vec<_> = entries(&controls["excluded_declarations"])
        .filter_map(|item| {
            let attempts = matching(item, "name", None);
            (!attempts.is_empty()).then_some(json!({"control":item,"proposals":attempts}))
        })
        .collect();
    let mut first_boundaries = BTreeMap::new();
    for state in ledger.values() {
        let boundary = state["first_observed_boundary"].as_str().unwrap();
        *first_boundaries.entry(boundary).or_insert(0_u64) += 1;
    }
    let mut owner_samples: BTreeMap<&str, Vec<&Value>> = BTreeMap::new();
    for (key, state) in &ledger {
        let property = &properties[key];
        if !property["value"].is_null() {
            let owner = property["owner"].as_str().ok_or("Missing property owner")?;
            owner_samples.entry(owner).or_default().push(state);
        }
    }
    let owner_samples: BTreeMap<_, _> = owner_samples.into_iter().map(|(owner, states)| {
        let owner_count = |key| (!planned).then(|| states.iter().filter(|state| state[key] == true).count());
        (owner, json!({"reference_properties":states.len(),"correct_values":owner_count("correct_value"),
            "exact_witnesses":owner_count("correct_witness"),"exact_owner_locators":owner_count("correct_owner_locator"),
            "all_sampled_properties_staged":(!planned).then(|| states.iter().all(|state| state["first_observed_boundary"] == "staged_pending_independent_review")),
            "independently_reviewed_complete_property_set":null}))
    }).collect();
    let mut staging = BTreeMap::new();
    let attempts: Vec<_> = inspected
        .iter()
        .flat_map(|region| entries(&region["attempts"]))
        .collect();
    for attempt in &attempts {
        let status = attempt["status"].as_str().unwrap();
        *staging.entry(status).or_insert(0_u64) += 1;
    }
    let aligned_claims = |predicate: fn(&Value) -> bool| {
        ledger
            .values()
            .flat_map(|state| entries(&state["matches"]))
            .filter(|claim| !claim["value"].is_null() && predicate(claim))
            .map(|claim| {
                (
                    claim["region"].as_u64().unwrap(),
                    claim["entry"].as_u64().unwrap(),
                )
            })
            .collect::<BTreeSet<_>>()
            .len()
    };
    Ok(json!({
        "layout":report["layout"],"origin":report["origin"],"regions":regions.len(),
        "scheduled_bytes":regions.iter().map(region_bytes).sum::<u64>(),
        "sent_source_bytes":sent_source_bytes,
        "unexamined_bytes":report["source_bytes"].as_u64().unwrap() - sent_source_bytes,
        "response_progress":report["response_progress"],
        "planned_request_body_bytes":regions.iter().filter_map(|region| region["request_bytes"].as_u64()).sum::<u64>(),
        "request_body_bytes":inspected.iter().filter_map(|region| region["request_bytes"].as_u64()).sum::<u64>(),
        "requests_sent":inspected.len(),
        "truncated_replies":inspected.iter().filter(|region| region["finish_reason"]=="length").count(),
        "unparsed_replies":inspected.iter().filter(|region| region.get("response_error").is_some()).count(),
        "first_boundaries":first_boundaries,"staging_counts":staging,
        "prompt_tokens":provider_tokens("/usage/prompt_tokens"),"completion_tokens":provider_tokens("/usage/completion_tokens"),
        "cached_prompt_tokens":cached_prompt_tokens,"cache_hit_calls":cache_hit_calls,
        "provider_wall_seconds":provider_seconds("/receipt/elapsed_seconds"),
        "model_prompt_milliseconds":provider_seconds("/timings/prompt_ms"),
        "model_generation_milliseconds":provider_seconds("/timings/predicted_ms"),
        "positive_properties":positive_states.len(),
        "positive_properties_with_proposals":(!planned).then(|| count("raw_proposal")),
        "raw_nonnull_value_proposals":(!planned).then(|| attempts.iter().filter(|attempt| !attempt["value"].is_null()).count()),
        "reference_aligned_nonnull_proposals":(!planned).then(|| aligned_claims(|_| true)),
        "reference_aligned_exact_value_witness_owner":(!planned).then(|| aligned_claims(|claim| claim["exact_owner_match"] == true)),
        "witnesses_colocated":positive_states.iter().filter(|state| entries(&state["witness_colocated_in_regions"]).next().is_some()).count(),
        "raw_spans_colocated":positive_states.iter().filter(|state| entries(&state["raw_span_colocated_in_regions"]).next().is_some()).count(),
        "raw_correct_values":(!planned).then(|| count("correct_value")),
        "exact_witnesses":(!planned).then(|| count("correct_witness")),
        "exact_owner_locators":(!planned).then(|| count("correct_owner_locator")),
        "correct_qualifications":(!planned && controls["properties"].is_object()).then(|| count("qualification_match")),
        "declaration_candidates":(!planned).then_some(declarations),
        "catalogue_occurrences":(!planned).then_some(catalogue),
        "matched_reference_declarations":(!planned).then_some(matched),
        "excluded_declaration_probes_proposed":(!planned && controls["excluded_declarations"].is_array()).then_some(exclusions),
        "elapsed_seconds":report["elapsed_seconds"],
        "owner_samples":owner_samples,
        "ledger":ledger,
    }))
}

pub(super) fn compare(args: &[String]) -> Result<()> {
    let [reference, baseline, candidate, output, options @ ..] = args else {
        return Err("Usage: atomic-compare FROZEN_REFERENCE_JSON BASELINE_DIR CANDIDATE_DIR OUTPUT [--controls REVIEWED_CONTROLS_JSON]".into());
    };
    let reference = read(Path::new(reference))?;
    let baseline = read(&Path::new(baseline).join("regions.json"))?;
    let candidate = read(&Path::new(candidate).join("regions.json"))?;
    let controls = match options {
        [] => Value::Null,
        [option, path] if option == "--controls" => read(Path::new(path))?,
        _ => return Err("Expected --controls REVIEWED_CONTROLS_JSON".into()),
    };
    if !controls.is_null() && controls["source_sha256"] != reference["source_sha256"] {
        return Err("Control source digest differs from the frozen reference".into());
    }
    if let Some(offsets) = controls["declaration_offsets"].as_object() {
        for (owner, offset) in offsets {
            let offset = usize::try_from(offset.as_u64().ok_or("Invalid reviewed offset")?)?;
            let anchored = entries(&reference["declarations"]).any(|declaration| {
                let start = declaration["span"][0].as_u64().unwrap() as usize;
                let Some(relative) = offset.checked_sub(start) else {
                    return false;
                };
                declaration["owner"] == *owner
                    && declaration["quote"].as_str().is_some_and(|quote| {
                        quote
                            .get(relative..)
                            .is_some_and(|tail| tail.starts_with(owner))
                    })
            });
            if !anchored {
                return Err(format!(
                    "Reviewed offset {offset} for {owner} is outside its frozen declaration"
                )
                .into());
            }
        }
    }
    for report in [&baseline, &candidate] {
        if report["source_sha256"] != reference["source_sha256"]
            || report["source_bytes"] != reference["source_bytes"]
        {
            return Err(
                "The reference and both experiments must use identical source bytes".into(),
            );
        }
    }
    for key in [
        "byte_budget",
        "model",
        "seed",
        "output_tokens",
        "requested_byte_range",
    ] {
        if baseline[key] != candidate[key] {
            return Err(format!("Experiment settings differ: {key}").into());
        }
    }
    let output = output_directory(Path::new(output))?;
    write(
        &output.join("comparison.json"),
        &json!({
            "source_sha256":reference["source_sha256"],"reference_counts":reference["counts"],
            "baseline":evaluate(&baseline,&reference,&controls)?,
            "candidate":evaluate(&candidate,&reference,&controls)?,
        }),
    )
}
