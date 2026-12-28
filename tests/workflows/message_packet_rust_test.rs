// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

#[test]
fn explicit_packet_slots_keep_whole_payload_shape() {
    let values = BTreeSet::from(["amber".into(), "green".into()]);
    let required = PacketPayload::Enumeration {
        record: "test:payload",
        values: &values,
        optional: false,
        case_sensitive: true,
    };
    let optional = PacketPayload::Enumeration {
        record: "test:payload",
        values: &values,
        optional: true,
        case_sensitive: true,
    };
    assert!(braced_payload_matches("ASCII {amber, green}", &required));
    assert!(braced_payload_matches("{green}", &required));
    assert!(braced_payload_matches("{amber or green} or {}", &optional));
    assert!(!braced_payload_matches("{amber or green} or {}", &required));
    assert!(!braced_payload_matches(
        "{state, explanation}; state {amber, green}",
        &required
    ));
    assert!(!braced_payload_matches("{or}", &required));
    assert!(braced_payload_matches("{}", &PacketPayload::Empty));
    assert!(!braced_payload_matches(
        "{} or {amber}",
        &PacketPayload::Empty
    ));
}

#[test]
fn independent_transport_verification_checks_all_octets_and_frame_boundaries() {
    use crate::workflows::message_semantics::{EscapePlacement, OctetSubstitution, PacketRule};
    use message_wire_rust::{CodecVerification, verify_codec};
    const SOURCE: &str = "The receiver should silently ignore an END with no corresponding message. To receive a message:\n0x99 0xa2 becomes 0x83\n0x99 0xa3 becomes 0x82\n0x99 0xa4 becomes 0x99\nReceive the final END (0x82) byte.";
    let mut builder = Builder::default();
    let evidence = BTreeSet::from([builder.fragment(0..SOURCE.len(), SOURCE).unwrap()]);
    let ir = SemanticIr {
        position_reviews: None,
        schema_version: PACKET_STREAM_CODEC_SCHEMA_VERSION,
        document: Document {
            name: "transport.md".into(),
            source_fingerprint: "source".into(),
            source_bytes: SOURCE.len(),
        },
        graph: builder.finish(),
        message_index: None,
        message_semantics: BTreeMap::from([(
            message_packet_rules::STREAM_RECORD.into(),
            Record {
                evidence: evidence.clone(),
                requires: BTreeSet::new(),
                finding: Finding::Reviewed {
                    fact: Fact::PacketRules {
                        subject: "document".into(),
                        rules: vec![PacketRule {
                            evidence,
                            rule: PacketRuleKind::EscapedEnvelope {
                                scheme: "byte envelope".into(),
                                delimiter: 0x82,
                                escape: 0x99,
                                substitutions: [(0x83, 0xa2), (0x82, 0xa3), (0x99, 0xa4)]
                                    .into_iter()
                                    .map(|(original, escaped)| OctetSubstitution {
                                        original,
                                        escaped,
                                    })
                                    .collect(),
                                initial_delimiter_optional: true,
                                placement: Some(EscapePlacement::WholePacketThenDelimiter),
                            },
                        }],
                    },
                },
            },
        )]),
    };
    let outgoing = generate_envelope(&ir, true, false).unwrap().standalone();
    assert_eq!(
        verify_codec(&ir, "document", "escaped_stream_envelope", &outgoing),
        CodecVerification::Verified
    );
    let codec = generate_envelope(&ir, true, true).unwrap().standalone();
    let verify = |rust: &str| verify_codec(&ir, "document", "escaped_stream_frame_codec", rust);
    assert_eq!(verify(&codec), CodecVerification::Verified);
    for (contract, changed) in [
        ("(130, 163)", "(130, 166)"),
        ("if data.len() == maximum", "if data.len() > maximum"),
        (
            "encoded.last() != Some(&self.delimiter)",
            "encoded.is_empty()",
        ),
    ] {
        assert!(codec.contains(contract), "{contract}");
        assert_eq!(
            verify(&codec.replace(contract, changed)),
            CodecVerification::BehaviorFailed
        );
    }
}

#[test]
fn shared_binary_segments_preserve_multibyte_order_and_adjacent_bits() {
    let source = [INSERT, REQUEST_DECODE_FIELDS].concat();
    let cases = r#"
        let high_first = [(0, 0, 8), (1, 0, 8)];
        let low_first = [(1, 0, 8), (0, 0, 8)];
        let packed = [(0, 4, 4), (1, 0, 8)];
        for (segments, bytes, value) in [
            (&high_first, [0x81, 0x07], 0x8107),
            (&low_first, [0x07, 0x81], 0x8107),
            (&packed, [0x10, 0x07], 0x0107),
        ] {
            let mut start = [0; 2];
            insert(&mut start, value, segments);
            assert_eq!(start, bytes);
            assert_eq!(read(&bytes, segments), value);
        }
        let mut bytes = [0x05, 0x00];
        insert(&mut bytes, 0x0fff, &packed);
        assert_eq!(bytes, [0xf5, 0xff]);
        assert_eq!(read(&bytes, &packed), 0x0fff);
    "#;
    // The independently fixed byte vectors cover both valid encode and decode.
    let rust = format!("{source}\npub fn verify() {{ {cases} }}");
    assert_eq!(
        message_wire_rust::execute_assertions(Some("verify();"), &rust),
        message_wire_rust::CodecVerification::Verified
    );
}
