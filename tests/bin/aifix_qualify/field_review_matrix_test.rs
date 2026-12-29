use super::*;

#[test]
fn stages_keep_crossing_reviews_and_unobserved_traffic_distinct() {
    let row = json!({
        "joined":["entity:11"],
        "delivery":{
            "proposal":[10,12],
            "proposed_facet":{"10":[["1",false]],"12":[["2",true]]},
            "reviewed_facet":{"11":["2",true,"denied"],"13":["2",true,"affirmed"]}
        },
        "validated_ir":{"supported":["record"]},
        "master":{"supported":["record"],"different":["conflict"]},
        "component_equal":false
    });
    let mut observed = StageCounts::default();
    observed.observe(&row, true);
    let stats = json!(observed);
    assert_eq!(stats["acquisition"]["matching_value_proposed"], 1);
    assert_eq!(stats["acquisition"]["matching_value_in_denied_review"], 1);
    assert_eq!(stats["acquisition"]["matching_value_in_affirmed_review"], 1);
    assert_eq!(stats["supported_in_master"], 1);
    assert_eq!(stats["supported_in_equal_component"], 0);
    assert_eq!(stats["competing_master_value"], 1);

    let mut archived = StageCounts::default();
    archived.observe(&row, false);
    assert!(json!(archived)["acquisition"].is_null());
    assert_eq!(archived.supported_in_master, 1);
}
