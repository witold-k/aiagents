// SPDX-License-Identifier: Apache-2.0
use super::*;

#[test]
fn repeated_spelling_needs_disambiguating_original_bytes() {
    let source = "λ red km; β blue km";
    let hits = source
        .match_indices("km")
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    let w = [hits[1], hits[1] + 2];
    assert!(!exposed(source, w, &hits, "km"));
    assert!(!exposed(source, w, &hits, "red km"));
    assert!(exposed(source, w, &hits, "blue km"));
}

#[test]
fn a_proposed_value_or_instruction_is_not_an_original_excerpt() {
    let ctx = context(
        "newtons\n=== CONTEXT ===\nCited passages\nkiln readings\nClaim\nnewtons\nProposed field: {\"unit\":\"newtons\"}",
    );
    assert_eq!(ctx.excerpts, ["kiln readings"]);
    assert_eq!(ctx.parsed_proposal.unwrap()["unit"], "newtons");
}

#[test]
fn a_clipped_physical_cell_only_exposes_its_original_prefix() {
    let source = "λ|red units|red units";
    let first = source.find("red units").unwrap();
    let second = source.rfind("red units").unwrap();
    assert_eq!(
        addressed_span(source, [second, second + 9], "red"),
        Some([second, second + 3])
    );
    assert!(!covers([second, second + 3], [first, first + 3]));
    assert!(!covers([second, second + 3], [second + 4, second + 9]));
    assert_eq!(addressed_span(source, [second, second + 9], "units"), None);
    assert_eq!(addressed_span(source, [second, second + 9], ""), None);
}

#[test]
fn indexed_drafts_retain_each_group_and_do_not_invent_an_upper_bound() {
    let draft = serde_json::json!({
        "positions":[{"index":0,"value":{"kind":"logical_integer"},"unit":"counts","evidence":[3]}],
        "groups":[
            {"prefix":"sensor","minimum_index":2,"value":{"kind":"logical_decimal"},"unit":"grams","evidence":[4]},
            {"prefix":"Sensor","minimum_index":5,"value":{"kind":"canonical_enumeration","values":["on","off"]},"evidence":[5]},
        ],
    });
    let observed = fields(&draft);
    assert_eq!(observed.len(), 3);
    assert_eq!(observed[0]["at"], 0);
    assert_eq!(observed[1]["indexed_prefix"], "sensor");
    assert_eq!(observed[1]["minimum_index"], 2);
    assert_eq!(observed[1]["type"], "decimal");
    assert!(observed[1].get("maximum_index").is_none());
    assert!(observed[1].get("optional").is_none());
    assert_eq!(observed[2]["indexed_prefix"], "Sensor");
    assert_eq!(observed[2]["values"], serde_json::json!(["on", "off"]));
}
