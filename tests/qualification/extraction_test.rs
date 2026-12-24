// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::{
    experiment_receipts::{ReceiptSource, Receipts},
    extraction_experiments::{CONTEXT_MARKER, augment},
    fixtures::{sha, write},
    qualification_fixture::Directory,
};

const SOURCE: &str = include_str!("fixtures/extraction-matrix-synthetic.md");
const CONFIG: &str = include_str!("fixtures/extraction-matrix-synthetic.json");

fn reference() -> Reference {
    serde_json::from_str(CONFIG).unwrap()
}

fn grade(
    owner: &str,
    property: &str,
    value: Value,
    refs: &[&str],
    quotes: bool,
    array: bool,
) -> Value {
    let reference = reference();
    let comparisons = plans(&reference, SOURCE.len(), &BTreeMap::new());
    let index = fragment_index(SOURCE, &comparisons).unwrap();
    let claims = json!([{"owner":owner, "property":property, "value":value, "evidence":refs}]);
    let content = if array {
        claims
    } else {
        json!({"claims":claims})
    }
    .to_string();
    let (claims, conforming) = parse_claims(&content, false);
    let plan = Plan {
        mode: "whole-document",
        targets: vec![(owner, property)],
        ranges: vec![(0, SOURCE.len())],
    };
    let fragments = supplied_fragments(&index, &plan.ranges);
    let (mut rows, _) = Grading {
        reference: &reference,
        source: SOURCE,
        plan: &plan,
        fragments: &fragments,
        quotes,
    }
    .grade(claims.as_deref(), conforming)
    .unwrap();
    rows.remove(0)
}

#[test]
fn granularity_plans_hold_original_evidence_constant() {
    let reference = reference();
    let comparisons = plans(&reference, SOURCE.len(), &BTreeMap::new());
    let common: Vec<_> = comparisons
        .iter()
        .filter(|plan| plan.mode.ends_with("-common"))
        .collect();
    assert_eq!(
        common
            .iter()
            .map(|plan| &plan.ranges)
            .collect::<BTreeSet<_>>()
            .len(),
        1
    );
    assert_eq!(
        common.iter().map(|plan| plan.mode).collect::<BTreeSet<_>>(),
        BTreeSet::from(["property-common", "message-common", "section-common"])
    );
    let lookup = |mode| {
        &comparisons
            .iter()
            .find(|plan| plan.mode == mode && plan.targets[0].0 == "Sample.X")
            .unwrap()
            .ranges
    };
    for mode in ["message-quote", "message-two-stage"] {
        assert_eq!(lookup(mode), lookup("message-dossier"));
    }
}

#[test]
fn rejects_adjacent_owner_missing_fragment_and_invented_slot_value() {
    let grade_type = |refs: &[&str]| {
        grade(
            "Sample.X",
            "type",
            json!("signed integer"),
            refs,
            false,
            false,
        )
    };
    for (refs, status) in [
        (&["S000043"][..], "correct_witnessed"),
        (&["S000231"][..], "reference_belongs_to_adjacent_owner"),
        (
            &["S000043", "S000231"][..],
            "reference_belongs_to_adjacent_owner",
        ),
        (&["S999999"][..], "missing_or_invalid_reference"),
    ] {
        assert_eq!(grade_type(refs)["status"], status);
    }
    assert_eq!(
        grade(
            "Sample.X",
            "fixed_reading",
            json!("100"),
            &["S000404"],
            false,
            false
        )["status"],
        "unsupported_value"
    );
    assert_eq!(
        grade(
            "sample.X",
            "enum",
            json!("low,high,medium"),
            &["S000231"],
            false,
            false
        )["status"],
        "incorrect_value"
    );
}

#[test]
fn exact_quote_and_schema_are_independent() {
    let quote = "signed integer argument named `reading`";
    let row = grade(
        "Sample.X",
        "type",
        json!("signed integer"),
        &[quote],
        true,
        false,
    );
    assert_eq!(row["status"], "correct_witnessed");
    let (begin, end): Span = serde_json::from_value(row["resolved_spans"][0].clone()).unwrap();
    assert_eq!(&SOURCE[begin..end], quote);
    let row = grade(
        "Sample.X",
        "type",
        json!("signed integer"),
        &[quote],
        true,
        true,
    );
    assert_eq!(row["status"], "malformed_response");
    assert_eq!(row["parsed_claim_status"], "correct_witnessed");
    assert_eq!(parse_claims("{bad json", false), (None, false));
    let duplicate = r#"[{"owner":"Sample.X","owner":"sample.X","property":"type","value":"signed integer","evidence":[]}]"#;
    assert_eq!(parse_claims(duplicate, true), (None, false));
}

#[test]
fn replay_checks_exact_request_and_response_bytes() {
    let fixture = Directory::new();
    let archive = fixture.0.join("archive");
    let output = fixture.0.join("out");
    fs::create_dir(&archive).unwrap();
    fs::create_dir(&output).unwrap();
    let body = json!({"seed":1});
    let endpoint = "/v1/chat/completions";
    write(
        &archive.join("trial.request.json"),
        &json!({"body":body,"endpoint":endpoint}),
    )
    .unwrap();
    let response_path = archive.join("trial.response.json");
    let raw = br#"{"choices": []}"#;
    fs::write(&response_path, raw).unwrap();
    write(
        &archive.join("trial.receipt.json"),
        &json!({"http_status":200,"response_sha256":sha(&response_path).unwrap()}),
    )
    .unwrap();
    let receipts = Receipts {
        output: &output,
        source: ReceiptSource::Archive(&archive),
    };
    assert_eq!(
        receipts.request("trial", endpoint, &body).unwrap().0,
        json!({"choices":[]})
    );
    assert_eq!(fs::read(output.join("trial.response.json")).unwrap(), raw);
    assert!(
        receipts
            .request("trial", endpoint, &json!({"seed":2}))
            .unwrap_err()
            .to_string()
            .contains("request differs")
    );
    fs::write(&response_path, br#"{"choices": [1]}"#).unwrap();
    assert!(
        receipts
            .request("trial", endpoint, &body)
            .unwrap_err()
            .to_string()
            .contains("response digest differs")
    );
}

#[test]
fn complete_payload_requires_all_owned_properties_and_correct_abstention() {
    let mut reference = reference();
    reference.complete_payload_references = vec!["Sample.X".into()];
    let claims = vec![
        grade(
            "Sample.X",
            "type",
            json!("signed integer"),
            &["S000043"],
            false,
            false,
        ),
        grade(
            "Sample.X",
            "unit",
            json!("millikelvin"),
            &["S000128"],
            false,
            false,
        ),
        grade(
            "Sample.X",
            "presence",
            json!("required"),
            &["S000128"],
            false,
            false,
        ),
        grade("Sample.X", "fixed_reading", Value::Null, &[], false, false),
    ];
    let runs =
        |claims: &[Value]| [json!({"mode":"message-dossier","claims":claims,"extra_claims":[]})];
    let payload = |claims: &[Value]| {
        reference.payload_results(&runs(claims)).unwrap().unwrap()["message-dossier"]["Sample.X"]
            .clone()
    };
    assert_eq!(payload(&claims)["reference_satisfied"], true);
    let shortened = payload(&claims[..3]);
    assert_eq!(shortened["reference_satisfied"], false);
    assert_eq!(
        shortened["status_by_property"]["fixed_reading"],
        "missing_or_duplicate"
    );
}

#[test]
fn dossier_ablation_changes_only_original_excerpts() {
    let declaration = &SOURCE[43..128];
    let context = json!({"numbered_excerpts":[{"n":2,"text":declaration}], "selected_declaration":[declaration]});
    let prefix = "Return the declared outgoing fields.";
    let body = json!({"temperature":0, "messages":[{"role":"user","content":format!("{prefix}{CONTEXT_MARKER}{context}")}]});
    let (updated, fragment) = augment(&body, SOURCE, "Sample.X", (128, 203)).unwrap();
    let (before, after) = text(&updated["messages"][0]["content"])
        .unwrap()
        .split_once(CONTEXT_MARKER)
        .unwrap();
    let after: Value = serde_json::from_str(after).unwrap();
    assert_eq!(before, prefix);
    assert_eq!(updated["temperature"], body["temperature"]);
    assert_eq!(
        after["selected_declaration"],
        context["selected_declaration"]
    );
    assert_eq!(
        after["numbered_excerpts"][1],
        json!({"n":fragment,"text":&SOURCE[128..203]})
    );
    let (_, original) = text(&body["messages"][0]["content"])
        .unwrap()
        .split_once(CONTEXT_MARKER)
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(original).unwrap()["numbered_excerpts"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(augment(&body, SOURCE, "sample.X", (128, 203)).is_err());
}
