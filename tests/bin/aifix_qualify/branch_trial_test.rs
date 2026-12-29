// SPDX-License-Identifier: Apache-2.0
use super::retrieval::retrieve;

const LOOM: &str = include_str!("../../qualification/fixtures/document-loss/loom.md");
fn check(source: &str) -> Vec<super::retrieval::Passage> {
    let start = source.find("<tr><td>Return</td>").unwrap();
    let end = start + source[start..].find("</tr>").unwrap() + 5;
    retrieve(source, "Return", [start, end])
}

#[test]
fn attaches_only_branches_confirmed_by_owner_selector_and_independent_frame() {
    let passages = check(LOOM);
    for (needle, role) in [
        ("thread tension in newtons", "branch clause for review"),
        ("dyer chooses the keys", "branch clause for review"),
        ("tension=12.5", "worked example only"),
    ] {
        assert!(
            passages
                .iter()
                .any(|p| p.role == role && LOOM[p.span[0]..p.span[1]].contains(needle)),
            "{needle}: {passages:?}"
        );
    }
    assert!(
        passages
            .iter()
            .all(|p| !LOOM[p.span[0]..p.span[1]].contains("bell")
                && !LOOM[p.span[0]..p.span[1]].contains("hour"))
    );
    assert!(check(&LOOM.replace("uses Return reply=", "uses return reply=")).is_empty());
    assert!(check(&LOOM.replace("reply=warp or reply=dye", "reply=clay")).is_empty());
}
