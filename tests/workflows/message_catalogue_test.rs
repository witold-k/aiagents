// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;
use simplelexer::tablelexer::DocumentAnalysis;

pub(super) fn graph(source: &str, labels: &[&str]) -> (SemanticGraph, Vec<String>) {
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
fn a_joined_definition_preserves_its_quoted_example_without_declaring_another_owner() {
    let source = "# Commands

Spelling: poll

| Identifier and purpose | Count and operands |
| --- | --- |
| poll Query the counter. | 2 int count |
| Count is in ticks. | string mode: A, |
| Select live or stored mode. | or B (for example,\"poll 7 B\") |
| poll Query another counter. | 1 int count |
| Uppercase command. | string mode (for example,\"POLL 7 B\") |
| inspect Query a status. | 2 int count |
| Count is in ticks. | string mode: A, |
| Select live or stored mode. | or B (documented spelling,\"inspect 7 B\") |";
    let analysis = DocumentAnalysis::parse(source);
    let tree = SourceTree::from_analysis(&analysis);
    let tables = super::super::super::logical_rows::reconstruct(&analysis);
    let mut builder = Builder::default();
    builder.structure(&tree, &tables, source).unwrap();
    let declarations: Vec<_> = ["poll", "POLL", "inspect"]
        .into_iter()
        .flat_map(|name| source.match_indices(name))
        .filter(|(start, _)| *start > source.find("| Identifier").unwrap())
        .map(|(start, name)| {
            let id = declaration_id(DeclarationId(start));
            let evidence = builder.fragment(start..start + name.len(), source).unwrap();
            builder
                .node(
                    &id,
                    NodeData::Declaration {
                        alternatives: vec![DeclarationAlternative {
                            name: name.into(),
                            name_evidence: evidence.clone(),
                            declaration_evidence: evidence,
                            aliases: vec![],
                            category: "message".into(),
                            origin: DeclarationOrigin::ExtractedAssertion,
                        }],
                        identity_conflict: false,
                        category_disagreement: false,
                    },
                )
                .unwrap();
            (start, id)
        })
        .collect();
    let mut graph = builder.finish();
    let catalogue = Catalogue::from_graph(&graph);
    assert_eq!(declarations.len(), 6);
    for (start, id) in &declarations {
        let expected = if source[*start..].starts_with("poll 7 B") {
            DeclarationRole::Illustrative
        } else {
            DeclarationRole::Candidate
        };
        assert_eq!(catalogue.role(id), expected, "{}", &source[*start..]);
    }

    let example_id = &declarations
        .iter()
        .find(|(start, _)| source[*start..].starts_with("poll 7 B"))
        .unwrap()
        .1;
    let prose_start = source.find("poll").unwrap();
    let prose_name = prose_start..prose_start + "poll".len();
    let prose_evidence = message_formalization::evidence_id(&prose_name);
    graph.nodes.push(Node {
        id: prose_evidence.clone(),
        data: NodeData::Evidence {
            quote: "poll".into(),
            span: prose_name,
        },
    });
    let node = graph
        .nodes
        .iter_mut()
        .find(|node| node.id == *example_id)
        .unwrap();
    let NodeData::Declaration { alternatives, .. } = &mut node.data else {
        unreachable!();
    };
    alternatives.push(DeclarationAlternative {
        name: "poll".into(),
        name_evidence: prose_evidence.clone(),
        declaration_evidence: prose_evidence,
        aliases: vec![],
        category: "message".into(),
        origin: DeclarationOrigin::ExtractedAssertion,
    });
    assert_eq!(
        Catalogue::from_graph(&graph).role(example_id),
        DeclarationRole::Candidate
    );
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
fn named_continuations_follow_numeric_grid_order_after_row_nine() {
    let mut source =
        String::from("# Layout\n<table><tr><th>Type</th><th>Description</th><th>Fields</th></tr>");
    for _ in 0..7 {
        source.push_str("<tr><td>OTHER</td><td>Other command.</td><td></td></tr>");
    }
    source.push_str(concat!(
        "<tr><td rowspan=\"4\">READ</td><td>Read command.</td><td></td></tr>",
        "<tr><td>(Optional key-value format parameters)</td><td></td></tr>",
        "<tr><td>Gate delay (delay)</td><td>delay=&lt;decimal&gt;</td></tr>",
        "<tr><td>If this parameter is omitted, use the normal interval.</td><td></td></tr>",
        "</table>",
    ));
    let (graph, _) = graph(&source, &["READ"]);
    let catalogue = Catalogue::from_graph(&graph);
    let projection = message_projection::project(&graph);
    let entry = projection.values().next().unwrap();
    let witnesses = catalogue.named_witnesses(entry);
    let contexts = catalogue.named_contexts(entry, &witnesses);
    let context = &contexts["delay"];
    assert_eq!(
        &source[context.optional_headers[0].clone()],
        "(Optional key-value format parameters)"
    );
    assert!(
        context
            .cells
            .iter()
            .any(|span| { source[span.clone()].starts_with("If this parameter is omitted") })
    );
}

#[test]
fn explicit_revision_section_qualifies_only_its_own_occurrences() {
    let source = "# Revision History\n\n<table><tr><td>READ</td><td>Past change</td></tr></table>\n\n## Revision History Query\n\n<table><tr><td>READ</td><td>Operation</td></tr></table>\n";
    let (graph, ids) = graph(source, &["READ"]);
    let catalogue = Catalogue::from_graph(&graph);
    assert_eq!(catalogue.role(&ids[0]), DeclarationRole::Historical);
    assert_eq!(catalogue.role(&ids[1]), DeclarationRole::Candidate);
}

#[test]
fn source_audit_flags_unanchored_tables_by_structure_without_asserting_authority() {
    let source = "# Inventory\n\nCommand definitions (continued)\n\n<table><tr><th>Label</th><th>Number</th></tr><tr><td>READ</td><td>2</td></tr></table>\n\n## Continuation\n\nCommand definitions (continued)\n\n<table><tr><th>Label and information</th><th>Number</th></tr><tr><td>WRITE Sets state</td><td>3</td></tr></table>\n\n## Detail\n\n<table><tr><th>Field</th><th>Value</th></tr><tr><td>Label</td><td>UPDATE</td></tr><tr><td>Number</td><td>4</td></tr></table>";
    let (graph, ids) = graph(source, &["READ"]);
    let catalogue = Catalogue::from_graph(&graph);
    let coverage = catalogue.source_coverage(source, ids.iter().map(String::as_str));
    assert_eq!(coverage.tables_examined, 3);
    assert_eq!(coverage.tables_with_message_anchors, 1);
    assert_eq!(coverage.suspicious_regions.len(), 2);
    assert_eq!(
        coverage.suspicious_regions[0].signals,
        ["preceding_line_matches_an_anchored_table"],
    );
    assert_eq!(
        coverage.suspicious_regions[1].signals,
        ["row_labels_match_anchored_table_headers"],
    );
    assert!(
        coverage
            .suspicious_regions
            .iter()
            .all(|region| region.anchored_body_rows == 0)
    );
}

#[test]
fn a_selector_containing_equals_does_not_create_a_payload_slot() {
    let source = "# Layout
<table>
<tr><th>Command identifier</th><th>Example=code</th></tr>
<tr><td rowspan=\"2\">READ=STATUS</td><td>Report current value</td></tr>
<tr><td>delay=&lt;decimal&gt;</td></tr>
</table>";
    let (graph, ids) = graph(source, &["READ=STATUS"]);
    assert_eq!(ids.len(), 1);
    let catalogue = Catalogue::from_graph(&graph);
    let projection = message_projection::project(&graph);
    let entry = projection.values().next().unwrap();
    assert_eq!(catalogue.named_slots(entry), BTreeSet::from(["delay"]));
    assert!(graph.nodes.iter().any(|node| {
        matches!(&node.data, NodeData::Evidence { quote, .. } if quote == "READ=STATUS")
    }));
}

#[test]
fn an_example_section_does_not_make_another_occurrence_of_the_same_name_operative() {
    let source = "# Example format\n\n<table><tr><td>READ</td><td>Read command</td></tr></table>\n\n# Worked Examples\n\n<table><tr><td>READ</td><td>Read 23</td></tr></table>\n";
    let (graph, ids) = graph(source, &["READ"]);
    let catalogue = Catalogue::from_graph(&graph);
    assert_eq!(catalogue.role(&ids[0]), DeclarationRole::Candidate);
    assert_eq!(catalogue.role(&ids[1]), DeclarationRole::Illustrative);
    assert_eq!(message_projection::project(&graph).len(), 2);
}

#[test]
fn example_authority_extends_to_a_numbered_child_after_flattened_heading_conversion() {
    let source = concat!(
        "## 2.7 Current definitions\n\n<table><tr><td>READ</td><td>Read command</td></tr></table>\n\n",
        "## 2.8 Examples\n\nOnly illustrations follow.\n\n",
        "## 2.8.1 Commands from client to server\n\n<table><tr><td>READ</td><td>Read 23</td></tr></table>\n\n",
        "## 2.9 More definitions\n\n<table><tr><td>WRITE</td><td>Write command</td></tr></table>\n",
    );
    let (graph, ids) = graph(source, &["READ", "WRITE"]);
    let catalogue = Catalogue::from_graph(&graph);
    assert_eq!(catalogue.role(&ids[0]), DeclarationRole::Candidate);
    assert_eq!(catalogue.role(&ids[1]), DeclarationRole::Illustrative);
    assert_eq!(catalogue.role(&ids[2]), DeclarationRole::Candidate);
    assert_eq!(message_projection::project(&graph).len(), 3);
}

#[test]
fn a_standalone_reserved_declaration_does_not_make_reserved_parameter_values_inoperative() {
    let source = concat!(
        "# Commands\n\n<table>",
        "<tr><td>R</td><td>Reserved</td><td></td></tr>",
        "<tr><td>S</td><td>Send the current state.</td><td>enum state. Value 4 is reserved.</td></tr>",
        "</table>",
    );
    let (graph, ids) = graph(source, &["R", "S"]);
    let catalogue = Catalogue::from_graph(&graph);
    assert_eq!(catalogue.role(&ids[0]), DeclarationRole::Reserved);
    assert_eq!(catalogue.role(&ids[1]), DeclarationRole::Candidate);
    assert_eq!(message_projection::project(&graph).len(), 2);
}

#[test]
fn a_payload_contract_does_not_cover_named_and_indexed_source_slots_with_orphan_fields() {
    use crate::workflows::message_semantics::{Binding, Fact, Finding, Presence, ValueType};
    let source = "# Commands
<table>
<tr><td rowspan=\"2\">READ</td><td>Current reading</td></tr>
<tr><td>delay=&lt;integer&gt; in the optional clause; probe2= probe3= ... There is no maximum index for probe.</td></tr>
</table>";
    let (graph, _) = graph(source, &["READ"]);
    let index = message_projection::project(&graph);
    let entity = index.keys().next().unwrap().clone();
    let subject = message_formalization::subject(&entity);
    let parameter = format!("{subject}:orphan");
    let make = |fact| Record {
        evidence: BTreeSet::new(),
        requires: BTreeSet::new(),
        finding: Finding::ModelSupported { fact },
    };
    let ir = SemanticIr {
        position_reviews: None,
        schema_version: FORMALIZED_MESSAGE_SCHEMA_VERSION,
        document: Document {
            name: "test.md".into(),
            source_fingerprint: String::new(),
            source_bytes: source.len(),
        },
        graph,
        message_index: Some(index),
        message_semantics: BTreeMap::from([
            (
                parameter,
                make(Fact::Parameter {
                    message: subject.clone(),
                    binding: Binding::Key {
                        name: "delay".into(),
                        separator: "=".into(),
                    },
                    value: ValueType::LogicalInteger {},
                    presence: Presence::Optional {},
                    unit: None,
                    default: None,
                }),
            ),
            (
                format!("{subject}:payload_contract"),
                make(Fact::PayloadContract {
                    message: subject.clone(),
                    parameters: BTreeSet::new(),
                    cardinality: format!("{subject}:cardinality"),
                }),
            ),
        ]),
    };
    let catalogue = Catalogue::from_graph(&ir.graph);
    let projection = &ir.message_index.as_ref().unwrap()[&entity];
    let gaps = catalogue.payload_gaps(&ir, &entity, projection);
    assert!(gaps.named.contains("delay"));
    assert_eq!(gaps.indexed, BTreeSet::from(["probe".to_owned()]));
    assert!(
        message_projection::ownership_status(&ir, &entity, true)
            == message_projection::RequirementStatus::Unresolved
    );

    let mut ir = ir;
    let indexed = format!("{subject}:probe");
    let family = |maximum| {
        make(Fact::Parameter {
            message: subject.clone(),
            binding: Binding::IndexedKey {
                prefix: "probe".into(),
                separator: "=".into(),
                domain: crate::workflows::message_semantics::IndexDomain {
                    minimum: 2,
                    maximum,
                },
            },
            value: ValueType::LogicalInteger {},
            presence: Presence::Optional {},
            unit: None,
            default: None,
        })
    };
    let Fact::PayloadContract { parameters, .. } = (match &mut ir
        .message_semantics
        .get_mut(&format!("{subject}:payload_contract"))
        .unwrap()
        .finding
    {
        Finding::ModelSupported { fact } => fact,
        _ => unreachable!(),
    }) else {
        unreachable!()
    };
    parameters.insert(indexed.clone());
    ir.message_semantics
        .insert(indexed.clone(), family(Some(50)));
    let catalogue = Catalogue::from_graph(&ir.graph);
    let projection = &ir.message_index.as_ref().unwrap()[&entity];
    assert!(
        catalogue
            .payload_gaps(&ir, &entity, projection)
            .indexed
            .contains("probe")
    );
    ir.message_semantics.insert(indexed, family(None));
    assert!(
        catalogue
            .payload_gaps(&ir, &entity, projection)
            .indexed
            .is_empty()
    );
}

#[test]
fn an_independent_cell_label_recovers_a_joined_assignment_candidate() {
    let source = "# Replies
<table>
<tr><td>READ</td><td>Time before gate (gateTime)</td><td>int active_channel_indexgateTime=&lt;int seconds&gt;</td></tr>
</table>";
    let (graph, _) = graph(source, &["READ"]);
    let catalogue = Catalogue::from_graph(&graph);
    let projection = message_projection::project(&graph);
    let entry = projection.values().next().unwrap();
    let witnesses = catalogue.named_witnesses(entry);
    assert_eq!(catalogue.named_slots(entry), BTreeSet::from(["gateTime"]));
    assert_eq!(witnesses["gateTime"].len(), 2);
    assert_eq!(
        message_formalization::explicit_keys("int active_channel_indexgateTime=<int seconds>"),
        BTreeSet::from(["active_channel_indexgateTime"])
    );
}

#[test]
fn a_unique_literal_assignment_is_a_named_slot_and_keeps_its_original_cell() {
    let source = "# Commands
<table><tr><td>CACHE</td><td>enabled=1</td></tr></table>";
    let (graph, _) = graph(source, &["CACHE"]);
    let catalogue = Catalogue::from_graph(&graph);
    let projection = message_projection::project(&graph);
    let entry = projection.values().next().unwrap();
    let witnesses = catalogue.named_witnesses(entry);
    assert_eq!(&source[witnesses["enabled"][0].clone()], "enabled=1");
}

#[test]
fn a_concrete_assignment_requires_an_explicit_fixed_value_clause() {
    let source = "# Operations
<table>
<tr><td rowspan=\"3\">CACHE</td><td>Keep the current snapshot</td></tr>
<tr><td>retain=1</td></tr>
<tr><td>An operator can enable this option. If this key is used, the value is always ‘1’.</td></tr>
<tr><td>OTHER</td><td>retain=4</td></tr>
</table>";
    let (graph, _) = graph(source, &["CACHE", "OTHER"]);
    let catalogue = Catalogue::from_graph(&graph);
    let projection = message_projection::project(&graph);
    let cache = &projection[&format!("entity:{}", source.find("CACHE").unwrap())];
    let other = &projection[&format!("entity:{}", source.find("OTHER").unwrap())];
    let values = catalogue.fixed_values(cache);
    assert_eq!(values.len(), 1);
    assert_eq!(values["retain"][0].value, Literal::Integer(1));
    let quotes: Vec<_> = values["retain"][0]
        .evidence
        .iter()
        .map(|span| &source[(*span).clone()])
        .collect();
    assert_eq!(
        quotes,
        [
            "retain=1",
            "An operator can enable this option. If this key is used, the value is always ‘1’."
        ]
    );
    assert!(catalogue.fixed_values(other).is_empty());
    use crate::workflows::message_semantics::ValueType;
    assert!(!represents_fixed_value(
        &ValueType::LogicalInteger {},
        &values["retain"][0].value
    ));
    assert!(represents_fixed_value(
        &ValueType::IntegerEnumeration {
            values: BTreeSet::from([1])
        },
        &values["retain"][0].value
    ));
}

#[test]
fn an_explicit_ordinal_default_is_an_obligation_independent_of_the_parameter_list() {
    let source = "# Sampling
<table>
<tr><td rowspan=\"2\">SCAN</td><td>Two epoch times and a reporting rate</td><td>3</td><td>float1 start, float2 end, int rate in Hertz</td></tr>
<tr><td>Set the third parameter to request reports. Default rate is zero if not present.</td></tr>
</table>";
    let (graph, _) = graph(source, &["SCAN"]);
    let index = message_projection::project(&graph);
    let entity = index.keys().next().unwrap();
    let catalogue = Catalogue::from_graph(&graph);
    let default = catalogue.positional_defaults(&index[entity]);
    assert_eq!(default.len(), 1);
    assert_eq!(default[&2][0].value, Literal::Integer(0));
    assert_eq!(default[&2][0].evidence.len(), 3);
}

#[test]
fn a_named_time_unit_survives_without_a_typed_field_or_payload() {
    use crate::workflows::message_semantics::{Fact, Finding};
    let source = format!(
        "# Sampling\n<table>\n\
         <tr><th>Operation</th><th>Meaning</th><th>Count</th><th>Fields</th></tr>\n\
         <tr><td rowspan=\"4\">SAMPLE</td><td>Report one measurement</td><td rowspan=\"2\">1 (minimum)</td><td rowspan=\"2\">int count</td></tr>\
         <tr><td>The count is always present.</td></tr>\
         <tr><td>(Optional key-value format parameters)</td><td></td><td>(optional)</td></tr>\
         <tr><td>Gate Time (gateTime)Time in milliseconds since the Mission epoch.</td><td></td><td>gateTime=</td></tr>\
         <tr><td>STAMP</td><td>Report a sample</td><td>2</td><td>int count; decimal tick (Mission milliseconds) tick in milliseconds since the Mission epoch.</td></tr>\
         <tr><td>CONFLICT</td><td>Report another sample</td><td>2</td><td>decimal tick (Old seconds) tick in seconds since the Old epoch. decimal tick (New seconds) tick in seconds since the New epoch.</td></tr>\
         <tr><td rowspan=\"2\">PERIOD</td><td>Sampling interval (cadence)</td><td></td><td>cadence=</td></tr>\
         <tr><td>Interval (in milliseconds) between samples. If this parameter is omitted, the sampler responds once.</td><td></td><td></td></tr>\
         <tr><td rowspan=\"2\">FOREIGN</td><td>Sampling interval (cadence)</td><td></td><td>cadence=</td></tr>\
         <tr><td>Duration (in seconds) between samples. If this parameter is omitted, the sampler responds once.</td><td></td><td></td></tr>\
         <tr><td rowspan=\"2\">ILLUSTRATION</td><td>Example: Sampling interval (cadence)</td><td></td><td>cadence=</td></tr>\
         <tr><td>Interval (in milliseconds) between samples.</td><td></td><td></td></tr>\
         <tr><td>OTHER</td><td>Example: Gate Time (gateTime)Time in seconds.</td><td>{}</td><td>gateTime=</td></tr>\
         <tr><td rowspan=\"2\">MIXED</td><td>Gate Time (gateTime)Time in milliseconds.</td><td></td><td>gateTime=</td></tr>\
         <tr><td>Gate Time (gateTime)Time in seconds.</td><td></td><td>gateTime=</td></tr>\n</table>",
        "Unrelated description. ".repeat(155)
    );
    let (graph, _) = graph(
        &source,
        &[
            "SAMPLE",
            "OTHER",
            "MIXED",
            "STAMP",
            "CONFLICT",
            "PERIOD",
            "FOREIGN",
            "ILLUSTRATION",
        ],
    );
    let index = message_projection::project(&graph);
    let start = source.find("SAMPLE").unwrap();
    let entity = format!("entity:{start}");
    let ir = SemanticIr {
        position_reviews: None,
        document: Document {
            name: "test.md".into(),
            source_fingerprint: String::new(),
            source_bytes: source.len(),
        },
        schema_version: FORMALIZED_MESSAGE_SCHEMA_VERSION,
        graph,
        message_index: Some(index),
        message_semantics: BTreeMap::new(),
    };
    let catalogue = Catalogue::from_graph(&ir.graph);
    let records_for = |entity: &str| {
        let subject = message_formalization::subject(entity);
        let prior = BTreeMap::from([(
            format!("{subject}:operative"),
            Record {
                evidence: BTreeSet::new(),
                requires: BTreeSet::new(),
                finding: Finding::ModelSupported {
                    fact: Fact::OperativeDefinition {
                        message: subject.clone(),
                    },
                },
            },
        )]);
        catalogue.named_source_records(
            &ir.message_index.as_ref().unwrap()[entity],
            &subject,
            &prior,
        )
    };
    let records = records_for(&entity);
    let subject = message_formalization::subject(&entity);
    let record = &records[&format!("{subject}:source_named_unit:gateTime")];
    assert_eq!(records.len(), 1);
    assert_eq!(
        record.finding,
        Finding::Structural {
            fact: Fact::DocumentedFieldUnit {
                message: subject,
                label: "gateTime".into(),
                unit: "milliseconds since the Mission epoch".into(),
            }
        }
    );
    let evidence = |text: &str| {
        let start = source.find(text).unwrap();
        format!("evidence:{start}:{}", start + text.len())
    };
    assert_eq!(
        record.evidence,
        BTreeSet::from([
            evidence("Gate Time (gateTime)Time in milliseconds since the Mission epoch."),
            evidence("gateTime="),
        ])
    );
    let stamp = format!("entity:{}", source.find("STAMP").unwrap());
    let owner = message_formalization::subject(&stamp);
    let observed = records_for(&stamp);
    let record = &observed[&format!("{owner}:source_field_unit:tick")];
    assert!(
        matches!(&record.finding, Finding::Structural { fact: Fact::DocumentedFieldUnit{message,label,unit} }
        if message==&owner && label=="tick" && unit=="milliseconds since the Mission epoch")
    );
    assert!(record.evidence.contains(&evidence("int count; decimal tick (Mission milliseconds) tick in milliseconds since the Mission epoch.")));
    assert_eq!(observed.len(), 1);
    let period = format!("entity:{}", source.find("PERIOD").unwrap());
    let owner = message_formalization::subject(&period);
    let measured = records_for(&period);
    let record = &measured[&format!("{owner}:source_named_unit:cadence")];
    assert!(
        matches!(&record.finding, Finding::Structural { fact: Fact::DocumentedFieldUnit{message,label,unit} }
        if message==&owner && label=="cadence" && unit=="milliseconds")
    );
    assert_eq!(record.evidence.len(), 3);
    assert!(
        record
            .evidence
            .contains(&evidence("Sampling interval (cadence)"))
    );
    for modified in [
        "Interval (in minutes) between samples when the clock is stable.",
        "Interval (in seconds) between samples. Accelerated mode uses milliseconds.",
        "Interval (in seconds) between samples. This scale is historical.",
        "Interval (in seconds) between samples only while enabled.",
        "Interval (in seconds) between samples or in hours.",
        "Example: Interval (in seconds) between samples.",
    ] {
        assert!(message_payload_quality::continued_time_unit(modified).is_none());
    }
    for label in ["OTHER", "MIXED", "CONFLICT", "FOREIGN", "ILLUSTRATION"] {
        assert!(records_for(&format!("entity:{}", source.find(label).unwrap())).is_empty());
    }
}

#[test]
fn the_focused_parameter_request_excludes_adjacent_declarations_and_preserves_cell_ids() {
    use crate::workflows::message_semantics::{Fact, Finding};
    let source = "# Operations
<table>
<tr><td>READ</td><td>Delay before reporting (gateTime)</td><td>int active_channel_indexgateTime=&lt;int seconds&gt;</td></tr>
<tr><td>WAIT</td><td>Delay before reporting (gateTime)</td><td>int flagsint active_channel_countint active_channel_indexgateTime=&lt;int seconds&gt;</td></tr>
<tr><td>WRITE</td><td>A setting for the output</td><td>alien=&lt;integer&gt;</td></tr>
</table>";
    let (graph, _) = graph(source, &["READ", "WAIT", "WRITE"]);
    let index = message_projection::project(&graph);
    let entity = format!("entity:{}", source.find("READ").unwrap());
    let subject = message_formalization::subject(&entity);
    let start = source.find("READ").unwrap();
    let operative = Record {
        evidence: BTreeSet::from([format!("evidence:{start}:{}", start + "READ".len())]),
        requires: BTreeSet::new(),
        finding: Finding::ModelSupported {
            fact: Fact::OperativeDefinition {
                message: subject.clone(),
            },
        },
    };
    let ir = SemanticIr {
        position_reviews: None,
        document: Document {
            name: "test.md".into(),
            source_fingerprint: String::new(),
            source_bytes: source.len(),
        },
        schema_version: FORMALIZED_MESSAGE_SCHEMA_VERSION,
        graph,
        message_index: Some(index),
        message_semantics: BTreeMap::new(),
    };
    let offer = message_formalization::Offer::new(&ir, &entity, source).unwrap();
    let prior = message_formalization::Review {
        position_reviews: Vec::new(),
        records: BTreeMap::from([(format!("{subject}:operative"), operative)]),
        fingerprint: offer.fingerprint(),
    };
    let (selected, context) = offer.named_field_context(&prior, "gateTime").unwrap();
    assert!(context.contains("int active_channel_indexgateTime=&lt;int seconds&gt;"));
    assert!(context.contains("Delay before reporting (gateTime)"));
    assert!(!context.contains("alien"));
    assert!(selected.contains(&format!("evidence:{start}:{}", start + "READ".len())));
    let catalogue = Catalogue::from_graph(&ir.graph);
    let wait = format!("entity:{}", source.find("WAIT").unwrap());
    let wait = &ir.message_index.as_ref().unwrap()[&wait];
    assert_eq!(catalogue.named_slots(wait), BTreeSet::from(["gateTime"]));
    let witnesses = catalogue.named_witnesses(wait);
    let mut proof = witnesses["gateTime"]
        .iter()
        .map(|witness| format!("evidence:{}:{}", witness.start, witness.end))
        .collect::<BTreeSet<_>>();
    assert_eq!(proof.len(), 2);
    assert!(catalogue.supports_named_binding(wait, "gateTime", &proof));
    proof.pop_last();
    assert!(!catalogue.supports_named_binding(wait, "gateTime", &proof));
}

#[test]
fn a_named_omission_default_is_bound_to_the_exact_owned_definition() {
    let source = "# Operations
<table>
<tr><td rowspan=\"2\">SET</td><td>Set the destination</td></tr>
<tr><td>Output Device (deviceId)If the caller has multiple devices, it may specify the target. If the device is not specified, it is assumed to be ‘1’.</td><td>deviceId=</td></tr>
<tr><td>OTHER</td><td>Unrelated note. A prior configuration assumes zero.</td><td>deviceId=</td></tr>
</table>";
    let (graph, _) = graph(source, &["SET", "OTHER"]);
    let index = message_projection::project(&graph);
    let catalogue = Catalogue::from_graph(&graph);
    let set = &index[&format!("entity:{}", source.find("SET").unwrap())];
    let other = &index[&format!("entity:{}", source.find("OTHER").unwrap())];
    let values = catalogue.named_defaults(set);
    assert_eq!(values.len(), 1);
    assert_eq!(values["deviceId"][0].value, Literal::Integer(1));
    assert_eq!(values["deviceId"][0].evidence.len(), 2);
    assert!(catalogue.named_defaults(other).is_empty());
}

#[test]
fn an_immediate_response_clause_binds_case_sensitive_operative_endpoints_without_a_codec() {
    use crate::workflows::message_semantics::{Fact, Finding, Relation};
    let source = "# Operations
<table>
<tr><td>Run</td><td>The receiver responds immediately to each ‘Run’ command with a single ‘run’ response.</td></tr>
<tr><td>run</td><td>Result for the current operation.</td></tr>
<tr><td>RUN</td><td>The receiver never responds immediately to each ‘RUN’ command with a single ‘run’ response.</td></tr>
<tr><td>Setup</td><td>Configure the channels.</td></tr>
<tr><td>Apply</td><td>These values should match the number of input and output channels configured in ‘Setup’. When the sender issues a ‘Apply’, the receiver immediately responds with a ‘apply’.</td></tr>
<tr><td>apply</td><td>Apply result.</td></tr>
<tr><td>Print</td><td>In this example, the values should match the number of channels configured in ‘Setup’.</td></tr>
<tr><td rowspan=\"3\">Track</td><td>The monitor will report back with information in the ‘track’ message. If no sampling interval (reportInterval) is specified, the monitor will report back only once.</td><td></td></tr>
<tr><td>Sampling interval (reportInterval)</td><td>reportInterval=&lt;integer&gt;</td></tr>
<tr><td>Interval (in minutes) between samples. These readings are reported by the monitor with the ‘track’ message. If this parameter is omitted, the monitor will respond only once.</td><td></td></tr>
<tr><td>track</td><td>Values use precision 0.25.The reporting interval of this message from Receiver is configured with the ‘reportInterval’ parameter of the ‘Track’ command.</td></tr>
<tr><td>Copy</td><td>Example: This is a sample.The reporting interval of this message is configured with the ‘reportInterval’ parameter of the ‘Track’ command.</td></tr>
<tr><td>Other</td><td>The reporting interval of this message is configured with the ‘reportinterval’ parameter of the ‘Track’ command.</td></tr>
</table>
# Examples
<table><tr><td>run</td><td>Illustrative duplicate.</td></tr></table>";
    let derive = |source: &str| {
        let (graph, _) = graph(
            source,
            &[
                "Run", "run", "RUN", "Setup", "Apply", "apply", "Print", "Track", "track", "Copy",
                "Other",
            ],
        );
        let index = message_projection::project(&graph);
        let mut ir = SemanticIr {
            position_reviews: None,
            document: Document {
                name: "test.md".into(),
                source_fingerprint: String::new(),
                source_bytes: source.len(),
            },
            schema_version: FORMALIZED_MESSAGE_SCHEMA_VERSION,
            graph,
            message_index: Some(index),
            message_semantics: BTreeMap::new(),
        };
        for (entity, message) in ir.message_index.iter().flatten() {
            let subject = message_formalization::subject(entity);
            let evidence = ir
                .graph
                .nodes
                .iter()
                .find_map(|node| match &node.data {
                    NodeData::Declaration { alternatives, .. }
                        if message.declarations.contains(&node.id) =>
                    {
                        Some(alternatives[0].declaration_evidence.clone())
                    }
                    _ => None,
                })
                .unwrap();
            ir.message_semantics.insert(
                format!("{subject}:operative"),
                Record {
                    evidence: BTreeSet::from([evidence]),
                    requires: BTreeSet::new(),
                    finding: Finding::ModelSupported {
                        fact: Fact::OperativeDefinition { message: subject },
                    },
                },
            );
        }
        message_wire::source_relationships(&ir)
    };
    let findings = derive(source);
    assert_eq!(findings.len(), 5);
    let request =
        message_formalization::subject(&format!("entity:{}", source.find("Run</td>").unwrap()));
    let response =
        message_formalization::subject(&format!("entity:{}", source.find("run</td>").unwrap()));
    let assert_finding = |finding| {
        let record = findings
            .values()
            .find(|record| record.finding == finding)
            .unwrap();
        assert_eq!(record.evidence.len(), 3);
    };
    assert_finding(Finding::Structural {
        fact: Fact::Relationship {
            from: response,
            to: request,
            relation: Relation::RespondsImmediatelyTo,
        },
    });
    let subject =
        |name| message_formalization::subject(&format!("entity:{}", source.find(name).unwrap()));
    assert_finding(Finding::Structural {
        fact: Fact::Relationship {
            from: subject("Apply</td>"),
            to: subject("Setup</td>"),
            relation: Relation::UsesConfigurationOf,
        },
    });
    assert_finding(Finding::Structural {
        fact: Fact::Relationship {
            from: subject("apply</td>"),
            to: subject("Apply</td>"),
            relation: Relation::RespondsImmediatelyTo,
        },
    });
    let found = findings
        .values()
        .find(|record| {
            record.finding
                == Finding::Structural {
                    fact: Fact::Relationship {
                        from: subject("Track</td>"),
                        to: subject("track</td>"),
                        relation: Relation::ControlsPeriodOf,
                    },
                }
        })
        .unwrap();
    let evidence = |text: &str| {
        let start = source.find(text).unwrap();
        format!("evidence:{start}:{}", start + text.len())
    };
    assert_eq!(found.evidence.len(), 4);
    assert!(
        found
            .evidence
            .contains(&evidence("reportInterval=&lt;integer&gt;"))
    );
    assert!(found.evidence.contains(&evidence("Values use precision 0.25.The reporting interval of this message from Receiver is configured with the ‘reportInterval’ parameter of the ‘Track’ command.")));
    assert_eq!(found.requires.len(), 4);
    let response = &findings[&format!(
        "{}:single_response_on_omission:reportInterval:{}",
        subject("Track</td>"),
        subject("track</td>").trim_start_matches("message_semantic:")
    )];
    let fact = serde_json::to_value(&response.finding).unwrap();
    assert_eq!(
        fact["fact"],
        serde_json::json!({"kind":"single_response_on_omission",
        "request":subject("Track</td>"), "key":"reportInterval", "response":subject("track</td>")})
    );
    assert!(response.evidence.contains(&evidence("Interval (in minutes) between samples. These readings are reported by the monitor with the ‘track’ message. If this parameter is omitted, the monitor will respond only once.")));
    assert!(found.evidence.is_subset(&response.evidence));
    for changed in [
        source.replace("with the ‘track’ message.", "with the ‘Track’ message."),
        source.replace(
            "The monitor will report back",
            "When sampling is active, the following rules apply. The monitor will report back",
        ),
        source.replace(
            "the monitor will respond only once.",
            "the monitor will respond twice.",
        ),
        source.replace(
            "(reportInterval) is specified,",
            "(reportinterval) is specified,",
        ),
        source.replace(
            "These readings are reported by the monitor",
            "These readings are reported by the relay",
        ),
        source.replace(
            "Interval (in minutes) between samples.",
            "Unrelated quantity.",
        ),
        source.replace(
            "The monitor will report back with information",
            "Example: The monitor will report back with information",
        ),
    ] {
        let rejected = derive(&changed);
        assert!(
            rejected
                .keys()
                .all(|id| !id.contains(":single_response_on_omission:"))
        );
        assert!(
            rejected
                .keys()
                .any(|id| id.contains(":relationship:controls_period_of:"))
        );
    }
}

#[test]
fn opposing_original_omission_defaults_publish_a_conflict_with_both_witnesses() {
    use crate::workflows::message_semantics::{Fact, Finding};
    let source = "# Operations
<table>
<tr><td rowspan=\"2\">SET</td><td>gain=&lt;integer&gt;</td><td>gain defaults to 2.</td></tr>
<tr><td>gain defaults to 3.</td></tr>
</table>";
    let (graph, _) = graph(source, &["SET"]);
    let index = message_projection::project(&graph);
    let entity = index.keys().next().unwrap().clone();
    let subject = message_formalization::subject(&entity);
    let make = |fact| Record {
        evidence: BTreeSet::new(),
        requires: BTreeSet::new(),
        finding: Finding::ModelSupported { fact },
    };
    let ir = SemanticIr {
        position_reviews: None,
        document: Document {
            name: "test.md".into(),
            source_fingerprint: String::new(),
            source_bytes: source.len(),
        },
        schema_version: FORMALIZED_MESSAGE_SCHEMA_VERSION,
        graph,
        message_index: Some(index),
        message_semantics: BTreeMap::from([
            (
                format!("{subject}:operative"),
                make(Fact::OperativeDefinition {
                    message: subject.clone(),
                }),
            ),
            (
                format!("{subject}:payload_contract"),
                make(Fact::PayloadContract {
                    message: subject.clone(),
                    parameters: BTreeSet::new(),
                    cardinality: format!("{subject}:cardinality"),
                }),
            ),
        ]),
    };
    let catalogue = Catalogue::from_graph(&ir.graph);
    let issue = catalogue
        .payload_issue(&ir, &entity, &ir.message_index.as_ref().unwrap()[&entity])
        .unwrap();
    assert!(matches!(issue.finding, Finding::Conflicting { .. }));
    let evidence: BTreeSet<_> = ir
        .graph
        .nodes
        .iter()
        .filter_map(|node| match &node.data {
            NodeData::Evidence { quote, .. } if issue.evidence.contains(&node.id) => {
                Some(quote.as_str())
            }
            _ => None,
        })
        .collect();
    assert!(evidence.contains("gain defaults to 2."));
    assert!(evidence.contains("gain defaults to 3."));
}

#[test]
fn an_optional_unnamed_slot_survives_recovery_of_an_adjacent_named_key() {
    use crate::workflows::message_semantics::{Binding, Fact, Finding, Presence, ValueType};
    let source = "# Operations
<table>
<tr><td rowspan=\"3\">PROBE</td><td>Run the measurement</td><td>0(minimum)</td><td></td></tr>
<tr><td>Optional sensor_number selects the device.</td><td></td><td>(optional) int sensor number</td></tr>
<tr><td>Optional probe profile</td><td></td><td>profile=&lt;text&gt;</td></tr>
</table>";
    let (graph, _) = graph(source, &["PROBE"]);
    let index = message_projection::project(&graph);
    let entity = index.keys().next().unwrap();
    let subject = message_formalization::subject(entity);
    let named_id = format!("{subject}:profile");
    let position_id = format!("{subject}:position");
    let make = |fact| Record {
        evidence: BTreeSet::new(),
        requires: BTreeSet::new(),
        finding: Finding::ModelSupported { fact },
    };
    let prepare = |parameters| {
        make(Fact::PayloadContract {
            message: subject.clone(),
            parameters,
            cardinality: format!("{subject}:cardinality"),
        })
    };
    let mut records = BTreeMap::from([
        (
            format!("{subject}:payload_contract"),
            prepare(BTreeSet::from([named_id.clone()])),
        ),
        (
            named_id.clone(),
            make(Fact::Parameter {
                message: subject.clone(),
                binding: Binding::Key {
                    name: "profile".into(),
                    separator: "=".into(),
                },
                value: ValueType::LogicalText {},
                presence: Presence::Optional {},
                unit: None,
                default: None,
            }),
        ),
    ]);
    let catalogue = Catalogue::from_graph(&graph);
    let entry = &index[entity];
    assert_eq!(
        catalogue.uncovered_optional_positions(entry, &records, &subject),
        BTreeSet::from(["optional unnamed int position".to_owned()])
    );
    let mut positional = make(Fact::Parameter {
        message: subject.clone(),
        binding: Binding::Position { index: 0 },
        value: ValueType::LogicalInteger {},
        presence: Presence::Optional {},
        unit: None,
        default: None,
    });
    let evidence = graph
        .nodes
        .iter()
        .find(|node| {
            matches!(&node.data,
                NodeData::Evidence { quote, .. } if quote == "(optional) int sensor number"
            )
        })
        .unwrap();
    positional.evidence.insert(evidence.id.clone());
    records.insert(position_id.clone(), positional);
    assert!(
        !catalogue
            .uncovered_optional_positions(entry, &records, &subject)
            .is_empty()
    );
    records.insert(
        format!("{subject}:payload_contract"),
        prepare(BTreeSet::from([named_id, position_id])),
    );
    assert!(
        catalogue
            .uncovered_optional_positions(entry, &records, &subject)
            .is_empty()
    );
}

#[test]
fn an_extracted_selector_needs_an_independently_reviewed_peer_in_its_exact_column() {
    let source = "# Replies\n<table><tr><th>Message type</th><th>Meaning</th></tr><tr><td>Run</td><td>Start work</td></tr><tr><td>Stop</td><td>End work</td></tr></table>";
    let (mut graph, ids) = graph(source, &["Run", "Stop"]);
    let start = source.find("Run</td>").unwrap();
    let name = start..start + 3;
    assert!(
        Catalogue::from_graph(&graph)
            .catalogue_peer(&ids[0], "Run", &name)
            .is_none()
    );
    let peer = graph
        .nodes
        .iter_mut()
        .find(|node| node.id == ids[1])
        .unwrap();
    let NodeData::Declaration { alternatives, .. } = &mut peer.data else {
        unreachable!()
    };
    alternatives[0].origin = DeclarationOrigin::ReviewedOriginalCatalogue;
    let proof = alternatives[0].name_evidence.clone();
    let catalogue = Catalogue::from_graph(&graph);
    assert_eq!(
        catalogue.catalogue_peer(&ids[0], "Run", &name),
        Some(proof.as_str())
    );
    assert!(catalogue.catalogue_peer(&ids[0], "run", &name).is_none());
    assert!(
        catalogue
            .catalogue_peer(&ids[0], "Run", &(name.start..name.end - 1))
            .is_none()
    );
}

#[test]
fn same_cell_adverse_finding_requires_owned_definition_peer_and_shared_grammar() {
    use message_identifier::{IdentifierAssessment, IdentifierIssue, SourceRole};
    let row = include_str!("fixtures/disputed-selector/row.html");
    let grammar = "The first field is a message type, a single alphabetic character.";
    let source = format!(
        "# Syntax\n\n{grammar}\n\nTable 1-3. Message Types, Sender (Control)\n\n<table><tr><td>Type</td><td>Description</td><td>No. of Parameter(s)</td><td>Name of the Parameters</td></tr>{row}<tr><td>K</td><td>Control the link</td><td>1</td><td>int count</td></tr></table>"
    );
    let (mut graph, ids) = graph(&source, &["E", "K"]);
    let start = source.find(row).unwrap();
    let evidence_id = |span: &Range<usize>| format!("evidence:{}:{}", span.start, span.end);
    let row_id = evidence_id(&(start..start + row.len()));
    let name = evidence_id(&(start + 8..start + 9));
    for n in &mut graph.nodes {
        if let NodeData::Declaration { alternatives, .. } = &mut n.data {
            if n.id == ids[0] {
                alternatives[0].declaration_evidence = row_id.clone();
            }
            if n.id == ids[1] {
                alternatives[0].origin = DeclarationOrigin::ReviewedOriginalCatalogue;
            }
        }
    }
    let trace = |raw: &str| {
        serde_json::from_str::<serde_json::Value>(raw).unwrap()["choices"][0]["message"]["content"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert!(
        trace(include_str!(
            "fixtures/disputed-selector/accepted-wire-reply.json"
        ))
        .contains("current_definition")
    );
    let adverse = trace(include_str!(
        "fixtures/disputed-selector/adverse-authority-reply.json"
    ));
    let role: SourceRole = serde_json::from_value(serde_json::json!(adverse)).unwrap();
    let mut messages = message_projection::project(&graph);
    let entity = format!("entity:{}", start + 8);
    messages.get_mut(&entity).unwrap().wire_discriminator =
        Some(IdentifierAssessment::Unresolved {
            issue: IdentifierIssue::SourceAuthority {
                role,
                evidence: Some(name),
            },
        });
    let pos = source.find(grammar).unwrap();
    let proof = evidence_id(&(pos..pos + grammar.len()));
    if !graph.nodes.iter().any(|node| node.id == proof) {
        graph.nodes.push(Node {
            id: proof.clone(),
            data: NodeData::Evidence {
                span: pos..pos + grammar.len(),
                quote: grammar.into(),
            },
        });
    }
    let record:Record=serde_json::from_value(serde_json::json!({"evidence":[proof],"requires":["message_semantic:document_framing"],"finding":{"status":"model_supported","fact":{"kind":"text_wire_syntax","framing":"message_semantic:document_framing","integer":"signed_decimal","tail":"ignore","short":"continue_without_value","layout":"selector_then_delimited_fields","comment":"no_comment"}}})).unwrap();
    let mut ir = SemanticIr {
        position_reviews: None,
        schema_version: 1,
        document: Document {
            name: "source".into(),
            source_fingerprint: extraction_fingerprint(&source, &[]),
            source_bytes: source.len(),
        },
        graph,
        message_index: Some(messages),
        message_semantics: BTreeMap::from([(message_wire::SYNTAX_RECORD.into(), record)]),
    };
    let dispute = |ir: &SemanticIr| {
        let msg = &ir.message_index.as_ref().unwrap()[&entity];
        msg.identifier_offer(&ir.graph, &source)
            .unwrap()
            .disputed_catalogue_cell(ir, &source, msg)
    };
    assert!(
        ir.graph.nodes.iter().any(|n| n.id == proof),
        "grammar fragment"
    );
    assert!(
        ir.graph.nodes.iter().any(|n| n.id == row_id),
        "row fragment"
    );
    assert!(
        Catalogue::from_graph(&ir.graph)
            .catalogue_peer(&ids[0], "E", &(start + 8..start + 9))
            .is_some(),
        "peer"
    );
    assert!(
        message_identifier::catalogue_text_role_evidence(
            &ir.graph,
            &BTreeSet::from([row_id.as_str()]),
            "E",
            "message type",
            true
        )
        .is_some(),
        "header"
    );
    let (context, review) = dispute(&ir).unwrap();
    assert!(context.contains("Expected power"));
    assert!(context.contains("example"));
    assert!(
        matches!(review.assessment,IdentifierAssessment::ModelSupported{value:Literal::Text(ref token),..} if token=="E")
    );
    ir.message_semantics.clear();
    assert!(dispute(&ir).is_none());
}

#[test]
fn an_open_vendor_key_namespace_cannot_be_covered_by_a_finite_response_list() {
    let row = include_str!("fixtures/unsupported-extension/row.html");
    let source = format!(
        "# Messages\n<table><tr><th>Type</th><th>Description</th><th>Count</th><th>Fields</th></tr>{row}</table>"
    );
    let (graph, _) = graph(&source, &["y"]);
    let messages = message_projection::project(&graph);
    let entry = messages.values().next().unwrap();
    let catalogue = Catalogue::from_graph(&graph);
    let slots = catalogue.named_witnesses(entry);
    assert!(!slots.contains_key("StringreplyTo"));
    assert!(
        slots["replyTo"]
            .iter()
            .any(|span| source[(*span).clone()].starts_with("StringreplyTo="))
    );
    assert!(
        slots["replyTo"]
            .iter()
            .any(|span| source[(*span).clone()].contains("replyTo is the response"))
    );
    let gaps = catalogue.contract_gaps(&BTreeMap::new(), "message", entry);
    assert_eq!(gaps.open_key_extensions.len(), 1);
    let namespace = "In addition to the keys defined above, vendor specific keys may be defined, following this syntax:&lt;vendorname&gt;:The vendor-defined key may be any valid data type (int, float, string, char, binary).";
    assert!(admits_vendor_defined_keys(namespace));
    assert!(admits_vendor_defined_keys(
        namespace.split_once("&lt;").unwrap().0
    ));
    for insufficient in [
        namespace.replace("may be defined", "may not be defined"),
        namespace.replace("may be defined", "may be defined only in examples"),
        format!("Example: {namespace}"),
    ] {
        assert!(!admits_vendor_defined_keys(&insufficient));
    }
    let denied = "Vendor-defined keys may not be supplied, even with a vendor prefix.";
    assert!(!admits_vendor_defined_keys(denied));
    assert!(!admits_vendor_defined_keys(
        "Example: Vendor-specific commands may be used with a vendor prefix."
    ));
    let answer: serde_json::Value = serde_json::from_str(include_str!(
        "fixtures/unsupported-extension/named-reply.json"
    ))
    .unwrap();
    assert!(
        answer["choices"][0]["message"]["content"]
            .as_str()
            .unwrap()
            .contains("getConfigA")
    );
    assert!(!row.contains("getConfigA"));
}

#[test]
fn matching_presence_boundaries_must_cover_the_same_keys_in_both_source_columns() {
    let row = include_str!("fixtures/rejected-named/state-row.html");
    let source = format!(
        "# Messages\n<table><tr><th>Type</th><th>Description</th><th>Count</th><th>Fields</th></tr>{row}</table>"
    );
    let (graph, _) = graph(&source, &["M"]);
    let messages = message_projection::project(&graph);
    let entry = messages.values().next().unwrap();
    let catalogue = Catalogue::from_graph(&graph);
    let primary = BTreeSet::from(["txMuteState".to_string()]);
    let optional = BTreeSet::from(["muteTime".to_string()]);
    let split = catalogue
        .partition_witnesses(entry, &primary, &optional)
        .unwrap();
    for kind in ["wire_list", "descriptions"] {
        let spans = split[kind]["cell"].as_array().unwrap();
        let range = spans[0].as_u64().unwrap() as usize..spans[1].as_u64().unwrap() as usize;
        assert_eq!(
            &source[range],
            ["before", "marker", "after"]
                .map(|k| split[kind][k].as_str().unwrap())
                .concat()
        );
    }
    assert!(
        catalogue
            .partition_witnesses(entry, &optional, &primary)
            .is_none()
    );
    assert!(
        catalogue
            .partition_witnesses(entry, &BTreeSet::from(["unknown".into()]), &optional)
            .is_none()
    );
}

#[test]
fn a_named_epoch_unit_requires_matching_original_description_and_operand() {
    let meaning = "Begin observation. Observation Time (tick)Time, in milliseconds since the Mission epoch, at which it starts.";
    let definition =
        "mode=where1 (enabled)or0 (disabled)(optional)tick=&lt;float Mission milliseconds&gt;";
    for (meaning, definition, expected) in [
        (
            meaning,
            definition,
            Some("milliseconds since the Mission epoch"),
        ),
        (meaning, "tick=&lt;float Mission seconds&gt;", None),
        (meaning, "Tick=&lt;float Mission milliseconds&gt;", None),
        (meaning, "tick=&lt;float Other milliseconds&gt;", None),
        (
            meaning,
            "Example: tick=&lt;float Mission milliseconds&gt;",
            None,
        ),
        (
            "Observation Time (tick)Time, in milliseconds since the Mission epoch, at which it starts. In calibration mode the time is in seconds.",
            definition,
            None,
        ),
        (
            "Example: Observation Time (tick)Time, in milliseconds since the Mission epoch, at which it starts.",
            definition,
            None,
        ),
        (
            "Observation Time (other)Time, in milliseconds since the Mission epoch, at which it starts.",
            definition,
            None,
        ),
    ] {
        let source = format!(
            "# Operations\n<table><tr><th>Operation</th><th>Description</th><th>Fields</th></tr><tr><td>OBSERVE</td><td>{meaning}</td><td>{definition}</td></tr></table>"
        );
        let (graph, _) = graph(&source, &["OBSERVE"]);
        let messages = message_projection::project(&graph);
        let message = messages.values().next().unwrap();
        let catalogue = Catalogue::from_graph(&graph);
        let unit = catalogue.named_epoch_unit(message, "tick");
        assert_eq!(unit.as_ref().map(|(unit, _)| *unit), expected);
        if let Some((_, evidence)) = unit {
            let evidence = graph
                .nodes
                .iter()
                .filter_map(|node| match &node.data {
                    NodeData::Evidence { quote, .. } if evidence.contains(&node.id) => {
                        Some(quote.as_str())
                    }
                    _ => None,
                })
                .collect::<BTreeSet<_>>();
            assert_eq!(evidence, [meaning, definition].into());
        }
    }
}

#[test]
fn disputed_row_comparison_includes_an_allocated_peer_and_a_wholly_reserved_row() {
    let source = format!(
        "# Messages\nTable 1-3. Message Types, Sender (Control)\n\n<table><tr><th>Type</th><th>Description</th><th>Count</th><th>Fields</th></tr><tr><td>D</td><td>Reserved</td><td></td><td></td></tr>{}<tr><td>K</td><td>Configure a parameter</td><td>1</td><td>int count</td></tr></table>",
        include_str!("fixtures/disputed-selector/row.html")
    );
    let (mut graph, ids) = graph(&source, &["D", "E", "K"]);
    let messages = message_projection::project(&graph);
    let entity = format!("entity:{}", source.find(">E</td>").unwrap() + 1);
    let message = &messages[&entity];
    assert!(
        Catalogue::from_graph(&graph)
            .allocation_comparison(message, &source)
            .is_none()
    );
    let peer = graph.nodes.iter_mut().find(|n| n.id == ids[2]).unwrap();
    let NodeData::Declaration { alternatives, .. } = &mut peer.data else {
        unreachable!()
    };
    alternatives[0].origin = DeclarationOrigin::ReviewedOriginalCatalogue;
    let (input, expected) = Catalogue::from_graph(&graph)
        .allocation_comparison(message, &source)
        .unwrap();
    let doc: serde_json::Value = serde_json::from_str(&input).unwrap();
    assert_eq!(doc["candidates"].as_array().unwrap().len(), 3);
    assert_eq!(expected, BTreeMap::from([(2, "E".into()), (3, "K".into())]));
    assert!(input.contains("Reserved"));
    assert!(!input.contains("prior_nonoperative_finding"));
}

#[test]
fn outgoing_alternatives_preserve_choices_and_require_each_literal_to_belong_to_the_message() {
    use crate::workflows::message_semantics::{Fact, Finding};
    for (clause, expected) in [
        ("Exactly one of Gain or gain must be present.", Some(true)),
        (
            "At least one of Gain or gain must be supplied.",
            Some(false),
        ),
        ("Exactly one of Gain or other must be present.", None),
        (
            "If enabled, exactly one of Gain or gain must be present.",
            None,
        ),
        (
            "Example: Exactly one of Gain or gain must be present.",
            None,
        ),
        ("Exactly one of Gain or Gain must be present.", None),
    ] {
        let source = format!(
            "# Transmission\n<table><tr><th>Command</th><th>Requirement</th><th>Fields</th></tr><tr><td rowspan=\"2\">READ</td><td>{clause}</td><td>Gain=&lt;integer&gt;</td></tr><tr><td>Second input</td><td>gain=&lt;integer&gt;</td></tr><tr><td>WRITE</td><td>Other operation</td><td>other=&lt;integer&gt;</td></tr></table>"
        );
        let (graph, _) = graph(&source, &["READ"]);
        let catalogue = Catalogue::from_graph(&graph);
        let index = message_projection::project(&graph);
        let (entity, message) = index.iter().next().unwrap();
        let subject = message_formalization::subject(entity);
        let operative = Record {
            evidence: BTreeSet::new(),
            requires: BTreeSet::new(),
            finding: Finding::ModelSupported {
                fact: Fact::OperativeDefinition {
                    message: subject.clone(),
                },
            },
        };
        let records = BTreeMap::from([(format!("{subject}:operative"), operative)]);
        let groups = catalogue.named_source_records(message, &subject, &records);
        let gaps = catalogue.contract_gaps(&records, &subject, message);
        assert_eq!(groups.len(), usize::from(expected.is_some()), "{clause}");
        assert_eq!(
            groups.keys().cloned().collect::<BTreeSet<_>>(),
            gaps.named_presence_groups
        );
        if let Some(exactly_one) = expected {
            let record = groups.values().next().unwrap();
            assert!(
                matches!(&record.finding,Finding::Structural{fact:Fact::NamedPresenceGroup{keys,exactly_one:e,..}} if e==&exactly_one && keys==&BTreeSet::from(["Gain".to_owned(),"gain".to_owned()]))
            );
            assert_eq!(record.evidence.len(), 3);
            let start = source.find(clause).unwrap();
            assert!(
                record
                    .evidence
                    .contains(&format!("evidence:{start}:{}", start + clause.len()))
            );
        }
    }
}

#[test]
fn a_converted_caption_inside_numbered_examples_does_not_declare_a_location_report() {
    let source = include_str!("fixtures/archived-authority/example-subsections.md");
    let (graph, _) = graph(source, &[]);
    let catalogue = Catalogue::from_graph(&graph);
    let at = source.find("location report every").unwrap();
    assert!(
        catalogue
            .example_sections
            .iter()
            .any(|span| span.contains(&at))
    );

    let changed = source.replace("2.8.2 Messages", "3 Current Messages");
    let (separate, _) = self::graph(&changed, &[]);
    assert!(
        !Catalogue::from_graph(&separate)
            .example_sections
            .iter()
            .any(|span| span.contains(&at))
    );
}

#[test]
fn original_epoch_and_default_witnesses_qualify_partial_fields_before_assembly() {
    use crate::workflows::message_semantics::{Binding, Fact, Finding, Presence, ValueType};
    let source = include_str!("fixtures/rejected-catalogue/sender-table.html");
    let (graph, _) = graph(source, &["c"]);
    let index = message_projection::project(&graph);
    let (entity, entry) = index.iter().next().unwrap();
    let subject = message_formalization::subject(entity);
    let catalogue = Catalogue::from_graph(&graph);
    let witness = catalogue.time_witness(entry).unwrap();
    assert_eq!(witness.count, 4);
    assert_eq!(
        witness.source_reference.as_deref(),
        Some("UTC or GPS epochal")
    );
    assert!(witness.unit.is_none());
    let fields = (0..5)
        .map(|pos| {
            let (value, unit) = if pos == 4 {
                (ValueType::LogicalInteger {}, "Hertz")
            } else {
                (ValueType::LogicalDecimal {}, "degrees")
            };
            (
                format!("{subject}:position{pos}"),
                Record {
                    requires: [subject.clone()].into(),
                    evidence: witness.evidence.clone(),
                    finding: Finding::ModelSupported {
                        fact: Fact::Parameter {
                            message: subject.clone(),
                            binding: Binding::Position { index: pos },
                            value,
                            unit: Some(unit.into()),
                            presence: Presence::Required {},
                            default: None,
                        },
                    },
                },
            )
        })
        .collect();
    let review = FormalizationReview {
        position_reviews: Vec::new(),
        fingerprint: "incomplete".into(),
        records: fields,
    };
    let conflict = catalogue
        .unit_conflict(entry, &review.records, &subject)
        .unwrap();
    let candidate = conflict.correction(&review).unwrap();
    assert!(
        catalogue
            .unit_conflict(entry, &candidate.records, &subject)
            .is_none()
    );
    assert!(
        catalogue
            .unit_conflict(entry, &review.records, &subject)
            .is_some()
    );
    assert_eq!(witness.records(&candidate.records, &subject).len(), 4);
    let defaults = catalogue.positional_defaults(entry);
    let obligation = &defaults[&4][0];
    assert_eq!(
        obligation.value,
        crate::workflows::message_semantics::Literal::Integer(0)
    );
    let evidence = obligation
        .evidence
        .iter()
        .map(|span| message_formalization::evidence_id(span))
        .collect();
    let (_, defaulted) = message_payload_quality::restore_positional_default(
        &candidate,
        &subject,
        4,
        &obligation.value,
        &evidence,
    )
    .unwrap();
    assert!(
        defaulted.records[&format!("{subject}:position4")]
            .evidence
            .is_superset(&evidence)
    );
    assert!(message_formalization::payload_parts(&defaulted.records).is_none());
}

#[test]
fn printed_meanings_require_the_same_closed_domain_and_matching_owned_cells() {
    use crate::workflows::message_semantics::{Binding, Fact, Finding, Presence, ValueType};
    let source = "# Settings\n<table><tr><th>Command</th><th>Description</th><th>Arguments</th></tr><tr><td>LEVEL</td><td>State (state) chooses an operating mode {0, 1}.</td><td>state=where0 (idle)or1 (running)</td></tr></table>\nExample: LEVEL state=running";
    let qualify = |source: &str| {
        let (graph, _) = graph(source, &["LEVEL"]);
        let index = message_projection::project(&graph);
        let (entity, entry) = index.iter().next().unwrap();
        let subject = message_formalization::subject(entity);
        let field = format!("{subject}:state");
        let fields = BTreeMap::from([(
            field.clone(),
            Record {
                requires: [subject.clone()].into(),
                evidence: BTreeSet::new(),
                finding: Finding::ModelSupported {
                    fact: Fact::Parameter {
                        message: subject.clone(),
                        binding: Binding::Key {
                            name: "state".into(),
                            separator: "=".into(),
                        },
                        value: ValueType::IntegerEnumeration {
                            values: [0, 1].into(),
                        },
                        presence: Presence::Required {},
                        unit: None,
                        default: None,
                    },
                },
            },
        )]);
        Catalogue::from_graph(&graph).enumeration_meanings(entry, &subject, &fields)
    };
    let records = qualify(source);
    let meaning = records.values().next().unwrap();
    assert_eq!(meaning.evidence.len(), 2);
    assert!(
        matches!(&meaning.finding,Finding::Structural{fact:Fact::EnumerationMeanings{labels,..}} if labels==&[("0".into(),"idle".into()),("1".into(),"running".into())].into())
    );
    assert!(qualify(&source.replace("{0, 1}", "{0, 2}")).is_empty());
    assert!(qualify(&source.replace("1 (running)", "0 (running)")).is_empty());
    assert!(qualify(&source.replace("State (state)", "State (State)")).is_empty());
    let conflict = source.replace(
        "<td>state=where",
        "<td>State (state) may have values {0, 7}.</td><td>state=where",
    );
    assert!(qualify(&conflict).is_empty());
    let other = source.replace(
        "chooses an operating mode",
        "is documented here. Rate (rate) uses values",
    );
    assert!(qualify(&other).is_empty());
}

#[test]
fn keyed_domain_lists_retain_case_disagreements_and_original_member_cells() {
    fn check(spelling: &str, member: &str, wire_rows: usize, expected: &[&str]) {
        use crate::workflows::message_semantics::{Fact, Finding};

        let source = format!(
            "# Telemetry\n<table><tr><th>Command</th><th>Description</th><th>Fields</th></tr><tr><td rowspan=\"2\">SYNC</td><td>Mode (mode) choices are,slow = reduced</td><td rowspan=\"{wire_rows}\">mode=where 'speed' may be,{{slow,{spelling}}}</td></tr><tr><td>{member} = accelerated</td></tr></table>"
        );
        let (graph, _) = graph(&source, &["SYNC"]);
        let index = message_projection::project(&graph);
        let catalogue = Catalogue::from_graph(&graph);
        let projection = index.values().next().unwrap();
        let domains = catalogue.described_key_domains(projection);
        if expected.is_empty() {
            assert!(domains.is_empty());
            return;
        }
        let entity = index.keys().next().unwrap();
        let subject = message_formalization::subject(entity);
        let id = format!("{subject}:operative");
        let operative = Record {
            requires: [subject.clone()].into(),
            evidence: BTreeSet::new(),
            finding: Finding::ModelSupported {
                fact: Fact::OperativeDefinition {
                    message: subject.clone(),
                },
            },
        };
        let facts = catalogue.named_source_records(projection, &subject, &[(id, operative)].into());
        let domain = format!("{subject}:source_named_domain:mode");
        let published = facts.get(&domain);
        let meanings = facts.get(&format!("{subject}:source_named_meanings:mode"));
        if spelling == member {
            let record = published.expect("a consistent domain survives an incomplete payload");
            assert!(matches!(&record.finding, Finding::Structural {
                    fact: Fact::NamedValueDomain { key, values,.. } } if key=="mode" && values.contains(spelling)));
            assert!(record.evidence.len() >= 3);
        } else {
            assert!(published.is_none());
        }
        if spelling == member && wire_rows == 2 {
            let record =
                meanings.expect("owned enumeration descriptions survive without a parameter");
            let proof = [
                "Mode (mode) choices are,slow = reduced",
                "fast = accelerated",
            ]
            .map(|quote| {
                let start = source.find(quote).unwrap();
                message_formalization::evidence_id(&(start..start + quote.len()))
            });
            assert_eq!(record.evidence, proof.into());
            assert_eq!(record.requires, [subject.clone(), domain].into());
            assert_eq!(
                record.finding,
                Finding::Structural {
                    fact: Fact::NamedValueMeanings {
                        message: subject,
                        key: "mode".into(),
                        labels: [
                            ("fast".into(), "accelerated".into()),
                            ("slow".into(), "reduced".into())
                        ]
                        .into(),
                    }
                }
            );
        } else {
            assert!(meanings.is_none());
        }
        let witnesses = &domains["mode"];
        assert!(
            witnesses
                .iter()
                .any(|w| source[w.span.clone()].contains("mode=where"))
        );
        assert!(
            witnesses
                .iter()
                .any(|w| source[w.span.clone()].contains("= accelerated"))
        );
        assert_eq!(witnesses[0].values, ["slow", spelling].into());
        assert_eq!(
            witnesses.last().unwrap().values,
            expected.iter().copied().collect()
        );
    }
    check("fast", "fast", 2, &["slow", "fast"]);
    check("Fast", "fast", 2, &["slow", "fast"]);
    check("fast", "fast", 1, &["slow", "fast"]);
    check("fast", "unrelated", 2, &[]);
}

#[test]
fn corroborate_consecutive_braced_key_declarations_in_owned_field_cells() {
    fn assess(
        description: &str,
        fields: &str,
    ) -> (BTreeSet<String>, BTreeMap<String, Vec<BTreeSet<String>>>) {
        let source = format!(
            "# Probe\n<table><tr><th>Command</th><th>Description</th><th>Count</th><th>Fields</th></tr><tr><td>READ</td><td>{description}</td><td>1(minimum)</td><td>{fields}</td></tr></table>"
        );
        let (graph, _) = graph(&source, &["READ"]);
        let index = message_projection::project(&graph);
        let message = index.values().next().unwrap();
        let catalogue = Catalogue::from_graph(&graph);
        let labels = catalogue
            .named_slots(message)
            .into_iter()
            .map(str::to_owned)
            .collect();
        let domains = catalogue
            .named_enumerations(message)
            .into_iter()
            .map(|(key, evidence)| {
                (
                    key.to_owned(),
                    evidence
                        .into_iter()
                        .map(|e| e.values.into_iter().map(str::to_owned).collect())
                        .collect(),
                )
            })
            .collect();
        (labels, domains)
    }
    let fields = "int count(optional)mode={park, run}phase={open, closed}";
    let declaration = "Mode (mode) selects {park, run}Phase (phase) determines {open, closed}";
    let (keys, domains) = assess(declaration, fields);
    assert_eq!(keys, ["mode".into(), "phase".into()].into());
    assert_eq!(domains["mode"].len(), 2);
    assert_eq!(domains["phase"].len(), 2);
    assert_eq!(domains["mode"][0], ["park".into(), "run".into()].into());
    assert_eq!(domains["phase"][0], ["open".into(), "closed".into()].into());
    assert!(
        assess("Mode (Mode) selects {park, run}", fields)
            .0
            .is_empty()
    );
    assert!(
        assess("Mode (mode) examples include {park, run}", fields)
            .1
            .is_empty()
    );
    assert!(
        assess(declaration, "Example: mode={park, run}phase={open, closed}")
            .1
            .is_empty()
    );
    assert!(
        !assess(
            "Mode (mode) sets a quantity. Phase (phase) selects {open, closed}",
            fields
        )
        .1
        .contains_key("mode")
    );
}

#[test]
fn assigned_optional_group_cannot_satisfy_the_minimum_positional_count() {
    fn check(fields: &str, description: &str, presence: &str) -> BTreeSet<String> {
        let source = format!(
            "<table><tr><th>Command</th><th>Description</th><th>Count</th><th>Fields</th></tr><tr><td>READ</td><td>{description}</td><td>2(minimum)</td><td>{fields}</td></tr></table>"
        );
        let (graph, _) = graph(&source, &["READ"]);
        let index = message_projection::project(&graph);
        let message = index.values().next().unwrap();
        let subject = "message_semantic:probe";
        let records = ["phase", "mode"].into_iter().map(|name| {
            let field = serde_json::json!({"requires":[subject],"evidence":[],
                "finding":{"status":"model_supported","fact":{"kind":"parameter","message":subject,
                "binding":{"kind":"key","name":name,"separator":"="},"value":{"kind":"logical_integer"},
                "presence":{"kind":presence},"unit":null}}});
            (format!("{subject}:{name}"), serde_json::from_value(field).unwrap())
        }).collect();
        Catalogue::from_graph(&graph)
            .uncovered_named_presence(message, &records, subject)
            .into_iter()
            .map(str::to_owned)
            .collect()
    }
    let fields = "int gain int gain_limit(optional)mode={park, run}phase={open, closed}";
    let description = "Two gains. (Optional named parameters) Mode (mode) selects {park, run}Phase (phase) determines {open, closed}";
    assert_eq!(
        check(fields, description, "required"),
        ["mode".into(), "phase".into()].into()
    );
    assert!(check(fields, description, "optional").is_empty());
    assert!(
        !check(
            fields,
            &description.replace("(Optional named parameters)", "(Examples)"),
            "required"
        )
        .contains("phase")
    );
    assert!(
        !check(
            &fields.replace("phase=", "(required)phase="),
            description,
            "required"
        )
        .contains("phase")
    );
}

#[test]
fn supplemental_property_ownership_requires_a_unique_reviewed_definition_and_corroborating_facts() {
    fn check(rows: &str, prose: &str) -> (String, serde_json::Value) {
        let source = format!(
            "# Sensor\n\n<table><tr><th>Kind</th><th>Arguments</th></tr>{rows}</table>\n\n# Notes\n\n{prose}\n"
        );
        let (mut graph, _) = graph(&source, &["Plot"]);
        for node in &mut graph.nodes {
            if let NodeData::Declaration { alternatives, .. } = &mut node.data {
                alternatives[0].origin = DeclarationOrigin::ReviewedOriginalOperativeRow;
            }
        }
        let index = message_projection::project(&graph);
        let ir = SemanticIr {
            position_reviews: None,
            schema_version: PROJECTED_MESSAGE_SCHEMA_VERSION,
            document: Document {
                name: "sensor".into(),
                source_fingerprint: String::new(),
                source_bytes: source.len(),
            },
            message_semantics: BTreeMap::new(),
            message_index: Some(index),
            graph,
        };
        let catalogue = Catalogue::from_graph(&ir.graph);
        let result = serde_json::to_value(catalogue.supplemental(&ir, &source)).unwrap();
        (source, result)
    }
    let row = "<tr><td>Plot</td><td>Sensor sends readings to display. int size (cm) and int mass (kg)</td></tr>";
    let p = "The “Plot” message fields are explained below.\n\nSize in cm\n\nMass in kg";
    let (source, positive) = check(row, p);
    let occurrence = &positive[0];
    assert_eq!(occurrence["status"], "associated");
    let witnesses = occurrence["witnesses"].as_array().unwrap();
    assert_eq!(witnesses.len(), 2);
    for w in witnesses {
        let original: std::ops::Range<usize> =
            serde_json::from_value(w["explanation"].clone()).unwrap();
        assert_eq!(
            source[original].trim(),
            format!(
                "{} in {}",
                w["label"].as_str().unwrap(),
                w["unit"].as_str().unwrap()
            )
        );
    }
    assert_eq!(check(&format!("{row}{row}"), p).1[0]["status"], "ambiguous");
    let one_field = p.replace("Mass in kg", "SIZE in cm");
    assert_eq!(check(row, &one_field).1[0]["status"], "uncorroborated");
    let repeated = format!("{p}\n\nSize in cm");
    let (source, result) = check(row, &repeated);
    let size_spans = result[0]["witnesses"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["label"] == "Size")
        .map(|w| {
            serde_json::from_value::<std::ops::Range<usize>>(w["explanation"].clone()).unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(size_spans.len(), 2);
    assert_ne!(size_spans[0], size_spans[1]);
    assert!(
        size_spans
            .into_iter()
            .all(|span| source[span].trim() == "Size in cm")
    );
    assert_eq!(
        check(row, &format!("{p}\n\nSize in mm")).1[0]["status"],
        "uncorroborated"
    );
    assert_eq!(
        check(row, &p.replace("Plot", "plot")).1[0]["status"],
        "unassociated"
    );
    assert_eq!(
        check(row, &p.replace("cm", "CM")).1[0]["status"],
        "uncorroborated"
    );
    assert_eq!(
        check(row, &p.replace("explained below", "sent to printer")).1[0]["status"],
        "conflicting_direction"
    );
    assert_eq!(
        check(
            row,
            &p.replace("fields are explained below", "example follows")
        )
        .1[0]["status"],
        "illustrative"
    );
    assert_eq!(
        check(row, &format!("```\n{p}\n```")).1,
        serde_json::json!([])
    );
}

#[test]
fn an_extracted_prose_reference_is_visible_without_competing_for_declaration_authority() {
    fn classify(heading: &str, table: &str, note: &str) -> DeclarationRole {
        let source = format!(
            "# {heading}\n\n<table><tr><th>Kind</th><th>Purpose</th></tr>{table}</table>\n\n# Notes\n\n{note}\n"
        );
        let (mut graph, _) = graph(&source, &["Plot"]);
        for n in &mut graph.nodes {
            if let NodeData::Declaration { alternatives, .. } = &mut n.data {
                alternatives[0].origin = DeclarationOrigin::ReviewedOriginalOperativeRow;
            }
        }
        let span = graph
            .nodes
            .iter()
            .find_map(|n| match &n.data {
                NodeData::Block {
                    block_kind: StructuralBlock::Prose,
                    span,
                } if source[span.clone()].trim() == note => Some(span.clone()),
                _ => None,
            })
            .unwrap();
        let loc = source[span.clone()].find("Plot").unwrap() + span.start;
        let name = loc..loc + 4;
        for range in [span.clone(), name.clone()] {
            let id = message_formalization::evidence_id(&range);
            if !graph.nodes.iter().any(|n| n.id == id) {
                graph.nodes.push(Node {
                    id,
                    data: NodeData::Evidence {
                        quote: source[range.clone()].to_owned(),
                        span: range,
                    },
                });
            }
        }
        let declaration = declaration_id(DeclarationId(loc));
        let alternative = DeclarationAlternative {
            name_evidence: message_formalization::evidence_id(&name),
            declaration_evidence: message_formalization::evidence_id(&span),
            name: "Plot".into(),
            aliases: vec![],
            category: "message".into(),
            origin: DeclarationOrigin::ExtractedAssertion,
        };
        graph.nodes.push(Node {
            id: declaration.clone(),
            data: NodeData::Declaration {
                alternatives: vec![alternative],
                identity_conflict: false,
                category_disagreement: false,
            },
        });
        Catalogue::from_graph(&graph).role(&declaration)
    }
    let table = "<tr><td>Plot</td><td>May send asynchronously to the viewer using getArea and getRate.</td></tr>";
    let quote =
        "The “Plot” message may send asynchronously to the viewer using getArea and getRate.";
    assert_eq!(
        classify("Telemetry", table, quote),
        DeclarationRole::SupplementalReference
    );
    assert_eq!(
        classify(
            "Telemetry",
            table,
            "The “Plot” message parameters require more explanation."
        ),
        DeclarationRole::SupplementalReference
    );
    assert_eq!(
        classify("Telemetry", table, &quote.replace("viewer", "printer")),
        DeclarationRole::Candidate
    );
    assert_eq!(
        classify("Telemetry", &format!("{table}{table}"), quote),
        DeclarationRole::Candidate
    );
    assert_eq!(
        classify(
            "Telemetry",
            table,
            "The “Plot” message defines a new sensor request."
        ),
        DeclarationRole::Candidate
    );
}

#[test]
fn an_unconditional_decimal_omission_is_published_without_inventing_a_typed_default() {
    fn check(source: &str) -> (Option<serde_json::Value>, bool) {
        use crate::workflows::message_semantics::{Fact, Finding};
        let (graph, _) = graph(source, &["Adjust"]);
        let index = message_projection::project(&graph);
        let entity = format!("entity:{}", source.find("Adjust").unwrap());
        let subject = message_formalization::subject(&entity);
        let operative = format!("{subject}:operative");
        let records = [
            (operative, Record { evidence: BTreeSet::new(), requires: [subject.clone()].into(),
                finding: Finding::ModelSupported {fact:Fact::OperativeDefinition {message:subject.clone()}} }),
            (format!("{subject}:gain"), serde_json::from_value(serde_json::json!({
                "evidence":[],"requires":[subject],"finding":{"status":"model_supported","fact":{
                    "kind":"parameter","message":subject,"binding":{"kind":"key","name":"gain","separator":"="},
                    "presence":{"kind":"optional"},"value":{"kind":"logical_decimal"},"unit":null}}
            })).unwrap()),
        ].into();
        let catalogue = Catalogue::from_graph(&graph);
        let message = &index[&entity];
        let id = format!("{subject}:source_named_default:gain");
        let record = catalogue
            .named_source_records(message, &subject, &records)
            .get(&id)
            .map(|r| serde_json::to_value(r).unwrap());
        let gap = catalogue
            .contract_gaps(&records, &subject, message)
            .named_defaults
            .contains("gain");
        (record, gap)
    }
    let source = "<table><tr><th>Command</th><th>Description</th><th>Fields</th></tr><tr><td>Adjust</td><td>Sensor Gain (gain)A decimal quantity. For any sensor, if the sensor gain is not provided, it will be assumed to be 0.75.</td><td>gain=</td></tr></table>";
    let (record, gap) = check(source);
    let r = record.unwrap();
    assert_eq!(r["finding"]["fact"]["spelling"], "0.75");
    assert_eq!(r["finding"]["status"], "structural");
    for snippet in ["Sensor Gain (gain)", "gain="] {
        assert!(r["evidence"].as_array().unwrap().iter().any(|e| {
            let at: Vec<_> = e
                .as_str()
                .unwrap()
                .split(':')
                .skip(1)
                .map(|s| s.parse::<usize>().unwrap())
                .collect();
            source[at[0]..at[1]].contains(snippet)
        }));
    }
    assert!(gap);
    for other in [source.replace("For any sensor", "In special cases"),
                  source.replace("if the sensor gain", "if the channel gain"),
                  source.replace("gain=</td>", "Gain=</td>"),
                  source.replace("0.75.", "0.75 unless calibrated."),
                  source.replace("0.75.", "0.75. For any sensor, if the sensor gain is not provided, it will be assumed to be 0.25.") ] {
        assert!(check(&other).0.is_none(), "{other}");
    }
}

#[test]
fn interval_witness_requires_one_bound_key_and_its_own_original_cell_or_row() {
    use crate::workflows::message_semantics::{Binding, Fact, Finding, Presence, ValueType};
    let own = "<tr><td>READ</td><td>offset=&lt;integer -4 to 7&gt;</td></tr>";
    let neighbor = "<tr><td>OTHER</td><td>offset=&lt;integer 5 to 9&gt;</td></tr>";
    let source = format!(
        "# Current messages\n<table><tr><th>Type</th><th>Parameter</th></tr>{own}{neighbor}</table>"
    );
    let (graph, _) = graph(&source, &["READ", "OTHER"]);
    let index = message_projection::project(&graph);
    let id = format!("entity:{}", source.find("READ").unwrap());
    let subject = message_formalization::subject(&id);
    let cat = Catalogue::from_graph(&graph);
    let proof = |text: &str| {
        let start = source.find(text).unwrap();
        format!("evidence:{start}:{}", start + text.len())
    };
    let record = |fact, evidence: String| Record {
        evidence: [evidence].into(),
        requires: BTreeSet::new(),
        finding: Finding::ModelSupported { fact },
    };
    let param = format!("{subject}:offset");
    let field = Fact::Parameter {
        message: subject.clone(),
        binding: Binding::Key {
            name: "offset".into(),
            separator: "=".into(),
        },
        value: ValueType::LogicalInteger {},
        presence: Presence::Required {},
        default: None,
        unit: None,
    };
    let mut records = BTreeMap::from([(
        format!("{subject}:operative"),
        record(
            Fact::OperativeDefinition {
                message: subject.clone(),
            },
            proof(own),
        ),
    )]);
    let key = format!("{subject}:source_integer_interval:offset");
    for (w, accepted) in [
        (neighbor, false),
        ("offset=&lt;integer 5 to 9&gt;", false),
        (own, true),
        ("offset=&lt;integer -4 to 7&gt;", true),
    ] {
        records.insert(param.clone(), record(field.clone(), proof(w)));
        let result = cat.named_source_records(&index[&id], &subject, &records);
        assert_eq!(result.contains_key(&key), accepted, "{w}");
        if accepted {
            assert_eq!(
                result[&key].evidence,
                BTreeSet::from([proof("offset=&lt;integer -4 to 7&gt;")])
            );
            assert!(result[&key].requires.contains(&param));
        }
    }
    records.insert(format!("{subject}:other_slot"), record(field, proof(own)));
    assert!(
        !cat.named_source_records(&index[&id], &subject, &records)
            .contains_key(&key)
    );
}
