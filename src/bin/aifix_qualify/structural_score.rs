// SPDX-License-Identifier: Apache-2.0

//! Score frozen properties after inference. The human grade concerns the
//! assertion. Checking occurrence identity and role uses the actual returns.
use super::fixtures::{Result, output_directory, read, sha, write};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Deserialize)]
struct Grade(String, Vec<usize>);

#[derive(Deserialize)]
struct Property(String, String, String, u64, Vec<u64>, Grade, Grade);

#[derive(Deserialize)]
struct Reference {
    rows: Vec<Property>,
}

fn member(span: &Value, occurrence: &Value) -> bool {
    let Some((a, b)) = span["start"].as_u64().zip(span["end"].as_u64()) else {
        return false;
    };
    let cell = &occurrence["span"];
    a < b
        && cell["start"].as_u64().is_some_and(|start| start <= a)
        && cell["end"].as_u64().is_some_and(|end| b <= end)
}

fn unique_role<'a>(finding: &'a Value, role: &str) -> Option<&'a Value> {
    match finding[role].as_array()?.as_slice() {
        [one] => Some(one),
        _ => None,
    }
}

/// Post-hoc attribution control. Change only a non-abstaining owner selection
/// when the input catalogue offers exactly one occurrence of one declaration.
fn sole_owner_control(case: &Value) -> Result<Value> {
    let names = case["archived_name_matches"]
        .as_object()
        .ok_or("Sole-owner control requires an archived catalogue trial")?;
    let mut control = case["control"].clone();
    if names.len() != 1 {
        return Ok(control);
    }
    let (id, origins) = names.iter().next().unwrap();
    let origins = origins.as_array().ok_or("Invalid declaration origins")?;
    if origins.len() != 1 {
        return Ok(control);
    }
    let mut matches = case["menu"]["occurrences"]
        .as_array()
        .ok_or("Missing source occurrences")?
        .iter()
        .filter(|item| item["id"] == id.as_str());
    let cell = matches
        .next()
        .filter(|_| matches.next().is_none())
        .ok_or("Sole owner must identify exactly one offered occurrence")?;
    if !member(&cell["span"], cell) {
        return Err("Invalid sole-owner span".into());
    }
    for finding in control["findings"]
        .as_array_mut()
        .ok_or("Missing control findings")?
    {
        if finding["status"] == "supported" && unique_role(finding, "owner").is_some() {
            finding["owner"] = json!([cell["span"]]);
        }
    }
    Ok(control)
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [reference, output, reports @ ..] = args else {
        return Err(
            "Usage: structural-score GRADES OUTPUT BINDING_RESULT... [--sole-owner-control]".into(),
        );
    };
    let simulate = reports.last().is_some_and(|s| s == "--sole-owner-control");
    let reports = &reports[..reports.len() - usize::from(simulate)];
    let rubric: Reference = serde_json::from_value(read(Path::new(reference))?)?;
    let mut windows = BTreeMap::new();
    let mut totals = BTreeMap::<String, BTreeMap<String, usize>>::new();
    let mut inputs = BTreeMap::new();
    for file in reports {
        let report = read(Path::new(file))?;
        let source = report["source_sha256"]
            .as_str()
            .ok_or("Missing source digest")?;
        inputs.insert(source.to_owned(), sha(Path::new(file))?);
        for case in report["cases"].as_array().ok_or("Missing cases")? {
            if !case["question"].is_null() {
                continue;
            }
            let id = case["id"].as_str().ok_or("Missing window ID")?.to_owned();
            let mut case = case.clone();
            if simulate {
                case["sole_owner_control"] = sole_owner_control(&case)?;
            }
            let arms = ["control", "candidate"]
                .into_iter()
                .chain(simulate.then_some("sole_owner_control"));
            for arm in arms {
                let findings = case[arm]["findings"]
                    .as_array()
                    .ok_or("Missing blind findings")?;
                *totals
                    .entry(arm.into())
                    .or_default()
                    .entry("all_emitted_findings".into())
                    .or_default() += findings.len();
            }
            if windows.insert(id, case).is_some() {
                return Err("Repeated blind window".into());
            }
        }
    }
    let mut details = BTreeMap::new();
    let mut raw_findings = BTreeMap::<&str, BTreeSet<(String, usize)>>::new();
    let mut grounded_findings = raw_findings.clone();
    for Property(id, key, polarity, owner, witnesses, quote, menu) in rubric.rows {
        let case = windows.get(&id).ok_or("Reference window missing")?;
        let cells = case["menu"]["occurrences"]
            .as_array()
            .ok_or("Missing menu")?;
        let cell = |start: u64| cells.iter().find(|c| c["span"]["start"] == start);
        let retrieved = cell(owner).is_some()
            && !witnesses.is_empty()
            && witnesses.iter().all(|n| cell(*n).is_some());
        if !matches!(polarity.as_str(), "positive" | "negative") {
            return Err("Invalid reference polarity".into());
        }
        let mut row = json!({"window":id,"polarity":polarity,"owner":owner,"witnesses":witnesses,"retrieved":retrieved});
        let arms = [("control", &quote), ("candidate", &menu)]
            .into_iter()
            .chain(simulate.then_some(("sole_owner_control", &quote)));
        for (arm, Grade(grade, indexes)) in arms {
            if !matches!(grade.as_str(), "correct" | "partial" | "wrong" | "missing")
                || (grade == "missing") != indexes.is_empty()
            {
                return Err(format!("Invalid grade or finding indexes for {key}").into());
            }
            let mut owners = false;
            let mut returned = BTreeSet::new();
            let mut attached = BTreeSet::new();
            let mut contributing = BTreeSet::new();
            for index in indexes {
                let finding = case[arm]["findings"]
                    .get(*index)
                    .ok_or("Finding index out of range")?;
                let right_owner = unique_role(finding, "owner")
                    .zip(cell(owner))
                    .is_some_and(|(span, cell)| member(span, cell));
                owners |= right_owner;
                for &w in &witnesses {
                    if ["witness", "qualifier"]
                        .iter()
                        .filter_map(|role| unique_role(finding, role))
                        .any(|span| cell(w).is_some_and(|c| member(span, c)))
                    {
                        returned.insert(w);
                        if right_owner {
                            attached.insert(w);
                            contributing.insert(*index);
                        }
                    }
                }
            }
            let all = retrieved && witnesses.iter().all(|n| returned.contains(n));
            let grounded =
                grade == "correct" && retrieved && witnesses.iter().all(|n| attached.contains(n));
            let totals = totals.entry(arm.into()).or_default();
            let mut count = |field: &str, yes: bool| {
                *totals.entry(format!("{polarity}_{field}")).or_default() += usize::from(yes)
            };
            count("denominator", true);
            count("retrieved", retrieved);
            count(grade, true);
            count("owner_returned", owners);
            count("witnesses_returned", all);
            count("grounded", grounded);
            if polarity == "positive" {
                if grade == "correct" {
                    raw_findings
                        .entry(arm)
                        .or_default()
                        .extend(indexes.iter().map(|&i| (id.clone(), i)));
                }
                if grounded {
                    grounded_findings
                        .entry(arm)
                        .or_default()
                        .extend(contributing.into_iter().map(|i| (id.clone(), i)));
                }
            }
            row[arm] = json!({"raw":grade,"indexes":indexes,"owner":owners,"all_witnesses":all,"grounded":grounded});
        }
        if details.insert(key, row).is_some() {
            return Err("Duplicate reference property".into());
        }
    }
    for (arm, counts) in &mut totals {
        counts.insert(
            "distinct_findings_with_raw_positive_match".into(),
            raw_findings.get(arm.as_str()).map_or(0, BTreeSet::len),
        );
        counts.insert(
            "distinct_findings_with_grounded_positive_match".into(),
            grounded_findings.get(arm.as_str()).map_or(0, BTreeSet::len),
        );
    }
    let output = output_directory(Path::new(output))?;
    write(
        &output.join("scores.json"),
        &json!({"grade_sha256":sha(Path::new(reference))?,"input_reports":inputs,"totals":totals,"properties":details}),
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/structural_score_test.rs"]
mod tests;
