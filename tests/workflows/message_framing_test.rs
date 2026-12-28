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
        position_reviews: None,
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
        parse_production(r#"'|' | '\r' | '\t'"#, GrammarDialect::Bnf, |_| None),
        LiteralProduction::new(vec!["|".into(), "\r".into(), "\t".into()], true)
    );
    assert_eq!(
        parse_production("' ' | <another_rule>", GrammarDialect::Bnf, |_| None),
        LiteralProduction::new(vec![" ".into()], false)
    );
    assert_eq!(
        parse_production("' ' | ' '", GrammarDialect::Bnf, |_| None),
        LiteralProduction::new(vec![" ".into(), " ".into()], false)
    );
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
        (
            SEPARATORS,
            r#"{"rule":"<missing>","tokens":[],"evidence":[2]}"#,
        ),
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
            Some((
                "<space>".into(),
                LiteralProduction::new(vec![" ".into(), "\t".into()], true)
            ))
        );
    }
    assert_eq!(
        separator_production("ending = %D13.10 / %xA"),
        Some((
            "<ending>".into(),
            LiteralProduction::new(vec!["\r\n".into(), "\n".into()], true)
        ))
    );
    for production in [
        "space = %x20-25",
        "space = %d+32",
        "space = %b102",
        "space = %x80",
    ] {
        assert_eq!(
            separator_production(production),
            Some(("<space>".into(), LiteralProduction::new(vec![], false)))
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

#[test]
fn damaged_productions_retain_independent_alternatives_without_completing_the_set() {
    for production in [
        r#"<space>::=' '|'\t'|\r'"#,
        r#"space = ' ' | '\t' | unknown;"#,
        "space = %x20 / %x09 / %x0G",
    ] {
        let (_, parsed) = separator_production(production).unwrap();
        assert_eq!(parsed.tokens, [" ", "\t"]);
        assert!(!parsed.complete);
    }

    let source = SOURCE.replace(r#"<separator>::=' '|'\t'"#, r#"<separator>::=' '|'\t'|\r'"#);
    let ir = fixture_for(&source);
    let offer = Offer::new(&ir, &source).unwrap();
    let rules = offer.literal_rules();
    let (index, production) = rules["<separator>"].as_ref().unwrap();
    assert!(source[offer.excerpts[index - 1].clone()].contains(r#"<separator>::=' '|'\t'|\r'"#));
    assert_eq!(production.tokens, [" ", "\t"]);
    let selected = format!(r#"{{"rule":"separator","tokens":[],"evidence":[{index}]}}"#);
    assert_eq!(
        offer.separators(&selected, &rules).unwrap_err(),
        "incomplete_literal_rule"
    );
    let fallback = format!(r#"{{"rule":null,"tokens":[" "],"evidence":[{index}]}}"#);
    assert_eq!(
        offer.separators(&fallback, &rules).unwrap_err(),
        "incomplete_literal_rule"
    );
}

#[test]
fn literal_alternatives_after_independent_unsupported_constructs_survive() {
    for production in [
        r#"<space>::=' '|<other>|'\t'"#,
        r#"space = ' ' | ( 'X' | 'Y' ) | '\t';"#,
        r#"space = %x20 / ( %x21 / %x22 ) / %x09 ; independent tokens"#,
    ] {
        assert_eq!(
            separator_production(production),
            Some((
                "<space>".into(),
                LiteralProduction::new(vec![" ".into(), "\t".into()], false)
            ))
        );
    }
    assert_eq!(
        separator_production(r#"ending = %x0a / " / %x41 / ""#),
        Some((
            "<ending>".into(),
            LiteralProduction::new(vec!["\n".into()], false)
        ))
    );
}

#[test]
fn continuation_alternatives_participate_in_separator_coverage() {
    let source = SOURCE.replace(r#"<separator>::=' '|'\t'"#, "<separator>::=' '\n    |'\\t'");
    let ir = fixture_for(&source);
    let offer = Offer::new(&ir, &source).unwrap();
    let rules = offer.literal_rules();
    let (index, production) = rules["<separator>"].as_ref().unwrap();
    assert!(production.complete);
    assert_eq!(production.tokens, [" ", "\t"]);
    let quote = &source[offer.excerpts[index - 1].clone()];
    assert!(quote.contains("<separator>::=' '\n    |'\\t'"));
}

#[test]
fn repeated_productions_with_the_same_selected_name_remain_ambiguous() {
    let source = SOURCE.replace(
        r#"<separator>::=' '|'\t'"#,
        "<separator>::=' '\n<separator>::='\\t'",
    );
    let ir = fixture_for(&source);
    let offer = Offer::new(&ir, &source).unwrap();
    let rules = offer.literal_rules();
    let response = r#"{"rule":"separator","tokens":[],"evidence":[2]}"#;
    assert_eq!(
        offer.separators(response, &rules).unwrap_err(),
        "ambiguous_literal_rule"
    );
}

#[test]
fn independent_separator_rule_keeps_the_damaged_observation_in_review() {
    for selection in [
        r#"{"rule":"separator","tokens":[],"evidence":[2]}"#,
        r#"{"rule":null,"tokens":[" "],"evidence":[2]}"#,
    ] {
        for independent in [
            r#"{"rule":"gap","tokens":[],"evidence":[1]}"#,
            r#"{"tokens":["\r"," ","\t"],"evidence":[1]}"#,
        ] {
            check_independent_separator_review(selection, independent);
        }
    }
}

fn check_independent_separator_review(selection: &str, independent: &str) {
    let source = SOURCE
        .replace("Comments are prohibited.", "Comments are prohibited. The complete field separator definition is <gap>.\n<gap>::=' '|'\\t'|'\\r'")
        .replace(r#"<separator>::=' '|'\t'"#, r#"<separator>::=' '|'\t'|\r'"#);
    let ir = fixture_for(&source);
    let offer = Offer::new(&ir, &source).unwrap();
    let mut progress = FramingProgress::default();
    let mut issues = Vec::new();
    let first = offer.interpret_from(&mut progress, &mut issues, |prompt, _| match prompt {
        PROPOSE => Ok(RESPONSE.into()),
        SEPARATORS => Ok(selection.into()),
        RECONSTRUCT_SEPARATOR_RULE => Ok("null".into()),
        INDEPENDENT_SEPARATOR_RULE => Err("interrupted"),
        _ => panic!("unexpected framing request {prompt}"),
    });
    assert_eq!(first.unwrap_err(), "interrupted");
    assert_eq!(issues[0], "separators/1/incomplete_literal_rule");
    assert_eq!(issues.len(), 2);
    assert!(issues[1].starts_with("separators/unconfirmed_quote_insertions/"));
    let mut progress = serde_json::from_slice(&serde_json::to_vec(&progress).unwrap()).unwrap();
    let review = offer
        .interpret_from(&mut progress, &mut issues, |prompt, context| {
            Ok::<_, ()>(match prompt {
                RECONSTRUCT_SEPARATOR_RULE => "null".into(),
                INDEPENDENT_SEPARATOR_RULE => independent.into(),
                REVIEW => {
                    assert!(context.contains(r#"<separator>::=' '|'\t'|\r'"#));
                    assert!(context.contains(r#"<gap>::=' '|'\t'|'\r'"#));
                    r#"{"entailed":true}"#.into()
                }
                _ => panic!("unexpected resumed framing request {prompt}"),
            })
        })
        .unwrap();
    assert!(matches!(
        review.records[RECORD].finding.supported_fact(),
        Some(Fact::Framing { field_separators, .. }) if field_separators == &[" ", "\t", "\r"]
    ));
    assert_eq!(offer.bind(&review).unwrap().len(), 2);
}

#[test]
fn damaged_separator_rule_without_independent_candidates_does_not_retry() {
    let source = SOURCE.replace(r#"<separator>::=' '|'\t'"#, r#"<separator>::=' '|'\t'|\r'"#);
    let ir = fixture_for(&source);
    let offer = Offer::new(&ir, &source).unwrap();
    let mut progress = FramingProgress::default();
    let mut issues = Vec::new();
    let review = offer
        .interpret_from(&mut progress, &mut issues, |prompt, _| {
            Ok::<_, ()>(match prompt {
                PROPOSE => RESPONSE.into(),
                SEPARATORS => r#"{"rule":"separator","tokens":[],"evidence":[2]}"#.into(),
                RECONSTRUCT_SEPARATOR_RULE => "null".into(),
                _ => panic!("unexpected framing request {prompt}"),
            })
        })
        .unwrap();
    assert_eq!(issues[0], "separators/1/incomplete_literal_rule");
    assert_eq!(issues.len(), 2);
    assert!(issues[1].starts_with("separators/unconfirmed_quote_insertions/"));
    assert!(review.records.is_empty());
    assert_eq!(progress.encoding.unwrap().value, "ASCII");
    assert_eq!(progress.proposal.unwrap().value.delimiters, ["\n"]);
    assert!(progress.separators.is_none());
}

#[test]
fn finite_separator_references_resolve_alternatives_and_continuations() {
    let source = SOURCE.replace(
        r#"<separator>::=' '|'\t'"#,
        "<separator>::=<first>\n   |<second>\n<first>::=' '\n<second>::='\\t'|'\\r'",
    );
    let ir = fixture_for(&source);
    let offer = Offer::new(&ir, &source).unwrap();
    let rules = offer.literal_rules();
    let selected = offer
        .separators(r#"{"rule":"separator","tokens":[],"evidence":[2]}"#, &rules)
        .unwrap();
    assert_eq!(selected.value, [" ", "\t", "\r"]);
    assert_eq!(selected.evidence, BTreeSet::from([2]));
}

#[test]
fn cycles_missing_rules_and_depth_limits_keep_separator_coverage_unresolved() {
    for linked in [
        "<linked>::=<separator>",
        "<linked>::=<missing>",
        "<linked>::=<a1>\n<a1>::=<a2>\n<a2>::=<a3>\n<a3>::=<a4>\n<a4>::=<a5>\n<a5>::=<a6>\n<a6>::=<a7>\n<a7>::=<a8>\n<a8>::='\\t'",
        "<linked>::='\\t'\n<linked>::='\\r'",
    ] {
        let source = SOURCE.replace(
            r#"<separator>::=' '|'\t'"#,
            &format!("<separator>::=' '|<linked>\n{linked}"),
        );
        let ir = fixture_for(&source);
        let offer = Offer::new(&ir, &source).unwrap();
        let rules = offer.literal_rules();
        let (_, production) = rules["<separator>"].as_ref().unwrap();
        assert_eq!(production.tokens, [" "], "{linked}");
        assert!(!production.complete, "{linked}");
        assert_eq!(
            offer
                .separators(r#"{"rule":"separator","tokens":[],"evidence":[2]}"#, &rules)
                .unwrap_err(),
            "incomplete_literal_rule"
        );
    }
}

#[test]
fn recorded_separator_failure_stays_unresolved_without_reasking_for_the_missing_literal() {
    // The requests and the damaged whitespace lines are from the prior trace.
    const SELECTED: &str = r#"{"rule":"whitespace","tokens":[],"evidence":[1]}"#;
    const FALLBACK: &str = r#"{"tokens":[" ","\n","\r\n"],"rule":null,"evidence":[1,2]}"#;
    let source = SOURCE.replace("end in LF", "end in LF or CR LF").replace(
        r#"<separator>::=' '|'\t'"#,
        concat!(
            "<whitespace>::=<whitespace_char>|<whitespace><whitespace_char>\n",
            r#"<whitespace_char>::=' '|'\t'|\r'"#
        ),
    );
    let ir = fixture_for(&source);
    let offer = Offer::new(&ir, &source).unwrap();
    let mut issues = Vec::new();
    let review = offer
        .interpret_with(&mut issues, |prompt, _| {
            Ok::<_, ()>(match prompt {
                PROPOSE => {
                    r#"{"encoding":"ASCII","delimiters":["\n","\r\n"],"comment_prefix":null,"evidence":[1,2]}"#
                        .into()
                }
                SEPARATORS => SELECTED.into(),
                REVIEW_REPEATED_ATOM => "2".into(),
                _ => panic!("unexpected separator retry or framing review: {prompt}"),
            })
        })
        .unwrap();
    let (_, alphabet) = offer
        .literal_rules()
        .remove("<whitespace_char>")
        .unwrap()
        .unwrap();
    assert_eq!(alphabet.tokens, [" ", "\t"]);
    assert!(!alphabet.complete);
    assert_eq!(
        offer
            .separators(FALLBACK, &offer.literal_rules())
            .unwrap_err(),
        "incomplete_literal_rule"
    );
    assert_eq!(
        issues,
        [
            "separators/1/incomplete_literal_rule",
            "separators/repeated_atom_not_confirmed"
        ]
    );
    assert!(review.records.is_empty());
}

#[test]
fn one_or_more_separator_repetition_exposes_an_alphabet_without_claiming_a_finite_language() {
    for step in ["<gap><unit>", "<unit><gap>"] {
        let source = SOURCE.replace(
            r#"<separator>::=' '|'\t'"#,
            &format!("<gap>::=<unit>|{step}\n<unit>::=' '|'\\t'"),
        );
        let ir = fixture_for(&source);
        let offer = Offer::new(&ir, &source).unwrap();
        let rules = offer.literal_rules();
        let (_, repetition) = rules["<gap>"].as_ref().unwrap();
        assert!(!repetition.complete);
        assert!(repetition.repetition.as_ref().unwrap().complete_alphabet);
        let selected = offer
            .separators(r#"{"rule":"gap","tokens":[],"evidence":[2]}"#, &rules)
            .unwrap();
        assert_eq!(selected.value, [" ", "\t"]);
        assert_eq!(selected.evidence, BTreeSet::from([2]));
    }
}

#[test]
fn repetition_with_missing_damaged_or_optional_base_does_not_establish_a_separator_alphabet() {
    for base in ["", r#"<unit>::=' '|\t'"#, r#"<unit>::=''|' '"#] {
        let source = SOURCE.replace(
            r#"<separator>::=' '|'\t'"#,
            &format!("<gap>::=<unit>|<gap><unit>\n{base}"),
        );
        let ir = fixture_for(&source);
        let offer = Offer::new(&ir, &source).unwrap();
        let rules = offer.literal_rules();
        let (_, repetition) = rules["<gap>"].as_ref().unwrap();
        assert!(!repetition.repetition.as_ref().unwrap().complete_alphabet);
        assert!(
            offer
                .separators(r#"{"rule":"gap","tokens":[],"evidence":[2]}"#, &rules)
                .is_err()
        );
    }
}

#[test]
fn compound_bnf_separators_use_bounded_finite_products() {
    let source = SOURCE.replace(
        r#"<separator>::=' '|'\t'"#,
        "<separator>::=<first><second>|'!'\n<first>::='x'|'y'\n<second>::=':'|';'",
    );
    let ir = fixture_for(&source);
    let offer = Offer::new(&ir, &source).unwrap();
    let rules = offer.literal_rules();
    let selected = offer
        .separators(r#"{"rule":"separator","tokens":[],"evidence":[2]}"#, &rules)
        .unwrap();
    assert_eq!(selected.value, ["x:", "x;", "y:", "y;", "!"]);

    let source = source.replace("<first><second>", "<first><second><first><second><first>");
    let ir = fixture_for(&source);
    let offer = Offer::new(&ir, &source).unwrap();
    let rules = offer.literal_rules();
    let (_, bounded) = rules["<separator>"].as_ref().unwrap();
    assert_eq!(bounded.tokens, ["!"]);
    assert!(!bounded.complete);
}

#[test]
fn unavailable_encoding_keeps_independently_acquired_separators() {
    let source = SOURCE.replace("ASCII", "UTF-8");
    let ir = fixture_for(&source);
    let offer = Offer::new(&ir, &source).unwrap();
    let mut progress = FramingProgress::default();
    let mut issues = Vec::new();
    let review = offer
        .interpret_from(&mut progress, &mut issues, |prompt, _| {
            Ok::<_, ()>(match prompt {
                PROPOSE => RESPONSE.into(),
                ENCODING => "{".into(),
                SEPARATORS => r#"{"rule":"separator","tokens":[],"evidence":[2]}"#.into(),
                _ => panic!("unexpected framing request {prompt}"),
            })
        })
        .unwrap();
    assert!(review.records.is_empty());
    assert_eq!(issues, ["encoding/1/invalid_json"]);
    assert_eq!(progress.separators.as_ref().unwrap().value, [" ", "\t"]);

    let mut restored = serde_json::from_slice(&serde_json::to_vec(&progress).unwrap()).unwrap();
    let review = offer
        .interpret_from(&mut restored, &mut Vec::new(), |prompt, _| {
            Ok::<_, ()>(match prompt {
                ENCODING => r#"{"encoding":"UTF-8","evidence":[1]}"#.into(),
                REVIEW => r#"{"entailed":true}"#.into(),
                _ => panic!("unexpected framing retry {prompt}"),
            })
        })
        .unwrap();
    assert!(matches!(
        review.records[RECORD].finding.supported_fact(),
        Some(Fact::Framing { encoding, .. }) if encoding == "UTF-8"
    ));
}

#[test]
fn independent_separator_alphabet_can_share_an_excerpt_with_the_damaged_rule() {
    let source = SOURCE.replace(
        r#"<separator>::=' '|'\t'"#,
        concat!(
            "<separator>::=<whitespace_char>|<separator><whitespace_char>\n",
            "<whitespace_char>::=' '|'\\t'|\\r'\n",
            "<gap>::=<unit>|<gap><unit>\n",
            "<unit>::=' '|'\\t'|'\\r'",
        ),
    );
    let ir = fixture_for(&source);
    let offer = Offer::new(&ir, &source).unwrap();
    let review = offer
        .interpret_with(&mut Vec::new(), |prompt, context| {
            Ok::<_, ()>(match prompt {
                PROPOSE => RESPONSE.into(),
                SEPARATORS => r#"{"tokens":[" ","\t"],"evidence":[2]}"#.into(),
                RECONSTRUCT_SEPARATOR_RULE => "null".into(),
                INDEPENDENT_SEPARATOR_RULE => {
                    let candidates: serde_json::Value = serde_json::from_str(
                        context
                            .split_once("Independent literal candidates: ")
                            .unwrap()
                            .1,
                    )
                    .unwrap();
                    assert!(candidates.get("<gap>").is_some());
                    r#"{"rule":"gap","tokens":[],"evidence":[2]}"#.into()
                }
                REVIEW => r#"{"entailed":true}"#.into(),
                _ => panic!("unexpected framing request {prompt}"),
            })
        })
        .unwrap();
    assert!(matches!(
        review.records[RECORD].finding.supported_fact(),
        Some(Fact::Framing { field_separators, .. }) if field_separators == &[" ", "\t", "\r"]
    ));
}

#[test]
fn explicit_independent_tokens_need_one_complete_candidate_in_the_cited_source() {
    let ir = fixture();
    let offer = Offer::new(&ir, SOURCE).unwrap();
    let left = "<left>".into();
    let right = "<right>".into();
    let production = LiteralProduction::new(vec![" ".into(), "\t".into()], true);
    let candidates = BTreeMap::from([(&left, (&1, &production)), (&right, (&2, &production))]);
    assert_eq!(
        offer
            .independent_separators(r#"{"tokens":[" ","\t"],"evidence":[1,2]}"#, &candidates)
            .unwrap_err(),
        "ambiguous_source_binding"
    );
    assert_eq!(
        offer
            .independent_separators(r#"{"tokens":[" "],"evidence":[1]}"#, &candidates)
            .unwrap_err(),
        "no_supported_definition"
    );
    let accepted = offer
        .independent_separators(r#"{"tokens":["\t"," "],"evidence":[1]}"#, &candidates)
        .unwrap();
    assert_eq!(accepted.value, [" ", "\t"]);
    assert_eq!(accepted.evidence, BTreeSet::from([1]));
}

#[test]
fn isolated_quote_insertions_record_provenance_without_completing_a_rule() {
    for (expression, alternative, offset) in
        [(r#"'x' | \t'"#, r#"\t'"#, 6), (r#"'x' | '\t"#, r#"'\t"#, 9)]
    {
        let production = parse_production(expression, GrammarDialect::Bnf, |_| None);
        assert_eq!(production.tokens, ["x"]);
        assert!(!production.has_complete_alphabet());
        assert_eq!(
            production.unconfirmed_quote_insertions,
            [QuoteInsertion {
                original_alternative: alternative.into(),
                expression_byte_offset: offset,
                quote: '\'',
                token: "\t".into(),
            }]
        );
    }

    for expression in [r#"'x | 'y'"#, r#"'x\q"#, r#"<item>'"#, "'x | y"] {
        let production = parse_production(expression, GrammarDialect::Bnf, |_| None);
        assert!(
            production.unconfirmed_quote_insertions.is_empty(),
            "{expression}"
        );
    }
}

#[test]
fn verified_quote_reconstruction_is_admitted_with_provenance_and_replay() {
    let source = SOURCE.replace(r#"<separator>::=' '|'\t'"#, r#"<separator>::=' '|\t'"#);
    // Include prose that independently corroborates the exact whitespace alphabet.
    let source = source.replace(
        "Comments are prohibited.",
        "Comments are prohibited. Fields are separated by a space or horizontal tab.",
    );
    let ir = fixture_for(&source);
    let offer = Offer::new(&ir, &source).unwrap();
    let mut progress = FramingProgress::default();
    let mut issues = Vec::new();
    let run = |progress: &mut FramingProgress, issues: &mut Vec<String>| {
        offer.interpret_from(progress, issues, |prompt, context| {
        Ok::<_, ()>(match prompt {
            PROPOSE => RESPONSE.into(),
            SEPARATORS => r#"{"rule":"<separator>","tokens":[],"evidence":[2]}"#.into(),
            RECONSTRUCT_SEPARATOR_RULE => {
                let request: serde_json::Value = serde_json::from_str(context).unwrap();
                let candidate = request["candidates"][0]["expression"].as_str().unwrap();
                serde_json::json!({"rule":"<separator>","reconstructed":candidate,"evidence":[1,2],"entailed":true}).to_string()
            }
            REVIEW => r#"{"entailed":true}"#.into(),
            _ => panic!("unexpected framing request {prompt}"),
        })
    })
    };
    let first = run(&mut progress, &mut issues).unwrap();
    let second = run(
        &mut serde_json::from_slice(&serde_json::to_vec(&progress).unwrap()).unwrap(),
        &mut issues,
    )
    .unwrap();
    assert_eq!(first.fingerprint, second.fingerprint);
    assert_eq!(
        serde_json::to_value(&first).unwrap(),
        serde_json::to_value(&second).unwrap()
    );
    assert!(
        matches!(first.records[RECORD].finding.supported_fact(), Some(Fact::Framing { field_separators, .. }) if field_separators == &[" ", "\t"])
    );
    let provenance: serde_json::Value = serde_json::from_str(
        issues
            .iter()
            .find_map(|i| i.strip_prefix("separators/verified_quote_reconstruction/"))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(provenance["rule"], "<separator>");
    let offset = provenance["candidate"]["source_byte_offset"]
        .as_u64()
        .unwrap() as usize;
    assert_eq!(&source[offset..offset + 3], r#"\t'"#);
    assert_eq!(provenance["evidence"], serde_json::json!([1, 2]));
    assert_eq!(offer.bind(&first).unwrap().len(), 2);
}

#[test]
fn rejected_quote_reconstruction_does_not_admit_tokens_or_bypass_independent_rule_gate() {
    let source = SOURCE.replace(r#"<separator>::=' '|'\t'"#, r#"<separator>::=' '|\t'"#);
    let ir = fixture_for(&source);
    let offer = Offer::new(&ir, &source).unwrap();
    let mut issues = Vec::new();
    let review = offer.interpret_with(&mut issues, |prompt, context| {
        Ok::<_, ()>(match prompt {
            PROPOSE => RESPONSE.into(),
            SEPARATORS => r#"{"rule":"<separator>","tokens":[],"evidence":[2]}"#.into(),
            RECONSTRUCT_SEPARATOR_RULE => {
                let request: serde_json::Value = serde_json::from_str(context).unwrap();
                let candidate = request["candidates"][0]["expression"].as_str().unwrap();
                serde_json::json!({"rule":"<separator>","reconstructed":candidate,"evidence":[2],"entailed":false}).to_string()
            }
            _ => panic!("rejected candidate must not reach semantic review: {prompt}"),
        })
    }).unwrap();
    assert!(review.records.is_empty());
}

#[test]
fn encoding_admission_survives_unresolved_separators_and_replay() {
    let source = SOURCE.replace(r#"<separator>::=' '|'\t'"#, "<separator>::=' '|<missing>");
    let offer_ir = fixture_for(&source);
    let offer = Offer::new(&offer_ir, &source).unwrap();
    for verified in [true, false] {
        let review = offer
            .interpret_with_partial(
                &mut FramingProgress::default(),
                &mut Vec::new(),
                &mut |prompt, context| {
                    Ok::<_, ()>(match prompt {
                        PROPOSE => RESPONSE.into(),
                        SEPARATORS => r#"{"rule":"separator","tokens":[],"evidence":[2]}"#.into(),
                        OUTBOUND_EMPTY_REVIEW => r#"{"entailed":false}"#.into(),
                        PROPERTY_REVIEW => r#"{"entailed":true}"#.into(),
                        ENCODING_REVIEW => {
                            assert!(context.contains("ASCII messages end in LF"));
                            serde_json::json!({"entailed":verified}).to_string()
                        }
                        _ => panic!("unexpected framing request {prompt}"),
                    })
                },
            )
            .unwrap();
        assert!(!review.records.contains_key(RECORD));
        assert!(review.records.contains_key(TERMINATORS_RECORD));
        assert!(matches!(
            review.records[COMMENTS_RECORD].finding.supported_fact(),
            Some(Fact::TextFrameComments { prefix: None })
        ));
        assert!(!review.records.contains_key(SEPARATORS_RECORD));
        assert_eq!(review.records.contains_key(ENCODING_RECORD), verified);
        let replay = serde_json::from_slice(&serde_json::to_vec(&review).unwrap()).unwrap();
        let mut ir = fixture_for(&source);
        ir.apply_formalization(&BTreeMap::from([(TARGET.into(), replay)]), &source)
            .unwrap();
        assert_eq!(ir.message_semantics.contains_key(ENCODING_RECORD), verified);
        assert!(!ir.message_semantics.contains_key(RECORD));
    }
}

#[test]
fn complete_contract_requires_compatible_independently_reviewed_properties() {
    let ir = fixture();
    let offer = Offer::new(&ir, SOURCE).unwrap();
    let run = |comments_verified, reject_joint| {
        offer
            .interpret_with_partial(
                &mut FramingProgress::default(),
                &mut Vec::new(),
                &mut |prompt, context| {
                    Ok::<_, ()>(match prompt {
                        PROPOSE => RESPONSE.into(),
                        SEPARATORS => r#"{"rule":"separator","tokens":[],"evidence":[2]}"#.into(),
                        REVIEW if reject_joint => r#"{"entailed":false}"#.into(),
                        REVIEW => "{".into(),
                        RECOVER_REVIEW if context.starts_with("Original cited sections") => {
                            "{".into()
                        }
                        PROPERTY_REVIEW if context.contains("text_frame_comments") => {
                            serde_json::json!({"entailed":comments_verified}).to_string()
                        }
                        PROPERTY_REVIEW | ENCODING_REVIEW | RECOVER_REVIEW => {
                            r#"{"entailed":true}"#.into()
                        }
                        _ => panic!("unexpected framing request {prompt}"),
                    })
                },
            )
            .unwrap()
    };
    let incomplete = run(false, false);
    assert!(!incomplete.records.contains_key(COMMENTS_RECORD));
    assert!(!incomplete.records.contains_key(RECORD));
    assert!(!run(true, true).records.contains_key(RECORD));
    let complete = run(true, false);
    assert_eq!(
        complete.records.get(RECORD),
        derived_contract(&complete.records).as_ref()
    );
    assert_eq!(complete.records[RECORD].requires.len(), 4);
    let mut conflicting = complete.records.clone();
    conflicting.get_mut(SEPARATORS_RECORD).unwrap().finding = Finding::ModelSupported {
        fact: Fact::TextFrameSeparators {
            tokens: vec!["\n".into()],
        },
    };
    assert!(derived_contract(&conflicting).is_none());
    let replay: FormalizationReview =
        serde_json::from_slice(&serde_json::to_vec(&complete).unwrap()).unwrap();
    assert_eq!(replay.records, complete.records);
    assert!(!offer.bind(&replay).unwrap().is_empty());
}

#[test]
fn wire_repairs_multiple_bnf_defects_with_exact_edits_and_resolved_dependencies() {
    let source = "<root::='a'|b'|<leaf\n<leaf>::='c'\n";
    let repairs = Offer::verify_wire_repairs(source, std::iter::once(0..source.len()).collect(), &mut |prompt, context| {
        assert_eq!(prompt, RECONSTRUCT_SEPARATOR_RULE);
        let request: serde_json::Value = serde_json::from_str(context).unwrap();
        assert_eq!(request["rule"], "<root>");
        assert_eq!(request["candidates"][0]["expression"], "'a'|'b'|<leaf>");
        Ok::<_, ()>(r#"{"rule":"<root>","reconstructed":"'a'|'b'|<leaf>","evidence":[1],"entailed":true}"#.into())
    }).unwrap();
    let edits = repairs[0]["candidate"]["edits"].as_array().unwrap();
    assert_eq!(edits.len(), 3);
    let mut repaired = source.to_owned();
    for edit in edits.iter().rev() {
        let start = edit["offset"].as_u64().unwrap() as usize;
        let original = edit["original"].as_str().unwrap();
        assert_eq!(&source[start..start + original.len()], original);
        repaired.replace_range(
            start..start + original.len(),
            edit["replacement"].as_str().unwrap(),
        );
    }
    assert_eq!(repaired, "<root>::='a'|'b'|<leaf>\n<leaf>::='c'\n");
}

#[test]
fn wire_repairs_reject_competing_headers_and_unresolved_dependencies() {
    for source in [
        "<root::='a'\n(root>::='b'\n",
        "<root::='a'|<missing\n",
        "<root::='a'|<leaf\n<leaf>::=<missing>\n",
    ] {
        let repairs = Offer::verify_wire_repairs(
            source,
            std::iter::once(0..source.len()).collect(),
            &mut |_, _| -> Result<String, ()> {
                panic!("ambiguous or unsupported repair reached independent review")
            },
        )
        .unwrap();
        assert!(repairs.is_empty(), "{source}");
    }
}

#[test]
fn wire_repairs_identifiers_and_operators_from_the_reference_graph() {
    for (source, rule, expression) in [
        ("<root>::=<digit>\n-digit>:='0'|1'\n", "<digit>", "'0'|'1'"),
        ("<root> <digot>\n<digit>::='0'\n", "<root>", " <digit>"),
        (
            "<root>::=<digit>\n Catalog>::'0'|'1'\n",
            "<digit>",
            "'0'|'1'",
        ),
    ] {
        let mut proposed = false;
        let repairs = Offer::verify_wire_repairs(
            source,
            std::iter::once(0..source.len()).collect(),
            &mut |prompt, context| {
                let request: serde_json::Value = serde_json::from_str(context).unwrap();
                assert_eq!(request["rule"], rule);
                assert_eq!(request["candidates"][0]["expression"], expression);
                if prompt == PROPOSE_BNF_IDENTIFIER {
                    proposed = true;
                    return Ok::<_, ()>(serde_json::json!(rule).to_string());
                }
                assert_eq!(prompt, RECONSTRUCT_SEPARATOR_RULE);
                Ok(serde_json::json!({
                    "rule": rule, "reconstructed": expression, "evidence":[1], "entailed":true,
                })
                .to_string())
            },
        )
        .unwrap();
        assert_eq!(repairs.len(), 1, "{source}");
        assert_eq!(proposed, source.contains("Catalog"));
        let edits = repairs[0]["candidate"]["edits"].as_array().unwrap();
        let mut patched = source.to_string();
        for edit in edits.iter().rev() {
            let at = edit["offset"].as_u64().unwrap() as usize;
            let original = edit["original"].as_str().unwrap();
            assert_eq!(&source[at..at + original.len()], original);
            patched.replace_range(
                at..at + original.len(),
                edit["replacement"].as_str().unwrap(),
            );
        }
        assert!(patched.contains(&format!("{rule}::={expression}")));
    }
}

#[test]
fn wire_repairs_reject_ambiguous_identifier_neighbors_and_unverified_operators() {
    let source = "<root> <digot>\n<digit>::='0'\n<digat>::='1'\n";
    assert!(
        Offer::verify_wire_repairs(
            source,
            std::iter::once(0..source.len()).collect(),
            &mut |_, _| -> Result<String, ()> { panic!("ambiguous spelling reached review") },
        )
        .unwrap()
        .is_empty()
    );

    let source = "<root>:'x'\n";
    assert!(
        Offer::verify_wire_repairs(
            source,
            std::iter::once(0..source.len()).collect(),
            &mut |prompt, _| {
                assert_eq!(prompt, RECONSTRUCT_SEPARATOR_RULE);
                Ok::<_, ()>(
                    r#"{"rule":"<root>","reconstructed":"'x'","evidence":[1],"entailed":false}"#
                        .into(),
                )
            },
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn an_exhausted_production_framing_receipt_reopens_only_the_damaged_atom_and_assembly() {
    let first = include_str!("fixtures/archived-framing/excerpt-1.md");
    let second = include_str!("fixtures/archived-framing/excerpt-2.md");
    let source = format!("{first}{second}");
    let offer = Offer {
        source: &source,
        excerpts: vec![0..first.len(), first.len()..source.len()],
        previous_excerpts: Vec::new(),
        legacy_excerpts: Vec::new(),
    };
    for affirmed in [true, false] {
        let mut progress: FramingProgress = serde_json::from_str(include_str!(
            "fixtures/archived-framing/partial-progress.json"
        ))
        .unwrap();
        assert!(offer.pending_atom_review(&progress));
        let mut calls = Vec::new();
        let mut issues = Vec::new();
        let review = offer
            .interpret_with_partial(&mut progress, &mut issues, &mut |prompt, context| {
                calls.push(prompt.to_string());
                Ok::<_, ()>(match prompt {
                    REVIEW_REPEATED_ATOM => {
                        let (_, raw) = context
                            .split_once("Proposed repair to the repeated atom\n")
                            .unwrap();
                        let proposal: serde_json::Value = serde_json::from_str(raw).unwrap();
                        assert_eq!(proposal["selected_repetition"], "<whitespace>");
                        assert_eq!(proposal["repeated_rule"], "<whitespace_char>");
                        let offset = proposal["source_byte_offset"].as_u64().unwrap() as usize;
                        assert_eq!(&source[offset..offset + 3], r#"\r'"#);
                        if affirmed { "1".into() } else { "2".into() }
                    }
                    REVIEW => r#"{"entailed":true}"#.into(),
                    _ => panic!("unexpected framing request {prompt}"),
                })
            })
            .unwrap();
        assert!(!offer.pending_atom_review(&progress));
        assert_eq!(review.records.contains_key(RECORD), affirmed);
        assert_eq!(calls.len(), if affirmed { 2 } else { 1 });
        if affirmed {
            assert!(
                matches!(review.records[RECORD].finding.supported_fact(),Some(Fact::Framing{field_separators,..}) if field_separators== &[" ","\t","\r"])
            );
        }
    }
}
