// SPDX-License-Identifier: Apache-2.0

//! Verify frozen image observations without requesting model output or changing the review.

use super::{
    fixtures::{Result, read, write},
    metrics::{entries, load_master, sha_bytes, text, values},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Deserialize)]
struct HistoryInput {
    master: PathBuf,
    receipts: Option<PathBuf>,
}

fn endpoints(value: &Value) -> Result<[usize; 2]> {
    Ok(serde_json::from_value(value.clone())?)
}

fn decode(encoded: &str) -> Result<Vec<u8>> {
    let mut child = Command::new("base64")
        .arg("--decode")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().ok_or("Missing decoder stdin")?;
    let (result, written) = std::thread::scope(|scope| {
        let writer = scope.spawn(move || input.write_all(encoded.as_bytes()));
        (child.wait_with_output(), writer.join())
    });
    let result = result?;
    if !result.status.success() {
        return Err("Invalid base64 image encoding".into());
    }
    written.map_err(|_| "Image input writer failed")??;
    Ok(result.stdout)
}

fn images(source: &str) -> Vec<([usize; 2], [usize; 2], &str)> {
    source
        .match_indices("data:image/")
        .filter_map(|(start, rest)| {
            let tail = &source[start + rest.len()..];
            let kind_len = tail
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                .count();
            let data = tail[kind_len..].strip_prefix(";base64,")?;
            let length = data
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
                .count();
            let body = &data[..length];
            let end = source.len() - data.len();
            (kind_len > 0 && length > 0).then_some((
                [start, end + length],
                [end, end + length],
                body,
            ))
        })
        .collect()
}

fn images_match<'a>(source: &'a str, review: &Value) -> Result<&'a str> {
    let found = images(source);
    let rows = review["source_images"]
        .as_array()
        .ok_or("Missing reviewed source images")?;
    if found.is_empty() || found.len() != rows.len() {
        return Err("Image inventory differs from the frozen review".into());
    }
    let [cell_start, cell_end] = endpoints(&review["diagram_cell"])?;
    source
        .get(cell_start..cell_end)
        .ok_or("Invalid diagram cell")?;
    let mut diagram = None;
    for ((url, range, body), row) in found.into_iter().zip(rows) {
        let decoded = decode(body)?;
        if endpoints(&row["url_bytes"])? != url
            || endpoints(&row["encoded_bytes"])? != range
            || row["decoded_bytes"] != decoded.len()
            || row["decoded_sha256"] != sha_bytes(&decoded)?
        {
            return Err(format!("Embedded image mismatch at byte {}", url[0]).into());
        }
        if url[0] >= cell_start && url[1] <= cell_end && diagram.replace(body).is_some() {
            return Err("Multiple images in the diagram cell".into());
        }
    }
    diagram.ok_or("Diagram cell has no complete embedded image".into())
}

fn receipt_visibility(path: &Path, diagram: &str) -> Result<Value> {
    let mut turns = BTreeMap::new();
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(turn) = name
            .to_str()
            .and_then(|name| name.strip_suffix(".request.json"))
        else {
            continue;
        };
        let turn: usize = turn.parse()?;
        if turns.insert(turn, entry.path()).is_some() {
            return Err("Duplicate request ordinal".into());
        }
    }
    if turns.is_empty() {
        return Err("No request receipts in declared archive".into());
    }
    let mut images = Vec::new();
    let mut full = Vec::new();
    for (turn, file) in &turns {
        let request = read(file)?;
        let messages = request["messages"]
            .as_array()
            .ok_or("Missing request messages")?;
        if messages.iter().any(|message| {
            values(&message["content"]).any(|part| {
                matches!(
                    part["type"].as_str(),
                    Some("image" | "image_url" | "input_image")
                )
            })
        }) {
            images.push(turn);
        }
        if messages.iter().any(|message| {
            message["content"]
                .as_str()
                .is_some_and(|content| content.contains(diagram))
        }) {
            full.push(turn);
        }
    }
    Ok(json!({
        "http_requests_inspected":turns.len(),
        "image_input_turns":images,
        "complete_diagram_as_text_turns":full,
    }))
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [source, reference, review, traces, input, output] = args else {
        return Err(
            "Usage: verify-loss-images SOURCE REFERENCE REVIEW TRACES INPUTS OUTPUT".into(),
        );
    };
    let source = fs::read_to_string(source)?;
    let source_hash = sha_bytes(source.as_bytes())?;
    let reference = read(Path::new(reference))?;
    let review = read(Path::new(review))?;
    if review["source_sha256"] != source_hash || reference["source_sha256"] != source_hash {
        return Err("Figure review source hash mismatch".into());
    }
    let diagram = images_match(&source, &review)?;
    let facets: Vec<_> = values(&reference["properties"])
        .enumerate()
        .filter(|(_, row)| row["owner"] == "c" && row["property"] == "excursion")
        .map(|(id, row)| {
            (
                id,
                json!({"id":id,"binding":row["binding"],
            "expected":row["expected"],"printed_text_witnesses":row["witnesses"]}),
            )
        })
        .collect();
    if facets.is_empty()
        || json!(facets.iter().map(|(_, row)| row).collect::<Vec<_>>())
            != review["primary_property_witnesses_confirmed"]
    {
        return Err("Printed figure witness references differ".into());
    }
    let input: BTreeMap<String, HistoryInput> = serde_json::from_reader(fs::File::open(input)?)?;
    let histories = review["histories"]
        .as_object()
        .ok_or("Missing reviewed histories")?;
    if !input.keys().eq(histories.keys()) {
        return Err("Figure input history set differs from review".into());
    }
    let mut receipt_reports = BTreeMap::new();
    for (name, paths) in &input {
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err("Unsafe history name".into());
        }
        let history = read(&Path::new(traces).join(format!("final-{name}.json")))?;
        let master = load_master(&paths.master)?;
        if history["source_sha256"] != source_hash || master.source != source {
            return Err(format!("Figure source differs in {name}").into());
        }
        let joined: Vec<_> = values(&history["owners"])
            .filter(|r| r["source"]["token"] == "c")
            .flat_map(|r| values(&r["owners"]).map(|owner| &owner["id"]))
            .collect();
        let [owner] = joined.as_slice() else {
            return Err(format!("Expected one diagram owner in {name}").into());
        };
        let subject = format!("message_semantic:{}", text(owner)?);
        let semantics = &master.ir["message_semantics"];
        let facts: Vec<_> = entries(semantics)
            .map(|(id, row)| (id, &row["finding"]["fact"]))
            .collect();
        let mut parameters = Vec::new();
        for (key, fact) in &facts {
            if fact["kind"] != "parameter" || fact["message"] != subject {
                continue;
            }
            if let Some(position) = fact["binding"]["index"].as_u64().filter(|pos| *pos < 4) {
                let attached: BTreeSet<_> = facts
                    .iter()
                    .filter(|(_, row)| row["parameter"].as_str() == Some(key))
                    .map(|(_, row)| text(&row["kind"]))
                    .collect::<Result<_>>()?;
                parameters.push((position, json!({"position":position,"record":key,
                    "value_kind":fact["value"]["kind"],"unit":fact["unit"],"attached_fact_kinds":attached})));
            }
        }
        parameters.sort_by_key(|(position, _)| *position);
        let (actual_provider, proposals) = if let Some(path) = &paths.receipts {
            if !receipt_reports.contains_key(path) {
                receipt_reports.insert(path.clone(), receipt_visibility(path, diagram)?);
            }
            let proposals = facets
                .iter()
                .map(|(id, row)| {
                    Ok((
                        text(&row["binding"])?,
                        &history["properties"][id]["delivery"]["proposal"],
                    ))
                })
                .collect::<Result<BTreeMap<_, _>>>()?;
            (receipt_reports[path].clone(), json!(proposals))
        } else {
            (Value::Null, Value::Null)
        };
        let reproduced = json!({
            "original_owner_join": owner,
            "available_parameter_records": parameters.into_iter().map(|(_, row)| row).collect::<Vec<_>>(),
            "actual_provider": actual_provider,
            "proposal_turns_with_printed_shape": proposals,
        });
        if reproduced != histories[name] {
            return Err(
                format!("Figure receipt or parameter observations differ in {name}").into(),
            );
        }
    }
    write(
        Path::new(output),
        &json!({
            "source_sha256":source_hash,"images_verified":values(&review["source_images"]).count(),
            "histories_verified":histories.len(),"unique_request_archives":receipt_reports.len(),
            "request_receipts_inspected":receipt_reports.values().map(|r| r["http_requests_inspected"].as_u64().unwrap_or_default()).sum::<u64>(),
        }),
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/image_verification_test.rs"]
mod tests;
