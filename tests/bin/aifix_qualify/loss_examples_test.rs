// SPDX-License-Identifier: Apache-2.0
use super::*;

#[test]
fn keep_supplied_zero_and_preserve_distinct_short_examples() {
    assert_eq!(content("r 0 B # illustrative", false), "r 0 B");
    assert_eq!(content("r 0**", true), "r 0");
    assert_eq!(content("y key=*", false), "y key=*");
    assert_eq!(content("y answer=état", false), "y answer=état");
}

#[test]
fn numeric_comparison_does_not_round_long_source_decimals() {
    assert_eq!(decimal("-000.000"), decimal("0"));
    assert_eq!(decimal("18000.500"), decimal("18000.5"));
    assert_ne!(decimal("0.10000000000000001"), decimal("0.1"));
    for s in ["a", "1e3", "1.", ".1", "++1"] {
        assert_eq!(decimal(s), None);
    }
}

#[test]
fn fenced_continuations_keep_the_whole_occurrence_and_do_not_execute_a_prefix() {
    let source = "```txt\nREAD kind=load\ngross=2.50\nNOTE ok\n```\n";
    let atlas = inventory(source, "example".into());
    let reference = serde_json::from_value(json!({
        "source_sha256":"example","source_bytes":source.len(),"properties":[],"section_bytes":[],
        "physical_counts":{},"witness_union":[],"branch_occurrences":[],
        "candidates":[{"token":"READ","span":[7,11],"physical_rows":null,"role":"worked frame","direction":"scale to console"}]
    })).unwrap();
    let frames = original_lines(source, &atlas, &reference).unwrap();
    assert_eq!(frames.len(), 1);
    let frame = &frames[0];
    assert_eq!(
        &source[frame.span[0]..frame.span[1]],
        "READ kind=load\ngross=2.50"
    );
    assert_eq!(frame.disposition, "physical lines require interpretation");
}

#[test]
fn reviewed_ranges_preserve_original_utf8_tokens_and_placeholders() {
    assert!(reviewed("READ gross=12.50", "0..13|READ|table|complete").is_err());
    let source = "Å G 1\nG key=?\n";
    let frames = reviewed(source, "3..6|G|inline|complete\n7..14|G|table|placeholder").unwrap();
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[1].disposition, "source placeholder");
    for invalid in [
        "1..6|G|inline|complete",
        "3..14|G|inline|complete",
        "3..6|X|inline|complete",
        "3..6|G|inline|complete\n3..6|G|table|complete",
    ] {
        assert!(reviewed(source, invalid).is_err());
    }
}
