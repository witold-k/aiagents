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
        "classified_enum_rows": {"members": [{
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
    let report =
        serde_json::json!({"status": "completed", "classified_enum_rows": {"members": rows}});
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
        facts: vec![CandidateFact {
            statement: "01 indicates standby".into(),
            segment_id: "S1".into(),
            evidence_quote: Some(quote.into()),
            source_byte_offset: Some(offset),
            source_locator_ambiguous: false,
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
        facts: vec![CandidateFact {
            statement: "A table lists two states.".into(),
            segment_id: "S1".into(),
            evidence_quote: Some(quote.into()),
            source_byte_offset: Some(start),
            source_locator_ambiguous: false,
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
