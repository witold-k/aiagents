// SPDX-License-Identifier: Apache-2.0

use super::fixtures::{Result, read};
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Default, Serialize)]
struct Counters {
    requests: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    usage_receipts: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    prompt_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    completion_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cached_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    no_completion: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    timed_receipts: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    model_ms: Option<f64>,
}

impl Counters {
    fn record(&mut self, response: &Value) -> Result<()> {
        self.requests += 1;
        if let Some(usage) = response["usage"].as_object() {
            *self.usage_receipts.get_or_insert(0) += 1;
            *self.prompt_tokens.get_or_insert(0) += usage
                .get("prompt_tokens")
                .and_then(Value::as_u64)
                .ok_or("Missing prompt token count")?;
            *self.completion_tokens.get_or_insert(0) += usage
                .get("completion_tokens")
                .and_then(Value::as_u64)
                .ok_or("Missing completion token count")?;
            *self.cached_tokens.get_or_insert(0) +=
                response["usage"]["prompt_tokens_details"]["cached_tokens"]
                    .as_u64()
                    .unwrap_or(0);
        }
        if response["choices"].as_array().is_none_or(Vec::is_empty) {
            *self.no_completion.get_or_insert(0) += 1;
        }
        let timing = &response["timings"];
        if let (Some(prompt), Some(prediction)) = (
            timing["prompt_ms"].as_f64(),
            timing["predicted_ms"].as_f64(),
        ) {
            *self.timed_receipts.get_or_insert(0) += 1;
            *self.model_ms.get_or_insert(0.0) += prompt + prediction;
        }
        Ok(())
    }
}

pub fn execute(args: &[String]) -> Result<()> {
    let (directory, range) = match args {
        [dir] => (dir, None),
        [dir, flag, first, last] if flag == "--turns" => {
            let first = first.parse::<u64>()?;
            let last = last.parse::<u64>()?;
            if first == 0 || last < first {
                return Err("--turns requires 1 <= FIRST <= LAST".into());
            }
            (dir, Some(first..=last))
        }
        _ => return Err("Usage: call-cost RECEIPTS [--turns FIRST LAST]".into()),
    };
    let directory = Path::new(directory);
    let mut paths = fs::read_dir(directory)?.collect::<std::io::Result<Vec<_>>>()?;
    paths.sort_by_key(fs::DirEntry::file_name);
    let mut totals = Counters::default();
    let mut families = BTreeMap::<String, Counters>::new();
    for path in paths {
        let name = path.file_name();
        let Some(turn) = name
            .to_str()
            .and_then(|name| name.strip_suffix(".request.json"))
        else {
            continue;
        };
        if let Some(range) = &range
            && !range.contains(&turn.parse::<u64>()?)
        {
            continue;
        }
        let request = read(&path.path())?;
        let instruction = request["messages"][0]["content"]
            .as_str()
            .and_then(|s| s.trim().lines().next())
            .ok_or("Missing request instruction")?;
        let family = instruction.chars().take(96).collect::<String>();
        let response = match fs::read(directory.join(format!("{turn}.reply.json"))) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Value::Null,
            Err(error) => return Err(error.into()),
        };
        families.entry(family).or_default().record(&response)?;
        totals.record(&response)?;
    }
    if totals.requests == 0
        || range.is_some_and(|range| totals.requests != range.end() - range.start() + 1)
    {
        return Err("Incomplete receipts for the requested interval".into());
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "totals": totals, "prompt_families": families,
        }))?
    );
    Ok(())
}
