// SPDX-License-Identifier: Apache-2.0
use super::*;

#[test]
fn forced_row_review_changes_only_the_question_and_its_local_introduction() {
    let proposal =
        json!({"table_span":{"start":30,"end":100},"table_introduction":"prior table\nlocal"});
    let row = json!({"table_span":proposal["table_span"],"table_introduction":proposal["table_introduction"],"candidate_cell":"LIMIT","selected_row_span":{"start":44,"end":77}});
    let request = json!({"model":"fixture","temperature":0.0,"max_tokens":160,"messages":[{"role":"user","content":format!("Classify the candidate cell of this admitted catalogue{BOUNDARY}{row}\n")}]});
    let result = revised(&request, &proposal, "local").unwrap();
    assert_eq!(result["model"], request["model"]);
    assert_eq!(result["max_tokens"], request["max_tokens"]);
    assert_eq!(result["temperature"], request["temperature"]);
    let (question, mut recovered, tail) = parts(&result).unwrap();
    assert_eq!(question, questions::ROW_AUTHORITY);
    assert_eq!(tail, "\n");
    assert_eq!(recovered["table_introduction"], "local");
    recovered["table_introduction"] = proposal["table_introduction"].clone();
    assert_eq!(recovered, row);
    let wrong = json!({"table_span":{"start":31,"end":100},"table_introduction":proposal["table_introduction"]});
    assert!(revised(&request, &wrong, "local").is_err());
}
