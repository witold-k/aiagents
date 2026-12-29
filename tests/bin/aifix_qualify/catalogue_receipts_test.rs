use super::*;
use serde_json::json;

#[test]
fn cropped_context_must_preserve_the_request_and_keep_a_nonempty_suffix() {
    let request = |intro: &str, seed| {
        json!({"seed":seed,"messages":[{
            "content":format!("Question\n=== CONTEXT ===\n{}",json!({"source":{"table_introduction":intro,"rows":[5]}}))
        }]})
    };
    let full = request("Earlier table. Local clause.", 1);
    assert!(check_pair(full.clone(), request("Local clause.", 1), 15).is_ok());
    assert!(check_pair(full.clone(), request("Local clause.", 2), 15).is_err());
    assert!(check_pair(full.clone(), request("Other clause.", 1), 15).is_err());
    assert!(check_pair(full, request("", 1), 28).is_err());
}

#[test]
fn response_role_preserves_unparsed_and_invalid_reply_shapes() {
    let reply = |content| json!({"choices":[{"message":{"content":content}}]});
    assert_eq!(
        response_role(&reply(r#"{"role":"catalogue"}"#)).unwrap(),
        "catalogue"
    );
    assert_eq!(
        response_role(&reply("unstructured reply")).unwrap(),
        "unparsed"
    );
    assert!(response_role(&json!({"choices":[]})).is_err());
}
