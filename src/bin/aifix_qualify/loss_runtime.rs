// SPDX-License-Identifier: Apache-2.0
use super::{
    fixtures::{Result, read, write},
    ledger_receipts::Archive,
    loss_traffic::stage,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Default, Serialize)]
struct Cost {
    calls: usize,
    usage_receipts: usize,
    prompt: u64,
    completion: u64,
    cached_prompt: u64,
    request_file_bytes: u64,
    reply_file_bytes: u64,
}
impl Cost {
    fn add(&mut self, usage: &Value, request: u64, reply: u64) {
        self.calls += 1;
        self.usage_receipts += usize::from(usage["total_tokens"].is_u64());
        self.prompt += usage["prompt_tokens"].as_u64().unwrap_or(0);
        self.completion += usage["completion_tokens"].as_u64().unwrap_or(0);
        self.cached_prompt += usage["prompt_tokens_details"]["cached_tokens"]
            .as_u64()
            .unwrap_or(0);
        self.request_file_bytes += request;
        self.reply_file_bytes += reply;
    }
}
pub(super) fn execute(args: &[String]) -> Result<()> {
    let [out, runs @ ..] = args else {
        return Err("Usage: loss-runtime OUTPUT NAME=RUN...".into());
    };
    let mut results = BTreeMap::new();
    for spec in runs {
        let (name, dir) = spec.split_once('=').ok_or("Expected NAME=RUN")?;
        let root = Path::new(dir);
        let receipt_dir = root.join("receipts");
        let run = read(&root.join("results.json"))?;
        let traffic = Archive::load(&receipt_dir)?;
        if run["requests"].as_u64() != Some(traffic.turns.len() as u64) {
            return Err("Recorder count differs from archive".into());
        }
        let mut total = Cost::default();
        let mut stages = BTreeMap::<_, Cost>::new();
        let mut caps = BTreeMap::<_, usize>::new();
        let mut finishes = BTreeMap::<_, usize>::new();
        let mut request_ids = BTreeSet::new();
        for (n, t) in traffic.turns {
            let request = receipt_dir.join(format!("{n:05}.request.json"));
            let reply = receipt_dir.join(format!("{n:05}.reply.json"));
            let lens = (fs::metadata(&request)?.len(), fs::metadata(&reply)?.len());
            total.add(&t.usage, lens.0, lens.1);
            stages
                .entry(stage(&t.instruction))
                .or_default()
                .add(&t.usage, lens.0, lens.1);
            let req = read(&request)?;
            let res = read(&reply)?;
            let cap = req["max_tokens"]
                .as_u64()
                .or_else(|| req["max_completion_tokens"].as_u64());
            *caps
                .entry(cap.map_or("unset".into(), |n| n.to_string()))
                .or_default() += 1;
            *finishes
                .entry(
                    res["choices"][0]["finish_reason"]
                        .as_str()
                        .unwrap_or("unknown")
                        .to_owned(),
                )
                .or_default() += 1;
            request_ids.insert(t.request);
        }
        let origins = fs::read_to_string(root.join("call-origins.jsonl"))?;
        let mut replayed = 0;
        let mut live = 0;
        for l in origins.lines() {
            let v: Value = serde_json::from_str(l)?;
            if v.get("recorded_turn").is_none() {
                return Err("Missing origin discriminator".into());
            }
            if v["recorded_turn"].is_null() {
                live += 1;
            } else {
                replayed += 1;
            }
        }
        if replayed + live != total.calls {
            return Err("Origins differ from receipt count".into());
        }
        if results.insert(name,json!({"recorder":run,"totals":total,"by_stage":stages,"cap_histogram":caps,"finish_reasons":finishes,
            "exact_repeated_request_bodies":total.calls-request_ids.len(),"live":live,"replayed":replayed,"application_retries":null,"monetary_cost":null})).is_some(){return Err("Duplicate run name".into());}
    }
    write(Path::new(out), &json!(results))
}
