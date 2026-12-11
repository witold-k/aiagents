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
                context.contains("Current definitions")
                    && context.contains("\"identifier_grid_column\":0"),
            );
        }
        assert_eq!(prompt, ROW_AUTHORITY);
        Ok(context.contains("\"candidate_cell\":\"SCAN\""))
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
                !context["local_heading"]
                    .as_str()
                    .unwrap()
                    .contains("Another worked example")
            } else {
                context.contains("\"candidate_cell\":\"REPEAT\"")
            })
        },
    )
    .unwrap();
    assert_eq!(reviewed_tables, 3);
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
