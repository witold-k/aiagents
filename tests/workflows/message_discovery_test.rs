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
        operative_row_review: false,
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
    let declarations = discover_with(&registry, &tables, &analysis, 2, 1, |prompt, context| {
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
        1,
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

#[test]
fn combined_declaration_review_sees_adjacent_continuation_evidence() {
    let source = concat!(
        "# Instrument messages\n\n",
        "<table>\n",
        "<tr><td>Alarm carries sensor data</td><td>two fields</td></tr>\n",
        "<tr><td></td><td>the second field is the sensor serial number</td></tr>\n",
        "</table>\n",
    );
    let analysis = DocumentAnalysis::parse(source);
    let declarations = discover_with(
        &EntityRegistry::default(),
        &logical_rows::reconstruct(&analysis),
        &analysis,
        1,
        1,
        |prompt, context| {
            let context: serde_json::Value = serde_json::from_str(context).unwrap();
            Ok::<_, ()>(if prompt == TABLE_AUTHORITY {
                Authority::Catalogue {
                    identifier_column: 0,
                }
            } else {
                assert_eq!(prompt, ROW_AUTHORITY);
                assert_eq!(context["candidate_cell"], "Alarm carries sensor data");
                assert!(
                    context["neighboring_rows_for_context"]
                        .to_string()
                        .contains("the second field is the sensor serial number")
                );
                Authority::NamedDeclaration {
                    name: "Alarm".into(),
                }
            })
        },
    )
    .unwrap();
    assert_eq!(declarations.len(), 1);
    assert_eq!(
        declarations[0].name.offset,
        source.find("Alarm carries").unwrap()
    );
}

#[test]
fn copied_multiword_cell_requires_an_exact_name_choice() {
    let source = "# Commands\n\n| Label and description | Count |\n| --- | --- |\n| Read Next Reads the next gauge | 1 |\n";
    let analysis = DocumentAnalysis::parse(source);
    let declarations = discover_with(
        &EntityRegistry::default(),
        &logical_rows::reconstruct(&analysis),
        &analysis,
        1,
        1,
        |prompt, context| {
            let context: serde_json::Value = serde_json::from_str(context).unwrap();
            Ok::<_, ()>(match prompt {
                TABLE_AUTHORITY => Authority::Catalogue {
                    identifier_column: 0,
                },
                ROW_AUTHORITY => Authority::NamedDeclaration {
                    name: "Read Next Reads the next gauge".into(),
                },
                ROW_NAME_RECOVERY => {
                    assert_eq!(context["name_options"][1]["name"], "Read Next");
                    Authority::NameChoice { choice: 2 }
                }
                _ => panic!("unexpected catalogue request"),
            })
        },
    )
    .unwrap();
    assert_eq!(declarations.len(), 1);
    assert_eq!(declarations[0].name.name, "Read Next");
    assert_eq!(
        declarations[0].name.offset,
        source.find("Read Next").unwrap()
    );
}

#[test]
fn batched_decisions_are_independent_exact_and_case_sensitive() {
    let source = "# Inventory\n\n| Label | Meaning |\n| --- | --- |\n| READ | query |\n| read | reply |\n| WRITE Update value | command |\n| FUTURE | reserved |\n| SAMPLE | example |\n| Refer | see another definition |\n";
    let analysis = DocumentAnalysis::parse(source);
    let declarations = discover_with(
        &EntityRegistry::default(),
        &logical_rows::reconstruct(&analysis),
        &analysis,
        1,
        ROWS_PER_REVIEW,
        |prompt, context| {
            let context: serde_json::Value = serde_json::from_str(context).unwrap();
            Ok::<_, ()>(if matches!(prompt, TABLE_AUTHORITY | TABLE_CONFIRMATION) {
                Authority::Catalogue {
                    identifier_column: 0,
                }
            } else if prompt == ROW_AUTHORITY {
                Authority::Other
            } else {
                assert_eq!(prompt, ROW_GROUP_AUTHORITY);
                let mut rows = Vec::new();
                for candidate in context["candidates"].as_array().unwrap() {
                    let row = candidate["row"].as_u64().unwrap() as usize;
                    for name in match candidate["cells"][0]["text"].as_str().unwrap() {
                        "READ" => vec!["READ"],
                        "read" => vec!["read"],
                        "WRITE Update value" => vec!["WRITE"],
                        "SAMPLE" => vec!["SAMPLE", "Sample"],
                        "Refer" => vec!["Ref"],
                        _ => Vec::new(),
                    } {
                        rows.push(ReviewedRow {
                            row,
                            name: name.into(),
                        });
                    }
                }
                rows.push(ReviewedRow {
                    row: 999,
                    name: "Invented".into(),
                });
                Authority::RowDeclarations { rows }
            })
        },
    )
    .unwrap();
    assert_eq!(
        declarations
            .iter()
            .map(|row| row.name.name.as_str())
            .collect::<Vec<_>>(),
        ["READ", "read", "WRITE"],
    );
}

#[test]
fn malformed_catalogue_name_is_reconsidered_using_exact_cell_options() {
    let source = concat!(
        "# Instrument messages\n\n<table>\n",
        "<tr><th>Label</th><th>Meaning</th></tr>\n",
        "<tr><td rowspan=\"2\">SenseQ</td><td>Reads a gauge</td></tr>\n",
        "<tr><td>Returns an integer</td></tr>\n",
        "<tr><td>senseQ</td><td>Updates a gauge</td></tr>\n",
        "<tr><td>FUTURE</td><td>Reserved</td></tr>\n</table>\n",
    );
    let analysis = DocumentAnalysis::parse(source);
    let tables = logical_rows::reconstruct(&analysis);
    for (choice, expected) in [(1, vec!["SenseQ", "senseQ"]), (99, vec!["senseQ"])] {
        let mut recovery_calls = 0;
        let declarations = discover_with(
            &EntityRegistry::default(),
            &tables,
            &analysis,
            1,
            ROWS_PER_REVIEW,
            |prompt, context| {
                let context: serde_json::Value = serde_json::from_str(context).unwrap();
                Ok::<_, ()>(match prompt {
                    TABLE_AUTHORITY | TABLE_CONFIRMATION => Authority::Catalogue {
                        identifier_column: 0,
                    },
                    ROW_GROUP_AUTHORITY => {
                        let rows = context["candidates"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .filter_map(|row| {
                                let name = match row["cells"][0]["text"].as_str()? {
                                    "SenseQ" => "SenseQ Reads a gauge",
                                    "senseQ" => "senseQ",
                                    _ => return None,
                                };
                                Some(ReviewedRow {
                                    row: row["row"].as_u64().unwrap() as usize,
                                    name: name.into(),
                                })
                            })
                            .collect();
                        Authority::RowDeclarations { rows }
                    }
                    ROW_AUTHORITY if context["candidate_cell"] == "SenseQ" => {
                        Authority::NamedDeclaration {
                            name: "exact leading identifier".into(),
                        }
                    }
                    ROW_AUTHORITY => Authority::Reserved,
                    ROW_NAME_RECOVERY => {
                        recovery_calls += 1;
                        assert_eq!(
                            context["name_options"],
                            serde_json::json!([
                                {"choice":1,"name":"SenseQ"}
                            ])
                        );
                        Authority::NameChoice { choice }
                    }
                    _ => panic!("unexpected catalogue request"),
                })
            },
        )
        .unwrap();
        assert_eq!(recovery_calls, 1);
        assert_eq!(
            declarations
                .iter()
                .map(|row| row.name.name.as_str())
                .collect::<Vec<_>>(),
            expected
        );
        for declaration in declarations {
            assert!(source[declaration.row].contains(&format!(">{}</td>", declaration.name.name)));
        }
    }
}

#[test]
fn learns_transposed_detail_labels_and_reviews_new_numbered_definitions() {
    let source = "# Inventory\n\n| Id | Purpose | Name |\n| --- | --- | --- |\n| 2 | Reads state | Query |\n| 9 (0x09) | Sets state | Set |\n\n## Detail\n\n| Attribute | Value |\n| --- | --- |\n| Name | Update |\n| Id | 15 (0x0F) |\n| Format | Empty |\n\n## Example\n\n| Attribute | Value |\n| --- | --- |\n| Name | Demo |\n| Id | 255 |\n| Format | Empty |\n";
    let analysis = DocumentAnalysis::parse(source);
    let declarations = discover_with(
        &EntityRegistry::default(),
        &logical_rows::reconstruct(&analysis),
        &analysis,
        3,
        ROWS_PER_REVIEW,
        |prompt, context| {
            let context: serde_json::Value = serde_json::from_str(context).unwrap();
            Ok::<_, ()>(match prompt {
                TABLE_AUTHORITY | TABLE_CONFIRMATION => Authority::Catalogue {
                    identifier_column: 2,
                },
                ROW_GROUP_AUTHORITY => Authority::RowDeclarations {
                    rows: context["candidates"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|row| ReviewedRow {
                            row: row["row"].as_u64().unwrap() as usize,
                            name: row["cells"][2]["text"].as_str().unwrap().into(),
                        })
                        .collect(),
                },
                DETAIL_AUTHORITY if context["identifier"] == "Update" => Authority::Declaration,
                DETAIL_AUTHORITY => Authority::Other,
                _ => panic!("unexpected prompt"),
            })
        },
    )
    .unwrap();
    assert_eq!(
        declarations
            .iter()
            .map(|row| (row.name.name.as_str(), row.name.offset))
            .collect::<Vec<_>>(),
        ["Query", "Set", "Update"]
            .map(|name| (name, source.find(&format!("| {name} |")).unwrap() + 2)),
    );
}

#[test]
fn supplemental_review_recovers_exact_category_without_reassigning_a_conflicting_anchor() {
    let source =
        "# Settings\n\n| Label | Text |\n| --- | --- |\n| Read next | Report the next sample. |\n";
    let analysis = DocumentAnalysis::parse(source);
    let normalized = normalize_table_text(source);
    let view = RegistrySource {
        analysis: &analysis,
        normalized: &normalized,
        pre_normalized: source,
    };
    let offset = source.find("Read next").unwrap();
    let (_, row) = analysis.source_row_at(offset).unwrap();
    let original = |name: &str, category: &str| TableDeclaration {
        row: row.span.start..row.span.end,
        name: EntityLocator {
            name: name.into(),
            offset,
        },
        category: category.into(),
        operative_row_review: false,
    };
    let mut registry = EntityRegistry::default();
    registry
        .register_original_table_messages(&[original("Read", "parameter")], &view)
        .unwrap();
    let anchor = DeclarationId(offset);
    let entity = registry.entity_for(anchor);
    let conflicted = registry
        .register_compatible_catalogue_additions(&[original("Read next", "message")], &view, &[])
        .unwrap();
    assert_eq!(conflicted, BTreeSet::from([anchor]));
    assert_eq!(registry.entity_for(anchor), entity);
    assert_eq!(registry.declarations[&anchor].len(), 1);
    let recovered = registry
        .register_compatible_catalogue_additions(&[original("Read", "message")], &view, &[])
        .unwrap();
    assert!(recovered.is_empty());
    assert_eq!(registry.entity_for(anchor), entity);
    assert!(registry.category_disagreements.contains(&anchor));
    let categories: BTreeSet<_> = registry.declarations[&anchor]
        .iter()
        .map(|occurrence| occurrence.category.as_str())
        .collect();
    assert_eq!(categories, BTreeSet::from(["message", "parameter"]));
}

#[test]
fn an_explicit_continuation_reuses_the_reviewed_column_only_inside_its_source_section() {
    let source = concat!(
        "# Commands sent by client\n\n",
        "Table of operations\n\n",
        "<table><tr><th>Label</th><th>Definition</th></tr>",
        "<tr><td>READ</td><td>Read state</td></tr></table>\n\n",
        "Table of operations (continued)\n\n",
        "<table><tr><td rowspan=\"2\">WRITE</td><td>Update state</td></tr>",
        "<tr><td>Optional flag may be reserved</td></tr></table>\n\n",
        "# Commands sent by server\n\n",
        "Table of operations (continued)\n\n",
        "<table><tr><td>FUTURE</td><td>Reserved</td></tr></table>\n",
    );
    let analysis = DocumentAnalysis::parse(source);
    let mut classified = 0;
    let admitted = discover_with(
        &EntityRegistry::default(),
        &logical_rows::reconstruct(&analysis),
        &analysis,
        3,
        6,
        |prompt, context| {
            Ok::<_, ()>(match prompt {
                TABLE_AUTHORITY if context.contains("READ") => {
                    classified += 1;
                    Authority::Catalogue {
                        identifier_column: 0,
                    }
                }
                TABLE_AUTHORITY if context.contains("FUTURE") => {
                    classified += 1;
                    Authority::Other
                }
                TABLE_CONFIRMATION => Authority::Catalogue {
                    identifier_column: 0,
                },
                ROW_AUTHORITY if context.contains("READ") => Authority::Declaration,
                CONTINUATION_ROW_AUTHORITY if context.contains("WRITE") => {
                    assert!(context.contains("Optional flag may be reserved"));
                    Authority::Declaration
                }
                _ => panic!("unexpected table or authority prompt {prompt}: {context}"),
            })
        },
    )
    .unwrap();
    assert_eq!(classified, 2);
    assert_eq!(
        admitted
            .iter()
            .map(|d| d.name.name.as_str())
            .collect::<Vec<_>>(),
        ["READ", "WRITE"]
    );
}

#[test]
fn an_extracted_spanning_seed_is_reconsidered_as_an_exact_catalogue_occurrence() {
    let analysis = DocumentAnalysis::parse(SOURCE);
    let normalized = normalize_table_text(SOURCE);
    let view = RegistrySource {
        analysis: &analysis,
        normalized: &normalized,
        pre_normalized: SOURCE,
    };
    let mut registry = EntityRegistry::default();
    let seed = anchor(&analysis, "SEED");
    registry
        .register_original_table_messages(std::slice::from_ref(&seed), &view)
        .unwrap();
    let entry = &mut registry
        .declarations
        .get_mut(&DeclarationId(seed.name.offset))
        .unwrap()[0];
    entry.origin = super::super::entity_registry::DeclarationOrigin::ExtractedAssertion;
    let rows = discover_with(
        &registry,
        &logical_rows::reconstruct(&analysis),
        &analysis,
        1,
        1,
        |prompt, context| {
            Ok::<_, ()>(match prompt {
                TABLE_AUTHORITY if context.contains("SEED") => Authority::Catalogue {
                    identifier_column: 0,
                },
                ROW_AUTHORITY if context.contains(r#""candidate_cell":"SEED""#) => {
                    assert!(context.contains("allowed value zero"));
                    Authority::Declaration
                }
                ROW_AUTHORITY => Authority::Other,
                _ => panic!("unexpected catalogue prompt {prompt}: {context}"),
            })
        },
    )
    .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, seed.name);
}

#[test]
fn rejected_merged_caption_uses_exact_neighboring_header_cells_and_reviews_the_named_row() {
    let source = concat!(
        include_str!("fixtures/rejected-catalogue/selector-prose.txt"),
        "\n",
        include_str!("fixtures/rejected-catalogue/continued.md")
    );
    let response: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/rejected-catalogue/table.reply.json")).unwrap();
    let rejected: Authority = serde_json::from_str(
        response["choices"][0]["message"]["content"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert!(matches!(rejected, Authority::Other));
    let analysis = DocumentAnalysis::parse(source);
    let tables = logical_rows::reconstruct(&analysis);
    assert_eq!(tables.len(), 2);
    let mut progress = DiscoveryProgress::default();
    for (key, n, decision) in [
        (
            "proposal",
            0,
            Authority::Catalogue {
                identifier_column: 0,
            },
        ),
        (
            "confirmation",
            0,
            Authority::Catalogue {
                identifier_column: 0,
            },
        ),
        ("rejected", 1, rejected),
    ] {
        progress.reviews.insert(
            key.into(),
            ReviewReceipt {
                table_span: Some(tables[n].source_span.clone()),
                row_span: None,
                candidate_row_spans: vec![],
                repair: false,
                decision,
            },
        );
    }
    progress.reviews.insert(
        "allocated_peer_row".into(),
        ReviewReceipt {
            table_span: Some(tables[0].source_span.clone()),
            row_span: Some(body_rows(&tables[0]).next().unwrap().source.span.clone()),
            candidate_row_spans: vec![],
            repair: false,
            decision: Authority::Declaration,
        },
    );
    let peers = caption_recovery_tables(&tables, &analysis, &progress);
    assert_eq!(peers.len(), 1);
    let mut accepted = Vec::new();
    recover_caption_rows(
        &EntityRegistry::default(),
        &analysis,
        &tables,
        &peers,
        &mut accepted,
        |prompt, context| {
            let context: serde_json::Value = serde_json::from_str(context).unwrap();
            assert_eq!(context["caption"], context["peer_caption"]);
            if context["candidate_cell"] == "r Reference frequency required for BUC and LNB." {
                Ok::<_, ()>(if prompt == CONTINUATION_ROW_AUTHORITY {
                    let reply: serde_json::Value = serde_json::from_str(include_str!(
                        "fixtures/rejected-catalogue/row-name.reply.json"
                    ))
                    .unwrap();
                    serde_json::from_str(
                        reply["choices"][0]["message"]["content"].as_str().unwrap(),
                    )
                    .unwrap()
                } else if prompt == ROW_NAME_RECOVERY {
                    assert_eq!(context["name_options"][0]["name"], "r");
                    let reply: serde_json::Value = serde_json::from_str(include_str!(
                        "fixtures/rejected-catalogue/prefix-choice.reply.json"
                    ))
                    .unwrap();
                    serde_json::from_str(
                        reply["choices"][0]["message"]["content"].as_str().unwrap(),
                    )
                    .unwrap()
                } else {
                    assert_eq!(prompt, CONFIRM_CAPTION_ROW);
                    assert_eq!(
                        context["proposed_binding_evidence"]["frame_mention"],
                        "r 10 B"
                    );
                    assert_eq!(context["proposed_name"], "r");
                    assert!(
                        context["neighboring_rows_for_context"]
                            .to_string()
                            .contains("Frequency is in MHz")
                    );
                    Authority::OperativeRow { name: "r".into() }
                })
            } else {
                Ok(Authority::Other)
            }
        },
    )
    .unwrap();
    assert_eq!(accepted.len(), 1);
    assert_eq!(
        accepted[0].name.offset,
        source.find("r Reference frequency required").unwrap()
    );
    assert!(accepted[0].operative_row_review);
    progress.reviews.remove("confirmation");
    assert!(caption_recovery_tables(&tables, &analysis, &progress).is_empty());
}

#[test]
fn corroborating_frame_must_be_a_complete_quoted_occurrence_of_the_same_token() {
    assert_eq!(
        quoted_frame_for(r#"Examples "R 10" or "r 10 B"."#, "r"),
        Some("r 10 B")
    );
    for input in [
        r#"An unclosed "r 10"#,
        r#"A longer name "rate 10""#,
        r#"A quotation "r""#,
    ] {
        assert_eq!(quoted_frame_for(input, "r"), None);
    }
}

#[test]
fn a_positive_name_then_an_adverse_document_row_review_needs_both_local_controls() {
    let source = concat!(
        include_str!("fixtures/rejected-catalogue/selector-prose.txt"),
        "\n",
        include_str!("fixtures/rejected-catalogue/first-rows.html"),
        include_str!("fixtures/rejected-catalogue/peer-row.html"),
        "</table>\n\n",
        "Table 2-2. Message Types, Sender (A) (continued)\n\n",
        "<table><tr><td>Type</td><td>Description</td><td>No. of Parameter(s)</td><td>Name of the Parameters</td></tr>",
        "<tr><td>x</td><td>Additional command</td><td>0</td><td></td></tr></table>\n"
    );
    let analysis = DocumentAnalysis::parse(source);
    let tables = logical_rows::reconstruct(&analysis);
    let peers = [CaptionPeer {
        table: &tables[0],
        peer: &tables[1],
        column: 0,
    }];
    let reply: serde_json::Value = serde_json::from_str(include_str!(
        "fixtures/rejected-catalogue/adverse-confirmation.reply.json"
    ))
    .unwrap();
    for correct_control in [true, false] {
        let mut admitted = Vec::new();
        let mut checks = 0;
        recover_caption_rows(
            &EntityRegistry::default(),
            &analysis,
            &tables,
            &peers,
            &mut admitted,
            |prompt, context| {
                let input: serde_json::Value = serde_json::from_str(context).unwrap();
                let cell = input["candidate_cell"].as_str().unwrap_or("");
                Ok::<_, ()>(match (prompt, cell) {
                    (CONTINUATION_ROW_AUTHORITY, "a" | "b" | "i") => {
                        Authority::NamedDeclaration { name: cell.into() }
                    }
                    (CONFIRM_CAPTION_ROW, "a" | "b") => serde_json::from_str(
                        reply["choices"][0]["message"]["content"].as_str().unwrap(),
                    )
                    .unwrap(),
                    (CONFIRM_CAPTION_ROW, "i") => Authority::OperativeRow { name: cell.into() },
                    (ALLOCATION_ROLES, _) => {
                        checks += 1;
                        assert!(
                            input["candidate_cell"].is_null() && input["proposed_name"].is_null()
                        );
                        let candidates = input["candidates"].as_array().unwrap();
                        assert!(
                            candidates[1]["original"]
                                .as_str()
                                .unwrap()
                                .contains("<td>Reserved</td>")
                        );
                        Authority::AllocationRoles {
                            roles: [
                                "allocated".into(),
                                if correct_control {
                                    "reserved"
                                } else {
                                    "allocated"
                                }
                                .into(),
                                "allocated".into(),
                            ],
                        }
                    }
                    _ => Authority::Other,
                })
            },
        )
        .unwrap();
        assert_eq!(checks, 1);
        assert!(admitted.iter().all(|d| d.name.name != "b"));
        assert_eq!(
            admitted
                .iter()
                .any(|d| d.name.name == "a" && !d.operative_row_review),
            correct_control
        );
    }
}

#[test]
fn actual_catalogue_comparisons_recover_two_rows_and_withhold_the_disputed_control() {
    let source = include_str!("fixtures/rejected-catalogue/sender-table.html");
    let analysis = DocumentAnalysis::parse(source);
    let tables = logical_rows::reconstruct(&analysis);
    let table = &tables[0];
    let row_for = |name| {
        body_rows(table)
            .find(|row| row.cells.iter().any(|c| c.source.quote == name))
            .unwrap()
    };
    let rule = include_str!("fixtures/rejected-catalogue/selector-prose.txt").trim();
    for (name, reply, expected) in [
        (
            "a",
            include_str!("fixtures/rejected-catalogue/interval-roles.reply.json"),
            false,
        ),
        (
            "c",
            include_str!("fixtures/rejected-catalogue/conical-roles.reply.json"),
            true,
        ),
        (
            "g",
            include_str!("fixtures/rejected-catalogue/report-roles.reply.json"),
            true,
        ),
    ] {
        let raw: serde_json::Value = serde_json::from_str(reply).unwrap();
        let roles = serde_json::from_str(raw["choices"][0]["message"]["content"].as_str().unwrap())
            .unwrap();
        for row_accepted in [false, true] {
            let accepted = compare_caption_allocation(
                source,
                [row_for(name), row_for("i"), row_for("b")],
                "Table 2-2. Message Types, Sender (A)",
                rule,
                0,
                &table.source_span,
                &mut |prompt, context| {
                    if prompt == ADJUDICATE_ALLOCATED_ROW {
                        assert_eq!(name, "a");
                        let json: serde_json::Value = serde_json::from_str(context).unwrap();
                        assert!(
                            json["original_row"]
                                .as_str()
                                .unwrap()
                                .contains("repeat interval")
                        );
                        assert!(
                            json["reserved_control"]
                                .as_str()
                                .unwrap()
                                .contains("Reserved")
                        );
                        return Ok(if row_accepted {
                            Authority::OperativeRow { name: name.into() }
                        } else {
                            Authority::Other
                        });
                    }
                    assert_eq!(prompt, ALLOCATION_ROLES);
                    let json: serde_json::Value = serde_json::from_str(context).unwrap();
                    assert_eq!(json["candidates"].as_array().unwrap().len(), 3);
                    Ok::<_, ()>(Authority::AllocationRoles {
                        roles: Clone::clone(&roles),
                    })
                },
            )
            .unwrap();
            assert_eq!(accepted, expected || row_accepted && name == "a", "{name}");
        }
    }
}

#[test]
fn an_allocated_row_title_requires_an_independent_case_sensitive_wire_choice() {
    let source = format!(
        "{}\n```\na 60 # alive\nA 30 # different message\n```\n",
        include_str!("fixtures/rejected-catalogue/sender-table.html")
    );
    let analysis = DocumentAnalysis::parse(&source);
    let tables = logical_rows::reconstruct(&analysis);
    let table = &tables[0];
    let row = |name| {
        body_rows(table)
            .find(|r| r.cells.iter().any(|c| c.source.quote == name))
            .unwrap()
    };
    let reply: serde_json::Value = serde_json::from_str(include_str!(
        "fixtures/rejected-catalogue/interval-roles.reply.json"
    ))
    .unwrap();
    let roles: [String; 3] =
        serde_json::from_str(reply["choices"][0]["message"]["content"].as_str().unwrap()).unwrap();
    for (title, select, expected, comparisons) in [
        ("alive interval", 1, true, 1),
        ("alive interval", 2, false, 1),
        ("alive interval", 0, false, 1),
        ("unwitnessed title", 1, false, 0),
    ] {
        let mut wire_reviews = 0;
        let admitted = compare_caption_allocation(
            &source,
            [row("a"), row("i"), row("b")],
            "Catalogue",
            include_str!("fixtures/rejected-catalogue/selector-prose.txt").trim(),
            0,
            &table.source_span,
            &mut |prompt, context| {
                Ok::<_, ()>(match prompt {
                    ALLOCATION_ROLES => Authority::AllocationRoles {
                        roles: roles.clone(),
                    },
                    ADJUDICATE_ALLOCATED_ROW => Authority::OperativeRow { name: title.into() },
                    ALLOCATED_IDENTIFIER => {
                        wire_reviews += 1;
                        let context: serde_json::Value = serde_json::from_str(context).unwrap();
                        assert_eq!(
                            context["original_transcript_lines_for_comparison"],
                            serde_json::json!(["a 60 # alive"])
                        );
                        assert_eq!(context["name_options"][0]["name"], "a");
                        Authority::NameChoice { choice: select }
                    }
                    _ => panic!("unexpected review {prompt}"),
                })
            },
        )
        .unwrap();
        assert_eq!((admitted, wire_reviews), (expected, comparisons));
    }
}
