// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::message_filename;

#[test]
fn message_filenames_preserve_case_and_distinguish_duplicate_names() {
    assert_eq!(
        message_filename(Some("A"), "entity:1"),
        "A_656e746974793a31.json"
    );
    assert_eq!(
        message_filename(Some("a"), "entity:1"),
        "a_656e746974793a31.json"
    );
    assert_eq!(
        message_filename(Some("A"), "entity:2"),
        "A_656e746974793a32.json"
    );
}

#[test]
fn message_filenames_sanitize_and_bound_the_label() {
    assert_eq!(
        message_filename(Some(" A/b:é? "), "entity:1"),
        "A_b____656e746974793a31.json"
    );
    let long = "A".repeat(300);
    assert_eq!(
        message_filename(Some(&long), "entity:1"),
        format!("{}_656e746974793a31.json", "A".repeat(128))
    );
}

#[test]
fn missing_and_blank_message_names_use_the_unknown_label() {
    for name in [None, Some(""), Some(" \t ")] {
        assert_eq!(
            message_filename(name, "entity:1"),
            "unknown_656e746974793a31.json"
        );
    }
}
