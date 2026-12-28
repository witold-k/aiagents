// SPDX-License-Identifier: Apache-2.0
use super::*;

const DOC: &str = include_str!("../../../../qualification/fixtures/structural-branches.md");

fn records_for(
    source: &str,
    name: &str,
    maximum: Option<usize>,
    reviewed: bool,
) -> Option<BTreeMap<String, Record>> {
    let (mut graph, _) = super::super::tests::graph(source, &[name]);
    for node in &mut graph.nodes {
        if reviewed && let NodeData::Declaration { alternatives, .. } = &mut node.data {
            alternatives[0].origin = DeclarationOrigin::ReviewedOriginalCatalogue;
        }
    }
    let index = message_projection::project(&graph);
    let (entity, message) = index.iter().next()?;
    let subject = message_formalization::subject(entity);
    let name_at = source.find(&format!(">{name}</td>"))? + 1;
    let evidence = [message_formalization::evidence_id(
        &(name_at..name_at + name.len()),
    )]
    .into();
    let cardinality = format!("{subject}:cardinality");
    let facts = [
        (
            format!("{subject}:operative"),
            Fact::OperativeDefinition {
                message: subject.clone(),
            },
        ),
        (
            format!("{subject}:payload_contract"),
            Fact::PayloadContract {
                message: subject.clone(),
                parameters: [format!("{subject}:mode")].into(),
                cardinality: cardinality.clone(),
            },
        ),
        (
            format!("{subject}:text_wire_use"),
            Fact::TextWireUse {
                message: subject.clone(),
                syntax: "wire".into(),
                selector: name.into(),
                direction: None,
            },
        ),
        (
            cardinality,
            Fact::Cardinality {
                message: subject.clone(),
                minimum: 1,
                maximum: maximum.unwrap_or(0),
            },
        ),
    ];
    let mut records: BTreeMap<_, _> = facts
        .into_iter()
        .map(|(id, fact)| {
            (
                id,
                Record {
                    finding: Finding::ModelSupported { fact },
                    evidence: BTreeSet::clone(&evidence),
                    requires: BTreeSet::new(),
                },
            )
        })
        .collect();
    records.insert(
        subject.clone(),
        Record {
            finding: Finding::Structural {
                fact: Fact::Subject {
                    direction: PayloadDirection::Outgoing,
                    entity: entity.clone(),
                },
            },
            evidence,
            requires: BTreeSet::new(),
        },
    );
    if maximum.is_none() {
        records.remove(&format!("{subject}:payload_contract"));
        records.remove(&format!("{subject}:cardinality"));
    }
    Catalogue::from_graph(&graph).minimum_frame_records(message, &subject, &records)
}

fn check(source: &str, name: &str, maximum: usize, reviewed: bool) -> Option<Record> {
    records_for(source, name, Some(maximum), reviewed)?
        .into_iter()
        .find(|(id, _)| id.ends_with(ISSUE))
        .map(|(_, record)| record)
}

#[test]
fn observed_named_selector_is_independent_of_payload_completeness() {
    let records = records_for(DOC, "Écho.2", None, true).unwrap();
    assert_eq!(records.len(), 1);
    let (id, record) = records.first_key_value().unwrap();
    assert!(id.contains(SELECTOR));
    assert!(
        matches!(&record.finding,Finding::Structural{fact:Fact::DocumentedFrameSelector{key,value,..}} if key=="mode" && value=="cal")
    );
    assert!(
        record
            .requires
            .iter()
            .all(|id| !id.ends_with(":cardinality") && !id.ends_with(":payload_contract"))
    );
}

#[test]
fn scoped_minimum_disproves_only_the_finite_envelope_it_exceeds() {
    let issue = check(DOC, "Écho.2", 1, true).unwrap();
    assert!(
        matches!(issue.finding,Finding::Conflicting{ref issue} if issue.contains("3 whitespace-separated arguments and 3 printed assignments (mode, gain, trim)"))
    );
    // The independently authored control includes an extensible one-field
    // namespace, a case-sensitive positional neighbor and an illustrative frame.
    for who in ["Ledger/7", "écho.2", "Orphan"] {
        assert!(check(DOC, who, 1, true).is_none());
    }
    assert!(check(DOC, "Écho.2", 3, true).is_none());
    assert!(check(DOC, "Écho.2", 1, false).is_none());
    for doc in [
        DOC.replace("Minimum calibration format:", "Worked example only:"),
        DOC.replace("Minimum calibration format:", "Proposed minimum format:"),
        DOC.replace("Minimum calibration format:", "Maximum calibration format:"),
        DOC.replace("Écho.2 mode=cal gain= trim=", "écho.2 mode=cal gain= trim="),
        DOC.replace(
            "Écho.2 mode=cal gain= trim=",
            "Écho.2 other=cal gain= trim=",
        ),
        DOC.replace(
            "Écho.2 mode=cal gain= trim=",
            "Écho.2 mode=other gain= trim=",
        ),
        DOC.replace("gain= trim=", "gain= gain="),
    ] {
        assert!(check(&doc, "Écho.2", 1, true).is_none(), "{doc}");
    }
}

#[test]
fn explicit_reference_beyond_owner_needs_an_independent_owned_branch() {
    let doc="# Rules\n<table><tr><th>Kind</th><th>Specification</th><th>Field</th></tr>
<tr><td rowspan=\"3\">Trace.7</td><td>status identifies the requested layout.</td><td>status=one of {quiet,fast}</td></tr>
<tr><td rowspan=\"2\">For quiet the source defines the ‘Trace.7’ response.</td><td>1</td></tr>
<tr><td>1</td></tr><tr><td></td><td>Reply template with minimum set of fields:Trace.7 status=quiet gain=trim= offset=</td><td></td></tr></table>";
    let unrelated_negation = doc.replace("<td></td><td>Reply template", "<td></td><td>Unrelated indicator: 0 means not active</td><td></td></tr><tr><td></td><td>Reply template");
    assert!(check(&unrelated_negation, "Trace.7", 1, true).is_some());
    let conflict = check(doc, "Trace.7", 1, true).unwrap();
    assert!(
        matches!(&conflict.finding,Finding::Conflicting{issue} if issue.contains("3 whitespace-separated arguments and 4 printed assignments"))
    );
    // Three lexical argument groups cannot independently disprove three.
    assert!(check(doc, "Trace.7", 3, true).is_none());
    for altered in [
        doc.replace("‘Trace.7’ response", "‘trace.7’ response"),
        doc.replace("For quiet", "For another branch"),
        doc.replace(
            "For quiet the source defines the ‘Trace.7’ response.",
            "For fast, the ‘Trace.7’ response refers to quiet firmware.",
        ),
        doc.replace(
            "the source defines the ‘Trace.7’ response.",
            "the source defines the ‘Other’ response. Compare the ‘Trace.7’ response.",
        ),
        doc.replace("the ‘Trace.7’ response.", "the ‘Trace.7’ request."),
        doc.replace(
            "<td></td><td>Reply template",
            "<td>Other.Owner</td><td>Reply template",
        ),
        doc.replace("For quiet", "Worked example for quiet"),
        doc.replace("the source defines", "the source never permits"),
        doc.replace("For quiet", "Hypothetical case for quiet"),
        doc.replace(
            "status=one of {quiet,fast}",
            "status=not one of {quiet,fast}",
        ),
    ] {
        assert!(
            records_for(&altered, "Trace.7", Some(1), true).is_none(),
            "{altered}"
        );
    }
}

#[test]
fn one_field_extensible_namespace_keeps_the_selector_and_the_finite_count() {
    let source = "# Export\n<table><tr><th>Entry</th><th>Rule</th><th>Spelling</th></tr>
<tr><td rowspan=\"2\">Batch/Ω</td><td>Exactly one field is sent. Vendors may define further names for that field.</td><td>shade=blue</td></tr>
<tr><td>Minimum layout: Batch/Ω shade=blue</td><td></td></tr></table>";
    let results = records_for(source, "Batch/Ω", Some(1), true).unwrap();
    assert_eq!(results.len(), 1);
    let (id, observed) = results.first_key_value().unwrap();
    assert!(id.contains(SELECTOR));
    assert!(
        matches!(&observed.finding, Finding::Structural { fact: Fact::DocumentedFrameSelector {key,value,..} } if key=="shade" && value=="blue")
    );
}
