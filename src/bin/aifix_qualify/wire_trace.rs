// SPDX-License-Identifier: Apache-2.0

use super::{
    fixtures::{Result, checkpoint_prefix, document, read, sha, write},
    ledger_receipts::Archive,
    metrics::{entries, integer, load_master, sha_bytes, text, usage, values},
};
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, fs, path::Path};

const FRAME: &str = "message_semantic:document_framing";
const SYNTAX: &str = "message_semantic:document_text_wire";
const SCOPES: [&str; 5] = [
    "payload",
    "response_payload",
    "text_frame_codec",
    "text_frame_encoder",
    "wire",
];

struct Evidence<'a> {
    nodes: BTreeMap<&'a str, &'a Value>,
    source: &'a str,
    archive: Option<&'a Archive>,
    hashes: BTreeMap<String, String>,
    references: BTreeMap<String, Value>,
    cited: BTreeMap<u64, Value>,
}

impl<'a> Evidence<'a> {
    fn node(&self, id: &str) -> Result<&'a Value> {
        self.nodes
            .get(id)
            .copied()
            .ok_or_else(|| format!("Missing node {id}").into())
    }

    fn witness(&mut self, id: &str) -> Result<()> {
        if self.hashes.contains_key(id) {
            return Ok(());
        }
        let node = self.node(id)?;
        if node["kind"] == "evidence" {
            let start: usize = integer(&node["span"]["start"])?.try_into()?;
            let end: usize = integer(&node["span"]["end"])?.try_into()?;
            let bytes = self
                .source
                .get(start..end)
                .filter(|bytes| node["quote"] == *bytes)
                .ok_or_else(|| format!("Invalid original bytes for {id}"))?;
            self.hashes.insert(id.into(), sha_bytes(bytes.as_bytes())?);
        }
        Ok(())
    }

    fn record<'r>(&mut self, record: &'r Value) -> Result<&'r Value> {
        for witness in values(&record["evidence"]) {
            self.witness(text(witness)?)?;
        }
        Ok(record)
    }

    fn turns(&mut self, id: &str) -> Result<Value> {
        let Some(archive) = self.archive else {
            return Ok(Value::Null);
        };
        if let Some(recorded) = self.references.get(id) {
            return Ok(recorded.clone());
        }
        let quote = text(&self.node(id)?["quote"])?;
        let mut turns = Vec::new();
        for (number, turn) in &archive.turns {
            if turn.passages.iter().any(|passage| passage.contains(quote)) {
                turns.push(*number);
                self.cited.insert(*number, json!({
                    "instruction":turn.instruction,"request_sha256":turn.request,"reply_sha256":turn.reply_hash,"reply_id":turn.reply_id,
                }));
            }
        }
        let result = json!(turns);
        self.references.insert(id.into(), result.clone());
        Ok(result)
    }
}

fn supports(record: &Value, kind: &str) -> bool {
    matches!(
        record["finding"]["status"].as_str(),
        Some("reviewed" | "model_supported" | "structural")
    ) && record["finding"]["fact"]["kind"] == kind
}

fn earliest(scopes: &Value, shared: &Value, binding: &Value) -> &'static str {
    if scopes["text_frame_codec"]["status"] == "not_applicable" {
        "excluded_text_scope"
    } else if scopes["payload"]["ready"] != true {
        "incomplete_outgoing_payload"
    } else if scopes["text_frame_codec"]["independent_verification"] == "verified" {
        "verified_text_codec"
    } else if scopes["text_frame_encoder"]["independent_verification"] == "verified" {
        "verified_outgoing_encoder"
    } else if !supports(&shared[SYNTAX], "text_wire_syntax") && binding.is_null() {
        if supports(&shared[FRAME], "framing") {
            "no_admitted_shared_syntax"
        } else {
            "no_admitted_full_shared_framing"
        }
    } else if !supports(binding, "text_wire_use") {
        "no_admitted_local_binding"
    } else {
        "see_scope_requirements"
    }
}

pub fn execute(args: &[String]) -> Result<()> {
    let (run, output, receipts) = match args {
        [run, output] => (run, output, None),
        [run, output, flag, receipts] if flag == "--receipts" => {
            (run, output, Some(Path::new(receipts).to_owned()))
        }
        _ => return Err("Usage: wire-trace RUN OUTPUT [--receipts DIR]".into()),
    };
    let run = Path::new(run);
    let doc = run.join("document");
    let source = document(&doc)?;
    let checkpoint = source.with_file_name(format!("{}.json", checkpoint_prefix(&source)?));
    let cp = read(&checkpoint)?;
    let report_path = doc.join("generated/manifest.json");
    let report = read(&report_path)?;
    let stem = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or("Invalid source name")?;
    let master_dir = doc.join(format!("{stem}_messages-json-ir"));
    let master_path = master_dir.join("manifest.json");
    let master = load_master(&master_dir)?;
    if fs::read(&source)? != master.source.as_bytes()
        || master.ir["document"]["source_fingerprint"] != report["source_fingerprint"]
    {
        return Err("Wire trace inputs do not identify the same original document".into());
    }
    let receipts = receipts.or_else(|| {
        ["receipts", "responses"]
            .map(|folder| run.join(folder))
            .into_iter()
            .find(|folder| folder.is_dir())
    });
    let archive = receipts.as_deref().map(Archive::load).transpose()?;
    let mut evidence = Evidence {
        nodes: values(&master.ir["graph"]["nodes"])
            .map(|node| Ok((text(&node["id"])?, node)))
            .collect::<Result<_>>()?,
        source: &master.source,
        archive: archive.as_ref(),
        hashes: BTreeMap::new(),
        references: BTreeMap::new(),
        cited: BTreeMap::new(),
    };
    let records = &master.ir["message_semantics"];
    let attempts = &cp["message_completion_attempts"];
    let completion = &report["completion"];
    let plan_path = run.join("audit.json.source-plan.json");
    let plan = plan_path.is_file().then(|| read(&plan_path)).transpose()?;
    let mut occurrences = BTreeMap::<String, Vec<Value>>::new();
    if let Some(plan) = &plan {
        for row in values(&plan["source_occurrences"]) {
            for entity in values(&row["matched_entities"]) {
                occurrences.entry(text(entity)?.into()).or_default().push(json!({
                    "source":row["source"],"matched_entities":row["matched_entities"],"reason":row["reason"],"outcome":row["outcome"],
                }));
            }
        }
    }
    let mut declarations = BTreeMap::<u64, Vec<&Value>>::new();
    for row in values(&cp["original_message_declarations"]) {
        declarations
            .entry(integer(&row["name"]["offset"])?)
            .or_default()
            .push(row);
    }
    let shared =
        json!({FRAME:evidence.record(&records[FRAME])?,SYNTAX:evidence.record(&records[SYNTAX])?});
    let mut boundaries = BTreeMap::<&str, usize>::new();
    let mut statuses = BTreeMap::<&str, BTreeMap<&str, usize>>::new();
    let mut owners = BTreeMap::new();
    for (owner, row) in entries(&report["messages"]) {
        let projection = &master.ir["message_index"][owner];
        let scopes = &row["scopes"];
        let mut scope_report = Map::new();
        for name in SCOPES {
            let scope = &scopes[name];
            *statuses
                .entry(name)
                .or_default()
                .entry(text(&scope["status"])?)
                .or_default() += 1;
            scope_report.insert(name.into(),json!({
                "status":scope["status"],"primary_blocker":scope["primary_blocker"],
                "requirements":scope["requirements"],"independent_verification":scope["independent_verification"],
            }));
        }
        let subject = format!("message_semantic:{owner}");
        let binding = format!("{subject}:text_wire_use");
        let mut roots = Map::new();
        for root in [
            format!("{subject}:operative"),
            format!("{subject}:payload_contract"),
            binding.clone(),
        ] {
            if let Some(record) = records.get(&root) {
                roots.insert(root, evidence.record(record)?.clone());
            }
        }
        let mut catalogue = Vec::new();
        let mut source_turns = Map::new();
        let mut declaration_nodes = BTreeMap::new();
        for declaration in values(&row["declarations"]) {
            let id = text(declaration)?;
            let node = evidence.node(id)?;
            declaration_nodes.insert(id, node);
            for alt in values(&node["alternatives"]) {
                let name = text(&alt["name_evidence"])?;
                let reference = text(&alt["declaration_evidence"])?;
                evidence.witness(name)?;
                evidence.witness(reference)?;
                source_turns.insert(reference.into(), evidence.turns(reference)?);
                let offset = integer(&evidence.node(name)?["span"]["start"])?;
                if let Some(items) = declarations.get(&offset) {
                    catalogue.extend(items.iter().copied());
                }
            }
        }
        let selector = &row["discriminator_assessment"];
        for candidate in [
            &selector["header_evidence"],
            &selector["proposal"]["evidence"],
        ] {
            if let Some(id) = candidate.as_str() {
                evidence.witness(id)?;
            }
        }
        let cause = earliest(scopes, &shared, roots.get(&binding).unwrap_or(&Value::Null));
        *boundaries.entry(cause).or_default() += 1;
        let staging = values(&projection["candidates"])
            .chain(values(&projection["assertions"]))
            .map(|id| {
                let key = text(id)?;
                Ok((key, evidence.node(key)?))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        owners.insert(owner,json!({
            "names":row["names"],"operative":row["operative"],"observed_boundary":cause,
            "declarations":declaration_nodes,"declaration_roles":row["declaration_roles"],
            "staged":values(&projection["candidates"]).collect::<Vec<_>>(),
            "assertions":values(&projection["assertions"]).collect::<Vec<_>>(),
            "selector":selector,"canonical_wire_identity":row["canonical_wire_identity"],"namespace":row["wire_selector_namespace"],
            "shared_selector_peers":row["shared_selector_peers"],"same_spelling_peers":row["same_spelling_peers"],
            "original_catalogue":catalogue,"inventory_occurrences":plan.as_ref().map(|_| occurrences.get(owner).map_or([].as_slice(), Vec::as_slice)),
            "full_declaration_in_recorded_context":source_turns,"staging_and_review":staging,
            "source_records":roots,"binding_attempt":attempts[format!("wire:codec:{owner}")],"scopes":scope_report,
        }));
    }
    let mut framing = Map::new();
    for item in values(&shared[FRAME]["evidence"]) {
        let id = text(item)?;
        framing.insert(id.into(), evidence.turns(id)?);
    }
    let raw_ir = run.join("audit.json.semantic-ir.json");
    let index = read(&master_path)?;
    let receipt_usage = if let Some(archive) = &archive
        && let Some(&last) = archive.turns.keys().last()
    {
        if last != archive.turns.len() as u64 {
            return Err("Wire trace archive is incomplete".into());
        }
        usage(&archive.path, 1..=last)?
    } else {
        Value::Null
    };
    let coverage: BTreeMap<_, _> = entries(&report["catalogue"])
        .filter(|(_, count)| count.is_i64() || count.is_u64() || count.is_boolean())
        .collect();
    write(
        Path::new(output),
        &json!({
            "receipt_index":evidence.cited,"full_framing_evidence_in_recorded_context":framing,
            "files":{"source":sha(&source)?,"checkpoint":sha(&checkpoint)?,"master_manifest":sha(&master_path)?,
                "published_ir":sha(&master_dir.join(text(&index["semantic_ir"])?))?,"generated_manifest":sha(&report_path)?,
                "raw_ir":raw_ir.is_file().then(|| sha(&raw_ir)).transpose()?},
            "checkpoint_schema":cp["version"],"ir_schema":master.ir["schema_version"],
            "original_declarations":values(&cp["original_message_declarations"]).count(),
            "rejections":values(&cp["staging_rejections"]).collect::<Vec<_>>(),"scopes_by_status":statuses,
            "counts":report["counts"],"coverage":coverage,"shared_records":shared,
            "shared_attempts":{"document":attempts["document"],"wire:document":attempts["wire:document"]},
            "termination":completion["termination"],"formalization":completion["formalization"],
            "measured_stage_calls":completion["calls_by_stage"],"model":completion["model"],
            "receipt_usage":receipt_usage,"boundaries":boundaries,"owners":owners,"witness_sha256":evidence.hashes,
        }),
    )
}
