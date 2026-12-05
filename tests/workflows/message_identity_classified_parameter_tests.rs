use super::super::assertion_staging::stage_window_assertions;
use super::*;

#[test]
fn classified_parameter_columns_are_independent_of_header_names_and_order() {
    let source = "| Meaning | Symbol |\n| --- | --- |\n| Velocity | speed |\n\nText.\n\n| Parameter | Description |\n| --- | --- |\n| legacy | Old |\n";
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let columns = std::collections::BTreeMap::from([(0, (1, 0))]);
    let definitions = classified_parameter_definitions(&analysis, &columns);
    assert_eq!(definitions.len(), 1);
    assert_eq!(definitions[0].parameter, "speed");
    assert_eq!(definitions[0].description, "Velocity");
    assert_eq!(definitions[0].row_line, 3);
    assert!(
        classified_parameter_definitions(&analysis, &std::collections::BTreeMap::new()).is_empty()
    );
    assert_eq!(
        parameter_definitions_from_analysis(&analysis)[0].parameter,
        "legacy"
    );
}

#[test]
fn classified_definitions_keep_opaque_identifiers_and_distinct_source_rows() {
    let source = concat!(
        "# Återställning\n\n",
        "<table><tr><th>Libellé</th><th>Rôle</th></tr>",
        "<tr><td>réseau-ID</td><td>Network identifier</td></tr>",
        "<tr><td>reserved</td><td>Document option</td></tr>",
        "<tr><td>01</td><td>First slot</td></tr>",
        "<tr><td>1</td><td>Second slot</td></tr></table>",
    );
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let first = source.find("<tr>").unwrap();
    let selected = std::collections::BTreeMap::from([(first, (0, 1))]);
    let definitions = classified_parameter_definitions(&analysis, &selected);
    let names: Vec<_> = definitions
        .iter()
        .map(|definition| definition.parameter.as_str())
        .collect();
    assert_eq!(names, ["réseau-ID", "reserved", "01", "1"]);
    for definition in &definitions {
        assert_eq!(
            serde_json::to_value(definition).unwrap()["identifier_evidence"],
            "classified_column_hypothesis"
        );
        assert_eq!(definition.section, "# Återställning");
        assert_eq!(definition.row_line, 3);
        assert_eq!(
            &source[definition.source_byte_offset..][..definition.row_quote.len()],
            definition.row_quote
        );
    }
    assert!(
        definitions
            .windows(2)
            .all(|pair| pair[0].source_byte_offset < pair[1].source_byte_offset)
    );
}

#[test]
fn classified_definitions_skip_rows_with_ambiguous_column_alignment() {
    let source = concat!(
        "<table><tr><th>Label</th><th>Role</th></tr>",
        "<tr><td colspan=\"2\">both</td></tr>",
        "<tr><td>local-id</td><td>Meaning</td></tr></table>",
    );
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let selected = std::collections::BTreeMap::from([(source.find("<tr>").unwrap(), (0, 1))]);
    let definitions = classified_parameter_definitions(&analysis, &selected);
    assert_eq!(definitions.len(), 1);
    assert_eq!(definitions[0].parameter, "local-id");
}

#[test]
fn positional_parameter_link_keeps_a_different_delimited_row_name_unresolved() {
    let source = concat!(
        "| Label | Meaning |\n| --- | --- |\n",
        "| PumpRate | Flow target |\n",
        "| pumpRate | Backup target |\n",
        "| Temp-Δ | Temperature state |\n",
        "\n",
        "| Label | Meaning |\n| --- | --- |\n",
        "| Outside | Separate table attribute |\n",
    );
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let header = "| Label | Meaning |";
    let classified =
        std::collections::BTreeMap::from([(0, (0, 1)), (source.rfind(header).unwrap(), (0, 1))]);
    let definitions = classified_parameter_definitions(&analysis, &classified);
    assert_eq!(definitions.len(), 4);
    let row = "| PumpRate | Flow target |\n";
    let assertion = |statement: &str| ParameterFact {
        statement: statement.to_owned(),
        parameter: "PumpRate".to_owned(),
        section: String::new(),
        evidence_quote: row.to_owned(),
        source_byte_offset: source.find(row).unwrap(),
    };
    let assertions = [
        assertion("The parameter 'pumpRate' is the backup target."),
        assertion("The parameter “Temp-Δ” depends on `pumpRate`."),
        assertion("`PumpRate` uses `pumpRate` as a fallback."),
        assertion("The setting refers to 'Outside'."),
        assertion("Flow target entry."),
    ];
    let result = resolve_parameter_entities(source, &definitions, &assertions, &Default::default());
    assert_eq!(
        result.entities[0].assertions,
        vec![&assertions[2], &assertions[3], &assertions[4]]
    );
    assert_eq!(
        result.unresolved_assertions,
        vec![&assertions[0], &assertions[1]]
    );
    assert_eq!(result.ambiguous_row_assertions.len(), 2);
    let first = &result.ambiguous_row_assertions[0];
    assert_eq!(first.unresolved_assertion_index, 0);
    assert_eq!(first.anchored_parameter, "PumpRate");
    assert_eq!(first.other_delimited_parameters, ["pumpRate"]);
    let second = &result.ambiguous_row_assertions[1];
    assert_eq!(second.other_delimited_parameters, ["Temp-Δ", "pumpRate"]);
    assert!(result.entities[1].assertions.is_empty());
    assert!(!result.entities[0].assertion_semantics_verified);
}

#[test]
fn classified_parameters_project_properties_from_agreed_roles() {
    let source = concat!(
        "| Format | Meaning | Symbol | Unit |\n",
        "| --- | --- | --- | --- |\n",
        "| whole number | Measured mass | βάρος | legacy distraction |\n",
    );
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
    let definitions = classified_parameter_definitions(
        &analysis,
        &std::collections::BTreeMap::from([(0, (2, 1))]),
    );
    let property_columns = std::collections::BTreeMap::from([(
        0,
        ClassifiedParameterProperties {
            columns: std::collections::BTreeMap::from([
                (0, "data_type".into()),
                (3, "description".into()),
            ]),
            rows: std::collections::BTreeSet::from([source.find("| whole").unwrap()]),
        },
    )]);
    let resolved = resolve_parameter_entities(source, &definitions, &[], &property_columns);
    let entity = &resolved.entities[0];
    assert_eq!(entity.definition.parameter, "βάρος");
    assert_eq!(entity.properties.len(), 1);
    assert_eq!(entity.properties[0].kind, "data_type");
    assert_eq!(entity.properties[0].value, "whole number");
    assert_eq!(entity.properties[0].column, 1);
}

#[test]
fn classified_parameter_links_follow_exact_rows_with_repeated_names() {
    let row = "| Enter only when dry | 容器/β |\n";
    let header = "| Condition | Label |\n| --- | --- |\n";
    let source = format!("## Room Ω\n{header}{row}\n## Room Δ\n{header}{row}");
    let normalized = simplelexer::tablelexer::normalize_table_text(&source);
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(&source);
    let headers = source
        .match_indices(header)
        .map(|(start, _)| (start, (1, 0)))
        .collect();
    let definitions = classified_parameter_definitions(&analysis, &headers);
    assert_eq!(definitions.len(), 2);
    let mut candidates = Vec::new();
    for (offset, _) in normalized.text.match_indices(row) {
        let (staged, rejected) = stage_window_assertions(
            r#"{"facts":[{"statement":"Enter only when dry.","segment_id":"S1"}]}"#,
            &normalized.text,
            offset..offset + row.len(),
            "window-0-candidate-",
            candidates.len(),
        )
        .unwrap();
        assert_eq!(rejected.len(), 0);
        candidates.extend(staged);
    }
    let inventory = parameter_facts_in_document(
        &candidates,
        &[&normalized.text],
        &[0],
        &normalized.text,
        &normalized,
        &source,
        Some(&definitions),
    );
    assert_eq!(inventory.len(), 2);
    assert_eq!(inventory[0].parameter, "容器/β");
    assert_eq!(inventory[0].section, "## Room Ω");
    assert_eq!(inventory[1].section, "## Room Δ");
    assert!(inventory.iter().all(|fact| fact.evidence_quote == row));
    let resolved =
        resolve_parameter_entities(&source, &definitions, &inventory, &Default::default());
    assert_eq!(resolved.entities[0].assertions, [&inventory[0]]);
    assert_eq!(resolved.entities[1].assertions, [&inventory[1]]);
    assert!(resolved.unresolved_assertions.is_empty());
    let audit = parameter_coverage_in_document(
        &candidates,
        &[&normalized.text],
        &[0],
        &analysis,
        &normalized,
        &inventory,
    );
    assert_eq!((audit.unresolved, audit.matched, audit.other), (2, 2, 0));
}
