// SPDX-License-Identifier: Apache-2.0
use super::*;

fn target(text: &str, clause: &str) -> (Case, Focus) {
    (
        Case {
            id: "private-case".into(),
            owner: "Signé".into(),
            field: "nom".into(),
            evidence: vec![text.into()],
        },
        Focus {
            id: "private-focus".into(),
            case: "private-case".into(),
            excerpt: 0,
            focus: clause.into(),
            role: "other_owner".into(),
        },
    )
}

#[test]
fn highlight_uses_exact_utf8_bytes_and_excludes_grading_fields() {
    let (case, focus) = target("Été. Γράμμα.", "Γράμμα.");
    let input = highlighted_input(&case, &focus).unwrap();
    let start = "Été. ".len();
    assert_eq!(
        input,
        json!({"owner":"Signé","field":"nom","original_excerpts":case.evidence,
        "highlight":{"excerpt":0,"start_byte":start,"end_byte":start+focus.focus.len(),"text":focus.focus}})
    );
}

#[test]
fn ambiguous_overlapping_highlights_fail_before_interpretation() {
    let (case, focus) = target("ééé", "éé");
    assert!(highlighted_input(&case, &focus).is_err());
}
