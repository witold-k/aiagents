// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

const SOURCE: &str = "## Transport\nASCII messages end in LF. Fields are separated by a space.\n## Grammar\n```\n<msg>::=<a><b>\n<a>::='r'\n<b>::='x'\n```\n";
const RESPONSE: &str = r#"{"encoding":"ASCII","delimiters":["\n"],"field_separators":[" "],"comment_prefix":null,"evidence":[1,2]}"#;

fn fixture() -> SemanticIr {
    let grammar = SOURCE.find("## Grammar").unwrap();
    let block = SOURCE.find("```").unwrap();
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
                span: grammar..SOURCE.len(),
            },
        )
        .unwrap();
    builder
        .node(
            "syntax",
            NodeData::Block {
                block_kind: StructuralBlock::FencedCode,
                span: block..SOURCE.len(),
            },
        )
        .unwrap();
    SemanticIr {
        schema_version: PROJECTED_MESSAGE_SCHEMA_VERSION,
        document: Document {
            name: "synthetic.md".into(),
            source_fingerprint: extraction_fingerprint(SOURCE, &[]),
            source_bytes: SOURCE.len(),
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
        .interpret_with(|prompt, _| {
            Ok::<_, ()>(
                if prompt == PROPOSE {
                    RESPONSE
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
fn invalid_evidence_and_unconfirmed_coverage_do_not_create_document_framing() {
    let ir = fixture();
    let offer = Offer::new(&ir, SOURCE).unwrap();
    for response in [RESPONSE.into(), RESPONSE.replace("[1,2]", "[7]")] {
        let review = offer
            .interpret_with(|prompt, _| {
                Ok::<_, ()>(if prompt == PROPOSE {
                    response.clone()
                } else {
                    r#"{"entailed":false}"#.into()
                })
            })
            .unwrap();
        assert!(offer.bind(&review).unwrap().is_empty());
    }
}
