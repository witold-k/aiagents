// SPDX-License-Identifier: Apache-2.0
use super::*;

const DOC: &str = r#"# Guichet
<table><tr><th>Entrée</th><th>Article</th><th>Note</th></tr>
<tr><td rowspan="4">Livre.É</td><td rowspan="3">poids (grammes)</td><td>Valeur du dépôt.</td></tr>
<tr><td>Pour le dépôt, joindre un justificatif.</td></tr>
<tr><td>Pour le retrait, ne pas joindre de justificatif.</td></tr>
<tr><td>autre quantité</td><td>Fin de la rubrique.</td></tr>
<tr><td>livre.É</td><td>poids (grammes)</td><td>Noter le retrait.</td></tr></table>"#;

fn evidence(doc: &str, text: &str) -> String {
    let at = doc.find(text).unwrap();
    message_formalization::evidence_id(&(at..at + text.len()))
}

fn check(doc: &str, direction: PayloadDirection, label: &str, names: &[&str]) -> Option<Record> {
    check_with(doc, direction, label, names, |_, _| {})
}

fn check_with(
    doc: &str,
    direction: PayloadDirection,
    label: &str,
    names: &[&str],
    change: impl FnOnce(&str, &mut BTreeMap<String, Record>),
) -> Option<Record> {
    let (mut graph, _) = super::super::tests::graph(doc, names);
    for node in &mut graph.nodes {
        if let NodeData::Declaration { alternatives, .. } = &mut node.data {
            alternatives[0].origin = DeclarationOrigin::ReviewedOriginalCatalogue;
        }
    }
    let entity = format!("entity:{}", doc.find("Livre.É").unwrap());
    let subject = message_formalization::subject(&entity);
    let facts = [
        (
            subject.clone(),
            Finding::Structural {
                fact: Fact::Subject {
                    entity: entity.clone(),
                    direction,
                },
            },
        ),
        (
            format!("{subject}:operative"),
            Finding::ModelSupported {
                fact: Fact::OperativeDefinition {
                    message: subject.clone(),
                },
            },
        ),
        (
            format!("{subject}:payload_issue"),
            Finding::Unknown {
                issue: "Incomplete".into(),
            },
        ),
        (
            format!("{subject}:measure"),
            Finding::Structural {
                fact: Fact::DocumentedFieldUnit {
                    message: subject.clone(),
                    label: label.into(),
                    unit: "grammes".into(),
                },
            },
        ),
    ];
    let mut records = facts
        .into_iter()
        .map(|(id, finding)| {
            (
                id,
                Record {
                    evidence: [evidence(doc, "poids (grammes)")].into(),
                    requires: BTreeSet::new(),
                    finding,
                },
            )
        })
        .collect();
    change(&subject, &mut records);
    let index = message_projection::project(&graph);
    Catalogue::from_graph(&graph).partial_field_context(index.get(&entity)?, &subject, &records)
}

#[test]
fn repeated_text_keeps_distinct_original_occurrences_within_the_spanned_rows() {
    let clause = "Même instruction.";
    let doc = DOC
        .replace("Pour le dépôt, joindre un justificatif.", clause)
        .replace("Pour le retrait, ne pas joindre de justificatif.", clause)
        .replace("Fin de la rubrique.", clause);
    let issue = check(
        &doc,
        PayloadDirection::Outgoing,
        "poids",
        &["Livre.É", "livre.É"],
    )
    .unwrap();
    let occurrences: Vec<_> = doc
        .match_indices(clause)
        .map(|(i, s)| message_formalization::evidence_id(&(i..i + s.len())))
        .collect();
    assert_eq!(occurrences.len(), 3);
    assert!(issue.evidence.contains(&occurrences[0]));
    assert!(issue.evidence.contains(&occurrences[1]));
    assert!(!issue.evidence.contains(&occurrences[2]));
}

#[test]
fn a_quantity_proven_only_at_another_declaration_cannot_supply_the_field_link() {
    let print = "poids (grammes)";
    let other = DOC.rfind(print).unwrap();
    let wrong = message_formalization::evidence_id(&(other..other + print.len()));
    assert_ne!(wrong, evidence(DOC, print));
    let result = check_with(
        DOC,
        PayloadDirection::Outgoing,
        "poids",
        &["Livre.É", "livre.É"],
        |subject, records| {
            records
                .get_mut(&format!("{subject}:measure"))
                .unwrap()
                .evidence = [wrong].into();
        },
    );
    assert!(result.is_none());
}

#[test]
fn a_new_declaration_inside_a_row_span_ends_the_original_context() {
    let doc = DOC.replace("Pour le retrait, ne pas joindre de justificatif.", "Annexe");
    let issue = check(
        &doc,
        PayloadDirection::Outgoing,
        "poids",
        &["Livre.É", "Annexe", "livre.É"],
    )
    .unwrap();
    assert!(
        issue
            .evidence
            .contains(&evidence(&doc, "Pour le dépôt, joindre un justificatif."))
    );
    assert!(!issue.evidence.contains(&evidence(&doc, "Annexe")));
}

#[test]
fn shared_cells_retain_competing_originals_under_an_unresolved_finding() {
    let issue = check(
        DOC,
        PayloadDirection::Outgoing,
        "poids",
        &["Livre.É", "livre.É"],
    )
    .unwrap();
    assert!(matches!(issue.finding, Finding::Unknown { .. }));
    assert_eq!(
        issue.evidence,
        [
            "Livre.É",
            "poids (grammes)",
            "Pour le dépôt, joindre un justificatif.",
            "Pour le retrait, ne pas joindre de justificatif."
        ]
        .map(|text| evidence(DOC, text))
        .into()
    );
}

#[test]
fn field_and_owner_must_share_an_explicit_span_and_role() {
    let names = ["Livre.É", "livre.É"];
    assert!(check(DOC, PayloadDirection::Response, "poids", &names).is_none());
    assert!(check(DOC, PayloadDirection::Outgoing, "oid", &names).is_none());
    for attr in ["rowspan=\"3\"", "rowspan=\"4\""] {
        assert!(
            check(
                &DOC.replace(attr, ""),
                PayloadDirection::Outgoing,
                "poids",
                &names
            )
            .is_none()
        );
    }
    // A competing declaration in the same row makes scope undecidable.
    let rival = DOC.replace("Valeur du dépôt.", "Autre");
    assert!(
        check(
            &rival,
            PayloadDirection::Outgoing,
            "poids",
            &["Livre.É", "Autre"]
        )
        .is_none()
    );
}
