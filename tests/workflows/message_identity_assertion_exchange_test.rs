use super::*;

fn stage(response: &str, source: &str) -> (Vec<MessageCandidate>, usize) {
    stage_window_assertions(response, source, 0..source.len(), "window-0-candidate-", 0).unwrap()
}

fn project(
    source: &str,
    candidates: &[MessageCandidate],
) -> (
    std::collections::BTreeMap<AssertionTarget, Vec<(usize, CandidateFact)>>,
    usize,
) {
    let original = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let identity = DocumentIdentityContext {
        document: source,
        analysis: &original,
        original: source,
        pre_normalized: source,
        original_analysis: &original,
        row_spans: &[],
    };
    resolve_assertion_targets(candidates, &[source], &[0], &identity, |_, _| Some(None))
}

#[test]
fn ownerless_enum_qualifications_survive_invalid_siblings() {
    let source = "## Mixer states\n\n| Standby | Unless warm, do not start. |\n";
    let (candidates, rejected) = stage(
        r#"{"facts":[
            {"statement":"Standby must not start unless warm.","segment_id":"S2"},
            {"statement":"Invented locator.","segment_id":"S99"},
            {"statement":"Old anchor alias.","source_anchor":"S2"},
            {"statement":"Invented location.","segment_id":"S2","path":"messages/mixer.md"},
            {"statement":"   ","segment_id":"S2"},
            {"statement":"Unrecognized scope.","segment_id":"S2","scope":"all"},
            {"statement":"Conflicting locator.","segment_id":"S2","segment_id":"S1"},
            ["Entry is an array.","S2"],
            {"statement":"Standby is a mixer state.","segment_id":"S2"}
        ]}"#,
        source,
    );
    assert_eq!(rejected, 7);
    assert_eq!(candidates.len(), 2);
    assert_eq!(candidates[1].id, "window-0-candidate-1");
    let fact = &candidates[0].facts[0];
    let quote = "| Standby | Unless warm, do not start. |\n";
    assert_eq!(fact.evidence_quote.as_deref(), Some(quote));
    assert_eq!(fact.source_byte_offset, source.find(quote));
    assert_eq!(fact.statement, "Standby must not start unless warm.");
    assert!(
        candidates
            .iter()
            .all(|candidate| candidate.proposed_name.is_empty())
    );
    let (groups, unresolved) = project(source, &candidates);
    assert!(groups.is_empty());
    assert_eq!(unresolved, 2);
}

#[test]
fn requires_a_complete_facts_envelope() {
    for response in [
        r#"{"files":[]}"#,
        r#"[[]]"#,
        r#"{"facts":[],"files":[]}"#,
        r#"{"facts":[],"facts":[]}"#,
        r#"{"facts":[{"statement":"A complete entry.","segment_id":"S1"},"#,
    ] {
        assert!(stage_window_assertions(response, "text", 0..4, "candidate-", 0).is_err());
    }
    assert_eq!(stage(r#"{"facts":[]}"#, "text"), (vec![], 0));
}

#[test]
fn repeated_unicode_segments_retain_distinct_source_offsets_after_splitting() {
    let row = "Δ remains available unless locked.\n";
    let source = row.repeat(2);
    let response =
        r#"{"facts":[{"statement":"Δ remains available unless locked.","segment_id":"S1"}]}"#;
    let (mut first, _) =
        stage_window_assertions(response, &source, 0..row.len(), "window-0-candidate-", 0).unwrap();
    let (second, _) = stage_window_assertions(
        response,
        &source,
        row.len()..source.len(),
        "window-0-candidate-",
        first.len(),
    )
    .unwrap();
    first.extend(second);
    let offsets: Vec<_> = first.iter().map(|candidate| &candidate.facts[0]).collect();
    assert_eq!(offsets[0].source_byte_offset, Some(0));
    assert_eq!(offsets[1].source_byte_offset, Some(row.len()));
    assert_eq!(offsets[1].statement_byte_offset, Some(row.len()));
    assert!(offsets.iter().all(|fact| !fact.source_locator_ambiguous));
    assert_eq!(distinct_source_fact_count(&first), 1);
}

#[test]
fn source_resolves_case_distinct_owners_without_model_destinations() {
    let source =
        "Type: MIX_V2\nPayload shall be signed.\n\nType: Mix_V2\nPayload may be unsigned.\n";
    let (candidates, rejected) = stage(
        r#"{"facts":[
            {"statement":"Payload shall be signed.","segment_id":"S2"},
            {"statement":"Payload may be unsigned.","segment_id":"S4"}
        ]}"#,
        source,
    );
    assert_eq!(rejected, 0);
    let (groups, unresolved) = project(source, &candidates);
    assert_eq!(unresolved, 0);
    assert_eq!(groups.len(), 2);
    assert_eq!(
        groups[&AssertionTarget::Entity("MIX_V2".into())][0]
            .1
            .statement,
        "Payload shall be signed."
    );
    assert_eq!(
        groups[&AssertionTarget::Entity("Mix_V2".into())][0]
            .1
            .statement,
        "Payload may be unsigned."
    );
}

#[test]
fn scope_proposals_cannot_override_conflicting_or_explicit_ownership() {
    let source = "This convention applies to every record.\n\nType: Mixer\nMix only when warm.\n";
    let (candidates, rejected) = stage(
        r#"{"facts":[
            {"statement":"This convention applies to every record.","segment_id":"S1","scope":"document"},
            {"statement":"This convention applies to every record.","segment_id":"S1","scope":"infrastructure"},
            {"statement":"Mix only when warm.","segment_id":"S3","scope":"document"},
            {"statement":"Type: Other","segment_id":"S2"},
            {"statement":"Mix only when warm.","segment_id":"S3"}
        ]}"#,
        source,
    );
    assert_eq!(rejected, 0);
    let (groups, unresolved) = project(source, &candidates);
    assert_eq!(unresolved, 4);
    assert_eq!(
        groups.keys().collect::<Vec<_>>(),
        [&AssertionTarget::Entity("Mixer".into())]
    );

    let (groups, unresolved) = project(source, &candidates[..1]);
    assert_eq!(unresolved, 0);
    assert_eq!(groups[&AssertionTarget::DocumentClaim].len(), 1);
}

#[test]
fn rendered_html_header_cannot_declare_a_message_owner() {
    let source = concat!(
        "Type: LampReady\n",
        "Notify only while the shutter is closed.\n\n",
        "## State symbols\n\n",
        "<table><tr><th>Symbol</th><th>Meaning</th></tr>\n",
        "<tr><td>α</td><td>Hold unless overridden.</td></tr></table>\n",
        "\n## Message Types\n",
        "<table><tr><td>Type</td><td>Description</td></tr>",
        "<tr><td>B</td><td>Battery is charged.</td></tr>",
        "<tr><td>b</td><td>Battery is depleted.</td></tr></table>\n",
    );
    let original = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let normalized = simplelexer::tablelexer::normalize_table_text(source);
    let rendered = simplelexer::tablelexer::DocumentAnalysis::parse(&normalized.text);
    assert!(normalized.text.contains("Type: Symbol | Meaning"));
    let segments = super::super::evidence_segments(&normalized.text);
    let locate = |text| {
        &segments
            .iter()
            .find(|segment| segment.text.contains(text))
            .unwrap()
            .id
    };
    let response = serde_json::json!({"facts":[
        {"statement":"Notify only while the shutter is closed.","segment_id":locate("Notify only")},
        {"statement":"α means hold unless overridden.","segment_id":locate("Hold unless")},
        {"statement":"Battery is charged.","segment_id":locate("is charged")},
        {"statement":"Battery is depleted.","segment_id":locate("is depleted")},
        {"statement":"Type: B","segment_id":locate("is depleted")}
    ]});
    let (candidates, rejected) = stage(&response.to_string(), &normalized.text);
    assert_eq!(rejected, 0);
    let (groups, unresolved) = resolve_assertion_targets(
        &candidates,
        &[&normalized.text],
        &[0],
        &DocumentIdentityContext {
            document: &normalized.text,
            analysis: &rendered,
            original: source,
            pre_normalized: source,
            original_analysis: &original,
            row_spans: &normalized.rows,
        },
        |_, _| None,
    );
    assert_eq!(unresolved, 2);
    assert_eq!(groups.len(), 3);
    assert_eq!(
        groups[&AssertionTarget::Entity("LampReady".into())].len(),
        1
    );
    assert_eq!(
        groups[&AssertionTarget::Entity("B".into())][0].1.statement,
        "Battery is charged."
    );
    assert_eq!(
        groups[&AssertionTarget::Entity("b".into())][0].1.statement,
        "Battery is depleted."
    );
    assert_eq!(groups[&AssertionTarget::Entity("b".into())].len(), 1);
    assert_eq!(
        candidates[1].facts[0].statement,
        "α means hold unless overridden."
    );
}

#[test]
fn equal_spelling_of_independent_original_declarations_does_not_merge_identity() {
    let source = concat!(
        "## Lab α\n",
        "Type: Ροή\n",
        "Use a glass vessel.\n\n",
        "## Lab β\n",
        "Type: Ροή\n",
        "Use a steel vessel.\n\n",
        "## Examples\n",
        "```text\n",
        "Type: ροή\n",
        "```\n\n",
        "## Lab γ\n",
        "Type: ροή\n",
        "Open the vent only while attended.\n",
    );
    let locate = |needle| {
        super::super::evidence_segments(source)
            .into_iter()
            .find(|segment| segment.text.trim() == needle)
            .unwrap()
            .id
    };
    let glass = "Use a glass vessel.";
    let steel = "Use a steel vessel.";
    let vent = "Open the vent only while attended.";
    let response = serde_json::json!({"facts":[
        {"statement":glass,"segment_id":locate(glass)},
        {"statement":steel,"segment_id":locate(steel)},
        {"statement":vent,"segment_id":locate(vent)}
    ]});
    let (candidates, rejected) = stage(&response.to_string(), source);
    assert_eq!(rejected, 0);
    let (groups, unresolved) = project(source, &candidates);
    assert_eq!(unresolved, 2);
    assert_eq!(groups.len(), 1);
    assert_eq!(
        groups[&AssertionTarget::Entity("ροή".into())][0]
            .1
            .statement,
        vent
    );
    assert_eq!(
        candidates[0].facts[0].evidence_quote.as_deref(),
        Some("Use a glass vessel.\n")
    );
    assert_eq!(
        candidates[1].facts[0].evidence_quote.as_deref(),
        Some("Use a steel vessel.\n")
    );
}
