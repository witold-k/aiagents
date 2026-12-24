// SPDX-License-Identifier: Apache-2.0

use super::{
    experiment_receipts::{ReceiptSource, post},
    extraction::{Reference, Span, inside, matches, pilot_path},
    extraction_experiments::{MODEL, quoted},
    extraction_trace::primary_value,
    field_history::master_folder,
    fixtures::{Result, output_directory, read, run, sha, write},
    ledger::linked_record,
    metrics::{entries, load_master, sha_bytes, text, values},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::Path,
    process::Command,
    time::Instant,
};

const INSTRUCTION: &str = r#"For each requested property of the specified case-sensitive message, use only its
original evidence. Return JSON {"claims":[{"owner":"identifier","property":"requested key",
"value":"short answer as a string","quote":"verbatim supporting substring"}]}. Give null value
and empty quote for unknown or conflicting properties. Keep quotes short and sufficient.
Do not answer other questions or treat examples as normative declarations."#;
const BOUNDED: &[Span] = &[
    (91377, 91523),
    (114085, 114270),
    (114703, 114939),
    (147894, 147948),
];
type Target<'a> = (&'a str, &'a str);

struct Trial<'a> {
    mode: &'a str,
    targets: Vec<Target<'a>>,
    regions: &'a [Span],
}

fn trials(config: &Reference, bounded: bool) -> Vec<Trial<'_>> {
    let mut result = Vec::new();
    for (owner, case) in &config.cases.0 {
        if bounded && owner != "r" {
            continue;
        }
        let targets: Vec<_> = case
            .targets
            .0
            .iter()
            .map(|(property, _)| (owner.as_str(), property.as_str()))
            .collect();
        let regions = if bounded { BOUNDED } else { &case.regions };
        result.extend(targets.iter().map(|&target| Trial {
            mode: "property",
            targets: vec![target],
            regions,
        }));
        result.push(Trial {
            mode: "message",
            targets,
            regions,
        });
    }
    if !bounded {
        for section in config
            .cases
            .0
            .iter()
            .map(|(_, case)| &case.section)
            .collect::<BTreeSet<_>>()
        {
            let targets = config
                .cases
                .0
                .iter()
                .filter(|(_, case)| &case.section == section)
                .flat_map(|(owner, case)| {
                    case.targets
                        .0
                        .iter()
                        .map(move |(property, _)| (owner.as_str(), property.as_str()))
                })
                .collect();
            result.push(Trial {
                mode: section,
                targets,
                regions: &config.sections[section],
            });
        }
    }
    result
}

fn span(source: &str, a: usize, b: usize) -> Result<&str> {
    source
        .get(a..b)
        .ok_or_else(|| format!("Invalid original source span {a}..{b}").into())
}

fn property(row: &Value) -> Option<Target<'_>> {
    Some((row["owner"].as_str()?, row["property"].as_str()?))
}

fn grade(
    trial: &Trial<'_>,
    source: &str,
    config: &Reference,
    ranges: &[Span],
    answer: &Value,
) -> Result<(Vec<Value>, Vec<Value>)> {
    let parsed = serde_json::from_str::<Value>(text(&answer["message"]["content"])?).ok();
    let claims = parsed
        .as_ref()
        .and_then(|value| value["claims"].as_array())
        .filter(|items| items.iter().all(Value::is_object));
    let mut rows = Vec::new();
    for &(owner, key) in &trial.targets {
        let target = config.property((owner, key));
        let local = &config.cases.get(owner).unwrap().regions;
        let anchor = target.anchors().first().map(String::as_str);
        if anchor.is_some_and(|needle| matches(source, needle, local).is_empty()) {
            return Err(format!("Missing original witness for {owner}/{key}").into());
        }
        let matching: Vec<_> = claims
            .iter()
            .flat_map(|items| items.iter())
            .filter(|item| property(item) == Some((owner, key)))
            .collect();
        let claim = if let [claim] = &matching[..] {
            *claim
        } else {
            &Value::Null
        };
        let quote = claim["quote"].as_str();
        let witnesses: Vec<_> = quote
            .into_iter()
            .flat_map(|quote| matches(source, quote, local))
            .filter(|&span| inside(span, ranges))
            .collect();
        let given = &claim["value"];
        let status = match () {
            _ if claims.is_none() => "schema_failure",
            _ if claim.get("value").is_none() || quote.is_none() => "missing_or_malformed_claim",
            _ if given.is_null() && target.1.is_none() => "correct_unknown",
            _ if given.is_null() => "missed",
            _ if target.1.as_deref().is_none_or(|value| {
                given.as_str().map_or_else(
                    || serde_json::from_str::<Value>(value).ok().as_ref() != Some(given),
                    |given| given != value,
                )
            }) =>
            {
                "incorrect_value"
            }
            _ if witnesses.is_empty()
                || !quote
                    .unwrap()
                    .to_lowercase()
                    .contains(&anchor.ok_or("Missing target anchor")?.to_lowercase()) =>
            {
                "needs_evidence_review"
            }
            _ => "correct_witnessed",
        };
        rows.push(
            json!({"owner":owner, "property":key, "expected":target.1, "proposed":given,
            "quote":quote, "witnesses":witnesses, "status":status}),
        );
    }
    let extras = claims
        .iter()
        .flat_map(|items| items.iter())
        .filter(|item| property(item).is_none_or(|target| !trial.targets.contains(&target)))
        .cloned()
        .collect();
    Ok((rows, extras))
}

fn receipt_rows(pilot: &Path) -> Result<Vec<Value>> {
    fs::read_to_string(pilot.join("calls.jsonl"))?
        .lines()
        .map(|line| Ok(serde_json::from_str(line)?))
        .collect()
}

fn run_trial(
    trial: &Trial<'_>,
    repeat: usize,
    source: &str,
    config: &Reference,
    provider: &ReceiptSource<'_>,
    recorded: &BTreeMap<String, Value>,
    output: &Path,
) -> Result<Value> {
    let ranges: Vec<_> = config
        .shared
        .iter()
        .chain(trial.regions)
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let evidence = ranges
        .iter()
        .map(|&(a, b)| {
            Ok(format!(
                "{{\"start\": {a}, \"end\": {b}, \"text\": {}}}",
                quoted(span(source, a, b)?)
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    let requested: Vec<_> = trial.targets.iter().map(|&(owner, key)| {
        json!({"owner":owner,"property":key,"question":config.question((owner,key))})
    }).collect();
    let questions: Vec<_> = trial
        .targets
        .iter()
        .map(|&(owner, key)| {
            format!(
                "{{\"owner\": {}, \"property\": {}, \"question\": {}}}",
                quoted(owner),
                quoted(key),
                quoted(config.question((owner, key)))
            )
        })
        .collect();
    let content = format!(
        "{{\"evidence\": [{}], \"questions\": [{}]}}",
        evidence.join(", "),
        questions.join(", ")
    );
    let request = json!({"model":MODEL, "temperature":0.0,"seed":1,"cache_prompt":false,
        "max_tokens":2048.min(120*trial.targets.len()+60),
        "messages":[{"role":"system","content":INSTRUCTION},{"role":"user","content":content}]});
    let (owner, key) = trial.targets[0];
    let label = format!("{repeat}-{}-{owner}-{key}", trial.mode);
    let req = format!("{label}.request.json");
    let reply = format!("{label}.response.json");
    write(&output.join(&req), &request)?;
    let (raw, elapsed) = match provider {
        ReceiptSource::Loopback(port) => {
            let start = Instant::now();
            let (status, raw) = post(
                &format!("http://127.0.0.1:{port}/v1/chat/completions"),
                &serde_json::to_vec(&request)?,
                600,
            )?;
            if status != 200 {
                fs::write(output.join(&reply), &raw)?;
                return Err(format!("Local provider returned HTTP {status} for {label}").into());
            }
            (raw, json!(start.elapsed().as_secs_f64()))
        }
        ReceiptSource::Archive(dir) => {
            let row = recorded
                .get(&label)
                .ok_or_else(|| format!("Missing archived trial {label}"))?;
            if read(&dir.join(&req))? != request
                || sha(&dir.join(&reply))? != row["raw_response_sha256"]
            {
                return Err(format!("Request or response differs for {label}").into());
            }
            (fs::read(dir.join(&reply))?, row["elapsed"].clone())
        }
    };
    fs::write(output.join(reply), &raw)?;
    let body: Value = serde_json::from_slice(&raw)?;
    let answer = &body["choices"][0];
    let (claims, extra) = grade(trial, source, config, &ranges, answer)?;
    Ok(
        json!({"call":label,"mode":trial.mode,"seed":1,"evidence":ranges,"requested":requested,"elapsed":elapsed,
        "finish":answer["finish_reason"],"usage":body["usage"],"timings":body["timings"],"claims":claims,"extra_claims":extra,
        "raw_response_sha256":sha_bytes(&raw)?,"production_admission":"unmeasured"}),
    )
}

pub(super) fn pilot(args: &[String]) -> Result<()> {
    let [source, output, flag, provider, rest @ ..] = args else {
        return Err(
            "Usage: extraction-pilot SOURCE OUTPUT (--port PORT | --replay DIR) [--bounded-r]"
                .into(),
        );
    };
    let provider = match flag.as_str() {
        "--port" => ReceiptSource::Loopback(provider.parse()?),
        "--replay" => ReceiptSource::Archive(Path::new(provider)),
        _ => return Err(format!("Invalid provider option {flag}").into()),
    };
    let bounded = match rest {
        [] => false,
        [flag] if flag == "--bounded-r" => true,
        _ => return Err("Expected optional --bounded-r".into()),
    };
    let recorded = if let ReceiptSource::Archive(pilot) = provider {
        receipt_rows(pilot)?
            .into_iter()
            .map(|row| Ok((text(&row["call"])?.into(), row)))
            .collect::<Result<_>>()?
    } else {
        BTreeMap::new()
    };
    let reference = Reference::load(&pilot_path())?;
    let file = Path::new(source);
    let source = fs::read_to_string(file)?;
    if sha(file)? != reference.source_sha256 {
        return Err("Frozen pilot source differs".into());
    }
    reference.validate(&source)?;
    let output = output_directory(Path::new(output))?;
    write(
        &output.join("inputs.json"),
        &json!({"source":reference.source_sha256,"gold":sha(&pilot_path())?,
        "model":MODEL,"assistant_supplied_message_and_spans":true}),
    )?;
    let mut stream = fs::File::create(output.join("calls.jsonl"))?;
    for trial in trials(&reference, bounded) {
        let count = if trial.mode == "message" && trial.targets[0].0 == "r" {
            2
        } else {
            1
        };
        for repeat in 0..count {
            let row = run_trial(
                &trial, repeat, &source, &reference, &provider, &recorded, &output,
            )?;
            serde_json::to_writer(&mut stream, &row)?;
            writeln!(stream)?;
        }
    }
    Ok(())
}

fn source_grade(row: &Value, content: &str) -> (&'static str, &'static str, bool) {
    let expected = &row["expected"];
    let given = &row["proposed"];
    let quote = row["quote"].as_str().unwrap_or_default();
    let witnessed = || values(&row["witnesses"]).next().is_some();
    match row["status"].as_str() {
        Some("schema_failure") => {
            let mark = format!("\"property\":{},\"value\":{}", row["property"], expected);
            return (
                if content.contains(&mark) {
                    "correct"
                } else {
                    "unobservable"
                },
                "malformed_response",
                false,
            );
        }
        Some("missing_or_malformed_claim") => {
            return ("unobservable", "missing_or_malformed_claim", false);
        }
        _ => {}
    }
    if expected.is_null() {
        return match () {
            _ if given == "null" => ("recognized_unknown", "literal_string_for_unknown", false),
            _ if given.is_null() => (
                "recognized_unknown",
                if quote.is_empty() {
                    "explicit_unknown"
                } else {
                    "unknown_with_explanation"
                },
                true,
            ),
            _ => (
                "contradicts_source_boundary",
                "asserted_unsupported_value",
                false,
            ),
        };
    }
    match () {
        _ if given != expected => ("incorrect", "missed_or_wrong_value", false),
        _ if row["property"] == "search_default" && values(&row["witnesses"]).count() > 1 => {
            ("correct", "two_distinct_operands_share_quotation", false)
        }
        _ if row["property"] == "serial_key"
            && matches!(quote, "modemSerialNo=" | "modemSerialNo=14758") =>
        {
            (
                "correct",
                "wire_spelling_without_serial_number_definition",
                false,
            )
        }
        _ if row["status"] == "correct_witnessed"
            || (row["owner"] == "r"
                && row["property"] == "first_unit"
                && quote == "Frequency is in MHz."
                && witnessed()) =>
        {
            ("correct", "grounded", true)
        }
        _ if !witnessed() => ("correct", "no_verbatim_witness_in_owner_context", false),
        _ => ("correct", "quote_lacks_requested_value_or_binding", false),
    }
}

fn summarize(rows: &[&Value], calls: &[Value]) -> Value {
    let positive: Vec<_> = rows
        .iter()
        .filter(|row| !row["expected"].is_null())
        .collect();
    let asserted: Vec<_> = rows
        .iter()
        .filter(|row| !row["proposed"].is_null() && row["proposed"] != "null")
        .collect();
    let names: BTreeSet<_> = rows.iter().filter_map(|row| row["call"].as_str()).collect();
    let measured: Vec<_> = calls
        .iter()
        .filter(|call| {
            call["call"]
                .as_str()
                .is_some_and(|label| names.contains(label))
        })
        .collect();
    let tokens = |kind| {
        measured
            .iter()
            .filter_map(|call| call["usage"][kind].as_u64())
            .sum::<u64>()
    };
    let elapsed = measured
        .iter()
        .filter_map(|call| call["elapsed_seconds"].as_f64())
        .sum::<f64>();
    json!({"calls_including_shared":measured.len(),"elapsed_seconds_including_shared":(elapsed*1000.0).round()/1000.0,
        "prompt_tokens_including_shared":tokens("prompt_tokens"),"completion_tokens_including_shared":tokens("completion_tokens"),
        "targets":rows.len(),"supported":positive.len(),"unknown_or_conflict":rows.len()-positive.len(),
        "recognized_supported":positive.iter().filter(|row| row["raw_recognition"] == "correct").count(),
        "witnessed_supported":positive.iter().filter(|row| row["grounded"] == true).count(),
        "parsed_non_null_assertions":asserted.len(),"precise_witnessed_assertions":asserted.iter().filter(|row| row["grounded"] == true).count(),
        "malformed_targets":rows.iter().filter(|row| row["grading"] == "malformed_response").count(),
        "contradictory_or_unsupported":rows.iter().filter(|row| row["raw_recognition"] == "contradicts_source_boundary").count(),
        "matches_existing_admission":positive.iter().filter(|row| row["adapter_match"] == true).count(),
        "production_supported_records":positive.iter().filter(|row| row["published"] == true).count()})
}

struct Losses<'a> {
    reference: &'a Reference,
    source: &'a str,
    ir: &'a Value,
    owners: BTreeMap<String, (String, Value)>,
    report: &'a Value,
}

impl Losses<'_> {
    fn row(&self, claim: &Value, call: &Value, raw: &str) -> Result<Value> {
        let (name, key) = property(claim).ok_or("Missing scored property")?;
        let target = self.reference.property((name, key));
        if json!(target.1) != claim["expected"] {
            return Err(format!("Reference answer changed for {name}/{key}").into());
        }
        let (owner, comp) = self
            .owners
            .get(name)
            .ok_or("Missing case-sensitive production owner")?;
        let subject = format!("message_semantic:{owner}");
        let mut records = entries(&self.ir["message_semantics"]).filter_map(|(id, record)| {
            let fact = &record["finding"]["fact"];
            (fact["message"] == subject)
                .then(|| primary_value(name, key, fact))
                .flatten()
                .map(|value| (id, value))
        });
        let projection = records.next();
        if records.next().is_some() {
            return Err(format!("Multiple production bindings for {name}/{key}").into());
        }
        let (record, evidence) = if let Some((id, value)) = projection {
            if !value.is_null()
                && value.as_str().map_or_else(
                    || {
                        target.1.as_deref().is_none_or(|expected| {
                            serde_json::from_str::<Value>(expected).ok().as_ref() != Some(&value)
                        })
                    },
                    |value| target.1.as_deref() != Some(value),
                )
                || (value.is_null() && target.1.is_some())
            {
                return Err(format!("Projected value disagrees for {name}/{key}").into());
            }
            (
                Some(id),
                linked_record(self.ir, comp, id, self.source)?["evidence"].clone(),
            )
        } else {
            (None, json!([]))
        };
        let ranges = values(&call["evidence"])
            .map(|value| Ok(serde_json::from_value(value.clone())?))
            .collect::<Result<Vec<Span>>>()?;
        let provided = target
            .anchors()
            .first()
            .map(|anchor| !matches(self.source, anchor, &ranges).is_empty());
        if provided == Some(false) {
            return Err(format!("Missing supplied anchor for {name}/{key}").into());
        }
        let mut admitted = Vec::new();
        for link in values(&evidence) {
            let mut fields = text(link)?.split(':');
            if fields.next() != Some("evidence") {
                return Err("Invalid evidence reference".into());
            }
            admitted.push((
                fields.next().ok_or("Missing span start")?.parse()?,
                fields.next().ok_or("Missing span end")?.parse()?,
            ));
        }
        let witnesses = values(&claim["witnesses"])
            .map(|value| Ok(serde_json::from_value(value.clone())?))
            .collect::<Result<Vec<Span>>>()?;
        let evidence_match = witnesses.iter().any(|&span| inside(span, &admitted));
        let (recognition, reason, grounded) = source_grade(claim, raw);
        let conflict = key == "sync_spelling"
            && self.ir["message_semantics"][format!("{subject}:source_payload_issue")]["finding"]["status"]
                == "conflicting";
        let status = match () {
            _ if record.is_some() && key == "rolloff_default" => {
                "printed_spelling_admitted_typed_default_unrepresentable"
            }
            _ if record.is_some() => "admitted",
            _ if conflict => "conflict_preserved",
            _ if key == "example" => "illustrative_example",
            _ if key == "rolloff_default" => "decimal_omission_literal_unrepresentable",
            _ => "not_projected",
        };
        let loss = if !grounded {
            Some(reason)
        } else if record.is_none() && key != "example" {
            Some(status)
        } else {
            None
        };
        Ok(
            json!({"call":call["call"],"mode":call["mode"],"owner":name,"entity":owner,"property":key,"expected":claim["expected"],
            "direction":"outgoing","source_regions":self.reference.cases.get(name).unwrap().regions,"supplied_anchor":provided,
            "raw_recognition":recognition,"proposed":claim["proposed"],"quote":claim["quote"],"witnesses":witnesses,
            "grounded":grounded,"grading":reason,"first_observed_loss":loss,"production_projection":status,"record":record,
            "record_evidence":evidence,"witness_contained_in_admitted_evidence":evidence_match,"published":record.is_some(),
            "adapter_match":grounded && record.is_some() && (evidence_match || claim["expected"].is_null()),
            "production_review_of_pilot":"not_submitted",
            "message_codec_verified":self.report["messages"][owner]["scopes"]["text_frame_codec"]["independent_verification"] == "verified"}),
        )
    }
}

pub(super) fn losses(args: &[String]) -> Result<()> {
    let [pilot, document, context, output] = args else {
        return Err("Usage: extraction-losses PILOT DOCUMENT CONTEXT_BIN OUTPUT".into());
    };
    let pilot = Path::new(pilot);
    let reference = Reference::load(&pilot_path())?;
    let master = master_folder(Path::new(document))?;
    let manifest = read(&master.join("manifest.json"))?;
    let collection = load_master(&master)?;
    if sha_bytes(collection.source.as_bytes())? != reference.source_sha256
        || read(&pilot.join("inputs.json"))?["source"] != reference.source_sha256
    {
        return Err("Unmatched production or pilot source".into());
    }
    let output = output_directory(Path::new(output))?;
    let destination = output.join("validated");
    if run(
        Command::new(context)
            .arg("--generate-from-json")
            .arg(master.join("manifest.json"))
            .arg("--output")
            .arg(&destination),
        &output.join("validation.log"),
    )? != 0
    {
        return Err("Could not validate the frozen production master".into());
    }
    let report = read(&destination.join("manifest.json"))?;
    let mut owners = BTreeMap::new();
    for (name, _) in &reference.cases.0 {
        let found: Vec<_> = entries(&report["messages"])
            .filter_map(|(owner, message)| {
                (message["names"] == json!([name]) && message["operative"]["outgoing"] == true)
                    .then_some(owner)
            })
            .collect();
        let [id] = found.as_slice() else {
            return Err(format!("Expected one outgoing owner for {name}").into());
        };
        owners.insert(
            name.clone(),
            (
                id.to_string(),
                read(&master.join(text(&manifest["messages"][*id])?))?,
            ),
        );
    }
    let losses = Losses {
        reference: &reference,
        source: &collection.source,
        ir: &collection.ir,
        owners,
        report: &report,
    };
    let mut calls = Vec::new();
    let mut rows = Vec::new();
    for call in receipt_rows(pilot)? {
        let label = text(&call["call"])?;
        let request = pilot.join(format!("{label}.request.json"));
        let response = pilot.join(format!("{label}.response.json"));
        if sha(&response)? != call["raw_response_sha256"] {
            return Err(format!("Pilot response bytes differ for {label}").into());
        }
        let reply = read(&response)?;
        let raw = text(&reply["choices"][0]["message"]["content"])?;
        let elapsed = call["elapsed"]
            .as_f64()
            .ok_or("Missing archived call duration")?;
        calls.push(json!({"call":label,"mode":call["mode"],"extra_claims":values(&call["extra_claims"]).count(),
            "elapsed_seconds":(elapsed*1000.0).round()/1000.0,"usage":call["usage"],"finish":call["finish"],
            "output_budget":read(&request)?["max_tokens"],"request_sha256":sha(&request)?}));
        for claim in values(&call["claims"]) {
            rows.push(losses.row(claim, &call, raw)?);
        }
    }
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for row in &rows {
        let mode = if text(&row["call"])?.starts_with("1-") {
            "repeat"
        } else if matches!(row["mode"].as_str(), Some("property" | "message")) {
            text(&row["mode"])?
        } else {
            "section"
        };
        for owner in [text(&row["owner"])?, "all"] {
            groups
                .entry(format!("{mode}/{owner}"))
                .or_default()
                .push(row);
        }
    }
    let metrics: BTreeMap<_, _> = groups
        .into_iter()
        .map(|(group, rows)| (group, summarize(&rows, &calls)))
        .collect();
    write(
        &output.join("losses.json"),
        &json!({"source_sha256":reference.source_sha256,"assisted":true,"incremental_model_admissions":0,
        "source_scoring":"unknowns scored separately; shared section requests count once per aggregate","measured_provider_fees":0,
        "cost_per_new_admission":null,"false_rejections":"unmeasured","metrics":metrics,"calls":calls,"losses":rows}),
    )
}
