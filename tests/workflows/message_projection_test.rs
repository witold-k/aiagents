// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;
use serde_json::Value;

const SOURCE: &str = "SEND is a request. SEND is also a separate response. Other is ambiguous.";

fn fixture() -> SemanticIr {
    fixture_for(SOURCE)
}

fn fixture_for(source: &str) -> SemanticIr {
    let mut builder = Builder::default();
    builder.node(DOCUMENT, NodeData::DocumentScope).unwrap();
    for (name_span, witness, entity, identity_conflict) in [
        (0..4, 0..18, Some("entity:0"), false),
        (19..23, 19..52, Some("entity:19"), false),
        (53..58, 53..source.len(), None, true),
    ] {
        let id = DeclarationId(name_span.start);
        let declaration = declaration_id(id);
        let name = source[name_span.clone()].into();
        let name_evidence = builder.fragment(name_span, source).unwrap();
        let declaration_evidence = builder.fragment(witness, source).unwrap();
        builder.edge(
            &declaration,
            &declaration_evidence,
            EdgeKind::Evidence {
                role: EvidenceRole::Declaration,
                declaration: Some(id),
            },
        );
        builder
            .node(
                &declaration,
                NodeData::Declaration {
                    alternatives: vec![DeclarationAlternative {
                        name,
                        name_evidence,
                        declaration_evidence,
                        aliases: vec![],
                        category: "message".into(),
                        origin: DeclarationOrigin::ExtractedAssertion,
                    }],
                    identity_conflict,
                    category_disagreement: false,
                },
            )
            .unwrap();
        if let Some(entity) = entity {
            builder.node(entity, NodeData::Entity).unwrap();
            builder.edge(entity, &declaration, EdgeKind::EntityDeclaration);
        }
    }
    let graph = builder.finish();
    SemanticIr {
        position_reviews: None,
        schema_version: PROJECTED_MESSAGE_SCHEMA_VERSION,
        document: Document {
            name: "exchange.txt".into(),
            source_fingerprint: extraction_fingerprint(source, &[]),
            source_bytes: source.len(),
        },
        message_index: Some(project(&graph)),
        graph,
        message_semantics: BTreeMap::new(),
    }
}

#[test]
fn same_spelling_in_independent_identities_does_not_merge() {
    let ir = fixture();
    let json = serde_json::to_string(&ir).unwrap();
    assert_eq!(json, serde_json::to_string(&fixture()).unwrap());
    assert_eq!(ir.message_index.as_ref().unwrap().len(), 3);
    let assessment =
        projected_message_task(&json, SOURCE, "identity", &["entity:19".into()], false).unwrap();
    let task: Value = serde_json::from_str(&assessment).unwrap();
    assert_eq!(task["requirements"]["entity:19"]["identity"], "resolved");
    assert_eq!(task["ready"], true);
    assert!(!assessment.contains("SEND is a request"));
    assert!(assessment.contains("SEND is also a separate response."));
    assert!(assessment.contains("evidence:19:23"));
}

#[test]
fn catalogue_role_resolves_category_disagreement_without_overriding_identity_conflict() {
    let mut ir = fixture();
    let declaration = ir
        .graph
        .nodes
        .iter_mut()
        .find(|node| node.id == "declaration:0")
        .unwrap();
    let NodeData::Declaration {
        alternatives,
        category_disagreement,
        ..
    } = &mut declaration.data
    else {
        panic!("expected a declaration")
    };
    let source = &alternatives[0];
    alternatives.push(DeclarationAlternative {
        name: source.name.clone(),
        name_evidence: source.name_evidence.clone(),
        declaration_evidence: source.declaration_evidence.clone(),
        aliases: vec![],
        category: "application label".into(),
        origin: DeclarationOrigin::ExtractedAssertion,
    });
    *category_disagreement = true;
    assert_eq!(
        project(&ir.graph)["entity:0"].identity,
        Identity::Conflicting
    );
    let declaration = ir
        .graph
        .nodes
        .iter_mut()
        .find(|node| node.id == "declaration:0")
        .unwrap();
    let NodeData::Declaration { alternatives, .. } = &mut declaration.data else {
        unreachable!()
    };
    alternatives[0].origin = DeclarationOrigin::ReviewedOriginalCatalogue;
    assert_eq!(project(&ir.graph)["entity:0"].identity, Identity::Resolved);
    let declaration = ir
        .graph
        .nodes
        .iter_mut()
        .find(|node| node.id == "declaration:0")
        .unwrap();
    let NodeData::Declaration {
        identity_conflict, ..
    } = &mut declaration.data
    else {
        unreachable!()
    };
    *identity_conflict = true;
    assert_eq!(
        project(&ir.graph)["entity:0"].identity,
        Identity::Conflicting
    );
}

#[test]
fn a_bound_declaration_cannot_fill_absent_wire_requirements() {
    let json = serde_json::to_string(&fixture()).unwrap();
    let ids = ["entity:0".into()];
    assert!(
        projected_message_task(&json, SOURCE, "wire", &ids, false)
            .unwrap_err()
            .contains("wire_discriminator")
    );
    let assessment = projected_message_task(&json, SOURCE, "wire", &ids, true).unwrap();
    let task: Value = serde_json::from_str(&assessment).unwrap();
    assert_eq!(task["ready"], false);
    assert_eq!(
        task["requirements"]["entity:0"]["wire_discriminator"],
        "missing"
    );
    assert!(
        projected_message_task(&json, SOURCE, "identity", &["declaration:53".into()], false)
            .is_err()
    );
    assert!(projected_message_task(&json, SOURCE, "identity", &["SEND".into()], false).is_err());
}

#[test]
fn refuses_a_changed_source_or_rewritten_projection() {
    let ir = fixture();
    let json = serde_json::to_string(&ir).unwrap();
    assert!(projected_message_task(&json, "changed", "wire", &["entity:0".into()], true).is_err());
    let mut data = serde_json::to_value(ir).unwrap();
    data["message_index"]["declaration:53"]["identity"] = Value::String("resolved".into());
    assert!(
        projected_message_task(
            &data.to_string(),
            SOURCE,
            "wire",
            &["entity:0".into()],
            true
        )
        .unwrap_err()
        .contains("does not match")
    );
}

#[test]
fn underscore_category_is_indexed_without_merging_distinct_names() {
    let mut ir = fixture();
    for node in &mut ir.graph.nodes {
        if let NodeData::Declaration { alternatives, .. } = &mut node.data {
            for alternative in alternatives {
                alternative.category = "message_type".into();
            }
        }
    }
    let index = project(&ir.graph);
    assert_eq!(index.len(), 3);
    assert_eq!(index["entity:0"].identity, Identity::Resolved);
    assert_eq!(index["entity:19"].identity, Identity::Resolved);
    assert_eq!(index["declaration:53"].identity, Identity::Conflicting);
}

#[test]
fn canonical_membership_requires_reviewed_evidence_and_preserves_declarations() {
    let source = "SEND is a request. SEND denotes the same request.    Other is ambiguous.";
    let mut ir = fixture_for(source);
    ir.graph
        .edges
        .iter_mut()
        .filter(|edge| edge.relation == EdgeKind::EntityDeclaration && edge.from == "entity:19")
        .for_each(|edge| edge.from = "entity:0".into());
    ir.graph.nodes.retain(|node| node.id != "entity:19");
    ir.message_index = Some(project(&ir.graph));
    let prepare = |ir: &SemanticIr| {
        projected_message_task(
            &serde_json::to_string(ir).unwrap(),
            source,
            "identity",
            &["entity:0".into()],
            false,
        )
    };
    assert!(
        prepare(&ir)
            .unwrap_err()
            .contains("without reviewed equivalence")
    );

    // Use a source-backed review witness. The semantic decision itself is
    // provided by the independent reviewer in the normal workflow.
    ir.graph.nodes.push(Node {
        id: "equivalence:test".into(),
        data: NodeData::Equivalence {
            status: EquivalenceStatus::Supported,
        },
    });
    for (to, relation) in [
        ("declaration:0", EdgeKind::EquivalenceSource),
        ("declaration:19", EdgeKind::EquivalenceTarget),
        (
            "evidence:19:52",
            EdgeKind::Evidence {
                role: EvidenceRole::Operative,
                declaration: None,
            },
        ),
    ] {
        ir.graph.edges.push(Edge {
            from: "equivalence:test".into(),
            to: to.into(),
            relation,
        });
    }
    let task: Value = serde_json::from_str(&prepare(&ir).unwrap()).unwrap();
    let nodes = task["nodes"].as_array().unwrap();
    assert!(nodes.iter().any(|node| node["id"] == "declaration:0"));
    assert!(nodes.iter().any(|node| node["id"] == "declaration:19"));
    assert!(nodes.iter().any(|node| node["id"] == "equivalence:test"));
    assert!(nodes.iter().any(|node| node["id"] == "evidence:19:52"));

    let mut renamed = serde_json::to_value(&ir).unwrap();
    for node in renamed["graph"]["nodes"].as_array_mut().unwrap() {
        if node["id"] == "entity:0" {
            node["id"] = "entity:19".into();
        }
    }
    for edge in renamed["graph"]["edges"].as_array_mut().unwrap() {
        if edge["from"] == "entity:0" {
            edge["from"] = "entity:19".into();
        }
    }
    assert!(
        inspect_message_ir(&renamed.to_string(), source, true)
            .unwrap_err()
            .contains("lacks its canonical declaration anchor")
    );

    let review = ir.graph.nodes.last_mut().unwrap();
    review.data = NodeData::Equivalence {
        status: EquivalenceStatus::Withheld,
    };
    assert!(prepare(&ir).unwrap_err().contains("Withheld equivalence"));
}

#[test]
fn inventory_explains_homonyms_and_keeps_generation_blocked() {
    let json = serde_json::to_string(&fixture()).unwrap();
    let inspect = || inspect_message_ir(&json, SOURCE, true).unwrap();
    assert_eq!(inspect(), inspect());
    let data: Value = serde_json::from_str(&inspect()).unwrap();
    let message = &data["messages"]["entity:0"];
    assert_eq!(
        message["same_spelling_peers"],
        serde_json::json!(["entity:19"])
    );
    assert_eq!(message["wire_generation_ready"], false);
    assert_eq!(
        message["wire_requirements"]["parameter_ownership_and_binding"],
        "missing"
    );
    assert_eq!(data["evidence"]["evidence:0:4"]["quote"], "SEND");

    let distinct_case = SOURCE.replacen("SEND is also", "Send is also", 1);
    let ir = serde_json::to_string(&fixture_for(&distinct_case)).unwrap();
    let data: Value =
        serde_json::from_str(&inspect_message_ir(&ir, &distinct_case, true).unwrap()).unwrap();
    assert_eq!(
        data["messages"]["entity:0"]["same_spelling_peers"],
        serde_json::json!([])
    );
}

#[test]
fn typed_parameters_follow_the_validated_subject_instead_of_the_spelling() {
    use crate::workflows::message_semantics::{
        Binding, Fact, Finding, PayloadDirection, Presence, ValueType,
    };
    let mut ir = fixture();
    let subject = "message_semantic:entity:19";
    let record = |finding, requires| Record {
        evidence: BTreeSet::from(["evidence:19:52".into()]),
        requires,
        finding,
    };
    ir.message_semantics.insert(
        subject.into(),
        record(
            Finding::Structural {
                fact: Fact::Subject {
                    entity: "entity:19".into(),
                    direction: PayloadDirection::Outgoing,
                },
            },
            BTreeSet::new(),
        ),
    );
    let parameter = |message: &str| Finding::ModelSupported {
        fact: Fact::Parameter {
            message: message.into(),
            binding: Binding::Position { index: 0 },
            value: ValueType::LogicalText {},
            presence: Presence::Required {},
            unit: None,
            default: None,
        },
    };
    ir.schema_version = FORMALIZED_MESSAGE_SCHEMA_VERSION;
    let id = format!("{subject}:parameter:0");
    ir.message_semantics.insert(
        id.clone(),
        record(
            parameter(subject),
            BTreeSet::from([format!("{subject}:operative")]),
        ),
    );
    ir.message_semantics.insert(
        "ambiguous".into(),
        record(parameter("SEND"), BTreeSet::new()),
    );
    let typed = typed_by_entity(&ir);
    assert!(!typed.contains_key("entity:0"));
    assert_eq!(typed["entity:19"][id.as_str()], &ir.message_semantics[&id]);
    assert!(!typed["entity:19"].contains_key("ambiguous"));
    assert!(ownership_status(&ir, "entity:0", false) == RequirementStatus::Missing);
    assert!(ownership_status(&ir, "entity:19", false) == RequirementStatus::Unresolved);
    ir.message_semantics.insert(
        format!("{subject}:payload"),
        record(
            Finding::ModelSupported {
                fact: Fact::PayloadContract {
                    message: subject.into(),
                    parameters: BTreeSet::from([id]),
                    cardinality: "count".into(),
                },
            },
            BTreeSet::from([format!("{subject}:operative")]),
        ),
    );
    assert!(ownership_status(&ir, "entity:19", false) == RequirementStatus::AssuranceRequired);
    assert!(ownership_status(&ir, "entity:19", true) == RequirementStatus::Resolved);
    ir.message_semantics.insert(
        format!("{subject}:payload_issue"),
        record(
            Finding::Unknown {
                issue: "Payload field ownership remains ambiguous".into(),
            },
            BTreeSet::from([subject.into()]),
        ),
    );
    assert!(ownership_status(&ir, "entity:19", true) == RequirementStatus::Unresolved);
    assert!(
        ir.formalized_task("payload", &["entity:19".into()], false, true)
            .unwrap_err()
            .contains("Payload field ownership remains ambiguous")
    );
}

#[test]
fn packet_header_and_request_facts_leave_response_and_complete_wire_blocked() {
    use crate::workflows::message_semantics::{
        EmptyTerminator, Finding, PacketRule, PacketRuleKind,
    };
    let mut ir = fixture();
    let entity = "entity:0";
    let subject = message_formalization::subject(entity);
    let payload =
        message_packet_payload::record_id(&format!("{}{entity}", message_packet_payload::PREFIX));
    let mut insert = |id: &str, fact| {
        ir.message_semantics.insert(
            id.into(),
            Record {
                evidence: BTreeSet::new(),
                requires: BTreeSet::new(),
                finding: Finding::ModelSupported { fact },
            },
        );
    };
    insert(
        &payload,
        Fact::LengthDelimitedPayloadUse {
            message: subject,
            encoding: message_packet_payload::RECORD.into(),
        },
    );
    insert(
        message_packet_header::RECORD,
        Fact::PacketHeader {
            payload_encoding: message_packet_payload::RECORD.into(),
            table: "table".into(),
            byte_count: 1,
            fields: Vec::new(),
        },
    );
    insert(
        message_packet_rules::RECORD,
        Fact::PacketRules {
            subject: message_packet_header::RECORD.into(),
            rules: [EmptyTerminator::Omitted, EmptyTerminator::Optional]
                .into_iter()
                .map(|policy| PacketRule {
                    evidence: BTreeSet::new(),
                    rule: PacketRuleKind::EmptyTerminator { policy },
                })
                .collect(),
        },
    );
    let message = &ir.message_index.as_ref().unwrap()[entity];
    let reviewed = packet_subrequirements(&ir, entity, message, false);
    assert!(reviewed["header_layout"] == RequirementStatus::AssuranceRequired);
    let automatic = packet_subrequirements(&ir, entity, message, true);
    assert!(automatic["header_layout"] == RequirementStatus::Resolved);
    assert!(automatic["response_payload_structure"] == RequirementStatus::Missing);
    assert!(automatic["packet_boundaries"] == RequirementStatus::Conflicting);
    assert!(automatic["integrity"] == RequirementStatus::Missing);
    let core = wire_statuses(&ir, entity, message, true);
    assert!(core["framing"] == RequirementStatus::Missing);
    assert!(!core.values().all(|status| status.ready()));
}

fn scoped_packet_fixture() -> SemanticIr {
    use crate::workflows::message_semantics::{
        Binding, EmptyTerminator, Finding, IntegrityAlgorithm, IntegrityCoverage, OctetOrder,
        PacketHeaderField, PacketRole, PacketRoleMeaning, PacketRule, PacketRuleKind, Presence,
        ValueType,
    };
    let mut ir = fixture();
    let entity = "entity:0";
    let subject = message_formalization::subject(entity);
    let cardinality = format!("{subject}:cardinality");
    let parameter = format!("{subject}:field");
    let contract = format!("{subject}:payload_contract");
    let payload =
        message_packet_payload::record_id(&format!("{}{entity}", message_packet_payload::PREFIX));
    ir.message_index.as_mut().unwrap().get_mut(entity).unwrap().wire_discriminator = Some(
        serde_json::from_value(serde_json::json!({
            "status":"model_supported", "proposal":{"encoding":"integer","token":"15","evidence":"evidence:0:4"}, "value":Literal::Integer(15)
        })).unwrap(),
    );
    let fields = [
        (0, 0, 6),
        (0, 6, 2),
        (1, 0, 3),
        (1, 3, 5),
        (2, 0, 4),
        (2, 4, 4),
        (3, 0, 8),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (byte_offset, low_bit, width))| PacketHeaderField {
        byte_offset,
        low_bit,
        width,
        label: format!("field {index}"),
        evidence: format!("cell_{index}"),
    })
    .collect::<Vec<_>>();
    let roles = [
        (PacketRoleMeaning::CommandCode {}, vec![0]),
        (
            PacketRoleMeaning::Direction {
                request: 1,
                response: 2,
            },
            vec![1],
        ),
        (PacketRoleMeaning::Version { current: 3 }, vec![2]),
        (PacketRoleMeaning::ResponseStatus { success: 5 }, vec![3]),
        (PacketRoleMeaning::Sequence {}, vec![4, 6]),
        (PacketRoleMeaning::PayloadLength {}, vec![5]),
    ]
    .into_iter()
    .map(|(meaning, indices)| PacketRole {
        evidence: "evidence:0:18".into(),
        segments: indices
            .into_iter()
            .map(|index| fields[index].evidence.clone())
            .collect(),
        meaning,
    })
    .collect();
    let mut register = |id: &str, required: &[&str], finding| {
        ir.message_semantics.insert(
            id.into(),
            Record {
                requires: required.iter().map(|&id| id.into()).collect(),
                evidence: BTreeSet::from(["evidence:0:18".into()]),
                finding,
            },
        );
    };
    let reviewed = |fact| Finding::Reviewed { fact };
    let structural = |fact| Finding::Structural { fact };
    register(
        &subject,
        &[],
        structural(Fact::Subject {
            entity: entity.into(),
            direction: Default::default(),
        }),
    );
    register(
        &cardinality,
        &[&subject],
        reviewed(Fact::Cardinality {
            message: subject.clone(),
            minimum: 1,
            maximum: 1,
        }),
    );
    register(
        &parameter,
        &[&subject],
        reviewed(Fact::Parameter {
            message: subject.clone(),
            binding: Binding::Position { index: 0 },
            value: ValueType::CanonicalEnumeration {
                values: BTreeSet::from(["ON".into(), "OFF".into()]),
            },
            presence: Presence::Required {},
            unit: None,
            default: None,
        }),
    );
    register(
        &contract,
        &[&subject, &cardinality, &parameter],
        reviewed(Fact::PayloadContract {
            message: subject.clone(),
            parameters: BTreeSet::from([parameter.clone()]),
            cardinality: cardinality.clone(),
        }),
    );
    let encoding_id = message_packet_payload::RECORD;
    let header_id = message_packet_header::RECORD;
    let roles_id = message_packet_roles::RECORD;
    let rules_id = message_packet_rules::RECORD;
    register(
        encoding_id,
        &[],
        reviewed(Fact::LengthDelimitedPayload {
            encoding: "ASCII".into(),
            terminator: 0,
            length_includes_terminator: true,
        }),
    );
    register(
        &payload,
        &[&subject, &contract, encoding_id],
        reviewed(Fact::LengthDelimitedPayloadUse {
            message: subject.clone(),
            encoding: encoding_id.into(),
        }),
    );
    register(
        header_id,
        &[encoding_id],
        reviewed(Fact::PacketHeader {
            payload_encoding: encoding_id.into(),
            table: "test table".into(),
            byte_count: 4,
            fields,
        }),
    );
    register(
        roles_id,
        &[header_id],
        reviewed(Fact::PacketHeaderRoles {
            header: header_id.into(),
            roles,
        }),
    );
    register(
        rules_id,
        &[header_id],
        reviewed(Fact::PacketRules {
            subject: header_id.into(),
            rules: [
                PacketRuleKind::PayloadLimit { maximum_bytes: 10 },
                PacketRuleKind::EmptyTerminator {
                    policy: EmptyTerminator::Omitted,
                },
                PacketRuleKind::EmptyTerminator {
                    policy: EmptyTerminator::Optional,
                },
            ]
            .into_iter()
            .map(|rule| PacketRule {
                rule,
                evidence: BTreeSet::new(),
            })
            .collect(),
        }),
    );
    register(
        message_packet_integrity::RECORD,
        &[rules_id, roles_id],
        structural(Fact::PacketIntegrity {
            rules: rules_id.into(),
            roles: roles_id.into(),
            algorithm: IntegrityAlgorithm::Crc16IbmSdlc,
            coverage: IntegrityCoverage::PrecedingOctets,
            trailer_byte_order: OctetOrder::LeastSignificantFirst,
        }),
    );
    ir
}

#[test]
fn ready_outgoing_packet_keeps_other_scopes_blocked() {
    let ir = scoped_packet_fixture();
    let entity = "entity:0";
    let roots = [entity.into()];
    let policy = RequestStatusPolicy {
        value: 4,
        reason: "Sender configuration".into(),
    };
    let prepare = |profile, assess, allow, status| -> Value {
        serde_json::from_str(&task(&ir, profile, &roots, assess, allow, status).unwrap()).unwrap()
    };
    let request = prepare("application_request", false, true, Some(&policy));
    assert_eq!(request["ready"], true);
    assert_eq!(request["generation_scope"], "application_request");
    assert_eq!(request["assurance_policy"], "model_supported");
    assert_eq!(
        request["implementation_policy"]["request_status_source_status"],
        "unresolved"
    );
    assert_eq!(
        request["implementation_policy"]["request_status"]["value"],
        4
    );
    assert!(
        !request["records"]
            .as_object()
            .unwrap()
            .keys()
            .any(|key| key.contains(":response:"))
    );
    assert_eq!(
        prepare("application_request", true, true, None)["ready"],
        false
    );
    assert_eq!(
        prepare("application_request", true, false, Some(&policy))["ready"],
        false
    );
    assert_eq!(
        prepare("application_request_codec", false, true, Some(&policy))["ready"],
        true
    );
    for profile in [
        "application_request_parse",
        "application_response",
        "application_success_response",
        "application_codec",
        "transport_envelope",
        "transaction",
        "complete_message",
        "wire",
    ] {
        assert_eq!(
            prepare(profile, true, true, None)["ready"],
            false,
            "{profile}"
        );
    }
}

#[test]
fn packet_readiness_rejects_conflicting_limits_and_overflowing_policy() {
    use crate::workflows::message_semantics::{Finding, PacketRule, PacketRuleKind};
    let mut ir = scoped_packet_fixture();
    let entity = "entity:0";
    let roots = [entity.into()];
    let Finding::Reviewed {
        fact: Fact::PacketRules { rules, .. },
    } = &mut ir
        .message_semantics
        .get_mut(message_packet_rules::RECORD)
        .unwrap()
        .finding
    else {
        unreachable!();
    };
    rules.push(PacketRule {
        rule: PacketRuleKind::PayloadLimit { maximum_bytes: 4 },
        evidence: BTreeSet::new(),
    });
    let policy = RequestStatusPolicy {
        value: 32,
        reason: "Overflows the five-bit field".into(),
    };
    let context = task(
        &ir,
        "application_request",
        &roots,
        true,
        true,
        Some(&policy),
    )
    .unwrap();
    let context: Value = serde_json::from_str(&context).unwrap();
    assert_eq!(
        context["requirements"][entity]["request_packet_boundaries"],
        "conflicting"
    );
    assert_eq!(
        context["requirements"][entity]["request_status_policy"],
        "conflicting"
    );
    assert_eq!(context["ready"], false);
}

#[test]
fn packet_codec_with_exact_match_lowering_blocks_case_insensitive_domains() {
    use crate::workflows::message_semantics::{Finding, ValueType};
    let mut ir = scoped_packet_fixture();
    let entity = "entity:0";
    let parameter = format!("{}:field", message_formalization::subject(entity));
    let Finding::Reviewed {
        fact: Fact::Parameter { value, .. },
    } = &mut ir.message_semantics.get_mut(&parameter).unwrap().finding
    else {
        unreachable!();
    };
    *value = ValueType::Enumeration {
        values: BTreeSet::from(["ON".into(), "OFF".into()]),
        case_sensitive: false,
    };
    let policy = RequestStatusPolicy {
        value: 4,
        reason: "Sender configuration".into(),
    };
    let result: Value = serde_json::from_str(
        &task(
            &ir,
            "application_request_codec",
            &[entity.into()],
            true,
            true,
            Some(&policy),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(result["ready"], false);
    assert_eq!(result["generator_capability"][entity], "unsupported_layout");
}

#[test]
fn application_packet_verification_detects_a_mutually_consistent_wrong_header() {
    use message_wire_rust::{CodecVerification, verify_packet};
    let ir = scoped_packet_fixture();
    let policy = RequestStatusPolicy {
        value: 4,
        reason: "Sender configuration".into(),
    };
    let rust = message_packet_rust::generate(
        &ir,
        "entity:0",
        true,
        message_packet_rust::Mode::RequestCodec(&policy),
    )
    .unwrap()
    .standalone();
    let verify = |rust: &str| {
        verify_packet(
            &ir,
            "entity:0",
            "application_request_codec",
            Some(&policy),
            rust,
        )
    };
    assert_eq!(verify(&rust), CodecVerification::Verified);
    assert!(rust.contains("command: 15,"));
    let wrong = rust
        .replace("command: 15,", "command: 16,")
        .replace(" != 15 {", " != 16 {");
    assert_ne!(wrong, rust);
    assert_eq!(verify(&wrong), CodecVerification::BehaviorFailed);
}

#[test]
fn packet_contracts_compose_segment_order_counted_payload_and_integrity_order() {
    use crate::workflows::message_semantics::{Finding, OctetOrder, PacketRoleMeaning};
    use message_rust_crate::{Crate, Origin, Scope};
    use std::fmt::Write as _;
    let policy = RequestStatusPolicy {
        value: 4,
        reason: "Synthetic request status".into(),
    };
    let mut library = Crate::default();
    // Independently computed from the bit positions and CRC-16/IBM-SDLC,
    // using binascii.crc_hqx on bit-reversed octets and reversing its output.
    for (reverse, on, off) in [
        (
            false,
            &[0x4f, 0x23, 0x3a, 0xbc, 0x4f, 0x4e, 0x00, 0x25, 0x89],
            &[0x4f, 0x23, 0x4a, 0xbc, 0x4f, 0x46, 0x46, 0x00, 0xf8, 0xe1],
        ),
        (
            true,
            &[0x4f, 0x23, 0x2c, 0xab, 0x4f, 0x4e, 0x00, 0xd1, 0x3e],
            &[0x4f, 0x23, 0x3c, 0xab, 0x4f, 0x46, 0x46, 0x00, 0x86, 0xa1],
        ),
    ] {
        let mut ir = scoped_packet_fixture();
        let entity = "entity:0";
        let scope = "application_request_codec";
        let records = &mut ir.message_semantics;
        let Finding::Structural {
            fact: Fact::PacketIntegrity {
                trailer_byte_order, ..
            },
        } = &mut records
            .get_mut(message_packet_integrity::RECORD)
            .unwrap()
            .finding
        else {
            unreachable!()
        };
        *trailer_byte_order = if reverse {
            OctetOrder::LeastSignificantFirst
        } else {
            OctetOrder::MostSignificantFirst
        };
        let Finding::Reviewed {
            fact:
                Fact::LengthDelimitedPayload {
                    length_includes_terminator,
                    ..
                },
        } = &mut records
            .get_mut(message_packet_payload::RECORD)
            .unwrap()
            .finding
        else {
            unreachable!()
        };
        *length_includes_terminator = !reverse;
        if reverse {
            let Finding::Reviewed {
                fact: Fact::PacketHeaderRoles { roles, .. },
            } = &mut records
                .get_mut(message_packet_roles::RECORD)
                .unwrap()
                .finding
            else {
                unreachable!()
            };
            roles
                .iter_mut()
                .find(|r| matches!(r.meaning, PacketRoleMeaning::Sequence {}))
                .unwrap()
                .segments
                .reverse();
        }
        let rust = message_packet_rust::generate(
            &ir,
            entity,
            true,
            message_packet_rust::Mode::RequestCodec(&policy),
        )
        .unwrap();
        let octets = |bytes: &[u8]| {
            bytes
                .iter()
                .map(|b| format!("0x{b:02x}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let mut example = String::from("| Header | Data | Check |\n|---|---|---|\n");
        let from = example.len();
        writeln!(
            example,
            "| {} | {} | {} |",
            octets(&on[..4]),
            octets(&on[4..7]),
            octets(&on[7..])
        )
        .unwrap();
        ir.message_semantics
            .get_mut(message_packet_integrity::RECORD)
            .unwrap()
            .evidence
            .insert(format!("evidence:{from}:{}", example.len()));
        let source_examples = message_packet_verification::source_packets(&ir, &example);
        assert_eq!(source_examples.len(), 1);
        let mut cases = message_packet_verification::assertions(
            &ir,
            entity,
            scope,
            Some(&policy),
            &source_examples,
        )
        .unwrap();
        assert_eq!(
            cases.source_spans.as_slice(),
            std::slice::from_ref(&(from..example.len()))
        );
        for (variant, vector) in [("On", on.as_slice()), ("Off", off.as_slice())] {
            writeln!(cases.assertions, "{{ let expected = {vector:?}; let sent = Request::new(0xabcu16, Payload::{variant}).unwrap(); assert_eq!(sent.encode().unwrap(), expected); assert_eq!(decode(&expected).unwrap(), sent); }}").unwrap();
        }
        cases.assertions.push_str(
            r#"assert_eq!("ON".parse::<Payload>(), Ok(Payload::On));
assert_eq!(Payload::try_from("OFF"), Ok(Payload::Off));
assert_eq!("unknown".parse::<Payload>(), Payload::try_from("unknown"));
assert!("unknown".parse::<Payload>().is_err());"#,
        );
        let module = if reverse {
            "packed_reversed"
        } else {
            "packed_forward"
        };
        library.add(
            Scope {
                module,
                entity,
                scope,
                name: None,
                selector: None,
                transport: false,
                public_name: None,
                prepared: &Value::Null,
                examples: &[],
                rejections: Vec::new(),
                contract: "synthetic",
            },
            &rust,
            cases,
        );
    }
    let path = std::env::temp_dir().join(format!("aiagents-packet-layouts-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let result = library.publish(
        &path,
        &Origin {
            document: "meter.md",
            source: "fixture",
            snapshot: "geometry",
            policy: serde_json::json!({}),
        },
    );
    assert_eq!(result.report["verified_modules"], 2, "{}", result.report);
    let crate_dir = path.join(result.report["path"].as_str().unwrap());
    assert!(crate_dir.join("src/runtime/packet_header.rs").is_file());
    assert!(crate_dir.join("src/runtime/packet_header_2.rs").is_file());
    std::fs::remove_dir_all(path).unwrap();
}
