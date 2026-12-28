// SPDX-License-Identifier: Apache-2.0
use super::*;

const DOC: &str = include_str!("../../../qualification/fixtures/structural-branches.md");

#[test]
fn repeated_utf8_occurrences_keep_exact_original_cells_and_scopes() {
    let menu = Menu::from_source(DOC, 0..DOC.len()).unwrap();
    let modes: Vec<_> = menu
        .occurrences
        .iter()
        .filter(|e| e.text == "mode=cal")
        .collect();
    assert_eq!(modes.len(), 2);
    assert_ne!(modes[0].id, modes[1].id);
    assert_ne!(
        modes[0].cell.as_ref().unwrap().row,
        modes[1].cell.as_ref().unwrap().row
    );
    let owner = menu
        .occurrences
        .iter()
        .find(|e| e.text == "Écho.2")
        .unwrap();
    assert_eq!(owner.cell.as_ref().unwrap().rowspan, 2);
    for e in &menu.occurrences {
        assert_eq!(DOC.get(e.span.clone()), Some(e.text));
    }
    let raw = |owner: &str, witness: &str| {
        json!({"findings":[{"owner":owner,"witness":witness,"qualifier":"none","assertion":"printed token","status":"supported"}]}).to_string()
    };
    assert!(
        menu.bind(DOC, &raw("fabricated", &modes[0].id), true)
            .is_err()
    );
    let control = menu.bind(DOC, &raw("Écho.2", "mode=cal"), false).unwrap();
    assert!(control[0]["witness"].as_array().unwrap().len() > 2);
    let bound = menu.bind(DOC, &raw(&owner.id, &modes[0].id), true).unwrap();
    assert_eq!(bound[0]["witness"], json!([modes[0].span]));
    assert!(Menu::from_source(DOC, owner.span.start + 1..DOC.len()).is_err());
    let cut = Menu::from_source(DOC, modes[0].span.start + 1..modes[0].span.end).unwrap();
    assert!(cut.occurrences.is_empty());
    assert_eq!(cut.partial_cells, [modes[0].span.clone()]);
}

#[test]
fn prose_and_missing_owner_are_available_without_forcing_a_candidate() {
    let menu = Menu::from_source(DOC, 0..DOC.len()).unwrap();
    let historical = menu
        .occurrences
        .iter()
        .find(|e| e.text.starts_with("The words primary"))
        .unwrap();
    assert!(historical.cell.is_none());
    let answer = json!({"findings":[{"owner":"none","witness":historical.id,"qualifier":"none","status":"ambiguous","assertion":"ownership is ambiguous"}]});
    assert_eq!(
        menu.bind(DOC, &answer.to_string(), true).unwrap()[0]["owner"],
        json!([])
    );
}
