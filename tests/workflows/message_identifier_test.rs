// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

fn offer() -> Offer<'static> {
    Offer {
        context: "Source excerpts".into(),
        evidence: BTreeMap::from([("evidence:0:24", "Request uses code 0x49.")]),
        row_cells: BTreeMap::new(),
        headers: BTreeMap::new(),
        names: BTreeSet::new(),
        operative_evidence: BTreeSet::new(),
        catalogue_evidence: BTreeSet::new(),
    }
}

#[test]
fn reviewed_catalogue_reuses_authority_but_still_checks_literal_meaning() {
    let evidence = "evidence:30:31";
    let offer = Offer {
        context: "Original table excerpt".into(),
        evidence: BTreeMap::from([(evidence, "7")]),
        headers: BTreeMap::from([(evidence, BTreeSet::from(["evidence:5:16"]))]),
        catalogue_evidence: BTreeSet::from([evidence]),
        ..offer()
    };
    for (role, expected) in [("message_discriminator", true), ("count", false)] {
        let assessment = offer
            .interpret_with(|prompt, _| {
                Ok::<_, ()>(match prompt {
                    INTERPRET => {
                        r#"{"encoding":"integer","token":"7","evidence":"evidence:30:31"}"#.into()
                    }
                    CATALOGUE_MEANING => serde_json::json!({"literal_role":role}).to_string(),
                    _ => panic!("the catalogue already has an authority review"),
                })
            })
            .unwrap();
        assert_eq!(
            matches!(assessment, IdentifierAssessment::ModelSupported { .. }),
            expected
        );
        assert!(offer.validates(&assessment));
    }
}

#[test]
fn normalizes_an_explicit_numeric_literal_after_two_agreeing_requests() {
    let offer = offer();
    let mut replies = [
        r#"{"encoding":"integer","token":"0x49","evidence":"evidence:0:24"}"#,
        r#"{"source_role":"current_definition","literal_role":"message_discriminator"}"#,
    ]
    .into_iter();
    let assessment = offer
        .interpret_with(|_, _| Ok::<_, ()>(replies.next().unwrap().into()))
        .unwrap();
    assert!(matches!(
        assessment,
        IdentifierAssessment::ModelSupported {
            value: Literal::Integer(73),
            ..
        }
    ));
    assert!(offer.validates(&assessment));
    assert!(replies.next().is_none());
}

#[test]
fn unmatched_evidence_or_substrings_never_reach_semantic_verification() {
    for reply in [
        r#"{"encoding":"integer","token":"49","evidence":"evidence:0:24"}"#,
        r#"{"encoding":"integer","token":"0x49","evidence":"evidence:10:17"}"#,
        r#"{"encoding":"integer","token":"0x49","evidence":"evidence:0:24","extra":false}"#,
    ] {
        let assessment = offer()
            .interpret_with(|prompt, _| {
                assert_eq!(prompt, INTERPRET);
                Ok::<_, ()>(reply.into())
            })
            .unwrap();
        let expected = if reply.contains("extra") {
            IdentifierIssue::NoProposal
        } else {
            IdentifierIssue::InvalidLiteralEvidence
        };
        assert_eq!(
            assessment,
            IdentifierAssessment::Unresolved { issue: expected }
        );
    }
}

#[test]
fn exact_source_text_does_not_override_verification_or_transport_failure() {
    let propose = r#"{"encoding":"text","token":"Request","evidence":"evidence:0:24"}"#;
    let assessment = offer()
        .interpret_with(|prompt, _| {
            Ok::<_, ()>(
                if prompt == INTERPRET {
                    propose
                } else {
                    r#"{"source_role":"example","literal_role":"message_discriminator"}"#
                }
                .into(),
            )
        })
        .unwrap();
    assert!(matches!(
        assessment,
        IdentifierAssessment::Unresolved {
            issue: IdentifierIssue::SourceAuthority {
                role: SourceRole::Example
            }
        }
    ));
    assert_eq!(
        offer().interpret_with(|_, _| Err("transport error")),
        Err("transport error")
    );
}

#[test]
fn table_interpretation_checks_case_and_same_column_header_evidence() {
    let offer = Offer {
        context: "Original table excerpts".into(),
        evidence: BTreeMap::from([("evidence:30:31", "c"), ("evidence:32:33", "C")]),
        names: BTreeSet::from(["C"]),
        operative_evidence: BTreeSet::new(),
        catalogue_evidence: BTreeSet::new(),
        row_cells: BTreeMap::from([("evidence:30:33", vec!["evidence:30:31", "evidence:32:33"])]),
        headers: BTreeMap::from([
            ("evidence:30:31", BTreeSet::from(["evidence:5:16"])),
            ("evidence:32:33", BTreeSet::from(["evidence:20:24"])),
        ]),
    };
    let wrong_case = r#"{"encoding":"text","token":"c","evidence":"evidence:30:31"}"#;
    let assessment = offer
        .interpret_with(|prompt, _| {
            assert_eq!(prompt, INTERPRET);
            Ok::<_, ()>(wrong_case.into())
        })
        .unwrap();
    assert_eq!(
        assessment,
        IdentifierAssessment::Unresolved {
            issue: IdentifierIssue::InvalidLiteralEvidence
        }
    );

    let propose_row = r#"{"encoding":"text","token":"C","evidence":"evidence:30:33"}"#;
    let mut assessment = offer
        .interpret_with(|prompt, context| {
            if prompt == INTERPRET {
                Ok::<_, ()>(propose_row.into())
            } else if prompt == VERIFY {
                assert!(context.contains("\"evidence\":\"evidence:32:33\""));
                assert!(
                    context.ends_with("MATCHED COLUMN HEADING EVIDENCE ID\n\"evidence:20:24\"")
                );
                Ok(serde_json::json!({
                    "source_role":"current_definition",
                    "literal_role":"message_discriminator"
                })
                .to_string())
            } else {
                assert_eq!(prompt, AUTHORITY);
                assert!(context.ends_with("SELECTED EVIDENCE ID\nevidence:32:33"));
                Ok("current_definition".into())
            }
        })
        .unwrap();
    assert!(matches!(
        assessment,
        IdentifierAssessment::ModelSupported { .. }
    ));
    assert!(offer.validates(&assessment));
    if let IdentifierAssessment::ModelSupported {
        header_evidence, ..
    } = &mut assessment
    {
        *header_evidence = Some("evidence:5:16".into());
    }
    assert!(!offer.validates(&assessment));
}
