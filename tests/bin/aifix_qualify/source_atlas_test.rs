// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn full_original_partition_includes_unicode_repetitions_and_prose_after_table() {
    let source = "# λ\n\n<table><tr><td rowspan=\"2\">δ</td><td>km</td></tr><tr><td>km</td></tr></table>\n\n```\nx\n```\nend";
    let atlas = inventory(source, "test".into());
    let t = &atlas.tables[0];
    assert_eq!(t.rows.len(), 2);
    assert_eq!(t.cells[0].extent, [2, 1]);
    let cells: Vec<_> = t
        .cells
        .iter()
        .map(|c| &source[c.span[0]..c.span[1]])
        .collect();
    assert!(cells[0].contains('δ'));
    assert_eq!(t.cells[2].column, 1);
    assert_ne!(t.cells[1].span, t.cells[2].span);
    assert_eq!(
        atlas.passages.iter().map(|p| p.role).collect::<Vec<_>>(),
        [
            "heading",
            "fence",
            "literal_line",
            "fence",
            "prose_or_example"
        ]
    );
    let mut all = atlas.substantive_union;
    all.extend(atlas.structural_or_whitespace);
    assert_eq!(all.iter().map(|[a, b]| b - a).sum::<usize>(), source.len());
    assert_eq!(union(all), [[0, source.len()]]);
}

#[test]
fn empty_and_nested_spans_do_not_inflate_measured_coverage() {
    assert_eq!(
        union(vec![[5, 5], [1, 8], [3, 4], [8, 9], [12, 14], [1, 8]]),
        [[1, 9], [12, 14]]
    );
}
