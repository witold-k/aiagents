// SPDX-License-Identifier: Apache-2.0
use super::*;

#[test]
fn mechanical_owner_assignment_preserves_claims_abstentions_and_competing_origins() {
    let owner = json!({"start": 10, "end": 18});
    let other = json!({"start": 30, "end": 37});
    let finding = json!({"status":"supported","assertion":"Return a sample.","owner":[other],
        "witness":[other],"qualifier":[]});
    let mut abstained = finding.clone();
    abstained["owner"] = json!([]);
    let mut disputed = finding.clone();
    disputed["status"] = json!("conflict");
    let control = json!({"findings":[finding,abstained,disputed]});
    let mut case = json!({"menu":{"occurrences":[{"id":"e1","span":owner},{"id":"e2","span":other}]},
        "archived_name_matches":{"e1":[{"entity":"one"}]},"control":control});
    let mut expected = control.clone();
    expected["findings"][0]["owner"] = json!([owner]);
    assert_eq!(sole_owner_control(&case).unwrap(), expected);
    assert_eq!(case["control"], control);
    for origins in [
        json!({}),
        json!({"e1":[{"entity":"one"}],"e2":[{"entity":"two"}]}),
        json!({"e1":[{"entity":"one"},{"entity":"two"}]}),
    ] {
        case["archived_name_matches"] = origins;
        assert_eq!(sole_owner_control(&case).unwrap(), control);
    }
    case["archived_name_matches"] = json!({"missing":[{"entity":"one"}]});
    assert!(sole_owner_control(&case).is_err());
}
