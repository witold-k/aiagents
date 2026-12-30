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

#[test]
fn separates_a_foreign_row_citation_from_enclosing_context_and_other_owner_facts() {
    let source = "red blue";
    let ir = json!({"message_index":{"entity:1":{}}, "graph":{"nodes":[
        {"id":"evidence:4:8","kind":"evidence","span":{"start":4,"end":8},"quote":"blue"},
        {"id":"evidence:0:8","kind":"evidence","span":{"start":0,"end":8},"quote":"red blue"}],
        "edges":[{"from":"row:1","to":"evidence:4:8","kind":"evidence","role":"table_row"},
         {"from":"assertion:2","to":"entity:1","kind":"applicability","verified":true},
         {"from":"assertion:2","to":"evidence:4:8","kind":"evidence","role":"operative"}]},
        "message_semantics":{"message_semantic:entity:1:operative":{"evidence":["evidence:4:8","evidence:0:8"]},
       "message_semantic:response:entity:1:operative":{"evidence":["evidence:4:8"]},
        "message_semantic:entity:12:operative":{"evidence":["evidence:4:8"]}}});
    let result = row_evidence(&ir, source, "entity:1", [4, 8]).unwrap();
    let records = result["records"].as_object().unwrap();
    assert_eq!(records.len(), 2);
    let r = &records["message_semantic:entity:1:operative"];
    assert_eq!(r["within_row"], json!(["evidence:4:8"]));
    assert_eq!(r["encloses_row"], json!(["evidence:0:8"]));
    assert_eq!(
        result["verified_applicability_assertions"]["assertion:2"][0]["role"],
        "operative"
    );
    assert!(row_evidence(&ir, "red gold", "entity:1", [4, 8]).is_err());
}
