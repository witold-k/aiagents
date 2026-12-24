// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::qualification_fixture::Directory;

fn owner(ready: bool, operative: bool, wire: bool, gaps: Value) -> Value {
    json!({"operative":{"outgoing":operative,"response":false},"scopes":{"payload":{"ready":ready},"wire":{"ready":wire}},"source_payload_gaps":gaps})
}

#[test]
fn truncated_and_invalid_group_receipts_leave_unrelated_owners_intact() {
    let root = Directory::new();
    let groups = root.0.join("groups");
    let archive = root.0.join("originals");
    let admitted = root.0.join("admitted");
    let generated = admitted.join("document/generated");
    fs::create_dir(&groups).unwrap();
    fs::create_dir(&archive).unwrap();
    fs::create_dir_all(&generated).unwrap();
    let mut owners = Vec::new();
    for (number, identity) in (1..).zip(["read", "Read", "configure", "status", "unknown"]) {
        let request = format!("{number:05}.request.json");
        let dossier = json!({"selected_declaration":[format!("{identity} sends a value.")]});
        write(
            &archive.join(&request),
            &json!({"messages":[{"content":format!("Proposal{CONTEXT}{dossier}")}]}),
        )
        .unwrap();
        owners.push(json!({"entity":identity,"direction":"outgoing","original_request":request}));
    }
    write(&groups.join("report.json"),&json!({"calls":[{
        "owners":owners,"finish_reason":"length",
        "issues":{"read":[],"Read":["missing_owner"],"configure":["invalid_claim_or_citation"],"status":["invalid_claim_or_citation"],"unknown":[]},
        "projected":{"read":{"fields":[{"id":"value","at":0}]},"status":{"fields":[{"id":"flag","at":0}]},"unknown":{"fields":[{"id":"number","at":0}]}}
    }]})).unwrap();
    write(&generated.join("manifest.json"),&json!({"messages":{
        "read":owner(true,true,false,json!({})),"Read":owner(false,true,false,json!({})),
        "configure":owner(false,true,false,json!({})),"status":owner(false,true,false,json!({})),
    }})).unwrap();
    let outcomes: BTreeMap<_, _> = plan(&groups, &archive, &admitted)
        .unwrap()
        .into_iter()
        .map(|row| (row["entity"].as_str().unwrap().to_owned(), row))
        .collect();
    for (identity, state) in [
        ("read", "complete_supported"),
        ("Read", "ordinary_transport_fallback"),
        ("configure", "ordinary_transport_fallback"),
        ("status", "unresolved_no_distinct_follow_up"),
        ("unknown", "waiting_for_operative_owner"),
    ] {
        assert_eq!(outcomes[identity]["state"], state);
    }
    assert_eq!(outcomes["Read"]["group_finish_reason"], "length");
    assert_eq!(
        outcomes["configure"]["group_issues"],
        json!(["invalid_claim_or_citation"])
    );
    write(
        &groups.join("report.json"),
        &json!({"calls":[{"finish_reason":"stop","request":"older grouped receipt"}]}),
    )
    .unwrap();
    assert!(
        plan(&groups, &archive, &admitted)
            .unwrap_err()
            .to_string()
            .contains("predates the scoped owner report")
    );
}

#[test]
fn only_scoped_gaps_and_collisions_trigger_follow_up() {
    let affected = json!({"fields":[{"id":"mode","at":0},{"id":"duration","at":0}]});
    assert_eq!(
        reasons(
            &affected,
            &owner(false, true, false, json!({"named":["mode"]})),
            "outgoing",
            false
        ),
        ["unresolved_named_binding", "competing_positional_bindings"]
    );
    let qualified = json!({"fields":[{"id":"duration","at":0,"unit":"seconds"}]});
    assert!(
        reasons(
            &qualified,
            &owner(true, true, true, json!({})),
            "outgoing",
            true
        )
        .is_empty()
    );
    assert_eq!(
        reasons(
            &qualified,
            &owner(false, false, false, json!({})),
            "outgoing",
            true
        ),
        ["waiting_for_operative_owner"]
    );
    assert!(
        reasons(
            &qualified,
            &owner(false, true, false, json!({})),
            "outgoing",
            false
        )
        .is_empty()
    );
}

#[test]
fn evidence_number_does_not_replace_a_wrapped_unit_binding() {
    let admitted = owner(
        false,
        true,
        false,
        json!({"fragmented_properties":["fixed_outgoing_count","position:0:unit"]}),
    );
    assert!(
        reasons(
            &json!({"fields":[{"id":"offset","at":24,"evidence":[24]}]}),
            &admitted,
            "outgoing",
            false
        )
        .is_empty()
    );
    assert_eq!(
        reasons(
            &json!({"fields":[{"id":"distance","at":0,"evidence":[24]}]}),
            &admitted,
            "outgoing",
            false
        ),
        ["missing_continued_unit"]
    );
}

#[test]
fn direction_failure_requires_an_exact_unique_declaration() {
    let root = Directory::new();
    for (number, quote) in (1..).zip([
        "Read.X sends a count.",
        "A common rule.",
        "read.X sends a state.",
    ]) {
        let excerpts = json!({"excerpts":[{"text":quote}]});
        write(&root.0.join(format!("{number:05}.request.json")),&json!({"messages":[{"content":
            format!("Which exact text token distinguishes the selected declared message?{CONTEXT}{excerpts}\nFacts")
        }]})).unwrap();
        let receiver = if number == 3 { "right" } else { "left" };
        write(
            &root.0.join(format!("{number:05}.reply.json")),
            &json!({"choices":[{"message":{
                "content":json!({"sender":"left","receiver":receiver}).to_string()
            }}]}),
        )
        .unwrap();
    }
    let declarations = BTreeMap::from([
        (
            "Read.X sends a count.".into(),
            BTreeSet::from(["upper".into()]),
        ),
        (
            "read.X sends a state.".into(),
            BTreeSet::from(["lower".into()]),
        ),
        (
            "A common rule.".into(),
            BTreeSet::from(["upper".into(), "lower".into()]),
        ),
    ]);
    assert_eq!(
        settled_direction_rejections(&root.0, &declarations).unwrap(),
        BTreeMap::from([("upper".into(), vec!["00001.request.json".into()])])
    );
}

#[test]
fn resume_retries_only_incomplete_or_materially_changed_owners() {
    let root = Directory::new();
    let originals = root.0.join("original");
    let output = root.0.join("output");
    fs::create_dir(&originals).unwrap();
    let mut owners = Vec::new();
    for number in 1..=3 {
        let name = format!("{number:05}.request.json");
        write(
            &originals.join(&name),
            &json!({"messages":[{"content":number.to_string()}]}),
        )
        .unwrap();
        write(
            &originals.join(format!("{number:05}.reply.json")),
            &json!({"choices":[{"message":{"content":"{}"}}]}),
        )
        .unwrap();
        owners.push(json!({"entity":format!("entity:{number}"),"direction":"outgoing","reasons":["missing_continued_unit"],
            "original_request":name,"state":if number==2 {"complete_supported"} else {"individual_follow_up"}}));
    }
    let fallback = output.join("supplied-receipts");
    let blocker = fallback.join("00003.reply.json.tmp");
    fs::create_dir_all(&blocker).unwrap();
    assert!(follow_up(&output, &owners, &originals, Some(&originals), None, None).is_err());
    assert!(fallback.join("00001.reply.json").is_file());
    fs::remove_dir(&blocker).unwrap();
    follow_up(&output, &owners, &originals, Some(&originals), None, None).unwrap();
    let report = read(&output.join("report.json")).unwrap();
    assert_eq!(report["calls"][0]["origin"], "retained_individual_retry");
    assert_eq!(report["calls"][1]["origin"], "recorded_individual_retry");
    assert!(!fallback.join("00002.request.json").exists());
    follow_up(&output, &owners, &originals, None, Some("unused"), None).unwrap();
    assert!(
        values(&read(&output.join("report.json")).unwrap()["calls"])
            .all(|row| row["origin"] == "retained_individual_retry")
    );
    write(
        &originals.join("00001.request.json"),
        &json!({"messages":[{"content":"revised scoped evidence"}]}),
    )
    .unwrap();
    let changed = root.0.join("changed");
    follow_up(
        &changed,
        &owners,
        &originals,
        Some(&originals),
        None,
        Some(&output),
    )
    .unwrap();
    let report = read(&changed.join("report.json")).unwrap();
    assert_eq!(report["calls"][0]["origin"], "recorded_individual_retry");
    assert_eq!(report["calls"][1]["origin"], "retained_dependency_retry");
}
