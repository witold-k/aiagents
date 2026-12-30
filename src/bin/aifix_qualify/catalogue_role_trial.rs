// SPDX-License-Identifier: Apache-2.0

//! Exercise the later confirmation and row decisions even when ordinary
//! discovery rejects the table before reaching them.

use super::{
    atomic_two_stage::transport,
    experiment_receipts::Receipts,
    fixtures::{Result, document, output_directory, read, sha, write},
    metrics::text,
};
use serde_json::{Value, json};
use std::{fs, path::Path};

#[path = "../../workflows/chunked_transform/message_discovery/catalogue_questions.rs"]
mod questions;

const BOUNDARY: &str = "\n=== CONTEXT ===\n";

fn parts(body: &Value) -> Result<(&str, Value, &str)> {
    let (question, raw) = text(&body["messages"][0]["content"])?
        .split_once(BOUNDARY)
        .ok_or("Missing source review context")?;
    let context = serde_json::from_str::<Value>(raw)?;
    let tail = raw
        .strip_prefix(&context.to_string())
        .filter(|tail| tail.trim().is_empty())
        .ok_or("Cannot substitute context without reformatting the original request")?;
    Ok((question, context, tail))
}

fn revised(body: &Value, proposal: &Value, introduction: &str) -> Result<Value> {
    let (question, mut context, tail) = parts(body)?;
    let prompt = if question == questions::TABLE_AUTHORITY {
        questions::TABLE_AUTHORITY
    } else if question.starts_with("Verify the proposed current message catalogue") {
        questions::TABLE_CONFIRMATION
    } else if question.starts_with("Independently classify each candidate in this admitted") {
        questions::ROW_GROUP_AUTHORITY
    } else if question.starts_with("Classify the candidate cell of this admitted") {
        questions::ROW_AUTHORITY
    } else {
        return Err("Turn is outside the four original catalogue decisions".into());
    };
    let table = if context.get("source").is_some() {
        &mut context["source"]
    } else {
        &mut context
    };
    if table["table_span"] != proposal["table_span"]
        || table["table_introduction"] != proposal["table_introduction"]
    {
        return Err("Turn cites a different table or introduction".into());
    }
    table["table_introduction"] = json!(introduction);
    let mut result = body.clone();
    result["messages"][0]["content"] = json!(format!("{prompt}{BOUNDARY}{context}{tail}"));
    Ok(result)
}

fn candidate_introduction(run: &Path, proposal: &Value, source: &str) -> Result<String> {
    for turn in 1..=read(&run.join("results.json"))?["requests"]
        .as_u64()
        .ok_or("Missing call count")?
    {
        let body = read(&run.join(format!("receipts/{turn:05}.request.json")))?;
        let Some(content) = body["messages"][0]["content"].as_str() else {
            continue;
        };
        if !content.starts_with(questions::TABLE_AUTHORITY) {
            continue;
        }
        let (_, candidate, _) = parts(&body)?;
        if candidate["table_span"] != proposal["table_span"] {
            continue;
        }
        for field in [
            "header_rows",
            "body_sample",
            "local_heading",
            "ancestor_headings",
        ] {
            if candidate[field] != proposal[field] {
                return Err(format!("Original catalogue context changed in {field}").into());
            }
        }
        let intro = text(&candidate["table_introduction"])?;
        let start = proposal["table_span"]["start"]
            .as_u64()
            .ok_or("Missing original span")? as usize;
        if !source
            .match_indices(intro)
            .any(|(at, _)| at <= start && start <= at + intro.len())
        {
            return Err("Candidate introduction misses the original table boundary".into());
        }
        return Ok(intro.to_owned());
    }
    Err("Candidate failed to review the selected table".into())
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [base, candidate, first, last, out, mode, endpoint] = args else {
        return Err("Usage: catalogue-role-trial CONTROL_RUN CANDIDATE_RUN FIRST LAST OUTPUT --port PORT|--replay DIR".into());
    };
    let (base, candidate) = (Path::new(base), Path::new(candidate));
    let source = document(&base.join("document"))?;
    let digest = sha(&source)?;
    if digest != sha(&document(&candidate.join("document"))?)? {
        return Err("Ordinary runs used different source bytes".into());
    }
    let (first, last) = (first.parse::<usize>()?, last.parse::<usize>()?);
    if first == 0 || last < first {
        return Err("Invalid catalogue turn range".into());
    }
    let read_turn = |turn, kind| read(&base.join(format!("receipts/{turn:05}.{kind}.json")));
    let first_body = read_turn(first, "request")?;
    let (question, proposal, _) = parts(&first_body)?;
    if question != questions::TABLE_AUTHORITY {
        return Err("First turn must be the table proposal".into());
    }
    let intro = candidate_introduction(candidate, &proposal, &fs::read_to_string(source)?)?;
    let out = output_directory(Path::new(out))?;
    let receipts = Receipts {
        output: &out,
        source: transport(mode, endpoint)?,
    };
    let mut decisions = Vec::new();
    for turn in first..=last {
        let control = read_turn(turn, "request")?;
        let revised = revised(&control, &proposal, &intro)?;
        let mut arms = Vec::new();
        for (arm, body) in [("control", control), ("candidate", revised)] {
            let (response, receipt) =
                receipts.request(&format!("{turn:05}-{arm}"), "/v1/chat/completions", &body)?;
            arms.push(json!({"arm":arm,"choice":response["choices"][0]["message"]["content"],"usage":response["usage"],"receipt":receipt}));
        }
        decisions.push(json!({"turn":turn,"archived":read_turn(turn,"reply")?["choices"][0]["message"]["content"],"arms":arms}));
    }
    write(
        &out.join("result.json"),
        &json!({"source_sha256":digest,"table_span":proposal["table_span"],"turns":decisions}),
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/catalogue_role_trial_test.rs"]
mod tests;
