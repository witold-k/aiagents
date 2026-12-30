// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn keyed_facets_withhold_ambiguous_values_and_attributes() {
    let (binding, facets) = exact_key_template("trim=&lt;integer -4 to 7&gt;").unwrap();
    assert_eq!(
        binding,
        Binding::Key {
            name: "trim".into(),
            separator: "=".into()
        }
    );
    assert_eq!(
        facets,
        [
            FieldProperty::Binding {},
            FieldProperty::PrimitiveType {
                value: PrimitiveType::Integer
            },
            FieldProperty::IntegerInterval {
                minimum: -4,
                maximum: 7
            },
        ]
    );
    assert_eq!(
        exact_key_template("trim=").unwrap().1,
        [FieldProperty::Binding {}]
    );
    for adverse in [
        "Example: trim=&lt;integer -4 to 7&gt;",
        "trim=&lt;integer -4 to 7&gt; only when enabled",
        "trim=&lt;integer -4 to 7 if enabled&gt;",
        "trim=-4",
        "trim=&lt;integer&gt; other=&lt;decimal&gt;",
        "trim=&lt;integer -4 or 7&gt;",
    ] {
        assert!(exact_key_template(adverse).is_none(), "{adverse}");
    }
}

#[test]
fn ordered_measurements_prove_only_their_own_binding_type_and_unit() {
    let column = "float input reference in volts, measured at input float reference load in amps, measured under load int correction is product specific";
    let at = 100;
    let found = positional_witnesses(&(at..at + column.len()), column, 3, true);
    assert_eq!(found.len(), 6);
    assert!(matches!(&found[0].binding, Binding::Position { index: 0 }));
    assert!(matches!(&found[3].binding, Binding::Position { index: 1 }));
    assert_eq!(
        found[2].property,
        FieldProperty::Unit {
            unit: "volts".into()
        }
    );
    let second = &found[5];
    assert_eq!(
        second.property,
        FieldProperty::Unit {
            unit: "amps".into()
        }
    );
    assert_eq!(
        &column[second.span.start - at..second.span.end - at],
        "float reference load in amps, measured under load"
    );
    assert!(positional_witnesses(&(at..at + column.len()), column, 2, true).is_empty());
    assert!(positional_witnesses(&(at..at + 4), "text", 1, false).is_empty());
    assert!(matches!(
        positional_witnesses(&(at..at + 4), "text", 1, true)[0].binding,
        Binding::Payload {}
    ));
}

#[test]
fn ownership_conflict_and_worked_rows_never_supply_field_evidence() {
    let source = r#"<table><tr><th>Type</th><th>Description</th><th>Count</th><th>Fields</th></tr>
<tr><td rowspan="2">READ</td><td>Report calibration offset.</td><td>1</td><td>offset=&lt;integer -4 to 7&gt;</td></tr>
<tr><td>Worked example</td><td></td><td>forged=&lt;integer&gt;</td></tr>
<tr><td>PEER</td><td>Another declaration</td><td>1</td><td>offset=&lt;integer 5 to 9&gt;</td></tr></table>"#;
    let (graph, declarations) = super::super::tests::graph(source, &["READ", "PEER"]);
    let index = super::super::super::message_projection::project(&graph);
    let catalogue = Catalogue::from_graph(&graph);
    let owner = |id: &str| id.replacen("declaration:", "entity:", 1);
    let entity = owner(&declarations[0]);
    let subject = message_formalization::subject(&entity);
    let authority = format!("{subject}:operative");
    let proof = |name: &str| {
        let start = source.find(name).unwrap();
        message_formalization::evidence_id(&(start..start + name.len()))
    };
    let operative = |name| Record {
        evidence: [proof(name)].into(),
        requires: [subject.clone()].into(),
        finding: Finding::ModelSupported {
            fact: Fact::OperativeDefinition {
                message: subject.clone(),
            },
        },
    };
    let mut records = BTreeMap::from([(authority.clone(), operative("READ"))]);
    let admitted = catalogue
        .field_properties(&index[&entity], &subject, &records)
        .unwrap();
    assert_eq!(admitted.records.len(), 3);
    let (binding_id, _) = admitted
        .records
        .iter()
        .find(|(id, _)| id.ends_with(":binding"))
        .unwrap();
    assert!(
        admitted
            .records
            .iter()
            .filter(|(id, _)| !id.ends_with(":binding"))
            .all(|(_, v)| v.requires.contains(binding_id))
    );
    assert!(
        admitted
            .records
            .values()
            .all(|v| !v.evidence.contains(&proof("offset=&lt;integer 5 to 9&gt;")))
    );
    records.insert(authority, operative("PEER"));
    assert!(
        catalogue
            .field_properties(&index[&entity], &subject, &records)
            .is_none()
    );
}

#[test]
fn literal_domain_and_index_start_each_require_their_own_normative_statement() {
    let literal = exact_key_template("mode=one of {fast,normal}").unwrap();
    assert_eq!(
        literal.1[1],
        FieldProperty::LiteralDomain {
            values: ["fast".into(), "normal".into()].into()
        }
    );
    assert!(exact_key_template("mode={fast,normal}").is_none());
    assert!(exact_key_template("mode=one of {fast,normal} when enabled").is_none());
    let definition = "Each sensor uses an index, starting at index 2 (that is, sensor2, sensor3). There is no maximum index for sensor. sensor2=&lt;decimal&gt; sensor3=&lt;decimal&gt; ...";
    let span = 0..definition.len();
    let proof = indexed_witnesses(&span, definition);
    assert_eq!(proof.len(), 1);
    assert_eq!(
        proof[0].binding,
        Binding::IndexedKey {
            prefix: "sensor".into(),
            separator: "=".into(),
            domain: IndexDomain {
                minimum: 2,
                maximum: None
            }
        }
    );
    for changed in [
        definition.replace("no maximum index", "a maximum index"),
        definition.replace("starting at index 2", "for example index 2"),
        definition.replace("index 2", "index 1"),
        definition.replace("sensor2, sensor3", "peer2, peer3"),
    ] {
        assert!(
            indexed_witnesses(&(0..changed.len()), &changed).is_empty(),
            "{changed}"
        );
    }
}

#[test]
fn guarded_templates_keep_the_exact_qualifier_separate_from_the_value() {
    let source = "mode=one of {Ön,off}; if mode=fast and a signed probe is fitted, supply depth=&lt;integer -4 to 7&gt;.";
    let original = 25..25 + source.len();
    let found = guarded_key_witnesses(&original, source);
    assert_eq!(found.len(), 3);
    for witness in found {
        let (start, end) = witness.condition.unwrap();
        assert_eq!(
            &source[start - 25..end - 25],
            "if mode=fast and a signed probe is fitted"
        );
        assert_eq!(
            &source[witness.span.start - 25..witness.span.end - 25],
            "depth=&lt;integer -4 to 7&gt;"
        );
        assert!(matches!(witness.binding,Binding::Key { name, .. } if name=="depth"));
    }
    for source in [
        "For example, if mode=fast, supply depth=&lt;integer&gt;.",
        "If mode=fast, supply depth=3.",
        "When mode=fast, supply depth=&lt;integer&gt; or return an error.",
    ] {
        assert!(
            guarded_key_witnesses(&(0..source.len()), source).is_empty(),
            "{source}"
        );
    }
}
#[test]
fn classification_disagreement_only_preserves_the_identical_reviewed_owner() {
    let alternative =
        |category: &str, origin, name: &str, token: &str, row: &str| DeclarationAlternative {
            category: category.into(),
            origin,
            name: name.into(),
            name_evidence: token.into(),
            declaration_evidence: row.into(),
            aliases: Vec::new(),
        };
    let reviewed = || {
        alternative(
            "message",
            DeclarationOrigin::ReviewedOriginalCatalogue,
            "TOTAL",
            "evidence:723:728",
            "evidence:715:981",
        )
    };
    let asserted = |name, token, row| {
        alternative(
            "notice selector",
            DeclarationOrigin::ExtractedAssertion,
            name,
            token,
            row,
        )
    };
    let same = || asserted("TOTAL", "evidence:723:728", "evidence:715:981");
    let declaration = |identity_conflict, alternatives| NodeData::Declaration {
        alternatives,
        identity_conflict,
        category_disagreement: true,
    };
    let original = declaration(false, vec![same(), reviewed()]);
    assert_eq!(
        physical_alternative(&original).map(|a| a.origin),
        Some(DeclarationOrigin::ReviewedOriginalCatalogue)
    );
    for rejected in [
        declaration(true, vec![same(), reviewed()]),
        declaration(false, vec![same(), same()]),
        declaration(
            false,
            vec![
                asserted("total", "evidence:723:728", "evidence:715:981"),
                reviewed(),
            ],
        ),
        declaration(
            false,
            vec![
                asserted("TOTAL", "evidence:731:736", "evidence:715:981"),
                reviewed(),
            ],
        ),
        declaration(
            false,
            vec![
                asserted("TOTAL", "evidence:723:728", "evidence:711:981"),
                reviewed(),
            ],
        ),
    ] {
        assert!(physical_alternative(&rejected).is_none());
    }
}

#[test]
fn fused_selector_spelling_requires_the_declaration_and_a_separate_frame() {
    let source = "<table><tr><th>Label</th><th>Description</th><th>Count</th><th>Fields</th></tr><tr><td>Reply</td><td>mode identifies the requested layout.</td><td>1</td><td>Textmode=, where id is one of {fast,slow}</td></tr></table>";
    let (graph, _) = super::super::tests::graph(source, &["Reply"]);
    let catalogue = Catalogue::from_graph(&graph);
    let row = catalogue.rows.last().unwrap();
    let field = &row.cells[3];
    let subject = "message_semantic:entity:123";
    let frame = |owner: &str, key: &str, value: &str, at: &Range<usize>| {
        BTreeMap::from([(
            format!("{owner}:source_frame_selector:800"),
            Record {
                requires: BTreeSet::new(),
                evidence: [message_formalization::evidence_id(at)].into(),
                finding: Finding::Structural {
                    fact: Fact::DocumentedFrameSelector {
                        message: owner.into(),
                        key: key.into(),
                        value: value.into(),
                    },
                },
            },
        )])
    };
    let found = selector_binding(
        subject,
        row,
        field,
        &frame(subject, "mode", "fast", field.span),
    )
    .unwrap();
    assert_eq!(found.property, FieldProperty::Binding {});
    assert!(matches!(found.binding, Binding::Key { name, .. } if name=="mode"));
    assert!(
        found
            .corroboration
            .contains(&message_formalization::evidence_id(row.cells[1].span))
    );
    for changed in [
        frame("another owner", "mode", "fast", field.span),
        frame(subject, "Mode", "fast", field.span),
        frame(subject, "ode", "fast", field.span),
        frame(subject, "mode", "FAST", field.span),
        frame(subject, "mode", "fast", row.cells[1].span),
        BTreeMap::new(),
    ] {
        assert!(selector_binding(subject, row, field, &changed).is_none());
    }
}

#[test]
fn separate_labels_disambiguate_adjacent_placeholders_only_in_their_own_row() {
    fn found(description: &str, fields: &str) -> Vec<String> {
        let source = format!(
            "<table><tr><th>Label</th><th>Description</th><th>Count</th><th>Fields</th></tr><tr><td>Report</td><td>{description}</td><td>0</td><td>{fields}</td></tr><tr><td>Peer</td><td>Material (stock) and drawer (bin)</td><td>1</td><td>stock=</td></tr></table>"
        );
        let (graph, _) = super::super::tests::graph(&source, &["Report", "Peer"]);
        let catalogue = Catalogue::from_graph(&graph);
        let row = &catalogue.rows[1];
        labelled_placeholders(row, &row.cells[3])
            .into_iter()
            .flatten()
            .map(|w| {
                assert_eq!(w.property, FieldProperty::Binding {});
                source[w.span].to_owned()
            })
            .collect()
    }
    let labels = "Material (stock) and drawer (bin)";
    assert_eq!(found(labels, "(Optional)stock=bin="), ["stock", "bin"]);
    for (description, fields) in [
        ("Material (stock)", "stock=bin="),
        (
            "If enabled, material (stock) and drawer (bin)",
            "stock=bin=",
        ),
        (labels, "stock=Bin="),
        (labels, "stock=bin=1"),
        (labels, "stock=stock="),
    ] {
        assert!(found(description, fields).is_empty());
    }
}

#[test]
fn an_inherited_qualifier_needs_a_separate_conditional_field_proof() {
    let source = r#"<table><tr><th>Message</th><th>Count</th><th>Condition</th><th>Description</th><th>Fields</th></tr>
<tr><td rowspan="2">MARK</td><td rowspan="2">0 minimum</td><td rowspan="2">If a proof sheet is installed</td><td>First row.</td><td>page=</td></tr>
<tr><td>Margin (edge) and length (run)</td><td>edge=run=</td></tr></table>"#;
    let (graph, _) = super::super::tests::graph(source, &["MARK"]);
    let catalogue = Catalogue::from_graph(&graph);
    let owner = &catalogue.rows[1].cells[0];
    let count = &catalogue.rows[1].cells[1];
    let row = &catalogue.rows[2];
    let field = &row.cells[1];
    assert!(labelled_placeholders(row, field).is_some());
    assert!(!catalogue.self_contained_field_row(row, owner, count, field));
}

#[test]
fn comma_separated_typed_labels_need_a_matching_count_and_distinct_names() {
    let source = "decimal depth, integer count, text label";
    let witnesses = typed_position_list(&(20..20 + source.len()), source, 3).unwrap();
    assert_eq!(witnesses.len(), 6);
    assert_eq!(
        &source[witnesses[2].span.start - 20..witnesses[2].span.end - 20],
        "integer count"
    );
    assert!(matches!(
        witnesses[3].property,
        FieldProperty::PrimitiveType {
            value: PrimitiveType::Integer
        }
    ));
    assert!(matches!(
        witnesses[5].binding,
        Binding::Position { index: 2 }
    ));
    for (text, count) in [
        (source, 2),
        ("decimal depth, integer depth", 2),
        ("decimal depth, integer count if selected", 2),
        ("decimal depth, or count", 2),
        ("example depth, integer count", 2),
        ("decimal depth, count=3", 2),
    ] {
        assert!(typed_position_list(&(0..text.len()), text, count).is_none());
    }
}
