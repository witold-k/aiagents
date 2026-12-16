// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;
use crate::workflows::message_semantics::{Binding, PayloadDirection, Presence, ValueType};
use simplelexer::tablelexer::DocumentAnalysis;

const SOURCE: &str = r#"# Gauge interface

## Frame format

A frame is ASCII. The selector is the first field. End each frame with LF.
Spaces delimit fields. Printable, nonempty comments begin with a semicolon.

## Frame grammar

```text
<record>::=<selector><fields><comment><lf>
<fields>::=''|' '<value>
<value>::=<integer>
<integer>::='-'<digits>|<digits>
```

## Messages

`MEASURE` is sent by the gauge to the display and carries one integer in millimeters.

## Receiver rules

The receiver must ignore unexpected extra fields. It must reject a message with an absent required field.
"#;

#[test]
fn shared_wire_recovers_grammar_without_treating_missing_receive_rules_as_absent() {
    let (ir, _) = test_ir();
    let offer = Offer::new(&ir, SOURCE, SYNTAX_TARGET).unwrap();
    let mut issues = Vec::new();
    let review = offer.interpret_with(SYNTAX_TARGET, &mut issues, |prompt, context| {
        Ok::<_, ()>(match prompt {
            GRAMMAR => "{",
            RECOVER_GRAMMAR => r#"{"layout":"selector_then_delimited_fields","comment":"nonempty_printable_ascii","evidence":[2]}"#,
            INTEGER => "signed_decimal",
            COMPATIBILITY => r#"{"tail":"ignore","short":"reject","evidence":[2]}"#,
            RECEIVE_TAIL | RECEIVE_SHORT => "null",
            AUDIT_SHARED => {
                assert!(context.contains(r#""tail":null"#));
                assert!(context.contains(r#""short":null"#));
                assert!(!context.contains("The receiver must ignore"));
                r#"{"entailed":true}"#
            }
            _ => panic!("unexpected wire prompt"),
        }.into())
    }).unwrap();
    let syntax = &review.records[SYNTAX_RECORD];
    assert!(matches!(
        syntax.finding.supported_fact(),
        Some(Fact::TextWireSyntax {
            layout: Some(TextBodyLayout::SelectorThenDelimitedFields),
            comment: Some(CommentBody::NonemptyPrintableAscii),
            tail: None,
            short: None,
            ..
        })
    ));
    assert!(offer.supports_record(syntax));
    assert_eq!(
        issues,
        [
            "grammar/1/invalid_json",
            "receive_compatibility/1/invalid_evidence_reference",
            "trailing_fields/1/incomplete_response",
            "missing_fields/1/incomplete_response"
        ]
    );
}

#[test]
fn shared_wire_attempt_tracks_framing_changes_and_ignores_unrelated_records() {
    let (mut ir, entity) = test_ir();
    let fingerprint = |ir: &SemanticIr| {
        WireOffer::new(ir, SOURCE, SYNTAX_TARGET)
            .unwrap()
            .attempt_fingerprint(ir)
    };
    let original = fingerprint(&ir);
    let count = ir.message_semantics.len();
    let subject = message_formalization::subject(&entity);
    ir.message_semantics
        .get_mut(&format!("{subject}:cardinality"))
        .unwrap()
        .finding = Finding::Unknown {
        issue: "other entity work".into(),
    };
    assert_eq!(fingerprint(&ir), original);

    let Finding::Reviewed {
        fact: Fact::Framing { delimiters, .. },
    } = &mut ir
        .message_semantics
        .get_mut(message_framing::RECORD)
        .unwrap()
        .finding
    else {
        panic!("expected shared framing");
    };
    delimiters.push("\r\n".into());
    assert_eq!(ir.message_semantics.len(), count);
    assert_ne!(fingerprint(&ir), original);
}

#[test]
fn a_rejected_combined_wire_review_keeps_only_independently_reviewed_grammar() {
    let (ir, _) = test_ir();
    let offer = Offer::new(&ir, SOURCE, SYNTAX_TARGET).unwrap();
    let mut issues = Vec::new();
    let mut audits = 0;
    let review = offer.interpret_with(SYNTAX_TARGET, &mut issues, |prompt, context| {
        Ok::<_, ()>(match prompt {
            GRAMMAR => r#"{"layout":"selector_then_delimited_fields","comment":"nonempty_printable_ascii","evidence":[2]}"#,
            INTEGER => "signed_decimal",
            COMPATIBILITY => r#"{"tail":"ignore","short":"reject","evidence":[3]}"#,
            AUDIT_RECEIVE_PROPERTY => r#"{"entailed":false}"#,
            AUDIT_SHARED => {
                audits += 1;
                if audits == 1 {
                    assert!(context.contains("The receiver must ignore"));
                    r#"{"entailed":false}"#
                } else {
                    assert!(!context.contains("The receiver must ignore"));
                    assert!(context.contains(r#""tail":null"#));
                    r#"{"entailed":true}"#
                }
            }
            _ => panic!("unexpected wire prompt"),
        }.into())
    }).unwrap();
    assert_eq!(audits, 2);
    assert_eq!(
        issues,
        [
            "semantic_review/1/semantic_review_rejection",
            "trailing_fields_review/1/semantic_review_rejection",
            "missing_fields_review/1/semantic_review_rejection",
        ]
    );
    assert!(matches!(
        review.records[SYNTAX_RECORD].finding.supported_fact(),
        Some(Fact::TextWireSyntax {
            layout: Some(_),
            tail: None,
            short: None,
            ..
        })
    ));
}

#[test]
fn a_rejected_receive_bundle_can_preserve_one_independently_reviewed_rule() {
    let (ir, _) = test_ir();
    let offer = Offer::new(&ir, SOURCE, SYNTAX_TARGET).unwrap();
    let mut issues = Vec::new();
    let review = offer
        .interpret_with(SYNTAX_TARGET, &mut issues, |prompt, context| {
            Ok::<_, ()>(match prompt {
                GRAMMAR => {
                    r#"{"layout":"selector_then_delimited_fields","comment":"nonempty_printable_ascii","evidence":[2]}"#
                        .into()
                }
                INTEGER => "signed_decimal".into(),
                COMPATIBILITY => r#"{"tail":"ignore","short":"reject","evidence":[3]}"#.into(),
                AUDIT_SHARED => r#"{"entailed":false}"#.into(),
                AUDIT_RECEIVE_PROPERTY => serde_json::json!({
                    "entailed": context.contains(r#""tail":"ignore""#)
                        && context.contains(r#""short":null"#)
                        && context.contains("The receiver must ignore"),
                })
                .to_string(),
                _ => panic!("unexpected wire prompt"),
            })
        })
        .unwrap();
    assert!(matches!(
        review.records[SYNTAX_RECORD].finding.supported_fact(),
        Some(Fact::TextWireSyntax {
            tail: Some(TrailingFields::Ignore),
            short: None,
            ..
        })
    ));
    assert_eq!(
        issues,
        [
            "semantic_review/1/semantic_review_rejection",
            "missing_fields_review/1/semantic_review_rejection",
        ]
    );
}

fn test_ir() -> (SemanticIr, String) {
    let analysis = DocumentAnalysis::parse(SOURCE);
    let structure = SourceTree::from_analysis(&analysis);
    let tables = crate::workflows::chunked_transform::logical_rows::reconstruct(&analysis);
    let mut builder = Builder::default();
    builder.structure(&structure, &tables, SOURCE).unwrap();
    let row_start = SOURCE.find("`MEASURE`").unwrap();
    let declaration = DeclarationId(row_start + 1);
    let entity = format!("entity:{}", row_start + 1);
    let id = declaration_id(declaration);
    let span = row_start..row_start + SOURCE[row_start..].lines().next().unwrap().len();
    let row = builder.fragment(span, SOURCE).unwrap();
    let name = builder
        .fragment(row_start + 1..row_start + 8, SOURCE)
        .unwrap();
    builder.node(&entity, NodeData::Entity).unwrap();
    builder
        .node(
            &id,
            NodeData::Declaration {
                alternatives: vec![DeclarationAlternative {
                    name: "MEASURE".into(),
                    name_evidence: name,
                    declaration_evidence: row.clone(),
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
        &row,
        EdgeKind::Evidence {
            role: EvidenceRole::Declaration,
            declaration: Some(declaration),
        },
    );
    let section_start = SOURCE.find("## Frame format").unwrap();
    let grammar_start = SOURCE.find("## Frame grammar").unwrap();
    let messages_start = SOURCE.find("## Messages").unwrap();
    let intro = builder
        .fragment(section_start..grammar_start, SOURCE)
        .unwrap();
    let grammar = builder
        .fragment(grammar_start..messages_start, SOURCE)
        .unwrap();
    let rules_start = SOURCE.find("The receiver").unwrap();
    let rules = builder.fragment(rules_start..SOURCE.len(), SOURCE).unwrap();
    let graph = builder.finish();
    let mut ir = SemanticIr {
        schema_version: WIRE_MESSAGE_SCHEMA_VERSION,
        message_index: Some(message_projection::project(&graph)),
        graph,
        document: Document {
            name: "gauge.md".into(),
            source_fingerprint: extraction_fingerprint(SOURCE, &[]),
            source_bytes: SOURCE.len(),
        },
        message_semantics: BTreeMap::new(),
    };
    let subject = message_formalization::subject(&entity);
    let (operative, parameter, cardinality, contract) = (
        format!("{subject}:operative"),
        format!("{subject}:measurement"),
        format!("{subject}:cardinality"),
        format!("{subject}:payload_contract"),
    );
    let mut insert = |id: &str, fact, evidence: &[&str], requires: &[&str]| {
        let finding = if matches!(fact, Fact::Subject { .. }) {
            Finding::Structural { fact }
        } else {
            Finding::Reviewed { fact }
        };
        ir.message_semantics.insert(
            id.into(),
            Record {
                evidence: evidence.iter().map(|id| (*id).into()).collect(),
                requires: requires.iter().map(|id| (*id).into()).collect(),
                finding,
            },
        );
    };
    insert(
        &subject,
        Fact::Subject {
            entity: entity.clone(),
            direction: PayloadDirection::Outgoing,
        },
        &[&row],
        &[],
    );
    insert(
        &operative,
        Fact::OperativeDefinition {
            message: subject.clone(),
        },
        &[&row],
        &[&subject],
    );
    insert(
        &parameter,
        Fact::Parameter {
            message: subject.clone(),
            binding: Binding::Position { index: 0 },
            value: ValueType::LogicalInteger {},
            presence: Presence::Required {},
            unit: Some("millimeters".into()),
            default: None,
        },
        &[&row],
        &[&subject, &operative],
    );
    insert(
        &cardinality,
        Fact::Cardinality {
            message: subject.clone(),
            minimum: 1,
            maximum: 1,
        },
        &[&row],
        &[&subject, &operative],
    );
    insert(
        &contract,
        Fact::PayloadContract {
            message: subject.clone(),
            parameters: BTreeSet::from([parameter.clone()]),
            cardinality: cardinality.clone(),
        },
        &[&row],
        &[&subject, &operative, &parameter, &cardinality],
    );
    insert(
        message_framing::RECORD,
        Fact::Framing {
            encoding: "ASCII".into(),
            delimiters: vec!["\n".into()],
            field_separators: vec![" ".into()],
            comment_prefix: Some(";".into()),
        },
        &[&intro, &grammar],
        &[],
    );
    insert(
        SYNTAX_RECORD,
        Fact::TextWireSyntax {
            framing: message_framing::RECORD.into(),
            integer: Some(IntegerSyntax::SignedDecimal),
            tail: Some(TrailingFields::Ignore),
            short: Some(ShortMessage::Reject),
            layout: Some(TextBodyLayout::SelectorThenDelimitedFields),
            comment: Some(CommentBody::NonemptyPrintableAscii),
        },
        &[&grammar, &rules],
        &[message_framing::RECORD],
    );
    insert(
        &format!("{subject}:text_wire"),
        Fact::TextWireMessage {
            message: subject.clone(),
            syntax: SYNTAX_RECORD.into(),
            selector: "MEASURE".into(),
            sender: "gauge".into(),
            receiver: "display".into(),
            behavior: TextMessageBehavior::CodecOnly {},
        },
        &[&row, &intro],
        &[&subject, &contract, SYNTAX_RECORD],
    );
    (ir, entity)
}

#[test]
fn ready_and_deterministic_with_source_evidence_in_prepared_closure() {
    let (ir, entity) = test_ir();
    let json = serde_json::to_string(&ir).unwrap();
    let prepare = || {
        projected_message_task_with_policy(
            &json,
            SOURCE,
            "wire",
            std::slice::from_ref(&entity),
            false,
            false,
        )
        .unwrap()
    };
    let task: serde_json::Value = serde_json::from_str(&prepare()).unwrap();
    assert_eq!(
        task["requirements"][&entity]["message_behavior"],
        "not_applicable"
    );
    assert_eq!(task["ready"], true);
    assert!(task["nodes"].as_array().unwrap().iter().any(|node| {
        node["quote"]
            .as_str()
            .is_some_and(|text| text.starts_with("The receiver must ignore"))
    }));
    let generate = || generate_message_rust(&json, SOURCE, &entity, false).unwrap();
    let generated = generate();
    assert_eq!(generated, generate());
    assert!(generated.contains("SELECTOR: &str = \"MEASURE\""));
    assert!(generated.contains("ALLOW_SHORT: bool = false"));
}

#[test]
fn refuses_missing_policy_tampered_selector_and_unapproved_assurance() {
    let (mut ir, entity) = test_ir();
    let wire_id = record_id(&format!("wire:{entity}"));
    let Finding::Reviewed { fact } = &ir.message_semantics[&wire_id].finding else {
        unreachable!()
    };
    let finding = Finding::ModelSupported { fact: fact.clone() };
    ir.message_semantics.get_mut(&wire_id).unwrap().finding = finding;
    let json = serde_json::to_string(&ir).unwrap();
    assert!(generate_message_rust(&json, SOURCE, &entity, true).is_ok());
    assert!(
        generate_message_rust(&json, SOURCE, &entity, false)
            .unwrap_err()
            .contains("assurance")
            || generate_message_rust(&json, SOURCE, &entity, false)
                .unwrap_err()
                .contains("model-supported")
    );

    let mut tampered = serde_json::to_value(&ir).unwrap();
    tampered["message_semantics"][&wire_id]["finding"]["fact"]["selector"] = "FOREIGN".into();
    assert!(
        generate_message_rust(&tampered.to_string(), SOURCE, &entity, true)
            .unwrap_err()
            .contains("Invalid original evidence")
    );

    let Finding::Reviewed {
        fact: Fact::TextWireSyntax { tail, .. },
    } = &mut ir.message_semantics.get_mut(SYNTAX_RECORD).unwrap().finding
    else {
        unreachable!()
    };
    *tail = None;
    let json = serde_json::to_string(&ir).unwrap();
    assert!(
        generate_message_rust(&json, SOURCE, &entity, true)
            .unwrap_err()
            .contains("payload_error_behavior")
    );
}

#[test]
fn decimal_grammar_binds_the_fraction_to_the_integer_and_digit_rules() {
    let source = "<decimal> ::= <whole> '.' <natural> | <whole>\n\
                  <whole> ::= '-' <natural> | <natural>\n\
                  <natural> ::= <digit> | <digit><natural>";
    assert_eq!(
        decimal_separator(source, IntegerSyntax::SignedDecimal),
        Some(b'.')
    );
    let quoted_spaces = source.replace("'.'", "' . '");
    assert_eq!(
        decimal_separator(&quoted_spaces, IntegerSyntax::SignedDecimal),
        None
    );
    let incompatible = format!("{source}\n<whole> ::= '+' <natural> | <natural>");
    assert_eq!(
        decimal_separator(&incompatible, IntegerSyntax::SignedDecimal),
        None
    );
}
