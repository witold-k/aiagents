// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

fn offer() -> Offer<'static> {
    Offer {
        context: "Source excerpts".into(),
        evidence: BTreeMap::from([("evidence:0:24", "Request uses code 0x49.")]),
    }
}

#[test]
fn normalizes_an_explicit_numeric_literal_after_two_agreeing_requests() {
    let offer = offer();
    let mut replies = [
        r#"{"encoding":"integer","token":"0x49","evidence":"evidence:0:24"}"#,
        "SUPPORTED",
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
        assert_eq!(assessment, IdentifierAssessment::Unresolved);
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
                    "UNSUPPORTED"
                }
                .into(),
            )
        })
        .unwrap();
    assert_eq!(assessment, IdentifierAssessment::Unresolved);
    assert_eq!(
        offer().interpret_with(|_, _| Err("transport error")),
        Err("transport error")
    );
}
