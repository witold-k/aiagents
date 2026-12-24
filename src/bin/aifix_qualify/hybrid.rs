// SPDX-License-Identifier: Apache-2.0

use super::{
    fixtures::{Result, read, sha},
    metrics::{text, values},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Instant,
};

const CONTEXT: &str = "\n=== CONTEXT ===\n";

fn atomic(path: &Path, data: &[u8]) -> Result<()> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Invalid receipt filename")?;
    let pending = path.with_file_name(format!("{name}.tmp"));
    fs::write(&pending, data)?;
    fs::rename(pending, path)?;
    Ok(())
}

fn write(path: &Path, value: &Value) -> Result<()> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    atomic(path, &bytes)
}

fn receipt_reply(request: &Path) -> Result<PathBuf> {
    let name = request
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Invalid receipt filename")?;
    let prefix = name
        .strip_suffix(".request.json")
        .ok_or("Not an individual request receipt")?;
    Ok(request.with_file_name(format!("{prefix}.reply.json")))
}

fn request_name(value: &Value) -> Result<&str> {
    let name = text(value)?;
    if Path::new(name).file_name().and_then(|name| name.to_str()) != Some(name)
        || !name.ends_with(".request.json")
    {
        return Err("Individual receipt must be a request filename, without a directory".into());
    }
    Ok(name)
}

fn prompt(path: &Path) -> Result<String> {
    let envelope = read(path)?;
    let message = envelope["messages"]
        .as_array()
        .and_then(|messages| messages.last())
        .ok_or("Missing request message")?;
    Ok(text(&message["content"])?.into())
}

fn settled_direction_rejections(
    requests: &Path,
    declarations: &BTreeMap<String, BTreeSet<String>>,
) -> Result<BTreeMap<String, Vec<String>>> {
    if !requests.exists() {
        return Ok(BTreeMap::new());
    }
    let mut entries = fs::read_dir(requests)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    let mut failures = BTreeMap::<String, Vec<String>>::new();
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|name| name.ends_with(".request.json")) else {
            continue;
        };
        let prompt = prompt(&path)?;
        let Some((instruction, source)) = prompt.split_once(CONTEXT) else {
            continue;
        };
        if !instruction
            .starts_with("Which exact text token distinguishes the selected declared message")
        {
            continue;
        }
        let Some(Ok(context)) = serde_json::Deserializer::from_str(source)
            .into_iter::<Value>()
            .next()
        else {
            continue;
        };
        let reply = match read(&receipt_reply(&path)?) {
            Ok(reply) => reply,
            Err(error) if error.downcast_ref::<serde_json::Error>().is_some() => continue,
            Err(error) => return Err(error),
        };
        let Some(answer) = reply["choices"][0]["message"]["content"].as_str() else {
            continue;
        };
        let Ok(draft) = serde_json::from_str::<Value>(answer) else {
            continue;
        };
        let Some(sender) = draft["sender"].as_str().filter(|sender| !sender.is_empty()) else {
            continue;
        };
        if draft["receiver"] != sender {
            continue;
        }
        let owners: BTreeSet<_> = values(&context["excerpts"])
            .filter_map(|excerpt| excerpt["text"].as_str())
            .filter_map(|quote| declarations.get(quote))
            .flatten()
            .collect();
        if owners.len() == 1 {
            failures
                .entry((*owners.into_iter().next().unwrap()).clone())
                .or_default()
                .push(name.into());
        }
    }
    Ok(failures)
}

fn scope(direction: &str) -> &str {
    if direction == "outgoing" {
        "payload"
    } else {
        "response_payload"
    }
}

fn reasons(
    projected: &Value,
    admission: &Value,
    direction: &str,
    failed_wire: bool,
) -> Vec<&'static str> {
    if admission["operative"][direction] != true {
        return vec!["waiting_for_operative_owner"];
    }
    let gaps = &admission["source_payload_gaps"];
    let scopes = &admission["scopes"];
    let mut actions = Vec::new();
    if scopes[scope(direction)]["ready"] != true {
        let named = &gaps["named"];
        let limited: Vec<_> = values(&projected["fields"])
            .filter_map(|field| field["at"].as_i64().map(|pos| (pos, field)))
            .collect();
        if limited
            .iter()
            .any(|(_, field)| values(named).any(|name| name == &field["id"]))
        {
            actions.push("unresolved_named_binding");
        }
        let positions: BTreeSet<_> = limited.iter().map(|(position, _)| position).collect();
        if positions.len() != limited.len() {
            actions.push("competing_positional_bindings");
        }
        if limited.iter().any(|(position, field)| {
            field["unit"].as_str().is_none_or(str::is_empty)
                && values(&gaps["fragmented_properties"])
                    .any(|value| value == &format!("position:{position}:unit"))
        }) {
            actions.push("missing_continued_unit");
        }
    }
    if direction == "outgoing" && failed_wire && scopes["wire"]["ready"] != true {
        actions.push("rejected_wire_direction");
    }
    actions
}

fn plan(groups: &Path, archive: &Path, admitted: &Path) -> Result<Vec<Value>> {
    let report = read(&groups.join("report.json"))?;
    let publication = read(&admitted.join("document/generated/manifest.json"))?;
    let calls = report["calls"].as_array().ok_or("Missing grouped calls")?;
    let mut declarations = BTreeMap::<String, BTreeSet<String>>::new();
    for call in calls {
        let owners = call["owners"]
            .as_array()
            .ok_or("Grouped receipt predates the scoped owner report")?;
        if !call["issues"].is_object() || !call["projected"].is_object() {
            return Err("Missing grouped proposal issues or projections".into());
        }
        for owner in owners {
            let path = archive.join(request_name(&owner["original_request"])?);
            let prompt = prompt(&path)?;
            let (_, payload) = prompt
                .split_once(CONTEXT)
                .ok_or("No numbered source for individual request")?;
            let context: Value = serde_json::from_str(payload)?;
            for item in values(&context["selected_declaration"]) {
                declarations
                    .entry(text(item)?.into())
                    .or_default()
                    .insert(text(&owner["entity"])?.into());
            }
        }
    }
    let failures = settled_direction_rejections(&admitted.join("receipts"), &declarations)?;
    let mut outcomes = Vec::new();
    for call in calls {
        for owner in values(&call["owners"]) {
            let subject = text(&owner["entity"])?;
            let mut row = owner.clone();
            row["group_issues"] = call["issues"][subject].clone();
            row["group_finish_reason"] = call["finish_reason"].clone();
            if let Some(projected) = call["projected"].get(subject) {
                if let Some(admission) = publication["messages"].get(subject) {
                    let direction = text(&owner["direction"])?;
                    let failed = failures.get(subject).map_or([].as_slice(), Vec::as_slice);
                    let actions = reasons(projected, admission, direction, !failed.is_empty());
                    row["state"] = json!(if actions == ["waiting_for_operative_owner"] {
                        "waiting_for_operative_owner"
                    } else if !actions.is_empty() {
                        "individual_follow_up"
                    } else if admission["scopes"][scope(direction)]["ready"] == true {
                        "complete_supported"
                    } else {
                        "unresolved_no_distinct_follow_up"
                    });
                    row["reasons"] = json!(actions);
                    row["rejected_wire_requests"] = json!(failed);
                } else {
                    row["state"] = json!("waiting_for_operative_owner");
                    row["reasons"] = json!([]);
                }
            } else {
                row["state"] = json!("ordinary_transport_fallback");
                row["reasons"] = json!([]);
            }
            outcomes.push(row);
        }
    }
    Ok(outcomes)
}

fn retry_key(row: &Value, digest: &Value) -> String {
    json!([row["entity"], row["direction"], row["reasons"], digest]).to_string()
}

fn prior_retries(previous: Option<&Path>) -> Result<BTreeMap<String, PathBuf>> {
    let mut results = BTreeMap::new();
    if let Some(previous) = previous {
        let plan = read(&previous.join("plan.json"))?;
        for row in values(&plan["outcomes"]).filter(|row| row["state"] == "individual_follow_up") {
            let name = request_name(&row["original_request"])?;
            if let Some(digest) = plan["selected_request_sha256"].get(name) {
                let request = previous.join("supplied-receipts").join(name);
                if request.is_file() && receipt_reply(&request)?.is_file() {
                    results.insert(retry_key(row, digest), request);
                }
            }
        }
    }
    Ok(results)
}

fn live_reply(endpoint: &str, data: &[u8]) -> Result<Vec<u8>> {
    let mut child = Command::new("curl")
        .args([
            "--silent",
            "--show-error",
            "--fail",
            "--max-time",
            "240",
            "--proto",
            "=http,https",
            "--header",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
            "--url",
            endpoint,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("Could not write provider request")?
        .write_all(data)?;
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err("Individual proposal provider failed".into());
    }
    Ok(output.stdout)
}

fn follow_up(
    output: &Path,
    outcomes: &[Value],
    originals: &Path,
    reuse: Option<&Path>,
    endpoint: Option<&str>,
    previous: Option<&Path>,
) -> Result<()> {
    let mut selected = BTreeMap::new();
    let mut affected = BTreeMap::new();
    for row in outcomes
        .iter()
        .filter(|row| row["state"] == "individual_follow_up")
    {
        let name = request_name(&row["original_request"])?;
        if selected.insert(name, sha(&originals.join(name))?).is_some() {
            return Err(
                format!("The same individual request was assigned to two owners: {name}").into(),
            );
        }
        affected.insert(name, row);
    }
    if !output.exists() {
        fs::create_dir(output)?;
    }
    let indexed = output.join("plan.json");
    let draft = json!({"outcomes":outcomes,"selected_request_sha256":selected});
    if indexed.exists() {
        if read(&indexed)? != draft {
            return Err("The continuation input changed. Start a separate experiment.".into());
        }
    } else {
        write(&indexed, &draft)?;
    }
    let fallback = output.join("supplied-receipts");
    fs::create_dir_all(&fallback)?;
    let previous = prior_retries(previous)?;
    let mut calls = Vec::new();
    for (name, digest) in selected {
        let source = originals.join(name);
        let request = fallback.join(name);
        let data = fs::read(source)?;
        if !request.exists() {
            atomic(&request, &data)?;
        }
        if fs::read(&request)? != data {
            return Err(format!("Saved individual request changed at {name}").into());
        }
        let response = receipt_reply(&request)?;
        let start = Instant::now();
        let mut origin = "retained_individual_retry";
        if !response.exists() {
            let key = retry_key(affected[name], &json!(digest));
            let (body, next_origin) = match (previous.get(&key), reuse, endpoint) {
                (Some(saved), _, _) => (saved_reply(saved, &request)?, "retained_dependency_retry"),
                (None, Some(reuse), _) => (
                    saved_reply(&reuse.join(name), &request)?,
                    "recorded_individual_retry",
                ),
                (None, None, Some(endpoint)) => {
                    (live_reply(endpoint, &data)?, "live_individual_retry")
                }
                _ => return Err("A source of individual replies is required".into()),
            };
            origin = next_origin;
            let reply: Value = serde_json::from_slice(&body)?;
            if reply["choices"].as_array().is_none_or(Vec::is_empty) {
                return Err(format!("Provider returned no completion for {name}").into());
            }
            atomic(&response, &body)?;
        }
        let reply = read(&response)?;
        calls.push(
            json!({"request":name,"origin":origin,"elapsed":start.elapsed().as_secs_f64(),
            "usage":reply["usage"],"finish_reason":reply["choices"][0]["finish_reason"]}),
        );
    }
    let mut dispositions = BTreeMap::new();
    for row in outcomes {
        *dispositions.entry(text(&row["state"])?).or_insert(0) += 1;
    }
    write(
        &output.join("report.json"),
        &json!({"calls":calls,"dispositions":dispositions}),
    )
}

fn saved_reply(saved: &Path, requested: &Path) -> Result<Vec<u8>> {
    if read(saved)? != read(requested)? {
        return Err(format!(
            "Original single-message request differs at {}",
            requested.display()
        )
        .into());
    }
    Ok(fs::read(receipt_reply(saved)?)?)
}

pub fn execute(args: &[String]) -> Result<()> {
    let [groups, originals, admitted, output, options @ ..] = args else {
        return Err("Usage: hybrid-follow-up GROUPS ORIGINALS ADMITTED OUTPUT [--previous DIR] < --reuse DIR | --endpoint URL >".into());
    };
    let mut previous = None;
    let mut reuse = None;
    let mut endpoint = None;
    for pair in options.chunks(2) {
        match pair {
            [flag, value] if flag == "--previous" => previous = Some(Path::new(value)),
            [flag, value] if flag == "--reuse" => reuse = Some(Path::new(value)),
            [flag, value] if flag == "--endpoint" => endpoint = Some(value.as_str()),
            _ => return Err(format!("Invalid hybrid follow-up options: {pair:?}").into()),
        }
    }
    if reuse.is_some() == endpoint.is_some() {
        return Err("Specify exactly one reply source: --reuse DIR or --endpoint URL".into());
    }
    let originals = Path::new(originals);
    let outcomes = plan(Path::new(groups), originals, Path::new(admitted))?;
    follow_up(
        Path::new(output),
        &outcomes,
        originals,
        reuse,
        endpoint,
        previous,
    )
}

#[cfg(test)]
#[path = "../../../tests/qualification/hybrid_test.rs"]
mod tests;
