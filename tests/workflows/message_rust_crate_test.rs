// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

#[test]
fn shared_runtime_is_emitted_once_and_integration_modules_are_discovered() {
    let source = [text::PARSE_ERROR, text::INTEGER_CODE].concat();
    let mut krate = Crate::default();
    for module in ["first", "second"] {
        krate.add(
            module,
            "contract",
            &source,
            "assert_eq!(Integer::parse(\"004\").unwrap().as_str(), \"4\");".into(),
        );
    }
    let files = krate.render("source");
    assert_eq!(
        files
            .values()
            .map(|rust| rust.matches("pub struct Integer(").count())
            .sum::<usize>(),
        1
    );
    assert_eq!(files["tests/contracts.rs"].matches("#[test]").count(), 2);
    assert!(files["src/messages/first.rs"].contains("pub use crate::runtime::{Integer}"));
    assert!(files["src/messages/second.rs"].contains("pub use crate::runtime::{Integer}"));
}

#[test]
fn cargo_integration_failure_keeps_the_crate_out_of_publication() {
    let scratch =
        std::env::temp_dir().join(format!("aiagents-failed-cargo-{}", std::process::id()));
    fs::create_dir(&scratch).unwrap();
    let mut krate = Crate::default();
    krate.add(
        "example",
        "contract",
        "pub fn encode() -> u8 { 1 }",
        "assert_eq!(encode(), 2);".into(),
    );
    let report = krate.publish(&scratch, "source");
    let empty = fs::read_dir(&scratch).unwrap().next().is_none();
    fs::remove_dir(&scratch).unwrap();
    assert_eq!(report["status"], "qualification_failed");
    assert!(report.get("path").is_none());
    assert!(empty);
}
