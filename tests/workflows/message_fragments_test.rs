// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

fn entry(source: &str) -> Option<Entry<'_>> {
    let mut at = 0;
    let rows = source.lines().map_while(|line| {
        let start = at;
        at += line.len() + 1;
        let (left, right) = line.split_once('|')?;
        Some([
            Cell {
                quote: left,
                span: start..start + left.len(),
            },
            Cell {
                quote: right,
                span: start + left.len() + 1..start + line.len(),
            },
        ])
    });
    joined_entry(rows)
}

#[test]
fn arity_unit_and_closed_values_have_individual_original_witnesses() {
    let source = "Λ5 Tuning result|2 int rate kHz\nRate is in kHz.|text Side: red,\nUse inlet (red) or|or blue (example \"Λ5 49 blue\")\noutlet (blue)|\nZ6 Other|1 int channel";
    let view = entry(source).unwrap();
    assert_eq!(
        (view.selector, view.count, view.frame),
        ("Λ5", 2, "Λ5 49 blue")
    );
    assert_eq!(view.cells.last().unwrap().quote, "outlet (blue)");
    assert!(
        view.cells
            .iter()
            .all(|c| source.get(c.span.clone()) == Some(c.quote))
    );
    assert_eq!(view.fields[0].label, "rate");
    assert_eq!(view.fields[0].unit, Some("kHz"));
    assert_eq!(view.fields[0].evidence.len(), 2);
    assert_eq!(view.fields[1].alternatives, ["red", "blue"]);
    assert_eq!(view.fields[1].evidence.len(), 2);
}

#[test]
fn an_example_from_another_definition_or_with_the_wrong_case_or_arity_cannot_bind_the_row() {
    for s in [
        "ack Complete|1 int length\nACK Separate|1 int total (example \"ack 2\")",
        "ack Complete|1 int length (example \"ACK 2\")",
        "ack Complete|1 int length (example \"ack 2 3\")",
        "ack Complete|1 int length (example \"ack 2)",
        "ack Complete|2 int length (example \"ack 2 3\")",
    ] {
        assert!(entry(s).is_none(), "{s}");
    }
}

#[test]
fn an_unqualified_name_suffix_is_not_a_unit_and_an_open_list_is_not_a_closed_domain() {
    let source = "SUM Scan|2 int item count\nPossible spellings include|text Mode: fast, slow, etc. (example \"SUM 7 slow\")";
    let candidate = entry(source).unwrap();
    assert_eq!(candidate.fields[0].label, "item count");
    assert!(candidate.fields[0].unit.is_none());
    assert!(candidate.fields[1].alternatives.is_empty());
}

#[test]
fn an_explicit_omission_qualifier_prevents_fixed_presence_from_the_count_alone() {
    let source = "Λ5 Tuning result|2 int rate kHz\nRate is in kHz.|text Side: red,\nUse inlet (red) or|or blue (example \"Λ5 49 blue\")\noutlet (blue) if configured|";
    assert!(entry(source).unwrap().qualified_count());
}

#[test]
fn inherited_original_caption_stops_at_a_distinct_section_or_an_intervening_table() {
    let prefix = "# 4.2 Device Notices\n\nTable 4-2. Device Notices\n\n| Id | Unit |\n";
    let tail = "Table 4-2. Device Notices (continued)\n\n";
    for (middle, admitted) in [
        ("", true),
        ("## d - f Reserved\n", true),
        ("## Other channel\n", false),
        ("Table 4-3. Commands\n| Mode | Unit |\n", false),
        ("Table 4-2. Device Notices\n", false),
    ] {
        let s = format!("{prefix}{middle}{tail}| Id | Unit |\n");
        let ctx = caption_origin(&s, prefix.len() + middle.len() + tail.len());
        assert_eq!(ctx.is_some(), admitted, "{s}");
        if let Some([h, c]) = ctx {
            assert_eq!(s.get(h.span), Some("# 4.2 Device Notices"));
            assert_eq!(s.get(c.span), Some("Table 4-2. Device Notices"));
        }
    }
}

#[test]
fn positional_meanings_need_one_closed_binding_and_all_original_glosses() {
    let text = "K9 Drain result|2 int flow kHz\nFlow is in kHz.|text Side: red,\nFlow required to be present on inlet (red) or|or blue (example \"K9 49 blue\")\noutlet (blue)|";
    let candidate = entry(text).unwrap();
    let PositionalMeanings {
        labels,
        witnesses: spans,
    } = candidate.position_meanings(1).unwrap();
    assert_eq!(
        labels,
        [
            ("red".into(), "inlet".into()),
            ("blue".into(), "outlet".into())
        ]
        .into()
    );
    assert!(
        spans
            .iter()
            .any(|r| text[r.clone()].contains("inlet (red)"))
    );
    assert!(
        spans
            .iter()
            .any(|r| text[r.clone()].contains("outlet (blue)"))
    );
    assert!(candidate.position_meanings(0).is_none());
    for adverse in [
        text.replace("outlet (blue)", "outlet (Blue)"),
        text.replace("inlet (red)", "inlet (blue)"),
        text.replace("required to be present", "not present"),
        text.replace("outlet (blue)", "outlet (blue) if enabled"),
        text.replace("inlet (red)", "example: inlet (red)"),
    ] {
        assert!(
            entry(&adverse).unwrap().position_meanings(1).is_none(),
            "{adverse}"
        );
    }
}
