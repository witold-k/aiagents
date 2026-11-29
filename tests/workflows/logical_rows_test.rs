// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use std::fs;

use serde_json::Value;

use super::chunked_transform_assertion_exchange_test::run_fixture_with_analysis_mode;

#[test]
fn explicit_grid_preserves_independent_value_columns_and_disconnected_qualifiers() {
    let source = concat!(
        "<table>\n",
        "<tr><th>Basket</th><th colspan=\"2\">Readings</th><th>Caveat</th></tr>\n",
        "<tr><td rowspan=\"2\">Écorce</td><td>07</td><td>19</td><td>When\nwrapped</td></tr>\n",
        "<tr><td>12</td><td>42</td><td>Except at dusk</td></tr>\n",
        "<tr><th>Basket</th><th colspan=\"2\">Readings</th><th>Caveat</th></tr>\n",
        "</table>\n",
        "\n| Weave | Result | Caveat |\n",
        "| --- | --- | --- |\n",
        "| Twill | Flat | In shade |\n",
        "| | Firm | When dry |\n",
        "| Weave | Result | Caveat |\n",
        "| Satin | Bright | At noon |\n",
    );
    let (dir, _, output) =
        run_fixture_with_analysis_mode("logical-evidence", source, 2, true, |_, _| {
            r#"{"facts":[]}"#.into()
        });
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let report: Value =
        serde_json::from_slice(&fs::read(dir.join("audit.json.logical-rows.json")).unwrap())
            .unwrap();
    assert_eq!(report["schema_version"], 2);
    let html = report["tables"][0]["rows"].as_array().unwrap();
    assert_eq!(html[0]["status"], "header");
    assert_eq!(html[0]["source_rows"][0]["cells"][1]["colspan"], 2);
    assert_eq!(html[1]["status"], "explicit_rowspan");
    assert_eq!(html[2]["status"], "header");
    let rows = html[1]["source_rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    let first = rows[0]["cells"].as_array().unwrap();
    let second = rows[1]["cells"].as_array().unwrap();
    assert_eq!(first[0]["rowspan"], 2);
    assert_eq!(first[0]["source"]["quote"], "Écorce");
    assert_eq!(first[1]["grid_column"], 1);
    assert_eq!(first[1]["source"]["quote"], "07");
    assert_eq!(first[2]["grid_column"], 2);
    assert_eq!(first[2]["source"]["quote"], "19");
    assert_eq!(second[0]["physical_column"], 0);
    assert_eq!(second[0]["grid_column"], 1);
    assert_eq!(second[0]["source"]["quote"], "12");
    assert_eq!(second[1]["grid_column"], 2);
    assert_eq!(second[1]["source"]["quote"], "42");
    assert_eq!(first[3]["grid_column"], 3);
    assert_eq!(first[3]["source"]["quote"], "When\nwrapped");
    assert_eq!(second[2]["grid_column"], 3);
    assert_eq!(second[2]["source"]["quote"], "Except at dusk");

    let markdown = report["tables"][1]["rows"].as_array().unwrap();
    let statuses: Vec<_> = markdown
        .iter()
        .map(|row| row["status"].as_str().unwrap())
        .collect();
    assert_eq!(
        statuses,
        [
            "header",
            "separator",
            "physical_row",
            "unresolved",
            "repeated_header_candidate",
            "physical_row"
        ]
    );
    assert!(
        markdown
            .iter()
            .all(|row| row["source_rows"].as_array().unwrap().len() == 1)
    );
    assert_eq!(
        markdown[3]["source_rows"][0]["cells"][0]["source"]["quote"],
        ""
    );

    for table in report["tables"].as_array().unwrap() {
        for group in table["rows"].as_array().unwrap() {
            for row in group["source_rows"].as_array().unwrap() {
                for fragment in std::iter::once(&row["source"]).chain(
                    row["cells"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|cell| &cell["source"]),
                ) {
                    let span = &fragment["span"];
                    let start = span["start"].as_u64().unwrap() as usize;
                    let end = span["end"].as_u64().unwrap() as usize;
                    assert_eq!(&source[start..end], fragment["quote"]);
                }
            }
        }
    }
    assert_eq!(fs::read_to_string(dir.join("source.md")).unwrap(), source);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn staggered_rowspans_preserve_fragments_without_asserting_one_group() {
    let source = concat!(
        "<table>\n",
        "<tr><td rowspan=\"2\">Top</td><td>Red</td><td>Cold</td></tr>\n",
        "<tr><td rowspan=\"2\">Blue</td><td>Warm</td></tr>\n",
        "<tr><td>Bottom</td><td>Hot</td></tr>\n",
        "</table>\n",
    );
    let (dir, _, output) =
        run_fixture_with_analysis_mode("staggered-rowspans", source, 2, true, |_, _| {
            r#"{"facts":[]}"#.into()
        });
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let report: Value =
        serde_json::from_slice(&fs::read(dir.join("audit.json.logical-rows.json")).unwrap())
            .unwrap();
    let rows = report["tables"][0]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert!(
        rows.iter().all(|row| row["status"] == "unresolved"
            && row["source_rows"].as_array().unwrap().len() == 1)
    );
    assert_eq!(rows[0]["source_rows"][0]["cells"][0]["rowspan"], 2);
    assert_eq!(
        rows[1]["source_rows"][0]["cells"][0]["source"]["quote"],
        "Blue"
    );
    assert_eq!(rows[1]["source_rows"][0]["cells"][0]["grid_column"], 1);
    assert_eq!(rows[2]["source_rows"][0]["cells"][1]["grid_column"], 2);
    fs::remove_dir_all(dir).unwrap();
}
