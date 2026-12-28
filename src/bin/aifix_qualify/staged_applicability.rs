// SPDX-License-Identifier: Apache-2.0

//! Trace the assertion and the independently supplied source in an archived
//! applicability review. Only the original bytes can ground a quotation.
use super::{
    field_history::master_folder,
    fixtures::{Result, checkpoint_prefix, document, output_directory, read, sha, write},
    metrics::{integer, load_master, sha_bytes, text, values},
    source_contracts::one,
};
use aiagents::utils::stringutils::overlapping_match_offsets;
use serde_json::{Value, json};
use std::path::Path;

fn offsets(source: &str, quote: &str, origin: usize) -> Vec<[usize; 2]> {
    overlapping_match_offsets(source, quote)
        .map(|i| [origin + i, origin + i + quote.len()])
        .collect()
}

fn prompt_sections(body: &str) -> Result<(&str, &str)> {
    let (_, review) = body
        .split_once("\n=== ASSERTION ===\n")
        .ok_or("Missing staged assertion")?;
    let (claim, context) = review
        .split_once("\n=== OPERATIVE EXCERPT ===\n")
        .ok_or("Missing operative excerpt")?;
    let (source, _) = context
        .split_once("\n=== MENTIONS ===\n")
        .ok_or("Missing owner mentions")?;
    Ok((claim, source))
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [run, receipts, turn, candidate, index, foci, case, out] = args else {
        return Err(
            "Usage: staged-applicability RUN RECEIPTS TURN CANDIDATE FACT_INDEX FOCI CASE OUTPUT"
                .into(),
        );
    };
    let run = Path::new(run);
    let doc_dir = run.join("document");
    let source_file = document(&doc_dir)?;
    let checkpoint_path = doc_dir.join(format!("{}.json", checkpoint_prefix(&source_file)?));
    let checkpoint = read(&checkpoint_path)?;
    let master = load_master(&master_folder(&doc_dir)?)?;
    let source = &master.source;
    if sha(&source_file)? != sha_bytes(source.as_bytes())? {
        return Err("Source copy differs from master bytes".into());
    }
    let turn: usize = turn.parse()?;
    let index: usize = index.parse()?;
    let request_path = Path::new(receipts).join(format!("{turn:05}.request.json"));
    let reply_path = Path::new(receipts).join(format!("{turn:05}.reply.json"));
    let request = read(&request_path)?;
    let reply = read(&reply_path)?;
    let support: Value = serde_json::from_str(text(&reply["choices"][0]["message"]["content"])?)?;
    let body = text(
        &request["messages"]
            .as_array()
            .and_then(|a| a.last())
            .ok_or("Empty messages")?["content"],
    )?;
    let (claim, operative) = prompt_sections(body)?;
    let review = one(
        values(&checkpoint["applicability_reviews"]).filter(|r| {
            r["request"]["candidate"] == *candidate && r["request"]["fact_index"] == index
        }),
        "saved applicability review",
    )?;
    let staged_id = format!("staged:{candidate}:{index}");
    let staged = one(
        values(&master.ir["graph"]["nodes"]).filter(|n| n["id"] == staged_id),
        "staged graph node",
    )?;
    let span = &review["request"]["citation"];
    let start = usize::try_from(integer(&span["start"])?)?;
    let end = usize::try_from(integer(&span["end"])?)?;
    if source.get(start..end) != Some(operative) || staged["statement"] != claim {
        return Err("Receipt sections do not match the saved citation and staged assertion".into());
    }
    let quote = text(&support["evidence_quote"])?;
    let proof = offsets(operative, quote, start);
    let mut mentions = Vec::new();
    for mention in values(&review["request"]["mentions"]) {
        let lo = usize::try_from(integer(&mention["span"]["start"])?)?;
        let hi = usize::try_from(integer(&mention["span"]["end"])?)?;
        mentions.push(
            json!({"span":[lo,hi],"text":source.get(lo..hi).ok_or("Invalid mention")?,
            "declarations":mention["declarations"],"registered_cell":mention["registered_cell"],
            "inside_selected_quote":proof.iter().any(|[a,b]| *a<=lo && hi<=*b)}),
        );
    }
    let foci = read(Path::new(foci))?;
    let mut clauses = Vec::new();
    for focus in values(&foci).filter(|f| f["case"] == *case) {
        let clause = text(&focus["focus"])?;
        let locations = offsets(source, clause, 0);
        if locations.is_empty() {
            return Err("Reference clause missing from original document".into());
        }
        clauses.push(json!({"id":focus["id"],"original_spans":locations,"in_staged_assertion":claim.contains(clause),
            "in_operative_excerpt":operative.contains(clause),"in_returned_proof":quote.contains(clause)}));
    }
    if clauses.is_empty() {
        return Err("No reference clauses for this case".into());
    }
    write(
        &output_directory(Path::new(out))?.join("results.json"),
        &json!({
            "source_sha256":sha(&source_file)?,"checkpoint_sha256":sha(&checkpoint_path)?,
            "request_sha256":sha(&request_path)?,"reply_sha256":sha(&reply_path)?,"turn":turn,"staged":staged_id,
            "citation":[start,end],"returned_proof_original_spans":proof,"returned_declarations":support["declarations"],
            "separate_owner_quote":support["owner_evidence_quote"],"mentions":mentions,"clauses":clauses,
            "retrieval":staged["retrieval"],"status":staged["status"],"applicability_issue":staged["applicability_issue"],
            "eligible":review["eligible"],"review_outcome":review["outcome"],
        }),
    )
}
