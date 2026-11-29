use super::super::entity_registry::EntityRegistry;
use super::super::message_identity::distinct_source_fact_count;
use super::super::scope_resolution::{
    TargetGroups, UnresolvedAssociation, resolve_assertion_targets,
};
use super::*;

fn stage(response: &str, source: &str) -> (Vec<AssertionCandidate>, usize) {
    stage_window_assertions(response, source, 0..source.len(), "window-0-candidate-", 0).unwrap()
}

fn project(
    source: &str,
    candidates: &[AssertionCandidate],
) -> (TargetGroups, Vec<UnresolvedAssociation>) {
    let original = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let normalized = simplelexer::tablelexer::normalize_table_text(source);
    let context = super::super::entity_registry::RegistrySource {
        analysis: &original,
        normalized: &normalized,
        pre_normalized: source,
    };
    let registry = EntityRegistry::discover(candidates, &[0], &context, &[]);
    resolve_assertion_targets(
        candidates,
        &[&normalized.text],
        &[0],
        &registry,
        &Default::default(),
        |_, _| Some(None),
    )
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
    assert_eq!(rejected, 6);
    assert_eq!(candidates.len(), 3);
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
    assert_eq!(unresolved.len(), 3);
    assert!(
        unresolved
            .iter()
            .any(|entry| entry.reason == "invalid_scope_proposal")
    );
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
fn explicit_entity_scope_requires_declaration_evidence_and_keeps_bad_metadata() {
    let source = "The archive names Scriptorium as the west collection.\nReport temperature every hour.\nA label supplies no identity evidence.\n";
    let (candidates, rejected) = stage(
        r#"{"facts":[
        {"statement":"Scriptorium is the west collection.","segment_id":"S1",
          "scope":"entity","declaration":{"name":"Scriptorium","category":"book collection"}},
        {"statement":"Report temperature every hour.","segment_id":"S2","scope":"entity-specific"},
        {"statement":"The label supplies no identity evidence.","segment_id":"S3","aliases":["Invented"]}
    ]}"#,
        source,
    );
    assert_eq!(rejected, 0);
    assert_eq!(candidates.len(), 3);
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let normalized = simplelexer::tablelexer::normalize_table_text(source);
    let context = super::super::entity_registry::RegistrySource {
        analysis: &analysis,
        normalized: &normalized,
        pre_normalized: source,
    };
    let registry = EntityRegistry::discover(&candidates, &[0], &context, &[]);
    let (groups, unresolved) = resolve_assertion_targets(
        &candidates,
        &[source],
        &[0],
        &registry,
        &Default::default(),
        |_, _| Some(Some(1)),
    );
    assert_eq!(groups.len(), 1);
    assert_eq!(
        groups.values().next().unwrap()[0].1.statement,
        "Scriptorium is the west collection."
    );
    assert_eq!(unresolved[0].reason, "unbound_entity_applicability");
    assert_eq!(unresolved[1].reason, "invalid_or_unregistered_declaration");
    assert_eq!(
        candidates[2].facts[0].evidence_quote.as_deref(),
        Some("A label supplies no identity evidence.\n")
    );
}
