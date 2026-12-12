// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

fn fixture(values: &[ValueType], minimum: usize) -> (SemanticIr, String) {
    let entity = "entity:12";
    let subject = message_formalization::subject(entity);
    let cardinality = format!("{subject}:cardinality");
    let payload = format!("{subject}:payload_contract");
    let mut records = BTreeMap::new();
    let mut insert = |id: String, fact| {
        records.insert(
            id,
            Record {
                evidence: BTreeSet::new(),
                requires: BTreeSet::new(),
                finding: Finding::Reviewed { fact },
            },
        );
    };
    let parameters = values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let id = format!("{subject}:field_{index}");
            insert(
                id.clone(),
                Fact::Parameter {
                    message: subject.clone(),
                    binding: Binding::Position { index },
                    value: value.clone(),
                    presence: if index < minimum {
                        Presence::Required {}
                    } else {
                        Presence::Optional {}
                    },
                    unit: Some("seconds".into()),
                    default: (index >= minimum).then_some(Literal::Integer(0)),
                },
            );
            id
        })
        .collect();
    insert(
        cardinality.clone(),
        Fact::Cardinality {
            message: subject.clone(),
            minimum,
            maximum: values.len(),
        },
    );
    insert(
        payload,
        Fact::PayloadContract {
            message: subject.clone(),
            parameters,
            cardinality,
        },
    );
    insert(
        message_framing::RECORD.into(),
        Fact::Framing {
            encoding: "ASCII".into(),
            delimiters: vec!["\n".into()],
            field_separators: vec![" ".into()],
            comment_prefix: None,
        },
    );
    insert(
        message_wire::SYNTAX_RECORD.into(),
        Fact::TextWireSyntax {
            framing: message_framing::RECORD.into(),
            integer: Some(IntegerSyntax::SignedDecimal),
            short: Some(ShortMessage::Reject),
            tail: Some(TrailingFields::Reject),
            layout: Some(TextBodyLayout::SelectorThenDelimitedFields),
            comment: Some(CommentBody::NoComment),
        },
    );
    insert(
        message_wire::record_id(&format!("wire:codec:{entity}")),
        Fact::TextWireUse {
            syntax: message_wire::SYNTAX_RECORD.into(),
            message: subject,
            selector: "MEASURE".into(),
        },
    );
    records.insert(
        message_wire::DECIMAL_RECORD.into(),
        Record {
            evidence: BTreeSet::new(),
            requires: BTreeSet::new(),
            finding: Finding::Structural {
                fact: Fact::TextDecimalSyntax {
                    syntax: message_wire::SYNTAX_RECORD.into(),
                    fraction_separator: b'.',
                },
            },
        },
    );
    let ir = SemanticIr {
        schema_version: TEXT_CODEC_SCHEMA_VERSION,
        document: Document {
            name: "gauge.md".into(),
            source_fingerprint: "source".into(),
            source_bytes: 0,
        },
        graph: Builder::default().finish(),
        message_index: None,
        message_semantics: records,
    };
    (ir, entity.into())
}

#[test]
fn emits_empty_and_integer_frames_without_decimal_prerequisites() {
    for values in [vec![], vec![ValueType::LogicalInteger {}]] {
        let (mut ir, entity) = fixture(&values, values.len());
        ir.message_semantics.remove(message_wire::DECIMAL_RECORD);
        let rust = generate_text_frame(&ir, &entity, true).unwrap();
        assert!(rust.contains(&format!("pub const MIN_FIELDS: usize = {};", values.len())));
        assert!(!rust.contains("struct Decimal"));
        assert!(rust.contains("Value::parse_at(index, token)"));
    }
}

#[test]
fn mixed_numeric_frames_keep_field_kinds_order_and_optional_defaults() {
    let (ir, entity) = fixture(
        &[
            ValueType::LogicalInteger {},
            ValueType::LogicalDecimal {},
            ValueType::LogicalInteger {},
        ],
        2,
    );
    let rust = generate_text_frame(&ir, &entity, true).unwrap();
    let handlers = "|token| Integer::parse(token).map(Value::Integer),\n    |token| Decimal::parse(token).map(Value::Decimal),\n    |token| Integer::parse(token).map(Value::Integer),";
    assert!(rust.contains(handlers));
    assert!(rust.contains("const DEFAULTS: &[Option<&str>] = &[None, None, Some(\"0\")];"));
    assert!(rust.contains("Value::parse_at(index, value.as_str()).as_ref() != Ok(value)"));
}

#[test]
fn rejects_unsupported_type_and_positional_contract_gaps() {
    let (ir, entity) = fixture(&[ValueType::LogicalText {}], 1);
    assert!(
        generate_text_frame(&ir, &entity, true)
            .unwrap_err()
            .contains("layout")
    );
    let (mut ir, entity) = fixture(
        &[ValueType::LogicalInteger {}, ValueType::LogicalInteger {}],
        2,
    );
    let id = format!("{}:field_1", message_formalization::subject(&entity));
    let Finding::Reviewed {
        fact: Fact::Parameter { binding, .. },
    } = &mut ir.message_semantics.get_mut(&id).unwrap().finding
    else {
        panic!("expected numeric parameter");
    };
    *binding = Binding::Position { index: 0 };
    assert!(
        generate_text_frame(&ir, &entity, true)
            .unwrap_err()
            .contains("layout")
    );
}

#[test]
fn rejects_mixed_numeric_frames_with_unknown_fraction_syntax() {
    let (mut ir, entity) = fixture(
        &[ValueType::LogicalInteger {}, ValueType::LogicalDecimal {}],
        2,
    );
    ir.message_semantics.remove(message_wire::DECIMAL_RECORD);
    assert!(
        generate_text_frame(&ir, &entity, true)
            .unwrap_err()
            .contains("numeric syntax")
    );
}

fn with_named_field(ir: &mut SemanticIr, entity: &str, name: &str, source: &str) {
    let evidence = "evidence:0:named_slot";
    let id = format!("{}:field_0", message_formalization::subject(entity));
    let record = ir.message_semantics.get_mut(&id).unwrap();
    let Finding::Reviewed {
        fact: Fact::Parameter { binding, .. },
    } = &mut record.finding
    else {
        panic!("expected numeric parameter");
    };
    *binding = Binding::Key {
        name: name.into(),
        separator: "=".into(),
    };
    record.evidence.insert(evidence.into());
    ir.graph.nodes.push(Node {
        id: evidence.into(),
        data: NodeData::Evidence {
            span: 0..source.len(),
            quote: source.into(),
        },
    });
}

#[test]
fn emits_a_source_bound_optional_named_decimal() {
    let (mut ir, entity) = fixture(&[ValueType::LogicalDecimal {}], 0);
    with_named_field(&mut ir, &entity, "delay", "delay=<decimal milliseconds>");
    let rust = generate_text_frame(&ir, &entity, true).unwrap();
    assert!(rust.contains("pub const KEY: &str = \"delay\";"));
    assert!(rust.contains("const REQUIRED: bool = false;"));
    assert!(rust.contains("const DEFAULT: Option<&str> = Some(\"0\");"));
    assert!(rust.contains("token.split_once('=')"));
    assert!(rust.contains("if supplied.is_some()"));
}

#[test]
fn rejects_a_named_field_without_an_exact_assignment_witness() {
    let (mut ir, entity) = fixture(&[ValueType::LogicalDecimal {}], 0);
    with_named_field(
        &mut ir,
        &entity,
        "delay",
        "Other command example: offset=<decimal>",
    );
    assert!(
        generate_text_frame(&ir, &entity, true)
            .unwrap_err()
            .contains("layout")
    );
}

#[test]
fn conflicting_text_bindings_withhold_both_selector_claims() {
    let (mut ir, entity) = fixture(&[ValueType::LogicalInteger {}], 1);
    assert!(selector_agrees(&ir, &entity, "MEASURE"));
    ir.message_semantics.insert(
        message_wire::record_id(&format!("wire:{entity}")),
        Record {
            evidence: BTreeSet::new(),
            requires: BTreeSet::new(),
            finding: Finding::Reviewed {
                fact: Fact::TextWireMessage {
                    message: message_formalization::subject(&entity),
                    syntax: message_wire::SYNTAX_RECORD.into(),
                    selector: "Measure".into(),
                    sender: "gauge".into(),
                    receiver: "display".into(),
                    behavior: TextMessageBehavior::CodecOnly {},
                },
            },
        },
    );
    assert!(!selector_agrees(&ir, &entity, "MEASURE"));
    assert!(!selector_agrees(&ir, &entity, "Measure"));
}

#[test]
fn derives_periodic_relationship_only_from_admitted_endpoints_and_wire_action() {
    use crate::workflows::message_semantics::Relation;
    let (mut ir, entity) = fixture(&[ValueType::LogicalInteger {}], 1);
    let source = message_formalization::subject(&entity);
    let target = message_formalization::subject("entity:24");
    let wire = format!("{source}:text_wire");
    ir.message_semantics.insert(
        wire.clone(),
        Record {
            evidence: BTreeSet::from(["evidence:clock".into()]),
            requires: BTreeSet::new(),
            finding: Finding::Reviewed {
                fact: Fact::TextWireMessage {
                    message: source.clone(),
                    syntax: message_wire::SYNTAX_RECORD.into(),
                    selector: "CLOCK".into(),
                    sender: "display".into(),
                    receiver: "gauge".into(),
                    behavior: TextMessageBehavior::PeriodicReport {
                        report: "MEASURE".into(),
                        report_entity: "entity:24".into(),
                        zero_disables: true,
                        positive_interval: PositiveInterval::Maximum,
                    },
                },
            },
        },
    );
    assert!(message_wire::periodic_relationship(&ir, &wire).is_none());
    ir.message_semantics.insert(
        format!("{target}:operative"),
        Record {
            evidence: BTreeSet::from(["evidence:measure".into()]),
            requires: BTreeSet::new(),
            finding: Finding::Reviewed {
                fact: Fact::OperativeDefinition {
                    message: target.clone(),
                },
            },
        },
    );
    let (id, relation) = message_wire::periodic_relationship(&ir, &wire).unwrap();
    assert_eq!(
        id,
        format!("{source}{}", message_wire::PERIODIC_RELATION_SUFFIX)
    );
    assert_eq!(
        relation.evidence,
        BTreeSet::from(["evidence:clock".into(), "evidence:measure".into()])
    );
    assert!(relation.requires.contains(&wire));
    assert!(
        matches!(relation.finding, Finding::Structural { fact: Fact::Relationship {
        from, to, relation: Relation::ControlsPeriodOf,
    }} if from == source && to == target)
    );
}

#[test]
fn enumerated_positions_keep_exact_text_and_numeric_domains() {
    let (ir, entity) = fixture(
        &[
            ValueType::CanonicalEnumeration {
                values: BTreeSet::from(["Lo".into(), "HI".into()]),
            },
            ValueType::IntegerEnumeration {
                values: BTreeSet::from([-2, 0, 7]),
            },
        ],
        2,
    );
    let rust = generate_text_frame(&ir, &entity, true).unwrap();
    assert!(rust.contains("[\"HI\", \"Lo\"].into_iter().find(|literal| *literal == token)"));
    assert!(rust.contains("[\"-2\", \"0\", \"7\"].contains(&integer.as_str())"));
}

#[test]
fn enumeration_lowering_rejects_case_folding_and_delimiter_collisions() {
    let (ir, entity) = fixture(
        &[ValueType::Enumeration {
            values: BTreeSet::from(["Hi".into()]),
            case_sensitive: false,
        }],
        1,
    );
    assert!(
        generate_text_frame(&ir, &entity, true)
            .unwrap_err()
            .contains("layout")
    );
    let (ir, entity) = fixture(
        &[ValueType::CanonicalEnumeration {
            values: BTreeSet::from(["high pressure".into()]),
        }],
        1,
    );
    assert!(generate_text_frame(&ir, &entity, true).is_err());
}

#[test]
fn selector_restriction_requires_an_explicit_framing_clause() {
    let (mut ir, _) = fixture(&[ValueType::LogicalInteger {}], 1);
    assert!(standard_selector_allows(&ir, "MEASURE"));
    let witness = "evidence:selector-alphabet";
    let quote = "A frame uses ASCII. The first field is a message identifier, a single alphabetic character.";
    ir.graph.nodes.push(Node {
        id: witness.into(),
        data: NodeData::Evidence {
            span: 0..quote.len(),
            quote: quote.into(),
        },
    });
    ir.message_semantics
        .get_mut(message_framing::RECORD)
        .unwrap()
        .evidence
        .insert(witness.into());
    assert!(standard_selector_allows(&ir, "q"));
    assert!(standard_selector_allows(&ir, "Q"));
    assert!(!standard_selector_allows(&ir, "23"));
    assert!(!standard_selector_allows(&ir, "MEASURE"));
    assert!(!declares_single_letter_selector(
        "The first field is a message identifier, a single alphabetic character or an integer code."
    ));
}
