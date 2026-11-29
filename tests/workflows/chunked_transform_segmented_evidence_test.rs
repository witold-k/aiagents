use super::*;

#[test]
fn repeated_statement_same_line_preserves_both_exact_offsets() {
    let source = "Type: A\nrepeat here and repeat here";
    let part = Chunk {
        start_byte: 0,
        start_line: 1,
        end_line: 2,
        text: source.into(),
    };
    let mut facts = Vec::new();
    let offsets: Vec<usize> = source.match_indices("repeat").map(|(i, _)| i).collect();
    for &offset in &offsets {
        record_positioned_candidate_fact(
            &mut facts,
            "identical assertion".into(),
            "repeat".into(),
            0,
            &part,
            Some(offset),
        );
    }
    // One published assertion, two independently located occurrences.
    let found = &facts;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].evidence_occurrences.len(), 2);
    assert_eq!(found[0].source_byte_offset, Some(offsets[0]));
    assert_eq!(
        found[0]
            .evidence_occurrences
            .iter()
            .map(|o| o.source_byte_offset)
            .collect::<Vec<_>>(),
        offsets.iter().copied().map(Some).collect::<Vec<_>>()
    );
    assert!(
        found[0]
            .evidence_occurrences
            .iter()
            .all(|o| o.start_line == 2)
    );
    record_positioned_candidate_fact(
        &mut facts,
        "identical assertion".into(),
        "repeat".into(),
        0,
        &part,
        Some(offsets[0]),
    );
    assert_eq!(facts[0].evidence_occurrences.len(), 2);
}

#[test]
fn positioned_candidate_facts_keep_distinct_source_lines() {
    let source = "Type: A | command\n| first | value |\n| second | value |\n";
    let part = Chunk {
        start_byte: 0,
        start_line: 1,
        end_line: 3,
        text: source.into(),
    };
    let mut facts = Vec::new();
    let q1 = "| first | value |";
    let q2 = "| second | value |";
    record_positioned_candidate_fact(
        &mut facts,
        "first".into(),
        q1.into(),
        0,
        &part,
        Some(source.find(q1).unwrap()),
    );
    record_positioned_candidate_fact(
        &mut facts,
        "second".into(),
        q2.into(),
        0,
        &part,
        Some(source.find(q2).unwrap()),
    );
    let found = &facts;
    assert_eq!((found[0].start_line, found[0].end_line), (2, 2));
    assert_eq!((found[1].start_line, found[1].end_line), (3, 3));
    assert_ne!(found[0].source_byte_offset, found[1].source_byte_offset);
    assert_eq!(
        found[0].evidence_occurrences[0].source_byte_offset,
        found[0].source_byte_offset
    );
}

#[test]
fn ids_are_stable_and_preserve_unicode_source() {
    let source = "Command Q: query status\nÜnicode and evidence\n";
    let segments = evidence_segments(source);
    assert_eq!(segments[0].id, "S1");
    assert_eq!(
        segments.iter().map(|s| s.text.as_str()).collect::<String>(),
        source
    );
    let original = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let normalized = simplelexer::tablelexer::normalize_table_text(source);
    let view = entity_registry::RegistrySource {
        analysis: &original,
        normalized: &normalized,
        pre_normalized: source,
    };
    assert!(segmented_source(source, 0, &view).contains("[S2]"));
}

#[test]
fn explicit_type_labels_preserve_identifier_length_and_case() {
    assert_eq!(explicit_type_label("Type: CONNECT"), Some("CONNECT"));
    assert_eq!(explicit_type_label("Type: connect"), Some("connect"));
    assert_eq!(explicit_type_label("Type: 0x03 | Read"), Some("0x03"));
    assert_eq!(explicit_type_label("Type: "), None);
    assert_eq!(
        section_type_for_line("Type: getStatus\nDetails", 1),
        Some("getStatus")
    );
    assert_eq!(
        section_type_for_line("Type: CONNECT | description\nDetails", 1),
        None
    );
}

#[test]
fn readable_message_paths_are_safe_and_reversible() {
    for identifier in ["G", "g", "foo/bar", "a_b", "ä", "../x"] {
        let path = encoded_message_path(identifier);
        assert!(valid_spec_path(&path));
        assert_eq!(
            encoded_message_identifier(&path).as_deref(),
            Some(identifier)
        );
    }
    assert_eq!(encoded_message_path("G"), "messages/id_G_47.md");
    assert_eq!(
        encoded_message_path("foo/bar"),
        "messages/id_foo-bar_666f6f2f626172.md"
    );
    assert!(!valid_spec_path("messages/id_wrong_47.md"));
    assert!(encoded_message_identifier("messages/id_ff.md").is_none());
    assert_eq!(
        encoded_message_identifier("messages/id_47.md").as_deref(),
        Some("G")
    );
}

#[test]
fn complete_html_rows_expose_original_cells_without_renderer_labels() {
    let source = "<table><tr><th>Mark</th><th>Policy</th></tr><tr><td>A7</td><td>Hold until noon.</td></tr></table>\n";
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let normalized = simplelexer::tablelexer::normalize_table_text(source);
    assert!(normalized.text.contains("Type: A7"));
    let view = entity_registry::RegistrySource {
        analysis: &analysis,
        normalized: &normalized,
        pre_normalized: source,
    };
    let display = segmented_source(&normalized.text, 0, &view);
    assert!(display.contains("[S2] [\"A7\",\"Hold until noon.\"]"));
    assert!(!display.contains("Type:"));
    let segment = evidence_segments(&normalized.text).remove(1);
    assert_eq!(segment.id, "S2");
    assert_eq!(segment.text, "Type: A7 | Hold until noon.\n");
}
