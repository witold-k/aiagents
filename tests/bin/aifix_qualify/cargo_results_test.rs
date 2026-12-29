// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn cargo_counts_accept_color_and_reject_failed_or_missing_suites() {
    let clean = "test result: ok. 2 passed; 0 failed; 1 ignored;";
    let color = "test result: \u{1b}[32mok\u{1b}[0m. 1 passed; 0 failed; 0 ignored;";
    assert_eq!(
        tests(&format!("{clean}\n{color}")).unwrap(),
        Tests {
            passed: 3,
            failed: 0,
            ignored: 1
        }
    );
    assert!(tests("test result: FAILED. 2 passed; 1 failed; 0 ignored;").is_err());
    assert!(tests("nothing ran").is_err());
    assert!(tests(&format!("{color}\ntest result: ok. 2 passed;")).is_err());
}

#[test]
fn lcov_requires_complete_consistent_line_counts() {
    assert_eq!(
        coverage("SF:a\nLF:10\nLH:7\nend_of_record\nSF:b\nLH:2\nLF:3\nend_of_record\n").unwrap(),
        (9, 13)
    );
    assert!(coverage("SF:a\nLF:10\nLH:7\n").is_err());
    assert!(coverage("SF:a\nLF:7\nLH:10\nend_of_record\n").is_err());
}
