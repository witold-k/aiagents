// SPDX-License-Identifier: Apache-2.0
use super::*;

const SOURCE:&str = "# Active\n<table>
<tr><th>Label</th><th>Choices</th><th>Operation</th><th>Layout</th></tr>
<tr><td>state identifies the chosen layout.</td><td>state=one of {quiet,fast}</td><td rowspan=\"4\">Feed.β</td><td>1</td></tr>
<tr><td rowspan=\"3\">For quiet responses</td><td>state=one of {quiet,fast}</td><td>1</td></tr>
<tr><td>state=one of {quiet,fast}</td><td>1</td></tr>
<tr><td>state=one of {Quiet,fast}</td><td>1</td></tr></table>";

fn qualify(source: &str, key: &str, reviewed: bool) -> Option<Record> {
    use crate::workflows::message_semantics::Presence;
    let (mut graph, _) = super::super::tests::graph(source, &["Feed.β"]);
    for node in &mut graph.nodes {
        if reviewed && let NodeData::Declaration { alternatives, .. } = &mut node.data {
            alternatives[0].origin = DeclarationOrigin::ReviewedOriginalCatalogue;
        }
    }
    let index = message_projection::project(&graph);
    let (entity, message) = index.iter().next()?;
    let subject = message_formalization::subject(entity);
    let parameter = format!("{subject}:{key}");
    let evidence = [message_formalization::evidence_id(
        &(source.find("Feed.β")?..source.find("Feed.β")? + "Feed.β".len()),
    )]
    .into();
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
                parameters: [parameter.clone()].into(),
                cardinality: format!("{subject}:cardinality"),
            },
        ),
        (
            parameter,
            Fact::Parameter {
                message: subject.clone(),
                binding: Binding::Position { index: 0 },
                value: ValueType::CanonicalEnumeration {
                    values: ["fast".to_owned(), "quiet".to_owned()].into(),
                },
                presence: Presence::Required {},
                default: None,
                unit: None,
            },
        ),
    ];
    let records = facts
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
    Catalogue::from_graph(&graph).selector_list_issue(message, &subject, &records)
}

#[test]
fn parallel_cells_preserve_distinct_domain_spellings_and_every_occurrence() {
    let dispute = qualify(SOURCE, "state", true).unwrap();
    assert!(
        matches!(dispute.finding,Finding::Conflicting{ref issue} if issue.contains("Quiet") && issue.contains("quiet"))
    );
    for (offset, quote) in SOURCE
        .match_indices("state=one of {quiet,fast}")
        .chain(SOURCE.match_indices("state=one of {Quiet,fast}"))
    {
        assert!(
            dispute
                .evidence
                .contains(&message_formalization::evidence_id(
                    &(offset..offset + quote.len())
                ))
        );
    }
    assert_eq!(dispute, qualify(SOURCE, "state", true).unwrap());
}

#[test]
fn scope_authority_identity_and_counts_are_independent_requirements() {
    for source in [
        SOURCE.replace("For quiet responses", "Worked example for quiet"),
        SOURCE.replace("For quiet responses", "For unrelated responses"),
        SOURCE.replace("rowspan=\"3\"", "rowspan=\"2\""),
        SOURCE.replace("{Quiet,fast}", "{fast,quiet}"),
        SOURCE.replace("state=one of {Quiet", "state=not one of {Quiet"),
        SOURCE.replace("{Quiet,fast}</td><td>1", "{Quiet,fast}</td><td>2"),
        SOURCE.replace("state=one of {Quiet", "other=one of {Quiet"),
    ] {
        assert!(qualify(&source, "state", true).is_none(), "{source}");
    }
    assert!(qualify(SOURCE, "State", true).is_none());
    assert!(qualify(SOURCE, "state", false).is_none());
}
