use super::super::assertion_staging::stage_window_assertions;
use super::*;

#[test]
fn enum_inventory_keeps_zero_padded_spellings_and_tables_separate() {
    let source = "| Code | Description |\n| --- | --- |\n| 1 | Busy |\n| 01 | Idle |\n\nText.\n\n| Code | Description |\n| --- | --- |\n| 1 | Ready |\n";
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let inventory = enum_inventory(&analysis);
    assert_eq!(inventory.len(), 2);
    assert_eq!(inventory[0].members.len(), 2);
    assert!(
        inventory[0]
            .members
            .iter()
            .all(|m| !m.duplicate_value && !m.conflicting_description)
    );
    assert!(!inventory[1].members[0].duplicate_value);
}

#[test]
fn classified_inventory_uses_arbitrary_headers_without_legacy_fallback() {
    let source = "| Symbol | Meaning |\n| --- | --- |\n| X | Ready |\n\nText.\n\n| Code | Description |\n| --- | --- |\n| 1 | Busy |\n";
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let (table, row) = analysis
        .source_row_at(source.find("| X |").unwrap())
        .unwrap();
    let report = serde_json::json!({
        "status": "completed",
        "classified_enum_rows": {"value_column": 0, "description_column": 1, "members": [{
            "value": "X", "description": "Ready",
            "original_source": {
                "table_header_offset": table.rows[0].span.start,
                "row_start": row.span.start, "row_end": row.span.end
            }
        }]}
    });
    assert_eq!(enum_inventory(&analysis).len(), 1);
    assert!(classified_enum_inventory(&analysis, &[]).is_empty());
    let inventory = classified_enum_inventory(&analysis, std::slice::from_ref(&report));
    assert_eq!(inventory.len(), 1);
    assert_eq!(inventory[0].members[0].value, "X");
    let mut invalid_value = report.clone();
    invalid_value["classified_enum_rows"]["members"][0]["value"] = serde_json::json!("x");
    assert!(classified_enum_inventory(&analysis, &[invalid_value]).is_empty());
    let mut invalid_span = report.clone();
    invalid_span["classified_enum_rows"]["members"][0]["original_source"]["row_end"] =
        serde_json::json!(row.span.end - 1);
    assert!(classified_enum_inventory(&analysis, &[invalid_span]).is_empty());
    let mut missing_column = report.clone();
    missing_column["classified_enum_rows"]["value_column"] = serde_json::Value::Null;
    assert!(classified_enum_inventory(&analysis, &[missing_column]).is_empty());
    assert!(classified_enum_inventory(&analysis, &[report.clone(), report]).is_empty());
}

#[test]
fn explicit_headers_distinguish_table_contexts() {
    assert_eq!(
        table_context_kind(&["Code", "Description"], &["17", "Busy"]),
        "enum"
    );
    assert_eq!(
        table_context_kind(&["Parameter", "Description"], &["speed", "Velocity"]),
        "parameter"
    );
    assert_eq!(
        table_context_kind(&["Key", "Value"], &["mode", "auto"]),
        "key_value"
    );
    assert_eq!(
        table_context_kind(&["Code", "Description"], &["", "Continuation"]),
        "other"
    );
    assert_eq!(
        table_context_kind(&["Code", "Code", "Description"], &["1", "2", "Busy"]),
        "other"
    );
    assert_eq!(
        table_context_kind(&["Code", "Description"], &["1"]),
        "other"
    );
}

#[test]
fn classified_enums_preserve_spelling_and_flag_only_exact_duplicates() {
    let source = "| Symbol | State |\n| --- | --- |\n| 1 | Ready |\n| 01 | Idle |\n| A | Busy |\n| a | Paused |\n| A | Unavailable |\n| x | Offline |\n| x | Offline |\n";
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let entries = [
        ("1", "Ready"),
        ("01", "Idle"),
        ("A", "Busy"),
        ("a", "Paused"),
        ("A", "Unavailable"),
        ("x", "Offline"),
        ("x", "Offline"),
    ];
    let mut offset = 0;
    let rows: Vec<_> = entries
        .into_iter()
        .map(|(value, description)| {
            let row_text = format!("| {value} | {description} |");
            let start = offset + source[offset..].find(&row_text).unwrap();
            let (table, row) = analysis.source_row_at(start).unwrap();
            offset = row.span.end;
            serde_json::json!({
                "value": value,
                "description": description,
                "original_source": {
                    "table_header_offset": table.rows[0].span.start,
                    "row_start": row.span.start,
                    "row_end": row.span.end
                }
            })
        })
        .collect();
    let report = serde_json::json!({
        "status": "completed",
        "classified_enum_rows": {"value_column": 0, "description_column": 1, "members": rows}
    });
    let inventory = classified_enum_inventory(&analysis, &[report]);
    let members = &inventory[0].members;
    let flags: Vec<_> = members
        .iter()
        .map(|member| {
            (
                member.value.as_str(),
                member.duplicate_value,
                member.conflicting_description,
            )
        })
        .collect();
    assert_eq!(
        flags,
        [
            ("1", false, false),
            ("01", false, false),
            ("A", true, true),
            ("a", false, false),
            ("A", true, true),
            ("x", true, false),
            ("x", true, false)
        ]
    );
    for member in &members[2..] {
        let evidence = member.declaration_evidence.as_ref().unwrap();
        assert_eq!(evidence.row_quote, source[member.row_start..member.row_end]);
    }
    assert_ne!(members[5].row_start, members[6].row_start);
}

#[test]
fn classified_declarations_keep_exact_bytes_and_physical_scope_without_owners() {
    let source = concat!(
        "Résumé\n\n",
        "| Explanation | Ignored | Form |\r\n",
        "| --- | --- | --- |\r\n",
        "| Attente | x | Ready_Mode |\r\n",
        "| En cours | x | ready_Mode |\r\n\r\n",
        "Another context\n\n",
        "| Explanation | Ignored | Form |\n",
        "| --- | --- | --- |\n",
        "| Exécution | y | Ready_Mode |\n",
    );
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let reports: Vec<_> = analysis
        .tables
        .iter()
        .map(|entry| {
            let table = analysis.table(entry);
            let rows: Vec<_> = table.rows.iter().skip(2).map(|row| {
                serde_json::json!({
                    "value": row.cells[2].text,
                    "description": row.cells[0].text,
                    "original_source": {
                        "table_header_offset": table.rows[0].span.start,
                        "row_start": row.span.start,
                        "row_end": row.span.end
                    }
                })
            }).collect();
            serde_json::json!({
                "status": "completed",
                "classified_enum_rows": {"value_column": 2, "description_column": 0, "members": rows}
            })
        })
        .collect();
    let inventory = classified_enum_inventory(&analysis, &reports);
    let reversed: Vec<_> = reports.iter().rev().cloned().collect();
    assert_eq!(
        serde_json::to_vec(&inventory).unwrap(),
        serde_json::to_vec(&classified_enum_inventory(&analysis, &reversed)).unwrap()
    );
    assert_eq!(inventory.len(), 2);
    assert_ne!(inventory[0].header_offset, inventory[1].header_offset);
    let members: Vec<_> = inventory.iter().flat_map(|table| &table.members).collect();
    assert_eq!(
        members
            .iter()
            .map(|member| member.value.as_str())
            .collect::<Vec<_>>(),
        ["Ready_Mode", "ready_Mode", "Ready_Mode"]
    );
    for member in members {
        assert!(!member.duplicate_value && !member.conflicting_description);
        assert!(member.assertion_contexts.is_empty());
        let evidence = member.declaration_evidence.as_ref().unwrap();
        assert_eq!(evidence.status, "classified_literal_declaration");
        assert_eq!(evidence.row_quote, source[member.row_start..member.row_end]);
        for (cell, expected, column) in [
            (&evidence.value_cell, &member.value, 2),
            (&evidence.description_cell, &member.description, 0),
        ] {
            assert_eq!(cell.column, column);
            assert_eq!(cell.quote, source[cell.start..cell.end]);
            assert_eq!(&cell.quote, expected);
        }
    }
}

#[test]
fn classified_row_accepts_a_source_attributed_assertion_without_a_message_owner() {
    let source = concat!(
        "Type: ReadTemperature\n",
        "Type: ReadTemperature is a message.\n\n",
        "| Parameter | Description |\n",
        "| --- | --- |\n",
        "| sampleCount | Number of readings |\n\n",
        "| Interpretation | Token |\n",
        "| --- | --- |\n",
        "| Waiting for a sensor | WaitSensor |\n",
    );
    let original = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let normalized = simplelexer::tablelexer::normalize_table_text(source);
    let rendered = simplelexer::tablelexer::DocumentAnalysis::parse(&normalized.text);
    let segments = super::super::evidence_segments(&normalized.text);
    let segment_id = |text| {
        &segments
            .iter()
            .find(|segment| segment.text.contains(text))
            .unwrap()
            .id
    };
    let response = serde_json::json!({"facts": [
        {"statement": "Type: ReadTemperature is a message.",
            "segment_id": segment_id("is a message")},
        {"statement": "sampleCount is the number of readings.", "segment_id": segment_id("sampleCount")},
        {"statement": "WaitSensor denotes waiting for a sensor.", "segment_id": segment_id("WaitSensor")},
        {"statement": "WaitSensor denotes failure.", "segment_id": "S999"}
    ]}).to_string();
    let (candidates, rejected) = stage_window_assertions(
        &response,
        &normalized.text,
        0..normalized.text.len(),
        "window-0-candidate-",
        0,
    )
    .unwrap();
    assert_eq!(rejected.len(), 1);
    assert_eq!(candidates.len(), 3);
    assert!(
        candidates
            .iter()
            .all(|candidate| candidate.proposed_name.is_empty())
    );
    let (table, row) = original
        .source_row_at(source.find("| Waiting").unwrap())
        .unwrap();
    let report = serde_json::json!({
        "status": "completed",
        "classified_enum_rows": {"value_column": 1, "description_column": 0, "members": [{
            "value": "WaitSensor", "description": "Waiting for a sensor",
            "original_source": {
                "table_header_offset": table.rows[0].span.start,
                "row_start": row.span.start, "row_end": row.span.end
            }
        }]}
    });
    let stats = original_table_role_stats_with_inventory(
        &candidates,
        &[&normalized.text],
        &[0],
        &rendered,
        &normalized,
        (&original, source),
        classified_enum_inventory(&original, &[report]),
    );
    assert_eq!(stats.exact_mapping, 3);
    assert_eq!(stats.outside_table, 1);
    assert_eq!(stats.parameter_row, 1);
    let member = &stats.enum_inventory[0].members[0];
    assert!(member.declaration_evidence.is_some());
    assert_eq!(member.assertion_contexts.len(), 1);
    assert_eq!(member.assertion_contexts[0].candidate_id, candidates[2].id);
    assert_eq!(member.assertion_contexts[0].evidence_quote, row.text);
    assert!(member.assertion_contexts[0].exact_original_mapping);
}

#[test]
fn zero_padded_enum_member_can_keep_its_own_positional_assertion_context() {
    let source = "| Code | Description |\n| --- | --- |\n| 1 | Ready |\n| 01 | Standby |\n";
    let original = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let normalized = simplelexer::tablelexer::normalize_table_text(source);
    let quote = "Standby";
    let offset = normalized.text.find(quote).unwrap();
    let candidate = MessageCandidate {
        id: "window-0-candidate-0".into(),
        proposed_name: "fixture".into(),
        scope: Default::default(),
        facts: vec![CandidateFact {
            statement: "01 indicates standby".into(),
            segment_id: "S1".into(),
            evidence_quote: Some(quote.into()),
            source_byte_offset: Some(offset),
            source_locator_ambiguous: false,
            entity: Default::default(),
            statement_byte_offset: None,
        }],
    };
    let stats = original_table_role_stats(
        &[candidate],
        &[&normalized.text],
        &[0],
        &simplelexer::tablelexer::DocumentAnalysis::parse(&normalized.text),
        &normalized,
        &original,
        source,
    );
    let members = &stats.enum_inventory[0].members;
    assert_eq!(members[0].value, "1");
    assert!(members[0].assertion_contexts.is_empty());
    assert_eq!(members[1].value, "01");
    assert_eq!(members[1].assertion_contexts.len(), 1);
    assert_eq!(members[1].assertion_contexts[0].evidence_quote, quote);
    let coverage = members[1].normalized_quote_coverage.as_ref().unwrap();
    assert_eq!(coverage.overlapping_occurrences, 1);
    assert_eq!(coverage.contained_occurrences, 1);
    assert_eq!(coverage.containing_source_windows, [1]);
    assert_eq!(coverage.overlapping_without_original_mapping, 0);
}

#[test]
fn enum_coverage_reports_rendered_quotes_without_an_original_span() {
    let source = concat!(
        "<table><tr><th>Code</th><th>Description</th></tr>",
        "<tr><td>1</td><td>Ready</td></tr>",
        "<tr><td>2</td><td>Idle</td></tr></table>",
    );
    let normalized = simplelexer::tablelexer::normalize_table_text(source);
    let rendered = simplelexer::tablelexer::DocumentAnalysis::parse(&normalized.text);
    let original = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let start = normalized.text.find("Ready").unwrap();
    let end = normalized.text.find("Idle").unwrap() + "Idle".len();
    let quote = &normalized.text[start..end];
    assert!(!source.contains(quote));
    let candidate = MessageCandidate {
        id: "window-0-candidate-0".into(),
        proposed_name: "fixture".into(),
        scope: Default::default(),
        facts: vec![CandidateFact {
            statement: "A table lists two states.".into(),
            segment_id: "S1".into(),
            evidence_quote: Some(quote.into()),
            source_byte_offset: Some(start),
            source_locator_ambiguous: false,
            entity: Default::default(),
            statement_byte_offset: None,
        }],
    };
    let stats = original_table_role_stats(
        &[candidate],
        &[&normalized.text],
        &[0],
        &rendered,
        &normalized,
        &original,
        source,
    );

    assert_eq!(stats.unmapped, 1);
    let members = &stats.enum_inventory[0].members;
    assert_eq!(members.len(), 2);
    for member in members {
        assert_eq!(member.overlapping_mapped_assertions, 0);
        assert!(member.assertion_contexts.is_empty());
        let coverage = member.normalized_quote_coverage.as_ref().unwrap();
        assert_eq!(coverage.overlapping_occurrences, 1);
        assert_eq!(coverage.contained_occurrences, 0);
        assert_eq!(coverage.overlapping_without_original_mapping, 1);
    }
}

#[test]
fn competing_value_literal_withholds_positional_enum_context() {
    let source = concat!(
        "| Result | Glyph |\n",
        "| --- | --- |\n",
        "| Begin | Ω-24 |\n",
        "| Hold | Ω-25 |\n",
    );
    let original = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let normalized = simplelexer::tablelexer::normalize_table_text(source);
    let rendered = simplelexer::tablelexer::DocumentAnalysis::parse(&normalized.text);
    let members: Vec<_> = [("Ω-24", "Begin"), ("Ω-25", "Hold")]
        .into_iter()
        .map(|(value, description)| {
            let start = source.find(&format!("| {description} |")).unwrap();
            let (table, row) = original.source_row_at(start).unwrap();
            serde_json::json!({
                "value": value, "description": description,
                "original_source": {
                    "table_header_offset": table.rows[0].span.start,
                    "row_start": start, "row_end": row.span.end
                }
            })
        })
        .collect();
    let report = serde_json::json!({
        "status": "completed",
        "classified_enum_rows": {"value_column": 1, "description_column": 0, "members": members}
    });
    let quote = "| Hold | Ω-25 |\n";
    let at = normalized.text.find(quote).unwrap();
    let (candidates, rejected) = stage_window_assertions(
        r#"{"facts":[
            {"statement":"The result Ω-24 means begin.","segment_id":"S1"},
            {"statement":"The result Ω-25 means hold.","segment_id":"S1"},
            {"statement":"Hold is a current result.","segment_id":"S1"}
        ]}"#,
        &normalized.text,
        at..at + quote.len(),
        "window-0-candidate-",
        0,
    )
    .unwrap();
    assert_eq!(rejected.len(), 0);
    let stats = original_table_role_stats_with_inventory(
        &candidates,
        &[&normalized.text],
        &[0],
        &rendered,
        &normalized,
        (&original, source),
        classified_enum_inventory(&original, &[report]),
    );
    let row = &stats.enum_inventory[0].members[1];
    assert_eq!(row.contained_mapped_assertions, 3);
    assert_eq!(row.assertion_contexts.len(), 2);
    assert_eq!(row.withheld_assertion_contexts.len(), 1);
    let withheld = &row.withheld_assertion_contexts[0];
    assert_eq!(withheld.competing_values, ["Ω-24"]);
    assert_eq!(withheld.context.evidence_quote, quote);
    assert_eq!(withheld.context.statement, "The result Ω-24 means begin.");
}
