// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::DocumentMessageOptions;

fn options(args: &[&str]) -> Result<Option<DocumentMessageOptions>, String> {
    DocumentMessageOptions::parse(&args.iter().copied().map(str::to_owned).collect::<Vec<_>>())
}

#[test]
fn document_workflow_has_explicit_assurance_policy_and_bounded_defaults() {
    assert!(options(&["--extract-only"]).unwrap().is_none());
    let defaults = options(&[]).unwrap().unwrap();
    assert_eq!(defaults.destination, std::path::PathBuf::from("generated"));
    assert!(defaults.allow_model_supported);
    assert!(defaults.generate);
    let restricted = options(&["--reviewed-only", "--no-codegen"]).unwrap().unwrap();
    assert!(!restricted.allow_model_supported);
    assert!(!restricted.generate);
    assert!(defaults.request_status.is_none());
    assert!(defaults.max_calls > 0);
    assert!(defaults.max_passes > 0);
    let offline = options(&[
        "--document-wide",
        "out",
        "--message-calls",
        "0",
        "--allow-model-supported",
        "--request-status-policy",
        "0",
        "Compatibility with the worked example",
    ])
    .unwrap()
    .unwrap();
    assert_eq!(offline.max_calls, 0);
    assert!(offline.allow_model_supported);
    assert_eq!(offline.request_status.unwrap().value, 0);
}

#[test]
fn document_workflow_rejects_an_implicit_or_ambiguous_request_policy() {
    for args in [
        vec!["--document-wide"],
        vec!["--extract-only", "--no-codegen"],
        vec!["--reviewed-only", "--allow-model-supported"],
        vec!["--document-wide", "out", "--request-status-policy", "0"],
        vec![
            "--document-wide",
            "out",
            "--request-status-policy",
            "0",
            " ",
        ],
        vec!["--document-wide", "out", "--message-calls", "-1"],
        vec![
            "--document-wide",
            "out",
            "--message-calls",
            "1",
            "--message-calls",
            "2",
        ],
    ] {
        assert!(options(&args).is_err());
    }
}
