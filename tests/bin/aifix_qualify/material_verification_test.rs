// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn coverage_checks_each_role_and_utf8_partition() {
    let mut coverage = json!({
        "disjoint_original_intervals": [[[0, 2], "cell"], [[2, 3], "end"]],
        "disjoint_byte_counts": {"cell": 2, "end": 1}
    });
    verify_coverage(&coverage, "é.").unwrap();
    coverage["disjoint_byte_counts"] = json!({"cell": 1, "end": 2});
    assert!(verify_coverage(&coverage, "é.").is_err());
    coverage["disjoint_original_intervals"][0][0][1] = json!(1);
    assert!(verify_coverage(&coverage, "é.").is_err());
}

#[test]
fn variants_reject_missing_and_out_of_range_indices() {
    let mut row = json!({"observations":{"variants":[1, 2], "history_variant":[1, 0, 1]}});
    assert_eq!(
        observations(&row, 3).unwrap(),
        [&json!(2), &json!(1), &json!(2)]
    );
    row["observations"]["history_variant"] = json!([1, 1, 1]);
    assert!(observations(&row, 3).is_err());
    row["observations"]["history_variant"] = json!([1, 0, 2]);
    assert!(observations(&row, 3).is_err());
}
