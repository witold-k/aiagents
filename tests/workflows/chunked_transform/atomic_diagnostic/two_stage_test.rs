// SPDX-License-Identifier: Apache-2.0

use aiagents::workflows::chunked_transform::atomic_diagnostic::{
    Layout, Region, citation_bridges, plan, two_stage,
};
use aiagents::workflows::chunked_transform::evidence_segments;
use serde_json::{Value, json};

#[test]
fn interpretation_binds_utf8_exact_occurrences_without_choosing_an_owner() {
    let source = "Read-only α.\n\nThe valve reads α. aaa.\n";
    let start = source.find("The valve").unwrap();
    let region = Region {
        source: start..source.len(),
        context: std::iter::once(0..start).collect(),
    };
    let request = two_stage::interpretation_request(source, &region, "fixture", (1, 200));
    let input: Value =
        serde_json::from_str(request["messages"][1]["content"].as_str().unwrap()).unwrap();
    assert_eq!(input["SOURCE"], &source[start..]);
    assert_eq!(input["READ_ONLY_CONTEXT"][0], &source[..start]);
    assert!(input.get("segment_id").is_none());
    let reply = json!({"facts": [
        {"statement": "The valve reads α.", "quotes": ["reads α"]},
        {"statement": "The owner is uncertain.", "quotes": ["aa", "Read-only α", ""]},
        {"statement": "Claim with invented offsets", "quotes": ["reads α"], "segment_id": "S9000"}
    ]});
    let bound = two_stage::bind(source, &region, &[], &reply.to_string()).unwrap();
    let observed = serde_json::to_value(&bound).unwrap();
    assert_eq!(
        observed["locator_origin"],
        "deterministic_exact_original_source"
    );
    let entries = observed["entries"].as_array().unwrap();
    let span = source.find("reads α").unwrap();
    assert_eq!(
        entries[0]["locations"][0]["span"],
        json!({"start": span, "end": span + "reads α".len()})
    );
    assert_eq!(entries[1]["locations"][0]["status"], "ambiguous");
    assert_eq!(
        entries[1]["locations"][0]["spans"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(entries[1]["locations"][1]["status"], "missing");
    assert_eq!(entries[1]["locations"][2]["status"], "missing");
    assert!(entries[2]["error"].as_str().unwrap().contains("segment_id"));
    let review = bound.review_request("fixture", (1, 200), true).unwrap();
    let input: Value =
        serde_json::from_str(review["messages"][1]["content"].as_str().unwrap()).unwrap();
    assert_eq!(input["proposals"].as_array().unwrap().len(), 1);
    assert_eq!(
        input["proposals"][0]["statement"],
        reply["facts"][0]["statement"]
    );
}

#[test]
fn review_stages_original_claim_and_keeps_scope_and_evidence_gates() {
    let source = "Controller sends Valve.Open.\nValve.Open requires pressure when the reservoir is warm.\nValve.open is a historical spelling.\n";
    let region = Region {
        source: 0..source.len(),
        context: vec![],
    };
    let reply = json!({"facts": [
        {"statement": "Valve.Open requires pressure when the reservoir is warm.",
         "quotes": ["Valve.Open requires pressure when the reservoir is warm."]},
        {"statement": "Valve.Open only accepts unqualified pressure.",
         "quotes": ["requires pressure when the reservoir is warm"]},
        {"statement": "Valve.Open uses pascals.",
         "quotes": ["requires pressure"]}
    ]});
    let bound = two_stage::bind(source, &region, &[], &reply.to_string()).unwrap();
    let mut support = json!({"entry":0,"verdict":"supported","reason":"The operative clause states the conditional pressure requirement.",
        "scope":"entity","owner":"Valve.Open","owner_quote":"Controller sends Valve.Open.",
        "property":"field.presence","value":"required","condition":"reservoir is warm",
        "direction":"controller outgoing","modality":"required"});
    let review = json!({"facts": [
        support,
        {"entry":1,"verdict":"contradicted","reason":"The warm condition is explicit."},
        {"entry":2,"verdict":"insufficient","reason":"No pressure unit is stated."},
        {"entry":112,"verdict":"supported","reason":"Not an input entry."}
    ]});
    let staged = bound.stage_review(&review.to_string()).unwrap();
    assert_eq!(
        staged[0]["staging"][0]["status"],
        "witnessed_with_entity_locator"
    );
    assert_eq!(
        staged[0]["staging"][0]["proposed_assertion"]["statement"],
        reply["facts"][0]["statement"]
    );
    assert_eq!(staged[0]["staging"][0]["condition"], "reservoir is warm");
    assert_eq!(staged[1]["status"], "contradicted");
    assert_eq!(staged[2]["status"], "insufficient");
    assert_eq!(staged[3]["status"], "unrequested_review");
    support["owner"] = json!("Valve.open");
    let wrong_owner = bound
        .stage_review(&json!({"facts":[support]}).to_string())
        .unwrap();
    assert_eq!(wrong_owner[0]["status"], "unresolved_formalization");
    assert_eq!(wrong_owner[1]["status"], "missing_review");
    let duplicate = bound
        .stage_review(&json!({"facts":[support, support]}).to_string())
        .unwrap();
    assert_eq!(duplicate[0]["status"], "duplicate_review");
    assert!(bound.stage_review(r#"{"facts":["#).is_err());
    assert!(two_stage::bind(source, &region, &[], r#"{"facts":["#).is_err());
}

#[test]
fn cross_fragment_witness_needs_authorized_adjacent_bridge() {
    // The source map splits long lines, but a unique substring across the
    // split can retain its original offset in an authorized adjacent span.
    let source = format!("{} clause ends exactly here.\n", "prefix ".repeat(120));
    let mut seed = 173_u64;
    let source: String = source
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphabetic() {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                (b'a' + (seed >> 32) as u8 % 26) as char
            } else {
                ch
            }
        })
        .collect();
    let region = Region {
        source: 0..source.len(),
        context: vec![],
    };
    let plan = plan(&source, 4096, Layout::Blocks).unwrap();
    let bridges = citation_bridges(&source, &plan, &region);
    assert!(!bridges.is_empty());
    let split = evidence_segments(&source)[1].byte_offset;
    let quote = &source[split - 10..split + 10];
    let reply =
        json!({"facts": [{"statement": "An interpretation.", "quotes": [quote]}]}).to_string();
    let no_bridge =
        serde_json::to_value(two_stage::bind(&source, &region, &[], &reply).unwrap()).unwrap();
    let authorized =
        serde_json::to_value(two_stage::bind(&source, &region, &bridges, &reply).unwrap()).unwrap();
    assert_eq!(
        no_bridge["entries"][0]["locations"][0]["status"],
        "outside_citation_fragment"
    );
    assert_eq!(authorized["entries"][0]["locations"][0]["status"], "unique");
}
