// SPDX-License-Identifier: Apache-2.0

use super::{
    fixtures::{Result, checkpoint_prefix, document, read, write},
    ledger_receipts::{Archive, align, cost},
    metrics::{entries, integer, load_master, request_overlap, sha_bytes, text, usage, values},
};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const STAGES: [&str; 10] = [
    "inventory",
    "proposal_context",
    "raw_proposal",
    "parsed_proposal",
    "review_context",
    "independent_review",
    "admission",
    "semantic_ir",
    "json_master",
    "executable",
];

fn passed(state: &Value) -> bool {
    matches!(state.as_str(), Some("retained" | "alternate"))
}

fn loss(state: &Value) -> bool {
    matches!(state.as_str(), Some("lost" | "divergent"))
}

fn span(value: &Value) -> Result<(usize, usize)> {
    if value.is_array() {
        Ok((
            integer(&value[0])?.try_into()?,
            integer(&value[1])?.try_into()?,
        ))
    } else {
        Ok((
            integer(&value["start"])?.try_into()?,
            integer(&value["end"])?.try_into()?,
        ))
    }
}

fn object(value: &Value) -> Result<&Map<String, Value>> {
    value
        .as_object()
        .ok_or_else(|| "Expected an object in the loss ledger".into())
}

fn property_key(row: &Value) -> Result<String> {
    let key = row["key"]
        .as_array()
        .filter(|key| key.len() == 5)
        .ok_or("Expected five property key components")?;
    Ok(serde_json::to_string(key)?)
}

fn observation(
    specification: &Value,
    archive: &Archive,
    witnesses: &Value,
    calls: &mut BTreeMap<u64, Value>,
    mapping: &BTreeMap<u64, u64>,
) -> Result<Value> {
    let mut result = if specification.is_null() {
        json!({"state":"unknown"})
    } else {
        specification.clone()
    };
    let allowed = [
        "retained",
        "alternate",
        "correct_rejection",
        "unresolved",
        "lost",
        "divergent",
        "unknown",
        "not_applicable",
    ];
    if !allowed.contains(&text(&result["state"])?) {
        return Err("Invalid stage state".into());
    }
    let mut numbers: Vec<_> = values(&result["turns"])
        .map(integer)
        .collect::<Result<_>>()?;
    if !mapping.is_empty() && !numbers.is_empty() {
        result["reference_turns"] = json!(numbers);
        numbers = numbers
            .iter()
            .map(|number| mapping.get(number).copied().ok_or("Unmapped cited turn"))
            .collect::<std::result::Result<_, _>>()?;
    }
    result["turns"] = json!(numbers);
    for &number in &numbers {
        calls.insert(number, archive.turn(number)?.report(number));
    }
    if let Some(checks) = result.as_object_mut().unwrap().remove("witnesses") {
        let indexes: Vec<_> = values(&checks)
            .map(|id| Ok(usize::try_from(integer(id)?)?))
            .collect::<Result<_>>()?;
        let mut coverage = BTreeMap::new();
        let mut complete = false;
        for &number in &numbers {
            let turn = archive.turn(number)?;
            let mut covered = Vec::new();
            for &index in &indexes {
                let quote = text(&witnesses[index]["quote"])?;
                if turn.passages.iter().any(|excerpt| excerpt.contains(quote)) {
                    covered.push(index);
                }
            }
            complete |= covered.len() == indexes.len();
            coverage.insert(number.to_string(), covered);
        }
        if complete != passed(&result["state"]) {
            return Err("Cited request does not reconcile with witness coverage".into());
        }
        result["required_witnesses"] = checks;
        result["context_coverage"] = json!(coverage);
    }
    if let Some(needle) = result.get("reply_contains") {
        let needle = text(needle)?;
        if !numbers.iter().any(|number| {
            archive
                .turn(*number)
                .is_ok_and(|turn| turn.reply.contains(needle))
        }) {
            return Err("Recorded reply does not contain its required text".into());
        }
    }
    Ok(result)
}

fn disposition(stages: &Value) -> Value {
    let first = STAGES
        .into_iter()
        .find(|stage| loss(&stages[*stage]["state"]));
    let last = &stages["json_master"]["state"];
    json!({
        "first_loss":first,"first_loss_reason":first.map(|stage| &stages[stage]["reason"]),
        "final":if first.is_some() && passed(last) { json!("recovered") } else { last.clone() },
    })
}

fn checkpoint_review(stage: &mut Value, archive: &Archive, attempts: &Value) -> Result<()> {
    let target = stage
        .as_object_mut()
        .unwrap()
        .remove("completion_target")
        .ok_or("Missing completion target")?;
    let Some(attempt) = attempts.get(text(&target)?) else {
        return Ok(());
    };
    let replies: Vec<Value> = values(&stage["turns"])
        .map(|number| {
            Ok(serde_json::from_str(&archive.turn(integer(number)?)?.reply).unwrap_or(Value::Null))
        })
        .collect::<Result<_>>()?;
    let outcome = &attempt["outcome"];
    stage["actual"] = json!({"target":target,"replies":replies,"outcome":outcome});
    if outcome["status"] == "admitted" && replies.last() == Some(&json!({"entailed":true})) {
        stage["state"] = json!("retained");
        stage.as_object_mut().unwrap().remove("reason");
    } else if outcome["reason"] == "independent_payload_review_rejected"
        && replies.last() == Some(&json!({"entailed":false}))
    {
        stage["state"] = json!("lost");
    }
    Ok(())
}

fn summarize(rows: &[Value]) -> Result<Value> {
    let mut keys = BTreeSet::new();
    let mut states = BTreeMap::<&str, BTreeMap<&str, usize>>::new();
    let mut first = BTreeMap::new();
    let mut reasons = BTreeMap::new();
    let mut finals = BTreeMap::new();
    for row in rows {
        if !keys.insert(property_key(row)?) {
            return Err("Duplicate semantic property key".into());
        }
        for stage in STAGES {
            *states
                .entry(stage)
                .or_default()
                .entry(text(&row["stages"][stage]["state"])?)
                .or_default() += 1;
        }
        if let Some(value) = row["first_loss"].as_str() {
            *first.entry(value).or_insert(0) += 1;
        }
        if let Some(value) = row["first_loss_reason"].as_str() {
            *reasons.entry(value).or_insert(0) += 1;
        }
        *finals.entry(text(&row["final"])?).or_insert(0) += 1;
    }
    Ok(
        json!({"properties":rows.len(),"states_by_stage":states,"first_losses":first,"first_loss_reasons":reasons,"final":finals}),
    )
}

fn compare_ledgers(previous: &Value, current: &Value) -> Result<Value> {
    if previous["source_sha256"] != current["source_sha256"] {
        return Err("Loss ledgers use different source bytes".into());
    }
    let old: BTreeMap<_, _> = values(&previous["properties"])
        .map(|row| Ok((property_key(row)?, row)))
        .collect::<Result<_>>()?;
    let new: BTreeMap<_, _> = values(&current["properties"])
        .map(|row| Ok((property_key(row)?, row)))
        .collect::<Result<_>>()?;
    if old.len() != new.len()
        || old.iter().any(|(key, row)| {
            new.get(key)
                .is_none_or(|other| other["expected"] != row["expected"])
        })
    {
        return Err("Loss ledgers use different property references".into());
    }
    let mut changes = Vec::new();
    for row in values(&previous["properties"]) {
        let other = new[&property_key(row)?];
        if row["witnesses"] != other["witnesses"] {
            return Err(format!("Loss ledgers use different witnesses for {}", row["key"]).into());
        }
        let mut states = Map::new();
        let mut records = Map::new();
        for stage in STAGES {
            let before = &row["stages"][stage];
            let after = &other["stages"][stage];
            if before["state"] != after["state"] {
                states.insert(stage.into(), json!([before["state"], after["state"]]));
            }
            let mut properties = Map::new();
            for property in [
                "actual",
                "finding",
                "evidence",
                "requires",
                "scope_status",
                "scope_ready",
            ] {
                let normalize = |value: &Value| {
                    if matches!(property, "evidence" | "requires") && value.is_array() {
                        let mut items: Vec<_> = values(value).cloned().collect();
                        items.sort_by_key(Value::to_string);
                        items.dedup();
                        json!(items)
                    } else {
                        value.clone()
                    }
                };
                let left = normalize(&before[property]);
                let right = normalize(&after[property]);
                if left != right {
                    properties.insert(property.into(), json!([left, right]));
                }
            }
            if !properties.is_empty() {
                records.insert(stage.into(), json!(properties));
            }
        }
        if !states.is_empty() || !records.is_empty() {
            changes.push(
                json!({"key":row["key"],"stage_changes":states,"record_changes":records,
                "previous_final":row["final"],"final":other["final"]}),
            );
        }
    }
    Ok(json!(changes))
}

pub(super) fn linked_record<'a>(
    ir: &'a Value,
    component: &Value,
    record_id: &str,
    source: &str,
) -> Result<&'a Value> {
    let record = ir["message_semantics"]
        .get(record_id)
        .ok_or("Missing semantic record")?;
    if *record != component["message_semantics"][record_id] {
        return Err(format!("Record {record_id} differs between the master and component").into());
    }
    for graph in [&ir["graph"], &component["graph"]] {
        let nodes: BTreeMap<_, _> = values(&graph["nodes"])
            .map(|node| Ok((text(&node["id"])?, node)))
            .collect::<Result<_>>()?;
        for evidence in values(&record["evidence"]) {
            let evidence = text(evidence)?;
            let node = nodes
                .get(evidence)
                .ok_or_else(|| format!("Missing evidence {evidence}"))?;
            let (start, end) = span(&node["span"])?;
            if node["kind"] != "evidence"
                || evidence != format!("evidence:{start}:{end}")
                || start >= end
                || source.get(start..end) != Some(text(&node["quote"])?)
            {
                return Err(format!("Invalid original bytes for witness {evidence}").into());
            }
        }
    }
    Ok(record)
}

struct Run {
    source: String,
    master: Value,
    ir: Value,
    audit: Value,
    plan: Value,
    report: Value,
    checkpoint: Value,
    master_dir: std::path::PathBuf,
}

impl Run {
    fn load(reference: &Value, run: &Path) -> Result<Self> {
        let document_dir = run.join("document");
        let markdown = document(&document_dir)?;
        let mut masters = Vec::new();
        for entry in fs::read_dir(&document_dir)? {
            let entry = entry?;
            if entry
                .path()
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with("-json-ir"))
                && entry.path().join("manifest.json").is_file()
            {
                masters.push(entry.path().canonicalize()?);
            }
        }
        let [master_dir] = masters.as_slice() else {
            return Err("Expected exactly one saved master".into());
        };
        let master = read(&master_dir.join("manifest.json"))?;
        let data = load_master(master_dir)?;
        if fs::read(&markdown)? != data.source.as_bytes()
            || sha_bytes(data.source.as_bytes())? != text(&reference["source_sha256"])?
        {
            return Err(
                "Reference and publication do not identify the original source bytes".into(),
            );
        }
        let audit = read(&run.join("audit.json.semantic-ir.json"))?;
        let plan = read(&run.join("audit.json.source-plan.json"))?;
        let report = read(&document_dir.join("generated/manifest.json"))?;
        let source = &report["source_fingerprint"];
        if *source != plan["document"]["source_fingerprint"]
            || *source != data.ir["document"]["source_fingerprint"]
        {
            return Err(
                "Generation report, plan and master refer to different source bytes".into(),
            );
        }
        let checkpoint =
            read(&markdown.with_file_name(format!("{}.json", checkpoint_prefix(&markdown)?)))?;
        Ok(Self {
            source: data.source,
            ir: data.ir,
            master,
            audit,
            plan,
            report,
            checkpoint,
            master_dir: master_dir.clone(),
        })
    }

    fn component(&self, entity: &Value) -> Result<Value> {
        let entity = text(entity)?;
        let path = self
            .master_dir
            .join(text(&self.master["messages"][entity])?)
            .canonicalize()?;
        if !path.starts_with(&self.master_dir) {
            return Err("Message component escapes its master".into());
        }
        read(&path)
    }

    fn witness_coverage(&self, witness: &Value) -> Result<Value> {
        let (start, end) = span(&witness["span"])?;
        if start >= end || self.source.get(start..end) != Some(text(&witness["quote"])?) {
            return Err("Reference witness does not match the original source".into());
        }
        let mut enclosing = BTreeSet::new();
        for row in values(&self.plan["source_occurrences"]) {
            let source = &row["source"];
            for region in std::iter::once(&source["region"]).chain(values(&source["continuation"]))
            {
                let (left, right) = span(region)?;
                if left <= start && end <= right {
                    enclosing.insert(integer(&source["span"]["start"])?);
                }
            }
        }
        let mut evidence = BTreeSet::new();
        for node in values(&self.audit["graph"]["nodes"]).filter(|node| node["kind"] == "evidence")
        {
            let (left, right) = span(&node["span"])?;
            if left <= start && end <= right {
                evidence.insert(text(&node["id"])?);
            }
        }
        let citations = entries(&self.ir["message_semantics"])
            .filter(|(_, r)| {
                values(&r["evidence"])
                    .filter_map(Value::as_str)
                    .any(|id| evidence.contains(id))
            })
            .count();
        Ok(
            json!({"source_plan_covering_occurrences":enclosing,"enclosing_graph_evidence":evidence,"ir_record_citations":citations}),
        )
    }

    fn attach_publication(&self, property: &Value, stages: &mut Value) -> Result<()> {
        let entity = &property["entity"];
        if let Some(id) = property["record"].as_str() {
            let record = self.ir["message_semantics"].get(id);
            if let Some(record) = record {
                let alternate = property.get("published_fact");
                let published =
                    record["finding"]["fact"] == *alternate.unwrap_or(&property["expected"]);
                if published {
                    let component = self.component(entity)?;
                    linked_record(&self.ir, &component, id, &self.source)?;
                    let refs = values(&record["evidence"])
                        .map(|reference| {
                            let fields: Vec<_> = text(reference)?.split(':').collect();
                            let ["evidence", left, right] = fields.as_slice() else {
                                return Err("Invalid evidence key".into());
                            };
                            Ok((left.parse::<usize>()?, right.parse::<usize>()?))
                        })
                        .collect::<Result<Vec<_>>>()?;
                    for index in values(&property["published_witnesses"]) {
                        let index = usize::try_from(integer(index)?)?;
                        let (start, end) = span(&property["witnesses"][index]["span"])?;
                        if !refs
                            .iter()
                            .any(|&(left, right)| left <= start && start < end && end <= right)
                        {
                            return Err(
                                format!("Published record {id} lost a required witness").into()
                            );
                        }
                    }
                    if *record != self.audit["message_semantics"][id] {
                        return Err(format!("Audit record differs: {id}").into());
                    }
                    let matched: Vec<_> =
                        entries(&self.checkpoint["message_formalization_reviews"])
                            .filter_map(|(key, review)| {
                                (review["records"].get(id) == Some(record)).then_some(key)
                            })
                            .collect();
                    let admitted = if !matched.is_empty() {
                        "retained"
                    } else if record["finding"]["status"] == "structural" {
                        "alternate"
                    } else {
                        "unknown"
                    };
                    stages["admission"] = json!({"state":admitted,"checkpoint_reviews":matched});
                }
                let state = if !published {
                    "divergent"
                } else if alternate.is_some() {
                    "alternate"
                } else {
                    "retained"
                };
                for stage in ["semantic_ir", "json_master"] {
                    stages[stage] = json!({"state":state,"record":id,"finding":record["finding"],"evidence":record["evidence"],"requires":record["requires"]});
                }
            } else {
                for stage in ["semantic_ir", "json_master"] {
                    stages[stage]["record_absent"] = json!(id);
                }
            }
        }
        if let Some(entity_id) = entity.as_str() {
            if let Some(id) = stages["json_master"]["record"].as_str() {
                let component = self.component(entity)?;
                let record = linked_record(&self.ir, &component, id, &self.source)?;
                stages["json_master"]["finding"] = record["finding"].clone();
                stages["json_master"]["evidence"] = record["evidence"].clone();
            }
            let name = if property["key"][1] == "outgoing" {
                "payload"
            } else {
                "response_payload"
            };
            let scope = &self.report["messages"][entity_id]["scopes"][name];
            for (key, source) in [
                ("scope_status", "status"),
                ("scope_ready", "ready"),
                ("scope_blockers", "blockers"),
            ] {
                stages["executable"][key] = scope[source].clone();
            }
        }
        Ok(())
    }

    fn observe_property(
        &self,
        property: &Value,
        archive: &Archive,
        mapping: &BTreeMap<u64, u64>,
        calls: &mut BTreeMap<u64, Value>,
    ) -> Result<Value> {
        property_key(property)?;
        let witnesses = &property["witnesses"];
        let coverage = values(witnesses)
            .map(|witness| self.witness_coverage(witness))
            .collect::<Result<Vec<_>>>()?;
        let mut observed = Map::new();
        for stage in STAGES {
            observed.insert(
                stage.into(),
                observation(
                    &property["stages"][stage],
                    archive,
                    witnesses,
                    calls,
                    mapping,
                )?,
            );
        }
        let mut stages = Value::Object(observed);
        if stages["independent_review"]
            .get("completion_target")
            .is_some()
        {
            checkpoint_review(
                &mut stages["independent_review"],
                archive,
                &self.checkpoint["message_completion_attempts"],
            )?;
        }
        let name = &property["key"][0];
        let offset = &property["key"][2];
        if let Some(entity) = property["entity"].as_str()
            && !values(&self.report["messages"][entity]["names"]).any(|value| value == name)
        {
            return Err(format!(
                "Property {} has the wrong published identity",
                property["key"]
            )
            .into());
        }
        let matches: Vec<_> = values(&self.plan["source_occurrences"])
            .map(|row| &row["source"])
            .filter(|source| &source["token"] == name && &source["span"]["start"] == offset)
            .collect();
        stages["inventory"]["source_plan_occurrences"] = json!(matches);
        stages["inventory"]["witness_coverage"] = json!(coverage);
        for id in values(&property["candidates"]) {
            let matches: Vec<_> = values(&self.checkpoint["candidates"])
                .filter(|row| &row["id"] == id)
                .collect();
            let [candidate] = matches.as_slice() else {
                return Err(format!("Expected one staged candidate {id}").into());
            };
            stages["parsed_proposal"]["staged_facts"][text(id)?] = candidate["facts"].clone();
        }
        self.attach_publication(property, &mut stages)?;
        let status = disposition(&stages);
        let mut row = object(property)?.clone();
        row.remove("candidates");
        row.insert("stages".into(), stages);
        row.extend(object(&status)?.clone());
        Ok(Value::Object(row))
    }
}

fn build_ledger(
    reference: &Value,
    run: &Run,
    archive: &Archive,
    before: Option<&Archive>,
) -> Result<Value> {
    let cited: BTreeSet<_> = values(&reference["properties"])
        .flat_map(|property| entries(&property["stages"]))
        .flat_map(|(_, stage)| values(&stage["turns"]))
        .map(integer)
        .collect::<Result<_>>()?;
    let mapping = before
        .map(|before| align(before, archive, &cited))
        .transpose()?
        .unwrap_or_default();
    let mut calls = BTreeMap::new();
    let rows = values(&reference["properties"])
        .map(|property| run.observe_property(property, archive, &mapping, &mut calls))
        .collect::<Result<Vec<_>>>()?;
    let first = *archive.turns.keys().next().ok_or("Empty archive")?;
    let last = *archive.turns.keys().next_back().ok_or("Empty archive")?;
    if last - first + 1 != archive.turns.len() as u64 {
        return Err("Missing turns in the measured archive".into());
    }
    let owners: BTreeSet<_> = rows
        .iter()
        .filter_map(|row| row["entity"].as_str())
        .collect();
    let mut witnesses = BTreeSet::new();
    for witness in rows.iter().flat_map(|row| values(&row["witnesses"])) {
        witnesses.insert(span(&witness["span"])?);
    }
    let mut operative = BTreeMap::new();
    for direction in ["outgoing", "response"] {
        operative.insert(
            direction,
            entries(&run.report["messages"])
                .filter(|(_, row)| row["operative"][direction] == true)
                .count(),
        );
    }
    Ok(json!({
        "source_sha256":reference["source_sha256"],"reference_scope":reference["reference_scope"],
        "source_plan_occurrences":values(&run.plan["source_occurrences"]).count(),
        "inspected_projected_owners":owners.len(),"projected_owners":object(&run.report["messages"])?.len(),
        "operative_owners_by_direction":operative,"distinct_inspected_witnesses":witnesses.len(),
        "counts":run.report["counts"],"summary":summarize(&rows)?,
        "recorded_usage":usage(&archive.path,first..=last)?,"recorded_usage_by_prompt_class":cost(archive),
        "model":archive.turns.values().map(|row| row.model.as_str()).collect::<BTreeSet<_>>(),
        "exact_duplicate_request_bodies":request_overlap(&archive.path,first..=last,first..=last)?["duplicates_within_current_run"],
        "cited_turns":calls,"properties":rows,
    }))
}

pub fn execute(args: &[String]) -> Result<()> {
    let [reference, run, receipts, output, options @ ..] = args else {
        return Err("Usage: loss-ledger REFERENCE RUN RECEIPTS OUTPUT [--previous LEDGER] [--reference-receipts DIR]".into());
    };
    let mut previous = None;
    let mut reference_receipts = None;
    for pair in options.chunks(2) {
        match pair {
            [flag, value] if flag == "--previous" => previous = Some(Path::new(value)),
            [flag, value] if flag == "--reference-receipts" => {
                reference_receipts = Some(Path::new(value))
            }
            _ => return Err(format!("Invalid ledger options: {pair:?}").into()),
        }
    }
    let reference = read(Path::new(reference))?;
    let run = Run::load(&reference, Path::new(run))?;
    let measured = Archive::load(Path::new(receipts))?;
    let original = reference_receipts.map(Archive::load).transpose()?;
    let mut result = build_ledger(&reference, &run, &measured, original.as_ref())?;
    if let Some(previous) = previous {
        result["changes_from_previous"] = compare_ledgers(&read(previous)?, &result)?;
    }
    write(Path::new(output), &result)
}

#[cfg(test)]
#[path = "../../../tests/qualification/ledger_test.rs"]
mod tests;
