// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

fn offer() -> Offer<'static> {
    Offer {
        context: "Source excerpts".into(),
        evidence: BTreeMap::from([("evidence:0:24", "Request uses code 0x49.")]),
        row_cells: BTreeMap::new(),
        headers: BTreeMap::new(),
        names: BTreeSet::new(),
        operative_evidence: BTreeSet::new(),
        catalogue_table: None,
        fragmented_selector: None,
        detailed: None,
    }
}

#[test]
fn a_new_catalogue_column_reconsiders_only_irrelevant_negative_occurrences() {
    let c = "evidence:36:37";
    let count = "evidence:38:39";
    let heading = "evidence:2:14";
    let elsewhere = "evidence:58:59";
    let mut offer = Offer {
        evidence: BTreeMap::from([(c, "C"), (count, "1"), (elsewhere, "c")]),
        names: BTreeSet::from(["C"]),
        headers: BTreeMap::from([(c, BTreeSet::from([heading]))]),
        row_cells: BTreeMap::from([("evidence:35:40", vec![c, count])]),
        catalogue_table: Some(TableContext {
            table_start: 0,
            leading_row_and_headers: vec![TableCell {
                evidence: heading,
                quote: "Message Type",
                column: 0,
                column_span: 1,
                row: 0,
            }],
            cited_row: vec![TableCell {
                evidence: c,
                quote: "C",
                column: 0,
                column_span: 1,
                row: 1,
            }],
        }),
        ..offer()
    };
    let supported = CatalogueDecision {
        table_start: 0,
        column: Some(SelectorColumn {
            column: 0,
            encoding: Encoding::Text,
        }),
    };
    let previous = |issue| IdentifierReview {
        context_fingerprint: offer.fingerprint(),
        assessment: IdentifierAssessment::Unresolved { issue },
        catalogue: None,
    };
    assert!(
        offer.reconsiders_with_catalogue(&previous(IdentifierIssue::NoProposal), Some(&supported))
    );
    let negative = |evidence: &str| {
        previous(IdentifierIssue::SourceAuthority {
            role: SourceRole::Reserved,
            evidence: Some(evidence.into()),
        })
    };
    assert!(offer.reconsiders_with_catalogue(&negative(elsewhere), Some(&supported)));
    assert!(!offer.reconsiders_with_catalogue(&negative(count), Some(&supported)));
    assert!(!offer.reconsiders_with_catalogue(&negative(c), Some(&supported)));
    let wrong_cell = negative(count);
    let right_cell = negative(c);
    let whole_row = negative("evidence:35:40");
    let wrong_case = negative(elsewhere);
    offer.fragmented_selector = Some("C");
    offer.catalogue_table.as_mut().unwrap().cited_row[0].quote = "C Measure the interval";
    assert!(offer.reconsiders_with_catalogue(&wrong_cell, Some(&supported)));
    assert!(!offer.reconsiders_with_catalogue(&right_cell, Some(&supported)));
    assert!(!offer.reconsiders_with_catalogue(&whole_row, Some(&supported)));
    offer.catalogue_table.as_mut().unwrap().cited_row[0].quote = "c";
    assert!(!offer.reconsiders_with_catalogue(&wrong_case, Some(&supported)));
}

#[test]
fn reviewed_catalogue_selects_one_column_and_projects_literal_values() {
    let evidence = "evidence:30:38";
    let selector_header = "evidence:5:16";
    let cell = |row, column, evidence, quote| TableCell {
        row,
        column,
        column_span: 1,
        evidence,
        quote,
    };
    let mut table = TableContext {
        table_start: 4,
        leading_row_and_headers: vec![
            cell(0, 1, selector_header, "Command code"),
            cell(0, 2, "evidence:16:25", "Parameter count"),
        ],
        cited_row: vec![
            cell(1, 0, "evidence:20:24", "SEND"),
            cell(1, 1, evidence, "7 (0x07)"),
            cell(1, 2, "evidence:40:41", "2"),
        ],
    };
    let offer = Offer {
        context: "Original table excerpt".into(),
        evidence: BTreeMap::from([(evidence, "7 (0x07)")]),
        headers: BTreeMap::from([(evidence, BTreeSet::from([selector_header]))]),
        ..offer()
    };
    let mut columns = BTreeMap::new();
    assert!(
        table
            .selector_grammar()
            .unwrap()
            .ends_with("column ::= \"1\"\n")
    );
    let assessment = offer
        .interpret_catalogue(&table, &mut columns, |prompt, _| {
            Ok::<_, ()>(match prompt {
                SELECTOR_COLUMN => r#"{"column":1,"encoding":"integer"}"#.into(),
                _ => panic!("the catalogue already has an authority review"),
            })
        })
        .unwrap();
    assert!(matches!(
        assessment,
        IdentifierAssessment::ModelSupported {
            value: Literal::Integer(7),
            ..
        }
    ));
    assert!(offer.validates(&assessment));
    let mut recovered = BTreeMap::new();
    assert_eq!(
        offer.interpret_catalogue(&table, &mut recovered, |prompt, _| {
            Ok::<_, ()>(match prompt {
                SELECTOR_COLUMN => r#"{"column":2,"encoding":"integer"}"#.into(),
                RECOVER_SELECTOR_COLUMN => r#"{"column":1,"encoding":"integer"}"#.into(),
                _ => panic!("unexpected selector request"),
            })
        }),
        Ok(assessment.clone())
    );
    let mut unsupported = BTreeMap::new();
    assert!(matches!(
        offer.interpret_catalogue(&table, &mut unsupported, |prompt, _| {
            assert_eq!(prompt, SELECTOR_COLUMN);
            Ok::<_, ()>("null".into())
        }),
        Ok(IdentifierAssessment::Unresolved { .. })
    ));
    assert_eq!(
        offer.interpret_catalogue(&table, &mut columns, |_, _| Err(
            "unnecessary model request"
        )),
        Ok(assessment)
    );
    table.cited_row[1].quote = "7 (0x08)";
    assert!(matches!(
        offer.interpret_catalogue(&table, &mut columns, |_, _| Err(
            "unnecessary model request"
        )),
        Ok(IdentifierAssessment::Unresolved { .. })
    ));
}

#[test]
fn repeated_selector_retrieves_one_definition_and_withholds_ambiguous_rows() {
    let catalogue = "## Catalogue\n| Code | Function |\n| --- | --- |\n| 7 | READ |\n\n";
    let definition = "## Read input\n| Field | Description |\n| --- | --- |\n| Code | 7 (0x07) |\n| Function | GETINPUT |\n\n";
    for (source, unique) in [
        (format!("{catalogue}{definition}"), true),
        (format!("{catalogue}{definition}{definition}"), false),
    ] {
        let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(&source);
        let tables = crate::workflows::chunked_transform::logical_rows::reconstruct(&analysis);
        let mut builder = Builder::default();
        builder
            .structure(&SourceTree::parse(&source), &tables, &source)
            .unwrap();
        let graph = builder.finish();
        let header_evidence = graph
            .nodes
            .iter()
            .find_map(|node| match &node.data {
                NodeData::Evidence { span, quote }
                    if span.start < catalogue.len() && quote == "Code" =>
                {
                    Some(node.id.clone())
                }
                _ => None,
            })
            .unwrap();
        let assessment = IdentifierAssessment::ModelSupported {
            proposal: Proposal {
                encoding: Encoding::Integer,
                token: "7".into(),
                evidence: String::new(),
            },
            value: Literal::Integer(7),
            header_evidence: Some(header_evidence),
        };
        let row = catalogue_definition_row(&graph, &assessment);
        assert_eq!(row.is_some(), unique);
        if let Some(span) = row {
            assert!(source[span].contains("| Code | 7 (0x07) |"));
        }
    }
}

#[test]
fn normalizes_an_explicit_numeric_literal_after_two_agreeing_requests() {
    let offer = offer();
    let mut replies = [
        r#"{"encoding":"integer","token":"0x49","evidence":"evidence:0:24"}"#,
        r#"{"source_role":"current_definition","literal_role":"message_discriminator"}"#,
    ]
    .into_iter();
    let assessment = offer
        .interpret_with(|_, _| Ok::<_, ()>(replies.next().unwrap().into()))
        .unwrap();
    assert!(matches!(
        assessment,
        IdentifierAssessment::ModelSupported {
            value: Literal::Integer(73),
            ..
        }
    ));
    assert!(offer.validates(&assessment));
    assert!(replies.next().is_none());
}

#[test]
fn unmatched_evidence_or_substrings_never_reach_semantic_verification() {
    for reply in [
        r#"{"encoding":"integer","token":"49","evidence":"evidence:0:24"}"#,
        r#"{"encoding":"integer","token":"0x49","evidence":"evidence:10:17"}"#,
        r#"{"encoding":"integer","token":"0x49","evidence":"evidence:0:24","extra":false}"#,
    ] {
        let assessment = offer()
            .interpret_with(|prompt, _| {
                assert_eq!(prompt, INTERPRET);
                Ok::<_, ()>(reply.into())
            })
            .unwrap();
        let expected = if reply.contains("extra") {
            IdentifierIssue::NoProposal
        } else {
            IdentifierIssue::InvalidLiteralEvidence
        };
        assert_eq!(
            assessment,
            IdentifierAssessment::Unresolved { issue: expected }
        );
    }
}

#[test]
fn exact_source_text_does_not_override_verification_or_transport_failure() {
    let propose = r#"{"encoding":"text","token":"Request","evidence":"evidence:0:24"}"#;
    let assessment = offer()
        .interpret_with(|prompt, _| {
            Ok::<_, ()>(
                if prompt == INTERPRET {
                    propose
                } else {
                    r#"{"source_role":"example","literal_role":"message_discriminator"}"#
                }
                .into(),
            )
        })
        .unwrap();
    assert!(matches!(
        assessment,
        IdentifierAssessment::Unresolved {
            issue: IdentifierIssue::SourceAuthority {
                role: SourceRole::Example,
                evidence: Some(_)
            }
        }
    ));
    assert_eq!(
        offer().interpret_with(|_, _| Err("transport error")),
        Err("transport error")
    );
}

#[test]
fn table_interpretation_checks_case_and_same_column_header_evidence() {
    let offer = Offer {
        context: "Original table excerpts".into(),
        evidence: BTreeMap::from([("evidence:30:31", "c"), ("evidence:32:33", "C")]),
        names: BTreeSet::from(["C"]),
        operative_evidence: BTreeSet::new(),
        catalogue_table: None,
        fragmented_selector: None,
        detailed: None,
        row_cells: BTreeMap::from([("evidence:30:33", vec!["evidence:30:31", "evidence:32:33"])]),
        headers: BTreeMap::from([
            ("evidence:30:31", BTreeSet::from(["evidence:5:16"])),
            ("evidence:32:33", BTreeSet::from(["evidence:20:24"])),
        ]),
    };
    let wrong_case = r#"{"encoding":"text","token":"c","evidence":"evidence:30:31"}"#;
    let assessment = offer
        .interpret_with(|prompt, _| {
            assert_eq!(prompt, INTERPRET);
            Ok::<_, ()>(wrong_case.into())
        })
        .unwrap();
    assert_eq!(
        assessment,
        IdentifierAssessment::Unresolved {
            issue: IdentifierIssue::InvalidLiteralEvidence
        }
    );

    let propose_row = r#"{"encoding":"text","token":"C","evidence":"evidence:30:33"}"#;
    let mut assessment = offer
        .interpret_with(|prompt, context| {
            if prompt == INTERPRET {
                Ok::<_, ()>(propose_row.into())
            } else if prompt == VERIFY {
                assert!(context.contains("\"evidence\":\"evidence:32:33\""));
                assert!(
                    context.ends_with("MATCHED COLUMN HEADING EVIDENCE ID\n\"evidence:20:24\"")
                );
                Ok(serde_json::json!({
                    "source_role":"current_definition",
                    "literal_role":"message_discriminator"
                })
                .to_string())
            } else {
                assert_eq!(prompt, AUTHORITY);
                assert!(context.ends_with("SELECTED EVIDENCE ID\nevidence:32:33"));
                Ok("current_definition".into())
            }
        })
        .unwrap();
    assert!(matches!(
        assessment,
        IdentifierAssessment::ModelSupported { .. }
    ));
    assert!(offer.validates(&assessment));
    if let IdentifierAssessment::ModelSupported {
        header_evidence, ..
    } = &mut assessment
    {
        *header_evidence = Some("evidence:5:16".into());
    }
    assert!(!offer.validates(&assessment));
}

#[test]
fn paired_detail_label_and_value_need_independent_wire_role_support() {
    let source = "# Inventory entry\n\n| Property | Entry |\n| --- | --- |\n| Name | READ |\n| Opcode | 50 (0x32) |\n| Arguments | None |\n";
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let structure = SourceTree::from_analysis(&analysis);
    let tables = super::super::super::logical_rows::reconstruct(&analysis);
    let mut builder = Builder::default();
    builder.structure(&structure, &tables, source).unwrap();
    let graph = builder.finish();
    let row = tables[0]
        .rows
        .iter()
        .flat_map(|group| &group.source_rows)
        .find(|row| row.cells.iter().any(|cell| cell.source.quote == "READ"))
        .unwrap();
    let row_id = format!("evidence:{}:{}", row.source.span.start, row.source.span.end);
    let context = table_context(&graph, &BTreeSet::from([row_id.as_str()]));
    let detail = detail_selector(
        &graph,
        source,
        &context[row_id.as_str()],
        &BTreeSet::from(["READ"]),
    )
    .unwrap();
    assert_eq!(detail.label.quote, "Opcode");
    assert_eq!(detail.selector.quote, "50 (0x32)");
    let offer = Offer {
        evidence: BTreeMap::from([(detail.selector.evidence, detail.selector.quote)]),
        headers: BTreeMap::from([(
            detail.selector.evidence,
            BTreeSet::from([detail.label.evidence]),
        )]),
        ..offer()
    };
    let supported = offer
        .interpret_detail(&detail, |prompt, context| {
            assert_eq!(prompt, DETAIL_SELECTOR);
            assert!(context.contains("Opcode"));
            Ok::<_, ()>(
                r#"{"source_role":"current_definition","literal_role":"message_discriminator"}"#
                    .into(),
            )
        })
        .unwrap();
    assert!(matches!(
        supported,
        IdentifierAssessment::ModelSupported {
            value: Literal::Integer(50),
            ..
        }
    ));
    let unsupported = offer
        .interpret_detail(&detail, |_, _| {
            Ok::<_, ()>(
                r#"{"source_role":"example","literal_role":"message_discriminator"}"#.into(),
            )
        })
        .unwrap();
    assert!(matches!(
        unsupported,
        IdentifierAssessment::Unresolved { .. }
    ));
}
