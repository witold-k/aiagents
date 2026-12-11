// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;
use serde_json::Value;

const SOURCE: &str = "SEND is a request. SEND is also a separate response. Other is ambiguous.";

fn fixture() -> SemanticIr {
    let mut builder = Builder::default();
    builder.node(DOCUMENT, NodeData::DocumentScope).unwrap();
    for (name_span, witness, entity, identity_conflict) in [
        (0..4, 0..18, Some("entity:0"), false),
        (19..23, 19..52, Some("entity:19"), false),
        (53..58, 53..SOURCE.len(), None, true),
    ] {
        let id = DeclarationId(name_span.start);
        let declaration = declaration_id(id);
        let name = SOURCE[name_span.clone()].into();
        let name_evidence = builder.fragment(name_span, SOURCE).unwrap();
        let declaration_evidence = builder.fragment(witness, SOURCE).unwrap();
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
            source_fingerprint: extraction_fingerprint(SOURCE, &[]),
            source_bytes: SOURCE.len(),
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
