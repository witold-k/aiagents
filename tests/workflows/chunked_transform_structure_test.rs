use aiagents::workflows::chunked_transform::evidence_segments;

#[test]
fn normalized_table_retains_literal_type_cell_and_description() {
    let source = "Protocol message definitions\n<table><tr><td>Type</td><td>Description</td><td>No. of Parameter(s)</td><td>Name of the Parameters</td></tr><tr><td>A</td><td>Heartbeat interval in seconds. Zero disables repeats.</td><td>1</td><td>int interval, seconds</td></tr></table>";
    let normalized = simplelexer::tablelexer::normalize_table_text(source).text;
    assert!(normalized.contains("Type: A | Heartbeat interval"));
    assert!(!normalized.contains("<table"));
}

#[test]
fn segment_ids_reference_normalized_table_row() {
    let source = simplelexer::tablelexer::normalize_table_text(
        "<table><tr><td>s</td><td>Status message</td></tr></table>",
    )
    .text;
    let segments = evidence_segments(&source);
    assert_eq!(segments[0].id, "S1");
    assert_eq!(segments[0].text, source);
    assert!(segments[0].text.contains("Status message"));
}
