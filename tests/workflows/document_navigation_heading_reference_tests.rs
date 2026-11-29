use super::*;

#[test]
fn navigation_evidence_uses_heading_targets_and_other_entries() {
    let source = concat!(
        "# Répertoire pratique\n",
        "- Orientation δ 12\n",
        "- Fermeture κ 24\n",
        "- A rule may contain 27\n",
        "Keep the guard closed while the lid is open.\n",
        "## Orientation δ\n",
        "Align vertically unless tilted.\n",
        "## Fermeture κ\n",
        "Remain closed during heating.\n",
        "# Archive\n",
        "- Fermeture κ 24\n",
        "- Fermeture κ 24\n",
    );
    let lines: Vec<_> = source.lines().collect();
    let tree = SourceTree::parse(source);
    assert_eq!(
        heading_reference_lines(&lines, &tree),
        BTreeSet::from([1, 2])
    );
}

#[test]
fn an_ambiguous_heading_reference_cannot_confirm_a_navigation_list() {
    let source = concat!(
        "# List\n",
        "- Reset α 3\n",
        "- Verify 4\n",
        "## Reset α\n",
        "Reset from the local station.\n",
        "## Reset α\n",
        "Reset from the remote station.\n",
        "## Verify\n",
        "Inspect the scope.\n",
    );
    let lines: Vec<_> = source.lines().collect();
    assert!(heading_reference_lines(&lines, &SourceTree::parse(source)).is_empty());
}
