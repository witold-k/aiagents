use super::*;
use serde_json::json;

#[test]
fn binds_negation_and_a_disconnected_condition_to_their_original_ranges() {
    let source = "Do not open the display.\nUnrelated records.\nWhile the room is occupied.";
    let condition = source.find("While").unwrap();
    let fragments = [0..24, condition..source.len()];
    let proposed = json!({
        "verdict":"fully_supported",
        "qualifications":[
            {"kind":"negation","interpretation":"Opening the display is prohibited","fragment":0,"quote":"Do not open"},
            {"kind":"condition","interpretation":"The rule applies during occupancy","fragment":1,"quote":"While the room is occupied"}
        ],
        "evidence":[{"fragment":0,"quote":"Do not open the display.","role":"operative"}]
    });
    let parsed: AssessmentResponse = serde_json::from_value(proposed.clone()).unwrap();
    let assessment = parsed.bind(&fragments, source).unwrap();
    assert!(assessment.supports_claim());
    assert!(assessment.validates_source(source));
    assert_eq!(assessment.qualifications[1].evidence.span.start, condition);
    assert_eq!(
        assessment.qualifications[0].kind,
        QualificationKind::Negation
    );

    let mut fabricated = proposed.clone();
    fabricated["qualifications"][1]["quote"] =
        json!("Do not open the display. While the room is occupied");
    let parsed: AssessmentResponse = serde_json::from_value(fabricated).unwrap();
    assert!(parsed.bind(&fragments, source).is_none());

    let mut unresolved = proposed;
    unresolved["qualifications"][1]["interpretation"] = serde_json::Value::Null;
    let parsed: AssessmentResponse = serde_json::from_value(unresolved).unwrap();
    let assessment = parsed.bind(&fragments, source).unwrap();
    assert_eq!(assessment.verdict, SemanticVerdict::FullySupported);
    assert_eq!(
        assessment.effective_verdict(),
        SemanticVerdict::PartiallySupported
    );
    assert_eq!(
        assessment.qualifications[1].status,
        QualificationStatus::Unresolved
    );
    assert!(!assessment.supports_claim());
}

#[test]
fn preserves_ambiguous_contradicted_and_insufficient_verdicts() {
    for (name, verdict) in [
        ("ambiguous", SemanticVerdict::Ambiguous),
        ("contradicted", SemanticVerdict::Contradicted),
        (
            "insufficient_evidence",
            SemanticVerdict::InsufficientEvidence,
        ),
    ] {
        let response: AssessmentResponse = serde_json::from_value(json!({
            "verdict":name, "qualifications":[], "evidence":[]
        }))
        .unwrap();
        let assessment = response.bind(&[], "").unwrap();
        assert_eq!(assessment.verdict, verdict);
        assert!(!assessment.supports_claim());
    }
    for response in [
        json!({"verdict":"fully_supported"}),
        json!({"verdict":"fully_supported", "qualifications":null}),
    ] {
        let response: AssessmentResponse = serde_json::from_value(response).unwrap();
        let assessment = response.bind(&[], "").unwrap();
        assert_eq!(assessment.verdict, SemanticVerdict::FullySupported);
        assert_eq!(
            assessment.effective_verdict(),
            SemanticVerdict::PartiallySupported
        );
        assert_eq!(
            assessment.qualification_completeness,
            QualificationCompleteness::Unresolved
        );
    }
}

#[test]
fn quantitative_qualifications_bind_through_the_generic_evidence_contract() {
    let source = "The allowable mass is 5 to 9 kilograms.";
    let response: AssessmentResponse = serde_json::from_value(json!({
        "verdict":"fully_supported","evidence":[],
        "qualifications":[
            {"kind":"range","interpretation":"An inclusive mass range from five to nine","fragment":0,"quote":"5 to 9"},
            {"kind":"unit","interpretation":"The range is measured in kilograms","fragment":0,"quote":"kilograms"}
        ]
    })).unwrap();
    let fragment = 0..source.len();
    let assessment = response
        .bind(std::slice::from_ref(&fragment), source)
        .unwrap();
    assert!(assessment.supports_claim());
    assert_eq!(
        assessment.qualifications[0].kind,
        QualificationKind::ValueRange
    );
    assert_eq!(
        assessment.qualifications[1].kind,
        QualificationKind::MeasurementUnit
    );
}

#[test]
fn recovers_only_unambiguous_review_wrappers_without_losing_verdicts() {
    let answer = r#"```json
[{"verdict":"contradicted","qualifications":[],"evidence":[]}]
```"#;
    let review: AssessmentResponse = parse_review(answer).unwrap();
    assert_eq!(
        review.bind(&[], "").unwrap().verdict,
        SemanticVerdict::Contradicted
    );

    let invalid = [
        r#"[{"verdict":"illustrative","qualifications":[],"evidence":[]}]"#,
        r#"[{"verdict":"unsupported","verdict":"fully_supported","qualifications":[],"evidence":[]}]"#,
        r#"[{"verdict":"unsupported","qualifications":[],"evidence":[]},{"verdict":"fully_supported","qualifications":[],"evidence":[]}]"#,
        r#"{"verdict":"fully_supported","qualifications":["#,
        "```json\n{\"verdict\":\"unsupported\",\"qualifications\":[],\"evidence\":[]}\n```\n```json\n{\"verdict\":\"fully_supported\",\"qualifications\":[],\"evidence\":[]}\n```",
    ];
    for response in invalid {
        assert!(
            parse_review::<AssessmentResponse>(response).is_err(),
            "{response}"
        );
    }
}

#[test]
fn omits_only_optional_proof_and_withholds_support_for_inconsistent_qualifications() {
    let source = "Keep the vessel closed until cooled.";
    let span = 0..source.len();
    let spans = std::slice::from_ref(&span);
    let response: AssessmentResponse = parse_review(r#"{
        "verdict":"fully_supported",
        "qualification_completeness":"verified_explicit",
        "qualifications":[{"kind":"condition","fragment":0,"quote":"until cooled","interpretation":"Cooling ends the restriction"}]
    }"#).unwrap();
    let assessment = response.bind(spans, source).unwrap();
    assert_eq!(assessment.verdict, SemanticVerdict::FullySupported);
    assert_eq!(assessment.qualifications[0].evidence.quote, "until cooled");
    assert!(assessment.evidence.is_empty());

    let response: AssessmentResponse = parse_review(r#"{
        "verdict":"fully_supported","qualification_completeness":"verified_explicit","qualifications":[],"evidence":[]
    }"#).unwrap();
    let assessment = response.bind(&[], source).unwrap();
    assert_eq!(
        assessment.qualification_completeness,
        QualificationCompleteness::Incomplete
    );
    assert!(!assessment.supports_claim());
}

#[test]
fn repairs_a_unique_original_index_and_rejects_competing_locations() {
    let source = "5 L per vessel\nUnrelated passage\nWhile the room is occupied";
    let span = source.find("While").unwrap()..source.len();
    let fragments = [0..14, span.clone(), span.clone()];
    let answer = r#"{"verdict":"fully_supported","qualifications":[{
        "kind":"condition","fragment":91,"quote":"While the room is occupied","interpretation":"Occupancy limits use"
    }]}"#;
    let review: AssessmentResponse = parse_review(answer).unwrap();
    let assessment = review.bind(&fragments, source).unwrap();
    assert_eq!(
        assessment.qualification_completeness,
        QualificationCompleteness::VerifiedExplicit
    );
    assert_eq!(assessment.qualifications[0].evidence.span, span);

    let source = format!("{source}\nWhile the room is occupied");
    let last = source.rfind("While").unwrap()..source.len();
    let review: AssessmentResponse = parse_review(answer).unwrap();
    assert!(review.bind(&[span, last], &source).is_none());
}

#[test]
fn additional_evidence_marked_as_a_condition_requires_a_typed_qualification() {
    let source = "Keep the vessel closed until cooled.";
    let span = 0..source.len();
    let response: AssessmentResponse = parse_review(
        r#"{
        "verdict":"fully_supported","qualifications":[],
        "evidence":[{"fragment":0,"role":"condition","quote":"until cooled"}]
    }"#,
    )
    .unwrap();
    let assessment = response.bind(std::slice::from_ref(&span), source).unwrap();
    assert_eq!(assessment.verdict, SemanticVerdict::FullySupported);
    assert_eq!(
        assessment.effective_verdict(),
        SemanticVerdict::PartiallySupported
    );
    assert_eq!(
        assessment.qualification_completeness,
        QualificationCompleteness::Incomplete
    );
    assert_eq!(assessment.evidence[0].quote, "until cooled");
}

#[test]
fn distinguishes_empty_absent_unresolved_and_source_only_qualifications() {
    let source = "The drain remains closed until the sensor cools.";
    let span = 0..source.len();
    let fragments = std::slice::from_ref(&span);
    for (response, expected) in [
        (json!([]), QualificationCompleteness::Unresolved),
        (json!(null), QualificationCompleteness::Unresolved),
        (json!("source_only"), QualificationCompleteness::SourceOnly),
        (json!("incomplete"), QualificationCompleteness::Incomplete),
    ] {
        let reply: AssessmentResponse = serde_json::from_value(json!({
            "verdict": "fully_supported",
            "qualifications": response,
        }))
        .unwrap();
        let assessment = reply.bind(fragments, source).unwrap();
        assert_eq!(assessment.qualification_completeness, expected);
        assert!(assessment.qualifications.is_empty());
        assert_eq!(assessment.verdict, SemanticVerdict::FullySupported);
        assert_eq!(
            assessment.effective_verdict(),
            SemanticVerdict::PartiallySupported
        );
    }

    let reply: AssessmentResponse =
        parse_review(r#"{"verdict":"fully_supported","qualifications":"none"}"#).unwrap();
    let assessment = reply.bind(&[], "").unwrap();
    assert_eq!(
        assessment.qualification_completeness,
        QualificationCompleteness::VerifiedAbsence,
    );
    assert!(assessment.supports_claim());
}
