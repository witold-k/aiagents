// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

#[test]
fn finds_case_sensitive_index_patterns_without_an_inventory() {
    let source = "input2= input3= (...) Output5= Output6= (...)";
    assert_eq!(
        open_patterns(std::iter::once(source)),
        BTreeMap::from([("Output".into(), 5), ("input".into(), 2)])
    );
    for excerpt in [
        "input2= input3=",
        "input2= Input3= ...",
        "ready2= ready4= ...",
    ] {
        assert!(open_patterns(std::iter::once(excerpt)).is_empty());
    }
}

#[test]
fn extracts_count_and_exact_literals_for_focused_review() {
    assert_eq!(
        minimum_count_hint(["contains a minimum of 2 parameters", "2(minimum)"].into_iter()),
        Some(2)
    );
    assert_eq!(
        minimum_count_hint(["2(minimum)", "3(minimum)"].into_iter()),
        None
    );
    assert_eq!(
        comma_enumerations("A, B, or Ctype Second:A, B, or C(optional)"),
        vec![BTreeSet::from(["A".into(), "B".into(), "C".into()])]
    );
}
