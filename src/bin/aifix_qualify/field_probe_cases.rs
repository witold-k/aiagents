// SPDX-License-Identifier: Apache-2.0

//! Freeze blind, single-property questions on the source-resolved fields.
//! Expected values and original witnesses are consumed only by the grader.

use super::{
    fixtures::{Result, read, sha, write},
    loss_records::covers,
    loss_reference::{Property, Reference},
    metrics::{text, values},
    source_atlas::inventory,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::{fs, path::Path};

fn dimension(property: &str) -> Option<(&'static str, usize)> {
    match property {
        "unit" => Some((
            "What unit is explicitly assigned to this field's own value? Return its original unit wording.",
            0,
        )),
        "type" => Some((
            "What logical type is explicitly specified for this field? Use integer, decimal, text, or enumeration.",
            1,
        )),
        "range" => Some((
            "Give the documented inclusive integer interval as lower..upper. Abstain if either bound or inclusivity is unclear.",
            2,
        )),
        "binding" => Some((
            "Does this exact field binding belong to the defined payload in this scope? Answer present if established.",
            3,
        )),
        "presence" => Some((
            "What does the source establish about presence? Answer required or optional only if the cited statement is unconditional in this scope.",
            4,
        )),
        "choices" => Some((
            "List the complete set of explicitly permitted wire literals, comma-separated in printed order, without spaces.",
            5,
        )),
        _ => None,
    }
}

fn question(p: &Property, description: &str) -> String {
    let subject = &p.subject;
    let binding = if let Some(position) = subject.binding.strip_prefix('#') {
        format!("zero-based position {position} in the wire field list")
    } else if let Some(prefix) = subject.binding.strip_suffix('*') {
        format!("the indexed key family with literal prefix {prefix:?}")
    } else {
        format!("the exact wire key {:?}", subject.binding)
    };
    let scope = if subject.branch == "-" {
        String::new()
    } else {
        format!(" in the {:?} form", subject.branch)
    };
    format!(
        "Consider selector {:?} ({}){scope}, specifically {binding}. {description} Abstain if the original specification does not support the answer for this exact owner, binding and circumstance.",
        subject.owner, p.direction
    )
}

fn make_cases(
    source: &str,
    reference: &Reference,
    selected: BTreeSet<usize>,
) -> Result<Vec<Value>> {
    let atlas = inventory(source, reference.source_sha256.clone());
    let mut cases = Vec::new();
    for index in selected {
        let p = reference
            .properties
            .get(index)
            .ok_or("Unknown requested property index")?;
        let (prompt, _) = dimension(&p.subject.property).ok_or("Unsupported probe dimension")?;
        let declaration = p.declaration.ok_or("Missing source field declaration")?;
        let owner = reference
            .candidates
            .iter()
            .find(|c| c.span == declaration && c.token == p.subject.owner)
            .ok_or("Field declaration not in independent inventory")?;
        let authored = owner.physical_rows.unwrap_or(declaration);
        let mut excerpts = vec![authored];
        // Include neighboring definitions naturally when the original
        // physical row spans them. For long bodies, preserve the declared
        // row where possible and fall back to complete individual cells.
        if authored[1] - authored[0] > 4200 {
            excerpts = vec![declaration];
            excerpts.extend(
                atlas
                    .tables
                    .iter()
                    .flat_map(|t| &t.cells)
                    .filter(|c| {
                        covers(authored, c.span)
                            && c.span[1] - c.span[0] <= 700
                            && p.witnesses.iter().any(|w| covers(c.span, *w))
                    })
                    .map(|c| c.span),
            );
        }
        let decisive = p
            .witnesses
            .iter()
            .find_map(|s| {
                let quote = source.get(s[0]..s[1])?;
                (!quote.trim().is_empty() && quote.len() <= 512).then_some((*s, quote))
            })
            .ok_or("Missing bounded original witness")?;
        let (span, quote) = decisive;
        let number = excerpts
            .iter()
            .position(|&s| {
                covers(s, span)
                    && source
                        .get(s[0]..s[1])
                        .is_some_and(|text| text.find(quote) == text.rfind(quote))
            })
            .unwrap_or_else(|| {
                excerpts.push(span);
                excerpts.len() - 1
            });
        cases.push(
            json!({"id":format!("property-{index}"),"question":question(p,prompt),
            "excerpts":excerpts,"expected":p.subject.expected,
            "witness":{"excerpt":number+1,"contains":quote}}),
        );
    }
    Ok(cases)
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [source, reference, output, mode @ ..] = args else {
        return Err(
            "Usage: field-probe-cases SOURCE REFERENCE OUTPUT [--denials FIELD_DENIAL_LEDGER]"
                .into(),
        );
    };
    let source_path = Path::new(source);
    let digest = sha(source_path)?;
    let source = fs::read_to_string(source_path)?;
    let reference: Reference = serde_json::from_value(read(Path::new(reference))?)?;
    if digest != reference.source_sha256 {
        return Err("Field probe source differs from the reference".into());
    }
    let mut excluded = 0;
    let selected = match mode {
        [] => {
            let mut fields = BTreeMap::<_, (usize, usize)>::new();
            for (index, p) in reference.properties.iter().enumerate() {
                let subject = &p.subject;
                if subject.owner == "shared" || subject.binding == "@" || p.declaration.is_none() {
                    continue;
                }
                let Some((_, rank)) = dimension(&subject.property) else {
                    continue;
                };
                fields
                    .entry((
                        &subject.owner,
                        &subject.branch,
                        &subject.binding,
                        p.declaration,
                    ))
                    .and_modify(|previous| {
                        if rank < previous.0 {
                            *previous = (rank, index);
                        }
                    })
                    .or_insert((rank, index));
            }
            fields.into_values().map(|(_, i)| i).collect()
        }
        [flag, file] if flag == "--denials" => values(&read(Path::new(file))?["cases"])
            .filter_map(|row| row["property"].as_u64().map(|n| n as usize))
            .filter(|&i| {
                reference.properties.get(i).is_some_and(|p| {
                    let allowed =
                        dimension(&p.subject.property).is_some() && p.declaration.is_some();
                    excluded += usize::from(!allowed);
                    allowed
                })
            })
            .collect(),
        _ => return Err("Expected --denials FIELD_DENIAL_LEDGER".into()),
    };
    let cases = make_cases(&source, &reference, selected)?;
    if cases.is_empty() || cases.iter().any(|v| text(&v["question"]).is_err()) {
        return Err("Missing independently witnessed questions".into());
    }
    println!(
        "{} binding-specific cases, {excluded} outside bounded probe dimensions",
        cases.len()
    );
    write(
        Path::new(output),
        &json!({"source_sha256":digest,"cases":cases}),
    )
}
