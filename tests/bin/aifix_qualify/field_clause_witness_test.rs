// SPDX-License-Identifier: Apache-2.0
use super::*;

#[test]
fn frozen_actor_field_and_condition_controls() {
    let cases: Value = serde_json::from_str(include_str!(
        "../../qualification/fixtures/conditional-presence-clauses.json"
    ))
    .unwrap();
    for case in cases["cases"].as_array().unwrap() {
        let actual = one_sender(case["declaration"].as_str().unwrap()).and_then(|(actor, _)| {
            let (_, condition) = mandate(
                case["note"].as_str().unwrap(),
                case["field"].as_str().unwrap(),
                actor,
            )?;
            Some((actor, condition))
        });
        assert_eq!(
            json!(actual.map(|(actor, _)| actor)),
            case["sender"],
            "{}",
            case["id"]
        );
        assert_eq!(
            json!(actual.map(|(_, condition)| condition)),
            case["condition"],
            "{}",
            case["id"]
        );
    }
}
