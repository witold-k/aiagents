use super::*;

#[test]
fn extraction_context_preserves_previous_type_and_excludes_current_evidence() {
    let source = "## Type: G\nG description\ncontinued G parameters\n";
    let part = Chunk {
        start_byte: "## Type: G\nG description\n".len(),
        start_line: 3,
        end_line: 3,
        text: "continued G parameters\n".to_owned(),
    };
    let context = preceding_extraction_context(source, part.start_byte);
    assert!(context.contains("Type: G"));
    assert!(!context.contains("continued G parameters"));
    assert!(context.contains("not evidence"));
}

#[test]
fn recovery_context_stops_at_subwindow_boundary() {
    let source = "Type: G\nfirst fact\nType: g\nsecond fact\n";
    let part = Chunk {
        start_byte: 0,
        start_line: 1,
        end_line: 4,
        text: source.to_owned(),
    };
    let context = preceding_extraction_context(source, part.text.find("second fact\n").unwrap());
    assert!(context.contains("Type: g"));
    assert!(!context.contains("second fact"));
}

mod checkpoint_review_tests {
    use super::*;

    #[test]
    fn checkpoint_requires_explicit_warning_status() {
        let missing_status = r#"{"version":36,"applicability_reviews":[],"relationship_reviews":[],"source_fingerprint":"test","next_chunk":0,"coverage_next_chunk":0,"assertions_resolved":false,"assertion_groups":[],"fact_audit_cursor":0,"audit":null}"#;
        assert!(serde_json::from_str::<ExtractionCheckpoint>(missing_status).is_err());
    }

    #[test]
    fn explicitly_clean_checkpoint_stays_clean() {
        let checkpoint: ExtractionCheckpoint = serde_json::from_str(
            r#"{"version":36,"applicability_reviews":[],"relationship_reviews":[],"source_fingerprint":"test","next_chunk":0,"coverage_next_chunk":0,"assertions_resolved":false,"assertion_groups":[],"fact_audit_cursor":0,"unresolved_findings":false,"audit":null}"#,
        )
        .unwrap();
        assert!(!checkpoint.unresolved_findings);
    }

    #[test]
    fn completed_positional_decisions_survive_and_detect_partial_checkpoint_copies() {
        use serde_json::{Value, json};
        let dir = std::env::temp_dir().join(format!(
            "aifix-positional-checkpoint-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("checkpoint.json");
        let base = json!({
            "version":36,"source_fingerprint":"original","next_chunk":0,"coverage_next_chunk":0,
            "unresolved_findings":true,"assertions_resolved":false,"assertion_groups":[],
            "fact_audit_cursor":0,"applicability_reviews":[],"relationship_reviews":[],
            "message_formalization_reviews":{"owner":{"fingerprint":"scope","records":{}}}
        });
        let load = |value: &Value| {
            fs::write(&path, serde_json::to_vec(value).unwrap()).unwrap();
            load_checkpoint(&path, &["original"], 1).map(Option::unwrap)
        };
        let decision = |position, result| {
            json!({
                "position":position,"proposal":{"id":"reading","at":position,"type":"integer",
                    "optional":false,"evidence":[1]},"numbered_evidence":{"1":"evidence:0:7"},
                "reply":json!({"entailed":result}).to_string(),"inference_profile":"profile",
                "binding":format!("witness-{position}")
            })
        };
        let mut earlier = base.clone();
        earlier["positional_review_receipts"] =
            json!({"owner":[decision(0,true),decision(1,false)]});
        let resumed = load(&earlier).unwrap();
        save_checkpoint(&path, &resumed).unwrap();
        let stored: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let expected = &resumed.message_formalization_reviews["owner"].position_reviews;
        assert_eq!(
            stored["positional_review_receipts"]["owner"],
            json!(expected)
        );
        assert!(stored["positional_review_receipts_fingerprint"].is_string());
        let mut malformed = stored.clone();
        malformed["positional_review_receipts_fingerprint"] = json!({"unexpected":true});
        assert!(
            load(&malformed)
                .unwrap_err()
                .contains("Invalid checkpoint positional review fingerprint")
        );
        malformed["version"] = json!(35);
        assert!(
            load(&malformed)
                .unwrap_err()
                .contains("schema 35; expected 36")
        );
        assert_eq!(
            load(&stored).unwrap().message_formalization_reviews["owner"]
                .position_reviews
                .len(),
            2
        );
        let mut partial = stored.clone();
        partial["positional_review_receipts"]["owner"]
            .as_array_mut()
            .unwrap()
            .pop();
        assert!(
            load(&partial)
                .unwrap_err()
                .contains("differ from saved decisions")
        );
        let mut missing = stored;
        missing
            .as_object_mut()
            .unwrap()
            .remove("positional_review_receipts");
        assert!(
            load(&missing)
                .unwrap_err()
                .contains("Missing checkpoint positional review receipts")
        );
        let original = load(&base).unwrap();
        assert!(
            original.message_formalization_reviews["owner"]
                .position_reviews
                .is_empty()
        );
        save_checkpoint(&path, &original).unwrap();
        let saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert!(
            saved
                .get("positional_review_receipts_fingerprint")
                .is_none()
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn recovery_state_survives_checkpoint_roundtrip() {
        let mut checkpoint: ExtractionCheckpoint = serde_json::from_str(
            r#"{"version":36,"applicability_reviews":[],"relationship_reviews":[],"source_fingerprint":"test","next_chunk":23,"coverage_next_chunk":0,"assertions_resolved":false,"assertion_groups":[],"fact_audit_cursor":0,"unresolved_findings":false}"#,
        )
        .unwrap();
        checkpoint.recovery_chunk = Some(23);
        checkpoint.recovery_pending = vec![2..13, 11..17];
        checkpoint.recovery_candidates = assertion_staging::stage_window_assertions(
            r#"{"facts":[{"statement":"Previously extracted.","segment_id":"S1"}]}"#,
            "source quote here",
            0..17,
            "window-23-candidate-",
            0,
        )
        .unwrap()
        .0;
        let encoded = serde_json::to_string(&checkpoint).unwrap();
        let resumed: ExtractionCheckpoint = serde_json::from_str(&encoded).unwrap();
        assert_eq!(resumed.recovery_chunk, Some(23));
        assert_eq!(resumed.recovery_pending, vec![2..13, 11..17]);
        assert_eq!(resumed.recovery_candidates, checkpoint.recovery_candidates);
    }

    #[test]
    fn incompatible_checkpoint_is_rejected_without_modification() {
        let path = std::env::temp_dir().join(format!(
            "aiagents-incompatible-checkpoint-{}.json",
            std::process::id()
        ));
        let old = r#"{"version":35,"source_fingerprint":"test","next_chunk":0,"coverage_next_chunk":0,"assertions_resolved":false,"assertion_groups":[],"fact_audit_cursor":0,"unresolved_findings":false}"#;
        fs::write(&path, old).unwrap();
        let result = load_checkpoint(&path, &["test"], 1);
        let preserved = fs::read_to_string(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert!(result.unwrap_err().contains("schema 35; expected 36"));
        assert_eq!(preserved, old);
    }

    #[test]
    fn detects_legacy_internal_envelopes() {
        assert!(internal_workflow_marker(
            "=== CONSOLIDATED SPECIFICATION ==="
        ));
        assert!(!internal_workflow_marker("# General protocol rules"));
    }
}

fn record_for_test(
    facts: &mut BTreeMap<String, Vec<SourceFact>>,
    path: &str,
    statements: &str,
    chunk: usize,
    start_line: usize,
    end_line: usize,
) {
    let part = Chunk {
        start_byte: 0,
        start_line,
        end_line,
        text: statements.to_owned(),
    };
    for statement in statements.split("\n\n") {
        record_positioned_candidate_fact(
            facts.entry(path.to_owned()).or_default(),
            statement.to_owned(),
            statement.to_owned(),
            chunk,
            &part,
            statements.find(statement),
        );
    }
}

mod json_output_tests {
    use super::*;

    #[test]
    fn json_output_preserves_facts_and_creates_manifest() {
        let root = std::env::temp_dir().join(format!(
            "aiagents-json-output-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let output = root.join("result");
        let mut files = BTreeMap::new();
        files.insert("general.md".to_owned(), "# General".to_owned());
        files.insert("messages/b.md".to_owned(), "# Message B".to_owned());
        let mut facts = BTreeMap::new();
        record_for_test(&mut facts, "general.md", "# General", 0, 1, 2);
        record_for_test(&mut facts, "messages/b.md", "# Message B", 1, 3, 4);
        write_spec_directory(
            &output,
            &files,
            Path::new("source.md"),
            true,
            &BTreeMap::new(),
            &facts,
            &serde_json::json!({}),
        )
        .unwrap();
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(output.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest["verification"], "unverified");
        assert_eq!(manifest["files"][0], "general.json");
        assert_eq!(manifest["files"][1], "messages/b.json");
        let spec: serde_json::Value =
            serde_json::from_slice(&fs::read(output.join("messages/b.json")).unwrap()).unwrap();
        assert_eq!(spec["facts"][0]["statement"], "# Message B");
        assert_eq!(spec["facts"][0]["source_chunk"], 1);
        assert_eq!(spec["verification"], "unresolved");
        assert!(output.join("facts.json").exists());
        assert!(!output.join("general.md").exists());
        assert!(!output.join("README.md").exists());
        assert!(
            write_spec_directory(
                &output,
                &files,
                Path::new("source.md"),
                true,
                &BTreeMap::new(),
                &facts,
                &serde_json::json!({}),
            )
            .is_err()
        );
        fs::remove_dir_all(&root).unwrap();
    }
}

mod structured_fact_tests {
    use super::*;

    #[test]
    fn repeated_facts_are_deduplicated_with_first_source_retained() {
        let mut facts = BTreeMap::new();
        record_for_test(&mut facts, "general.md", "Rule A.\n\nRule B.", 2, 10, 15);
        record_for_test(&mut facts, "general.md", "Rule A.\n\nRule C.", 3, 14, 20);
        let entries = &facts["general.md"];
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].source_chunk, 2);
        assert_eq!(entries[0].start_line, 10);
        assert_eq!(
            render_source_facts(entries),
            "Rule A.\n\nRule B.\n\nRule C."
        );
    }

    #[test]
    fn fact_evidence_requires_verbatim_source_quote() {
        let source = "The timeout is exactly 30 seconds in this mode.";
        assert_eq!(
            verified_fact_quote(source, "timeout is exactly 30 seconds").unwrap(),
            "timeout is exactly 30 seconds"
        );
        assert!(verified_fact_quote(source, "timeout is exactly 60 seconds").is_err());
        assert!(verified_fact_quote(source, "timeout").is_err());
        assert!(verified_fact_quote(source, "UNSUPPORTED").is_err());
    }

    #[test]
    fn legacy_fact_review_defaults_to_pending() {
        let fact: SourceFact = serde_json::from_str(
            r#"{"statement":"A","source_chunk":1,"start_line":2,"end_line":3}"#,
        )
        .unwrap();
        assert_eq!(fact.review, FactReview::Pending);
        assert_eq!(fact.evidence_quote, None);
    }

    #[test]
    fn contradictory_facts_are_preserved_for_review() {
        let mut facts = BTreeMap::new();
        record_for_test(&mut facts, "general.md", "Timeout is zero.", 0, 1, 3);
        record_for_test(&mut facts, "general.md", "Timeout is nonzero.", 1, 4, 6);
        assert_eq!(facts["general.md"].len(), 2);
    }
}

mod recovery_window_tests {
    use super::*;

    #[test]
    fn recovery_windows_are_bounded_overlap_and_cover_all_characters() {
        let source = "a".repeat(4000);
        let windows: Vec<_> = recovery_ranges(&source, 0, 2000)
            .into_iter()
            .map(|range| &source[range])
            .collect();
        assert_eq!(windows.len(), 3);
        assert!(windows.iter().all(|window| window.chars().count() <= 2000));
        assert_eq!(windows[0].len(), 2000);
        assert_eq!(windows[1].len(), 2000);
        assert_eq!(windows[2].len(), 512);
        assert_eq!(&windows[0][1744..], &windows[1][..256]);
    }

    #[test]
    fn recovery_windows_preserve_unicode_and_order() {
        let source = "é漢🦀".repeat(800);
        let windows: Vec<_> = recovery_ranges(&source, 0, 700)
            .into_iter()
            .map(|range| &source[range])
            .collect();
        assert!(windows.len() > 1);
        assert!(windows.iter().all(|window| window.chars().count() <= 700));
        let overlap = 175;
        for pair in windows.windows(2) {
            let end = pair[0].chars().rev().take(overlap).collect::<String>();
            let end = end.chars().rev().collect::<String>();
            let beginning = pair[1].chars().take(overlap).collect::<String>();
            assert_eq!(end, beginning);
        }
    }
}

mod absolute_chunk_provenance_tests {
    use super::*;

    #[test]
    fn overlapping_unicode_windows_retain_exact_absolute_offsets() {
        let source = "é漢🦀".repeat(900);
        let windows = chunks(&source, 700);
        assert!(windows.len() > 1);
        for window in &windows {
            let end = window.start_byte + window.text.len();
            assert_eq!(
                source.get(window.start_byte..end),
                Some(window.text.as_str())
            );
            assert!(source.is_char_boundary(window.start_byte));
            assert!(source.is_char_boundary(end));
        }
        for pair in windows.windows(2) {
            assert!(pair[0].start_byte < pair[1].start_byte);
            assert!(pair[0].start_byte + pair[0].text.len() > pair[1].start_byte);
        }
    }
}

#[test]
fn primary_windows_keep_one_thousand_characters_of_overlap() {
    let source = "x".repeat(16_500);
    let parts = chunks(&source, CHUNK_CHARS);
    assert_eq!(parts.len(), 3);
    assert_eq!(parts[0].start_byte, 0);
    assert_eq!(parts[1].start_byte, 7_000);
    assert_eq!(parts[2].start_byte, 14_000);
    assert_eq!(parts[0].text.len(), 8_000);
    assert_eq!(parts[1].text.len(), 8_000);
    assert_eq!(parts[2].text.len(), 2_500);
}

#[test]
fn primary_windows_preserve_utf8_character_boundaries() {
    let source = "ä".repeat(8_500);
    let parts = chunks(&source, CHUNK_CHARS);
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].text.chars().count(), 8_000);
    assert_eq!(parts[1].text.chars().count(), 1_500);
    assert_eq!(parts[1].start_byte, 14_000);
    assert_eq!(
        parts[0].text.chars().skip(7_000).collect::<String>(),
        parts[1].text.chars().take(1_000).collect::<String>()
    );
}

#[test]
fn preceding_context_uses_the_exact_position_of_repeated_windows() {
    let source = "# Kitchen α\nshared\n# Kitchen β\nshared\n";
    let first = preceding_extraction_context(source, source.find("shared").unwrap());
    let second = preceding_extraction_context(source, source.rfind("shared").unwrap());
    assert!(first.contains("Section: # Kitchen α"));
    assert!(!first.contains("# Kitchen β"));
    assert!(second.contains("Section: # Kitchen β"));
    assert!(second.contains("# Kitchen α\nshared\n"));
}

#[test]
fn scoped_context_keeps_ancestor_when_window_starts_in_long_line() {
    let source = format!("## Kühlung ↦ Δ\n{}\n", "details ".repeat(1100));
    let boundary = source.find("details").unwrap() + 8_000;
    assert!(scoped_source_context(&source, boundary).contains("Section: ## Kühlung ↦ Δ"));
}

#[test]
fn scoped_context_replaces_previous_sibling_and_omits_incomplete_heading() {
    let source = "## Storage\nconditions\n## Transit\nconstraints\n## Incomplete";
    let context = scoped_source_context(source, source.len());
    assert!(context.contains("Section: ## Transit"));
    assert!(!context.contains("Storage"));
    assert!(!context.contains("Incomplete"));
}

#[test]
fn scoped_context_is_empty_without_explicit_structure() {
    let source = "Plain prose and a tableless document.\n";
    assert!(scoped_source_context(source, source.len()).is_empty());
}

#[test]
fn scoped_context_ignores_headings_inside_fences() {
    let source = "## Overview\n```md\n# embedded heading\n```\n";
    let context = scoped_source_context(source, source.len());
    assert!(!context.contains("embedded heading"));
    assert!(context.contains("Section: ## Overview"));
}

#[test]
fn scoped_context_reports_table_columns_without_claiming_identity() {
    let source = "## Messages\n| Type | Meaning |\n| --- | --- |\n| G | Gain |\n";
    let context = scoped_source_context(source, source.len());
    assert!(context.contains("Table columns: Type | Meaning"));
    assert!(context.contains("Last complete table row (not ownership evidence): G | Gain"));
    assert!(!context.contains("Active declaration:"));
}

#[test]
fn coverage_inventory_relabels_recovery_segments_and_bounds_context() {
    let source = "Start of mixer specification.\nΔ means standby.\nΔ means standby.\n";
    let response = serde_json::json!({
        "facts": [
            {"statement": "x".repeat(MAX_COVERAGE_INVENTORY_CHARS), "segment_id": "S2"},
            {"statement": "Δ means standby.", "segment_id": "S2"},
            {"statement": "Δ means standby.", "segment_id": "S3"},
            {"statement": "Δ means standby.", "segment_id": "S3"},
        ]
    });
    let (candidates, rejected) = assertion_staging::stage_window_assertions(
        &response.to_string(),
        source,
        0..source.len(),
        "window-0-candidate-",
        0,
    )
    .unwrap();
    assert_eq!(rejected.len(), 0);
    let second_occurrence = source.rfind("Δ").unwrap();
    let inventory =
        coverage_inventory(&candidates, &source[second_occurrence..], second_occurrence);
    assert_eq!(inventory, "[S1] \"Δ means standby.\"\n");
    let inventory = coverage_inventory(&candidates, source, 0);
    assert_eq!(
        inventory,
        "[S2] \"Δ means standby.\"\n[S3] \"Δ means standby.\"\n"
    );
}

#[test]
fn coverage_dedup_preserves_different_scope_occurrence_and_meaning() {
    let source = "A mixer reports its status.\nA mixer reports its status.\n";
    let primary_response =
        r#"{"facts":[{"statement":"A mixer reports its status.","segment_id":"S1"}]}"#;
    let coverage_response = r#"{"facts":[
        {"statement":"A mixer reports its status.","segment_id":"S1"},
        {"statement":"A mixer reports its status.","segment_id":"S1","scope":"document"},
        {"statement":"A mixer reports its status.","segment_id":"S2"},
        {"statement":"A mixer report includes other data.","segment_id":"S1"}
    ]}"#;
    let (primary, _) = assertion_staging::stage_window_assertions(
        primary_response,
        source,
        0..source.len(),
        "window-0-candidate-",
        0,
    )
    .unwrap();
    let (mut coverage, _) = assertion_staging::stage_window_assertions(
        coverage_response,
        source,
        0..source.len(),
        "coverage-window-0-candidate-",
        0,
    )
    .unwrap();
    assert_eq!(remove_coverage_repeats(&primary, &mut coverage), 1);
    assert_eq!(coverage.len(), 3);
    assert_eq!(
        coverage[0].scope,
        message_identity::AssertionScope::Document
    );
    assert_eq!(
        coverage[1].facts[0].source_byte_offset,
        source.rfind("A mixer")
    );
    assert_eq!(
        coverage[2].facts[0].statement,
        "A mixer report includes other data."
    );
}

#[test]
fn review_surroundings_are_utf8_bounded_and_exclude_the_cited_segment() {
    let padding = "é".repeat(CITATION_CONTEXT_CHARS_PER_SIDE + 1);
    let citation = "The pressure remains low.\n";
    let source = format!("{padding}{citation}{padding}");
    let range = padding.len()..padding.len() + citation.len();
    let (before, after) = citation_surroundings(&source, &range);
    assert_eq!(before.chars().count(), CITATION_CONTEXT_CHARS_PER_SIDE);
    assert_eq!(after.chars().count(), CITATION_CONTEXT_CHARS_PER_SIDE);
    assert_eq!(before, after);
    assert_eq!(&source[range], citation);
}

#[test]
fn coverage_context_uses_current_segments_and_local_inventory_only() {
    let previous = "# Before window\nThe external valve is locked.\n";
    let current = "Only a warm motor may start.\n";
    let source = format!("{previous}{current}");
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(&source);
    let normalized = simplelexer::tablelexer::normalize_table_text(&source);
    let original = entity_registry::RegistrySource {
        analysis: &analysis,
        normalized: &normalized,
        pre_normalized: &source,
    };
    let part = Chunk {
        start_byte: previous.len(),
        start_line: 3,
        end_line: 3,
        text: current.to_owned(),
    };
    let range = 0..current.len();
    let inventory = "[S1] \"A motor must be warm before starting.\"\n";
    let coverage = assertion_window_context(
        &original,
        &analysis,
        &part,
        &range,
        current,
        Some(inventory),
    );
    assert!(coverage.contains(inventory));
    assert!(coverage.contains("[S1] Only a warm motor may start."));
    assert!(!coverage.contains(previous.trim()));
    assert!(!coverage.contains("=== PRECEDING SOURCE CONTEXT"));
    let primary = assertion_window_context(&original, &analysis, &part, &range, current, None);
    assert!(primary.contains(previous.trim()));
}

#[test]
fn saved_review_must_match_the_specific_staged_occurrence() {
    let first = "The valve closes when pressure rises.\n";
    let second = "The valve closes only when warm.\n";
    let part = Chunk {
        start_byte: 0,
        start_line: 1,
        end_line: 2,
        text: format!("{first}{second}"),
    };
    let mut facts = Vec::new();
    for (offset, quote) in [(0, first), (first.len(), second)] {
        record_positioned_candidate_fact(
            &mut facts,
            second.trim().to_owned(),
            quote.to_owned(),
            0,
            &part,
            Some(offset),
        );
    }
    let fact = &mut facts[0];
    fact.review_evidence_quote = Some(second.trim().to_owned());
    fact.review_evidence_occurrence = Some(0);
    let matches_selected = |fact: &SourceFact| {
        fact.review_evidence_occurrence
            .and_then(|index| fact.evidence_occurrences.get(index))
            .and_then(|occurrence| positioned_citation(std::slice::from_ref(&part), occurrence))
            .is_some_and(|(_, _, cited)| {
                review_witness_matches(fact.review_evidence_quote.as_deref().unwrap(), cited, cited)
            })
    };
    assert!(!matches_selected(fact));
    fact.review_evidence_occurrence = Some(1);
    assert!(matches_selected(fact));
    fact.review_evidence_occurrence = Some(2);
    assert!(!matches_selected(fact));

    let row = "| Mass | 5 to 9 kg |";
    let rendered = "Mass 5 to 9 kg";
    assert!(review_witness_matches(row, rendered, row));
    assert!(!review_witness_matches(rendered, rendered, row));
}

#[test]
fn exact_mapping_of_multibyte_prose_preserves_every_source_byte() {
    let source = "## Workshop\nAtelier β → glazing bench.\nBoth Atelier β and Atelier Β require gloves unless the clay is dry.\n\n## Other\nA rule.\n";
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let normalized = simplelexer::tablelexer::normalize_table_text(source);
    let line = "Both Atelier β and Atelier Β require gloves unless the clay is dry.\n";
    let start = source.find(line).unwrap();
    let rendered = normalized.text.find(line).unwrap();
    assert_eq!(
        source_tree::original_source_span(&analysis, &normalized, source, rendered, line),
        Ok((start, start + line.len(), true))
    );
    assert_eq!(
        analysis.heading_path_at(start),
        analysis.heading_path_at(start + line.len() - 1)
    );
    let tree = source_tree::SourceTree::from_analysis(&analysis);
    assert_eq!(tree.block_at_line(2).unwrap().section, Some(0));
}

#[test]
fn scope_review_requires_role_applicability_and_the_presented_citation() {
    use scope_resolution::AssertionTarget;

    let review = |role, applicability| SharedScopeReview {
        citation: ReviewCitationId::C1,
        original_span: OriginalSourceSpan {
            start_byte: 0,
            end_byte: 16,
            line: 1,
        },
        role,
        applicability,
    };
    let section = AssertionTarget::SectionClaim { heading_line: 3 };
    let document = AssertionTarget::DocumentClaim;
    let component = AssertionTarget::SupportingComponentClaim;
    assert!(review(ContentRole::CurrentRule, SharedApplicability::Section).supports(&section));
    assert!(review(ContentRole::Definition, SharedApplicability::Document).supports(&document));
    assert!(
        review(
            ContentRole::ComponentContract,
            SharedApplicability::Component
        )
        .supports(&component)
    );
    assert!(!review(ContentRole::Definition, SharedApplicability::Section).supports(&document));
    assert!(
        !review(ContentRole::CurrentRule, SharedApplicability::Undetermined).supports(&section)
    );
    for role in [
        ContentRole::Historical,
        ContentRole::Illustrative,
        ContentRole::Administrative,
        ContentRole::Fragment,
        ContentRole::Ambiguous,
    ] {
        assert!(!review(role, SharedApplicability::Section).supports(&section));
    }
    assert!(
        serde_json::from_str::<SharedScopeReview>(
            r#"{"role":"current_rule","applicability":"section","citation":"C2","original_span":{"start_byte":0,"end_byte":16,"line":1}}"#
        )
        .is_err()
    );
}

#[test]
fn scope_decision_binds_to_the_exposed_excerpt_without_model_coordinates() {
    use scope_resolution::AssertionTarget;

    let target = AssertionTarget::SectionClaim { heading_line: 4 };
    let span = OriginalSourceSpan {
        start_byte: 50,
        end_byte: 85,
        line: 6,
    };
    let affirmative: FactReviewResponse =
        serde_json::from_str(r#"{"role":"current_rule","supports_scope":true,"semantics":{"verdict":"fully_supported","qualifications":[],"evidence":[]}}"#).unwrap();
    let proof = affirmative.scope(&target, span);
    assert_eq!(proof.citation, ReviewCitationId::C1);
    assert_eq!(proof.original_span, span);
    assert_eq!(proof.applicability, SharedApplicability::Section);
    assert!(proof.supports(&target));

    let negative: FactReviewResponse =
        serde_json::from_str(r#"{"role":"current_rule","supports_scope":false,"semantics":{"verdict":"unsupported","qualifications":[],"evidence":[]}}"#).unwrap();
    let proof = negative.scope(&target, span);
    assert_eq!(proof.applicability, SharedApplicability::Undetermined);
    assert!(!proof.supports(&target));

    assert!(
        serde_json::from_str::<FactReviewResponse>(
            r#"{"role":"current_rule","supports_scope":true,"citation":"C2"}"#
        )
        .is_err()
    );
}

#[test]
fn binds_archived_table_review_evidence_when_supplied_at_the_outer_level() {
    let archive: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/semantic-stabilization-cases.json")).unwrap();
    let case = archive["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["case"] == "attenuation-setting-range")
        .unwrap();
    let original = case["original_excerpt"].as_str().unwrap();
    let span = 0..original.len();
    let response: FactReviewResponse =
        parse_review(case["archived_responses"][0].as_str().unwrap()).unwrap();
    assert!(response.supports_target);
    assert_eq!(response.role, ContentRole::ComponentContract);
    let assessment = response
        .assessment()
        .unwrap()
        .bind(std::slice::from_ref(&span), original)
        .unwrap();
    assert!(assessment.supports_claim());
    assert!(assessment.validates_source(original));
    assert_eq!(
        assessment.qualifications[0].evidence.quote,
        "dB (float, nn.nn) 00.00 to 99.99"
    );
    assert_eq!(assessment.evidence[0].role, EvidenceRole::Operative);
    assert!(assessment.evidence[0].quote.ends_with("00.00 to 99.99"));
}

#[test]
fn holds_technical_publication_when_role_is_historical_even_if_scope_matches() {
    let target = scope_resolution::AssertionTarget::SectionClaim { heading_line: 1 };
    let response: FactReviewResponse = parse_review(
        r#"{
        "role":"historical", "supports_scope":true,
        "semantics":{"verdict":"fully_supported","qualifications":"none"}
    }"#,
    )
    .unwrap();
    let review = response.scope(
        &target,
        OriginalSourceSpan {
            start_byte: 2,
            end_byte: 70,
            line: 2,
        },
    );
    assert!(review.applies_to(&target));
    assert!(!review.supports(&target));
    assert!(
        response
            .assessment()
            .unwrap()
            .bind(&[], "")
            .unwrap()
            .supports_claim()
    );
}

#[test]
fn archived_qualified_html_row_still_binds_to_its_original_declaration() {
    let archive: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/semantic-stabilization-cases.json")).unwrap();
    let case = archive["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["case"] == "expected-e-input-power")
        .unwrap();
    let original = case["original_excerpt"].as_str().unwrap();
    let span = 0..original.len();
    let response: FactReviewResponse =
        parse_review(case["archived_responses"][0].as_str().unwrap()).unwrap();
    let entity = case["target"]["entity"][0].as_u64().unwrap() as usize;
    let target = scope_resolution::AssertionTarget::Entity(vec![entity_registry::EntityId(entity)]);
    let review = response.scope(
        &target,
        OriginalSourceSpan {
            start_byte: 0,
            end_byte: original.len(),
            line: 1,
        },
    );
    assert!(review.supports(&target));
    let proof = response.evidence_quote.as_deref().unwrap();
    assert!(review_witness_matches(proof, proof, original));
    let assessment = response
        .assessment()
        .unwrap()
        .bind(std::slice::from_ref(&span), original)
        .unwrap();
    assert!(assessment.supports_claim());
    assert!(assessment.qualifications.iter().any(|qualification| {
        qualification
            .evidence
            .quote
            .contains("depending on system implementation")
    }));
}
