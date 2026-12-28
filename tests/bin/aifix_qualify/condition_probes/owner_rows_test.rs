// SPDX-License-Identifier: Apache-2.0
use super::*;

#[test]
fn shared_and_competing_cells_cannot_supply_an_exclusive_owner_witness() {
    let source = concat!(
        "<table>\n<tr><td rowspan=\"2\">Note</td><td>First rule</td></tr>\n",
        "<tr><td rowspan=\"2\">Shared rule</td></tr>\n",
        "<tr><td>NOTE</td></tr>\n</table>\n\n<table>\n<tr><td>Slip</td><td>SLIP</td><td>Unassigned</td></tr>\n</table>"
    );
    let span = |s: &str| {
        let at = source.find(s).unwrap();
        [at, at + s.len()]
    };
    let grid = DocumentAnalysis::parse(source);
    let declarations = ["Note", "NOTE", "Slip", "SLIP"]
        .map(span)
        .into_iter()
        .collect();
    assert_eq!(
        covered_cells(&grid, span("Note"), &declarations),
        [span("First rule")].into()
    );
    for name in ["NOTE", "Slip", "SLIP"] {
        assert!(covered_cells(&grid, span(name), &declarations).is_empty());
    }
}
