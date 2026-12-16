// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

const SOURCE: &str = "## Transport\nASCII messages end in LF. Comments are prohibited.\n## Grammar\n```\n<msg>::=<a><separator><b>\n<a>::='r'\n<b>::='x'\n<separator>::=' '|'\\t'\n```\n";
const RESPONSE: &str =
    r#"{"encoding":"ASCII","delimiters":["\n"],"comment_prefix":null,"evidence":[1,2]}"#;

fn fixture() -> SemanticIr {
    fixture_for(SOURCE)
}

fn fixture_for(source: &str) -> SemanticIr {
    let grammar = source.find("## Grammar").unwrap();
    let block = source.find("```").unwrap();
    let mut builder = Builder::default();
    builder.node(DOCUMENT, NodeData::DocumentScope).unwrap();
    builder
        .node(
            "transport",
            NodeData::Section {
                heading_line: 1,
                level: 2,
                span: 0..grammar,
            },
        )
        .unwrap();
    builder
        .node(
            "grammar",
            NodeData::Section {
                heading_line: 3,
                level: 2,
                span: grammar..source.len(),
            },
        )
        .unwrap();
    builder
        .node(
            "syntax",
            NodeData::Block {
                block_kind: StructuralBlock::FencedCode,
                span: block..source.len(),
            },
        )
        .unwrap();
    SemanticIr {
        schema_version: PROJECTED_MESSAGE_SCHEMA_VERSION,
        document: Document {
            name: "synthetic.md".into(),
            source_fingerprint: extraction_fingerprint(source, &[]),
            source_bytes: source.len(),
        },
        graph: builder.finish(),
        message_semantics: BTreeMap::new(),
        message_index: Some(BTreeMap::new()),
    }
}

#[test]
fn shared_framing_reuses_review_records_and_keeps_original_spans() {
    let ir = fixture();
    let offer = Offer::new(&ir, SOURCE).unwrap();
    let review = offer
        .interpret_with(&mut Vec::new(), |prompt, _| {
            Ok::<_, ()>(
                if prompt == PROPOSE {
                    RESPONSE
                } else if prompt == SEPARATORS {
                    r#"{"rule":"<separator>","tokens":[],"evidence":[2]}"#
                } else {
                    r#"{"entailed":true}"#
                }
                .into(),
            )
        })
        .unwrap();
    let proofs = offer.bind(&review).unwrap();
    assert_eq!(proofs.len(), 2);
    for node in proofs {
        let NodeData::Evidence { span, quote } = node.data else {
            panic!("expected exact evidence")
        };
        assert_eq!(quote, SOURCE[span]);
    }
    let selector = vec![TARGET.into()];
    let mut ir = ir;
    assert!(
        ir.formalized_task("framing", &selector, false, true)
            .is_err()
    );
    ir.apply_formalization(&BTreeMap::from([(TARGET.into(), review)]), SOURCE)
        .unwrap();
    assert!(
        ir.formalized_task("framing", &selector, false, false)
            .is_err()
    );
    assert!(
        ir.formalized_task("framing", &selector, false, true)
            .unwrap()
            .contains("ASCII")
    );
    assert!(
        ir.formalized_task("framed_payload", &["entity:101".into()], false, true)
            .is_err()
    );
}

#[test]
fn literal_grammar_projection_preserves_escaped_tokens_and_rejects_nonterminals() {
    assert_eq!(
        literal_alternatives(r#"'|' | '\r' | '\t'"#),
        Some(vec!["|".into(), "\r".into(), "\t".into()])
    );
    assert_eq!(literal_alternatives("' ' | <another_rule>"), None);
    assert_eq!(literal_alternatives("' ' | ' '"), None);
}

#[test]
fn invalid_evidence_and_unconfirmed_coverage_do_not_create_document_framing() {
    let ir = fixture();
    let offer = Offer::new(&ir, SOURCE).unwrap();
    for (response, reason) in [
        (RESPONSE.into(), "review/1/semantic_review_rejection"),
        (
            RESPONSE.replace("[1,2]", "[1,7]"),
            "proposal/1/invalid_evidence_reference,proposal/2/invalid_evidence_reference,terminators/1/incomplete_response",
        ),
    ] {
        let mut issues = Vec::new();
        let review = offer
            .interpret_with(&mut issues, |prompt, _| {
                Ok::<_, ()>(if matches!(prompt, PROPOSE | RECOVER_PROPOSAL) {
                    response.clone()
                } else if prompt == SEPARATORS {
                    r#"{"rule":null,"tokens":[" "],"evidence":[1]}"#.into()
                } else if prompt == TERMINATORS {
                    "null".into()
                } else {
                    r#"{"entailed":false}"#.into()
                })
            })
            .unwrap();
        assert_eq!(issues.join(","), reason);
        assert!(offer.bind(&review).unwrap().is_empty());
    }
}

#[test]
fn framing_retries_invalid_stages_once_and_reviews_the_recovered_fact() {
    let ir = fixture();
    let offer = Offer::new(&ir, SOURCE).unwrap();
    let responses = [
        (
            PROPOSE,
            r#"{"encoding":"ASCII","delimiters":["\n"],"evidence":[1]}"#,
        ),
        (RECOVER_PROPOSAL, RESPONSE),
        (COMMENTS, r#"{"status":"absent","evidence":[1]}"#),
        (SEPARATORS, r#"{"rule":"<msg>","tokens":[],"evidence":[2]}"#),
        (
            RECOVER_SEPARATORS,
            r#"{"rule":null,"tokens":[" ","\t"],"evidence":[2]}"#,
        ),
        (REVIEW, r#"{"entailed":true}"#),
    ];
    let mut remaining = responses.into_iter();
    let review = offer
        .interpret_with(&mut Vec::new(), |prompt, context| {
            let (expected, response) = remaining.next().unwrap();
            assert_eq!(prompt, expected);
            if prompt == REVIEW {
                assert!(context.contains("Comments are prohibited."));
                assert!(context.contains(r#""field_separators":[" ","\t"]"#));
            }
            Ok::<_, ()>(response.into())
        })
        .unwrap();
    assert!(remaining.next().is_none());
    assert_eq!(review.fingerprint, offer.fingerprint());
    assert_eq!(offer.bind(&review).unwrap().len(), 2);
}

#[test]
fn recovered_framing_checks_comment_absence_and_rejects_mixed_separator_roles() {
    let source = SOURCE
        .replace("end in LF", "end in LF or CR LF")
        .replace("Comments are prohibited", "Comments begin with #")
        .replace(
            r#"<separator>::=' '|'\t'"#,
            r#"<separator>::=' '|'\t'|'\r'"#,
        );
    let ir = fixture_for(&source);
    let offer = Offer::new(&ir, &source).unwrap();
    let mixed = r##"{"tokens":[" ","\n","#"],"rule":null,"evidence":[1,2]}"##;
    for correct_roles in [true, false] {
        let mut issues = Vec::new();
        let mut role_retries = 0;
        let review = offer
            .interpret_with(&mut issues, |prompt, context| {
                Ok::<_, ()>(match prompt {
                    PROPOSE => r#"{"text_encoding":null,"delimiters":["\\n","\\r\\n"],"comment_prefix":null,"evidence":["unavailable quote"]}"#,
                    RECOVER_PROPOSAL => r#"{"encoding":"ASCII","delimiters":["\\n","\\r\\n"],"comment_prefix":null,"evidence":[1,2]}"#,
                    COMMENTS => r##"{"status":"present","prefix":"#","evidence":[1]}"##,
                    SEPARATORS => r#"{"tokens":[" ","\t","\r"],"rule":null,"evidence":["unavailable quote"]}"#,
                    RECOVER_SEPARATORS => mixed,
                    RECOVER_SEPARATOR_ROLES => {
                        assert!(context.contains(r##""comment_introducer":"#""##));
                        assert!(context.contains(r#""frame_endings":["\n","\r\n"]"#));
                        role_retries += 1;
                        if correct_roles {
                            r#"{"tokens":[" ","\t","\r"],"rule":null,"evidence":[2]}"#
                        } else {
                            mixed
                        }
                    }
                    REVIEW if correct_roles => r#"{"entailed":true}"#,
                    _ => panic!("unexpected framing request"),
                }.into())
            })
            .unwrap();
        assert_eq!(role_retries, 1);
        assert!(issues.contains(&"separators/2/overlapping_framing_roles".into()));
        if correct_roles {
            assert!(matches!(
                review.records[RECORD].finding.supported_fact(),
                Some(Fact::Framing { comment_prefix: Some(prefix), field_separators, .. })
                    if prefix == "#" && field_separators == &[" ", "\t", "\r"]
            ));
        } else {
            assert_eq!(
                issues.last().unwrap(),
                "separators/3/overlapping_framing_roles"
            );
            assert!(review.records.is_empty());
        }
    }
}

#[test]
fn malformed_framing_review_resumes_at_the_constrained_retry() {
    let ir = fixture();
    let offer = Offer::new(&ir, SOURCE).unwrap();
    let mut progress = FramingProgress::default();
    let mut issues = Vec::new();
    let interrupted = offer.interpret_from(&mut progress, &mut issues, |prompt, _| match prompt {
        PROPOSE => Ok(RESPONSE.into()),
        SEPARATORS => Ok(r#"{"rule":null,"tokens":[" "],"evidence":[1]}"#.into()),
        REVIEW => Ok("invalid JSON".into()),
        RECOVER_REVIEW => Err("budget interrupted"),
        _ => panic!("unexpected framing request"),
    });
    assert_eq!(interrupted.unwrap_err(), "budget interrupted");
    assert_eq!(issues, ["review/1/invalid_json"]);
    let saved = serde_json::to_string(&progress).unwrap();
    let mut progress = serde_json::from_str(&saved).unwrap();
    let review = offer
        .interpret_from(&mut progress, &mut issues, |prompt, context| {
            assert_eq!(prompt, RECOVER_REVIEW);
            assert_eq!(response_grammar(prompt, 2).as_deref(), Some(REVIEW_JSON));
            assert!(context.contains("Comments are prohibited."));
            Ok::<_, ()>(r#"{"entailed":true}"#.into())
        })
        .unwrap();
    assert_eq!(offer.bind(&review).unwrap().len(), 2);
}

#[test]
fn exhausted_framing_replays_only_for_the_same_context_and_leaves_no_facts() {
    let mut ir = fixture();
    let offer = Offer::new(&ir, SOURCE).unwrap();
    let mut issues = Vec::new();
    let review = offer
        .interpret_with(&mut issues, |prompt, _| match prompt {
            PROPOSE => Ok::<_, ()>(String::new()),
            RECOVER_PROPOSAL | TERMINATORS => Ok("null".into()),
            _ => panic!("unexpected framing request"),
        })
        .unwrap();
    let saved = serde_json::to_string(&review).unwrap();
    let review = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        issues,
        [
            "proposal/1/empty_model_response",
            "proposal/2/incomplete_response",
            "terminators/1/incomplete_response",
        ]
    );
    let changed_source = SOURCE.replace("ASCII", "UTF-8");
    let changed_offer = Offer::new(&ir, &changed_source).unwrap();
    assert_ne!(
        changed_offer.attempt_fingerprint(),
        offer.attempt_fingerprint()
    );
    assert!(changed_offer.bind(&review).is_err());
    ir.apply_formalization(&BTreeMap::from([(TARGET.into(), review)]), SOURCE)
        .unwrap();
    assert!(ir.message_semantics.is_empty());
}

#[test]
fn incomplete_joint_proposals_can_recover_independent_framing_properties() {
    let ir = fixture();
    let offer = Offer::new(&ir, SOURCE).unwrap();
    let review = offer
        .interpret_with(&mut Vec::new(), |prompt, _| {
            Ok::<_, ()>(
                match prompt {
                    PROPOSE => "{",
                    RECOVER_PROPOSAL => r#"{"delimiters":["\n"],"evidence":[1]}"#,
                    TERMINATORS => r#"{"delimiters":["\n"],"evidence":[1]}"#,
                    COMMENTS => r#"{"status":"absent","evidence":[1]}"#,
                    ENCODING => r#"{"encoding":"ASCII","evidence":[1]}"#,
                    SEPARATORS => r#"{"rule":"separator","tokens":[],"evidence":[2]}"#,
                    REVIEW => r#"{"entailed":true}"#,
                    _ => panic!("unexpected framing request"),
                }
                .into(),
            )
        })
        .unwrap();
    assert!(matches!(
        review.records[RECORD].finding.supported_fact(),
        Some(Fact::Framing { comment_prefix: None, delimiters, .. }) if delimiters == &["\n"]
    ));
    assert_eq!(offer.bind(&review).unwrap().len(), 2);

    for (response, reason) in [
        (r#"{"status":"unknown"}"#, "insufficient_source_evidence"),
        (
            r#"{"status":"local_only","evidence":[1]}"#,
            "local_applicability",
        ),
        (
            r#"{"status":"conflicting","evidence":[1,2]}"#,
            "contradictory_interpretation",
        ),
    ] {
        let mut issues = Vec::new();
        let review = offer
            .interpret_with(&mut issues, |prompt, _| {
                Ok::<_, ()>(
                    match prompt {
                        PROPOSE | RECOVER_PROPOSAL => "null",
                        TERMINATORS => r#"{"delimiters":["\n"],"evidence":[1]}"#,
                        COMMENTS => response,
                        _ => panic!("unsupported comments must stop admission"),
                    }
                    .into(),
                )
            })
            .unwrap();
        assert!(review.records.is_empty());
        assert_eq!(issues.last(), Some(&format!("comments/1/{reason}")));
    }
}

#[test]
fn framing_retrieves_prose_and_tables_without_fenced_bnf() {
    let source = "# Frame specification\n\nUTF-8 encoding is required. Each message terminates with LF.\n\n| Property | Syntax |\n| --- | --- |\n| Field separator | Tab |\n| Comments | Prohibited |\n";
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let structure = SourceTree::from_analysis(&analysis);
    let tables = crate::workflows::chunked_transform::logical_rows::reconstruct(&analysis);
    let mut builder = Builder::default();
    builder.structure(&structure, &tables, source).unwrap();
    let mut ir = fixture();
    ir.graph = builder.finish();
    let offer = Offer::new(&ir, source).unwrap();
    assert!(offer.legacy_excerpts.is_empty());
    assert!(offer.context().contains("UTF-8 encoding"));
    assert!(offer.context().contains("| Field separator | Tab |"));
}

#[test]
fn distant_single_property_passages_are_available_in_one_offer() {
    let passages = [
        "All characters are UTF-8.",
        "Each message terminates with LF.",
        "A tab separates each pair of fields.",
        "Comments are prohibited.",
    ];
    let source = passages.join("\n\n");
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(&source);
    let structure = SourceTree::from_analysis(&analysis);
    let tables = crate::workflows::chunked_transform::logical_rows::reconstruct(&analysis);
    let mut builder = Builder::default();
    builder.structure(&structure, &tables, &source).unwrap();
    let mut ir = fixture();
    ir.graph = builder.finish();

    let offer = Offer::new(&ir, &source).unwrap();
    assert!(offer.previous_excerpts.is_empty());
    for passage in passages {
        assert!(offer.context().contains(passage), "missing {passage}");
    }
}

#[test]
fn large_table_can_offer_short_rows_with_independent_framing_evidence() {
    let rows = [
        "| Encoding | UTF-8 |",
        "| Frame termination | LF |",
        "| Field separators | Horizontal tab |",
        "| Comments | Prohibited |",
    ];
    let mut source = String::from("| Item | Value |\n| --- | --- |\n");
    for row in rows {
        source.push_str(row);
        source.push('\n');
        source.push_str(&"| Entry | Information about the catalogue |\n".repeat(115));
    }
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(&source);
    let structure = SourceTree::from_analysis(&analysis);
    let tables = crate::workflows::chunked_transform::logical_rows::reconstruct(&analysis);
    let mut builder = Builder::default();
    builder.structure(&structure, &tables, &source).unwrap();
    let mut ir = fixture();
    ir.graph = builder.finish();

    let offer = Offer::new(&ir, &source).unwrap();
    assert!(offer.previous_excerpts.is_empty());
    assert!(offer.context().len() < 500);
    for row in rows {
        assert!(offer.context().contains(row), "missing {row}");
    }
    for excerpt in &offer.excerpts {
        assert!(rows.contains(&source[excerpt.clone()].trim()));
    }
}

#[test]
fn separator_productions_require_complete_unambiguous_literals() {
    for production in [
        r#"<space>::=' '|'\t'"#,
        r#"space = ' ' | '\t';"#,
        "space = %x20 / %x09",
        "space = %d32 / %b1001",
    ] {
        assert_eq!(
            separator_production(production),
            Some(("<space>".into(), Some(vec![" ".into(), "\t".into()])))
        );
    }
    assert_eq!(
        separator_production("ending = %D13.10 / %xA"),
        Some(("<ending>".into(), Some(vec!["\r\n".into(), "\n".into()])))
    );
    for production in [
        r#"<space>::=' '|'\t'|\r'"#,
        "space = %x20-25",
        "space = %d+32",
        "space = %b102",
        "space = %x80",
    ] {
        assert_eq!(
            separator_production(production),
            Some(("<space>".into(), None))
        );
    }
}

#[test]
fn failed_inference_does_not_create_an_exhausted_framing_review() {
    let ir = fixture();
    let offer = Offer::new(&ir, SOURCE).unwrap();
    let result = offer.interpret_with(&mut Vec::new(), |prompt, _| match prompt {
        PROPOSE => Ok(String::new()),
        RECOVER_PROPOSAL => Err("inference unavailable"),
        _ => panic!("unexpected framing request"),
    });
    assert_eq!(result.unwrap_err(), "inference unavailable");
}
