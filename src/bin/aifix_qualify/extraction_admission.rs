// SPDX-License-Identifier: Apache-2.0

use super::{
    extraction::{Reference, parse_claims, pilot_path},
    field_history::master_folder,
    fixtures::{Result, document, output_directory, read, run, sha, write},
    metrics::{entries, load_master, sha_bytes, text, values},
};
use serde_json::{Value, json, ser::Formatter};
use std::{collections::BTreeMap, fs, io, path::Path, process::Command};

struct ReceiptSpacing;

impl Formatter for ReceiptSpacing {
    fn begin_array_value<W: ?Sized + io::Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> io::Result<()> {
        if first {
            Ok(())
        } else {
            writer.write_all(b", ")
        }
    }

    fn begin_object_key<W: ?Sized + io::Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> io::Result<()> {
        if first {
            Ok(())
        } else {
            writer.write_all(b", ")
        }
    }

    fn begin_object_value<W: ?Sized + io::Write>(&mut self, writer: &mut W) -> io::Result<()> {
        writer.write_all(b": ")
    }
}

fn proposal_digest(record: &Value) -> Result<String> {
    use serde::Serialize as _;
    let mut serializer = serde_json::Serializer::with_formatter(Vec::new(), ReceiptSpacing);
    record.serialize(&mut serializer)?;
    sha_bytes(&serializer.into_inner())
}

fn exactly_one<T>(mut items: impl Iterator<Item = T>, description: &str) -> Result<T> {
    let first = items
        .next()
        .ok_or_else(|| format!("Missing {description}"))?;
    if items.next().is_some() {
        return Err(format!("Multiple matches for {description}").into());
    }
    Ok(first)
}

fn span(source: &str, a: usize, b: usize) -> Result<&str> {
    source
        .get(a..b)
        .ok_or_else(|| format!("Invalid original source span {a}..{b}").into())
}

fn cells(text: &str, tag: &str) -> Vec<(usize, usize)> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut result = Vec::new();
    let mut remainder = text;
    while let Some((_, after)) = remainder.split_once(&open) {
        remainder = after;
        if after
            .as_bytes()
            .first()
            .is_none_or(|c| *c != b'>' && !c.is_ascii_whitespace())
        {
            continue;
        }
        let Some((attrs, body)) = after.split_once('>') else {
            break;
        };
        let Some((content, tail)) = body.split_once(&close) else {
            break;
        };
        let start = text.len() - after.len() + attrs.len() + 1;
        result.push((start, start + content.len()));
        remainder = tail;
    }
    result
}

fn proposed_record(
    source: &str,
    bounds: &[(usize, usize)],
    claim: &Value,
    owner: &str,
) -> Result<(String, Value)> {
    let quote = text(&claim["quote"])?;
    if quote.is_empty() {
        return Err("Missing original proposal quotation".into());
    }
    let subject = format!("message_semantic:{owner}");
    let mut prepared = Vec::new();
    for &(a, b) in bounds {
        let region = span(source, a, b)?;
        for (start, end) in cells(region, "tr") {
            let row = span(region, start, end)?;
            let spans = cells(row, "td");
            for (lo, hi) in &spans {
                let description = span(row, *lo, *hi)?;
                let Some((prefix, remaining)) = description.split_once(" (") else {
                    continue;
                };
                let Some((key, _)) = remaining.split_once(')') else {
                    continue;
                };
                if prefix.is_empty()
                    || prefix.contains(['(', ')', '<', '>'])
                    || !description.contains(quote)
                    || key.is_empty()
                    || !key
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-'))
                {
                    continue;
                }
                let assignment = format!("{key}=");
                let row_start = a + start;
                for (x, y) in &spans {
                    if span(row, *x, *y)? != assignment {
                        continue;
                    }
                    let mut evidence = [
                        format!("evidence:{}:{}", row_start + lo, row_start + hi),
                        format!("evidence:{}:{}", row_start + x, row_start + y),
                    ];
                    evidence.sort();
                    prepared.push((format!("{subject}:source_named_default:{key}"), json!({
                        "evidence":evidence, "requires":[subject,format!("{subject}:operative")],
                        "finding":{"status":"structural", "fact":{"kind":"named_omission_default",
                            "message":subject,"key":key,"spelling":claim["value"]}},
                    })));
                }
            }
        }
    }
    exactly_one(prepared.into_iter(), "owned label and printed assignment")
}

fn relevant(claim: &Value) -> bool {
    claim["owner"] == "H" && claim["property"] == "rolloff_default"
}

fn claims(pilot: &Path, matrix: bool, source: &str) -> Result<Vec<(String, String, Value)>> {
    let inputs = read(&pilot.join("inputs.json"))?;
    let mut result = Vec::new();
    for line in fs::read_to_string(pilot.join("calls.jsonl"))?.lines() {
        let call: Value = serde_json::from_str(line)?;
        let (label, path, digest, reviewed) = if matrix {
            let Some(reviewed) = values(&call["claims"])
                .find(|claim| relevant(claim) && claim["status"] == "correct_witnessed")
            else {
                continue;
            };
            let label = text(&call["label"])?;
            let path = pilot.join(format!("{label}-structured.response.json"));
            let receipt = exactly_one(
                values(&call["calls"]).filter(|row| row["phase"] == "structured"),
                "structured receipt",
            )?;
            (
                label,
                path,
                text(&receipt["response_sha256"])?,
                Some(reviewed),
            )
        } else {
            if !values(&call["requested"]).any(relevant) {
                continue;
            }
            let label = text(&call["call"])?;
            (
                label,
                pilot.join(format!("{label}.response.json")),
                text(&call["raw_response_sha256"])?,
                None,
            )
        };
        if sha(&path)? != digest {
            return Err(format!("Response bytes differ for {label}").into());
        }
        let response = read(&path)?;
        let raw = exactly_one(values(&response["choices"]), "receipt choice")?;
        let (parsed, conforming) = parse_claims(
            text(&raw["message"]["content"])?,
            inputs["response_layout"] == "array",
        );
        if !conforming {
            return Err(format!("Receipt {label} has the wrong response schema").into());
        }
        let mut claim = exactly_one(
            parsed.into_iter().flatten().filter(relevant),
            "omission claim",
        )?;
        if let Some(reviewed) = reviewed {
            if claim["value"] != reviewed["proposed"] || claim["evidence"] != reviewed["references"]
            {
                return Err(format!("Receipt {label} disagrees with scored proposal").into());
            }
            let anchor = format!("assumed to be {}", text(&claim["value"])?);
            let mut witnessed = false;
            for bounds in values(&reviewed["owned_spans"]) {
                let (a, b) = serde_json::from_value(bounds.clone())?;
                witnessed |= span(source, a, b)?.contains(&anchor);
            }
            if !witnessed {
                return Err(format!("Receipt {label} does not cite its original owner").into());
            }
            claim["quote"] = json!(anchor);
        }
        result.push((label.into(), digest.into(), claim));
    }
    Ok(result)
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let (fixed, matrix) = match args {
        [_, _, _, _, _] => (args, false),
        [fixed @ .., flag] if fixed.len() == 5 && flag == "--matrix" => (fixed, true),
        _ => return Err("Usage: extraction-admission PILOT DOCUMENT CONTROL_CONTEXT CANDIDATE_CONTEXT OUTPUT [--matrix]".into()),
    };
    let [pilot, document_dir, control, candidate, output] = fixed else {
        unreachable!()
    };
    let pilot = Path::new(pilot);
    let document_dir = Path::new(document_dir);
    let output = output_directory(Path::new(output))?;
    let original = document(document_dir)?;
    let source = fs::read_to_string(&original)?;
    let gold = Reference::load(&pilot_path())?;
    if sha(&original)? != gold.source_sha256
        || (matrix && read(&pilot.join("inputs.json"))?["source_sha256"] != gold.source_sha256)
    {
        return Err("Frozen pilot source differs".into());
    }
    let master = load_master(&master_folder(document_dir)?)?;
    let report = read(&document_dir.join("generated/manifest.json"))?;
    let owner = exactly_one(
        entries(&report["messages"]).filter_map(|(id, row)| {
            (row["names"] == json!(["H"]) && row["operative"]["outgoing"] == true).then_some(id)
        }),
        "outgoing pilot owner",
    )?;
    let regions = &gold.cases.get("H").ok_or("Missing pilot case")?.regions;
    let mut proposals = BTreeMap::new();
    let mut receipts = Vec::new();
    for (label, digest, claim) in claims(pilot, matrix, &source)? {
        let (id, record) = proposed_record(&source, regions, &claim, owner)?;
        let proposal = proposal_digest(&record)?;
        proposals.insert(proposal.clone(), (id, record));
        receipts.push(json!({"call":label,"raw_response":digest,"proposal":proposal}));
    }
    if receipts.is_empty() || (!matrix && receipts.len() != 3) {
        return Err("Unexpected omission receipt count".into());
    }
    let (id, record) = exactly_one(proposals.into_values(), "common omission proposal")?;
    if master.ir["message_semantics"].get(&id).is_some() {
        return Err("The proposal is already present in the frozen IR".into());
    }
    let mut outcomes = BTreeMap::new();
    let mut validate =
        |label: &str, tool: &str, id: &str, data: &Value, expected: bool| -> Result<_> {
            let mut isolated = master.ir.clone();
            isolated["message_semantics"][id] = data.clone();
            let path = output.join(format!("{label}.json"));
            write(&path, &isolated)?;
            let log = output.join(format!("{label}.log"));
            let exit = run(
                Command::new(tool)
                    .arg("--inspect-ir")
                    .arg(&original)
                    .arg(&path)
                    .arg("--json"),
                &log,
            )?;
            if (exit == 0) != expected
                || (!expected && !fs::read_to_string(&log)?.contains("Invalid"))
            {
                return Err(format!(
                    "{label}: unexpected validator result {exit} (see {})",
                    log.display()
                )
                .into());
            }
            outcomes.insert(label.to_owned(), json!({"exit":exit, "record":id}));
            Ok(path)
        };
    validate("original-validator", control, &id, &record, false)?;
    let accepted = validate("candidate-validator", candidate, &id, &record, true)?;
    for label in ["different-value", "neighbor-witness", "wrong-binding"] {
        let mut forged = record.clone();
        let mut key = id.clone();
        match label {
            "different-value" => forged["finding"]["fact"]["spelling"] = json!("0.61"),
            "neighbor-witness" => forged["evidence"][0] = json!("evidence:72341:72544"),
            _ => {
                forged["finding"]["fact"]["key"] = json!("rxDevice");
                key = format!(
                    "{}:rxDevice",
                    id.rsplit_once(':').ok_or("Invalid proposal ID")?.0
                );
            }
        }
        validate(label, candidate, &key, &forged, false)?;
    }
    let target = output.join("published");
    if run(
        Command::new(candidate)
            .arg("--batch-json")
            .arg(&original)
            .arg(accepted)
            .arg(&target),
        &output.join("publish.log"),
    )? != 0
    {
        return Err("Candidate failed to publish the accepted proposal".into());
    }
    let index = read(&target.join("manifest.json"))?;
    if read(&target.join(text(&index["messages"][owner])?))?["message_semantics"][&id] != record {
        return Err("Published component changed the admitted proposal".into());
    }
    write(
        &output.join("results.json"),
        &json!({"receipts":receipts, "outcomes":outcomes, "candidate_publication":record,
        "unique_correctly_admitted":1,"incremental_provider_calls":0,"source_sha256":gold.source_sha256}),
    )
}
