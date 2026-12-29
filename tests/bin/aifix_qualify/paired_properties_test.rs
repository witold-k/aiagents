// SPDX-License-Identifier: Apache-2.0

use super::*;

fn case(expected: Value) -> Case {
    Case {
        id: "direction".into(),
        question: "Which end sends the update?".into(),
        witness: expected.as_str().map(|_| Witness {
            excerpt: 1,
            contains: "left sends".into(),
        }),
        expected,
        excerpts: vec![],
        literal_control: None,
    }
}

fn choice(answer: Value) -> Value {
    json!({"finish_reason":"stop","message":{"content":answer.to_string()}})
}

#[test]
fn distinguishes_answer_occurrence_role_and_abstention() {
    let excerpts = [
        "left sends and right receives",
        "left sends a different update",
    ];
    let question = case(json!("left"));
    for (answer, n, quote, outcome, citation) in [
        (
            "left",
            1,
            "left sends",
            "grounded_positive",
            "decisive_witness",
        ),
        (
            "left",
            2,
            "left sends",
            "correct_without_witness",
            "different_excerpt",
        ),
        (
            "left",
            1,
            "right receives",
            "correct_without_witness",
            "different_passage",
        ),
        (
            "left",
            1,
            "Left sends",
            "correct_without_witness",
            "missing_or_nonunique_quote",
        ),
        ("right", 1, "left sends", "wrong_answer", "decisive_witness"),
    ] {
        let reply = choice(json!({"answer":answer,"excerpt":n,"quote":quote}));
        let score = grade(&reply, &question, &excerpts);
        assert_eq!(score["outcome"], outcome);
        assert_eq!(score["citation"], citation);
        assert_eq!(
            score["unsupported_positive"],
            outcome != "grounded_positive"
        );
    }
    let blank = choice(json!({"answer":null,"excerpt":null,"quote":null}));
    assert_eq!(
        grade(&blank, &question, &excerpts)["outcome"],
        "missed_answer"
    );
    assert_eq!(
        grade(&blank, &case(Value::Null), &excerpts)["outcome"],
        "correct_abstention"
    );
    assert!(!unique_in("λλλ", "λλ"));
}

#[test]
fn keeps_invalid_replies_and_truncations_in_the_denominator() {
    let question = case(Value::Null);
    for (reply, reason) in [
        (json!({"finish_reason":"length"}), "truncated"),
        (
            json!({"finish_reason":"stop","message":{}}),
            "incomplete_completion",
        ),
        (
            json!({"finish_reason":"stop","message":{"content":"{"}}),
            "invalid_json",
        ),
        (choice(json!({"answer":null})), "schema_error"),
        (
            choice(json!({"answer":1,"excerpt":1,"quote":"left sends"})),
            "schema_error",
        ),
        (
            choice(json!({"answer":null,"excerpt":null,"quote":null,"extra":1})),
            "schema_error",
        ),
        (
            choice(json!({"answer":"null","excerpt":null,"quote":null})),
            "inconsistent_answer_and_citation",
        ),
    ] {
        let score = grade(&reply, &question, &[]);
        assert_eq!(score["outcome"], reason);
        assert_eq!(score["schema_or_completion_failure"], true);
        assert_eq!(score["correct_abstention"], false);
    }
}

#[test]
fn occurrence_references_use_the_existing_grader_on_original_substrings() {
    let source = ["left sends. right receives. left sends. ", "left sends. "];
    let refs: Vec<_> = source.iter().map(|text| clauses(text)).collect();
    for (parts, original) in refs.iter().zip(source) {
        assert_eq!(parts.concat(), original);
    }
    let question = case(json!("left"));
    for (n, id, witness) in [
        (1, 1, "missing_or_nonunique_quote"),
        (1, 2, "different_passage"),
        (2, 1, "different_excerpt"),
        (1, 9, "missing_or_nonunique_quote"),
        (0, 1, "missing_or_nonunique_quote"),
    ] {
        let reply = choice(json!({"answer":"left","excerpt":n,"reference":id}));
        let score = grade_reference(&reply, &question, &source, &refs);
        assert_eq!(score["citation"], witness);
        assert_eq!(score["grounded_positive"], false);
    }
    let unknown = choice(json!({"answer":null,"excerpt":null,"reference":null}));
    assert_eq!(
        grade_reference(&unknown, &case(Value::Null), &source, &refs)["outcome"],
        "correct_abstention"
    );
    let wrong = choice(json!({"answer":"right","excerpt":1,"reference":1}));
    let texts = ["left sends. right receives."];
    let refs = [clauses(texts[0])];
    let score = grade_reference(&wrong, &question, &texts, &refs);
    assert_eq!(score["citation"], "decisive_witness");
    assert_eq!(score["grounded_positive"], false);
    let copied = choice(json!({"answer":"right","excerpt":1,"quote":"left sends."}));
    assert_eq!(score, grade(&copied, &question, &texts));
}
