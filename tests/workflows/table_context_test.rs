use super::*;

#[test]
fn context_contains_only_rows_inside_window() {
    let src = "Before\n| Name | Value |\n| --- | --- |\n| A | 1 |\n| B | 2 |\nAfter\n";
    let analysis = DocumentAnalysis::parse(src);
    let start = src.find("| A |").unwrap();
    let end = src.find("| B |").unwrap();
    let context = table_context(&analysis, start, end);
    assert!(context.contains("A"));
    assert!(context.contains("kind=Body"));
    assert!(!context.contains("text=\"B\""));
    assert!(table_context(&analysis, 0, 6).is_empty());
}

#[test]
fn html_cells_keep_explicit_spans() {
    let src = concat!(
        "<table><tr><th>Type</th><th>Value</th></tr>",
        "<tr><td rowspan=\"2\">A</td><td>1</td></tr>",
        "<tr><td>2</td></tr></table>"
    );
    let analysis = DocumentAnalysis::parse(src);
    let context = table_context(&analysis, 0, src.len());
    assert!(context.contains("syntax=HTML"));
    assert!(context.contains("rowspan=2"));
    assert!(context.contains("columns=2"));
}

#[test]
fn context_does_not_infer_flattened_tables() {
    let src = "name | value\nA | 1\nB | 2\n";
    let analysis = DocumentAnalysis::parse(src);
    assert!(table_context(&analysis, 0, src.len()).is_empty());
}

#[test]
fn context_reports_truncation_instead_of_silent_omission() {
    let mut src = String::from("| Key | Value |\n| --- | --- |\n");
    for i in 0..30 {
        src.push_str(&format!("| key{i} | value{i} |\n"));
    }
    let analysis = DocumentAnalysis::parse(&src);
    let context = table_context(&analysis, 0, src.len());
    assert!(context.contains("TRUNCATED:"));
    assert!(context.contains("key0"));
    assert!(!context.contains("key29"));
}

#[test]
fn delimiter_candidates_preserve_exact_source_spans_in_markdown() {
    let source =
        "Préface\n\n| Key | Value |\n| --- | --- |\n| A | &lt;duration |\n| B | seconds&gt; |\n";
    let original = DocumentAnalysis::parse(source);
    let normalized = simplelexer::tablelexer::normalize_table_text(source);
    let analysis = DocumentAnalysis::parse(&normalized.text);
    let candidates = delimiter_continuation_candidates(&analysis, &original, &normalized, source);
    assert_eq!(candidates.len(), 1);
    let candidate = &candidates[0];
    assert_eq!(candidate.column, 1);
    assert_eq!(candidate.decoded_fragment, "<duration seconds>");
    for (span, text) in [
        (candidate.earlier_original_span, candidate.earlier_cell),
        (candidate.later_original_span, candidate.later_cell),
    ] {
        let [start, end] = span.unwrap();
        assert_eq!(&source[start..end], text);
    }
}

#[test]
fn delimiter_candidates_follow_html_grid_origins_across_rowspans() {
    let source = concat!(
        "<table><tr><th>Group</th><th>Value</th><th>Notes</th></tr>",
        "<tr><td rowspan=\"2\">A</td><td>&lt;duration</td><td>other</td></tr>",
        "<tr><td>seconds&gt;</td><td>note</td></tr></table>",
    );
    let analysis = DocumentAnalysis::parse(source);
    let normalized = simplelexer::tablelexer::normalize_table_text(source);
    let candidates = delimiter_continuation_candidates(&analysis, &analysis, &normalized, source);
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].column, 1);
    assert_eq!(candidates[0].earlier_cell_index, 1);
    assert_eq!(candidates[0].later_cell_index, 0);

    let misaligned = source.replace(
        "<td>seconds&gt;</td><td>note</td>",
        "<td>note</td><td>seconds&gt;</td>",
    );
    let analysis = DocumentAnalysis::parse(&misaligned);
    let normalized = simplelexer::tablelexer::normalize_table_text(&misaligned);
    assert!(
        delimiter_continuation_candidates(&analysis, &analysis, &normalized, &misaligned)
            .is_empty()
    );
}

#[test]
fn delimiter_candidates_ignore_merged_cells_headers_and_other_tables() {
    let source = concat!(
        "<table><tr><th>&lt;header</th><th>b</th></tr>",
        "<tr><td>finish&gt;</td><td>b</td></tr>",
        "<tr><td colspan=\"2\">&lt;merged</td></tr>",
        "<tr><td>closed&gt;</td><td>&lt;last</td></tr></table>\n\n",
        "<table><tr><td>c</td><td>closed&gt;</td></tr></table>",
    );
    let analysis = DocumentAnalysis::parse(source);
    let normalized = simplelexer::tablelexer::normalize_table_text(source);
    assert!(
        delimiter_continuation_candidates(&analysis, &analysis, &normalized, source).is_empty()
    );
}
