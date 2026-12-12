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
