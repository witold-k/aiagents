// SPDX-License-Identifier: Apache-2.0

//! Execute independently inventoried example frames against standalone,
//! verified receive APIs. Preserve incomplete input and contradictions.
use super::{
    field_history::master_folder,
    fixtures::{Result, output_directory, read, run, write},
    loss_records::Records,
    loss_reference::Reference,
    metrics::{load_master, sha_bytes, text},
    source_atlas::{Atlas, Span, inventory},
};
use serde_json::json;
use std::{collections::BTreeMap, fs, path::Path, process::Command};

fn content(raw: &str, bold: bool) -> &str {
    let source = if bold {
        raw.strip_suffix("**").unwrap_or(raw)
    } else {
        raw
    };
    source.split_once('#').map_or(source, |(s, _)| s).trim_end()
}

fn decimal(token: &str) -> Option<(bool, &str, &str)> {
    let unsigned = token.strip_prefix('-').unwrap_or(token);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    if whole.is_empty()
        || unsigned.ends_with('.')
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let whole = whole.trim_start_matches('0');
    let fraction = fraction.trim_end_matches('0');
    Some((
        token.starts_with('-') && (!whole.is_empty() || !fraction.is_empty()),
        whole,
        fraction,
    ))
}

struct Example {
    token: String,
    span: Span,
    context: Span,
    disposition: &'static str,
    layout: String,
}

fn reviewed(source: &str, guide: &str) -> Result<Vec<Example>> {
    let mut frames = BTreeMap::new();
    for line in guide
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let columns: Vec<_> = line.split('|').collect();
        let [range, token, layout, status] = columns.as_slice() else {
            return Err("Expected original range, selector, layout and disposition".into());
        };
        let (start, end) = range.split_once("..").ok_or("Missing source range")?;
        let span = [start.parse()?, end.parse()?];
        let body = source
            .get(span[0]..span[1])
            .ok_or("Invalid example byte range")?;
        let disposition = match *status {
            "complete" => "complete",
            "joined tokens" => "source tokens run together",
            "placeholder" => "source placeholder",
            "wrapped" => "physical lines require interpretation",
            _ => return Err(format!("Unknown example disposition {status}").into()),
        };
        let token_character = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '=');
        let clipped = source[..span[0]]
            .chars()
            .next_back()
            .is_some_and(token_character)
            || source[span[1]..]
                .chars()
                .next()
                .is_some_and(token_character);
        if token.is_empty()
            || layout.is_empty()
            || !body.starts_with(token)
            || (disposition == "complete"
                && (clipped
                    || body.lines().count() != 1
                    || body.split_whitespace().next() != Some(*token)))
        {
            return Err(format!("Invalid selector or frame at {range}").into());
        }
        let example = Example {
            token: token.to_string(),
            span,
            context: span,
            disposition,
            layout: layout.to_string(),
        };
        if frames.insert(span[0], example).is_some() {
            return Err(format!("Duplicate example occurrence at {start}").into());
        }
    }
    Ok(frames.into_values().collect())
}

fn original_lines(source: &str, atlas: &Atlas, reference: &Reference) -> Result<Vec<Example>> {
    reference
        .candidates
        .iter()
        .filter(|c| c.role == "worked frame")
        .map(|frame| {
            let start = frame.span[0];
            let (index, passage) = atlas
                .passages
                .iter()
                .enumerate()
                .find(|(_, p)| p.span[0] <= start && frame.span[1] <= p.span[1])
                .ok_or("Example outside source passage")?;
            let body = content(
                &source[start..passage.span[1]],
                source[passage.span[0]..start].starts_with("**"),
            );
            if body.split_whitespace().next() != Some(&frame.token) {
                return Err("Selector differs from original occurrence".into());
            }
            let mut example = Example {
                token: frame.token.clone(),
                span: [start, start + body.len()],
                context: passage.span,
                disposition: "complete",
                layout: String::new(),
            };
            if passage.role == "literal_line" {
                for next in &atlas.passages[index + 1..] {
                    let raw = &source[next.span[0]..next.span[1]];
                    let assignment = raw
                        .split_whitespace()
                        .next()
                        .and_then(|token| token.split_once('='))
                        .is_some_and(|(key, _)| {
                            !key.is_empty() && key.chars().all(|c| c.is_alphanumeric() || c == '_')
                        });
                    if next.role != "literal_line"
                        || !assignment
                        || !matches!(&source[example.context[1]..next.span[0]], "\n" | "\r\n")
                    {
                        break;
                    }
                    example.context[1] = next.span[1];
                    example.span[1] = next.span[0] + content(raw, false).len();
                    example.disposition = "physical lines require interpretation";
                    example.layout = "fenced continuation".into();
                }
            }
            Ok(example)
        })
        .collect()
}

fn equivalent(reference: &Reference, owner: &str, input: &str, canonical: &str) -> bool {
    let original: Vec<_> = input.split_whitespace().collect();
    let rendered: Vec<_> = canonical.split_whitespace().collect();
    if original.len() != rendered.len() || original.first() != rendered.first() {
        return false;
    }
    original
        .iter()
        .zip(rendered)
        .skip(1)
        .enumerate()
        .all(|(at, (old, new))| {
            if *old == new {
                return true;
            }
            let (binding, a, b) = match (old.split_once('='), new.split_once('=')) {
                (None, None) => (format!("#{at}"), *old, new),
                (Some((k, a)), Some((l, b))) if k == l => (k.to_owned(), a, b),
                _ => return false,
            };
            let numeric = reference.properties.iter().any(|p| {
                let f = &p.subject;
                let name = &f.binding;
                let family = name
                    .strip_suffix('*')
                    .and_then(|prefix| binding.strip_prefix(prefix))
                    .is_some_and(|tail| {
                        !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit())
                    });
                f.owner == owner
                    && f.branch == "-"
                    && f.property == "type"
                    && matches!(f.expected.as_str(), "integer" | "decimal")
                    && (name == &binding || family)
            });
            numeric && decimal(a).is_some_and(|v| Some(v) == decimal(b))
        })
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let (reference, document, output, guide) = match args {
        [r, d, o] => (r, d, o, None),
        [r, d, o, flag, g] if flag == "--catalogue" => (r, d, o, Some(g)),
        _ => {
            return Err(
                "Usage: loss-examples REFERENCE DOCUMENT OUTPUT [--catalogue GUIDE]".into(),
            );
        }
    };
    let reference: Reference = serde_json::from_value(read(Path::new(reference))?)?;
    let document = Path::new(document);
    let output = output_directory(Path::new(output))?;
    let master = load_master(&master_folder(document)?)?;
    if sha_bytes(master.source.as_bytes())? != reference.source_sha256 {
        return Err("Original source mismatch".into());
    }
    let atlas = inventory(&master.source, reference.source_sha256.clone());
    let generated = document.join("generated").canonicalize()?;
    let report = read(&generated.join("manifest.json"))?;
    let typed = Records::new(&master.ir, &master.source);
    let mut modules = BTreeMap::new();
    let mut cases = Vec::new();
    let mut results = BTreeMap::new();
    let frames = if let Some(guide) = guide {
        reviewed(&master.source, &fs::read_to_string(guide)?)?
    } else {
        original_lines(&master.source, &atlas, &reference)?
    };
    for frame in frames {
        let start = frame.span[0];
        let body = &master.source[start..frame.span[1]];
        let mut row = json!({"name":frame.token,"source":frame.span,"raw_line":frame.context,"fields":body.split_whitespace().count().saturating_sub(1),"source_body_sha256":sha_bytes(body.as_bytes())?});
        if !frame.layout.is_empty() {
            row["layout"] = json!(frame.layout);
        }
        if frame.disposition != "complete" {
            row["result"] = json!(frame.disposition);
            row["fields"] = serde_json::Value::Null;
            results.insert(start, row);
            continue;
        }
        let owners: Vec<_> = reference
            .candidates
            .iter()
            .filter(|c| {
                matches!(c.role.as_str(), "declaration" | "disputed") && c.token == frame.token
            })
            .flat_map(|c| typed.owners(c.span, &c.token))
            .collect();
        if let [owner] = owners.as_slice() {
            row["joined"] = json!(owner);
            let artifact = &report["messages"][owner]["scopes"]["text_frame_codec"]["artifact"];
            if !artifact.is_null() {
                let path = generated.join(text(&artifact["file"])?).canonicalize()?;
                if !path.starts_with(&generated) {
                    return Err("Module outside generated package".into());
                }
                let name = format!("m{}", modules.len());
                let name = modules.entry(path).or_insert(name);
                let wire = json!(format!("{body}\n"));
                cases.push(format!(r#"{{
    let input={wire};
    match {name}::Message::parse(input.as_bytes()) {{
        Err(_) => println!("{start} parse rejected"),
        Ok(received) => match received.canonical_wire() {{
            None => println!("{start} received without complete sender frame"),
            Some(canonical) if canonical.split_whitespace().eq(input.split_whitespace()) => println!("{start} canonical tokens equal"),
            Some(canonical) => {{
                let hex = canonical.as_bytes().iter().map(|byte| format!("{{byte:02x}}")).collect::<String>();
                println!("{start} hex {{hex}}");
            }}
        }}
    }}
}}"#));
                row["result"] = json!("scheduled");
            } else {
                row["result"] = json!("no verified text frame codec");
            }
        } else {
            row["result"] = json!("source-joined owner absent or ambiguous");
        }
        results.insert(start, row);
    }
    if !cases.is_empty() {
        let mut src = String::new();
        for (path, name) in modules {
            src += &format!(
                "#[allow(dead_code)]\n#[path={}] mod {name};\n",
                serde_json::to_string(&path)?
            );
        }
        src += "fn main(){\n";
        src += &cases.join("\n");
        src += "\n}\n";
        let harness = output.join("examples.rs");
        let binary = output.join("examples");
        fs::write(&harness, src)?;
        if run(
            Command::new("rustc")
                .arg("--edition=2024")
                .arg(&harness)
                .arg("-o")
                .arg(&binary),
            &output.join("build.log"),
        )? != 0
        {
            return Err("Standalone example harness failed to build".into());
        }
        let run = Command::new(binary).output()?;
        if !run.status.success() {
            return Err("Standalone example harness failed".into());
        }
        let stdout = String::from_utf8(run.stdout)?;
        for line in stdout.lines() {
            let (n, value) = line.split_once(' ').ok_or("Invalid example result")?;
            let row = results
                .get_mut(&n.parse::<usize>()?)
                .ok_or("Unknown example")?;
            if row["result"] != "scheduled" {
                return Err("Unexpected example result".into());
            }
            if let Some(hex) = value.strip_prefix("hex ") {
                if hex.len() % 2 != 0 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err("Invalid canonical output encoding".into());
                }
                let bytes = (0..hex.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                let canonical = String::from_utf8(bytes)?;
                let start = row["source"][0].as_u64().ok_or("Missing example start")? as usize;
                let end = row["source"][1].as_u64().ok_or("Missing example end")? as usize;
                let same = equivalent(
                    &reference,
                    text(&row["name"])?,
                    &master.source[start..end],
                    &canonical,
                );
                row["canonical_sha256"] = json!(sha_bytes(canonical.trim_end().as_bytes())?);
                row["result"] = json!(if same {
                    "source numeric values equal after formatting"
                } else {
                    "canonical tokens changed"
                });
            } else {
                row["result"] = json!(value);
            }
        }
    }
    let mut counts = BTreeMap::new();
    for row in results.values() {
        let value = text(&row["result"])?;
        if value == "scheduled" {
            return Err("Missing execution result".into());
        }
        *counts.entry(value).or_insert(0) += 1;
    }
    write(
        &output.join("results.json"),
        &json!({"source_sha256":reference.source_sha256,"counts":counts,"examples":results}),
    )
}
#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/loss_examples_test.rs"]
mod tests;
