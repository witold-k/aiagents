// SPDX-License-Identifier: Apache-2.0
use super::*;

fn reply(content: &str, finish: &str) -> Value {
    json!({"choices":[{"index":0,"message":{"role":"assistant","content":content},"finish_reason":finish}],"created":123})
}

#[test]
fn raw_changes_and_equivalent_parsed_answers_are_separate_measurements() {
    let a = comparable_choice(&reply(r#"{"value":null}"#, "stop")).unwrap();
    let b = comparable_choice(&reply(r#"{ "value": null }"#, "stop")).unwrap();
    assert_ne!(a, b);
    assert_eq!(parsed_choice(&a), parsed_choice(&b));
    for other in [
        reply(r#"{"value":"null"}"#, "stop"),
        reply(r#"{"value":null}"#, "length"),
    ] {
        assert_ne!(
            parsed_choice(&a),
            parsed_choice(&comparable_choice(&other).unwrap())
        );
    }
    let missing = json!({"choices":[]});
    assert!(comparable_choice(&missing).is_err());
    let plain = comparable_choice(&reply("no submission", "stop")).unwrap();
    assert_eq!(parsed_choice(&plain), plain);
}
