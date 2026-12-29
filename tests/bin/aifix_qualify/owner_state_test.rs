// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn same_scope_count_cannot_hide_a_changed_selector_witness_or_owner() {
    let key = "message_semantic:entity:5:selector";
    let mut ir = json!({"message_index":{"entity:5":{"declarations":["declaration:5"]}},
        "message_semantics":{key:{"evidence":["evidence:4:5"],"finding":{
            "status":"structural","fact":{"kind":"documented_frame_selector","key":"action","value":"copy"}}}}});
    let mut report =
        json!({"messages":{"entity:5":{"names":["Mark"]},"entity:55":{"names":["MARK"]}}});
    let expected = snapshot(&ir, &report, "entity:5", "Mark").unwrap();
    assert_eq!(expected["spelling_owners"], json!(["entity:5"]));
    assert_eq!(expected["record_count"], 1);
    assert_eq!(expected["records"][key]["selector"]["value"], "copy");
    ir["message_semantics"][key]["evidence"][0] = json!("evidence:5:6");
    assert_ne!(
        snapshot(&ir, &report, "entity:5", "Mark").unwrap(),
        expected
    );
    report["messages"]["entity:5"]["names"][0] = json!("MARK");
    assert!(snapshot(&ir, &report, "entity:5", "Mark").is_err());
    let absent = snapshot(&ir, &report, "entity:1", "mark").unwrap();
    assert_eq!(absent["registered"], false);
    assert_eq!(absent["record_count"], 0);
    ir["message_index"]
        .as_object_mut()
        .unwrap()
        .remove("entity:5");
    report["messages"]
        .as_object_mut()
        .unwrap()
        .remove("entity:5");
    assert!(snapshot(&ir, &report, "entity:5", "Mark").is_err());
    assert!(snapshot(&json!({}), &report, "entity:1", "mark").is_err());
}
