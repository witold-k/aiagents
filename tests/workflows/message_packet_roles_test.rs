// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

#[test]
fn direction_binds_each_value_to_its_own_label() {
    let source = "## Direction\nOne bit codes both directions.\n- 0x0: request\n- 0x1: reply";
    assert!(role_supported_by_clause(
        &PacketRoleMeaning::Direction {
            request: 0,
            response: 1
        },
        source
    ));
    assert!(!role_supported_by_clause(
        &PacketRoleMeaning::Direction {
            request: 1,
            response: 0
        },
        source
    ));
    let conflicting = format!("{source}\n- 0x0: response");
    assert!(!role_supported_by_clause(
        &PacketRoleMeaning::Direction {
            request: 0,
            response: 1
        },
        &conflicting
    ));
}

#[test]
fn success_is_distinguished_from_other_status_values() {
    let source = "## Status\n- ACK count: 15\n- 0x0f: timeout\n- success: 0x0a";
    assert!(role_supported_by_clause(
        &PacketRoleMeaning::ResponseStatus { success: 10 },
        source
    ));
    assert!(!role_supported_by_clause(
        &PacketRoleMeaning::ResponseStatus { success: 15 },
        source
    ));
}

#[test]
fn supported_legacy_numbers_are_not_current_versions() {
    let source = "## Version 5\nThe current version is 3. Legacy version 2 is accepted.";
    assert!(role_supported_by_clause(
        &PacketRoleMeaning::Version { current: 3 },
        source
    ));
    assert!(!role_supported_by_clause(
        &PacketRoleMeaning::Version { current: 2 },
        source
    ));
    assert!(!role_supported_by_clause(
        &PacketRoleMeaning::Version { current: 5 },
        source
    ));
}

#[test]
fn nonconstant_roles_require_their_own_defining_clauses() {
    let clauses = [
        "## Selector\nThe field identifies the command.",
        "## Correlation\nA sequence number matches commands and responses. The reply should echo it.",
        "## Size\nThe payload length gives the number of octets.",
    ];
    let roles = [
        PacketRoleMeaning::CommandCode {},
        PacketRoleMeaning::Sequence {},
        PacketRoleMeaning::PayloadLength {},
    ];
    for (role_index, role) in roles.iter().enumerate() {
        for (clause_index, clause) in clauses.iter().enumerate() {
            assert_eq!(
                role_supported_by_clause(role, clause),
                role_index == clause_index,
                "{role:?} with {clause:?}"
            );
        }
    }
}

#[test]
fn competing_command_roles_do_not_erase_a_reviewed_length_role() {
    let role = |meaning, evidence: &str| PacketRole {
        meaning,
        evidence: evidence.into(),
        segments: Vec::new(),
    };
    let mut issues = Vec::new();
    let remaining = without_conflicting_roles(
        vec![
            role(PacketRoleMeaning::CommandCode {}, "evidence:0:20"),
            role(PacketRoleMeaning::PayloadLength {}, "evidence:40:50"),
            role(PacketRoleMeaning::CommandCode {}, "evidence:60:72"),
        ],
        &mut issues,
    );
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].meaning, PacketRoleMeaning::PayloadLength {});
    assert_eq!(
        issues,
        [
            "packet_role/command_code/contradictory_interpretation/evidence:0:20",
            "packet_role/command_code/contradictory_interpretation/evidence:60:72",
        ]
    );
}
