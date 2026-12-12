// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;
use simplelexer::tablelexer::DocumentAnalysis;

fn graph(source: &str, labels: &[&str]) -> (SemanticGraph, Vec<String>) {
    let analysis = DocumentAnalysis::parse(source);
    let tree = SourceTree::from_analysis(&analysis);
    let tables = super::super::super::logical_rows::reconstruct(&analysis);
    let mut builder = Builder::default();
    builder.structure(&tree, &tables, source).unwrap();
    let mut ids = Vec::new();
    for &label in labels {
        for (start, name) in source
            .match_indices(label)
            .filter(|(at, name)| source[*at..].starts_with(&format!("{name}</td>")))
        {
            let declaration = DeclarationId(start);
            let name_evidence = builder.fragment(start..start + name.len(), source).unwrap();
            let id = declaration_id(declaration);
            let entity = format!("entity:{start}");
            builder.node(&entity, NodeData::Entity).unwrap();
            builder
                .node(
                    &id,
                    NodeData::Declaration {
                        alternatives: vec![DeclarationAlternative {
                            name: name.into(),
                            name_evidence: name_evidence.clone(),
                            declaration_evidence: name_evidence.clone(),
                            aliases: Vec::new(),
                            category: "message".into(),
                            origin: DeclarationOrigin::ExtractedAssertion,
                        }],
                        category_disagreement: false,
                        identity_conflict: false,
                    },
                )
                .unwrap();
            builder.edge(&entity, &id, EdgeKind::EntityDeclaration);
            builder.edge(
                &id,
                &name_evidence,
                EdgeKind::Evidence {
                    role: EvidenceRole::Declaration,
                    declaration: Some(declaration),
                },
            );
            ids.push(id);
        }
    }
    (builder.finish(), ids)
}

#[test]
fn repeated_leading_rows_remain_explicit_authority_ambiguities() {
    let source = "# Layouts
<table><tr><td>Label</td><td>Units</td></tr><tr><td>READ</td><td>m</td></tr></table>

<table><tr><td>Label</td><td>Units</td></tr><tr><td>READ</td><td>s</td></tr></table>";
    let (graph, ids) = graph(source, &["Label", "READ"]);
    let catalogue = Catalogue::from_graph(&graph);
    assert_eq!(ids.len(), 4);
    assert_eq!(
        catalogue.role(&ids[0]),
        DeclarationRole::AmbiguousLeadingRow
    );
    assert_eq!(
        catalogue.role(&ids[1]),
        DeclarationRole::AmbiguousLeadingRow
    );
    assert_eq!(catalogue.role(&ids[2]), DeclarationRole::Candidate);
    assert_eq!(catalogue.role(&ids[3]), DeclarationRole::Candidate);
}

#[test]
fn named_slots_follow_the_original_row_span_across_logical_splits() {
    let source = "# Layout
<table>
<tr><td rowspan=\"2\">READ</td><td>one integer</td><td></td></tr>
<tr><td>optional delay</td><td>delay=&lt;decimal&gt;</td></tr>
<tr><td>OTHER</td><td>another message</td><td>mode=&lt;enum&gt;</td></tr>
</table>";
    let (graph, _) = graph(source, &["READ"]);
    let catalogue = Catalogue::from_graph(&graph);
    let projection = message_projection::project(&graph);
    let entry = projection.values().next().unwrap();
    assert_eq!(catalogue.named_slots(entry), BTreeSet::from(["delay"]));
}

#[test]
fn explicit_revision_section_qualifies_only_its_own_occurrences() {
    let source = "# Revision History\n\n<table><tr><td>READ</td><td>Past change</td></tr></table>\n\n## Revision History Query\n\n<table><tr><td>READ</td><td>Operation</td></tr></table>\n";
    let (graph, ids) = graph(source, &["READ"]);
    let catalogue = Catalogue::from_graph(&graph);
    assert_eq!(catalogue.role(&ids[0]), DeclarationRole::Historical);
    assert_eq!(catalogue.role(&ids[1]), DeclarationRole::Candidate);
}
