// SPDX-License-Identifier: Apache-2.0

//! A diagnostic trial over the normal publisher's unresolved evidence. No
//! answer from this command changes an IR, checkpoint or generated library.

use super::{
    atomic_two_stage::{call, content, safe_label, transport},
    experiment_receipts::Receipts,
    fixtures::{Result, output_directory, read, sha, write},
    metrics::{entries, load_master, text, values},
};
use aiagents::utils::stringutils::overlapping_match_offsets;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};

#[derive(Deserialize)]
struct Case {
    id: String,
    owner: String,
    field: String,
    evidence: Vec<String>,
}

fn ordinary_cases(path: &Path) -> Result<Vec<Case>> {
    let master = load_master(path)?;
    let records = &master.ir["message_semantics"];
    let mut cases = Vec::new();
    for (id, issue) in entries(records) {
        let Some(subject) = id.strip_suffix(":source_field_context_issue") else {
            continue;
        };
        let entity = text(&records[subject]["finding"]["fact"]["entity"])?;
        let declaration = super::source_contracts::one(
            values(&master.ir["message_index"][entity]["declarations"]),
            "partial field owner declaration",
        )?;
        let owner_node = values(&master.ir["graph"]["nodes"])
            .find(|node| node["id"] == *declaration)
            .ok_or("Missing owner declaration")?;
        let alternative = super::source_contracts::one(
            values(&owner_node["alternatives"]),
            "partial field owner spelling",
        )?;
        let owner = text(&alternative["name"])?;
        if !values(&issue["evidence"]).any(|proof| *proof == alternative["name_evidence"]) {
            return Err("Missing declared name in partial-field evidence".into());
        }
        let mut evidence = Vec::new();
        for proof in values(&issue["evidence"]) {
            let node = values(&master.ir["graph"]["nodes"])
                .find(|n| n["id"] == *proof)
                .ok_or("Missing source evidence")?;
            let start = node["span"]["start"]
                .as_u64()
                .ok_or("Missing evidence start")? as usize;
            let end = node["span"]["end"].as_u64().ok_or("Missing evidence end")? as usize;
            let quote = text(&node["quote"])?;
            if master.source.get(start..end) != Some(quote) {
                return Err("Source witness differs from original bytes".into());
            }
            evidence.push(quote.to_owned());
        }
        for dependency in values(&issue["requires"]).filter_map(Value::as_str) {
            let fact = &records[dependency]["finding"]["fact"];
            if fact["kind"] == "documented_field_unit" && fact["message"] == subject {
                cases.push(Case {
                    id: format!("ordinary-{}-{}", entity.replace(':', "-"), cases.len()),
                    owner: owner.to_owned(),
                    field: text(&fact["label"])?.to_owned(),
                    evidence: evidence.clone(),
                });
            }
        }
    }
    Ok(cases)
}

const ASK: &str = "Inspect the original excerpts for the specified owner's outgoing field. Does the source impose mandatory inclusion in a particular situation? The owner is case sensitive. Check cross-references, receiver versus sender, introductions, examples, conflicts, and other possible owners. A common cell is only a retrieval cue. Where supported, return the triggering situation exactly as written, the complete original clause requiring presence, and, if explicit, the complete original omission consequence and its meaning for later operands. An unknown value can still be supplied. Distinguish an explicit inactive policy from silence. Quote complete verbatim passages, with no markup corrections. Use insufficient for uncertainty or missing authority; conflicting for incompatible active requirements. Leave unavailable quotes empty. Do not assign a runtime flag, default, position, or full field domain.";

pub(super) fn execute(args: &[String]) -> Result<()> {
    let (args, decision_only) = match args {
        [rest @ .., flag] if flag == "--decision-only" => (rest, true),
        rest => (rest, false),
    };
    let [master, controls, output, mode, endpoint, model, seed, cap] = args else {
        return Err("Usage: field-presence-trial MASTER_DIR CONTROLS OUTPUT --port PORT|--replay DIR MODEL SEED CAP [--decision-only]".into());
    };
    let mut cases = ordinary_cases(Path::new(master))?;
    let ordinary = cases.len();
    let controls_path = Path::new(controls);
    cases.extend(serde_json::from_value::<Vec<Case>>(read(controls_path)?)?);
    let output = output_directory(Path::new(output))?;
    let receipts = Receipts {
        output: &output,
        source: transport(mode, endpoint)?,
    };
    let seed: u64 = seed.parse()?;
    let cap: u32 = cap.parse()?;
    let mut labels = BTreeSet::new();
    let mut results = Vec::new();
    for case in cases {
        if !safe_label(&case.id) || !labels.insert(case.id.clone()) || case.evidence.is_empty() {
            return Err("Invalid case label or empty evidence".into());
        }
        let input =
            json!({"owner":case.owner,"field":case.field,"original_excerpts":case.evidence});
        let properties = json!({
            "decision":{"enum":["supported","insufficient","conflicting"]},
            "trigger":{"type":"string"}, "requirement":{"type":"string"}, "omission":{"type":"string"},
            "otherwise":{"enum":["optional","forbidden","unstated"]},
            "suffix":{"enum":["must_omit","no_conclusion"]}
        });
        let mut body = json!({"model":model,"temperature":0,"seed":seed,"max_tokens":cap,
            "messages":[{"role":"system","content":ASK},{"role":"user","content":input.to_string()}],
            "response_format":{"type":"json_object","schema":{"type":"object","additionalProperties":false,
                "required":["decision","trigger","requirement","omission","otherwise","suffix"],"properties":properties}}});
        if decision_only {
            let schema = &mut body["response_format"]["schema"];
            schema["properties"] = json!({"decision": properties["decision"]});
            schema["required"] = json!(["decision"]);
        }
        let (choice, details) = call(&receipts, &case.id, body)?;
        let answer: Value = serde_json::from_str(content(&choice).ok_or("Empty model reply")?)?;
        let located = |key| {
            answer[key].as_str().filter(|s| !s.is_empty()).map(|quote| {
                case.evidence
                    .iter()
                    .enumerate()
                    .flat_map(|(i, source)| {
                        overlapping_match_offsets(source, quote).map(move |offset| (i, offset))
                    })
                    .collect::<Vec<_>>()
            })
        };
        results.push(
            json!({"case":case.id,"owner":case.owner,"field":case.field,"answer":answer,
            "trigger_locations":located("trigger"),"requirement_locations":located("requirement"),
            "omission_locations":located("omission"),"call":details}),
        );
    }
    write(
        &output.join("result.json"),
        &json!({"ordinary_targets":ordinary,"model":model,"seed":seed,"output_cap":cap,
        "mode":mode,"controls_sha256":sha(controls_path)?,"results":results}),
    )
}

#[derive(Deserialize)]
struct Focus {
    id: String,
    case: String,
    excerpt: usize,
    focus: String,
    role: String,
}

const ROLES: &[&str] = &[
    "requires_inclusion",
    "forbids_inclusion",
    "permits_omission",
    "recommends_inclusion",
    "value_rule",
    "omission_consequence",
    "receive_rule",
    "other_owner",
    "illustration",
    "other_action",
    "indeterminate",
];

const ROLE_QUESTION: &str = "Classify the highlighted clause in its original context for the specified owner's outgoing field. Identify what the highlighted action governs. requires_inclusion or forbids_inclusion means the sender must supply or omit this field. permits_omission allows absence. recommends_inclusion advises sending the field. value_rule governs the value or spelling, whether required or advised. omission_consequence describes what follows an absence. receive_rule governs what a recipient accepts. other_owner governs a different case-sensitive owner. illustration is a sample. other_action covers other actions, such as a request. Use indeterminate when the responsible owner or action cannot be established. Return only the role of the highlight.";

fn highlighted_input(case: &Case, focus: &Focus) -> Result<Value> {
    let source = case.evidence.get(focus.excerpt).ok_or("Unknown excerpt")?;
    let quote = &focus.focus;
    let mut matches = overlapping_match_offsets(source, quote);
    let Some(start) = matches.next() else {
        return Err("Highlighted clause missing from original excerpt".into());
    };
    if matches.next().is_some() {
        return Err("Highlighted clause must select a single occurrence".into());
    }
    Ok(
        json!({"owner":case.owner,"field":case.field,"original_excerpts":case.evidence,
        "highlight":{"excerpt":focus.excerpt,"start_byte":start,"end_byte":start+quote.len(),"text":quote}}),
    )
}

pub(super) fn execute_roles(args: &[String]) -> Result<()> {
    let [
        master,
        controls,
        focus_file,
        output,
        mode,
        endpoint,
        model,
        seed,
        cap,
    ] = args
    else {
        return Err("Usage: field-clause-roles MASTER_DIR CONTROLS FOCI OUTPUT --port PORT|--replay DIR MODEL SEED CAP".into());
    };
    let mut cases = ordinary_cases(Path::new(master))?;
    cases.extend(serde_json::from_value::<Vec<Case>>(read(Path::new(
        controls,
    ))?)?);
    let foci: Vec<Focus> = serde_json::from_value(read(Path::new(focus_file))?)?;
    let mut labels = BTreeSet::new();
    let mut prepared = Vec::new();
    for focus in &foci {
        if !safe_label(&focus.id)
            || !labels.insert(&focus.id)
            || !ROLES.contains(&focus.role.as_str())
        {
            return Err("Invalid or duplicate focus label, or invalid reference role".into());
        }
        let targets: Vec<_> = cases.iter().filter(|case| case.id == focus.case).collect();
        let [case] = targets.as_slice() else {
            return Err("Expected one focus target".into());
        };
        prepared.push((focus, highlighted_input(case, focus)?));
    }
    if prepared.is_empty() {
        return Err("Empty clause-role comparison".into());
    }
    let output = output_directory(Path::new(output))?;
    let receipts = Receipts {
        output: &output,
        source: transport(mode, endpoint)?,
    };
    let seed: u64 = seed.parse()?;
    let cap: u32 = cap.parse()?;
    let mut results = Vec::new();
    for (focus, input) in prepared {
        let body = json!({"model":model,"temperature":0,"seed":seed,"max_tokens":cap,
            "messages":[{"role":"system","content":ROLE_QUESTION},{"role":"user","content":input.to_string()}],
            "response_format":{"type":"json_object","schema":{"type":"object","additionalProperties":false,
                "required":["role"],"properties":{"role":{"enum":ROLES}}}}});
        let (choice, details) = call(&receipts, &focus.id, body)?;
        let answer: Value =
            serde_json::from_str(content(&choice).ok_or("Empty clause-role reply")?)?;
        results.push(
            json!({"id":focus.id,"case":focus.case,"reference":focus.role,"role":answer["role"],
            "matched":answer["role"]==focus.role,"highlight":input["highlight"],"call":details}),
        );
    }
    write(
        &output.join("result.json"),
        &json!({"model":model,"seed":seed,"output_cap":cap,"mode":mode,
        "controls_sha256":sha(Path::new(controls))?, "foci_sha256":sha(Path::new(focus_file))?,"results":results}),
    )
}

#[cfg(test)]
#[path = "../../../tests/qualification/field_presence_trial_test.rs"]
mod tests;
