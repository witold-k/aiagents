// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn sums_verified_runtime_rows_and_rejects_mismatched_origins() {
    let row = json!({
        "live": 1, "replayed": 2, "recorder": {"elapsed_seconds": 1.25, "requests": 3},
        "totals": {"calls":3, "prompt":2, "completion":1, "cached_prompt":1,
            "request_file_bytes":100, "reply_file_bytes":50},
    });
    let mut input = json!({"a":row, "b":row});
    assert_eq!(
        totals(&input).unwrap(),
        json!({
            "recordings":2, "live_requests":2, "replayed_by_recorder":4,
            "elapsed_seconds_in_recorders":2.5, "prompt":4, "completion":2, "cached_prompt":2,
            "request_file_bytes":200,"reply_file_bytes":100
        })
    );
    input["b"]["live"] = json!(2);
    assert!(
        totals(&input)
            .unwrap_err()
            .to_string()
            .contains("b: Recorded request")
    );
}
