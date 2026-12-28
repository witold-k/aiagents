// SPDX-License-Identifier: Apache-2.0
use super::atomic_two_stage::{call, content, safe_label, transport};
use super::experiment_receipts::Receipts;
use super::fixtures::{Result, output_directory, read, sha, write};
use super::metrics::{Master, load_master};
use aiagents::{
    utils::stringutils::printed_keyed_frame,
    workflows::chunked_transform::atomic_diagnostic::structural_binding::Menu,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    region: [usize; 2],
    entity: Option<String>,
    subject: Option<String>,
    key: Option<String>,
    maximum: Option<usize>,
    decision: String,
}

fn prior(case: &Case, archive: Option<(&Path, &Master)>) -> Result<Value> {
    if let Some(entity) = &case.entity {
        let (path, collection) =
            archive.ok_or("Archived comparison requires its untouched JSON manifest")?;
        let manifest = read(path)?;
        let component = manifest["messages"][entity]
            .as_str()
            .ok_or("Missing archived subject")?;
        let root = path
            .parent()
            .ok_or("Missing manifest directory")?
            .canonicalize()?;
        let component = root.join(component).canonicalize()?;
        if !component.starts_with(&root) {
            return Err("Archived component is outside its collection".into());
        }
        let message = read(&component)?;
        if message["id"].as_str() != Some(entity.as_str())
            || !message["message_semantics"]
                .as_object()
                .is_some_and(|records| {
                    records.iter().all(|(id, record)| {
                        collection.ir["message_semantics"].get(id) == Some(record)
                    })
                })
        {
            return Err("Archived component disagrees with the original semantic IR".into());
        }
        let subject = format!("message_semantic:{entity}");
        let records = &message["message_semantics"];
        let payload = &records[format!("{subject}:payload_contract")]["finding"]["fact"];
        let count = &records[payload["cardinality"]
            .as_str()
            .ok_or("Missing contract cardinality")?]["finding"]["fact"];
        let [param] = payload["parameters"]
            .as_array()
            .ok_or("Missing parameters")?
            .as_slice()
        else {
            return Err("Expected one disputed original parameter".into());
        };
        let id = param.as_str().ok_or("Invalid parameter ID")?;
        let field = &records[id]["finding"]["fact"];
        let wire = &records[format!("{subject}:text_wire_use")]["finding"]["fact"];
        let declaration: Vec<_> = message["graph"]["nodes"]
            .as_array()
            .ok_or("Missing graph nodes")?
            .iter()
            .filter(|node| {
                node["kind"] == "declaration"
                    && collection.ir["graph"]["nodes"]
                        .as_array()
                        .is_some_and(|nodes| nodes.contains(node))
            })
            .flat_map(|node| node["alternatives"].as_array().into_iter().flatten())
            .filter(|alternative| alternative["name"] == wire["selector"])
            .collect();
        let [decl] = declaration.as_slice() else {
            return Err("Missing unique archived declaration".into());
        };
        return Ok(
            json!({"subject":wire["selector"],"declared_name_evidence":decl["name_evidence"],
            "archived_declaration_row":decl["declaration_evidence"],"parameter_id":id,"disputed_binding":field["binding"],"maximum":count["maximum"]}),
        );
    }
    Ok(
        json!({"subject":case.subject.as_ref().ok_or("Missing control owner")?,
        "parameter_id":case.key.as_ref().ok_or("Missing control key")?, "maximum":case.maximum.ok_or("Missing control maximum")?}),
    )
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let (args, master) = match args {
        [args @ .., flag, path] if flag == "--master" => (args, Some(Path::new(path))),
        _ => (args, None),
    };
    let [source, cases, output, mode, endpoint, model, seed, cap] = args else {
        return Err("Usage: structural-contrast SOURCE CASES OUTPUT --port PORT|--replay DIR MODEL SEED OUTPUT_TOKENS [--master MANIFEST]".into());
    };
    let hash = sha(Path::new(source))?;
    let source = fs::read_to_string(source)?;
    let case_hash = sha(Path::new(cases))?;
    let mut trial: BTreeMap<String, Vec<Case>> = serde_json::from_value(read(Path::new(cases))?)?;
    let cases = trial.remove(&hash).ok_or("Unknown source digest")?;
    let collection = master
        .map(|path| -> Result<Master> {
            if path.file_name().and_then(|s| s.to_str()) != Some("manifest.json") {
                return Err("Expected original collection manifest".into());
            }
            let saved = load_master(path.parent().ok_or("Missing manifest directory")?)?;
            if saved.source != source {
                return Err("Archived master and trial source differ".into());
            }
            Ok(saved)
        })
        .transpose()?;
    let output = output_directory(Path::new(output))?;
    let receipts = Receipts {
        output: &output,
        source: transport(mode, endpoint)?,
    };
    let mut reports = Vec::new();
    let mut ids = BTreeSet::new();
    for case in cases {
        if !safe_label(&case.id) || !ids.insert(case.id.clone()) {
            return Err("Invalid or duplicate case ID".into());
        }
        let [a, b] = case.region;
        let menu = Menu::from_source(&source, a..b)?;
        let prior = prior(&case, master.zip(collection.as_ref()))?;
        let prompt = match case.decision.as_str() {
            "declaration" => {
                "Select the cell containing the exact on-wire field spelling for the disputed parameter IN THE DECLARATION ROW. Select the type or field spelling itself. An owner name, a count, a later example or a repeated continuation is the wrong role."
            }
            "branch" => {
                "Select the explanatory branch cell which describes the response shown in the printed minimum frame. The response description is distinct from the frame, the owner and the repeated field spelling."
            }
            "disagreement" => {
                "Select the specific alternative field-definition occurrence whose printed value set differs from the original declaration type cell. A worked example cannot establish this difference."
            }
            "counterexample" => {
                "Find a source-defined minimum format for exactly the named owner that disproves the supplied upper bound on outgoing arguments. Select that format cell. A worked example alone has no authority. The spelling of the selector and its owner are case-sensitive. If the printed minimum fits the bound or belongs only to a different owner, choose none. If the excerpt lacks the needed template choose missing. A greater number of allowed names never establishes a greater argument count."
            }
            _ => return Err("Unknown narrow decision".into()),
        };
        let observed: Vec<_> = menu
            .occurrences
            .iter()
            .filter_map(|e| Some(json!({"id":e.id,"printed":printed_keyed_frame(e.text)?})))
            .collect();
        let choices: Vec<_> = ["none", "missing", "insufficient", "ambiguous", "conflict"]
            .into_iter()
            .chain(menu.occurrences.iter().map(|e| e.id.as_str()))
            .collect();
        let packet = json!({"question":prompt,"prior":prior,"source":&source[a..b],"occurrences":menu.occurrences,"literal_template_observations":observed});
        let body = json!({"model":model,"seed":seed.parse::<u64>()?,"temperature":0,"max_tokens":cap.parse::<u32>()?,
            "messages":[{"role":"system","content":"Choose exactly one source occurrence for the requested role, or an explicit abstention. Use the original text to establish ownership and source authority. The previous contract is a hypothesis, and lexical observations alone do not prove applicability."},
            {"role":"user","content":packet.to_string()}],"response_format":{"type":"json_schema","json_schema":{"name":"source_role","schema":{"type":"object","additionalProperties":false,"required":["choice"],"properties":{"choice":{"enum":choices}}}}}});
        let (choice, call) = call(&receipts, &case.id, body)?;
        let parsed = content(&choice).and_then(|s| serde_json::from_str::<Value>(s).ok());
        let selected = parsed
            .as_ref()
            .and_then(|v| v["choice"].as_str())
            .filter(|id| choices.contains(id));
        let occurrence = menu
            .occurrences
            .iter()
            .find(|e| Some(e.id.as_str()) == selected);
        reports.push(json!({"id":case.id,"prior":prior,"choice":selected,"occurrence":occurrence,"observations":observed,"call":call}));
    }
    write(
        &output.join("result.json"),
        &json!({"source_sha256":hash,"cases_sha256":case_hash,"model":model,"seed":seed,"cap":cap,
      "origin":if mode=="--replay"{"exact_request_replay"}else{"live_loopback"},"cases":reports}),
    )
}
