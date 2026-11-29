use super::super::message_identity::CandidateFact;
use super::*;

#[test]
fn source_relations_record_section_and_row_without_assigning_ownership() {
    let document = "# Messages\n## Types\n| Key | Description |\n| --- | --- |\n| A | a fact |\n";
    let relations = source_relations(
        document,
        &super::super::source_tree::SourceTree::parse(document),
        &document.lines().collect::<Vec<_>>(),
        document.find("a fact").unwrap(),
    );
    assert_eq!(relations["ownership_decision"], "unresolved");
    let links = relations["links"].as_array().unwrap();
    assert!(
        links
            .iter()
            .any(|link| link["relation"] == "within_section")
    );
    assert!(
        links
            .iter()
            .any(|link| link["relation"] == "within_table_row")
    );
    assert!(
        links
            .iter()
            .all(|link| link["message_ownership_verified"] == false)
    );
}

#[test]
fn source_relations_preserve_case_of_explicit_type_without_claiming_owner() {
    let document = "Type: q | lower\nType: Q | upper\n";
    let lower = source_relations(
        document,
        &super::super::source_tree::SourceTree::parse(document),
        &document.lines().collect::<Vec<_>>(),
        document.find("Type: q").unwrap(),
    );
    let upper = source_relations(
        document,
        &super::super::source_tree::SourceTree::parse(document),
        &document.lines().collect::<Vec<_>>(),
        document.find("Type: Q").unwrap(),
    );
    assert!(
        lower["links"]
            .as_array()
            .unwrap()
            .iter()
            .any(|link| link["declared_type"] == "q")
    );
    assert!(
        upper["links"]
            .as_array()
            .unwrap()
            .iter()
            .any(|link| link["declared_type"] == "Q")
    );
    assert_eq!(lower["ownership_decision"], "unresolved");
    assert_eq!(upper["ownership_decision"], "unresolved");
}

#[test]
fn anchored_paraphrase_is_located_by_evidence_not_statement() {
    let document = "## Rules\n| parameter | description |\n";
    let candidate = MessageCandidate {
        id: "window-0-candidate-0".to_owned(),
        proposed_name: "unknown".to_owned(),
        scope: Default::default(),
        facts: vec![CandidateFact {
            statement: "A paraphrase absent from source".to_owned(),
            segment_id: "S1".to_owned(),
            evidence_quote: Some("parameter".to_owned()),
            source_byte_offset: Some(11),
            source_locator_ambiguous: false,
            entity: Default::default(),
            statement_byte_offset: None,
        }],
    };
    let result = build_inventory(&[candidate], &[document], &[0], document);
    assert_eq!(result["located_exact_evidence"], 1);
    assert_eq!(result["items"][0]["semantic_category_verified"], false);
}

#[test]
fn row_context_does_not_infer_ownership() {
    let source = "| A | first |\n| | continuation |\n| B | next |\n";
    let offset = source.find("continuation").unwrap();
    let context = row_context(source, offset);
    assert_eq!(context["table_like"], true);
    assert_eq!(context["previous_table_like"], true);
    assert_eq!(context["next_table_like"], true);
    assert_eq!(context["possible_continuation"], true);
    assert_eq!(context["relationship_verified"], false);
    assert_eq!(context["parameter_identity_verified"], false);
}

#[test]
fn window_relative_zero_offset_maps_to_absolute_document_position() {
    let document = "prefix\nparameter\n";
    let window = "parameter\n";
    let candidate = MessageCandidate {
        id: "window-0-candidate-0".to_owned(),
        proposed_name: "unknown".to_owned(),
        scope: Default::default(),
        facts: vec![CandidateFact {
            statement: "unresolved declaration".to_owned(),
            segment_id: "S1".to_owned(),
            evidence_quote: Some("parameter".to_owned()),
            source_byte_offset: Some(0),
            source_locator_ambiguous: false,
            entity: Default::default(),
            statement_byte_offset: None,
        }],
    };
    let report = build_inventory(&[candidate], &[window], &[7], document);
    assert_eq!(report["located_exact_evidence"], 1);
    assert_eq!(report["items"][0]["normalized_source_span"]["start"], 7);
    assert_eq!(report["items"][0]["normalized_source_line"], 2);
}

#[test]
fn mismatched_absolute_window_position_is_not_reported_as_exact() {
    let document = "prefix\nparameter\n";
    let candidate = MessageCandidate {
        id: "window-0-candidate-0".to_owned(),
        proposed_name: "unknown".to_owned(),
        scope: Default::default(),
        facts: vec![CandidateFact {
            statement: "unresolved declaration".to_owned(),
            segment_id: "S1".to_owned(),
            evidence_quote: Some("parameter".to_owned()),
            source_byte_offset: Some(0),
            source_locator_ambiguous: false,
            entity: Default::default(),
            statement_byte_offset: None,
        }],
    };
    let report = build_inventory(&[candidate], &["parameter\n"], &[0], document);
    assert_eq!(report["located_exact_evidence"], 0);
    assert_eq!(report["unlocated_or_ambiguous"], 1);
}

#[test]
fn ambiguous_source_does_not_gain_an_anchor() {
    let document = "Type: G\nType: G\n";
    let candidate = MessageCandidate {
        id: "window-0-candidate-0".to_owned(),
        proposed_name: "unknown".to_owned(),
        scope: Default::default(),
        facts: vec![CandidateFact {
            statement: "anything".to_owned(),
            segment_id: "S1".to_owned(),
            evidence_quote: Some("Type: G".to_owned()),
            source_byte_offset: Some(0),
            source_locator_ambiguous: true,
            entity: Default::default(),
            statement_byte_offset: None,
        }],
    };
    let result = build_inventory(&[candidate], &[document], &[0], document);
    assert_eq!(result["located_exact_evidence"], 0);
}

#[test]
fn source_relations_keep_long_case_sensitive_labels_and_ignore_fenced_declarations() {
    let document = "## Type: ÉTAT_02\nType: état_02 | lower\n\n```text\nType: ExampleOnly\n```\n";
    let tree = super::super::source_tree::SourceTree::parse(document);
    let lines: Vec<_> = document.lines().collect();
    for name in ["ÉTAT_02", "état_02"] {
        let relationships = source_relations(document, &tree, &lines, document.find(name).unwrap());
        assert_eq!(relationships["ownership_decision"], "unresolved");
        assert!(relationships["links"].as_array().unwrap().iter().any(
            |link| link["declared_type"] == name && link["message_ownership_verified"] == false
        ));
    }
    let relationships = source_relations(
        document,
        &tree,
        &lines,
        document.find("ExampleOnly").unwrap(),
    );
    assert!(
        relationships["links"]
            .as_array()
            .unwrap()
            .iter()
            .all(|link| link["relation"] != "explicit_type_on_evidence_line")
    );
}
