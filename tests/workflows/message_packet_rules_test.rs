// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

#[test]
fn example_payload_value_does_not_establish_a_limit() {
    let source = "payload uses digits. the maximum length is 12. for example, send 72.";
    assert_eq!(payload_limit(source), BTreeSet::from([12]));
    assert!(payload_limit("the example payload value is 72.").is_empty());
}

#[test]
fn empty_terminator_keeps_distinct_modalities() {
    let omitted = "if payload length is 0, the terminator is omitted.";
    let optional = "when empty, the terminator may be included or omitted.";
    let required = "when empty, the terminator must be included.";
    for (source, expected) in [
        (omitted, EmptyTerminator::Omitted),
        (optional, EmptyTerminator::Optional),
        (required, EmptyTerminator::Required),
    ] {
        for policy in [
            EmptyTerminator::Omitted,
            EmptyTerminator::Optional,
            EmptyTerminator::Required,
        ] {
            assert_eq!(empty_terminator_policy(source, policy), policy == expected);
        }
    }
    assert!(!empty_terminator_policy(
        "the terminator is omitted for historical frames.",
        EmptyTerminator::Omitted
    ));
}

#[test]
fn integrity_reference_constrains_width_and_complete_coverage() {
    let source = "the checksum uses sixteen bits. see appendix 8 for standard x. it covers all preceding octets of the checksum input.";
    assert!(integrity_clause(source, 16, "standard x"));
    assert!(!integrity_clause(source, 8, "standard x"));
    assert!(!integrity_clause(
        "the 16 bit checksum (standard x) covers all preceding bytes except the header.",
        16,
        "standard x"
    ));
    assert!(!integrity_clause(
        "this 16 bit checksum is illustrated in the standard x example.",
        16,
        "standard x"
    ));
}

#[test]
fn outgoing_stream_pairs_require_the_written_order_and_prefix() {
    let source = "optionally send an initial 0x82. 0x83 becomes 0x99 0xa2. 0x82 becomes 0x99 0xa3.";
    let actual = OctetSubstitution {
        original: 0x83,
        escaped: 0xa2,
    };
    let swapped = OctetSubstitution {
        original: 0x83,
        escaped: 0xa3,
    };
    assert!(stream_mapping(source, 0x99, &actual));
    assert!(!stream_mapping(source, 0x99, &swapped));
    assert!(!stream_mapping(source, 0x82, &actual));
    assert!(stream_prefix_policy(source, true));
    assert!(!stream_prefix_policy(source, false));
}

#[test]
fn explicit_outgoing_capability_does_not_consume_a_response_or_alternative() {
    let source = "This command is only used for controllers with a redundant oscillator. Reply with a timeout. The response is only used with a state flag.";
    assert_eq!(
        outgoing_capabilities(source).collect::<Vec<_>>(),
        ["redundant oscillator"]
    );
    assert_eq!(
        outgoing_capabilities("This request is only sent with a latch or a relay.").count(),
        0
    );
    assert_eq!(
        outgoing_capabilities("The reply to this command is only used with a relay.").count(),
        0
    );
}

#[test]
fn stream_contract_requires_an_explicit_trailer_and_pre_escape_integrity() {
    let source = "## RFC 1055 SLIP\nOptionally send an initial END (0xc0) byte.\n0xc0 becomes 0xdb 0xdc\n0xdb becomes 0xdb 0xdd\nAny other value is unchanged.\nSend the final END (0xc0) byte. The final END byte does not count toward length or FCS.\nApply the substitutions after constructing the message, so that FCS is unaffected.";
    let rule = complete_stream_rule(source).expect("all outgoing clauses are explicit");
    assert!(matches!(
        rule,
        PacketRuleKind::EscapedEnvelope {
            delimiter: 0xc0,
            escape: 0xdb,
            initial_delimiter_optional: true,
            placement: Some(EscapePlacement::WholePacketThenDelimiter),
            ..
        }
    ));
    assert!(complete_stream_rule(&source.replace("Send the final END (0xc0) byte.", "")).is_none());
    assert!(
        complete_stream_rule(&source.replace("after constructing", "before constructing"))
            .is_none()
    );
    assert!(complete_stream_rule(&source.replace("does not count", "counts")).is_none());
}

#[test]
fn transaction_numbers_bind_to_timing_roles() {
    let source = "if the recipient sees more than 3 seconds elapsed between octets, it should time out. the server should send response code 0x09. the client must wait for a response before sending another message. if no response is received within 7 seconds, the client should time out. during a file transfer, the server should time out within 40 seconds.";
    let supported = timing_rules(source);
    assert_eq!(
        supported,
        [
            PacketRuleKind::InterOctetTimeout {
                seconds: 3,
                response_code: 9,
                comparison: Some(TimeoutComparison::StrictlyGreater),
            },
            PacketRuleKind::StopAndWait {},
            PacketRuleKind::ResponseTimeout { seconds: 7 },
        ]
    );
    assert!(
        !timing_rules(&source.replace("more than", "at most"))
            .iter()
            .any(|rule| matches!(rule, PacketRuleKind::InterOctetTimeout { .. }))
    );
}

#[test]
fn sequence_clause_preserves_order_modality_and_explicit_rollover() {
    let source = "the sequence number starts with 2 for the initial message and is incremented by 3. after the value reaches 0x03 0xff, it wraps to 0x00 0x02. the response should echo the sequence number.";
    assert_eq!(
        sequence_rule(source),
        Some(PacketRuleKind::Sequence {
            initial: 2,
            increment: 3,
            echo_in_response: true,
            echo_modality: Some(Modality::Should),
        })
    );
    assert_eq!(
        rollover_rules(source).collect::<Vec<_>>(),
        [PacketRuleKind::SequenceRollover {
            maximum: 1023,
            wraps_to: 2
        }]
    );
    assert!(sequence_rule(&source.replace("should echo", "should not echo")).is_none());
}

#[test]
fn command_statuses_are_bound_to_the_capability_and_response_slot() {
    let source = "This command is only sent to a device with a backup clock. For devices without a backup clock, \"Unavailable\" (0xa) or \"Unknown\" (0xb) are acceptable responses. Response payload is optional. Example status (0x4) appears here.";
    let supported = explicit_command_rules(source, Some(true));
    assert_eq!(
        supported,
        [
            PacketRuleKind::DeviceCapability {
                capability: "backup clock".into(),
                unsupported_response_codes: BTreeSet::from([10, 11]),
            },
            PacketRuleKind::ResponsePayload { optional: true },
        ]
    );
    assert!(unsupported_statuses(source, "primary clock").is_none());
    assert!(!response_presence("The request payload is optional.", true));
}

#[test]
fn stream_receive_requires_inverse_pairs_and_the_empty_delimiter_rule() {
    let source = "The receiver should silently ignore an END with no corresponding message. To receive a message:\n0x99 0xa2 becomes 0x83\n0x99 0xa3 becomes 0x82\nReceive the final END (0x82) byte.";
    let substitutions = [
        OctetSubstitution {
            original: 0x83,
            escaped: 0xa2,
        },
        OctetSubstitution {
            original: 0x82,
            escaped: 0xa3,
        },
    ];
    assert!(complete_envelope_receive(
        source,
        0x82,
        0x99,
        &substitutions
    ));
    assert!(!complete_envelope_receive(
        source,
        0x83,
        0x99,
        &substitutions
    ));
    assert!(!complete_envelope_receive(
        &source.replace("ignore an END", "return an END"),
        0x82,
        0x99,
        &substitutions,
    ));
    assert!(!complete_envelope_receive(
        &source.replace("0x99 0xa3 becomes 0x82", "0x99 0xa3 becomes 0x83"),
        0x82,
        0x99,
        &substitutions,
    ));
}
