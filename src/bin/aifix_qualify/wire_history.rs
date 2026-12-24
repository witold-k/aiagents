// SPDX-License-Identifier: Apache-2.0

use super::{
    fixtures::{Result, copy_tree, output_directory, read, write},
    metrics::text,
    provider::{Provider, Response},
    replay,
};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

const MARKER: &str = "\n=== CONTEXT ===\n";

fn content(request: &Value) -> Result<&str> {
    let last = request["messages"]
        .as_array()
        .and_then(|items| items.last())
        .ok_or("Missing archived provider messages")?;
    text(&last["content"])
}

fn reply_content(reply: &Value) -> Result<&str> {
    text(&reply["choices"][0]["message"]["content"])
}

fn reply(body: &str) -> Value {
    json!({"choices":[{"index":0,"finish_reason":"stop","message":{"role":"assistant","content":body}}]})
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [tool, source, receipts, output, options @ ..] = args else {
        return Err("Usage: wire-history AIFIX SOURCE RECEIPTS OUTPUT --audit TURN --last TURN --cache-model MODEL [--continue-checkpoint] [--cache-from DIR] [--decline-recovery]".into());
    };
    let mut audit = None;
    let mut last = None;
    let mut model = None;
    let mut cache = None;
    let mut continue_checkpoint = false;
    let mut decline = false;
    let mut rest = options;
    while let Some((flag, tail)) = rest.split_first() {
        rest = match (flag.as_str(), tail) {
            ("--audit", [value, tail @ ..]) => {
                audit = Some(value.parse::<usize>()?);
                tail
            }
            ("--last", [value, tail @ ..]) => {
                last = Some(value.parse::<usize>()?);
                tail
            }
            ("--cache-model", [value, tail @ ..]) => {
                model = Some(value);
                tail
            }
            ("--cache-from", [value, tail @ ..]) => {
                cache = Some(value);
                tail
            }
            ("--continue-checkpoint", tail) => {
                continue_checkpoint = true;
                tail
            }
            ("--decline-recovery", tail) => {
                decline = true;
                tail
            }
            _ => return Err(format!("Invalid wire history option {flag}").into()),
        };
    }
    let audit = audit.ok_or("Missing --audit")?;
    let last = last.ok_or("Missing --last")?;
    let model = model.ok_or("Missing --cache-model")?;
    if audit == 0 || audit > last {
        return Err("The audit turn must be inside the archive range".into());
    }
    let archive = Path::new(receipts);
    let response_path = format!("{audit:05}.reply.json");
    let audited = read(&archive.join(format!("{audit:05}.request.json")))?;
    let original_reply = read(&archive.join(&response_path))?;
    let original_content = reply_content(&original_reply)?.to_owned();
    let (criteria, context) = content(&audited)?
        .trim()
        .split_once(MARKER)
        .ok_or("Missing original audit context")?;
    let parsed: Value = serde_json::from_str(context)?;
    if serde_json::from_str::<Value>(&original_content)? != json!({"entailed":true})
        || parsed["proposal"]["kind"] != "text_wire_syntax"
    {
        return Err(
            "Archived request must be a successful review of shared text wire syntax".into(),
        );
    }
    let expected = format!("Review criteria\n{criteria}\n{context}");
    let matched = Arc::new(AtomicUsize::new(0));
    let declined = Arc::new(AtomicUsize::new(0));
    let provider = Provider::start({
        let matched = matched.clone();
        let declined = declined.clone();
        move |request| {
            let Ok(body) = serde_json::from_slice::<Value>(&request.body) else {
                return Response::error(400, "Invalid controlled history request");
            };
            let matching = !decline
                && body["model"] == audited["model"]
                && body
                    .get("grammar")
                    .is_some_and(|grammar| !grammar.is_null() && grammar != "")
                && content(&body).is_ok_and(|content| {
                    content
                        .trim()
                        .split_once(MARKER)
                        .is_some_and(|(_, context)| context == expected)
                });
            let (counter, value) = if matching {
                (&matched, original_content.as_str())
            } else {
                (&declined, "null")
            };
            counter.fetch_add(1, Ordering::Relaxed);
            Response {
                status: 200,
                body: reply(value).to_string().into_bytes(),
            }
        }
    })?;
    let port = provider
        .endpoint()
        .split('/')
        .nth(2)
        .and_then(|authority| authority.split_once(':'))
        .map(|(_, port)| port.to_owned())
        .ok_or("Missing loopback port")?;
    let output = output_directory(Path::new(output))?;
    let fixture = output.join("controlled-input");
    copy_tree(archive, &fixture)?;
    write(&fixture.join(response_path), &reply("null"))?;
    let run = output.join("continuation");
    let mut replay_args = vec![
        tool.clone(),
        source.clone(),
        fixture.display().to_string(),
        run.display().to_string(),
        "1".into(),
        last.to_string(),
        "--cache-model".into(),
        model.clone(),
        "--local-comparison-port".into(),
        port,
    ];
    if !continue_checkpoint {
        replay_args.push("--fresh".into());
    }
    if let Some(cache) = cache {
        replay_args.extend(["--audit-cache-from".into(), cache.clone()]);
    }
    let outcome = replay::execute(&replay_args);
    drop(provider);
    let mut result = read(&run.join("result.json"))?;
    result["controlled_responses"] = result["inference_calls"].take();
    result
        .as_object_mut()
        .ok_or("Invalid result report")?
        .remove("inference_calls");
    result["mode"] = json!("controlled_response_history");
    result["live_inference_calls"] = json!(0);
    result["substituted_archived_turn"] = json!(audit);
    result["fallback"] = json!({"matched_review":matched.load(Ordering::Relaxed),"declined_other_request":declined.load(Ordering::Relaxed)});
    write(&run.join("result.json"), &result)?;
    fs::copy(run.join("result.json"), output.join("result.json"))?;
    outcome
}
