// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;
use simplelexer::tablelexer::DocumentAnalysis;

const SOURCE: &str = concat!(
    "# Étage\n",
    "## Reservoirs\n",
    "<table>\n<tr><th>Assembly</th><th>Capacity</th></tr>\n",
    "<tr><td rowspan=\"2\">Étage</td><td>12 L</td></tr>\n",
    "<tr><td>8 L when cold</td></tr>\n</table>\n",
);

fn structural_fixture() -> SemanticIr {
    let analysis = DocumentAnalysis::parse(SOURCE);
    let structure = SourceTree::from_analysis(&analysis);
    let tables = super::super::logical_rows::reconstruct(&analysis);
    let mut builder = Builder::default();
    builder.structure(&structure, &tables, SOURCE).unwrap();
    SemanticIr {
        position_reviews: None,
        schema_version: SCHEMA_VERSION,
        document: Document {
            name: "reservoirs.md".into(),
            source_fingerprint: extraction_fingerprint(SOURCE, &[]),
            source_bytes: SOURCE.len(),
        },
        graph: builder.finish(),
        message_semantics: Default::default(),
        message_index: None,
    }
}

#[test]
fn logical_grid_and_disconnected_cells_round_trip_deterministically() {
    let ir = structural_fixture();
    ir.validate(SOURCE, &EntityRegistry::default()).unwrap();
    let json = serde_json::to_vec(&ir).unwrap();
    assert_eq!(json, serde_json::to_vec(&structural_fixture()).unwrap());
    let round_trip: SemanticIr = serde_json::from_slice(&json).unwrap();
    round_trip
        .validate(SOURCE, &EntityRegistry::default())
        .unwrap();
    assert_eq!(json, serde_json::to_vec(&round_trip).unwrap());
    assert!(
        ir.graph
            .nodes
            .iter()
            .any(|node| matches!(node.data, NodeData::Cell { rowspan: 2, .. }))
    );
    assert!(ir.graph.nodes.iter().any(|node| matches!(
        node.data,
        NodeData::LogicalRow {
            status: RowStatus::ExplicitRowspan
        }
    )));
    let fragments: Vec<_> = ir
        .graph
        .nodes
        .iter()
        .filter_map(|node| match &node.data {
            NodeData::Evidence { span, quote } if quote == "12 L" || quote == "8 L when cold" => {
                Some(span)
            }
            _ => None,
        })
        .collect();
    assert_eq!(fragments.len(), 2);
    assert!(fragments[0].end < fragments[1].start);
}

#[test]
fn rejects_duplicate_dangling_and_wrongly_typed_graph_references() {
    let registry = EntityRegistry::default();
    let mut ir = structural_fixture();
    ir.graph.nodes.push(Node {
        id: DOCUMENT.into(),
        data: NodeData::DocumentScope,
    });
    assert!(
        ir.validate(SOURCE, &registry)
            .unwrap_err()
            .contains("Duplicate")
    );
    ir.graph.nodes.pop();

    ir.graph.edges.push(Edge {
        from: DOCUMENT.into(),
        to: "entity:999".into(),
        relation: EdgeKind::Contains,
    });
    assert!(
        ir.validate(SOURCE, &registry)
            .unwrap_err()
            .contains("Missing node entity:999")
    );
    ir.graph.edges.last_mut().unwrap().to = DOCUMENT.into();
    assert!(
        ir.validate(SOURCE, &registry)
            .unwrap_err()
            .contains("incompatible edge")
    );
}

#[test]
fn rejects_incompatible_schema_non_boundary_spans_and_fabricated_quotes() {
    let registry = EntityRegistry::default();
    let mut ir = structural_fixture();
    ir.schema_version += 1;
    assert!(
        ir.validate(SOURCE, &registry)
            .unwrap_err()
            .contains("schema")
    );
    ir.schema_version = SCHEMA_VERSION;
    let node = ir
        .graph
        .nodes
        .iter_mut()
        .find(|node| matches!(node.data, NodeData::Evidence { .. }))
        .unwrap();
    let offset = SOURCE.find('É').unwrap();
    node.data = NodeData::Evidence {
        span: offset + 1..offset + 2,
        quote: "É".into(),
    };
    assert!(
        ir.validate(SOURCE, &registry)
            .unwrap_err()
            .contains("Invalid evidence")
    );
    ir = structural_fixture();
    let node = ir
        .graph
        .nodes
        .iter_mut()
        .find(|node| matches!(node.data, NodeData::Evidence { .. }))
        .unwrap();
    let NodeData::Evidence { quote, .. } = &mut node.data else {
        unreachable!()
    };
    quote.push_str(" fabricated");
    assert!(
        ir.validate(SOURCE, &registry)
            .unwrap_err()
            .contains("Invalid evidence")
    );
    let mut value = serde_json::to_value(structural_fixture()).unwrap();
    value["graph"]["nodes"][0]["kind"] = serde_json::json!("unrecognized");
    assert!(serde_json::from_value::<SemanticIr>(value).is_err());
}

#[test]
fn rejects_verified_applicability_for_an_unresolved_claim() {
    let registry = EntityRegistry::default();
    let mut ir = structural_fixture();
    ir.graph.nodes.push(Node {
        id: "assertion:0:0".into(),
        data: NodeData::Assertion {
            statement: "The assembly has an unidentified override.".into(),
            origin: FactOrigin::ExtractedAssertion,
            status: Verification::Unresolved,
            assessed_verdict: Some(SemanticVerdict::Ambiguous),
            qualification_completeness: QualificationCompleteness::Unresolved,
            content_role: None,
            reviewed_scope: None,
            applicability: ApplicabilityKind::Document,
        },
    });
    let edge = Edge {
        from: "assertion:0:0".into(),
        to: DOCUMENT.into(),
        relation: EdgeKind::Applicability { verified: false },
    };
    ir.graph.edges.push(edge);
    ir.validate(SOURCE, &registry).unwrap();
    ir.graph.edges.last_mut().unwrap().relation = EdgeKind::Applicability { verified: true };
    assert!(
        ir.validate(SOURCE, &registry)
            .unwrap_err()
            .contains("incompatible edge")
    );
}

#[test]
fn message_semantics_reuse_graph_evidence_and_require_schema_two() {
    let mut ir = structural_fixture();
    let evidence = ir
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.data {
            NodeData::Evidence { quote, .. } if quote == "12 L" => Some(node.id.clone()),
            _ => None,
        })
        .unwrap();
    ir.message_semantics = serde_json::from_value(serde_json::json!({
        "message_semantic:reviewed_absence": {
            "evidence": [&evidence],
            "finding": {"status": "absent"}
        }
    }))
    .unwrap();
    let registry = EntityRegistry::default();
    assert!(ir.validate(SOURCE, &registry).is_err());
    ir.schema_version = MESSAGE_SCHEMA_VERSION;
    ir.validate(SOURCE, &registry).unwrap();
    let json = serde_json::to_string(&ir).unwrap();
    let restored: SemanticIr = serde_json::from_str(&json).unwrap();
    restored.validate(SOURCE, &registry).unwrap();
    assert_eq!(json, serde_json::to_string(&restored).unwrap());

    ir.message_semantics
        .get_mut("message_semantic:reviewed_absence")
        .unwrap()
        .evidence = BTreeSet::from(["evidence:0:1".to_owned()]);
    assert!(ir.validate(SOURCE, &registry).is_err());
}

#[test]
fn conflicting_catalogue_name_is_projected_as_source_candidate() {
    use super::super::entity_registry::{EntityLocator, TableDeclaration};

    let source = "Read next | Report a sample";
    let mut builder = Builder::default();
    let evidence = builder.fragment(0..4, source).unwrap();
    builder.node("entity:0", NodeData::Entity).unwrap();
    builder
        .node(
            "declaration:0",
            NodeData::Declaration {
                alternatives: vec![DeclarationAlternative {
                    name: "Read".into(),
                    category: "message".into(),
                    origin: DeclarationOrigin::ExtractedAssertion,
                    name_evidence: evidence.clone(),
                    declaration_evidence: evidence,
                    aliases: Vec::new(),
                }],
                identity_conflict: false,
                category_disagreement: false,
            },
        )
        .unwrap();
    builder.edge("entity:0", "declaration:0", EdgeKind::EntityDeclaration);
    builder
        .catalogue_conflicts(
            &[TableDeclaration {
                row: 0..source.len(),
                name: EntityLocator {
                    name: "Read next".into(),
                    offset: 0,
                },
                category: "message".into(),
                operative_row_review: false,
            }],
            &BTreeSet::from([DeclarationId(0)]),
            source,
        )
        .unwrap();
    let graph = builder.finish();
    let candidate = graph
        .nodes
        .iter()
        .find(|node| node.id == "catalogue_candidate:0:9")
        .unwrap();
    assert!(matches!(&candidate.data, NodeData::StagedAssertion {
        statement, status: CandidateStatus::Conflicting, ..
    } if statement == "Read next"));
    let messages = message_projection::project(&graph);
    assert_eq!(messages.len(), 1);
    let json = serde_json::to_value(&messages["entity:0"]).unwrap();
    assert_eq!(json["identity"], "resolved");
    let catalogue = message_catalogue::Catalogue::from_graph(&graph);
    assert_eq!(
        catalogue.authority_gap(&messages["entity:0"]),
        Some(message_catalogue::DeclarationRole::ConflictingDeclaration),
    );
    assert_eq!(json["candidates"], serde_json::json!([candidate.id]));
    assert!(graph.edges.iter().any(|edge| {
        edge.from == candidate.id && edge.to == format!("evidence:0:{}", source.len())
    }));
}

#[test]
fn field_property_report_preserves_runtime_binding_and_conditional_scope() {
    use crate::workflows::message_semantics::{
        Binding, Fact, FieldProperty, Finding, IndexDomain, Literal, Otherwise, PacketHeaderField,
        PayloadDirection, PayloadVariant, Predicate, Presence, ValueType, VariantSelector,
    };
    let mut ir = structural_fixture();
    let entity = "example".to_string();
    let owner = message_formalization::subject(&entity);
    let response = message_formalization::subject_for(&entity, PayloadDirection::Response);
    let projection = serde_json::from_value(serde_json::json!({
        "declarations":[], "assertions":[], "relationships":[],
        "candidates":[], "identity":"unresolved", "wire_discriminator":null
    }))
    .unwrap();
    ir.message_index = Some(BTreeMap::from([(entity, projection)]));
    let fact = |fact| Record {
        finding: Finding::ModelSupported { fact },
        evidence: ["definition".into()].into(),
        requires: BTreeSet::new(),
    };
    let binding = Binding::Key {
        name: "rate".into(),
        separator: "=".into(),
    };
    let modes = "modes".to_string();
    let when = Predicate::ParameterEquals {
        parameter: modes.clone(),
        value: Literal::Text("high".into()),
    };
    let record = |id: &str| format!("{owner}:{id}");
    ir.message_semantics.extend([
        (
            record("rate"),
            fact(Fact::Parameter {
                message: owner.clone(),
                binding: binding.clone(),
                value: ValueType::LogicalInteger {},
                unit: None,
                default: None,
                presence: Presence::Conditional {
                    when,
                    otherwise: Otherwise::Forbidden,
                },
            }),
        ),
        (
            record("part"),
            fact(Fact::DocumentedFieldProperty {
                message: owner.clone(),
                binding,
                property: FieldProperty::Unit {
                    unit: "kilograms".into(),
                },
                when: None,
            }),
        ),
        (
            record("indexed"),
            fact(Fact::Parameter {
                message: owner.clone(),
                binding: Binding::IndexedKey {
                    prefix: "sensor".into(),
                    separator: "=".into(),
                    domain: IndexDomain {
                        minimum: 2,
                        maximum: None,
                    },
                },
                value: ValueType::LogicalDecimal {},
                unit: None,
                default: None,
                presence: Presence::Optional {},
            }),
        ),
        (
            "response".to_string(),
            fact(Fact::Parameter {
                message: response,
                binding: Binding::Payload {},
                value: ValueType::LogicalText {},
                unit: None,
                default: None,
                presence: Presence::Required {},
            }),
        ),
        (
            record("shape"),
            fact(Fact::PayloadContract {
                message: owner.clone(),
                parameters: [record("rate")].into(),
                cardinality: "arity".into(),
            }),
        ),
        (
            record("choices"),
            fact(Fact::PayloadAlternatives {
                message: owner,
                complete: false,
                variants: vec![PayloadVariant {
                    id: "high".into(),
                    selector: VariantSelector::Value {
                        parameter: modes,
                        equals: Literal::Text("high".into()),
                    },
                    contract: Some("message_semantic:example:shape".into()),
                    evidence: ["branch".into()].into(),
                }],
            }),
        ),
        (
            "header".to_string(),
            fact(Fact::PacketHeader {
                payload_encoding: "binary".into(),
                table: "header".into(),
                byte_count: 1,
                fields: vec![PacketHeaderField {
                    label: "kind".into(),
                    byte_offset: 0,
                    low_bit: 0,
                    width: 4,
                    evidence: "field".into(),
                }],
            }),
        ),
    ]);
    let result = field_property_report::report(&ir);
    assert_eq!(result["distinct_typed_bindings"], 3);
    assert_eq!(result["structured_fields"][0]["coordinate"]["width"], 4);
    let entries = result["owners"]["example"]["subjects"][0]["bindings"]
        .as_array()
        .unwrap();
    let rate = entries
        .iter()
        .find(|v| v["binding"]["name"] == "rate")
        .unwrap();
    let observations = rate["observations"].as_array().unwrap();
    assert_eq!(observations.len(), 2);
    let existing = observations
        .iter()
        .find(|v| v["strategy"] == "existing_parameter_review")
        .unwrap();
    assert_eq!(
        existing["supported"]["presence"]["value"]["kind"],
        "conditional"
    );
    assert_eq!(
        existing["supported"]["presence"]["value"]["otherwise"],
        "forbidden"
    );
    assert_eq!(
        existing["branch_scopes"][0]["selector"]["equals"]["value"],
        "high"
    );
    assert_eq!(
        result["owners"]["example"]["subjects"][1]["bindings"][0]["binding"]["kind"],
        "payload"
    );
}

#[test]
fn standalone_catalogue_validation_rechecks_the_physical_row_of_a_repeated_spelling() {
    use super::super::entity_registry::{EntityLocator, RegistrySource, TableDeclaration};
    use simplelexer::tablelexer::normalize_table_text;

    let source = include_str!("../qualification/fixtures/catalogue-authority/field-directory.md");
    let analysis = DocumentAnalysis::parse(source);
    let normalized = normalize_table_text(source);
    let at = source.find("<td>STATE").unwrap() + 4;
    let second = source.rfind("<td>STATE").unwrap() + 4;
    let row_at = |offset| {
        let span = analysis.source_row_at(offset).unwrap().1.span;
        span.start..span.end
    };
    let mut registry = EntityRegistry::default();
    registry
        .register_original_table_messages(
            &[TableDeclaration {
                row: row_at(at),
                name: EntityLocator {
                    name: "STATE".into(),
                    offset: at,
                },
                category: "message".into(),
                operative_row_review: true,
            }],
            &RegistrySource {
                analysis: &analysis,
                normalized: &normalized,
                pre_normalized: source,
            },
        )
        .unwrap();
    let mut builder = Builder::default();
    builder
        .structure(
            &SourceTree::from_analysis(&analysis),
            &super::super::logical_rows::reconstruct(&analysis),
            source,
        )
        .unwrap();
    builder.registry(&registry, source).unwrap();
    let mut ir = structural_fixture();
    ir.document.source_bytes = source.len();
    ir.document.source_fingerprint = extraction_fingerprint(source, &[]);
    ir.graph = builder.finish();
    ir.validate_graph(source, None).unwrap();

    let id = declaration_id(DeclarationId(at));
    let moved = message_formalization::evidence_id(&row_at(second));
    let NodeData::Declaration { alternatives, .. } = &mut ir
        .graph
        .nodes
        .iter_mut()
        .find(|node| node.id == id)
        .unwrap()
        .data
    else {
        unreachable!()
    };
    alternatives[0].declaration_evidence.clone_from(&moved);
    ir.graph
        .edges
        .iter_mut()
        .find(|edge| {
            edge.from == id
                && matches!(
                    edge.relation,
                    EdgeKind::Evidence {
                        role: EvidenceRole::Declaration,
                        ..
                    }
                )
        })
        .unwrap()
        .to = moved;
    assert!(
        ir.validate_graph(source, None)
            .unwrap_err()
            .contains("original row")
    );
}
