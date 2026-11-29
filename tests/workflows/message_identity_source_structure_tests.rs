use super::SourceStructure;

#[test]
fn table_tree_owns_flattened_rows_and_respects_next_declaration() {
    let source = "## Message Types\nType: v | status | value\ncontinuation\nmore details\nType: V | request | key\nmore details\n## Semantics\nnot a row";
    let tree = SourceStructure::from_document(source);
    assert_eq!(tree.table_type(3), Some("v".to_owned()));
    assert_eq!(tree.table_type(5), Some("V".to_owned()));
    assert_eq!(tree.table_type(7), None);
}

#[test]
fn table_tree_does_not_inherit_malformed_declarations_or_pipe_prose() {
    let source = "## Message Types\nType: v | status\nType: ?? | unknown\ncontinuation\n## Other\n| ordinary | prose |";
    let tree = SourceStructure::from_document(source);
    assert_eq!(tree.table_type(1), Some("v".to_owned()));
    assert_eq!(tree.table_type(3), None);
    assert_eq!(tree.table_type(5), None);
}

#[test]
fn fences_bound_table_inheritance_independently_of_example_syntax() {
    let source = "## Message Types\nType: v | description\n```text\nΒ ⇢ 式\n```\nunspecified";
    let structure = SourceStructure::from_document(source);
    let code = source.find("Β ⇢ 式").unwrap();
    let after = source.find("unspecified").unwrap();
    assert!(structure.overlaps_fence(code, code + "Β".len()));
    assert!(!structure.overlaps_fence(after, source.len()));
    assert_eq!(structure.table_type(3), None);
    assert_eq!(structure.table_type(5), None);
}
