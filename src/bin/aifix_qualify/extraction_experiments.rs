// SPDX-License-Identifier: Apache-2.0

use super::{
    experiment_receipts::{ReceiptSource, Receipts},
    extraction::{
        Grading, Ordered, Reference, Span, fragment_index, parse_claims, pilot_path, plans,
        retrieval, supplied_fragments,
    },
    fixtures::{Result, output_directory, read, sha, write},
    metrics::{text, values},
};
use serde_json::{Value, json, value::RawValue};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
};

const MODES: [&str; 10] = [
    "property-common",
    "message-common",
    "section-common",
    "message-dossier",
    "message-quote",
    "message-row",
    "message-section",
    "message-retrieved",
    "message-two-stage",
    "whole-document",
];
pub(super) const MODEL: &str = "Qwen3-4B-Instruct-2507-Q4_K_M.gguf";
const INSTRUCTION: &str = "Answer only the listed semantic questions for the case-sensitive owners.
Use the supplied original excerpts. Preserve conditions and applicability. An
example does not establish a general requirement. Give JSON with one claims
array. Each claim has owner, property, value (a short string, or null if absent
or conflicting), and evidence (an array). For null use empty evidence.
{citations} Do not borrow facts from adjacent owners. Return only the JSON.";
const INTERPRET: &str = "Read the original excerpts and interpret each requested property in prose.
Use a short paragraph beginning with the exact owner and property for each question.
Cite the original fragment identifiers. Explain if the property is missing or
conflicting. Preserve conditions and distinguish examples from requirements.";

struct Options<'a> {
    provider: ReceiptSource<'a>,
    source_plan: Option<&'a Path>,
    modes: Vec<&'a str>,
    model: &'a str,
    seed: i64,
    array: bool,
    citation_limit: Option<u8>,
    constrain: bool,
    context: usize,
    backend: &'a str,
    weights: &'a str,
}

fn options(mut args: &[String]) -> Result<Options<'_>> {
    let mut provider = None;
    let mut options = Options {
        provider: ReceiptSource::Loopback(0),
        source_plan: None,
        modes: MODES.to_vec(),
        model: MODEL,
        seed: 1,
        array: false,
        citation_limit: None,
        constrain: false,
        context: 28160,
        backend: "",
        weights: "",
    };
    while let Some((flag, rest)) = args.split_first() {
        if flag == "--constrain-citations" {
            options.constrain = true;
            args = rest;
            continue;
        }
        if flag == "--modes" {
            let count = rest
                .iter()
                .take_while(|item| !item.starts_with("--"))
                .count();
            if count == 0
                || !rest[..count]
                    .iter()
                    .all(|item| MODES.contains(&item.as_str()))
            {
                return Err("Specify one or more valid extraction modes".into());
            }
            options.modes = rest[..count].iter().map(String::as_str).collect();
            args = &rest[count..];
            continue;
        }
        let (value, rest) = rest
            .split_first()
            .ok_or_else(|| format!("Missing value for {flag}"))?;
        match flag.as_str() {
            "--replay" if provider.is_none() => {
                provider = Some(ReceiptSource::Archive(Path::new(value)))
            }
            "--port" if provider.is_none() => {
                provider = Some(ReceiptSource::Loopback(value.parse()?))
            }
            "--source-plan" => options.source_plan = Some(Path::new(value)),
            "--model" => options.model = value,
            "--seed" => options.seed = value.parse()?,
            "--layout" if value == "array" || value == "envelope" => {
                options.array = value == "array"
            }
            "--citation-limit" => {
                let limit = value.parse()?;
                if !(1..=9).contains(&limit) {
                    return Err("Citation limit must be 1 through 9".into());
                }
                options.citation_limit = Some(limit);
            }
            "--context" => options.context = value.parse()?,
            "--backend" => options.backend = value,
            "--weights-sha256" => options.weights = value,
            _ => return Err(format!("Invalid or repeated option {flag}").into()),
        }
        args = rest;
    }
    options.provider = provider.ok_or("Specify either --replay or --port")?;
    if options.backend.is_empty() || options.weights.is_empty() {
        return Err("--backend and --weights-sha256 are required".into());
    }
    if options.constrain && (!options.array || options.citation_limit.is_none()) {
        return Err("--constrain-citations requires --layout array and --citation-limit".into());
    }
    Ok(options)
}

pub(super) fn quoted(value: &str) -> String {
    Value::String(value.into()).to_string()
}

fn prompt(grading: &Grading<'_>) -> String {
    let mut fragments: Vec<_> = grading.fragments.iter().collect();
    fragments.sort_by_key(|(_, (start, _))| *start);
    let evidence: Vec<_> = fragments
        .into_iter()
        .map(|(key, &(a, b))| {
            let text = quoted(&grading.source[a..b]);
            if grading.quotes {
                format!("{{\"text\": {text}}}")
            } else {
                format!("{{\"id\": {}, \"text\": {text}}}", quoted(key))
            }
        })
        .collect();
    let questions: Vec<_> = grading
        .plan
        .targets
        .iter()
        .map(|&(owner, property)| {
            format!(
                "{{\"owner\": {}, \"property\": {}, \"question\": {}}}",
                quoted(owner),
                quoted(property),
                quoted(grading.reference.question((owner, property)))
            )
        })
        .collect();
    format!(
        "{{\"evidence\": [{}], \"questions\": [{}]}}",
        evidence.join(", "),
        questions.join(", ")
    )
}

enum Completion {
    Reply(String),
    TooLong(Value),
}

fn choice(response: &Value) -> Result<&Value> {
    match response["choices"].as_array().map(Vec::as_slice) {
        Some([choice]) => Ok(choice),
        _ => Err("Expected exactly one provider choice".into()),
    }
}

fn run_case(
    grading: &Grading<'_>,
    label: &str,
    receipts: &Receipts<'_>,
    options: &Options<'_>,
) -> Result<Value> {
    let mode = grading.plan.mode;
    let budget = 4096.min(105 * grading.plan.targets.len() + 60);
    let citation = if grading.quotes {
        "Cite exact verbatim original substrings that entail the answer."
    } else {
        "Cite only the original fragment identifiers, for example [\"S000010\"]."
    };
    let mut instruction = INSTRUCTION.replace("{citations}", citation);
    if options.array {
        instruction = instruction.replace(
            "Give JSON with one claims\narray.",
            "Give a top-level JSON array of claims.",
        );
    }
    if let Some(limit) = options.citation_limit {
        instruction.push_str(&format!(
            " Cite at most {limit} distinct sources per claim."
        ));
    }
    let mut calls = Vec::new();
    let mut ask = |phase: &str, system: &str, user: &str| -> Result<Completion> {
        let messages =
            json!([{"role":"system", "content":system}, {"role":"user", "content":user}]);
        let mut request = json!({"model":options.model, "seed":options.seed, "temperature":0.0,
            "cache_prompt":false, "max_tokens":budget, "messages":messages});
        if options.constrain && phase == "structured" {
            let items = json!({"type":"object", "additionalProperties":false,
                "required":["owner", "property", "value", "evidence"],
                "properties":{"owner":{"type":"string"}, "property":{"type":"string"},
                    "value":{"type":["string","null"]}, "evidence":{"type":"array","maxItems":options.citation_limit,"items":{"type":"string"}}}});
            request["response_format"] = json!({"type":"json_schema","json_schema":{
                "name":"claims","schema":{"type":"array","maxItems":grading.plan.targets.len(),"items":items}}});
        }
        let name = format!("{label}-{phase}");
        if user.len() + budget > options.context / 2 {
            let (template, _) = receipts.request(
                &format!("{name}-template"),
                "/apply-template",
                &json!({"messages":messages}),
            )?;
            let (tokenized, _) = receipts.request(
                &format!("{name}-tokens"),
                "/tokenize",
                &json!({"content":template["prompt"], "add_special":true}),
            )?;
            let count = tokenized["tokens"]
                .as_array()
                .ok_or("Tokenization response lacks tokens")?
                .len();
            if count + budget > options.context {
                return Ok(Completion::TooLong(
                    json!({"prompt_tokens":count, "output_allowance":budget, "context_limit":options.context}),
                ));
            }
        }
        let (response, mut receipt) = receipts.request(&name, "/v1/chat/completions", &request)?;
        let choice = choice(&response)?;
        receipt["phase"] = json!(phase);
        receipt["finish"] = choice["finish_reason"].clone();
        for key in ["usage", "timings"] {
            receipt[key] = response.get(key).cloned().unwrap_or_else(|| json!({}));
        }
        calls.push(receipt);
        Ok(Completion::Reply(
            text(&choice["message"]["content"])?.into(),
        ))
    };
    let mut prompt = prompt(grading);
    if mode == "message-two-stage" {
        match ask("interpret", INTERPRET, &prompt)? {
            Completion::Reply(interpretation) => {
                prompt.push_str(
                    "\nEarlier interpretation to verify against those original excerpts:\n",
                );
                prompt.push_str(&interpretation);
            }
            Completion::TooLong(skipped) => {
                return Ok(json!({"label":label,"mode":mode,"skipped":skipped,"calls":calls}));
            }
        }
    }
    let content = match ask("structured", &instruction, &prompt)? {
        Completion::Reply(content) => content,
        Completion::TooLong(skipped) => {
            return Ok(json!({"label":label,"mode":mode,"skipped":skipped,"calls":calls}));
        }
    };
    let (claims, conforming) = parse_claims(&content, options.array);
    let (rows, extra) = grading.grade(claims.as_deref(), conforming)?;
    Ok(
        json!({"label":label, "mode":mode, "citations":if grading.quotes { "quotes" } else { "ids" },
        "ranges":grading.plan.ranges, "supplied_fragments":grading.fragments, "calls":calls,
        "schema_conforming":conforming, "claims":rows, "extra_claims":extra,
        "non_null_claims":claims.iter().flatten().filter(|claim| claim["value"].is_string()).count()}),
    )
}

fn summary(results: &[Value]) -> Result<Value> {
    let mut modes: BTreeMap<&str, BTreeMap<&str, Value>> = BTreeMap::new();
    for result in results {
        let counts = modes.entry(text(&result["mode"])?).or_default();
        let mut add = |key, amount| {
            let value = counts.entry(key).or_insert(json!(0));
            *value = json!(value.as_u64().unwrap_or_default() + amount);
        };
        add("skipped", u64::from(result.get("skipped").is_some()));
        add(
            "schema_failures",
            u64::from(result["schema_conforming"] == false),
        );
        add(
            "extra_claims",
            values(&result["extra_claims"]).count() as u64,
        );
        add(
            "parsed_non_null_assertions",
            result["non_null_claims"].as_u64().unwrap_or_default(),
        );
        let mut seconds = 0.0;
        for call in values(&result["calls"]) {
            add("completion_calls", 1);
            add("length_stops", u64::from(call["finish"] == "length"));
            for key in ["prompt_tokens", "completion_tokens"] {
                add(key, call["usage"][key].as_u64().unwrap_or_default());
            }
            seconds += call["elapsed_seconds"].as_f64().unwrap_or_default();
        }
        for row in values(&result["claims"]) {
            add(text(&row["status"])?, 1);
            add("positive_targets", u64::from(!row["expected"].is_null()));
            add(
                "positive_source_visible",
                u64::from(row["source_witness_in_prompt"] == true),
            );
            add(
                "correct_positive_values",
                u64::from(!row["expected"].is_null() && row["raw_value_correct"] == true),
            );
            add(
                "correct_witnessed_inside_or_outside_schema",
                u64::from(row["parsed_claim_status"] == "correct_witnessed"),
            );
        }
        if values(&result["calls"]).next().is_some() {
            let value = counts.entry("provider_seconds").or_insert(json!(0.0));
            *value = json!(value.as_f64().unwrap_or_default() + seconds);
        }
    }
    Ok(serde_json::to_value(modes)?)
}

pub(super) fn matrix(args: &[String]) -> Result<()> {
    let [source, reference, output, arguments @ ..] = args else {
        return Err("Usage: extraction-matrix SOURCE REFERENCE OUTPUT (--replay DIR | --port PORT) --backend NAME --weights-sha256 SHA [OPTIONS]".into());
    };
    let options = options(arguments)?;
    let source_path = Path::new(source);
    let reference_path = Path::new(reference);
    let source = fs::read_to_string(source_path)?;
    let reference = Reference::load(reference_path)?;
    if sha(source_path)? != reference.source_sha256 {
        return Err("Source bytes differ from the frozen reference".into());
    }
    reference.validate(&source)?;
    let (retrieved, candidates) = retrieval(&reference, &source, options.source_plan)?;
    let plans = plans(&reference, source.len(), &retrieved);
    let fragments = fragment_index(&source, &plans)?;
    let output = output_directory(Path::new(output))?;
    write(
        &output.join("inputs.json"),
        &json!({
            "source_sha256":reference.source_sha256, "reference_sha256":sha(reference_path)?,
            "inherited_pilot_sha256":reference.extends_pilot.then(|| sha(&pilot_path())).transpose()?,
            "source_plan_sha256":options.source_plan.map(sha).transpose()?,
            "initial_source_plan_candidates":candidates, "retrieved_owners":retrieved.keys().collect::<Vec<_>>(),
            "identity_assisted":true, "model":options.model, "context":options.context, "seed":options.seed,
            "modes":options.modes, "backend":options.backend, "weights_sha256":options.weights,
            "response_layout":if options.array { "array" } else { "envelope" },
            "citation_limit":options.citation_limit, "constrained_citations":options.constrain,
            "recorded_replay":matches!(options.provider, ReceiptSource::Archive(_)),
        }),
    )?;
    let mut stream = BufWriter::new(File::create(output.join("calls.jsonl"))?);
    let receipts = Receipts {
        output: &output,
        source: options.provider,
    };
    let mut results = Vec::new();
    for (index, plan) in plans
        .iter()
        .enumerate()
        .filter(|(_, plan)| options.modes.contains(&plan.mode))
    {
        let label = format!("{:03}-{}", index + 1, plan.mode);
        let supplied = supplied_fragments(&fragments, &plan.ranges);
        let grading = Grading {
            reference: &reference,
            source: &source,
            plan,
            fragments: &supplied,
            quotes: plan.mode == "message-quote",
        };
        let result = run_case(&grading, &label, &receipts, &options)?;
        serde_json::to_writer(&mut stream, &result)?;
        writeln!(stream)?;
        stream.flush()?;
        results.push(result);
    }
    write(&output.join("summary.json"), &summary(&results)?)?;
    if let Some(payload) = reference.payload_results(&results)? {
        write(&output.join("payload-references.json"), &payload)?;
    }
    Ok(())
}

pub(super) const CONTEXT_MARKER: &str = "\n=== CONTEXT ===\n";

// Compact raw JSON without moving fields. Quoted whitespace and escapes are
// part of the archived message.
fn compact(raw: &str) -> String {
    let mut quoted = false;
    let mut escaped = false;
    raw.chars()
        .filter(|&ch| {
            if quoted {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    quoted = false;
                }
                true
            } else if ch == '"' {
                quoted = true;
                true
            } else {
                !matches!(ch, ' ' | '\t' | '\r' | '\n')
            }
        })
        .collect()
}

pub(super) fn augment(
    request: &Value,
    source: &str,
    owner: &str,
    (start, end): Span,
) -> Result<(Value, u64)> {
    let witness = source
        .get(start..end)
        .filter(|text| !text.trim().is_empty())
        .ok_or("Invalid or empty original source witness")?;
    let mut revised = request.clone();
    let message = revised["messages"]
        .as_array_mut()
        .and_then(|messages| messages.last_mut())
        .ok_or("Missing archived message")?;
    let (prefix, context) = text(&message["content"])?
        .rsplit_once(CONTEXT_MARKER)
        .ok_or("Missing archived context")?;
    let context_value: Value = serde_json::from_str(context)?;
    let exact = format!("`{owner}`");
    if !values(&context_value["selected_declaration"]).any(|declaration| {
        declaration
            .as_str()
            .is_some_and(|text| text.contains(&exact))
    }) {
        return Err("The archived payload question has a different case-sensitive owner".into());
    }
    let excerpts = &context_value["numbered_excerpts"];
    if values(excerpts).any(|excerpt| {
        excerpt["text"]
            .as_str()
            .is_some_and(|text| text.contains(witness))
    }) {
        return Err("Expected an original witness absent from the archived question".into());
    }
    let number = values(excerpts)
        .filter_map(|excerpt| excerpt["n"].as_u64())
        .max()
        .and_then(|n| n.checked_add(1))
        .ok_or("Missing prior fragment number")?;
    let ordered: Ordered<Box<RawValue>> = serde_json::from_str(context)?;
    let mut entries = Vec::new();
    for (key, value) in ordered.0 {
        let mut value = compact(value.get());
        if key == "numbered_excerpts" {
            value.pop();
            value.push_str(&format!(
                ",{{\"n\":{number},\"text\":{}}}]",
                quoted(witness)
            ));
        }
        entries.push(format!("{}:{value}", quoted(&key)));
    }
    let trailing = &context[context.trim_end().len()..];
    message["content"] = json!(format!(
        "{prefix}{CONTEXT_MARKER}{{{}}}{trailing}",
        entries.join(",")
    ));
    Ok((revised, number))
}

pub(super) fn dossier(args: &[String]) -> Result<()> {
    let [source, production, output, tail_args @ ..] = args else {
        return Err("Usage: dossier-ablation SOURCE PRODUCTION OUTPUT --case TURN OWNER START END [...] (--replay DIR | --port PORT)".into());
    };
    let mut provider = None;
    let mut cases = Vec::new();
    let mut rest = tail_args;
    while let Some((flag, tail)) = rest.split_first() {
        rest = match (flag.as_str(), tail) {
            ("--case", [turn, owner, start, end, next @ ..]) => {
                cases.push((
                    turn.parse::<u64>()?,
                    owner.as_str(),
                    (start.parse()?, end.parse()?),
                ));
                next
            }
            ("--replay", [path, next @ ..]) if provider.is_none() => {
                provider = Some(ReceiptSource::Archive(Path::new(path)));
                next
            }
            ("--port", [port, next @ ..]) if provider.is_none() => {
                provider = Some(ReceiptSource::Loopback(port.parse()?));
                next
            }
            _ => return Err(format!("Invalid dossier argument {flag}").into()),
        };
    }
    let provider = provider.ok_or("Specify either --port or --replay")?;
    if cases.is_empty() {
        return Err("Specify one or more --case entries".into());
    }
    let source_path = Path::new(source);
    let source = fs::read_to_string(source_path)?;
    let output = output_directory(Path::new(output))?;
    let receipts = Receipts {
        output: &output,
        source: provider,
    };
    let mut results = Vec::new();
    for (turn, owner, (start, end)) in cases {
        let path = Path::new(production).join(format!("{turn:05}.request.json"));
        let original = read(&path)?;
        let (augmented, fragment) = augment(&original, &source, owner, (start, end))?;
        let mut item = json!({"owner":owner, "original_turn":turn, "original_request_sha256":sha(&path)?,
            "new_fragment":fragment, "witness":{"start":start,"end":end,"text":&source[start..end]}});
        for (variant, body) in [
            ("unchanged", original),
            ("additional-original-evidence", augmented),
        ] {
            let (response, mut receipt) = receipts.request(
                &format!("{turn:05}-{variant}"),
                "/v1/chat/completions",
                &body,
            )?;
            let choice = choice(&response)?;
            let fields = serde_json::from_str::<Value>(text(&choice["message"]["content"])?)
                .ok()
                .and_then(|value| {
                    value
                        .as_object()
                        .map(|value| value.get("fields").cloned().unwrap_or_else(|| json!([])))
                });
            receipt["fields"] = json!(fields);
            receipt["finish_reason"] = choice["finish_reason"].clone();
            receipt["usage"] = response.get("usage").cloned().unwrap_or_else(|| json!({}));
            item[variant] = receipt;
        }
        results.push(item);
    }
    write(
        &output.join("summary.json"),
        &json!({"source_sha256":sha(source_path)?, "comparisons":results, "admission":"proposal_only"}),
    )
}
