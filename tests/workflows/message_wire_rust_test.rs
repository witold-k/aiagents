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
            direction: None,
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
        assert!(!rust.contains("Vec<Value>"));
        assert!(!rust.contains("pub enum Value"));
        let arguments = if values.is_empty() {
            ""
        } else {
            "field_1: Integer,"
        };
        assert!(rust.contains(&format!("pub fn new({arguments})")));
    }
}

#[test]
fn partial_receive_rules_emit_only_an_encoder_for_positional_and_named_payloads() {
    for (name, values) in [
        ("decimal", vec![ValueType::LogicalDecimal {}]),
        ("integer", vec![ValueType::LogicalInteger {}]),
        ("keyed", vec![ValueType::LogicalDecimal {}]),
        ("structured", vec![ValueType::LogicalInteger {}]),
    ] {
        let (mut ir, entity) = fixture(&values, 1);
        if matches!(name, "keyed" | "structured") {
            with_named_field(&mut ir, &entity, "rate", "rate=<value>");
        }
        let Finding::Reviewed {
            fact:
                Fact::TextWireSyntax {
                    short,
                    tail,
                    comment,
                    ..
                },
        } = &mut ir
            .message_semantics
            .get_mut(message_wire::SYNTAX_RECORD)
            .unwrap()
            .finding
        else {
            panic!("expected reviewed wire syntax");
        };
        *short = None;
        *tail = None;
        *comment = None;

        assert!(generate_text_frame(&ir, &entity, true).is_err());
        let rust = generate_text_encoder(&ir, &entity, true).unwrap();
        assert!(!rust.contains("fn parse(input:"));
        assert!(!rust.contains("ALLOW_SHORT"));
        assert!(!rust.contains("IGNORE_TAIL"));
        assert!(
            verify_codec(&ir, &entity, "text_frame_encoder", &rust) == CodecVerification::Verified,
            "{name}"
        );

        let assertions = match name {
            "decimal" => {
                r#"
                assert!(Message::from_fields([]).is_err());
                let message = Message::new(Decimal::parse("-002.50").unwrap()).unwrap();
                assert_eq!(message.canonical_wire().as_deref(), Some("MEASURE -2.5\n"));
            "#
            }
            "integer" => {
                r#"
                assert!(Message::from_fields([]).is_err());
                let value = Integer::parse("02").unwrap();
                assert!(Message::from_fields(["02", "02"]).is_err());
                assert_eq!(Message::new(value).unwrap().canonical_wire().as_deref(), Some("MEASURE 2\n"));
            "#
            }
            "keyed" => {
                r#"
                assert!(Message::from_fields([]).is_err());
                let message = Message::new(Decimal::parse("02.5").unwrap()).unwrap();
                assert_eq!(message.canonical_wire().as_deref(), Some("MEASURE rate=2.5\n"));
            "#
            }
            _ => {
                r#"
                assert!(Message::from_fields([]).is_err());
                assert!(Message::from_fields(["rate=02", "extra=1"]).is_err());
                let message = Message::from_fields(["rate=02"]).unwrap();
                assert_eq!(message.canonical_wire().as_deref(), Some("MEASURE rate=2\n"));
            "#
            }
        };
        check_generated(&rust, &format!("outgoing-{name}"), assertions);
    }
}

#[test]
fn encoder_requires_outbound_layout_and_numeric_evidence() {
    let (mut ir, entity) = fixture(&[ValueType::LogicalDecimal {}], 1);
    let syntax = &mut ir
        .message_semantics
        .get_mut(message_wire::SYNTAX_RECORD)
        .unwrap()
        .finding;
    let Finding::Reviewed {
        fact: Fact::TextWireSyntax { short, layout, .. },
    } = syntax
    else {
        panic!("expected reviewed wire syntax");
    };
    *short = None;
    *layout = None;
    assert!(generate_text_encoder(&ir, &entity, true).is_err());

    let (mut ir, entity) = fixture(&[ValueType::LogicalDecimal {}], 1);
    ir.message_semantics.remove(message_wire::DECIMAL_RECORD);
    assert!(generate_text_encoder(&ir, &entity, true).is_err());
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
    assert!(
        rust.contains("pub fn new(field_1: Integer,field_2: Decimal,field_3: Option<Integer>,)")
    );
    check_generated(
        &rust,
        "mixed-numeric-types",
        r#"
        let message = Message::new(Integer::parse("1").unwrap(), Decimal::parse("2.50").unwrap(), None).unwrap();
        assert_eq!(message.field_1().as_str(), "1");
        assert_eq!(message.field_2().as_str(), "2.5");
        assert!(message.field_3().is_none());
        assert_eq!(message.effective_field_3().unwrap().as_str(), "0");
        assert_eq!(message.canonical_wire().as_deref(), Some("MEASURE 1 2.5\n"));
    "#,
    );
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
    assert!(rust.contains("pub fn new(delay: Option<Decimal>,)"));
    assert!(rust.contains("pub fn effective_delay"));
    assert!(rust.contains("token.split_once('=')"));
    assert!(rust.contains("if message.delay.is_some()"));
    let encoder = generate_text_encoder(&ir, &entity, true).unwrap();
    assert_eq!(
        verify_codec(&ir, &entity, "text_frame_encoder", &encoder),
        CodecVerification::Verified
    );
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
    check_generated(
        &rust,
        "closed-enums",
        r#"
        let message = Message::new(MessageField1Value::Hi, MessageField2Value::Negative2).unwrap();
        assert_eq!(message.canonical_wire().as_deref(), Some("MEASURE HI -2\n"));
        assert_eq!(Message::parse(b"MEASURE HI -002\n").unwrap(), message);
        assert!(Message::parse(b"MEASURE hi -2\n").is_err());
        assert!(Message::parse(b"MEASURE HI 8\n").is_err());
    "#,
    );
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

fn append_test_evidence(ir: &mut SemanticIr, record: &str, quote: &str) {
    let id = format!("evidence:test:{}", ir.graph.nodes.len());
    ir.message_semantics
        .get_mut(record)
        .unwrap()
        .evidence
        .insert(id.clone());
    ir.graph.nodes.push(Node {
        id,
        data: NodeData::Evidence {
            span: 0..quote.len(),
            quote: quote.into(),
        },
    });
}

fn check_generated(rust: &str, suffix: &str, assertions: &str) {
    let dir = std::env::temp_dir().join(format!("aiagents-wire-{}-{suffix}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("acceptance.rs");
    let executable = dir.join("acceptance");
    std::fs::write(&source, format!("{rust}\nfn main() {{ {assertions} }}")).unwrap();
    let compiled = std::process::Command::new("rustc")
        .args(["--edition=2024", "-D", "warnings"])
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let tested = std::process::Command::new(&executable).output().unwrap();
    assert!(
        tested.status.success(),
        "{}",
        String::from_utf8_lossy(&tested.stderr)
    );
    std::fs::remove_file(executable).unwrap();
    std::fs::remove_file(source).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn mixed_indexed_payload_checks_domains_duplicates_and_order_in_compiled_rust() {
    use crate::workflows::message_semantics::IndexDomain;
    let (mut ir, entity) = fixture(
        &[
            ValueType::LogicalInteger {},
            ValueType::CanonicalEnumeration {
                values: BTreeSet::from(["run".into(), "hold".into()]),
            },
        ],
        1,
    );
    let subject = message_formalization::subject(&entity);
    let id = format!("{subject}:field_1");
    let Finding::Reviewed {
        fact: Fact::Parameter {
            binding, default, ..
        },
    } = &mut ir.message_semantics.get_mut(&id).unwrap().finding
    else {
        unreachable!()
    };
    *binding = Binding::IndexedKey {
        prefix: "part".into(),
        separator: "=".into(),
        domain: IndexDomain {
            minimum: 2,
            maximum: None,
        },
    };
    *default = None;
    append_test_evidence(&mut ir, &id, "part2=, part3=, ...");
    ir.message_semantics
        .get_mut(&format!("{subject}:cardinality"))
        .unwrap()
        .finding = Finding::Reviewed {
        fact: Fact::OpenCardinality {
            message: subject.clone(),
            minimum: 1,
        },
    };
    let payload = text_payload(&ir, &subject).unwrap();
    assert!(payload.covers_indexed_slot("part", &(2..=99999)));
    assert!(!payload.covers_indexed_slot("part", &(1..=99999)));
    let encoder = generate_text_encoder(&ir, &entity, true).unwrap();
    assert_eq!(
        verify_codec(&ir, &entity, "text_frame_encoder", &encoder),
        CodecVerification::Verified
    );
    let rust = generate_text_frame(&ir, &entity, true).unwrap();
    let verify = |rust: &str| verify_codec(&ir, &entity, "text_frame_codec", rust);
    assert_eq!(verify(&rust), CodecVerification::Verified);
    assert_eq!(
        verify(&rust.replace(r#""part", 2, None"#, r#""part", 2, Some(5)"#)),
        CodecVerification::BehaviorFailed
    );
    check_generated(
        &rust,
        "indexed",
        r#"
        let frame = Message::parse(b"MEASURE -7 part3=run part2=hold\n").unwrap();
        assert_eq!(frame.field_1().as_str(), "-7");
        assert_eq!(frame.part()[&Integer::parse("2").unwrap()].as_str(), "hold");
        assert_eq!(frame.canonical_wire().as_deref(), Some("MEASURE -7 part2=hold part3=run\n"));
        assert!(Message::parse(b"MEASURE 4 part999999999999999999999999=run\n").is_ok());
        for malformed in [
            &b"measure 4 part2=hold\n"[..],
            b"MEASURE part2=hold\n",
            b"MEASURE part2=hold 4\n",
            b"MEASURE 4 part1=hold\n",
            b"MEASURE 4 part2x=hold\n",
            b"MEASURE 4 part2=Hold\n",
            b"MEASURE 4 part2=hold part02=run\n",
            b"MEASURE 4 excess=run\n",
            b"MEASURE 4 part2\n",
        ] {
            assert!(Message::parse(malformed).is_err(), "{malformed:?}");
        }
    "#,
    );
    let mut bounded = ir;
    let Finding::Reviewed {
        fact:
            Fact::Parameter {
                binding: Binding::IndexedKey { domain, .. },
                ..
            },
    } = &mut bounded.message_semantics.get_mut(&id).unwrap().finding
    else {
        unreachable!()
    };
    domain.maximum = Some(5);
    bounded
        .message_semantics
        .get_mut(&format!("{subject}:cardinality"))
        .unwrap()
        .finding = Finding::Reviewed {
        fact: Fact::Cardinality {
            message: subject.clone(),
            minimum: 1,
            maximum: 5,
        },
    };
    let bounded_payload = text_payload(&bounded, &subject).unwrap();
    assert!(bounded_payload.covers_indexed_slot("part", &(2..=5)));
    assert!(!bounded_payload.covers_indexed_slot("part", &(2..=6)));
}

#[test]
fn variant_lowering_dispatches_by_exact_key_and_rejects_fields_from_other_arms() {
    use crate::workflows::message_semantics::{PayloadVariant, VariantSelector};
    let (mut ir, entity) = fixture(
        &[
            ValueType::CanonicalEnumeration {
                values: BTreeSet::from(["R".into(), "W".into()]),
            },
            ValueType::LogicalInteger {},
        ],
        2,
    );
    let subject = message_formalization::subject(&entity);
    let selector = format!("{subject}:field_0");
    let body = format!("{subject}:field_1");
    for (id, name) in [(&selector, "action"), (&body, "amount")] {
        let Finding::Reviewed {
            fact: Fact::Parameter { binding, .. },
        } = &mut ir.message_semantics.get_mut(id).unwrap().finding
        else {
            unreachable!()
        };
        *binding = Binding::Key {
            name: name.into(),
            separator: "=".into(),
        };
        append_test_evidence(&mut ir, id, &format!("{name}=<value>"));
    }
    ir.message_semantics
        .remove(&format!("{subject}:payload_contract"));
    ir.message_semantics
        .remove(&format!("{subject}:cardinality"));
    let record = |fact| Record {
        evidence: BTreeSet::new(),
        requires: BTreeSet::new(),
        finding: Finding::Reviewed { fact },
    };
    let mut variants = Vec::new();
    for (label, params) in [
        ("R", BTreeSet::from([selector.clone()])),
        ("W", BTreeSet::from([selector.clone(), body.clone()])),
    ] {
        let cardinality = format!("{subject}:variant:{label}:cardinality");
        let contract = format!("{subject}:variant:{label}:payload_contract");
        ir.message_semantics.insert(
            cardinality.clone(),
            record(Fact::Cardinality {
                message: subject.clone(),
                minimum: params.len(),
                maximum: params.len(),
            }),
        );
        ir.message_semantics.insert(
            contract.clone(),
            record(Fact::PayloadContract {
                message: subject.clone(),
                parameters: params,
                cardinality,
            }),
        );
        variants.push(PayloadVariant {
            id: label.into(),
            contract: Some(contract),
            evidence: BTreeSet::new(),
            selector: VariantSelector::Value {
                parameter: selector.clone(),
                equals: Literal::Text(label.into()),
            },
        });
    }
    ir.message_semantics.insert(
        format!("{subject}:payload_alternatives"),
        record(Fact::PayloadAlternatives {
            message: subject,
            complete: true,
            variants,
        }),
    );
    let rust = generate_text_frame(&ir, &entity, true).unwrap();
    let verify = |rust: &str| verify_codec(&ir, &entity, "text_frame_codec", rust);
    assert_eq!(verify(&rust), CodecVerification::Verified);
    assert!(rust.contains(r#"Target::Named("action")"#));
    assert_eq!(
        verify(&rust.replace(r#"Target::Named("action")"#, r#"Target::Named("actionx")"#)),
        CodecVerification::BehaviorFailed
    );

    check_generated(
        &rust,
        "variants",
        r#"
        let read = Message::parse(b"MEASURE action=R\n").unwrap();
        assert!(matches!(read, Message::R(_)));
        assert_eq!(read.variant_id(), "R");
        let write = Message::parse(b"MEASURE amount=5 action=W\n").unwrap();
        assert!(matches!(write, Message::W(_)));
        assert_eq!(write.canonical_wire().as_deref(), Some("MEASURE action=W amount=5\n"));
        for malformed in [
            &b"MEASURE action=r\n"[..],
            b"MEASURE action=R amount=1\n",
            b"MEASURE action=W\n",
            b"MEASURE action=R action=W\n",
            b"MEASURE amount=5\n",
        ] {
            assert!(Message::parse(malformed).is_err(), "{malformed:?}");
        }
    "#,
    );
}

#[test]
fn conditional_named_fields_remain_required_or_forbidden_by_source_value() {
    use crate::workflows::message_semantics::Otherwise;
    let (mut ir, entity) = fixture(
        &[
            ValueType::CanonicalEnumeration {
                values: BTreeSet::from(["normal".into(), "override".into()]),
            },
            ValueType::LogicalInteger {},
        ],
        1,
    );
    let subject = message_formalization::subject(&entity);
    let selector = format!("{subject}:field_0");
    let strength = format!("{subject}:field_1");
    for (id, name) in [(&selector, "mode"), (&strength, "strength")] {
        let Finding::Reviewed {
            fact:
                Fact::Parameter {
                    binding,
                    presence,
                    default,
                    ..
                },
        } = &mut ir.message_semantics.get_mut(id).unwrap().finding
        else {
            unreachable!()
        };
        *binding = Binding::Key {
            name: name.into(),
            separator: "=".into(),
        };
        *default = None;
        if id == &strength {
            *presence = Presence::Conditional {
                when: Predicate::ParameterEquals {
                    parameter: selector.clone(),
                    value: Literal::Text("override".into()),
                },
                otherwise: Otherwise::Forbidden,
            };
        }
        if id == &strength {
            ir.message_semantics
                .get_mut(id)
                .unwrap()
                .requires
                .insert(selector.clone());
        }
        append_test_evidence(&mut ir, id, &format!("{name}=<value>"));
    }
    let encoder = generate_text_encoder(&ir, &entity, true).unwrap();
    assert_eq!(
        verify_codec(&ir, &entity, "text_frame_encoder", &encoder),
        CodecVerification::Verified
    );
    let rust = generate_text_frame(&ir, &entity, true).unwrap();
    let verify = |rust: &str| verify_codec(&ir, &entity, "text_frame_codec", rust);
    assert_eq!(verify(&rust), CodecVerification::Verified);
    assert!(rust.contains("!matched && self.strength.is_some()"));
    assert_eq!(
        verify(&rust.replace(
            "!matched && self.strength.is_some()",
            "false && self.strength.is_some()"
        )),
        CodecVerification::BehaviorFailed
    );
    check_generated(
        &rust,
        "conditional",
        r#"
        assert!(Message::parse(b"MEASURE mode=normal\n").is_ok());
        let chosen = Message::parse(b"MEASURE strength=-3 mode=override\n").unwrap();
        assert_eq!(chosen.strength().unwrap().as_str(), "-3");
        assert_eq!(Message::parse(b"MEASURE mode=override\n"), Err(ParseError::MissingValue));
        assert_eq!(Message::parse(b"MEASURE mode=normal strength=1\n"), Err(ParseError::InvalidValue));
        assert_eq!(Message::parse(b"MEASURE strength=2\n"), Err(ParseError::MissingValue));
    "#,
    );
}

#[test]
fn independent_encoder_checks_reject_compiling_wire_regressions() {
    let (mut ir, entity) = fixture(
        &[ValueType::LogicalInteger {}, ValueType::LogicalDecimal {}],
        1,
    );
    let Finding::Reviewed {
        fact:
            Fact::Framing {
                delimiters,
                field_separators,
                ..
            },
    } = &mut ir
        .message_semantics
        .get_mut(message_framing::RECORD)
        .unwrap()
        .finding
    else {
        panic!("expected framing contract");
    };
    *delimiters = vec!["\r\n".into()];
    *field_separators = vec!["\t".into()];
    let rust = generate_text_encoder(&ir, &entity, true).unwrap();
    let verify = |rust: &str| verify_codec(&ir, &entity, "text_frame_encoder", rust);
    assert!(verify(&rust) == CodecVerification::Verified);

    for (original, changed) in [
        ("MEASURE", "measure"),
        (r#"SEPARATOR: &str = "\t""#, r#"SEPARATOR: &str = " ""#),
        (r#"ENDING: &str = "\r\n""#, r#"ENDING: &str = "\n""#),
        (
            "!allow_short && self.field_1.is_none()",
            "false && self.field_1.is_none()",
        ),
        ("1 => message.field_2 = Some", "2 => message.field_2 = Some"),
        ("trim_end_matches('0')", "trim_end_matches('9')"),
    ] {
        assert!(rust.contains(original), "{original}");
        assert!(
            verify(&rust.replace(original, changed)) == CodecVerification::BehaviorFailed,
            "{original}"
        );
    }
    assert!(verify("invalid Rust") == CodecVerification::CompilationFailed);
}

#[test]
fn independent_codec_checks_source_wire_in_both_directions() {
    let (ir, entity) = fixture(
        &[ValueType::LogicalInteger {}, ValueType::LogicalDecimal {}],
        1,
    );
    let rust = generate_text_frame(&ir, &entity, true).unwrap();
    let verify = |rust: &str| verify_codec(&ir, &entity, "text_frame_codec", rust);
    assert_eq!(verify(&rust), CodecVerification::Verified);

    for (contract, mutation) in [
        ("MEASURE", "measure"),
        (
            r#"Decimal::parse_wire("0", SIGNED, FRACTION)"#,
            r#"Decimal::parse_wire("9", SIGNED, FRACTION)"#,
        ),
        (
            "const ALLOW_SHORT: bool = false",
            "const ALLOW_SHORT: bool = true",
        ),
        (
            "const IGNORE_TAIL: bool = false",
            "const IGNORE_TAIL: bool = true",
        ),
        (
            "input.strip_suffix(ending)",
            "input.strip_suffix(ending).or(Some(input))",
        ),
        ("tokens.next() != Some(selector)", "tokens.next().is_none()"),
    ] {
        assert!(rust.contains(contract), "{contract}");
        assert_eq!(
            verify(&rust.replace(contract, mutation)),
            CodecVerification::BehaviorFailed,
            "{contract}"
        );
    }
}

#[test]
fn explicit_wire_examples_check_the_codec_against_an_independent_source_vector() {
    fn examples(source: &str) -> Vec<FrameExample<'_>> {
        let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
        let tree = SourceTree::from_analysis(&analysis);
        let layout = crate::workflows::chunked_transform::logical_rows::reconstruct(&analysis);
        let mut builder = Builder::default();
        builder.structure(&tree, &layout, source).unwrap();
        frame_examples(&builder.finish(), source)
    }
    let source = concat!(
        "# Samples\n\n",
        "## Valid wire frame examples\n\n",
        "```text\nMEASURE -23\nmeasure 4\nMEASURED 15\n```\n\n",
        "## Examples\n\n",
        "```text\nMEASURE not-a-number\n```\n",
    );
    let (ir, entity) = fixture(&[ValueType::LogicalInteger {}], 1);
    let rust = generate_text_frame(&ir, &entity, true).unwrap();
    let (result, witnesses) =
        verify_codec_with_examples(&ir, &entity, "text_frame_codec", &rust, &examples(source));
    assert_eq!(result, CodecVerification::Verified);
    assert_eq!(
        witnesses
            .iter()
            .map(|span| &source[span.clone()])
            .collect::<Vec<_>>(),
        ["MEASURE -23"]
    );

    let contradiction = source.replace("MEASURE -23", "MEASURE -23.5");
    let (result, witnesses) = verify_codec_with_examples(
        &ir,
        &entity,
        "text_frame_codec",
        &rust,
        &examples(&contradiction),
    );
    assert_eq!(result, CodecVerification::BehaviorFailed);
    assert_eq!(&contradiction[witnesses[0].clone()], "MEASURE -23.5");
    assert_eq!(
        verify_codec(&ir, &entity, "text_frame_codec", &rust),
        CodecVerification::Verified
    );
}

#[test]
fn rust_name_collisions_keep_distinct_source_values() {
    let (ir, entity) = fixture(
        &[ValueType::CanonicalEnumeration {
            values: BTreeSet::from(["MODE".into(), "mode".into(), "self".into()]),
        }],
        1,
    );
    let rust = generate_text_frame(&ir, &entity, true).unwrap();
    check_generated(
        &rust,
        "identifier-collisions",
        r#"
        for (variant, wire) in [
            (MessageField1Value::Mode, "MODE"),
            (MessageField1Value::Mode2, "mode"),
            (MessageField1Value::SelfValue, "self"),
        ] {
            let frame = format!("MEASURE {wire}\n");
            let message = Message::new(variant).unwrap();
            assert_eq!(message.canonical_wire().as_deref(), Some(frame.as_str()));
            assert_eq!(Message::parse(frame.as_bytes()).unwrap(), message);
        }
        "#,
    );
}
