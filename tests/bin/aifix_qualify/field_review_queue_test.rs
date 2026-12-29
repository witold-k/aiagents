use super::*;

#[test]
fn affirmative_named_review_requires_the_exact_owner_and_colliding_record() {
    let id = "message_semantic:entity:11:mode";
    let before = json!({
        "turns": {
            "41": {"proposal_under_review": {"id": "mode", "at": {"name": "mode", "separator": "="}}},
            "42": {"proposal_under_review": {"id": "mode", "at": {"name": "mode", "separator": ":"}}},
            "43": {"proposal_under_review": {"id": "other", "at": {"name": "mode", "separator": "="}}}
        },
        "reverse_records": {id: {"kind":"parameter","binding":{"kind":"position","index":0},"evidence":["original"]}}
    });
    let mut row = json!({
        "joined":["entity:11"],
        "delivery":{"reviewed_facet":{"41":["present",true,"affirmed"],"42":["present",true,"affirmed"],"43":["present",true,"affirmed"]}}
    });
    let collision = named_id_collision(&before, &row, "mode").unwrap();
    assert_eq!(collision["record_id"], id);
    assert_eq!(collision["affirmative_named_review_turns"], json!(["41"]));
    assert_eq!(collision["persisted_binding"]["index"], 0);

    row["joined"] = json!(["entity:12"]);
    assert!(named_id_collision(&before, &row, "mode").is_none());
    row["joined"] = json!(["entity:11", "entity:12"]);
    assert!(named_id_collision(&before, &row, "mode").is_none());
    row["joined"] = json!(["entity:11"]);
    row["delivery"]["reviewed_facet"]["41"][2] = json!("denied");
    assert!(named_id_collision(&before, &row, "mode").is_none());
}
