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
            ir,
            destination: Path::new("unused"),
            allow,
            status_policy: None,
            modules: String::new(),
            total_artifacts: 0,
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
