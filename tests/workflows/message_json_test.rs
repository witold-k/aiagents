// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

#[test]
fn message_filenames_preserve_case_and_distinguish_duplicate_names() {
    assert_eq!(
        message_filename(Some("A"), "entity:1"),
        "A_656e746974793a31.json"
    );
    assert_eq!(
        message_filename(Some("a"), "entity:1"),
        "a_656e746974793a31.json"
    );
    assert_eq!(
        message_filename(Some("A"), "entity:2"),
        "A_656e746974793a32.json"
    );
}

#[test]
fn message_filenames_sanitize_and_bound_the_label() {
    assert_eq!(
        message_filename(Some(" A/b:é? "), "entity:1"),
        "A_b____656e746974793a31.json"
    );
    let long = "A".repeat(300);
    assert_eq!(
        message_filename(Some(&long), "entity:1"),
        format!("{}_656e746974793a31.json", "A".repeat(128))
    );
}

#[test]
fn missing_and_blank_message_names_use_the_unknown_label() {
    for name in [None, Some(""), Some(" \t ")] {
        assert_eq!(
            message_filename(name, "entity:1"),
            "unknown_656e746974793a31.json"
        );
    }
}

#[test]
fn message_selection_rejects_duplicate_exact_names_and_keeps_case() {
    let mut graph = Builder::default();
    for (index, name) in ["A", "A", "a"].into_iter().enumerate() {
        let entity = format!("entity:{index}");
        let declaration = format!("declaration:{index}");
        graph.node(&entity, NodeData::Entity).unwrap();
        graph
            .node(
                &declaration,
                NodeData::Declaration {
                    alternatives: vec![DeclarationAlternative {
                        category: "message".into(),
                        origin: DeclarationOrigin::ExtractedAssertion,
                        name: name.into(),
                        name_evidence: String::new(),
                        declaration_evidence: String::new(),
                        aliases: Vec::new(),
                    }],
                    identity_conflict: false,
                    category_disagreement: false,
                },
            )
            .unwrap();
        graph.edge(&entity, &declaration, EdgeKind::EntityDeclaration);
    }
    let graph = graph.finish();
    let ir = SemanticIr {
        position_reviews: None,
        schema_version: PROJECTED_MESSAGE_SCHEMA_VERSION,
        document: Document {
            name: "fixture.md".into(),
            source_fingerprint: String::new(),
            source_bytes: 0,
        },
        message_index: Some(message_projection::project(&graph)),
        message_semantics: BTreeMap::new(),
        graph,
    };
    assert_eq!(select_message(&ir, "a").unwrap(), "entity:2");
    assert_eq!(select_message(&ir, "entity:1").unwrap(), "entity:1");
    assert!(select_message(&ir, "A").unwrap_err().contains("Ambiguous"));
}

#[test]
fn a_named_selection_prefers_the_unique_current_definition_to_a_numbered_example() {
    let source = "## 3 Current definitions\n\nREAD is a current command.\n\n## 4 Examples\n\n## 4.1 Sample traffic\n\nREAD 3\n";
    let (ir, identities) = selection_fixture(source);
    assert_eq!(select_message(&ir, "READ").unwrap(), &identities[0]);
    assert_eq!(select_message(&ir, &identities[1]).unwrap(), &identities[1]);
}

fn selection_fixture(source: &str) -> (SemanticIr, Vec<String>) {
    use simplelexer::tablelexer::DocumentAnalysis;
    let analysis = DocumentAnalysis::parse(source);
    let tree = SourceTree::from_analysis(&analysis);
    let tables = super::super::super::logical_rows::reconstruct(&analysis);
    let mut builder = Builder::default();
    builder.structure(&tree, &tables, source).unwrap();
    let mut identities = Vec::new();
    for (offset, _) in source.match_indices("READ") {
        let evidence = builder.fragment(offset..offset + 4, source).unwrap();
        let block = builder.nodes.values().find_map(|data| match data {
            NodeData::Block {
                block_kind: StructuralBlock::Prose,
                span,
            } if span.contains(&offset) => Some(span.clone()),
            _ => None,
        });
        let declaration_evidence = block
            .map_or_else(
                || Ok(evidence.clone()),
                |span| builder.fragment(span, source),
            )
            .unwrap();
        let declaration = declaration_id(DeclarationId(offset));
        let entity = format!("entity:{offset}");
        builder.node(&entity, NodeData::Entity).unwrap();
        builder
            .node(
                &declaration,
                NodeData::Declaration {
                    alternatives: vec![DeclarationAlternative {
                        category: "message".into(),
                        origin: DeclarationOrigin::ExtractedAssertion,
                        name: "READ".into(),
                        name_evidence: evidence.clone(),
                        declaration_evidence,
                        aliases: Vec::new(),
                    }],
                    identity_conflict: false,
                    category_disagreement: false,
                },
            )
            .unwrap();
        builder.edge(&entity, &declaration, EdgeKind::EntityDeclaration);
        identities.push(entity);
    }
    let graph = builder.finish();
    let ir = SemanticIr {
        position_reviews: None,
        schema_version: PROJECTED_MESSAGE_SCHEMA_VERSION,
        document: Document {
            name: "fixture.md".into(),
            source_bytes: source.len(),
            source_fingerprint: String::new(),
        },
        message_index: Some(message_projection::project(&graph)),
        message_semantics: BTreeMap::new(),
        graph,
    };
    (ir, identities)
}

#[test]
fn supplemental_mentions_do_not_compete_with_current_definitions_in_name_selection() {
    let source = "## Definitions\n\nREAD is a current command.\n\n## Additional notes\n\nThe “READ” command fields are explained below.\n";
    let (ir, ids) = selection_fixture(source);
    assert_eq!(select_message(&ir, "READ").unwrap(), &ids[0]);
    assert_eq!(select_message(&ir, &ids[1]).unwrap(), &ids[1]);
    let (ir, _) = selection_fixture(&format!(
        "{source}\n## Independent channel\n\nREAD is a current command.\n"
    ));
    assert!(
        select_message(&ir, "READ")
            .unwrap_err()
            .contains("Ambiguous")
    );
}
