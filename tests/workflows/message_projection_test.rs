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
