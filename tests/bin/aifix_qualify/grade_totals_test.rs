// SPDX-License-Identifier: Apache-2.0
use super::*;

#[test]
fn owner_branches_keep_competing_and_uncontested_outcomes_separate() {
    let prop = |branch: &str| json!({"owner":"READ","branch":branch,"binding":"limit","property":"binding","expected":"present","witnesses":[[15,20]],"direction":"sender"});
    let reference:Reference=serde_json::from_value(json!({"source_sha256":"source","source_bytes":20,
        "candidates":[],"properties":[prop("slow"),prop("fast")],"section_bytes":[],"physical_counts":{},"witness_union":[],"branch_occurrences":[]})).unwrap();
    let mut history = json!({"source_sha256":"source","outcomes":{"retained in typed master":1,"retained with competing typed value":1},"properties":[
        {"property":0,"outcome":"retained in typed master","component_equal":true,"master":{"supported":["record"]}},
        {"property":1,"outcome":"retained with competing typed value"}]});
    let report = totals(&reference, &history).unwrap();
    let branches = report["owner_branches"].as_array().unwrap();
    assert_eq!(branches.len(), 2);
    assert_eq!(branches[0]["branch"], "fast");
    assert_eq!(branches[0]["uncontested"], 0);
    assert_eq!(branches[1]["uncontested"], 1);
    history["properties"][0]["component_equal"] = json!(false);
    assert!(totals(&reference, &history).is_err());
}
