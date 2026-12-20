// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

#[test]
fn scope_states_distinguish_applicability_assurance_and_readiness() {
    let text = json!({"wire_applicability": "resolved", "framing": "missing"});
    let no_binary_evidence = json!({"request_payload_structure": "missing"});
    let excluded_binary = json!({"request_payload_structure": "not_applicable", "payload_encoding": "not_applicable"});
    assert_eq!(
        scope_status("text_frame_codec", &text, false),
        ScopeStatus::Blocked
    );
    assert_eq!(
        scope_status("application_request", &no_binary_evidence, false),
        ScopeStatus::ApplicabilityUnknown
    );
    assert_eq!(
        scope_status("application_request", &excluded_binary, false),
        ScopeStatus::NotApplicable
    );
    assert_eq!(
        scope_status(
            "text_frame_codec",
            &json!({"wire_applicability": "assurance_required"}),
            false
        ),
        ScopeStatus::Blocked
    );
    assert_eq!(
        scope_status("text_frame_codec", &text, true),
        ScopeStatus::Ready
    );
}

#[test]
fn same_document_can_report_text_and_binary_applicability_independently() {
    let text = json!({"wire_applicability": "resolved"});
    let packet = json!({"payload_encoding": "resolved", "integrity": "unresolved"});
    assert_eq!(
        scope_status("text_frame_codec", &text, true),
        ScopeStatus::Ready
    );
    assert_eq!(
        scope_status("application_success_response", &packet, false),
        ScopeStatus::Blocked
    );
    assert_eq!(
        scope_status("text_frame_codec", &packet, false),
        ScopeStatus::ApplicabilityUnknown
    );
}

#[test]
fn explicit_source_exclusion_is_local_and_keeps_mixed_format_evidence() {
    let clause = "Binary application framing is not supported.";
    let evidence = format!("evidence:0:{}", clause.len());
    let mut builder = Builder::default();
    builder.node(DOCUMENT, NodeData::DocumentScope).unwrap();
    builder.node("entity:1", NodeData::Entity).unwrap();
    builder.node("entity:2", NodeData::Entity).unwrap();
    builder
        .node(
            &evidence,
            NodeData::Evidence {
                span: 0..clause.len(),
                quote: clause.into(),
            },
        )
        .unwrap();
    builder
        .node(
            "assertion:0:0",
            NodeData::Assertion {
                statement: clause.into(),
                origin: FactOrigin::ExtractedAssertion,
                status: Verification::Supported,
                assessed_verdict: Some(SemanticVerdict::FullySupported),
                qualification_completeness: QualificationCompleteness::VerifiedAbsence,
                content_role: Some(ContentRole::CurrentRule),
                reviewed_scope: Some(SharedApplicability::Entity),
                applicability: ApplicabilityKind::Entities,
            },
        )
        .unwrap();
    builder.edge(
        "assertion:0:0",
        "entity:1",
        EdgeKind::Applicability { verified: true },
    );
    builder.edge(
        "assertion:0:0",
        &evidence,
        EdgeKind::Evidence {
            role: EvidenceRole::Operative,
            declaration: None,
        },
    );
    let packet = |entity: &str| {
        let id = message_wire::record_id(&format!("{}{entity}", message_packet_payload::PREFIX));
        let record = Record {
            evidence: BTreeSet::new(),
            requires: BTreeSet::new(),
            finding: Finding::ModelSupported {
                fact: Fact::LengthDelimitedPayloadUse {
                    message: message_formalization::subject(entity),
                    encoding: message_packet_payload::RECORD.into(),
                },
            },
        };
        (id, record)
    };
    let mut ir = SemanticIr {
        schema_version: PROJECTED_MESSAGE_SCHEMA_VERSION,
        document: Document {
            name: "mixed.md".into(),
            source_bytes: clause.len(),
            source_fingerprint: String::new(),
        },
        graph: builder.finish(),
        message_index: None,
        message_semantics: BTreeMap::from([packet("entity:2")]),
    };
    let assess = |ir: &SemanticIr, entity, scope, allow| {
        let batch = Batch {
            requested_scope: None,
            master_snapshot: "test_snapshot",
            ir,
            destination: Path::new("unused"),
            allow,
            status_policy: None,
            modules: String::new(),
            krate: message_rust_crate::Crate::default(),
            total_artifacts: 0,
            verification_counts: BTreeMap::new(),
            ready_message_scopes: 0,
            blockers: BTreeMap::new(),
            scope_statuses: BTreeMap::new(),
            shared_contract_consumers: BTreeMap::new(),
        };
        let mut requirements = json!({});
        let witness = batch.assess_format_exclusion(
            entity,
            scope,
            "request",
            Some(&format_exclusions(&ir.graph)),
            &mut requirements,
        );
        (scope_status(scope, &requirements, false), witness)
    };
    let excluded = assess(&ir, "entity:1", "application_request", true);
    assert_eq!(
        excluded,
        (ScopeStatus::NotApplicable, BTreeSet::from([evidence]))
    );
    assert_eq!(
        assess(&ir, "entity:2", "application_request", true),
        (ScopeStatus::ApplicabilityUnknown, BTreeSet::new())
    );
    assert_eq!(
        assess(&ir, "entity:1", "text_frame_codec", true),
        (ScopeStatus::ApplicabilityUnknown, BTreeSet::new())
    );
    assert_eq!(
        assess(&ir, "entity:1", "application_request", false).0,
        ScopeStatus::Blocked
    );
    ir.message_semantics.extend([packet("entity:1")]);
    assert_eq!(
        assess(&ir, "entity:1", "application_request", true),
        (ScopeStatus::Blocked, excluded.1)
    );
    for ambiguous in [
        "Binary application frames are not supported unless requested.",
        "Binary frames are not supported by this transport.",
        "A previous version did not support binary application framing.",
        "Binary application framing is supported.",
    ] {
        assert!(explicit_format_exclusion(ambiguous).is_none());
    }
}

#[test]
fn coverage_reports_actual_applicability_and_verification_outcomes() {
    let scopes = json!({
        "binary": {"status": "not_applicable", "ready": false},
        "behavior": {"status": "applicability_unknown", "ready": false},
        "payload": {"status": "blocked", "primary_blocker": "payload_contract"},
        "encoder": {
            "status": "blocked", "independent_verification": "behavior_failed",
            "diagnostic_artifact": {"file": "diagnostic_encoder.rs"}
        },
        "response": {
            "status": "ready", "independent_verification": "compiler_unavailable",
            "artifact": {"file": "response.rs"}
        }
    });
    let mut rendered = String::new();
    render_scopes(&mut rendered, &scopes);
    assert!(rendered.contains("not applicable — binary"));
    assert!(rendered.contains("applicability unknown — behavior"));
    assert!(rendered.contains("`payload` blocked by payload_contract"));
    assert!(rendered.contains("verification behavior_failed; diagnostic `diagnostic_encoder.rs`"));
    assert!(rendered.contains("generated `response.rs`; verification compiler_unavailable"));
    assert_eq!(rendered.matches("blocked").count(), 2);
}

#[test]
fn selector_namespaces_require_evidence_for_both_sides_of_the_same_link() {
    let entities = [
        ("entity:0", "client", "server"),
        ("entity:1", "server", "client"),
        ("entity:2", "server", "operator"),
        ("entity:3", "client", "server"),
    ];
    let ir = SemanticIr {
        schema_version: WIRE_MESSAGE_SCHEMA_VERSION,
        document: Document {
            name: "test.md".into(),
            source_fingerprint: String::new(),
            source_bytes: 0,
        },
        graph: Builder::default().finish(),
        message_index: None,
        message_semantics: entities
            .into_iter()
            .map(|(entity, sender, receiver)| {
                let message = message_formalization::subject(entity);
                (
                    format!("{message}:text_wire"),
                    Record {
                        evidence: BTreeSet::new(),
                        requires: BTreeSet::new(),
                        finding: Finding::ModelSupported {
                            fact: Fact::TextWireMessage {
                                message,
                                syntax: message_wire::SYNTAX_RECORD.into(),
                                selector: "READ".into(),
                                sender: sender.into(),
                                receiver: receiver.into(),
                                behavior: crate::workflows::message_semantics::TextMessageBehavior::CodecOnly {},
                            },
                        },
                    },
                )
            })
            .collect(),
    };
    let family = |members: &[&'static str]| {
        directional_selector_family(&ir, "entity:0", members.iter().copied())
    };
    let own = family(&["entity:1", "entity:3"]).unwrap();
    assert!(
        TextDirection::identified(&ir, "entity:1").is_some_and(|other| other == own.reversed())
    );
    assert!(TextDirection::identified(&ir, "entity:3").is_some_and(|other| other == own));
    assert!(family(&["entity:1", "entity:2"]).is_none());
    assert!(family(&["entity:1", "entity:4"]).is_none());
}
