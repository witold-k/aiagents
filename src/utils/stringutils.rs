// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

/// Remove ANSI Select Graphic Rendition sequences while retaining the text they style.
pub fn strip_ansi_sgr(input: &str) -> std::borrow::Cow<'_, str> {
    let Some((prefix, rest)) = input.split_once('\x1b') else {
        return input.into();
    };
    let mut plain = String::with_capacity(input.len());
    plain.push_str(prefix);
    for part in rest.split('\x1b') {
        let unstyled = part.strip_prefix('[').and_then(|sequence| {
            let end = sequence
                .bytes()
                .position(|byte| !matches!(byte, b'0'..=b'9' | b';' | b':'))?;
            sequence[end..].strip_prefix('m')
        });
        if let Some(text) = unstyled {
            plain.push_str(text);
        } else {
            plain.push('\x1b');
            plain.push_str(part);
        }
    }
    plain.into()
}

/// Return the zero-based line containing a valid UTF-8 byte offset.
pub fn line_index_at_byte_offset(source: &str, offset: usize) -> Option<usize> {
    source
        .get(..offset)
        .map(|prefix| prefix.bytes().filter(|b| *b == b'\n').count())
}

#[derive(Debug)]
pub struct FencedCodeBlock<'a> {
    pub lang: Option<&'a str>,
    pub content: &'a str,
}

pub fn iter_fenced_blocks<'a>(input: &'a str) -> Vec<FencedCodeBlock<'a>> {
    let mut blocks = Vec::new();
    let mut i = 0;

    while let Some(start) = input[i..].find("```") {
        let start = i + start;

        // Find end of opening line
        let line_end = match input[start + 3..].find('\n') {
            Some(v) => start + 3 + v,
            None => break,
        };

        // Extract language tag
        let lang_raw = &input[start + 3..line_end];
        let lang = if lang_raw.trim().is_empty() {
            None
        } else {
            Some(lang_raw.trim())
        };

        // Find closing ```
        let end = match input[line_end..].find("```") {
            Some(v) => line_end + v,
            None => break,
        };

        let content = &input[line_end + 1..end];

        blocks.push(FencedCodeBlock { lang, content });

        i = end + 3;
    }

    blocks
}

pub fn strip_code_fences(input: &str) -> String {
    let blocks = iter_fenced_blocks(input);

    // 1. Prefer JSON block
    if let Some(json) = blocks.iter().find(|b| b.lang == Some("json")) {
        return json.content.trim().to_string();
    }

    // 2. Otherwise first fenced block
    if let Some(first) = blocks.first() {
        return first.content.trim().to_string();
    }

    // 3. A truncated fenced response may have no closing fence. Strip only
    // the opening fence; leave the JSON itself untouched for strict parsing.
    let trimmed = input.trim();
    if let Some(rest) = trimmed.strip_prefix("```")
        && let Some((language, content)) = rest.split_once('\n')
        && (language.trim().is_empty() || language.trim().eq_ignore_ascii_case("json"))
    {
        return content.trim().to_string();
    }

    // 4. Otherwise raw text
    trimmed.to_string()
}

/// Exact UTF-8 byte positions, including overlapping occurrences.
pub fn overlapping_match_offsets<'a>(
    text: &'a str,
    needle: &'a str,
) -> impl Iterator<Item = usize> + 'a {
    let mut start = 0;
    std::iter::from_fn(move || {
        if needle.is_empty() {
            return None;
        }
        let offset = start + text.get(start..)?.find(needle)?;
        start = offset + text[offset..].chars().next()?.len_utf8();
        Some(offset)
    })
}

/// Split period-delimited clauses, also recognizing a known clause opener when
/// it follows a sentence-ending period whose space was lost in the source.
pub fn split_period_clauses<'a>(
    text: &'a str,
    joined_clause_prefix: &'a str,
) -> impl Iterator<Item = &'a str> + 'a {
    text.match_indices('.')
        .filter_map(move |(offset, _)| {
            let before = &text.as_bytes()[..offset];
            let after = &text[offset + 1..];
            let joined_clause = !joined_clause_prefix.is_empty()
                && after.starts_with(joined_clause_prefix)
                && matches!(before, [.., a, b] if a.is_ascii_alphanumeric() && b.is_ascii_alphanumeric());
            (after.starts_with(' ') || joined_clause).then_some(offset)
        })
        .chain(std::iter::once(text.len()))
        .scan(0, move |start, end| {
            let clause = text[*start..end].trim();
            *start = end + 1;
            Some(clause)
        })
}

fn quote_pair(open: char, close: char) -> bool {
    matches!(
        (open, close),
        ('`', '`') | ('\'', '\'') | ('"', '"') | ('‘', '’') | ('“', '”')
    )
}

/// Read the full contents of a single paired quotation.
pub fn quoted_token(token: &str) -> Option<&str> {
    let mut chars = token.chars();
    let open = chars.next()?;
    let close = chars.next_back()?;
    let inner = chars.as_str();
    (quote_pair(open, close) && !inner.is_empty() && !inner.contains([open, close]))
        .then_some(inner)
}

/// Match an exact literal surrounded by paired code ticks or quotation marks.
pub fn contains_quoted_literal(statement: &str, identifier: &str) -> bool {
    !identifier.is_empty()
        && statement.match_indices(identifier).any(|(start, value)| {
            let before = statement[..start].chars().next_back();
            let after = statement[start + value.len()..].chars().next();
            before
                .zip(after)
                .is_some_and(|(open, close)| quote_pair(open, close))
        })
}

/// Match an exact literal bounded by source text separators. Operators and
/// punctuation inside an opaque value can belong to the literal.
pub fn contains_delimited_literal(text: &str, literal: &str) -> bool {
    let separator = |ch: char| {
        ch.is_whitespace()
            || matches!(
                ch,
                '(' | ')' | '[' | ']' | '{' | '}' | '\'' | '"' | '`' | '‘' | '’' | '“' | '”' | '|'
            )
    };
    overlapping_match_offsets(text, literal).any(|start| {
        let before = text[..start].chars().next_back();
        let mut rest = text[start + literal.len()..].chars();
        before.is_none_or(separator)
            && rest.next().is_none_or(|after| {
                separator(after)
                    || (matches!(after, '.' | ',' | ';' | ':' | '!' | '?')
                        && rest.next().is_none_or(separator))
            })
    })
}

/// Match a model quotation against the source without changing punctuation,
/// case, or word content. Whitespace runs may differ; return original bytes.
pub fn resolve_source_quote(source: &str, quote: &str) -> Option<String> {
    let quote = quote.trim();
    if quote.chars().count() < 12 {
        return None;
    }
    if source.contains(quote) {
        return Some(quote.to_owned());
    }

    fn collapsed(text: &str) -> (String, Vec<(usize, usize)>) {
        let mut normalized = String::new();
        let mut offsets = Vec::new();
        let mut whitespace_start = None;
        let mut position = 0;
        while position < text.len() {
            let tail = &text[position..];
            let (ch, length) = decode_entity_char(tail);
            if ch.is_whitespace() {
                if !normalized.is_empty() && whitespace_start.is_none() {
                    whitespace_start = Some(position);
                }
            } else {
                if let Some(start) = whitespace_start.take() {
                    normalized.push(' ');
                    offsets.push((start, position));
                }
                normalized.push(ch);
                offsets.push((position, position + length));
            }
            position += length;
        }
        (normalized, offsets)
    }

    let (needle, _) = collapsed(quote);
    if needle.trim().is_empty() {
        return None;
    }
    let (haystack, offsets) = collapsed(source);
    let position = haystack.find(&needle)?;
    let start_char = haystack[..position].chars().count();
    let end_char = start_char + needle.chars().count() - 1;
    Some(source[offsets[start_char].0..offsets[end_char].1].to_owned())
}

pub fn strip_outer_markdown_fence(input: &str) -> String {
    let input = input.trim();
    let Some(rest) = input.strip_prefix("```") else {
        return input.to_string();
    };
    let Some(content) = rest.strip_suffix("```") else {
        return input.to_string();
    };

    content.trim().to_string()
}

pub fn extract_standalone_choice(input: &str, max_choice: usize) -> Option<usize> {
    input.lines().find_map(|line| {
        let mut line = line.trim();

        for marker in ["**", "__", "`"] {
            if line.starts_with(marker) && line.ends_with(marker) && line.len() >= marker.len() * 2
            {
                line = line[marker.len()..line.len() - marker.len()].trim();
            }
        }

        if line.len() >= 6 && line[..6].eq_ignore_ascii_case("design") {
            line = line[6..].trim();
        }

        line.parse::<usize>()
            .ok()
            .filter(|choice| (1..=max_choice).contains(choice))
    })
}

pub fn extract_standalone_keyword(input: &str, keywords: &[&str]) -> Option<String> {
    input.lines().find_map(|line| {
        let mut line = line.trim();

        for marker in ["**", "__"] {
            if line.starts_with(marker) && line.ends_with(marker) && line.len() >= marker.len() * 2
            {
                line = line[marker.len()..line.len() - marker.len()].trim();
            }
        }

        keywords
            .iter()
            .find(|keyword| line == **keyword)
            .map(|keyword| (*keyword).to_string())
    })
}

/// this is unfortunately necessary since some models does not
/// convert (escape) code correctly into json.
pub fn raw_fence_to_string(encoded: &str) -> String {
    const START_MARKER: &str = "RAW_TEXT_BEGIN>>\n";
    const CORE_END_MARKER: &str = "RAW_TEXT_END";

    let mut current_string = encoded.to_string();

    while let Some(found_start_pos) = current_string.find(START_MARKER) {
        // Optional '"' directly before RAW_TEXT_BEGIN>>\n
        let start_pos =
            if found_start_pos > 0 && current_string.as_bytes()[found_start_pos - 1] == b'"' {
                found_start_pos - 1
            } else {
                found_start_pos
            };

        let content_start = found_start_pos + START_MARKER.len();

        // Suche nach RAW_TEXT_END im restlichen Text
        let slice_after_start = &current_string[content_start..];
        let Some(core_end_offset) = slice_after_start.find(CORE_END_MARKER) else {
            break;
        };

        let core_end_pos = content_start + core_end_offset;

        // Falls der End-Marker als <<RAW_TEXT_END vorkommt,
        // gehört das << nicht zum eigentlichen Inhalt.
        let mut actual_end_pos = core_end_pos;

        while actual_end_pos > content_start {
            let prev_char = current_string.as_bytes()[actual_end_pos - 1];

            if prev_char == b'<' {
                actual_end_pos -= 1;
            } else {
                break;
            }
        }

        // Inhalt extrahieren
        let raw_content = &current_string[content_start..actual_end_pos];
        let conv = serde_json::to_string(raw_content).unwrap_or_default();

        // Ende des Markers bestimmen.
        // RAW_TEXT_END oder <<RAW_TEXT_END
        let mut tail_pos = core_end_pos + CORE_END_MARKER.len();

        while tail_pos < current_string.len() {
            let next_char = current_string.as_bytes()[tail_pos];

            // Bestehendes Verhalten beibehalten:
            // >, Newline, Carriage Return und Leerzeichen überspringen.
            if next_char == b'>' || next_char == b'\n' || next_char == b'\r' || next_char == b' ' {
                tail_pos += 1;
            } else {
                break;
            }
        }

        let tail = &current_string[tail_pos..];

        if tail.starts_with(',') || tail.starts_with('}') {
            current_string = format!("{}{}{}", &current_string[..start_pos], conv, tail);
        } else {
            current_string = format!("{}{},{}", &current_string[..start_pos], conv, tail);
        }
    }

    current_string
}

/// Mask image bytes while preserving source character positions.
pub fn mask_embedded_data_uris(text: &str) -> String {
    redact_embedded_data_uris(text, true)
}

/// Compact embedded image bytes for model excerpts that carry separate source spans.
pub fn compact_embedded_data_uris(text: &str) -> String {
    redact_embedded_data_uris(text, false)
}

fn redact_embedded_data_uris(text: &str, preserve_positions: bool) -> String {
    let mut result = String::with_capacity(text.len().min(8_192));
    let mut rest = text;
    while let Some(start) = rest.find("data:image/") {
        result.push_str(&rest[..start]);
        let candidate = &rest[start..];
        let Some(marker) = candidate.find(";base64,") else {
            result.push_str("data:image/");
            rest = &candidate["data:image/".len()..];
            continue;
        };
        if marker > 100 || candidate[..marker].contains(['\n', '\r', ' ', '"', '\'']) {
            result.push_str("data:image/");
            rest = &candidate["data:image/".len()..];
            continue;
        }
        let payload_start = marker + ";base64,".len();
        let bytes = candidate.as_bytes();
        let mut end = payload_start;
        while end < bytes.len()
            && (bytes[end].is_ascii_alphanumeric()
                || matches!(bytes[end], b'+' | b'/' | b'=' | b'_' | b'-'))
        {
            end += 1;
        }
        if end - payload_start < 128 {
            result.push_str(&candidate[..end]);
        } else {
            result.push_str(&candidate[..payload_start]);
            if preserve_positions {
                result.extend(std::iter::repeat_n(' ', end - payload_start));
            } else {
                result.push_str("[embedded image omitted]");
            }
        }
        rest = &candidate[end..];
    }
    result.push_str(rest);
    result
}

/// Remove opaque spans from model evidence while preserving character and line
/// positions. This is deliberately conservative: only very long lines with
/// almost no word separators are considered encoded data.
pub fn mask_opaque_lines(source: &str) -> String {
    let mut result = String::with_capacity(source.len());
    let mut run = String::new();
    let flush = |run: &mut String, output: &mut String| {
        if run.chars().count() >= 512 {
            output.extend(std::iter::repeat_n(' ', run.chars().count()));
        } else {
            output.push_str(run);
        }
        run.clear();
    };
    for character in source.chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '+' | '/' | '=' | '_' | '-') {
            run.push(character);
        } else {
            flush(&mut run, &mut result);
            result.push(character);
        }
    }
    flush(&mut run, &mut result);
    result
}

/// Observe mixed or unmatched encoded angle delimiters on physical lines.
/// These are advisory syntax findings, not proof of conversion damage.
pub fn encoded_angle_issues(source: &str) -> Vec<(usize, usize, &'static str)> {
    let mut issues = Vec::new();
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        for (start, _) in line.match_indices("&lt;") {
            let tail = &line[start + 4..];
            let end = tail.find(['<', '>']).unwrap_or(tail.len());
            let encoded_end = tail.find("&gt;");
            let next_open = tail.find("&lt;").unwrap_or(tail.len());
            if encoded_end.is_some_and(|pos| pos < end && pos < next_open) {
                continue;
            }
            let boundary = end.min(next_open);
            let mixed = boundary == end && tail.as_bytes().get(end) == Some(&b'>');
            let stop = start + 4 + boundary + usize::from(mixed);
            issues.push((
                offset + start,
                offset + stop,
                if mixed {
                    "mixed_angle_encoding"
                } else {
                    "unmatched_encoded_open"
                },
            ));
        }
        offset += line.len();
    }
    issues
}

/// Decode one character, recognizing the same entity subset as quote matching.
fn decode_entity_char(tail: &str) -> (char, usize) {
    for (encoded, decoded) in [
        ("&lt;", '<'),
        ("&gt;", '>'),
        ("&amp;", '&'),
        ("&#60;", '<'),
        ("&#62;", '>'),
        ("&#38;", '&'),
        ("&#x3c;", '<'),
        ("&#x3e;", '>'),
        ("&#x26;", '&'),
    ] {
        if tail.starts_with(encoded) {
            return (decoded, encoded.len());
        }
    }
    let ch = tail.chars().next().expect("nonempty tail");
    (ch, ch.len_utf8())
}

/// Single-pass analysis view; one original byte span per decoded character.
pub fn decoded_entity_view(source: &str) -> (String, Vec<(usize, usize)>) {
    let mut text = String::new();
    let mut spans = Vec::new();
    let mut offset = 0;
    while offset < source.len() {
        let (ch, len) = decode_entity_char(&source[offset..]);
        text.push(ch);
        spans.push((offset, offset + len));
        offset += len;
    }
    (text, spans)
}

/// Candidate only: an unmatched encoded opening delimiter at the end of
/// one cell and its closing delimiter in the immediately following cell.
pub fn encoded_angle_continuation(first: &str, second: &str) -> Option<String> {
    let (start, _, _) = encoded_angle_issues(first)
        .into_iter()
        .rfind(|(_, _, kind)| *kind == "unmatched_encoded_open")?;
    let (left, _) = decoded_entity_view(&first[start..]);
    let (right, _) = decoded_entity_view(second);
    let left = left.trim_end();
    let right = right.trim();
    let body = left.strip_prefix('<')?;
    if body.is_empty()
        || body.contains(['<', '>'])
        || !right.ends_with('>')
        || right[..right.len() - 1].contains(['<', '>'])
        || right == ">"
    {
        return None;
    }
    Some(format!("{left} {right}"))
}

/// Parse an optional boolean configuration value without treating presence as truth.
pub fn parse_optional_bool(value: Option<&str>) -> Result<bool, String> {
    match value {
        None | Some("0" | "false") => Ok(false),
        Some("1" | "true") => Ok(true),
        Some(value) => Err(format!(
            "Invalid boolean value {value:?}; expected 0, 1, false or true"
        )),
    }
}

/// Normalize classifier labels, never source identifiers or evidence text.
pub fn normalize_category_label(label: &str) -> String {
    label
        .split(|c: char| c == '_' || c.is_whitespace())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

/// Original spellings in a captioned template. Adjacent empty assignments
/// remain in their printed token, so the whitespace count and the number of
/// assignment markers can legitimately differ after document conversion.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct PrintedKeyedFrame<'a> {
    pub caption: &'a str,
    pub selector: &'a str,
    pub first_key: &'a str,
    pub first_value: &'a str,
    pub printed_keys: Vec<&'a str>,
    pub whitespace_arguments: usize,
}

/// Read a literal selector assignment followed by empty, named placeholders.
/// Headings, roles, message ownership and wire validity are external premises.
pub fn printed_keyed_frame(cell: &str) -> Option<PrintedKeyedFrame<'_>> {
    fn name(text: &str) -> bool {
        text.chars().next().is_some_and(char::is_alphabetic)
            && text
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
    }
    let (caption, body) = cell.split_once(':')?;
    let mut tokens = body.split_whitespace();
    let selector = tokens.next()?;
    let (first_key, first_value) = tokens.next()?.split_once('=')?;
    if caption.trim().is_empty()
        || !name(first_key)
        || first_value.is_empty()
        || !first_value
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return None;
    }
    let mut printed_keys = vec![first_key];
    let mut whitespace_arguments = 1;
    for token in tokens {
        let placeholders = token.strip_suffix('=')?;
        for key in placeholders.split('=') {
            if !name(key) || printed_keys.contains(&key) {
                return None;
            }
            printed_keys.push(key);
        }
        whitespace_arguments += 1;
    }
    Some(PrintedKeyedFrame {
        caption: caption.trim(),
        selector,
        first_key,
        first_value,
        printed_keys,
        whitespace_arguments,
    })
}
