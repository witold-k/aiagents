#[cfg(test)]
mod tests {
    use aiagents::utils::stringutils::extract_standalone_choice;
    use aiagents::utils::stringutils::iter_fenced_blocks;
    use aiagents::utils::stringutils::raw_fence_to_string;
    use aiagents::utils::stringutils::resolve_source_quote;
    use aiagents::utils::stringutils::strip_code_fences;
    use aiagents::utils::stringutils::strip_outer_markdown_fence;

    #[test]
    fn ansi_sgr_removes_style_without_rewriting_diagnostic_text() {
        use aiagents::utils::stringutils::strip_ansi_sgr;

        let plain = "  --> nested dir/résumé.rs:12:8\nerror[E0308]: mismatched types";
        assert_eq!(strip_ansi_sgr(plain), plain);
        assert_eq!(
            strip_ansi_sgr(
                "  \x1b[1m\x1b[94m--> \x1b[0mnested dir/résumé.rs:12:8\n\x1b[38:2::255:0:0merror[E0308]\x1b[0;1m: mismatched types\x1b[m"
            ),
            plain
        );
        let other = "keep \x1b[2K \x1b[12; \x1b[0é \x1bplain\x1b";
        assert_eq!(strip_ansi_sgr(other), other);
    }

    #[test]
    fn quoted_literal_matching_preserves_case_and_delimiter_pairs() {
        use aiagents::utils::stringutils::contains_quoted_literal;

        for quoted in ["`Temp-Δ`", "'Temp-Δ'", "\"Temp-Δ\"", "‘Temp-Δ’", "“Temp-Δ”"] {
            assert!(contains_quoted_literal(
                &format!("before {quoted} after"),
                "Temp-Δ"
            ));
        }
        for unquoted in ["temp-Δ", "`temp-Δ`", "'Temp-Δ-extra'", "“Temp-Δ’", "Temp-Δ"] {
            assert!(!contains_quoted_literal(unquoted, "Temp-Δ"));
        }
        assert!(!contains_quoted_literal("``", ""));
    }

    #[test]
    fn iter_fenced_blocks_finds_single_block_without_language() {
        let input = "before\n```\nhello\n```\nafter";

        let blocks = iter_fenced_blocks(input);

        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].lang, None);
        assert_eq!(blocks[0].content, "hello\n");
    }

    #[test]
    fn iter_fenced_blocks_extracts_language() {
        let input = "```rust\nfn main() {}\n```";

        let blocks = iter_fenced_blocks(input);

        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].lang, Some("rust"));
        assert_eq!(blocks[0].content, "fn main() {}\n");
    }

    #[test]
    fn iter_fenced_blocks_trims_language() {
        let input = "```  rust  \nfn main() {}\n```";

        let blocks = iter_fenced_blocks(input);

        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].lang, Some("rust"));
    }

    #[test]
    fn iter_fenced_blocks_finds_multiple_blocks() {
        let input = "text\n```rust\nfn main() {}\n```\n\n```json\n{\"key\": \"value\"}\n```\n";

        let blocks = iter_fenced_blocks(input);

        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].lang, Some("rust"));
        assert_eq!(blocks[0].content, "fn main() {}\n");
        assert_eq!(blocks[1].lang, Some("json"));
        assert_eq!(blocks[1].content, "{\"key\": \"value\"}\n");
    }

    #[test]
    fn iter_fenced_blocks_handles_empty_language() {
        let input = "```\ncontent\n```";

        let blocks = iter_fenced_blocks(input);

        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].lang, None);
    }

    #[test]
    fn iter_fenced_blocks_handles_whitespace_only_language() {
        let input = "```   \ncontent\n```";

        let blocks = iter_fenced_blocks(input);

        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].lang, None);
    }

    #[test]
    fn iter_fenced_blocks_ignores_unclosed_block() {
        let input = "```rust\nfn main() {}";

        let blocks = iter_fenced_blocks(input);

        assert!(blocks.is_empty());
    }

    #[test]
    fn iter_fenced_blocks_ignores_opening_fence_without_newline() {
        let input = "```rust";

        let blocks = iter_fenced_blocks(input);

        assert!(blocks.is_empty());
    }

    #[test]
    fn iter_fenced_blocks_returns_empty_for_plain_text() {
        let blocks = iter_fenced_blocks("hello world");

        assert!(blocks.is_empty());
    }

    #[test]
    fn strip_code_fences_prefers_json() {
        let input =
            "```rust\nnot the preferred block\n```\n\n```json\n{\n  \"name\": \"test\"\n}\n```";

        let result = strip_code_fences(input);

        assert_eq!(result, "{\n  \"name\": \"test\"\n}");
    }

    #[test]
    fn strip_code_fences_uses_first_block_when_no_json_exists() {
        let input = "```rust\nfn main() {}\n```\n\n```python\nprint('hello')\n```";

        let result = strip_code_fences(input);

        assert_eq!(result, "fn main() {}");
    }

    #[test]
    fn strip_code_fences_returns_raw_text_without_fence() {
        let input = "  hello world  ";

        let result = strip_code_fences(input);

        assert_eq!(result, "hello world");
    }

    #[test]
    fn strip_code_fences_trims_block_content() {
        let input = "```text\n\n  hello world  \n\n```";

        let result = strip_code_fences(input);

        assert_eq!(result, "hello world");
    }

    #[test]
    fn strip_outer_markdown_fence_preserves_first_plaintext_line() {
        let input = "```cpp/src/OpenResult.hpp\ncpp/src/Shmem.hpp\n```";
        assert_eq!(
            strip_outer_markdown_fence(input),
            "cpp/src/OpenResult.hpp\ncpp/src/Shmem.hpp"
        );
    }

    #[test]
    fn strip_outer_markdown_fence_returns_raw_text_without_fence() {
        let input = "  cpp/src/OpenResult.hpp\ncpp/src/Shmem.hpp  ";
        assert_eq!(
            strip_outer_markdown_fence(input),
            "cpp/src/OpenResult.hpp\ncpp/src/Shmem.hpp"
        );
    }

    #[test]
    fn extract_standalone_choice_accepts_plain_marked_and_design_prefixed_numbers() {
        assert_eq!(extract_standalone_choice("2", 3), Some(2));
        assert_eq!(extract_standalone_choice("**3**", 3), Some(3));
        assert_eq!(extract_standalone_choice("`1`", 3), Some(1));
        assert_eq!(extract_standalone_choice("Design 2", 3), Some(2));
        assert_eq!(extract_standalone_choice("DESIGN 1", 3), Some(1));
        assert_eq!(extract_standalone_choice("**Design 3**", 3), Some(3));
    }

    #[test]
    fn extract_standalone_choice_rejects_out_of_range_and_explanatory_prose() {
        assert_eq!(extract_standalone_choice("4", 3), None);
        assert_eq!(extract_standalone_choice("Design 4", 3), None);
        assert_eq!(extract_standalone_choice("I prefer Design 2", 3), None);
        assert_eq!(
            extract_standalone_choice("Design 2 because it is simpler", 3),
            None
        );
    }

    #[test]
    fn raw_fence_to_string_does_not_loop_on_missing_end_marker() {
        let input = "prefix RAW_TEXT_BEGIN>>\nhello";

        let result = raw_fence_to_string(input);

        assert_eq!(result, input);
    }

    #[test]
    fn raw_fence_to_string_preserves_existing_comma() {
        let input = "{\"first\": RAW_TEXT_BEGIN>>\nhello\nRAW_TEXT_END, \"second\": \"value\"}";

        let result = raw_fence_to_string(input);

        assert_eq!(result, "{\"first\": \"hello\\n\", \"second\": \"value\"}");
    }

    #[test]
    fn raw_fence_to_string_does_not_add_comma_before_closing_brace() {
        let input = "{\"first\": RAW_TEXT_BEGIN>>\nhello\nRAW_TEXT_END}";

        let result = raw_fence_to_string(input);

        assert_eq!(result, "{\"first\": \"hello\\n\"}");
    }

    #[test]
    fn raw_fence_to_string_preserves_existing_comma_between_multiple_raw_values() {
        let input = "{\"first\": RAW_TEXT_BEGIN>>\nhello\nRAW_TEXT_END, \"second\": RAW_TEXT_BEGIN>>\nworld\nRAW_TEXT_END}";

        let result = raw_fence_to_string(input);

        assert_eq!(
            result,
            "{\"first\": \"hello\\n\", \"second\": \"world\\n\"}"
        );
    }

    #[test]
    fn source_quote_allows_whitespace_only_changes_and_preserves_source_bytes() {
        let source = "The timeout is\n  exactly   thirty seconds. Another line.";
        let quote = "timeout is exactly thirty seconds";
        assert_eq!(
            resolve_source_quote(source, quote).as_deref(),
            Some("timeout is\n  exactly   thirty seconds")
        );
        assert!(resolve_source_quote(source, "timeout is exactly forty seconds").is_none());
        assert!(resolve_source_quote(source, "Timeout is exactly thirty seconds").is_none());
        assert!(resolve_source_quote(source, "short").is_none());
        assert_eq!(
            resolve_source_quote(
                "The command uses <lf> and <cr><lf> sequences.",
                "command uses &lt;lf&gt; and &lt;cr&gt;&lt;lf&gt; sequences"
            )
            .as_deref(),
            Some("command uses <lf> and <cr><lf> sequences")
        );
        assert_eq!(
            resolve_source_quote(
                "The command uses &lt;lf&gt; and &lt;cr&gt;&lt;lf&gt; sequences.",
                "command uses <lf> and <cr><lf> sequences"
            )
            .as_deref(),
            Some("command uses &lt;lf&gt; and &lt;cr&gt;&lt;lf&gt; sequences")
        );
        assert!(
            resolve_source_quote(
                "The command uses <lf> and <cr><lf> sequences.",
                "command uses <lf> and <xx><lf> sequences"
            )
            .is_none()
        );
        let unicode = "Änderung\t  beträgt zwölf Sekunden.";
        assert_eq!(
            resolve_source_quote(unicode, "Änderung beträgt zwölf Sekunden.").as_deref(),
            Some(unicode)
        );
    }
    #[test]
    fn quote_rejects_empty_and_whitespace_only_input() {
        assert_eq!(resolve_source_quote("a source sentence", ""), None);
        assert_eq!(
            resolve_source_quote("a source sentence", "             "),
            None
        );
        assert_eq!(
            resolve_source_quote("a source sentence", "\n\t           "),
            None
        );
        assert_eq!(resolve_source_quote("", "a sufficiently long quote"), None);
    }

    #[test]
    fn quote_preserves_exact_source_and_byte_boundaries() {
        let source = "Prefix: Änderung\n\t beträgt zwölf Sekunden. Suffix.";
        assert_eq!(
            resolve_source_quote(source, "Änderung beträgt zwölf Sekunden.").as_deref(),
            Some("Änderung\n\t beträgt zwölf Sekunden.")
        );
        assert_eq!(
            resolve_source_quote(source, "Änderung\n\t beträgt zwölf Sekunden.").as_deref(),
            Some("Änderung\n\t beträgt zwölf Sekunden.")
        );
    }

    #[test]
    fn quote_handles_html_entity_spellings_and_original_source() {
        let source = "Command <lf> & <cr><lf> end.";
        for quote in [
            "Command &lt;lf&gt; &amp; &lt;cr&gt;&lt;lf&gt; end.",
            "Command &#60;lf&#62; &#38; &#60;cr&#62;&#60;lf&#62; end.",
            "Command &#x3c;lf&#x3e; &#x26; &#x3c;cr&#x3e;&#x3c;lf&#x3e; end.",
        ] {
            assert_eq!(resolve_source_quote(source, quote).as_deref(), Some(source));
        }
        let escaped_source = "Command &lt;lf&gt; &amp; &lt;cr&gt;&lt;lf&gt; end.";
        assert_eq!(
            resolve_source_quote(escaped_source, source).as_deref(),
            Some(escaped_source)
        );
    }

    #[test]
    fn quote_rejects_changes_other_than_whitespace_or_supported_entities() {
        let source = "Timeout is exactly thirty seconds; use <lf>.";
        for quote in [
            "Timeout is exactly forty seconds; use <lf>.",
            "timeout is exactly thirty seconds; use <lf>.",
            "Timeout is exactly thirty seconds, use <lf>.",
            "Timeout is exactly thirty seconds; use <cr>.",
            "Timeout is exactly thirty seconds; use &quot;lf&quot;.",
        ] {
            assert_eq!(resolve_source_quote(source, quote), None, "{quote}");
        }
    }

    #[test]
    fn quote_matches_across_mixed_whitespace_and_entities() {
        let source = "One\r\n  <lf>\t and\n<cr><lf> terminators.";
        assert_eq!(
            resolve_source_quote(
                source,
                "One &lt;lf&gt; and &lt;cr&gt;&lt;lf&gt; terminators."
            )
            .as_deref(),
            Some(source)
        );
    }
}

#[test]
fn encoded_angle_issues_preserve_utf8_offsets_and_source() {
    use aiagents::utils::stringutils::encoded_angle_issues;
    let source = "ä &lt;number>\n&lt;word\n&lt;valid&gt;\n<plain>";
    let issues = encoded_angle_issues(source);
    assert_eq!(issues.len(), 2);
    assert_eq!(&source[issues[0].0..issues[0].1], "&lt;number>");
    assert_eq!(issues[0].2, "mixed_angle_encoding");
    assert_eq!(issues[1].2, "unmatched_encoded_open");
    assert!(encoded_angle_issues("&lt;a&gt; &lt;b&gt;").is_empty());
}

#[test]
fn entity_view_and_continuation_keep_source_evidence() {
    use aiagents::utils::stringutils::{decoded_entity_view, encoded_angle_continuation};
    let (decoded, spans) = decoded_entity_view("ä&lt;x&gt;");
    assert_eq!(decoded, "ä<x>");
    assert_eq!(spans, vec![(0, 2), (2, 6), (6, 7), (7, 11)]);
    assert_eq!(
        encoded_angle_continuation("key=&lt;number", "units>"),
        Some("<number units>".into())
    );
    assert_eq!(
        encoded_angle_continuation("&lt;number", "units&gt;"),
        Some("<number units>".into())
    );
    assert_eq!(encoded_angle_continuation("&lt;number&gt;", "units>"), None);
    assert_eq!(encoded_angle_continuation("&lt;number", "<other>"), None);
    assert_eq!(encoded_angle_continuation("&lt;number", "unclosed"), None);
}

#[test]
fn optional_boolean_configuration_is_strict() {
    use aiagents::utils::stringutils::parse_optional_bool;
    for value in [None, Some("0"), Some("false")] {
        assert_eq!(parse_optional_bool(value), Ok(false));
    }
    for value in ["1", "true"] {
        assert_eq!(parse_optional_bool(Some(value)), Ok(true));
    }
    for value in ["", "yes", "2", "FALSE", " 1"] {
        assert!(parse_optional_bool(Some(value)).is_err());
    }
}

#[test]
fn overlapping_offsets_use_utf8_byte_positions() {
    use aiagents::utils::stringutils::overlapping_match_offsets;

    assert_eq!(
        overlapping_match_offsets("xééé", "éé").collect::<Vec<_>>(),
        [1, 3]
    );
    assert_eq!(overlapping_match_offsets("ééé", "").next(), None);
    assert_eq!(overlapping_match_offsets("ééé", "ee").next(), None);
}

#[test]
fn delimited_literals_are_opaque_and_require_complete_boundaries() {
    use aiagents::utils::stringutils::contains_delimited_literal;

    assert!(contains_delimited_literal("State Ω-24 is active.", "Ω-24"));
    assert!(contains_delimited_literal("The current state is “α”", "α"));
    assert!(contains_delimited_literal("Choose route 24.", "24"));
    assert!(contains_delimited_literal(
        "Hold at 01, unless disabled.",
        "01"
    ));
    assert!(!contains_delimited_literal("Route 24.5 is raised.", "24"));
    assert!(!contains_delimited_literal("State Ω-24 is active.", "Ω"));
    assert!(!contains_delimited_literal("Route 2024 is raised.", "24"));
    assert!(!contains_delimited_literal("State Ω is active.", "ω"));
    assert!(!contains_delimited_literal("Empty", ""));
}

#[test]
fn category_label_normalization_preserves_distinct_words() {
    use aiagents::utils::stringutils::normalize_category_label;
    assert_eq!(normalize_category_label(" Message__TYPE "), "message type");
    assert_eq!(normalize_category_label("message\ttype"), "message type");
    assert_ne!(
        normalize_category_label("request message"),
        normalize_category_label("response message")
    );
}

#[test]
fn compact_image_evidence_retains_surrounding_source_and_newlines() {
    use aiagents::utils::stringutils::{compact_embedded_data_uris, mask_embedded_data_uris};
    let source = format!(
        "original\n<img src=\"data:image/png;base64,{}\">\nomissible field",
        "b".repeat(400)
    );
    assert_eq!(
        compact_embedded_data_uris(&source),
        "original\n<img src=\"data:image/png;base64,[embedded image omitted]\">\nomissible field"
    );
    assert_eq!(mask_embedded_data_uris(&source).len(), source.len());
}
#[test]
fn split_period_clauses_keeps_decimal_points_and_short_abbreviations() {
    use aiagents::utils::stringutils::split_period_clauses;

    let text = "Precision is 0.25.The interval applies. For example, e.g.The interval is 1.5.";
    let parts: Vec<_> = split_period_clauses(text, "The interval").collect();
    assert_eq!(
        parts,
        [
            "Precision is 0.25",
            "The interval applies",
            "For example, e.g.The interval is 1.5.",
        ]
    );
}

#[test]
fn keyed_frame_preserves_printed_boundaries_and_disallows_extra_syntax() {
    use aiagents::utils::stringutils::printed_keyed_frame;
    let frame =
        printed_keyed_frame("Minimum template: Écho.2 mode=cal gain=trim= offset=").unwrap();
    assert_eq!(
        (frame.selector, frame.first_key, frame.first_value),
        ("Écho.2", "mode", "cal")
    );
    assert_eq!(frame.printed_keys, ["mode", "gain", "trim", "offset"]);
    assert_eq!(frame.whitespace_arguments, 3);
    for text in [
        "X: R mode==cal gain=",
        "X: R cal gain=",
        "X: R mode=cal mode=",
        "X: R mode=cal gain=>",
        "X: R mode=cal gain==",
    ] {
        assert!(printed_keyed_frame(text).is_none(), "{text}");
    }
}

#[test]
fn quoted_tokens_preserve_exact_case_and_require_one_matched_pair() {
    use aiagents::utils::stringutils::quoted_token;
    assert_eq!(quoted_token("‘Écho.2’"), Some("Écho.2"));
    assert_eq!(quoted_token("`ab/CD`"), Some("ab/CD"));
    for token in ["bare", "‘x'", "‘x’‘y’", "\"\"", "'"] {
        assert_eq!(quoted_token(token), None, "{token}");
    }
}
