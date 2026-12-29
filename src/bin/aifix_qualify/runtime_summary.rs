// SPDX-License-Identifier: Apache-2.0

//! Summarize saved runtime ledgers without replaying or contacting a provider.

use super::{
    fixtures::{Result, read, write},
    loss_publish::select,
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

const COST_KEYS: [&str; 5] = [
    "prompt",
    "completion",
    "cached_prompt",
    "request_file_bytes",
    "reply_file_bytes",
];

fn count(row: &Value, key: &str) -> Result<u64> {
    row[key]
        .as_u64()
        .ok_or_else(|| format!("Missing or invalid count {key}").into())
}

fn add(target: &mut u64, value: u64) -> Result<()> {
    *target = target.checked_add(value).ok_or("Runtime total overflow")?;
    Ok(())
}

fn totals(runtime: &Value) -> Result<Value> {
    let recordings = runtime
        .as_object()
        .filter(|rows| !rows.is_empty())
        .ok_or("Expected recordings")?;
    let mut totals: BTreeMap<_, u64> = COST_KEYS.into_iter().map(|key| (key, 0)).collect();
    let (mut live, mut replayed, mut elapsed) = (0, 0, 0.0);
    for (name, row) in recordings {
        let mut run = || -> Result<(u64, u64, f64)> {
            let origins = (count(row, "live")?, count(row, "replayed")?);
            let calls = count(&row["totals"], "calls")?;
            if origins.0.checked_add(origins.1) != Some(calls)
                || count(&row["recorder"], "requests")? != calls
            {
                return Err("Recorded request and origin counts differ".into());
            }
            let seconds = row["recorder"]["elapsed_seconds"]
                .as_f64()
                .filter(|seconds| *seconds >= 0.0)
                .ok_or("Missing or negative recorder duration")?;
            for (&key, value) in &mut totals {
                add(value, count(&row["totals"], key)?)?;
            }
            Ok((origins.0, origins.1, seconds))
        };
        let (run_live, run_replayed, run_elapsed) =
            run().map_err(|error| format!("{name}: {error}"))?;
        add(&mut live, run_live)?;
        add(&mut replayed, run_replayed)?;
        elapsed += run_elapsed;
    }
    if !elapsed.is_finite() {
        return Err("Recorder duration overflow".into());
    }
    let mut summary = json!(totals);
    summary["recordings"] = json!(recordings.len());
    summary["live_requests"] = json!(live);
    summary["replayed_by_recorder"] = json!(replayed);
    summary["elapsed_seconds_in_recorders"] = json!(elapsed);
    Ok(summary)
}

fn diagnostics(manifest: &Value) -> Result<Value> {
    let completion = &manifest["completion"];
    let mut result = select(
        completion,
        &[
            "checkpointed_review_attempts_at_start",
            "checkpointed_attempts_by_status",
            "independent_audit_cache_hits",
        ],
    );
    for key in [
        "checkpointed_review_attempts_at_start",
        "checkpointed_attempts_by_status",
    ] {
        result[key] = completion[key].clone();
    }
    if completion.get("independent_audit_cache_hits").is_none() {
        result["independent_audit_cache_hits"] = json!({});
    }
    result["decisions_updated"] =
        json!(match completion.get("decisions_updated_this_invocation") {
            Some(decisions) => decisions
                .as_array()
                .ok_or("Expected an array of updated decisions")?
                .len(),
            None => 0,
        });
    let termination = &completion["termination"];
    result["completion_stop"] = completion["stop"].clone();
    result["termination"] = termination["classification"].clone();
    result["open_operative_requirements"] = termination["open_operative_requirements"].clone();
    result["property_dispositions"] = termination["property_dispositions"].clone();
    Ok(result)
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [runtime, root, output] = args else {
        return Err("Usage: loss-runtime-summary RUNTIME RUN_ROOT OUTPUT".into());
    };
    let runtime = read(Path::new(runtime))?;
    let totals = totals(&runtime)?;
    let mut reports = BTreeMap::new();
    for name in runtime
        .as_object()
        .ok_or("Expected runtime records")?
        .keys()
    {
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err("Invalid run name in runtime records".into());
        }
        let manifest = Path::new(root)
            .join(name)
            .join("document/generated/manifest.json");
        let value = match manifest.try_exists()? {
            true => read(&manifest)?,
            false => Value::Null,
        };
        reports.insert(name, diagnostics(&value)?);
    }
    write(
        Path::new(output),
        &json!({
            "recorder_totals": totals, "application_diagnostics_by_run": reports,
        }),
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/runtime_summary_test.rs"]
mod tests;
