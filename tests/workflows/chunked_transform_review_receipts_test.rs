// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

#[test]
fn exact_replay_keeps_independent_votes_failures_and_changed_evidence_separate() {
    let dir = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("aiagents-review-receipts-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("document.checkpoint.json");
    let new = |model| Reviews::new(&path, "source", "provider", model, "weights");
    let mut reviews = new("model");
    let mut run =
        |sample, context, value| reviews.run(sample, "verify", context, 200, 0.2, || value);
    assert_eq!(
        run("role-1", "cell", Err("interrupted")),
        Err("interrupted")
    );
    assert_eq!(
        run("role-1", "cell", Ok("decline".into())).unwrap(),
        "decline"
    );
    assert_eq!(
        run("role-2", "cell", Ok("confirm".into())).unwrap(),
        "confirm"
    );
    let mut resumed = new("model");
    assert_eq!(
        resumed
            .run("role-1", "verify", "cell", 200, 0.2, || Err(()))
            .unwrap(),
        "decline"
    );
    assert_eq!(
        resumed
            .run("role-2", "verify", "cell", 200, 0.2, || Err(()))
            .unwrap(),
        "confirm"
    );
    for (prompt, context, budget, temp) in [
        ("changed", "cell", 200, 0.2),
        ("verify", "new cell", 200, 0.2),
        ("verify", "cell", 201, 0.2),
        ("verify", "cell", 200, 0.0),
    ] {
        assert!(
            resumed
                .run("role-1", prompt, context, budget, temp, || Err(()))
                .is_err()
        );
    }
    assert!(
        new("other")
            .run("role-1", "verify", "cell", 200, 0.2, || Err(()))
            .is_err()
    );
    assert_eq!(resumed.hits(), 2);
    fs::remove_dir_all(dir).unwrap();
}
