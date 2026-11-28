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
