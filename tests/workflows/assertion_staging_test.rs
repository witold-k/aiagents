use super::super::entity_registry::EntityRegistry;
use super::super::message_identity::distinct_source_fact_count;
use super::super::scope_resolution::{
    TargetGroups, UnresolvedAssociation, resolve_assertion_targets,
};
use super::*;

fn stage(response: &str, source: &str) -> (Vec<AssertionCandidate>, usize) {
    let (candidates, rejected) =
        stage_window_assertions(response, source, 0..source.len(), "window-0-candidate-", 0)
            .unwrap();
    (candidates, rejected.len())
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

#[test]
fn retains_distinct_untrusted_metadata_and_locator_failures() {
    let source = "The silvery tray is clean.\nA sash and sash are available.\n";
    let response = r#"{"facts":[
        {"statement":"The silvery tray is clean.","segment_id":"S1","declaration":{"name":"Silver","category":"tool","aliases":["tray"]},"owners":[{"name":"Silver","segment_id":"S8"}],"references":[42]},
        {"statement":"A sash is available.","segment_id":"S2","declaration":{"name":"sash","category":"fabric"},"scope":null}
    ]}"#;
    let (candidates, rejected) =
        stage_window_assertions(response, source, 0..source.len(), "window-0-candidate-", 0)
            .unwrap();
    assert!(rejected.is_empty());
    let first = &candidates[0].facts[0].entity;
    let first_proposal = first.original.as_ref().unwrap();
    assert!(first.declaration.is_none());
    assert_eq!(
        first_proposal
            .proposed_owner_names()
            .into_iter()
            .collect::<Vec<_>>(),
        ["Silver"]
    );
    assert!(first_proposal.issues.contains(&ProposalIssue {
        field: ProposalField::Declaration,
        reason: ProposalRejection::NameAbsent
    }));
    assert!(first_proposal.issues.contains(&ProposalIssue {
        field: ProposalField::Owners,
        reason: ProposalRejection::UnknownSegment
    }));
    let second = candidates[1].facts[0].entity.original.as_ref().unwrap();
    assert!(second.issues.contains(&ProposalIssue {
        field: ProposalField::Declaration,
        reason: ProposalRejection::AmbiguousName
    }));
    let restored: Vec<AssertionCandidate> =
        serde_json::from_slice(&serde_json::to_vec(&candidates).unwrap()).unwrap();
    assert_eq!(restored, candidates);
}

#[test]
fn explicit_shared_scope_with_unusable_owner_metadata_stays_eligible_for_literal_review() {
    let source =
        "All workshop visitors must wear safety glasses.\nClosed studios require prior approval.\n";
    let (candidates, rejected) = stage(
        r#"{"facts":[
            {"statement":"All workshop visitors must wear safety glasses.","segment_id":"S1","scope":"document","declaration":{"name":"protective equipment policy","category":"guidance"},"owners":[{"name":"protective equipment policy","segment_id":"S42"}]},
            {"statement":"Closed studios require prior approval.","segment_id":"S2","scope":"document","owners":[{"name":"studios","segment_id":"S42"}]}
        ]}"#,
        source,
    );
    assert_eq!(rejected, 0);
    let (groups, unresolved) = project(source, &candidates);
    let claims = &groups[&super::super::scope_resolution::AssertionTarget::DocumentClaim];
    assert_eq!(claims.len(), 1);
    assert_eq!(
        claims[0].1.statement,
        "All workshop visitors must wear safety glasses."
    );
    assert_eq!(unresolved.len(), 1);
    assert_eq!(unresolved[0].candidate, candidates[1].id);
}

#[test]
fn invalid_source_locator_is_retained_as_a_rejection_without_a_staged_assertion() {
    let source = "The gallery is closed.";
    let (candidates, rejected) = stage_window_assertions(
        r#"{"facts":[{"statement":"The gallery is closed.","segment_id":"S99","owners":42}]}"#,
        source,
        0..source.len(),
        "coverage-window-0-candidate-",
        0,
    )
    .unwrap();
    assert!(candidates.is_empty());
    assert_eq!(
        rejected,
        [StagingRejection {
            request_prefix: "coverage-window-0-candidate-".into(),
            window: 0..source.len(),
            response_entry: 0,
            proposed_segment: Some("S99".into()),
            reason: StagingRejectionReason::UnknownEvidenceSegment,
        }]
    );
}

#[test]
fn a_malformed_reference_does_not_remove_a_source_grounded_sibling() {
    let source = "The gallery uses the pottery studio.";
    let (candidates, rejected) = stage(
        r#"{"facts":[{"statement":"The gallery uses the pottery studio.","segment_id":"S1",
        "references":[42,{"name":"pottery studio","target_name":"Kiln Room","relation":"uses"}]}]}"#,
        source,
    );
    assert_eq!(rejected, 0);
    let entity = &candidates[0].facts[0].entity;
    assert!(entity.invalid_reference);
    assert_eq!(entity.references.len(), 1);
    assert_eq!(entity.references[0].mention.name, "pottery studio");
}

#[test]
fn rejected_duplicate_locators_offer_only_unambiguous_original_segments() {
    let source = "First evidence.\n\nSecond evidence.";
    for (fields, expected) in [
        (r#""segment_id":"S1","segment_id":"S1""#, Some("S1")),
        (r#""segment_id":"S1","segment_id":"S2""#, None),
        (r#""segment_id":"S2","segment_id":"S1""#, None),
        (r#""segment_id":"S1","segment_id":null"#, None),
        (r#""segment_id":"absent","segment_id":"absent""#, None),
    ] {
        let reply = format!(
            r#"{{"facts":[{{"statement":"Do not admit this interpretation.",{fields}}},{{"statement":"Second evidence.","segment_id":"S2"}}]}}"#
        );
        let (valid, rejected) =
            stage_window_assertions(&reply, source, 0..source.len(), "w-", 0).unwrap();
        assert_eq!(valid.len(), 1);
        assert_eq!(valid[0].facts[0].statement, "Second evidence.");
        assert_eq!(rejected.len(), 1);
        assert_eq!(rejected[0].reason, StagingRejectionReason::MalformedEntry);
        let segments = schema_recovery_segments(source, &rejected);
        assert_eq!(
            segments.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            expected.into_iter().collect::<Vec<_>>()
        );
    }
}

#[test]
fn a_live_rejected_interpretation_can_recover_only_verbatim_evidence_in_its_original_segment() {
    let source = include_str!("fixtures/rejected-extraction/numbered-segment.txt");
    let invalid = include_str!("fixtures/rejected-extraction/rejected-entry.json");
    let kept = "The time when this command is expected to have completed.";
    let original = format!(r#"{{"facts":[{invalid},{{"statement":{kept:?},"segment_id":"S1"}}]}}"#);
    let (found, rejected) = stage_window_assertions(
        &original,
        source,
        0..source.len(),
        "window-10-candidate-",
        0,
    )
    .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].reason, StagingRejectionReason::MalformedEntry);
    let segments = schema_recovery_segments(source, &rejected);
    assert_eq!(segments.len(), 1);
    let exact = "Time is specified as (seconds since the GPS epoch).";
    let recovery = serde_json::json!({"facts":[
        {"statement":kept,"segment_id":"S1"}, {"statement":42,"segment_id":"S1"},
        {"statement":exact,"segment_id":"S1"},
        {"statement":"GPS time is mandatory.","segment_id":"S1"},{"statement":exact,"segment_id":"S99"},
        {"statement":exact,"segment_id":"S1"}
    ]}).to_string();
    let recovered = recover_verbatim(&recovery, &segments, &found).unwrap();
    let (new, rejected) = stage_window_assertions(
        &recovered,
        source,
        0..source.len(),
        "window-10-candidate-",
        found.len(),
    )
    .unwrap();
    assert!(rejected.is_empty());
    assert_eq!(new.len(), 1);
    assert_eq!(new[0].id, "window-10-candidate-1");
    assert_eq!(new[0].facts[0].statement, exact);
    assert_eq!(new[0].facts[0].statement_byte_offset, source.find(exact));
    assert_eq!(new[0].scope, AssertionScope::Unspecified);
    assert!(new[0].facts[0].entity.is_empty());
}
