use super::*;

use super::super::message_identity::CandidateFact;

fn candidate(quote: &str, offset: Option<usize>, ambiguous: bool) -> MessageCandidate {
    MessageCandidate {
        id: "window-0-candidate-0".into(),
        proposed_name: "unverified".into(),
        scope: Default::default(),
        facts: vec![CandidateFact {
            statement: "candidate fact".into(),
            segment_id: "segment-0".into(),
            evidence_quote: Some(quote.into()),
            source_byte_offset: offset,
            source_locator_ambiguous: ambiguous,
            entity: Default::default(),
            statement_byte_offset: None,
        }],
    }
}

#[test]
fn exact_assignment_is_only_a_lexical_hint() {
    let report = stage(
        &[candidate("replyTo=getExtAntStatus", Some(0), false)],
        &["replyTo=getExtAntStatus"],
        &simplelexer::tablelexer::DocumentAnalysis::parse("replyTo=getExtAntStatus"),
    );
    let message = &report.messages[0];
    assert_eq!(message.assertions[0].source_quote_status, "exact");
    assert_eq!(message.parameter_hints[0].name, "replyTo");
    assert_eq!(message.parameter_hints[0].status, "lexical_hypothesis");
    assert_eq!(message.parameter_hints[0].value_type, None);
}

#[test]
fn missing_or_ambiguous_quote_cannot_produce_parameter_hint() {
    for (offset, ambiguous) in [(None, false), (Some(0), true), (Some(1), false)] {
        let report = stage(
            &[candidate("diagnosticCode=18", offset, ambiguous)],
            &["diagnosticCode=18"],
            &simplelexer::tablelexer::DocumentAnalysis::parse("diagnosticCode=18"),
        );
        assert!(report.messages[0].parameter_hints.is_empty());
        assert_eq!(
            report.messages[0].assertions[0].source_quote_status,
            "unverified"
        );
    }
}

#[test]
fn prose_and_table_caption_are_not_parameter_hints() {
    let report = stage(
        &[candidate("Table A-5. Transceiver", Some(0), false)],
        &["Table A-5. Transceiver"],
        &simplelexer::tablelexer::DocumentAnalysis::parse("Table A-5. Transceiver"),
    );
    assert!(report.messages[0].parameter_hints.is_empty());
}

#[test]
fn explicit_type_syntax_is_distinct_from_example_value() {
    for (quote, expected_kind, expected_type) in [
        (
            "diagnosticCode=<int 0 to 65535>",
            "definition_syntax",
            Some("int"),
        ),
        (
            "diagnosticCode=&lt;int 0 to 65535>",
            "definition_syntax",
            Some("int"),
        ),
        ("diagnosticCode=20", "assignment_example_or_value", None),
    ] {
        let report = stage(
            &[candidate(quote, Some(0), false)],
            &[quote],
            &simplelexer::tablelexer::DocumentAnalysis::parse(quote),
        );
        let hint = &report.messages[0].parameter_hints[0];
        assert_eq!(hint.name, "diagnosticCode");
        assert_eq!(hint.syntax_kind, expected_kind);
        assert_eq!(hint.value_type.as_deref(), expected_type);
        assert!(hint.constraints.is_empty());
        assert_eq!(hint.required, None);
    }
}

#[test]
fn a_type_looking_string_without_an_exact_anchor_is_not_promoted() {
    let report = stage(
        &[candidate("diagnosticCode=<int 0 to 65535>", Some(1), false)],
        &["diagnosticCode=<int 0 to 65535>"],
        &simplelexer::tablelexer::DocumentAnalysis::parse("diagnosticCode=<int 0 to 65535>"),
    );
    assert!(report.messages[0].parameter_hints.is_empty());
}

#[test]
fn normalized_table_evidence_is_observed_without_claiming_ownership() {
    let source = "| Parameter | Meaning |\n| --- | --- |\n| diagnosticCode | status |\n";
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let report = stage(&[], &[], &analysis);
    assert!(report.messages.is_empty());
    assert_eq!(report.table_evidence.len(), 1);
    assert!(
        report.table_evidence[0]
            .rows
            .iter()
            .any(|row| row.cells.iter().any(|cell| cell == "diagnosticCode"))
    );
}

#[test]
fn semantic_units_keep_voted_relations_without_assigning_message_identity() {
    use super::super::llm_structure::{RowEvidence, SemanticUnit, SourceGraph, StructuralRelation};
    let graph = SourceGraph {
        rows: vec![
            RowEvidence {
                line: 2,
                start: 12,
                previous: None,
                next: Some(35),
                cells: vec!["diagnosticCode".into(), "integer".into()],
            },
            RowEvidence {
                line: 3,
                start: 35,
                previous: Some(12),
                next: None,
                cells: vec!["".into(), "range 0..65535".into()],
            },
        ],
        relations: vec![StructuralRelation {
            earlier_row: 12,
            later_row: 35,
            relation: "entry_description".into(),
            votes: 2,
            valid_attempts: 3,
        }],
        assertions: vec![],
    };
    let units = vec![SemanticUnit {
        entry_row: 12,
        row_starts: vec![12, 35],
        supporting_relations: vec![0],
    }];
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse("");
    let report = stage(&[], &[], &analysis).with_semantic_units(&graph, &units, &[]);
    assert!(report.messages.is_empty());
    assert_eq!(report.semantic_units.len(), 1);
    let unit = &report.semantic_units[0];
    assert_eq!(unit.status, "proposed_voted_continuation");
    assert_eq!(unit.rows[1].cells[1], "range 0..65535");
    assert_eq!(unit.rows[1].normalized_byte_end, None);
    assert_eq!(unit.supporting_relations[0].votes, 2);
}

#[test]
fn invalid_semantic_row_reference_does_not_create_a_unit() {
    use super::super::llm_structure::{SemanticUnit, SourceGraph};
    let graph = SourceGraph {
        rows: vec![],
        relations: vec![],
        assertions: vec![],
    };
    let units = vec![SemanticUnit {
        entry_row: 10,
        row_starts: vec![10, 20],
        supporting_relations: vec![0],
    }];
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse("");
    let report = stage(&[], &[], &analysis).with_semantic_units(&graph, &units, &[]);
    assert!(report.semantic_units.is_empty());
}

#[test]
fn assembly_recognizes_explicit_declarations_in_second_cells() {
    let unit = SemanticUnitEvidence {
        entry_normalized_byte: 12,
        row_normalized_bytes: vec![12, 35],
        rows: vec![
            TableRowEvidence {
                normalized_byte_start: 12,
                normalized_byte_end: None,
                cells: vec![
                    "Timeout (timeoutSec)".into(),
                    "timeoutSec=&lt;int sec>".into(),
                ],
            },
            TableRowEvidence {
                normalized_byte_start: 35,
                normalized_byte_end: None,
                cells: vec![
                    "Diagnostic code (diagnosticCode)".into(),
                    "diagnosticCode=&lt;int 0 to 65535>".into(),
                ],
            },
        ],
        supporting_relations: vec![],
        status: "proposed_voted_continuation",
    };
    let assembled = assemble_unit(&unit);
    assert_eq!(assembled.len(), 2);
    assert_eq!(assembled[0].name, "timeoutSec");
    assert_eq!(assembled[0].type_hint.as_deref(), Some("int"));
    assert_eq!(assembled[0].unit_hint.as_deref(), Some("sec"));
    assert_eq!(assembled[0].evidence_row_starts, vec![12]);
    assert_eq!(assembled[1].name, "diagnosticCode");
    assert_eq!(assembled[1].range_hint.as_deref(), Some("0 to 65535"));
    assert_eq!(assembled[1].evidence_row_starts, vec![35]);
    assert!(assembled.iter().all(|a| a.message_owner.is_none()));
}

#[test]
fn assembly_rejects_examples_prose_and_keeps_conflicting_declarations() {
    let unit = SemanticUnitEvidence {
        entry_normalized_byte: 0,
        row_normalized_bytes: vec![0, 10],
        rows: vec![
            TableRowEvidence {
                normalized_byte_start: 0,
                normalized_byte_end: None,
                cells: vec![
                    "Parameter".into(),
                    "diagnosticCode=20".into(),
                    "diagnosticCode=&lt;int 0 to 65535>".into(),
                ],
            },
            TableRowEvidence {
                normalized_byte_start: 10,
                normalized_byte_end: None,
                cells: vec!["diagnosticCode".into(), "diagnosticCode=<string>".into()],
            },
        ],
        supporting_relations: vec![],
        status: "proposed_voted_continuation",
    };
    let assembled = assemble_unit(&unit);
    assert_eq!(assembled.len(), 2);
    assert_eq!(assembled[0].type_hint.as_deref(), Some("int"));
    assert_eq!(assembled[1].type_hint.as_deref(), Some("string"));
    assert_eq!(assembled[0].evidence_row_starts, vec![0]);
    assert_eq!(assembled[1].evidence_row_starts, vec![10]);
    assert!(declared_parameter("diagnosticCode=20").is_none());
    assert!(declared_parameter("The parameter is integer").is_none());
}

#[test]
fn unassembled_rows_retain_untyped_cells_and_continuations() {
    use super::super::llm_structure::{RowEvidence, SemanticUnit, SourceGraph};
    let graph = SourceGraph {
        rows: vec![
            RowEvidence {
                line: 346,
                start: 110836,
                previous: None,
                next: Some(110910),
                cells: vec![
                    "q Calibration frequency required for sensor.".into(),
                    "2 int sample_rate Hz".into(),
                ],
            },
            RowEvidence {
                line: 347,
                start: 110910,
                previous: Some(110836),
                next: None,
                cells: vec![
                    "Sample rate is in Hz.".into(),
                    "string Channel Used By: A, B,".into(),
                ],
            },
            RowEvidence {
                line: 368,
                start: 114576,
                previous: None,
                next: None,
                cells: vec![
                    "Timeout description".into(),
                    "timeoutSec=&lt;int sec>".into(),
                ],
            },
        ],
        relations: vec![],
        assertions: vec![],
    };
    let units = vec![
        SemanticUnit {
            entry_row: 110836,
            row_starts: vec![110836, 110910],
            supporting_relations: vec![],
        },
        SemanticUnit {
            entry_row: 114576,
            row_starts: vec![114576],
            supporting_relations: vec![],
        },
    ];
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse("");
    let report = stage(&[], &[], &analysis).with_semantic_units(&graph, &units, &[]);
    assert_eq!(report.assembled_parameters.len(), 1);
    assert_eq!(report.assembled_parameters[0].name, "timeoutSec");
    assert_eq!(report.unassembled_semantic_rows.len(), 2);
    assert_eq!(
        report.unassembled_semantic_rows[0].normalized_byte_start,
        110836
    );
    assert_eq!(
        report.unassembled_semantic_rows[1].normalized_byte_start,
        110910
    );
    assert_eq!(
        report.unassembled_semantic_rows[0].cells[1],
        "2 int sample_rate Hz"
    );
    assert!(
        report
            .unassembled_semantic_rows
            .iter()
            .all(|row| row.message_owner.is_none())
    );
}

#[test]
fn hypothetical_units_are_serialized_but_never_assembled() {
    use super::super::llm_structure::{RowEvidence, SemanticUnit, SourceGraph, StructuralRelation};
    let graph = SourceGraph {
        rows: vec![
            RowEvidence {
                line: 361,
                start: 114140,
                previous: None,
                next: Some(114234),
                cells: vec![
                    "The third parameter indicates the selected channel index".into(),
                    "int selected_channel_index".into(),
                ],
            },
            RowEvidence {
                line: 362,
                start: 114234,
                previous: Some(114140),
                next: None,
                cells: vec!["selected channel".into(), "".into()],
            },
        ],
        relations: vec![StructuralRelation {
            earlier_row: 114140,
            later_row: 114234,
            relation: "text_continuation".into(),
            votes: 2,
            valid_attempts: 3,
        }],
        assertions: vec![],
    };
    let hypothetical = vec![SemanticUnit {
        entry_row: 114140,
        row_starts: vec![114140, 114234],
        supporting_relations: vec![0],
    }];
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse("");
    let report = stage(&[], &[], &analysis).with_semantic_units(&graph, &[], &hypothetical);
    assert!(report.semantic_units.is_empty());
    assert!(report.assembled_parameters.is_empty());
    assert!(report.unassembled_semantic_rows.is_empty());
    assert_eq!(report.hypothetical_semantic_units.len(), 1);
    let unit = &report.hypothetical_semantic_units[0];
    assert_eq!(
        unit.status,
        "hypothetical_voted_boundary_without_lexical_anchor"
    );
    assert_eq!(unit.rows[0].cells[1], "int selected_channel_index");
    assert_eq!(unit.supporting_relations[0].votes, 2);
    assert_eq!(unit.supporting_relations[0].valid_attempts, 3);
    let json = serde_json::to_value(&report).expect("serialize diagnostic model");
    assert_eq!(
        json["hypothetical_semantic_units"][0]["entry_normalized_byte"],
        114140
    );
    assert_eq!(
        json["hypothetical_semantic_units"][0]["supporting_relations"][0]["relation"],
        "text_continuation"
    );
}

#[test]
fn multirow_table_retains_column_fragments_in_order() {
    use super::super::llm_structure::{RowEvidence, SemanticUnit, SourceGraph, StructuralRelation};
    let starts = [110836, 110910, 110969, 111057];
    let cells = [
        [
            "q Calibration frequency required for sensor.",
            "2 int sample_rate Hz",
        ],
        ["Sample rate is in Hz.", "string Channel Used By: A, B,"],
        [
            "Calibration required on input (A), output (B) or",
            "or both (for example,\"q 10 B\")",
        ],
        ["both (A/B)", ""],
    ];
    let rows = starts
        .iter()
        .enumerate()
        .map(|(i, start)| RowEvidence {
            line: 346 + i,
            start: *start,
            previous: i.checked_sub(1).map(|j| starts[j]),
            next: starts.get(i + 1).copied(),
            cells: cells[i].iter().map(|value| (*value).to_owned()).collect(),
        })
        .collect();
    let relations = (0..3)
        .map(|i| StructuralRelation {
            earlier_row: starts[i],
            later_row: starts[i + 1],
            relation: "text_continuation".into(),
            votes: 3,
            valid_attempts: 3,
        })
        .collect();
    let graph = SourceGraph {
        rows,
        relations,
        assertions: vec![],
    };
    let units = vec![SemanticUnit {
        entry_row: starts[0],
        row_starts: starts.to_vec(),
        supporting_relations: vec![0, 1, 2],
    }];
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse("");
    let model = stage(&[], &[], &analysis).with_semantic_units(&graph, &units, &[]);
    assert!(model.assembled_parameters.is_empty());
    assert_eq!(model.reconstructed_table_entries.len(), 1);
    let entry = &model.reconstructed_table_entries[0];
    assert_eq!(entry.row_normalized_bytes, starts);
    assert_eq!(entry.first_column_fragments[3], "both (A/B)");
    assert_eq!(
        entry.second_column_fragments[1],
        "string Channel Used By: A, B,"
    );
    assert_eq!(entry.second_column_fragments[3], "");
    assert_eq!(entry.supporting_relations.len(), 3);
    assert!(entry.message_owner.is_none());
    assert_eq!(entry.status, "voted_row_sequence_uninterpreted");
}

#[test]
fn source_entities_preserve_independent_definitions_and_enum_groups() {
    use super::super::message_identity::{
        EnumMember, EnumTable, LogicalEnumGroup, parameter_definitions_from_analysis,
        resolve_parameter_entities,
    };
    let source = "| Parameter | Description |\n| --- | --- |\n| speed | Velocity |\n";
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let definitions = parameter_definitions_from_analysis(&analysis);
    let parameters = resolve_parameter_entities(source, &definitions, &[], &Default::default());
    let tables = [EnumTable {
        header_offset: 100,
        members: vec![EnumMember {
            value: "1".into(),
            description: "Ready".into(),
            row_start: 120,
            row_end: 130,
            declaration_evidence: None,
            duplicate_value: false,
            conflicting_description: false,
            assertion_contexts: vec![],
            withheld_assertion_contexts: vec![],
            overlapping_mapped_assertions: 0,
            contained_mapped_assertions: 0,
            normalized_quote_coverage: None,
        }],
    }];
    let groups = [LogicalEnumGroup {
        caption: None,
        physical_header_offsets: vec![100],
        member_count: 1,
    }];
    let rows = [super::super::message_identity::LogicalRowCandidate {
        header_offset: 0,
        source_rows: vec![(40, 60)],
        cells: vec![vec!["speed".into(), "Velocity".into()]],
        status: "unresolved_structure",
    }];
    let grids = [serde_json::json!({"rows": [{"slots": [{"state": "covered"}]}]})];
    let model = stage(&[], &[], &analysis);
    let baseline = serde_json::to_value(&model).unwrap();
    let mut enriched = serde_json::to_value(model.with_source_entities(
        &parameters,
        &tables,
        &groups,
        &rows,
        &grids,
    ))
    .unwrap();
    let entities = enriched
        .as_object_mut()
        .unwrap()
        .remove("source_entities")
        .unwrap();
    assert_eq!(enriched, baseline);
    assert_eq!(entities["coordinate_space"], "original_source_utf8_bytes");
    assert_eq!(entities["assertion_semantics_verified"], false);
    assert_eq!(
        entities["parameters"]["entities"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        entities["parameters"]["entities"][0]["definition"]["parameter"],
        "speed"
    );
    assert_eq!(entities["enum_tables"][0]["members"][0]["value"], "1");
    assert_eq!(
        entities["literal_enum_mappings"],
        serde_json::json!([{
            "member_id": "enum_member:100:120",
            "table_header_offset": 100,
            "row_start": 120,
            "row_end": 130,
            "value": "1",
            "description": "Ready",
            "duplicate_value": false,
            "conflicting_description": false,
            "status": "literal_source_mapping"
        }])
    );
    assert_eq!(
        entities["logical_enum_groups"][0]["physical_header_offsets"][0],
        100
    );
    assert_eq!(
        entities["logical_rows"],
        serde_json::to_value(&rows).unwrap()
    );
    assert_eq!(
        entities["html_grids"],
        serde_json::to_value(&grids).unwrap()
    );
    assert_eq!(entities["relationships"].as_array().unwrap().len(), 2);
    assert_eq!(entities["relationships"][1]["member_row_start"], 120);
    assert_eq!(
        entities["relationships"][1]["status"],
        "structural_hypothesis"
    );
    assert_eq!(
        entities["relationship_review"]["message_enum_status"],
        "requires_explicit_reference_evidence"
    );
    assert_eq!(
        entities["relationship_review"]["issues"],
        serde_json::json!([])
    );
    assert_eq!(
        entities["entity_registry"]["entries"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(
        entities["entity_registry"]["ambiguous_ids"],
        serde_json::json!([])
    );
    assert_eq!(
        entities["entity_registry"]["entries"][2]["id"],
        "enum_member:100:120"
    );
}

#[test]
fn enum_relationships_require_unique_table_and_group_anchors() {
    use super::super::message_identity::{EnumTable, LogicalEnumGroup};
    let table = || EnumTable {
        header_offset: 10,
        members: vec![],
    };
    let group = |offsets| LogicalEnumGroup {
        caption: None,
        physical_header_offsets: offsets,
        member_count: 0,
    };
    assert_eq!(enum_relationships(&[table()], &[group(vec![10])]).len(), 1);
    assert!(enum_relationships(&[table(), table()], &[group(vec![10])]).is_empty());
    assert!(enum_relationships(&[table()], &[group(vec![11])]).is_empty());
    assert!(enum_relationships(&[table()], &[group(vec![10, 10])]).is_empty());
    assert!(enum_relationships(&[table()], &[group(vec![10]), group(vec![10])]).is_empty());
}

#[test]
fn relationship_review_reports_missing_enum_anchor() {
    use super::super::message_identity::{LogicalEnumGroup, ParameterResolution};
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse("");
    let model = stage(&[], &[], &analysis);
    let parameters = ParameterResolution {
        entities: vec![],
        unresolved_assertions: vec![],
        ambiguous_row_assertions: vec![],
    };
    let groups = [LogicalEnumGroup {
        caption: None,
        physical_header_offsets: vec![99],
        member_count: 0,
    }];
    let review = review_relationships(&model, &parameters, &[], &groups);
    assert_eq!(review.issues.len(), 1);
    assert_eq!(review.issues[0].reason, "missing_table_anchor");
    assert_eq!(review.issues[0].source_offset, Some(99));
}

#[test]
fn registry_preserves_duplicate_anchors_and_group_order_independence() {
    use super::super::message_identity::{EnumTable, LogicalEnumGroup, ParameterResolution};
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse("");
    let model = stage(&[], &[], &analysis);
    let parameters = ParameterResolution {
        entities: vec![],
        unresolved_assertions: vec![],
        ambiguous_row_assertions: vec![],
    };
    let tables = [
        EnumTable {
            header_offset: 10,
            members: vec![],
        },
        EnumTable {
            header_offset: 10,
            members: vec![],
        },
    ];
    let groups = [
        LogicalEnumGroup {
            caption: None,
            physical_header_offsets: vec![20, 10],
            member_count: 0,
        },
        LogicalEnumGroup {
            caption: None,
            physical_header_offsets: vec![10, 20],
            member_count: 0,
        },
    ];
    let registry = projection_index(&model, &parameters, &tables, &groups);
    assert_eq!(registry.entries.len(), 4);
    assert_eq!(
        registry.ambiguous_ids,
        vec!["enum_group:10:20".to_owned(), "enum_table:10".to_owned()]
    );
    assert_eq!(registry.entries[2].id, registry.entries[3].id);
}

#[test]
fn candidate_equivalence_preserves_evidence_and_isolates_unknowns() {
    use serde_json::json;
    let make_group = |index: usize, status: &str, id: &str, condition: &str| {
        json!({
            "group_index": index,
            "normalized_group": {
                "kind": "relations",
                "hypothesis": {
                    "subject": "Field", "subject_kind": "parameter",
                    "predicate": "has_default", "object": "42",
                    "object_kind": "value", "conditions": [condition]
                },
                "occurrences": [{"evidence_quote": format!("source {index}")}]
            },
            "references": [
                {"field": "subject", "name": "Field", "status": status,
                 "candidates": [{"id": id, "entry_index": 1}]},
                {"field": "object", "name": "42", "status": "literal", "term_kind": "value"}
            ]
        })
    };
    let input = json!({"groups": [
        make_group(0, "unique_candidate", "a", "enabled"),
        make_group(1, "unique_candidate", "a", "enabled"),
        make_group(2, "unique_candidate", "b", "enabled"),
        make_group(3, "unique_candidate", "a", "disabled"),
        make_group(4, "unresolved", "a", "enabled"),
        make_group(5, "unresolved", "a", "enabled"),
        make_group(6, "ambiguous", "a", "enabled")
    ]});
    let report = candidate_equivalence_groups(&input);
    assert_eq!(report["input_group_count"], 7);
    assert_eq!(report["group_count"], 6);
    assert_eq!(report["identity_verified"], false);
    let groups = report["groups"].as_array().unwrap();
    let merged = groups
        .iter()
        .find(|g| g["members"].as_array().unwrap().len() == 2)
        .unwrap();
    assert_eq!(merged["members"][0], input["groups"][0]);
    assert_eq!(merged["members"][1], input["groups"][1]);
    assert_eq!(report, candidate_equivalence_groups(&input));
}

#[test]
fn candidate_equivalence_isolates_missing_and_blank_names() {
    use serde_json::json;
    let group = |name: serde_json::Value| {
        json!({
            "normalized_group": {"kind": "relations", "hypothesis": {
                "subject": "Field", "predicate": "has_default", "object": name
            }},
            "references": [
                {"field": "subject", "name": "Field", "status": "unique_candidate",
                 "candidates": [{"id": "a", "entry_index": 1}]},
                {"field": "object", "name": name, "status": "literal", "term_kind": "value"}
            ]
        })
    };
    for name in [json!(null), json!(""), json!(" ")] {
        let entry = group(name);
        let report = candidate_equivalence_groups(&json!({"groups": [entry.clone(), entry]}));
        assert_eq!(report["group_count"], 2);
        assert!(
            report["groups"]
                .as_array()
                .unwrap()
                .iter()
                .all(|group| group["candidate_equivalence"] == false)
        );
    }
}

#[test]
fn located_ownerless_assertions_do_not_create_message_entities() {
    let source = "The mixer cannot run dry.\n";
    let (candidates, rejected) = super::super::assertion_staging::stage_window_assertions(
        r#"{"facts":[{"statement":"The mixer cannot run dry.","segment_id":"S1","scope":"document"}]}"#,
        source,
        0..source.len(),
        "window-0-candidate-",
        0,
    ).unwrap();
    assert_eq!(rejected, 0);
    let model = stage(
        &candidates,
        &[source],
        &simplelexer::tablelexer::DocumentAnalysis::parse(source),
    );
    assert_eq!(model.messages[0].identity_status, "owner_unresolved");
    assert_eq!(model.messages[0].scope_proposal, AssertionScope::Document);
    assert_eq!(model.messages[0].assertions[0].source_quote_status, "exact");
    let parameters = super::super::message_identity::ParameterResolution {
        entities: vec![],
        unresolved_assertions: vec![],
        ambiguous_row_assertions: vec![],
    };
    let registry = projection_index(&model, &parameters, &[], &[]);
    assert!(registry.entries.is_empty());
}
