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
fn comment_policy_changes_dependent_bindings_and_enforces_exact_comment_bytes() {
    let (mut ir, entity) = test_ir();
    let local_target = format!("wire:{entity}");
    let binding = |ir: &SemanticIr, target| {
        WireOffer::new(ir, SOURCE, target)
            .unwrap()
            .admission_fingerprint(ir)
    };
    let shared = binding(&ir, SYNTAX_TARGET);
    let dependent = binding(&ir, &local_target);
    let work = std::env::temp_dir().join(format!("aifix-comment-policy-{}", std::process::id()));
    std::fs::create_dir(&work).unwrap();
    for (policy, allows_empty) in [
        (CommentBody::NonemptyPrintableAscii, false),
        (CommentBody::PrintableAscii, true),
    ] {
        let Finding::Reviewed {
            fact: Fact::TextWireSyntax { comment, .. },
        } = &mut ir.message_semantics.get_mut(SYNTAX_RECORD).unwrap().finding
        else {
            panic!("expected shared text syntax");
        };
        *comment = Some(policy);
        assert_eq!(binding(&ir, SYNTAX_TARGET), shared);
        assert_eq!(binding(&ir, &local_target) == dependent, !allows_empty);
        let rust =
            generate_message_rust(&serde_json::to_string(&ir).unwrap(), SOURCE, &entity, false)
                .unwrap();
        let consumer = format!(
            r#"
fn main() {{
    assert!(Message::parse(b"MEASURE 7\n").is_ok());
    assert!(Message::parse(b"MEASURE 7;ok!\n").is_ok());
    assert_eq!(Message::parse(b"MEASURE 7;\n").is_ok(), {allows_empty});
    assert!(Message::parse(b"MEASURE 7;\x01\n").is_err());
    assert!(Message::parse(b"MEASURE 7;\x80\n").is_err());
}}
"#
        );
        std::fs::write(work.join("consumer.rs"), format!("{rust}\n{consumer}")).unwrap();
        let output = std::process::Command::new("rustc")
            .current_dir(&work)
            .args(["--edition=2024", "consumer.rs", "-o", "consumer"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            std::process::Command::new(work.join("consumer"))
                .status()
                .unwrap()
                .success()
        );
    }
    std::fs::remove_dir_all(&work).unwrap();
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

#[test]
fn source_first_receive_review_admits_only_the_supported_property_and_its_prose() {
    let (ir, _) = test_ir();
    let offer = Offer::new(&ir, SOURCE, SYNTAX_TARGET).unwrap();
    let current = Record {
        evidence: offer.cited(&[2]).unwrap(),
        requires: offer.requirements(),
        finding: Finding::ModelSupported {
            fact: Fact::TextWireSyntax {
                framing: message_framing::RECORD.into(),
                integer: Some(IntegerSyntax::SignedDecimal),
                layout: Some(TextBodyLayout::SelectorThenDelimitedFields),
                comment: Some(CommentBody::NonemptyPrintableAscii),
                short: None,
                tail: None,
            },
        },
    };
    let (context, _) = offer
        .receive_rule_context(ReceiveRule::Trailing, &current)
        .unwrap();
    let accepted = offer
        .review_receive_rule_with(
            ReceiveRule::Trailing,
            &current,
            &context,
            |prompt, context| {
                Ok::<_, ()>(
                    match prompt {
                        PROPOSE_RECEIVE_RULE => r#"{"short":null,"tail":"ignore","evidence":[3]}"#,
                        REVIEW_RECEIVE_RULE => {
                            assert!(
                                context
                                    .contains("The receiver must ignore unexpected extra fields.")
                            );
                            assert!(!context.contains("<record>::="));
                            r#"{"entailed":true}"#
                        }
                        _ => panic!("unexpected prompt"),
                    }
                    .into(),
                )
            },
        )
        .unwrap()
        .unwrap();
    let record = &accepted.records[SYNTAX_RECORD];
    assert_eq!(record.evidence, offer.cited(&[2, 3]).unwrap());
    assert!(matches!(
        record.finding.supported_fact(),
        Some(Fact::TextWireSyntax {
            tail: Some(TrailingFields::Ignore),
            short: None,
            ..
        })
    ));

    let (context, fingerprint) = offer
        .receive_rule_context(ReceiveRule::Short, record)
        .unwrap();
    assert_eq!(
        fingerprint,
        offer
            .receive_rule_context(ReceiveRule::Short, &current)
            .unwrap()
            .1
    );
    for (citation, verdict, reason) in [
        (2, None, "invalid_evidence_reference"),
        (99, None, "invalid_evidence_reference"),
        (
            3,
            Some(r#"{"entailed":false}"#),
            "semantic_review_rejection",
        ),
    ] {
        let result = offer
            .review_receive_rule_with(ReceiveRule::Short, record, &context, |prompt, _| {
                Ok::<_, ()>(match prompt {
                    PROPOSE_RECEIVE_RULE => serde_json::json!({
                        "tail": null, "short": "reject", "evidence":[citation],
                    })
                    .to_string(),
                    REVIEW_RECEIVE_RULE => {
                        verdict.expect("invalid references must skip review").into()
                    }
                    _ => panic!("unexpected prompt"),
                })
            })
            .unwrap();
        assert_eq!(result.err(), Some(reason));
    }
}

fn test_ir() -> (SemanticIr, String) {
    test_ir_for(SOURCE)
}

fn test_ir_for(source: &str) -> (SemanticIr, String) {
    test_ir_for_name(source, "MEASURE")
}

fn test_ir_for_name(source: &str, label: &str) -> (SemanticIr, String) {
    let analysis = DocumentAnalysis::parse(source);
    let structure = SourceTree::from_analysis(&analysis);
    let tables = crate::workflows::chunked_transform::logical_rows::reconstruct(&analysis);
    let mut builder = Builder::default();
    builder.structure(&structure, &tables, source).unwrap();
    let row_start = source.find(&format!("`{label}`")).unwrap();
    let declaration = DeclarationId(row_start + 1);
    let entity = format!("entity:{}", row_start + 1);
    let id = declaration_id(declaration);
    let span = row_start..row_start + source[row_start..].lines().next().unwrap().len();
    let row = builder.fragment(span, source).unwrap();
    let name = builder
        .fragment(row_start + 1..row_start + 1 + label.len(), source)
        .unwrap();
    builder.node(&entity, NodeData::Entity).unwrap();
    builder
        .node(
            &id,
            NodeData::Declaration {
                alternatives: vec![DeclarationAlternative {
                    name: label.into(),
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
    let section_start = source.find("## Frame format").unwrap();
    let grammar_start = source.find("## Frame grammar").unwrap();
    let messages_start = source
        .find("## Messages")
        .or_else(|| source.find("## Message Types"))
        .unwrap();
    let intro = builder
        .fragment(section_start..grammar_start, source)
        .unwrap();
    let grammar = builder
        .fragment(grammar_start..messages_start, source)
        .unwrap();
    let rules_start = source.find("The receiver").unwrap();
    let rules = builder.fragment(rules_start..source.len(), source).unwrap();
    let graph = builder.finish();
    let mut ir = SemanticIr {
        position_reviews: None,
        schema_version: WIRE_MESSAGE_SCHEMA_VERSION,
        message_index: Some(message_projection::project(&graph)),
        graph,
        document: Document {
            name: "gauge.md".into(),
            source_fingerprint: extraction_fingerprint(source, &[]),
            source_bytes: source.len(),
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
            selector: label.into(),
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
fn explicit_scope_keeps_its_master_tests_and_qualified_source_after_returning() {
    let (ir, entity) = test_ir();
    let input = serde_json::to_string(&ir).unwrap();
    let path = std::env::temp_dir().join(format!(
        "aiagents-explicit-production-{}",
        std::process::id()
    ));
    std::fs::create_dir(&path).unwrap();
    let generate =
        || generate_scoped_message_crate(&input, SOURCE, &entity, "wire", false, None, &path);
    let product = generate().unwrap();
    let batch: serde_json::Value =
        serde_json::from_slice(&std::fs::read(path.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(batch["explicit_selection"]["scope"], "wire");
    assert_eq!(batch["counts"]["independently_verified_scopes"], 1);
    let artifact = &batch["messages"][&entity]["scopes"]["wire"]["artifact"];
    assert_eq!(artifact["verified_crate"], batch["cargo_crate"]["path"]);
    assert_eq!(
        product.source,
        std::fs::read_to_string(path.join(artifact["file"].as_str().unwrap())).unwrap()
    );
    assert!(
        product
            .crate_path
            .join(artifact["qualified_scope"]["test"].as_str().unwrap())
            .is_file()
    );
    assert!(path.join("master/manifest.json").is_file());
    std::fs::write(path.join("local-notes.txt"), "keep").unwrap();
    assert_eq!(generate().unwrap().crate_path, product.crate_path);
    assert_eq!(
        std::fs::read_to_string(path.join("local-notes.txt")).unwrap(),
        "keep"
    );
    std::fs::remove_dir_all(path).unwrap();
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

#[test]
fn codec_applicability_can_be_reviewed_before_payload_completion() {
    let (mut ir, entity) = test_ir();
    let subject = message_formalization::subject(&entity);
    let target = format!("{CODEC_PREFIX}{entity}");
    let payload = ir
        .message_semantics
        .remove(&format!("{subject}:payload_contract"))
        .unwrap();
    let wire = WireOffer::new(&ir, SOURCE, &target).unwrap();
    assert!(wire.has_dependencies());
    let fingerprint = wire.attempt_fingerprint(&ir);
    let WireOffer::Text(offer) = wire else {
        panic!("expected text");
    };
    let citation = |spans: &BTreeSet<RangeKey>| {
        offer
            .excerpts
            .iter()
            .position(|span| spans.contains(&key(span)))
            .unwrap()
            + 1
    };
    let response = serde_json::json!({
        "selector": "MEASURE",
        "evidence": [citation(&offer.framing_excerpts), citation(&offer.declarations)],
    })
    .to_string();
    let review = offer
        .interpret_with(&target, &mut Vec::new(), |prompt, _| {
            Ok::<_, ()>(match prompt {
                CODEC_USE => response.clone(),
                CODEC_AUDIT => r#"{"entailed":true}"#.into(),
                _ => panic!("unexpected wire prompt"),
            })
        })
        .unwrap();
    let record = &review.records[&record_id(&target)];
    assert!(record.requires.contains(&format!("{subject}:operative")));
    assert!(
        !record
            .requires
            .contains(&format!("{subject}:payload_contract"))
    );
    assert!(offer.supports_record(record));
    ir.message_semantics.extend(review.records);
    assert!(message_wire_rust::generate_text_frame(&ir, &entity, true).is_err());
    ir.message_semantics
        .insert(format!("{subject}:payload_contract"), payload);
    assert_eq!(
        WireOffer::new(&ir, SOURCE, &target)
            .unwrap()
            .attempt_fingerprint(&ir),
        fingerprint
    );
    ir.message_semantics.remove(&format!("{subject}:operative"));
    let wire = WireOffer::new(&ir, SOURCE, &target).unwrap();
    assert!(!wire.has_dependencies());
    assert_ne!(wire.attempt_fingerprint(&ir), fingerprint);
}

#[test]
fn an_exact_typed_discriminator_can_skip_proposal_but_still_requires_applicability_review() {
    let (mut ir, entity) = test_ir();
    let target = format!("{CODEC_PREFIX}{entity}");
    let binding = |ir: &SemanticIr| {
        WireOffer::new(ir, SOURCE, &target)
            .unwrap()
            .attempt_fingerprint(ir)
    };
    let initial = binding(&ir);
    let name = SOURCE.find("`MEASURE`").unwrap() + 1;
    let assessment = |at| {
        serde_json::from_value(serde_json::json!({
            "status": "model_supported",
            "proposal": {"encoding":"text","token":"MEASURE","evidence":evidence_id(&(at..at + 7))},
            "value": {"kind":"text","value":"MEASURE"}
        }))
        .unwrap()
    };
    ir.message_index
        .as_mut()
        .unwrap()
        .get_mut(&entity)
        .unwrap()
        .wire_discriminator = Some(assessment(name));
    assert_ne!(binding(&ir), initial);
    let offer = Offer::new(&ir, SOURCE, &target).unwrap();
    assert_eq!(
        offer.verified_codec_candidate().unwrap().selector,
        "MEASURE"
    );
    for entailed in [false, true] {
        let review = offer
            .interpret_with(&target, &mut Vec::new(), |prompt, context| {
                assert_eq!(prompt, CODEC_AUDIT);
                assert!(context.contains("carries one integer in millimeters"));
                assert!(context.contains("MEASURE"));
                Ok::<_, ()>(serde_json::json!({"entailed":entailed}).to_string())
            })
            .unwrap();
        assert_eq!(review.records.contains_key(&record_id(&target)), entailed);
    }
    ir.message_index
        .as_mut()
        .unwrap()
        .get_mut(&entity)
        .unwrap()
        .wire_discriminator = Some(assessment(name + 1));
    assert_eq!(binding(&ir), initial);
}

#[test]
fn admitting_framing_and_syntax_reactivates_wire_offers_for_existing_local_semantics() {
    let (mut ir, entity) = test_ir();
    let subject = message_formalization::subject(&entity);
    let payload = ir.message_semantics[&format!("{subject}:payload_contract")].clone();
    let target = format!("{CODEC_PREFIX}{entity}");
    let framing = ir
        .message_semantics
        .remove(message_framing::RECORD)
        .unwrap();
    let syntax = ir.message_semantics.remove(SYNTAX_RECORD).unwrap();
    ir.message_semantics.remove(&format!("{subject}:text_wire"));

    assert!(
        WireOffer::new(&ir, SOURCE, SYNTAX_TARGET).is_none_or(|offer| !offer.has_dependencies())
    );
    assert!(WireOffer::new(&ir, SOURCE, &target).is_none_or(|offer| !offer.has_dependencies()));
    assert!(message_wire_rust::generate_text_frame(&ir, &entity, true).is_err());

    ir.message_semantics
        .insert(message_framing::RECORD.into(), framing);
    assert!(
        WireOffer::new(&ir, SOURCE, SYNTAX_TARGET)
            .unwrap()
            .has_dependencies()
    );
    assert!(WireOffer::new(&ir, SOURCE, &target).is_none_or(|offer| !offer.has_dependencies()));
    ir.message_semantics.insert(SYNTAX_RECORD.into(), syntax);
    assert!(
        WireOffer::new(&ir, SOURCE, &target)
            .unwrap()
            .has_dependencies()
    );
    assert_eq!(
        ir.message_semantics[&format!("{subject}:payload_contract")],
        payload
    );
    assert!(message_wire_rust::generate_text_frame(&ir, &entity, true).is_err());
}

#[test]
fn shared_packet_payload_does_not_assign_a_text_message_to_the_packet_format() {
    const PACKET: &str =
        "The packet Payload Length field counts the ASCII payload and its terminating 0x00 byte.";
    let source = format!("{SOURCE}\n## Binary packet interface\n\n{PACKET}\n");
    let (mut ir, entity) = test_ir_for(&source);
    let text_target = format!("{CODEC_PREFIX}{entity}");
    let fingerprint = WireOffer::new(&ir, &source, &text_target)
        .unwrap()
        .attempt_fingerprint(&ir);
    let start = source.find(PACKET).unwrap();
    let packet = WireOffer::new(&ir, &source, message_packet_payload::TARGET).unwrap();
    let fact = Fact::LengthDelimitedPayload {
        encoding: "ASCII".into(),
        terminator: 0,
        length_includes_terminator: true,
    };
    let evidence = [start + PACKET.len(), source.len()]
        .into_iter()
        .map(|end| format!("evidence:{start}:{end}"))
        .find(|id| {
            packet.supports_record(&Record {
                evidence: BTreeSet::from([id.clone()]),
                requires: BTreeSet::new(),
                finding: Finding::Reviewed { fact: fact.clone() },
            })
        })
        .unwrap();
    ir.message_semantics.insert(
        message_packet_payload::RECORD.into(),
        Record {
            evidence: BTreeSet::from([evidence]),
            requires: BTreeSet::new(),
            finding: Finding::Reviewed { fact },
        },
    );
    let text = WireOffer::new(&ir, &source, &text_target).unwrap();
    assert!(text.has_dependencies());
    assert_eq!(text.attempt_fingerprint(&ir), fingerprint);
    let packet_target = format!("{}{entity}", message_packet_payload::PREFIX);
    assert!(WireOffer::new(&ir, &source, &packet_target).is_none());
    assert!(message_wire_rust::generate_text_frame(&ir, &entity, true).is_err());
}

#[test]
fn legacy_shared_attempts_reopen_only_for_an_unanswered_boolean_audit() {
    assert!(missed_shared_audit_retry(
        "grammar/1/invalid_json,grammar_only_review/1/incomplete_response"
    ));
    for exhausted in [
        "grammar/1/incomplete_response",
        "semantic_review/1/semantic_review_rejection",
        "proposal/1/invalid_evidence_reference",
        "no_admissible_result",
    ] {
        assert!(!missed_shared_audit_retry(exhausted));
    }
}

#[test]
fn null_shared_wire_verdict_is_an_unanswered_boolean_review() {
    let (ir, _) = test_ir();
    let offer = Offer::new(&ir, SOURCE, SYNTAX_TARGET).unwrap();
    let mut issues = Vec::new();
    let mut retries = 0;
    let review = offer.interpret_with(SYNTAX_TARGET, &mut issues, |prompt, context| {
        Ok::<_, ()>(match prompt {
            GRAMMAR => r#"{"layout":"selector_then_delimited_fields","comment":"nonempty_printable_ascii","evidence":[2]}"#,
            INTEGER => "signed_decimal",
            COMPATIBILITY => r#"{"tail":"ignore","short":"reject","evidence":[3]}"#,
            AUDIT_SHARED => "null",
            RECOVER_SYNTAX_AUDIT => {
                retries += 1;
                assert!(context.contains(AUDIT_SHARED));
                assert!(context.contains("The receiver must ignore"));
                assert!(context.contains(r#""layout":"selector_then_delimited_fields""#));
                r#"{"entailed":true}"#
            }
            _ => "null",
        }.into())
    }).unwrap();
    assert_eq!(retries, 1);
    assert_eq!(issues, ["semantic_review/1/incomplete_response"]);
    assert!(offer.supports_record(&review.records[SYNTAX_RECORD]));
}

#[test]
fn malformed_wire_audits_retry_but_rejected_receive_rules_stay_unverified() {
    let (ir, _) = test_ir();
    let offer = Offer::new(&ir, SOURCE, SYNTAX_TARGET).unwrap();
    let mut issues = Vec::new();
    let mut constrained = 0;
    let review = offer.interpret_with(SYNTAX_TARGET, &mut issues, |prompt, context| {
        Ok::<_, ()>(match prompt {
            GRAMMAR => r#"{"layout":"selector_then_delimited_fields","comment":"nonempty_printable_ascii","evidence":[2]}"#,
            INTEGER => "signed_decimal",
            COMPATIBILITY => r#"{"tail":"ignore","short":"reject","evidence":[3]}"#,
            AUDIT_SHARED => "{",
            AUDIT_RECEIVE_PROPERTY => r#"{"entailed":false}"#,
            RECOVER_SYNTAX_AUDIT => {
                constrained += 1;
                if constrained == 1 {
                    assert!(context.contains("The receiver must ignore"));
                    "{"
                } else {
                    assert!(!context.contains("The receiver must ignore"));
                    assert!(context.contains(r#""tail":null"#));
                    assert!(context.contains(r#""short":null"#));
                    r#"{"entailed":true}"#
                }
            }
            _ => panic!("unexpected wire prompt: {prompt}"),
        }.into())
    }).unwrap();
    assert_eq!(constrained, 2);
    assert_eq!(
        issues,
        [
            "semantic_review/1/invalid_json",
            "semantic_review/2/invalid_json",
            "trailing_fields_review/1/semantic_review_rejection",
            "missing_fields_review/1/semantic_review_rejection",
            "grammar_only_review/1/invalid_json",
        ]
    );
    let record = &review.records[SYNTAX_RECORD];
    assert!(offer.supports_record(record));
    assert!(matches!(
        record.finding.supported_fact(),
        Some(Fact::TextWireSyntax {
            tail: None,
            short: None,
            ..
        })
    ));
}

#[test]
fn rejected_wire_syntax_can_recover_only_properties_supported_by_verified_repairs() {
    let source = SOURCE.replace(
        "<value>::=<integer>",
        "<value>::=<integer>\n<comment_char>::='x'|y'",
    );
    let (ir, _) = test_ir_for(&source);
    let offer = Offer::new(&ir, &source, SYNTAX_TARGET).unwrap();
    for (verify_edit, verify_property) in [(false, false), (true, false), (true, true)] {
        let mut issues = Vec::new();
        let review = offer.interpret_with(SYNTAX_TARGET, &mut issues, |prompt, context| {
            Ok::<_, ()>(match prompt {
                GRAMMAR => r#"{"layout":"selector_then_delimited_fields","comment":"nonempty_printable_ascii","evidence":[2]}"#.into(),
                INTEGER => "signed_decimal".into(),
                COMPATIBILITY => r#"{"tail":null,"short":null,"evidence":[3]}"#.into(),
                RECEIVE_TAIL | RECEIVE_SHORT => "null".into(),
                AUDIT_SHARED => r#"{"entailed":false}"#.into(),
                message_framing::RECONSTRUCT_SEPARATOR_RULE => {
                    let request: serde_json::Value = serde_json::from_str(context).unwrap();
                    assert_eq!(request["rule"], "<comment_char>");
                    assert_eq!(request["candidates"][0]["expression"], "'x'|'y'");
                    serde_json::json!({"rule":"<comment_char>","reconstructed":"'x'|'y'","evidence":[2],"entailed":verify_edit}).to_string()
                }
                REPAIRED_GRAMMAR => {
                    assert!(verify_edit);
                    assert!(context.contains("<comment_char>::="));
                    r#"{"layout":null,"comment":"nonempty_printable_ascii","evidence":[2]}"#.into()
                }
                AUDIT_REPAIRED_GRAMMAR => {
                    assert!(context.contains("source_byte_offset"));
                    assert!(context.contains(r#""tail":null"#));
                    serde_json::json!({"entailed":verify_property}).to_string()
                }
                _ => panic!("unexpected wire prompt: {prompt}"),
            })
        }).unwrap();
        if verify_property {
            let record = &review.records[SYNTAX_RECORD];
            assert!(offer.supports_record(record));
            assert!(matches!(
                record.finding.supported_fact(),
                Some(Fact::TextWireSyntax {
                    comment: Some(CommentBody::NonemptyPrintableAscii),
                    layout: None,
                    integer: None,
                    tail: None,
                    short: None,
                    ..
                })
            ));
            let provenance = issues
                .iter()
                .find_map(|issue| issue.strip_prefix("verified_wire_grammar_repairs/"))
                .unwrap();
            let edits: serde_json::Value = serde_json::from_str(provenance).unwrap();
            let position = edits[0]["candidate"]["source_byte_offset"]
                .as_u64()
                .unwrap() as usize;
            assert_eq!(&source[position..position + 2], "y'");
        } else {
            assert!(review.records.is_empty());
        }
    }
}

#[test]
fn exact_catalogue_selector_and_literal_grammar_reuse_admitted_evidence_without_inference() {
    let source = SOURCE
        .replace(
            "<fields>::=",
            "<selector>::='MEASURE'|'Measure'\n<fields>::=",
        )
        .replace(
            "`MEASURE` is sent",
            "| Selector | Definition |\n| --- | --- |\n| `MEASURE` | is sent",
        );
    let (mut ir, entity, header) = reviewed_selector(&source, "MEASURE");
    let target = format!("{CODEC_PREFIX}{entity}");
    let offer = Offer::new(&ir, &source, &target).unwrap();
    let mut issues = Vec::new();
    let review = offer
        .interpret_with::<()>(&target, &mut issues, |prompt, _| {
            panic!("source proof should resolve this binding without a request: {prompt}")
        })
        .unwrap();
    let record = &review.records[&record_id(&target)];
    assert!(matches!(
        record.finding.supported_fact(),
        Some(Fact::TextWireUse { selector, .. }) if selector == "MEASURE"
    ));
    assert!(record.evidence.contains(&header));
    let assessment = &ir.message_index.as_ref().unwrap()[&entity].wire_discriminator;
    assert!(
        matches!(assessment, Some(message_identifier::IdentifierAssessment::ModelSupported { proposal, .. })
        if record.evidence.contains(&proposal.evidence))
    );
    assert_eq!(issues, ["selector_propagated_from_catalogue_and_grammar"]);
    offer.bind(&target, &review).unwrap();
    let mut changed = record.clone();
    changed.evidence.remove(&header);
    assert!(!offer.supports_record(&changed));

    ir.message_index
        .as_mut()
        .unwrap()
        .get_mut(&entity)
        .unwrap()
        .wire_discriminator = None;
    let offer = Offer::new(&ir, &source, &target).unwrap();
    let review = offer.interpret_with::<()>(&target, &mut Vec::new(), |prompt, _| {
        panic!("a closed literal grammar also proves the selector without a prior proposal: {prompt}")
    }).unwrap();
    assert!(
        matches!(review.records[&record_id(&target)].finding.supported_fact(),
            Some(Fact::TextWireUse { selector, .. }) if selector == "MEASURE"
        )
    );
}

fn reviewed_selector(source: &str, label: &str) -> (SemanticIr, String, String) {
    let (mut ir, entity) = test_ir_for_name(source, label);
    let entry = ir.message_index.as_mut().unwrap().get_mut(&entity).unwrap();
    let mut evidence = None;
    for node in &mut ir.graph.nodes {
        if entry.declarations.contains(&node.id)
            && let NodeData::Declaration { alternatives, .. } = &mut node.data
        {
            alternatives[0].origin = DeclarationOrigin::ReviewedOriginalCatalogue;
            evidence = Some(alternatives[0].name_evidence.clone());
        }
    }
    let evidence = evidence.unwrap();
    let header = ir
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.data {
            NodeData::Evidence { quote, .. } if quote == "Selector" => Some(node.id.clone()),
            _ => None,
        })
        .unwrap();
    entry.wire_discriminator = Some(
        serde_json::from_value(serde_json::json!({
            "status": "model_supported",
            "proposal": {"encoding": "text", "token": label, "evidence": evidence},
            "value": {"kind": "text", "value": label},
            "header_evidence": &header,
        }))
        .unwrap(),
    );
    (ir, entity, header)
}

#[test]
fn reviewed_selector_column_can_reuse_an_explicit_first_field_rule() {
    let source = SOURCE
        .replace(
            "The selector is the first field.",
            "The first field is a message type, a single alphabetic character.",
        )
        .replace(
            "`MEASURE` is sent",
            "| Selector | Definition |\n| --- | --- |\n| `M` | is sent",
        );
    let (mut ir, entity, header) = reviewed_selector(&source, "M");
    let target = format!("{CODEC_PREFIX}{entity}");
    let offer = Offer::new(&ir, &source, &target).unwrap();
    let review = offer
        .interpret_with::<()>(&target, &mut Vec::new(), |prompt, _| {
            panic!("the already reviewed column and source rule should suffice: {prompt}")
        })
        .unwrap();
    let record = &review.records[&record_id(&target)];
    assert!(record.evidence.contains(&header));
    assert!(
        record
            .evidence
            .iter()
            .any(|id| ir.graph.nodes.iter().any(|node| {
                node.id == *id
                    && matches!(&node.data, NodeData::Evidence { quote, .. }
            if quote.contains("a single alphabetic character"))
            }))
    );
    ir.message_index
        .as_mut()
        .unwrap()
        .get_mut(&entity)
        .unwrap()
        .wire_discriminator = None;
    assert!(
        Offer::new(&ir, &source, &target)
            .unwrap()
            .derived_codec_record()
            .is_none()
    );
}

#[test]
fn first_field_grammar_requires_an_exact_literal_and_a_unique_root() {
    let grammar = "<frame>::=<type><body>\n<type>::='READ'|'read'\n<body>::=''\n";
    assert!(message_framing::bnf_declares_first_literal(grammar, "READ"));
    assert!(message_framing::bnf_declares_first_literal(grammar, "read"));
    assert!(!message_framing::bnf_declares_first_literal(
        grammar, "Read"
    ));
    let numeric = "<frame>::=<type><body>\n<type>::='0'\n<body>::=''\n";
    assert!(message_framing::bnf_declares_first_literal(numeric, "0"));
    assert!(!message_framing::bnf_declares_first_literal(numeric, "O"));
    assert!(!message_framing::bnf_declares_first_literal(
        &format!("{grammar}<another>::='READ'\n"),
        "READ"
    ));
    assert!(!message_framing::bnf_declares_first_literal(
        &grammar.replace("<type><body>", "<body><type>"),
        "READ"
    ));
}

#[test]
fn the_shared_message_type_role_binds_a_reviewed_catalogue_even_without_a_selector_proposal() {
    for (column, expected) in [("Type", true), ("Parameter Count", false)] {
        let source = SOURCE
            .replace(
                "The selector is the first field.",
                "The first field is a message type, a single alphabetic character.",
            )
            .replace("## Messages", "## Message Types, Sender (Gauge)")
            .replace(
                "`MEASURE` is sent",
                &format!("| {column} | Definition |\n| --- | --- |\n| `M` | is sent"),
            );
        let (mut ir, entity) = test_ir_for_name(&source, "M");
        for node in &mut ir.graph.nodes {
            if let NodeData::Declaration { alternatives, .. } = &mut node.data {
                alternatives[0].origin = DeclarationOrigin::ReviewedOriginalCatalogue;
            }
        }
        let target = format!("{CODEC_PREFIX}{entity}");
        let offer = Offer::new(&ir, &source, &target).unwrap();
        let record = offer.derived_codec_record();
        assert_eq!(record.is_some(), expected);
        if let Some(record) = record {
            assert!(
                matches!(record.finding.supported_fact(), Some(Fact::TextWireUse { selector, .. }) if selector == "M")
            );
            assert!(record.evidence.iter().any(|id| ir.graph.nodes.iter().any(|node| {
                node.id == *id && matches!(&node.data, NodeData::Evidence { quote, .. } if quote == column)
            })));
            assert!(
                record
                    .evidence
                    .iter()
                    .any(|id| offer.excerpts.iter().any(|span| {
                        evidence_id(span) == *id
                            && &source[span.clone()] == "## Message Types, Sender (Gauge)"
                    }))
            );
        }
    }
}

#[test]
fn exact_declaration_and_shared_grammar_can_recover_from_a_rejected_literal_interpretation() {
    use message_identifier::{IdentifierAssessment, IdentifierIssue, LiteralRole, SourceRole};
    let source = SOURCE
        .replace(
            "The selector is the first field.",
            "The first field is a message type, a single alphabetic character.",
        )
        .replace("## Messages", "## Message Types, Sender (Gauge)")
        .replace(
            "`MEASURE` is sent",
            "| Type | Definition |\n| --- | --- |\n| `m` | is sent",
        );
    let (mut ir, entity) = test_ir_for_name(&source, "m");
    for node in &mut ir.graph.nodes {
        if let NodeData::Declaration { alternatives, .. } = &mut node.data {
            alternatives[0].origin = DeclarationOrigin::ReviewedOriginalCatalogue;
        }
    }
    let target = format!("{CODEC_PREFIX}{entity}");
    for (issue, allowed) in [
        (
            IdentifierIssue::WireMeaning {
                role: LiteralRole::Count,
            },
            true,
        ),
        (IdentifierIssue::InvalidLiteralEvidence, true),
        (
            IdentifierIssue::WireMeaning {
                role: LiteralRole::Conditional,
            },
            false,
        ),
        (IdentifierIssue::AmbiguousRowWitness, false),
        (
            IdentifierIssue::SourceAuthority {
                role: SourceRole::Reserved,
                evidence: None,
            },
            false,
        ),
    ] {
        let assessment = IdentifierAssessment::Unresolved { issue };
        ir.message_index
            .as_mut()
            .unwrap()
            .get_mut(&entity)
            .unwrap()
            .wire_discriminator = Some(assessment.clone());
        let offer = Offer::new(&ir, &source, &target).unwrap();
        let derived = offer.derived_codec_record();
        assert_eq!(derived.is_some(), allowed, "{assessment:?}");
        if let Some(record) = derived {
            assert!(
                matches!(record.finding.supported_fact(), Some(Fact::TextWireUse { selector, .. }) if selector == "m")
            );
        }
        assert_eq!(
            ir.message_index.as_ref().unwrap()[&entity].wire_discriminator,
            Some(assessment)
        );
    }
}

#[test]
fn an_explicit_local_endpoint_heading_adds_direction_to_the_codec_binding() {
    let source = SOURCE
        .replace("## Messages", "## Messages from gauge to display")
        .replace("<fields>::=", "<selector>::='MEASURE'\n<fields>::=")
        .replace(
            "`MEASURE` is sent",
            "| Selector | Definition |\n| --- | --- |\n| `MEASURE` | is sent",
        );
    let (ir, entity, _) = reviewed_selector(&source, "MEASURE");
    let target = format!("{CODEC_PREFIX}{entity}");
    let offer = Offer::new(&ir, &source, &target).unwrap();
    let mut record = offer.derived_codec_record().unwrap();
    let Finding::ModelSupported {
        fact: Fact::TextWireUse {
            direction: Some(direction),
            ..
        },
    } = &mut record.finding
    else {
        panic!("missing local endpoint evidence");
    };
    assert_eq!(direction.sender, "gauge");
    assert_eq!(direction.receiver, "display");
    std::mem::swap(&mut direction.sender, &mut direction.receiver);
    assert!(!offer.supports_record(&record));
}

#[test]
fn saved_ir_can_recover_a_source_codec_binding_without_provider_state() {
    let source = SOURCE
        .replace("<fields>::=", "<selector>::='MEASURE'\n<fields>::=")
        .replace(
            "`MEASURE` is sent",
            "| Selector | Definition |\n| --- | --- |\n| `MEASURE` | is sent",
        );
    let (mut ir, entity, _) = reviewed_selector(&source, "MEASURE");
    let target = format!("{CODEC_PREFIX}{entity}");
    let id = record_id(&target);
    let reviews = source_codec_reviews(&ir, &source);
    assert_eq!(reviews.len(), 1);
    assert!(matches!(
        reviews[&target].records[&id].finding.supported_fact(),
        Some(Fact::TextWireUse { selector, .. }) if selector == "MEASURE"
    ));
    ir.apply_formalization(&reviews, &source).unwrap();
    assert!(source_codec_reviews(&ir, &source).is_empty());
}

#[test]
fn the_period_binds_to_the_local_report_and_case_sensitive_controller_only() {
    for (definition, expected) in [
        (
            "Status.Remote sends this immediately on change, or periodically. The period is set by the SetRate command from the host.\"Off\" has a separate meaning.",
            Some("SetRate"),
        ),
        (
            "Remote sends this to host periodically. The period is set by the RATE command from the host.",
            Some("RATE"),
        ),
        (
            "Remote sends another report periodically. The period is set by the RATE command from the host.",
            None,
        ),
        (
            "Example: Remote sends this periodically. The period is set by the RATE command from the host.",
            None,
        ),
        (
            "Remote sends this periodically. Another process runs periodically. The period is set by the RATE command from the host.",
            None,
        ),
        (
            "Remote never sends this periodically. The period is set by the RATE command from the host.",
            None,
        ),
    ] {
        assert_eq!(
            local_report_period_controller(definition),
            expected,
            "{definition}"
        );
    }
}
