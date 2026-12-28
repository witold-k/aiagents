// SPDX-License-Identifier: Apache-2.0

use super::atomic_two_stage::{call, content, safe_label, transport};
use super::experiment_receipts::Receipts;
use super::fixtures::{Result, output_directory, read, sha, write};
use aiagents::utils::stringutils::overlapping_match_offsets;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, ops::Range, path::Path};
pub(super) mod linked_clauses;
mod occurrences;
pub(super) mod owner_rows;
mod premises;

#[derive(Deserialize)]
struct Experiment {
    source_sha256: String,
    cases: Vec<Case>,
}

#[derive(Clone, Deserialize)]
struct Case {
    id: String,
    claim: String,
    spans: Vec<Range<usize>>,
    synthetic: Option<String>,
    expected: Option<String>,
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [
        source,
        cases,
        output,
        mode,
        endpoint,
        model,
        seed,
        cap,
        options @ ..,
    ] = args
    else {
        return Err("Usage: atomic-review-conditions SOURCE CASES OUTPUT --port PORT|--replay DIR MODEL SEED OUTPUT_TOKENS".into());
    };
    let source_path = Path::new(source);
    let source = fs::read_to_string(source_path)?;
    let source_hash = sha(source_path)?;
    let cases_path = Path::new(cases);
    let located = matches!(options, [flag] if flag == "--locate-premises");
    let numbered =
        matches!(options, [flag] if flag == "--number-excerpts" || flag == "--offer-occurrences");
    let offered = matches!(options, [flag] if flag == "--offer-occurrences");
    let (experiment, references, spellings) = match options {
        [] => (
            serde_json::from_value(read(cases_path)?)?,
            Default::default(),
            Vec::new(),
        ),
        [flag] if flag == "--reference-controls" || located => {
            let (cases, references) = premises::load(cases_path, &source_hash, &source, !located)?;
            (cases, references, Vec::new())
        }
        [_] if numbered => occurrences::load(cases_path, &source_hash, &source)?,
        _ => return Err("Unknown premise trial option".into()),
    };
    if source_hash != experiment.source_sha256 {
        return Err("Source SHA-256 does not match the frozen probes".into());
    }
    let output = output_directory(Path::new(output))?;
    let receipts = Receipts {
        output: &output,
        source: transport(mode, endpoint)?,
    };
    let seed: u64 = seed.parse()?;
    let cap: u32 = cap.parse()?;
    let mut ids = BTreeSet::new();
    let mut reports = Vec::new();
    for case in experiment.cases {
        if !safe_label(&case.id) || !ids.insert(case.id.clone()) {
            return Err("Invalid or duplicate probe label".into());
        }
        let excerpts = match (case.synthetic.as_deref(), case.spans.as_slice()) {
            (Some(control), []) => vec![control],
            (None, spans) if !spans.is_empty() => spans
                .iter()
                .map(|span| {
                    source
                        .get(span.clone())
                        .filter(|part| !part.is_empty())
                        .ok_or("Invalid original witness interval")
                })
                .collect::<std::result::Result<Vec<_>, _>>()?,
            _ => return Err("Specify either original evidence or the synthetic control".into()),
        };
        if excerpts.iter().map(|excerpt| excerpt.len()).sum::<usize>() > 4096 {
            return Err("Probe evidence exceeds the 4096-byte window".into());
        }
        let mut body = json!({
            "model": model, "seed": seed, "temperature": 0, "max_tokens": cap,
            "messages": [
                {"role":"system","content":"Assess the proposition using only the supplied technical excerpts. Check exact subject, quantity, direction, modality, conditions, and exceptions. Use supported if the evidence entails the proposition as stated. Use contradicted only if the evidence explicitly establishes an incompatible rule or instance. Use insufficient if a necessary premise, owner, threshold, scope or comparison is absent. A source excerpt containing no such premise is insufficient, not counterevidence. Give a brief reason and copy each exact clause on which the verdict depends. Do not repair or extend the claim."},
                {"role":"user","content":json!({"proposition":case.claim,"excerpts":excerpts}).to_string()}
            ],
            "response_format":{"type":"json_schema","json_schema":{"name":"condition_review","schema":{
                "type":"object","additionalProperties":false,"required":["verdict","reason","quotes"],
                "properties":{
                    "verdict":{"enum":["supported","contradicted","insufficient"]},
                    "reason":{"type":"string"},
                    "quotes":{"type":"array","items":{"type":"string"}}
                }
            }}}
        });
        let mentions = offered.then(|| occurrences::mentions(&case, &source, &spellings));
        if located || numbered {
            premises::request(&mut body, offered)?;
        }
        if numbered {
            occurrences::number(&mut body, &case.claim, &excerpts, mentions.as_deref());
        }
        let (choice, details) = call(&receipts, &case.id, body)?;
        let verdict = content(&choice).and_then(|reply| serde_json::from_str::<Value>(reply).ok());
        let original_spans = &case.spans;
        let quotes: Vec<_> = verdict.as_ref().and_then(|review| review["quotes"].as_array())
            .into_iter().flatten().map(|quote| {
                let matches: Vec<_> = quote.as_str().filter(|quote| !quote.trim().is_empty())
                    .into_iter().flat_map(|quote| excerpts.iter().enumerate().flat_map(move |(excerpt, text)| {
                        overlapping_match_offsets(text, quote).map(move |start| {
                            let original = original_spans.get(excerpt).map(|span| span.start + start);
                            json!({"excerpt":excerpt,"start":start,"end":start + quote.len(),
                                "original_start":original,"original_end":original.map(|start| start + quote.len())})
                        })
                    })).collect();
                json!({"quote":quote, "matches":matches})
            }).collect();
        let mut report = json!({"id":case.id,"source_spans":case.spans,"synthetic":case.synthetic.is_some(),
            "review":verdict,"quote_occurrences":quotes,"call":details});
        if let Some(reference) = references.get(&case.id) {
            let mut grade = reference.grade(&case, &source, verdict.as_ref());
            if let Some(mentions) = &mentions {
                occurrences::grade(reference, mentions, &source, verdict.as_ref(), &mut grade);
            }
            report["premise_reference"] = grade;
        }
        write(&output.join(format!("{}-probe.json", case.id)), &report)?;
        reports.push(report);
    }
    write(
        &output.join("result.json"),
        &json!({
            "source_sha256": source_hash, "cases_sha256": sha(cases_path)?,
            "origin": if mode == "--replay" { "exact_request_replay" } else { "live_loopback" },
            "model":model, "seed":seed, "output_tokens":cap, "cache_prompt":false, "cases":reports
        }),
    )
}
