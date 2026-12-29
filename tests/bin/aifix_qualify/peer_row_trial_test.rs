// SPDX-License-Identifier: Apache-2.0
use super::*;

#[test]
fn removal_is_confined_to_neighbors_and_preserves_a_repeated_literal_in_the_target() {
    let case = Case {
        id: "case".into(),
        turn: 1,
        row: [0, 5],
        proposed: "Ab".into(),
        operative: true,
    };
    let context = json!({"candidate_cell":"Ab","proposed_name":"Ab","selected_row_span":{"start":0,"end":5},
        "row":{"cells":[{"text":"Ab"}]},"neighboring_rows_for_context":[{"cells":[{"text":"Ab"}]}]});
    let prefix = "Independently verify the proposed case-sensitive message name\n=== CONTEXT ===\n";
    let body = json!({"messages":[{"role":"user","content":format!("{prefix}{context}\n")}],"max_tokens":160});
    let changed = selected_only(&body, &case, "Ab Ab").unwrap().unwrap();
    let mut expected = context;
    expected["neighboring_rows_for_context"] = json!([]);
    assert_eq!(
        changed["messages"][0]["content"],
        format!("{prefix}{expected}\n")
    );
    assert_eq!(changed["max_tokens"], 160);
    assert!(selected_only(&changed, &case, "Ab Ab").unwrap().is_none());
    assert!(selected_only(&body, &case, "Other").is_err());
    let wrong = json!({"finish_reason":"stop","message":{"content":r#"{"role":"operative_row","name":"AB"}"#}});
    assert_eq!(verdict(&wrong, &case)["matched"], false);
}
