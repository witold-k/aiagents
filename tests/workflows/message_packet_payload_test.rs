// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

#[test]
fn admits_nonempty_packet_encoding_only_with_exact_byte_evidence() {
    let source = "A nonempty ASCII body ends with 0x1e, which counts toward its length in bytes.";
    let span = 0..source.len();
    let offer = Offer {
        source,
        excerpts: BTreeMap::from([(evidence_id(&span), span)]),
        subject: None,
        encoding: None,
        direction: PayloadDirection::Outgoing,
        empty: false,
    };
    let propose = |terminator| {
        offer
            .interpret_with(TARGET, &mut Vec::new(), |prompt, context| {
                assert!(context.contains(source));
                Ok::<_, ()>(if prompt == EXTRACT {
                    serde_json::json!({"encoding":"ASCII", "terminator":terminator,
                    "length_includes_terminator":true, "evidence":[1]})
                    .to_string()
                } else {
                    assert_eq!(prompt, VERIFY);
                    r#"{"entailed":true}"#.into()
                })
            })
            .unwrap()
    };
    assert!(matches!(
        propose(30).records[RECORD].finding.supported_fact(),
        Some(Fact::LengthDelimitedPayload {
            terminator: 30,
            length_includes_terminator: true,
            ..
        })
    ));
    assert!(propose(1).records.is_empty());
}

#[test]
fn local_packet_cache_binding_tracks_transitive_payload_dependencies() {
    let subject = message_formalization::subject("entity:1");
    let contract = format!("{subject}:payload_contract");
    let cardinality = format!("{subject}:cardinality");
    let record = |dependency: Option<String>, issue: &str| Record {
        evidence: BTreeSet::new(),
        requires: dependency.into_iter().collect(),
        finding: Finding::Unknown {
            issue: issue.into(),
        },
    };
    let shared = record(None, "shared");
    let offer = message_wire::WireOffer::PacketPayload(Offer {
        source: "",
        excerpts: BTreeMap::new(),
        subject: Some(subject),
        encoding: Some(&shared),
        direction: PayloadDirection::Outgoing,
        empty: false,
    });
    let mut ir = SemanticIr {
        position_reviews: None,
        schema_version: PROJECTED_MESSAGE_SCHEMA_VERSION,
        document: Document {
            name: "packet.md".into(),
            source_fingerprint: String::new(),
            source_bytes: 0,
        },
        graph: Builder::default().finish(),
        message_index: None,
        message_semantics: BTreeMap::from([
            (RECORD.into(), shared.clone()),
            (contract, record(Some(cardinality.clone()), "contract")),
            (cardinality.clone(), record(None, "cardinality")),
            ("unrelated".into(), record(None, "other source item")),
        ]),
    };
    let initial = offer.admission_fingerprint(&ir);
    let initial_attempt = offer.attempt_fingerprint(&ir);
    ir.message_semantics.insert(
        "unrelated".into(),
        record(None, "new unrelated interpretation"),
    );
    assert_eq!(offer.admission_fingerprint(&ir), initial);
    assert_eq!(offer.attempt_fingerprint(&ir), initial_attempt);
    ir.message_semantics
        .insert(cardinality, record(None, "changed payload cardinality"));
    assert_ne!(offer.admission_fingerprint(&ir), initial);
    assert_ne!(offer.attempt_fingerprint(&ir), initial_attempt);
}
