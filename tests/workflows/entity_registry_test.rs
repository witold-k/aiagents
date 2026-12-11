use super::super::assertion_staging::stage_window_assertions;
use super::super::scope_resolution::{AssertionTarget, resolve_assertion_targets};
use super::*;
use serde_json::{Value, json};

fn resolve(
    source: &str,
    facts: &[Value],
) -> (
    EntityRegistry,
    super::super::scope_resolution::TargetGroups,
    Vec<super::super::scope_resolution::UnresolvedAssociation>,
) {
    let analysis = DocumentAnalysis::parse(source);
    let normalized = simplelexer::tablelexer::normalize_table_text(source);
    let candidates = stage_window_assertions(
        &json!({"facts": facts}).to_string(),
        &normalized.text,
        0..normalized.text.len(),
        "window-0-candidate-",
        0,
    )
    .unwrap()
    .0;
    let context = RegistrySource {
        analysis: &analysis,
        normalized: &normalized,
        pre_normalized: source,
    };
    let registry = EntityRegistry::discover(&candidates, &[0], &context, &[]);
    let (groups, unresolved) = resolve_assertion_targets(
        &candidates,
        &[&normalized.text],
        &[0],
        &registry,
        &Default::default(),
        |_, _| Some(None),
    );
    (registry, groups, unresolved)
}

fn declaration(name: &str, category: &str, locator: &str) -> Value {
    json!({"statement": format!("{name} is a {category}."), "segment_id": locator,
        "declaration": {"name": name, "category": category}})
}

#[test]
fn names_are_case_sensitive_scoped_properties_and_joint_applicability_is_preserved() {
    let source = "# North\nThe studio runs Ροή.\n# South\nThe studio runs Ροή.\nThe studio runs ροή.\nBoth southern studios require an attendant, except at noon.\n";
    let joint = "Both southern studios require an attendant, except at noon.";
    let (registry, groups, unresolved) = resolve(
        source,
        &[
            declaration("Ροή", "studio", "S2"),
            declaration("Ροή", "studio", "S4"),
            declaration("ροή", "studio", "S5"),
            json!({"statement": joint, "segment_id":"S6", "owners":[
                {"name":"Ροή", "segment_id":"S4"}, {"name":"ροή", "segment_id":"S5"}
            ]}),
        ],
    );
    assert!(unresolved.is_empty());
    assert_eq!(registry.entities.len(), 3);
    let ids: Vec<_> = registry.entities.keys().copied().collect();
    assert_eq!(ids[0].0, source.find("Ροή").unwrap());
    assert_ne!(
        registry.declarations[&DeclarationId(ids[0].0)][0].heading_path,
        registry.declarations[&DeclarationId(ids[1].0)][0].heading_path
    );
    assert_eq!(
        registry.declarations[&DeclarationId(ids[2].0)][0].name,
        "ροή"
    );
    assert_eq!(
        groups[&AssertionTarget::Entity(ids[1..].to_vec())][0]
            .1
            .statement,
        joint
    );
}

#[test]
fn conflicts_and_mentions_preserve_cited_assertions_without_choosing_an_owner() {
    let source = "The collection includes Aster.\nThe collection includes Beryl.\nThe two labels appear in the inventory.\nReference to Aster is historical.\n";
    let claim = "The two labels appear in the inventory.";
    let (registry, groups, unresolved) = resolve(
        source,
        &[
            declaration("Aster", "specimen", "S1"),
            declaration("Beryl", "specimen", "S2"),
            json!({"statement":claim,"segment_id":"S3","owners":[{"name":"Aster","segment_id":"S1"}]}),
            json!({"statement":claim,"segment_id":"S3","owners":[{"name":"Beryl","segment_id":"S2"}]}),
            json!({"statement":"Aster is historical.","segment_id":"S4","owners":[{"name":"Aster","segment_id":"S4"}]}),
            json!({"statement":"The specimen Aster is historic.","segment_id":"S4","owners":[{"name":"aster","segment_id":"S1"}]}),
        ],
    );
    assert_eq!(registry.entities.len(), 2);
    assert_eq!(groups.len(), 2);
    let reasons: Vec<_> = unresolved.iter().map(|record| record.reason).collect();
    assert_eq!(
        reasons,
        [
            "conflicting_applicability",
            "conflicting_applicability",
            "invalid_or_unregistered_declaration",
            "invalid_or_unregistered_declaration"
        ]
    );
}

#[test]
fn fenced_declarations_and_html_headers_cannot_establish_an_entity() {
    let source = concat!(
        "```text\nSample identifier FakeFixture\n```\n",
        "<table><tr><th>Meaning</th><th>Code</th></tr>\n",
        "<tr><td>Winter ceramics</td><td>χωρίο-北</td></tr></table>\n",
    );
    let normalized = simplelexer::tablelexer::normalize_table_text(source);
    let locator = |text| {
        super::super::evidence_segments(&normalized.text)
            .into_iter()
            .find(|segment| segment.text.contains(text))
            .unwrap()
            .id
    };
    let (registry, groups, unresolved) = resolve(
        source,
        &[
            declaration("FakeFixture", "studio", &locator("FakeFixture")),
            declaration("Code", "studio", &locator("Code")),
            declaration("χωρίο-北", "ceramic collection", &locator("χωρίο-北")),
        ],
    );
    assert_eq!(unresolved.len(), 2);
    assert_eq!(groups.len(), 1);
    let declaration = &registry.declarations[&DeclarationId(source.find("χωρίο-北").unwrap())][0];
    assert_eq!(&source[declaration.name_span.clone()], "χωρίο-北");
    assert_eq!(&source[declaration.source_span.clone()], declaration.quote);
}

#[test]
fn disagreeing_categories_preserve_alternatives_for_one_exact_declaration() {
    let source = "The catalog introduces Élan.\n";
    let (registry, groups, unresolved) = resolve(
        source,
        &[
            declaration("Élan", "series", "S1"),
            declaration("Élan", "site", "S1"),
        ],
    );
    let offset = source.find("Élan").unwrap();
    assert!(unresolved.is_empty());
    assert_eq!(groups.len(), 1);
    assert_eq!(registry.entities.len(), 1);
    assert!(registry.conflicting_declarations.is_empty());
    assert_eq!(registry.declarations[&DeclarationId(offset)].len(), 2);
    assert_eq!(
        registry.category_disagreements,
        BTreeSet::from([DeclarationId(offset)])
    );
}

#[test]
fn contradicted_transitive_equivalence_withholds_the_entire_component() {
    let source = "The collection includes Aster.\nThe collection includes Beryl.\nThe collection includes Cedar.\nThe collection includes Dahlia.\n";
    let (mut registry, _, _) = resolve(
        source,
        &[
            declaration("Aster", "specimen", "S1"),
            declaration("Beryl", "specimen", "S2"),
            declaration("Cedar", "specimen", "S3"),
            declaration("Dahlia", "specimen", "S4"),
        ],
    );
    let ids: Vec<_> = registry.declarations.keys().copied().collect();
    let review = |from: usize, to: usize, supported: bool| EquivalenceReview {
        evidence: EquivalenceEvidence {
            from: ids[from],
            to: ids[to],
            citation: 0..20,
            mention: 10..16,
            distant_target_mention: None,
        },
        supporting_quote: supported.then(|| "simulated validated quote".to_owned()),
    };
    registry.resolve_identities(&[review(0, 1, true), review(1, 2, true), review(0, 2, false)]);
    assert_eq!(
        registry.conflicting_equivalences,
        ids[..3].iter().copied().collect()
    );
    assert_eq!(registry.entities.len(), 1);
    assert_eq!(registry.entity_for(ids[3]), Some(EntityId(ids[3].0)));
    assert_eq!(registry.declarations.len(), 4);
}

#[test]
fn equivalent_category_spellings_preserve_original_alternatives() {
    let source = "The catalog introduces Élan.\n";
    let (registry, _, _) = resolve(
        source,
        &[
            declaration("Élan", "message_type", "S1"),
            declaration("Élan", "Message type", "S1"),
        ],
    );
    let id = DeclarationId(source.find("Élan").unwrap());
    assert!(registry.category_disagreements.is_empty());
    assert!(registry.conflicting_declarations.is_empty());
    assert_eq!(registry.declarations[&id].len(), 2);
    assert_eq!(registry.entities.len(), 1);
}
