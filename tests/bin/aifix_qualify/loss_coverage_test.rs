// SPDX-License-Identifier: Apache-2.0
use super::*;

#[test]
fn unknown_bytes_and_disjoint_witnesses_reconcile_even_with_utf8() {
    let source = "λ red\nblue\n";
    let atlas = inventory(source, "h".into());
    let reference:Reference=serde_json::from_value(json!({"source_sha256":"h","source_bytes":12,"candidates":[],"properties":[],"section_bytes":[],"physical_counts":{},"witness_union":[[3,6]],"branch_occurrences":[]})).unwrap();
    let (_, counts) = partition(
        source,
        &atlas,
        &reference,
        &[([0, source.len()], "ungraded".into())],
    )
    .unwrap();
    assert_eq!(counts["property witness"], 3);
    assert_eq!(counts.values().sum::<usize>(), source.len());
    assert!(parse_range("1..3", source).is_err());
    assert!(
        partition(
            source,
            &atlas,
            &reference,
            &[([1, source.len()], "ungraded".into())]
        )
        .is_err()
    );
}
