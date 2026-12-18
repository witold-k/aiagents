// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::message_filename;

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
    use super::*;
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
