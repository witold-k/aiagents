// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::super::{entity_registry::RegistrySource, logical_rows};
use super::*;
use simplelexer::tablelexer::normalize_table_text;

const SOURCE: &str = concat!(
    "# Worked example\n\n",
    "| Notice | Value |\n| --- | --- |\n| DEMO | 3 |\n| OBSERVED | 4 |\n\n",
    "# Current definitions\n\n",
    "<table>\n",
    "<tr><th rowspan=\"2\">Notice</th><th colspan=\"2\">Body</th></tr>\n",
    "<tr><th>Kind</th><th>Unit</th></tr>\n",
    "<tr><td rowspan=\"2\">SEED</td><td>integer</td><td>seconds</td></tr>\n",
    "<tr><td>allowed value zero</td><td></td></tr>\n",
    "<tr><th>Notice</th><th>Kind</th><th>Unit</th></tr>\n",
    "<tr><td>SCAN</td><td>integer</td><td>cycles</td></tr>\n",
    "</table>\n",
    "\n## Another worked example\n\n",
    "| Key | Spec |\n| --- | --- |\n| EXAMPLE | 3 |\n\n",
    "## Definitions part two\n\n",
    "| Key | Spec |\n| --- | --- |\n| REPEAT | 2 |\n\n",
    "## Definitions part one\n\n",
    "<table><tr><td>Key</td><td>Spec</td></tr><tr><td>ORIGIN</td><td>1</td></tr></table>\n",
);

fn anchor(analysis: &DocumentAnalysis<'_>, name: &str) -> TableDeclaration {
    let offset = SOURCE.find(name).unwrap();
    let (_, row) = analysis.source_row_at(offset).unwrap();
    TableDeclaration {
        name: EntityLocator {
            name: name.into(),
            offset,
        },
        row: row.span.start..row.span.end,
        category: "message".into(),
    }
}

#[test]
fn discovery_uses_the_original_grid_and_rejects_an_embedded_example_table() {
    let analysis = DocumentAnalysis::parse(SOURCE);
    let normalized = normalize_table_text(SOURCE);
    let view = RegistrySource {
        analysis: &analysis,
        normalized: &normalized,
        pre_normalized: SOURCE,
    };
    let mut registry = EntityRegistry::default();
    registry
        .register_original_table_messages(
            &[anchor(&analysis, "DEMO"), anchor(&analysis, "SEED")],
            &view,
        )
        .unwrap();
    let tables = logical_rows::reconstruct(&analysis);
    let declarations = discover_with(&registry, &tables, &analysis, 2, |prompt, context| {
        if prompt == TABLE_AUTHORITY {
            return Ok::<_, ()>(
                if context.contains("Current definitions")
                    && context.contains("\"identifier_grid_column\":0")
                {
                    Authority::Catalogue {
                        identifier_column: 0,
                    }
                } else {
                    Authority::Other
                },
            );
        }
        assert_eq!(prompt, ROW_AUTHORITY);
        Ok(if context.contains("\"candidate_cell\":\"SCAN\"") {
            Authority::Declaration
        } else {
            Authority::Other
        })
    })
    .unwrap();
    assert_eq!(declarations.len(), 1);
    assert_eq!(declarations[0].name, anchor(&analysis, "SCAN").name);
    registry
        .register_original_table_messages(&declarations, &view)
        .unwrap();
    let id = DeclarationId(SOURCE.find("SCAN").unwrap());
    assert_eq!(
        registry.declarations_named("SCAN").collect::<Vec<_>>(),
        [id]
    );
    assert!(registry.declarations_named("OBSERVED").next().is_none());
    assert!(
        registry
            .declarations_named("allowed value zero")
            .next()
            .is_none()
    );
}

#[test]
fn original_coordinates_must_name_a_complete_cell_in_the_declared_row() {
    let analysis = DocumentAnalysis::parse(SOURCE);
    let normalized = normalize_table_text(SOURCE);
    let view = RegistrySource {
        analysis: &analysis,
        normalized: &normalized,
        pre_normalized: SOURCE,
    };
    let mut wrong = anchor(&analysis, "SCAN");
    wrong.name.name = "SCA".into();
    let mut registry = EntityRegistry::default();
    assert!(
        registry
            .register_original_table_messages(&[wrong], &view)
            .is_err()
    );
    let mut wrong = anchor(&analysis, "SCAN");
    wrong.row = anchor(&analysis, "SEED").row;
    assert!(
        registry
            .register_original_table_messages(&[wrong], &view)
            .is_err()
    );
}

#[test]
fn matching_headers_retrieve_unseeded_tables_for_separate_authority_review() {
    let analysis = DocumentAnalysis::parse(SOURCE);
    let normalized = normalize_table_text(SOURCE);
    let view = RegistrySource {
        analysis: &analysis,
        normalized: &normalized,
        pre_normalized: SOURCE,
    };
    let mut registry = EntityRegistry::default();
    registry
        .register_original_table_messages(&[anchor(&analysis, "ORIGIN")], &view)
        .unwrap();
    let mut reviewed_tables = 0;
    let declarations = discover_with(
        &registry,
        &logical_rows::reconstruct(&analysis),
        &analysis,
        4,
        |prompt, context| {
            Ok::<_, ()>(if prompt == TABLE_AUTHORITY {
                reviewed_tables += 1;
                let context: serde_json::Value = serde_json::from_str(context).unwrap();
                if context["local_heading"]
                    .as_str()
                    .unwrap()
                    .contains("Definitions")
                    || context["local_heading"]
                        .as_str()
                        .unwrap()
                        .contains("definitions")
                {
                    Authority::Catalogue {
                        identifier_column: 0,
                    }
                } else {
                    Authority::Other
                }
            } else if context.contains("\"candidate_cell\":\"REPEAT\"") {
                Authority::Declaration
            } else {
                Authority::Other
            })
        },
    )
    .unwrap();
    assert_eq!(reviewed_tables, 4);
    assert_eq!(declarations.len(), 1);
    assert_eq!(declarations[0].name, anchor(&analysis, "REPEAT").name);
}

#[test]
fn unresolved_continuation_does_not_hide_a_complete_physical_definition() {
    let analysis = DocumentAnalysis::parse(SOURCE);
    let mut tables = logical_rows::reconstruct(&analysis);
    let table = tables
        .iter_mut()
        .find(|table| {
            table
                .rows
                .iter()
                .flat_map(|row| &row.source_rows)
                .any(|row| row.cells.iter().any(|cell| cell.source.quote == "SEED"))
        })
        .unwrap();
    for row in &mut table.rows {
        if row.source_rows.iter().any(|physical| {
            physical
                .cells
                .iter()
                .any(|cell| cell.source.quote == "SEED")
        }) {
            row.status = RowStatus::Unresolved;
        }
    }
    let offered: Vec<_> = body_rows(table)
        .flat_map(|row| &row.cells)
        .map(|cell| cell.source.quote)
        .collect();
    assert!(offered.contains(&"SEED"));
    assert!(!offered.contains(&"allowed value zero"));
}

#[test]
fn admits_an_unseeded_catalogue_with_an_independent_row_review() {
    let source = "# Inventory\n\n| Purpose | Designator |\n| --- | --- |\n| Reads state | Query-λ |\n| Unassigned | Future |\n| See an older entry | Previous |\n";
    let analysis = DocumentAnalysis::parse(source);
    let tables = logical_rows::reconstruct(&analysis);
    let rows = discover_with(
        &EntityRegistry::default(),
        &tables,
        &analysis,
        1,
        |prompt, context| {
            let context: serde_json::Value = serde_json::from_str(context).unwrap();
            Ok::<_, ()>(if prompt == TABLE_AUTHORITY {
                assert!(context["identifier_grid_column"].is_null());
                Authority::Catalogue {
                    identifier_column: 1,
                }
            } else {
                match context["candidate_cell"].as_str().unwrap() {
                    "Query-λ" => Authority::Declaration,
                    "Future" => Authority::Reserved,
                    "Previous" => Authority::Reference,
                    other => panic!("unexpected candidate {other}"),
                }
            })
        },
    )
    .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name.name, "Query-λ");
    assert_eq!(rows[0].name.offset, source.find("Query-λ").unwrap());
}

#[test]
fn first_physical_row_of_a_headerless_catalogue_remains_eligible() {
    let source =
        "# Control notifications\n\n<table><tr><td>Query</td><td>Reads state</td></tr></table>\n";
    let analysis = DocumentAnalysis::parse(source);
    let rows = discover_with(
        &EntityRegistry::default(),
        &logical_rows::reconstruct(&analysis),
        &analysis,
        1,
        |prompt, context| {
            let context: serde_json::Value = serde_json::from_str(context).unwrap();
            Ok::<_, ()>(if prompt == TABLE_AUTHORITY {
                assert_eq!(context["header_rows"], serde_json::json!([]));
                assert_eq!(context["body_sample"][0]["cells"][0]["text"], "Query");
                Authority::Catalogue {
                    identifier_column: 0,
                }
            } else {
                assert_eq!(context["candidate_cell"], "Query");
                Authority::Declaration
            })
        },
    )
    .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name.offset, source.find("Query").unwrap());
}

#[test]
fn a_review_can_anchor_a_distinct_leading_label_in_a_combined_cell() {
    let source = "# Commands\n\n| Label and description | Count |\n| --- | --- |\n| READ_VALUE Read the gauge | 1 |\n| WRITE_VALUE Update the gauge | 1 |\n";
    let analysis = DocumentAnalysis::parse(source);
    let normalized = normalize_table_text(source);
    let view = RegistrySource {
        analysis: &analysis,
        normalized: &normalized,
        pre_normalized: source,
    };
    let mut registry = EntityRegistry::default();
    let declarations = discover_with(
        &registry,
        &logical_rows::reconstruct(&analysis),
        &analysis,
        1,
        |prompt, context| {
            Ok::<_, ()>(if prompt == TABLE_AUTHORITY {
                Authority::Catalogue {
                    identifier_column: 0,
                }
            } else if context.contains("\"candidate_cell\":\"READ_VALUE Read the gauge\"") {
                Authority::NamedDeclaration {
                    name: "READ_VALUE".into(),
                }
            } else {
                // Incomplete token prefixes and other text cannot acquire a locator.
                Authority::NamedDeclaration {
                    name: "WRITE".into(),
                }
            })
        },
    )
    .unwrap();
    assert_eq!(declarations.len(), 1);
    registry
        .register_original_table_messages(&declarations, &view)
        .unwrap();
    assert_eq!(registry.declarations_named("READ_VALUE").count(), 1);
    assert_eq!(registry.declarations_named("WRITE").count(), 0);
}
