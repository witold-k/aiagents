use super::super::assertion_staging::stage_window_assertions;
use super::super::{document_applicability, entity_registry::TableDeclaration, logical_rows};
use super::*;
use serde_json::{Value, json};
use simplelexer::tablelexer::{DocumentAnalysis, normalize_table_text};

fn stage(source: &str, window: usize, facts: Vec<Value>) -> Vec<AssertionCandidate> {
    let (staged, rejected) = stage_window_assertions(
        &json!({"facts":facts}).to_string(),
        source,
        0..source.len(),
        &format!("window-{window}-candidate-"),
        0,
    )
    .unwrap();
    assert_eq!(rejected, 0);
    staged
}

#[test]
fn explicit_heading_qualification_selects_one_homonym_and_requires_its_original_quote() {
    let source = "# North\nSilk is a north studio cabinet.\n# South\nSilk is a south studio cabinet.\n# Care\nNorth Silk stays closed unless the alarm stops.\nSilk must be checked.\nSilk stays closed at noon.\n";
    let analysis = DocumentAnalysis::parse(source);
    let normalized = normalize_table_text(source);
    let view = RegistrySource {
        analysis: &analysis,
        normalized: &normalized,
        pre_normalized: source,
    };
    let candidates = stage(
        source,
        0,
        vec![
            json!({"statement":"Northern cabinet","segment_id":"S2","declaration":{"name":"Silk","category":"cabinet"}}),
            json!({"statement":"Southern cabinet","segment_id":"S4","declaration":{"name":"Silk","category":"cabinet"}}),
            json!({"statement":"North Silk stays closed unless the alarm stops.","segment_id":"S6","scope":"entity","owners":42}),
            json!({"statement":"Care without a qualifier","segment_id":"S7","scope":"entity","owner_mentions":["Silk"]}),
            json!({"statement":"Linen stays closed at noon.","segment_id":"S8","scope":"entity","owners":42}),
        ],
    );
    let registry = EntityRegistry::discover(&candidates, &[0], &view, &[]);
    let requests = document_applicability::retrieve(&candidates, &[0], &registry, &view);
    let north = source.find("Silk").unwrap();
    let south = source.find("Silk is a south").unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].repairs_invalid_metadata);
    assert_eq!(
        requests[0].declarations(&registry).unwrap(),
        BTreeSet::from([DeclarationId(north), DeclarationId(south)])
    );
    assert!(requests[1].declarations(&registry).is_none());
    for (id, quote) in [
        (south, "North Silk stays closed unless the alarm stops."),
        (north, "Silk stays closed unless the alarm stops."),
        (north, "North Silk stays closed even during alarms."),
    ] {
        let response = json!({"declarations":[id],"evidence_quote":quote}).to_string();
        assert!(
            requests[0]
                .clone()
                .review(Some(&response), true, &registry, source)
                .support
                .is_none()
        );
    }
    let response = json!({"declarations":[north],"evidence_quote":"North Silk stays closed unless the alarm stops."}).to_string();
    assert_eq!(
        requests[0]
            .clone()
            .review(Some(&response), true, &registry, source)
            .entities(&registry, source),
        Some(vec![EntityId(north)])
    );
}

#[test]
fn forward_and_backward_relationships_preserve_aliases_table_evidence_and_conflicts() {
    let first =
        "Café is the conservation studio.\nCafé uses the cold cabinet unless the alarm sounds.\n";
    let last =
        "| Feature | Role |\n| --- | --- |\n| Élan | Cold storage |\nÉlan is housed within Café.\n";
    let source = format!("{first}\n{last}");
    let analysis = DocumentAnalysis::parse(&source);
    let normalized = normalize_table_text(&source);
    let view = RegistrySource {
        analysis: &analysis,
        normalized: &normalized,
        pre_normalized: &source,
    };
    let rule = "Café uses the cold cabinet unless the alarm sounds.";
    let mut candidates = stage(
        first,
        0,
        vec![
            json!({"statement":"Café is a studio","segment_id":"S1","declaration":{"name":"Café","category":"studio"}}),
            json!({"statement":rule,"segment_id":"S2","owners":[{"name":"Café","segment_id":"S1"}],"references":[{"name":"cold cabinet","target_name":"Élan","relation":"requires"}]}),
            json!({"statement":rule,"segment_id":"S2","owners":[{"name":"Café","segment_id":"S1"}],"references":[{"name":"cold cabinet","target_name":"Élan","relation":"optionally uses"}]}),
        ],
    );
    candidates.extend(stage(last, 1, vec![
        json!({"statement":"Élan is housed within Café","segment_id":"S4","scope":"entity","owner_mentions":["Élan"],"references":[{"name":"Café","relation":"part of"}]}),
    ]));
    let starts = [0, first.len() + 1];
    let cabinet = source.find("Élan").unwrap();
    let row_start = source.find("| Élan").unwrap();
    let row_end = row_start + source[row_start..].find('\n').unwrap() + 1;
    let registry = EntityRegistry::discover(
        &candidates,
        &starts,
        &view,
        &[TableDeclaration {
            row: row_start..row_end,
            name: super::super::entity_registry::EntityLocator {
                name: "Élan".to_owned(),
                offset: cabinet,
            },
            category: "cabinet".to_owned(),
        }],
    );
    let refs = registry.references(&candidates, &starts, &view);
    let owners = BTreeMap::from([(("window-1-candidate-0", 0), vec![EntityId(cabinet)])]);
    let tables = logical_rows::reconstruct(&analysis);
    let requests = retrieve(
        &refs,
        &candidates,
        &starts,
        &registry,
        &view,
        &owners,
        &tables,
    );
    assert_eq!(requests.len(), 2);
    let rules = &requests[0];
    assert_eq!(rules.occurrences.len(), 2);
    assert_eq!(rules.hypotheses.len(), 2);
    assert_eq!(
        rules.target_declarations,
        BTreeSet::from([DeclarationId(cabinet)])
    );
    assert_eq!(
        rules.result(
            Some(r#"{"status":"conflicting"}"#),
            true,
            &registry,
            &source
        ),
        RelationshipResult::Conflicting
    );
    let answer = |operative| {
        json!({"status":"supported","source":0,"target":cabinet,"relation":"uses unless the alarm sounds","evidence":[
        {"fragment":0,"role":"operative","quote":operative},
        {"fragment":0,"role":"exception","quote":"unless the alarm sounds"}
    ]}).to_string()
    };
    for invalid in ["cold cabinet", "Café requires Élan."] {
        assert_eq!(
            rules.result(Some(&answer(invalid)), true, &registry, &source),
            RelationshipResult::InvalidEvidence
        );
    }
    let RelationshipResult::Supported { evidence, .. } =
        rules.result(Some(&answer(rule)), true, &registry, &source)
    else {
        panic!("positioned relation should be supported");
    };
    assert_eq!(evidence.len(), 4);
    for proof in &evidence {
        assert_eq!(source.get(proof.span.clone()), Some(proof.quote.as_str()));
    }
    assert!(
        evidence
            .iter()
            .any(|proof| proof.role == EvidenceRole::Exception)
    );
    assert!(
        evidence
            .iter()
            .any(|proof| proof.declaration == Some(DeclarationId(cabinet))
                && proof.span.start > rules.mention.end)
    );
    assert_eq!(
        requests[1].source_declarations,
        BTreeSet::from([DeclarationId(cabinet)])
    );
    assert_eq!(
        requests[1].target_declarations,
        BTreeSet::from([DeclarationId(0)])
    );
    assert!(EntityRegistry::equivalence_candidates(&refs).is_empty());
    assert_eq!(registry.entities.len(), 2);
}

#[test]
fn an_explicit_distant_equivalence_requires_both_names_in_independent_review() {
    use super::super::entity_registry::EquivalenceReview;
    let first = "Café is the same studio as Élan, formerly known as the workshop.\n";
    let second = "Élan is a conservation studio.\n";
    let source = format!("{first}\n{second}");
    let analysis = DocumentAnalysis::parse(&source);
    let normalized = normalize_table_text(&source);
    let view = RegistrySource {
        analysis: &analysis,
        normalized: &normalized,
        pre_normalized: &source,
    };
    let mut candidates = stage(
        first,
        0,
        vec![json!({
            "statement":"Café and Élan are the same studio", "segment_id":"S1",
            "declaration":{"name":"Café","category":"studio"},
            "references":[{"name":"Café","target_name":"Élan","relation":"same_entity"}]
        })],
    );
    candidates.extend(stage(
        second,
        1,
        vec![json!({
            "statement":"Élan is a studio", "segment_id":"S1",
            "declaration":{"name":"Élan","category":"studio"}
        })],
    ));
    let starts = [0, first.len() + 1];
    let mut registry = EntityRegistry::discover(&candidates, &starts, &view, &[]);
    let refs = registry.references(&candidates, &starts, &view);
    let mut equivalences = EntityRegistry::equivalence_candidates(&refs);
    assert_eq!(registry.entities.len(), 2);
    assert_eq!(equivalences.len(), 1);
    let evidence = equivalences.pop().unwrap();
    assert!(!evidence.supports(&source, "Café is the same studio"));
    assert!(evidence.supports(&source, first.trim()));
    assert!(
        retrieve(
            &refs,
            &candidates,
            &starts,
            &registry,
            &view,
            &BTreeMap::new(),
            &[]
        )
        .is_empty()
    );
    registry.resolve_identities(&[EquivalenceReview {
        evidence,
        supporting_quote: Some(first.trim().to_owned()),
    }]);
    assert_eq!(registry.entities.len(), 1);
    assert_eq!(registry.declarations.len(), 2);
}

#[test]
fn logical_table_qualifier_is_retained_as_a_disconnected_original_cell() {
    use super::super::evidence_segments;
    let source = concat!(
        "Café is the conservation studio.\n",
        "Élan is a drying cabinet.\n\n",
        "<table>\n<tr><th>Operation</th><th>Cabinet</th></tr>\n",
        "<tr><td rowspan=\"2\">Studio relies on</td><td>Élan</td></tr>\n",
        "<tr><td>if dry</td></tr>\n</table>\n"
    );
    let analysis = DocumentAnalysis::parse(source);
    let normalized = normalize_table_text(source);
    let view = RegistrySource {
        analysis: &analysis,
        normalized: &normalized,
        pre_normalized: source,
    };
    let segment = evidence_segments(&normalized.text)
        .into_iter()
        .find(|segment| segment.text.contains("Studio relies on"))
        .unwrap();
    let candidates = stage(
        &normalized.text,
        0,
        vec![
            json!({"statement":"Café is the studio","segment_id":"S1","declaration":{"name":"Café","category":"studio"}}),
            json!({"statement":"Élan is a cabinet","segment_id":"S2","declaration":{"name":"Élan","category":"cabinet"}}),
            json!({"statement":"Café relies on Élan if dry","segment_id":segment.id,
            "owners":[{"name":"Café","segment_id":"S1"}],
            "references":[{"name":"Élan","relation":"relies on if dry"}]}),
        ],
    );
    let registry = EntityRegistry::discover(&candidates, &[0], &view, &[]);
    let refs = registry.references(&candidates, &[0], &view);
    let tables = logical_rows::reconstruct(&analysis);
    let requests = retrieve(
        &refs,
        &candidates,
        &[0],
        &registry,
        &view,
        &BTreeMap::new(),
        &tables,
    );
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    let (fragment, condition_span) = request
        .fragments
        .iter()
        .enumerate()
        .find(|(_, span)| &source[(*span).clone()] == "if dry")
        .unwrap();
    let operative = &source[request.fragments[0].clone()];
    assert!(!operative.contains("if dry"));
    let answer = |quote: &str| {
        json!({"status":"supported","source":0,"target":source.find("Élan").unwrap(),
        "relation":"relies on if dry","evidence":[
            {"fragment":0,"quote":operative,"role":"operative"},
            {"fragment":fragment,"quote":quote,"role":"condition"}
        ]})
        .to_string()
    };
    assert_eq!(
        request.result(Some(&answer("if wet")), true, &registry, source),
        RelationshipResult::InvalidEvidence
    );
    let clipped = answer("if dry").replace(
        &serde_json::to_string(operative).unwrap(),
        &serde_json::to_string("<td>Élan</td></tr>").unwrap(),
    );
    assert_eq!(
        request.result(Some(&clipped), true, &registry, source),
        RelationshipResult::InvalidEvidence
    );
    let RelationshipResult::Supported { evidence, .. } =
        request.result(Some(&answer("if dry")), true, &registry, source)
    else {
        panic!("independent cell must be citable");
    };
    let condition = evidence
        .iter()
        .find(|proof| proof.role == EvidenceRole::Condition)
        .unwrap();
    assert_eq!(&condition.span, condition_span);
    assert_eq!(condition.quote, "if dry");
}

#[test]
fn relationship_retrieval_keeps_an_unbound_locator_and_withholds_unqualified_targets() {
    let source = concat!(
        "# North\nSilk is a storage cabinet.\n",
        "# South\nSilk is a display cabinet.\n",
        "# Care\nCafé is the conservation studio.\n",
        "Café uses North Silk after hours.\nCafé uses Silk until noon.\n"
    );
    let analysis = DocumentAnalysis::parse(source);
    let normalized = normalize_table_text(source);
    let view = RegistrySource {
        analysis: &analysis,
        normalized: &normalized,
        pre_normalized: source,
    };
    let candidates = stage(
        source,
        0,
        vec![
            json!({"statement":"Northern storage cabinet","segment_id":"S2","declaration":{"name":"Silk","category":"cabinet"}}),
            json!({"statement":"Southern display cabinet","segment_id":"S4","declaration":{"name":"Silk","category":"cabinet"}}),
            json!({"statement":"Conservation studio","segment_id":"S6","declaration":{"name":"Café","category":"studio"}}),
            json!({"statement":"Café uses North Silk after hours","segment_id":"S7",
            "owners":[{"name":"Café","segment_id":"S6"}],
            "references":[{"name":"Silk","segment_id":"S999","relation":"uses after hours"}]}),
            json!({"statement":"Café uses Silk until noon","segment_id":"S8",
            "references":[{"name":"Silk","relation":"uses until noon"}]}),
        ],
    );
    let registry = EntityRegistry::discover(&candidates, &[0], &view, &[]);
    let refs = registry.references(&candidates, &[0], &view);
    assert_eq!(refs[0].unbound_target_segment.as_deref(), Some("S999"));
    let requests = retrieve(
        &refs,
        &candidates,
        &[0],
        &registry,
        &view,
        &BTreeMap::new(),
        &[],
    );
    let north = source.find("Silk").unwrap();
    let south = source.find("Silk is a display").unwrap();
    let studio = source.find("Café").unwrap();
    for request in &requests {
        assert_eq!(
            request.target_declarations,
            BTreeSet::from([DeclarationId(north), DeclarationId(south)])
        );
        assert_eq!(
            request.source_declarations,
            BTreeSet::from([DeclarationId(studio)])
        );
    }
    assert!(
        requests[0]
            .context(&registry, source, |_| Some(String::new()))
            .is_some()
    );
    assert!(
        requests[1]
            .context(&registry, source, |_| Some(String::new()))
            .is_none()
    );
    let response = |target, quote| {
        json!({"status":"supported","source":studio,"target":target,
        "relation":"uses after hours","evidence":[{"fragment":0,"quote":quote,"role":"operative"}]})
        .to_string()
    };
    for invalid in [
        response(south, "Café uses North Silk after hours."),
        response(north, "Silk after hours."),
    ] {
        assert_eq!(
            requests[0].result(Some(&invalid), true, &registry, source),
            RelationshipResult::InvalidEvidence
        );
    }
    assert!(matches!(
        requests[0].result(
            Some(&response(north, "Café uses North Silk after hours.")),
            true,
            &registry,
            source
        ),
        RelationshipResult::Supported { .. }
    ));
}

#[test]
fn association_failure_keeps_a_grounded_source_declaration_available_for_relationship_review() {
    let source = concat!(
        "Varnish is the coating stage.\n",
        "After Varnish cures, the attendant begins Polish.\n"
    );
    let analysis = DocumentAnalysis::parse(source);
    let normalized = normalize_table_text(source);
    let view = RegistrySource {
        analysis: &analysis,
        normalized: &normalized,
        pre_normalized: source,
    };
    let candidates = stage(
        source,
        0,
        vec![
            json!({"statement":"Varnish is the coating stage", "segment_id":"S1",
            "declaration":{"name":"Varnish","category":"stage"}}),
            json!({"statement":"Polish follows cured Varnish", "segment_id":"S2",
            "declaration":{"name":"Polish","category":"stage"},
            "owners":[{"name":"attendant","segment_id":"S2"}],
            "references":[{"name":"Varnish","relation":"follows once cured"}]}),
        ],
    );
    let registry = EntityRegistry::discover(&candidates, &[0], &view, &[]);
    assert_eq!(registry.owners(&candidates[1].facts[0].entity, 0), None);
    let refs = registry.references(&candidates, &[0], &view);
    let requests = retrieve(
        &refs,
        &candidates,
        &[0],
        &registry,
        &view,
        &BTreeMap::new(),
        &[],
    );
    let polish = source.find("Polish").unwrap();
    assert_eq!(
        requests[0].source_declarations,
        BTreeSet::from([DeclarationId(polish)])
    );
    assert_eq!(
        requests[0].inferred_source_mention,
        Some(polish..polish + 6)
    );
    assert!(
        requests[0]
            .context(&registry, source, |_| Some(String::new()))
            .is_some()
    );
    assert_eq!(registry.owners(&candidates[1].facts[0].entity, 0), None);
}

#[test]
fn exact_glossary_matches_alone_cannot_bind_table_codes() {
    let source = concat!(
        "Iris is a plant species.\n",
        "Ruby is a gemstone.\n\n",
        "| Shelf | Code A | Code B |\n| --- | --- | --- |\n",
        "| 12 | Iris | Ruby |\n"
    );
    let analysis = DocumentAnalysis::parse(source);
    let normalized = normalize_table_text(source);
    let view = RegistrySource {
        analysis: &analysis,
        normalized: &normalized,
        pre_normalized: source,
    };
    let segment = super::super::evidence_segments(&normalized.text)
        .into_iter()
        .find(|segment| segment.text.contains("| 12 |"))
        .unwrap();
    let candidates = stage(
        source,
        0,
        vec![
            json!({"statement":"Iris is a plant species","segment_id":"S1","declaration":{"name":"Iris","category":"plant"}}),
            json!({"statement":"Ruby is a gemstone","segment_id":"S2","declaration":{"name":"Ruby","category":"gemstone"}}),
            json!({"statement":"The codes are listed for shelf 12","segment_id":segment.id,
            "references":[{"name":"Ruby","relation":"associated with the same shelf"}]}),
        ],
    );
    let registry = EntityRegistry::discover(&candidates, &[0], &view, &[]);
    let refs = registry.references(&candidates, &[0], &view);
    let requests = retrieve(
        &refs,
        &candidates,
        &[0],
        &registry,
        &view,
        &BTreeMap::new(),
        &[],
    );
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(
        request.source_declarations,
        BTreeSet::from([DeclarationId(0)])
    );
    assert_eq!(
        request.target_declarations,
        BTreeSet::from([DeclarationId(source.find("Ruby").unwrap())])
    );
    assert!(
        request
            .context(&registry, source, |_| Some(String::new()))
            .is_none()
    );
}
