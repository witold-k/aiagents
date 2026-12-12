// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

#[test]
fn explicit_packet_slots_keep_whole_payload_shape() {
    let values = BTreeSet::from(["amber".into(), "green".into()]);
    let required = PacketPayload::Enumeration {
        values: &values,
        optional: false,
    };
    let optional = PacketPayload::Enumeration {
        values: &values,
        optional: true,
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
