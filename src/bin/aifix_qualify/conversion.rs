// SPDX-License-Identifier: Apache-2.0

use super::fixtures::{Result, output_directory, sha, write};
use serde::Serialize;
use serde_json::json;
use std::{collections::BTreeMap, fs, path::Path, process::Command};

#[derive(Serialize)]
struct Edit<'a> {
    #[serde(skip)]
    quote: char,
    markdown_line: usize,
    original_byte_offset: usize,
    recovered_byte_offset: usize,
    pdf_page: usize,
    pdf_extracted_line: usize,
    anchor: &'a str,
    converted_production: &'a str,
    publisher_production: &'a str,
}

fn label(line: &str) -> Option<&str> {
    let line = line.strip_prefix('<')?;
    let (label, suffix) = line.split_once('>')?;
    (!label.is_empty() && !label.contains('<') && suffix.trim_start().starts_with("::="))
        .then_some(label)
}

fn adjacent<'a>(lines: &[&'a str]) -> impl Iterator<Item = (usize, &'a str, &'a str)> {
    lines.windows(2).enumerate().filter_map(|(index, pair)| {
        let previous = pair[0].trim();
        let current = pair[1].trim();
        (label(previous).is_some() && label(current).is_some()).then_some((
            index + 1,
            previous,
            current,
        ))
    })
}

fn fenced(lines: &[&str]) -> Vec<(usize, usize)> {
    let mut marker = None;
    let mut blocks = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let indent = line.bytes().take_while(|byte| *byte == b' ').count();
        if indent > 3 {
            continue;
        }
        let line = &line[indent..];
        let Some(character @ (b'`' | b'~')) = line.bytes().next() else {
            continue;
        };
        let length = line.bytes().take_while(|byte| *byte == character).count();
        if length < 3 {
            continue;
        }
        if let Some((start, open, minimum)) = marker {
            if character == open && length >= minimum && line[length..].trim().is_empty() {
                blocks.push((start, index));
                marker = None;
            }
        } else {
            marker = Some((index + 1, character, length));
        }
    }
    blocks
}

fn opening_quote(damaged: &str, original: &str) -> Option<(usize, char)> {
    if original.len() != damaged.len() + 1 {
        return None;
    }
    let mut matching = original.char_indices().filter(|(index, character)| {
        matches!(character, '\'' | '"')
            && damaged.starts_with(&original[..*index])
            && damaged.ends_with(&original[*index + 1..])
    });
    let (index, quote) = matching.next()?;
    let prefix = original[..index].trim_end();
    if matching.next().is_some() || !(prefix.ends_with("::=") || prefix.ends_with('|')) {
        return None;
    }
    let mut chars = original[index + 1..].char_indices();
    while let Some((offset, character)) = chars.next() {
        if character == '\\' {
            chars.next()?;
        } else if character == quote {
            let suffix = original[index + offset + 2..].trim_start();
            return (suffix.is_empty() || suffix.starts_with('|')).then_some((index, quote));
        }
    }
    None
}

fn recover<'a>(markdown: &'a str, publisher: &'a str) -> (String, Vec<Edit<'a>>) {
    let lines: Vec<_> = markdown.split_inclusive('\n').collect();
    let mut offsets = Vec::with_capacity(lines.len());
    let mut byte_offset = 0;
    for line in &lines {
        offsets.push(byte_offset);
        byte_offset += line.len();
    }
    let mut source_rules = BTreeMap::<_, Vec<_>>::new();
    for (page, text) in publisher.split('\u{c}').enumerate() {
        for (index, previous, current) in adjacent(&text.lines().collect::<Vec<_>>()) {
            source_rules
                .entry((previous, label(current).unwrap()))
                .or_default()
                .push((page + 1, index + 1, current));
        }
    }
    let mut candidates = BTreeMap::<_, Vec<_>>::new();
    for (start, end) in fenced(&lines) {
        for (index, previous, current) in adjacent(&lines[start..end]) {
            candidates
                .entry((previous, label(current).unwrap()))
                .or_default()
                .push((start + index, current));
        }
    }
    let mut edits = Vec::new();
    for (key, candidates) in candidates {
        let ([(index, current)], Some(source)) = (candidates.as_slice(), source_rules.get(&key))
        else {
            continue;
        };
        let [(page, pdf_line, original)] = source.as_slice() else {
            continue;
        };
        if let Some((insertion, quote)) = opening_quote(current, original) {
            let line = lines[*index];
            let byte = offsets[*index] + line.len() - line.trim_start().len() + insertion;
            edits.push(Edit {
                quote,
                markdown_line: *index + 1,
                original_byte_offset: byte,
                recovered_byte_offset: 0,
                pdf_page: *page,
                pdf_extracted_line: *pdf_line,
                anchor: key.0,
                converted_production: current,
                publisher_production: original,
            });
        }
    }
    edits.sort_by_key(|edit| edit.original_byte_offset);
    let mut recovered = String::with_capacity(markdown.len() + edits.len());
    let mut start = 0;
    for (number, edit) in edits.iter_mut().enumerate() {
        let byte = edit.original_byte_offset;
        recovered.push_str(&markdown[start..byte]);
        recovered.push(edit.quote);
        start = byte;
        edit.recovered_byte_offset = byte + number;
    }
    recovered.push_str(&markdown[start..]);
    (recovered, edits)
}

pub fn execute(args: &[String]) -> Result<()> {
    let [markdown, pdf, output, options @ ..] = args else {
        return Err(
            "Usage: recover-bnf MARKDOWN PDF OUTPUT [--source-url URL] [--publisher-text TEXT]"
                .into(),
        );
    };
    let markdown = Path::new(markdown);
    let pdf = Path::new(pdf);
    let mut publisher_text = None;
    let mut publisher_url = None;
    for pair in options.chunks(2) {
        match pair {
            [flag, value] if flag == "--source-url" => publisher_url = Some(value),
            [flag, value] if flag == "--publisher-text" => publisher_text = Some(Path::new(value)),
            _ => return Err(format!("Invalid conversion options: {pair:?}").into()),
        }
    }
    let original = fs::read_to_string(markdown)?;
    let pdf_hash = sha(pdf)?;
    let (publisher, extractor) = if let Some(path) = publisher_text {
        (fs::read_to_string(path)?, "supplied page text")
    } else {
        let output = Command::new("pdftotext")
            .args(["-raw", "-enc", "UTF-8"])
            .arg(pdf)
            .arg("-")
            .output()?;
        if !output.status.success() {
            return Err(format!(
                "pdftotext failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )
            .into());
        }
        (
            String::from_utf8(output.stdout)?,
            "pdftotext -raw -enc UTF-8",
        )
    };
    let (recovered, edits) = recover(&original, &publisher);
    if edits.is_empty() {
        return Err("No uniquely mapped opening quote loss was established.".into());
    }
    let output = output_directory(Path::new(output))?;
    let result = output.join(markdown.file_name().ok_or("Missing source name")?);
    fs::write(&result, recovered)?;
    write(
        &output.join("conversion-provenance.json"),
        &json!({
            "publisher_url": publisher_url, "pdf_sha256": pdf_hash, "markdown_sha256": sha(markdown)?,
            "recovered_sha256": sha(&result)?, "extractor": extractor, "edits": edits,
            "publisher_text_sha256": publisher_text.map(sha).transpose()?,
        }),
    )?;
    Ok(())
}
