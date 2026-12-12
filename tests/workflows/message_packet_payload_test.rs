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
            .interpret_with(TARGET, |prompt, context| {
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
