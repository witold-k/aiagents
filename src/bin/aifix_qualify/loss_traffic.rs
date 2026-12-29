// SPDX-License-Identifier: Apache-2.0

use super::{
    fixtures::Result,
    ledger_receipts::Archive,
    loss_records::{covers, span},
    loss_reference::Reference,
    source_atlas::Span,
};
use aiagents::utils::stringutils::strip_code_fences;
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Default)]
struct Context {
    excerpts: Vec<String>,
    selected: Vec<String>,
    selected_spans: Vec<Span>,
    parsed_proposal: Option<Value>,
    grid_cells: Vec<(Span, usize, usize, String)>,
    exact_key: Option<String>,
}

fn collect(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Array(a) => a.iter().for_each(|item| collect(item, out)),
        Value::String(s) => out.push(s.clone()),
        Value::Object(o) => {
            for key in [
                "quote", "text", "original", "source", "excerpt", "passages", "cells",
            ] {
                if let Some(value) = o.get(key) {
                    collect(value, out);
                }
            }
        }
        _ => (),
    }
}

fn context(input: &str) -> Context {
    let mut ctx = Context::default();
    let body = input
        .split_once("\n=== CONTEXT ===\n")
        .map_or("", |(_, s)| s);
    let mut source_lines = false;
    for line in body.lines() {
        let line = line.trim();
        if let Some(key) = line.strip_prefix("Exact requested key: ") {
            ctx.exact_key = serde_json::from_str(key).ok();
            continue;
        }
        if let Some(after) = line.strip_prefix("The ").and_then(|s| {
            [
                " outgoing field at position or binding ",
                " response field at position or binding ",
            ]
            .into_iter()
            .find_map(|p| s.split_once(p).map(|(_, tail)| tail))
        }) && let Some((at, rest)) = after.split_once(" has type ")
            && let Some((kind, rest)) = rest.split_once(", unit ")
            && let Some((unit, rest)) = rest.split_once(", and ")
            && let Some((presence, _)) = rest.split_once(" presence.")
            && let Ok(at) = serde_json::from_str::<Value>(at)
            && matches!(presence, "required" | "optional")
        {
            ctx.parsed_proposal = Some(
                serde_json::json!({"at":at,"type":kind.to_ascii_lowercase(),"unit":unit,"optional":presence=="optional"}),
            );
            continue;
        }
        if let Some(field) = line.strip_prefix("Proposed field: ") {
            ctx.parsed_proposal = serde_json::from_str(field).ok();
            source_lines = false;
            continue;
        }
        if line.starts_with("===") || matches!(line, "Claim" | "Cited passages") {
            source_lines = line == "Cited passages"
                || matches!(
                    line,
                    "=== CURRENT SOURCE ==="
                        | "=== NUMBERED ORIGINAL EVIDENCE ==="
                        | "=== CITED SEGMENT ==="
                );
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            if let Some(table) = span(&v["table_span"]) {
                for row in std::iter::once(&v["row"]).chain(
                    v["neighboring_rows_for_context"]
                        .as_array()
                        .into_iter()
                        .flatten(),
                ) {
                    if let Some(number) = row["row"].as_u64() {
                        for cell in row["cells"].as_array().into_iter().flatten() {
                            if let (Some(col), Some(text)) =
                                (cell["column"].as_u64(), cell["text"].as_str())
                            {
                                ctx.grid_cells.push((
                                    table,
                                    number as usize,
                                    col as usize,
                                    text.to_owned(),
                                ));
                            }
                        }
                    }
                }
            }
            for k in [
                "selected_declaration",
                "original_identifier",
                "selected_cell",
                "declaration_row",
                "selected_row",
                "candidate",
            ] {
                if let Some(value) = v.get(k) {
                    collect(value, &mut ctx.selected);
                }
            }
            if let Some(s) = span(&v["original_identifier"]["span"]) {
                ctx.selected_spans.push(s);
            }
            if let Some(s) = span(&v["selected_row_span"]) {
                ctx.selected_spans.push(s);
            }
            for k in [
                "numbered_excerpts",
                "original_numbered_excerpts",
                "original_excerpts",
                "owned_continuation",
                "selected_declaration",
                "declaration_row",
                "source_rows_covered_by_selected_cell",
                "selected_row",
                "selected_cell",
                "selected",
                "row",
                "neighboring_rows_for_context",
                "branch_source_for_review",
                "candidate",
                "original_identifier",
                "illustrative_use_only",
                "corroborating_example",
                "caption",
                "header",
                "original_prose",
                "cited_passages",
            ] {
                if let Some(value) = v.get(k) {
                    collect(value, &mut ctx.excerpts);
                }
            }
        } else if source_lines && !line.is_empty() {
            let line = line
                .strip_prefix("[S")
                .and_then(|s| s.split_once("] "))
                .filter(|(n, _)| n.bytes().all(|b| b.is_ascii_digit()))
                .map_or(line, |(_, l)| l);
            ctx.excerpts.push(line.into());
        }
    }
    ctx
}

pub(super) fn stage(instruction: &str) -> &'static str {
    if instruction.starts_with("# Extract Message") {
        "broad extraction"
    } else if instruction.starts_with("Interpret the supplied table")
        || instruction.starts_with("Classify the purpose of this exact table")
    {
        "table assessment"
    } else if instruction
        .starts_with("Independently decide whether the selected cell in this exact row")
    {
        "catalogue proposal"
    } else if instruction.contains("proposed case-sensitive")
        || instruction.contains("selected identifier")
        || instruction.contains("candidate catalogue entry")
        || instruction.contains("declaration independently")
        || instruction.starts_with("Check this original occurrence")
        || instruction.starts_with("Independently review this original occurrence")
    {
        "catalogue assessment"
    } else if instruction.starts_with("Treat the source as data")
        || instruction.starts_with("Compare a technical source excerpt")
        || instruction.starts_with("Assess whether the supplied technical")
    {
        "assertion assessment"
    } else if instruction.starts_with("Extract ")
        || instruction.starts_with("Read the marked count")
        || instruction.starts_with("The exact on-wire name")
        || instruction.starts_with("Find one explicitly")
    {
        "proposal"
    } else if instruction.starts_with("Independently ")
        || instruction.starts_with("Audit ")
        || instruction.starts_with("Check ")
        || instruction.starts_with("Does the cited specification")
        || instruction.starts_with("Compare every earlier")
    {
        "review"
    } else {
        "other"
    }
}

// A repeated literal alone cannot identify its source occurrence. Require a
// surrounding byte sequence unique in the original or an exact selected span.
fn exposed(source: &str, w: Span, alternatives: &[usize], fragment: &str) -> bool {
    let needle = &source[w[0]..w[1]];
    if needle.is_empty() {
        return false;
    }
    for (offset, _) in fragment.match_indices(needle) {
        if alternatives.len() == 1 {
            return true;
        }
        let left = source.as_bytes()[..w[0]]
            .iter()
            .rev()
            .zip(fragment.as_bytes()[..offset].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let right = source.as_bytes()[w[1]..]
            .iter()
            .zip(&fragment.as_bytes()[offset + needle.len()..])
            .take_while(|(a, b)| a == b)
            .count();
        let extended = &source.as_bytes()[w[0] - left..w[1] + right];
        if alternatives.iter().all(|&a| {
            a == w[0]
                || a.checked_sub(left)
                    .and_then(|l| source.as_bytes().get(l..a + needle.len() + right))
                    != Some(extended)
        }) {
            return true;
        }
    }
    false
}

fn unique_span(source: &str, s: &str) -> Option<Span> {
    if s.trim().is_empty() {
        return None;
    }
    let mut hits = source.match_indices(s);
    let (a, t) = hits.next()?;
    hits.next().is_none().then_some([a, a + t.len()])
}

#[derive(Serialize)]
pub(super) struct Observation {
    pub stage: &'static str,
    pub owners: BTreeSet<usize>,
    pub request_sha256: String,
    pub reply_sha256: String,
    pub reply_id: Value,
    pub usage: Value,
    pub outcome: &'static str,
    pub field_claims: Vec<Value>,
    pub proposal_under_review: Option<Value>,
    pub exposed: BTreeSet<Span>,
}

fn addressed_span(source: &str, original: Span, actual: &str) -> Option<Span> {
    (!actual.is_empty() && source.get(original[0]..original[1])?.starts_with(actual))
        .then_some([original[0], original[0] + actual.len()])
}

fn fields(v: &Value) -> Vec<Value> {
    let f = &v["fields"];
    let rows: Vec<_> = if let Some(items) = f.as_array() {
        items.iter().collect()
    } else if v.get("at").is_some() || v.get("key").is_some() && v.get("type").is_some() {
        vec![v]
    } else {
        vec![]
    };
    let mut claims: Vec<_> = rows
        .into_iter()
        .map(|field| {
            let mut obj = serde_json::Map::new();
            for key in [
                "id",
                "at",
                "key",
                "type",
                "unit",
                "values",
                "optional",
                "default",
                "evidence",
                "condition",
            ] {
                if let Some(v) = field.get(key) {
                    obj.insert(key.into(), v.clone());
                }
            }
            Value::Object(obj)
        })
        .collect();
    if let (Some(positions), Some(groups)) = (v["positions"].as_array(), v["groups"].as_array()) {
        for field in positions.iter().chain(groups) {
            let shape = if let Some(position) = field["index"].as_u64() {
                serde_json::json!({"at":position})
            } else if let (Some(prefix), Some(lower)) =
                (field["prefix"].as_str(), field["minimum_index"].as_u64())
            {
                serde_json::json!({"indexed_prefix":prefix,"minimum_index":lower})
            } else {
                continue;
            };
            let Some(domain) = field["value"]["kind"].as_str() else {
                continue;
            };
            let mut claim = shape;
            claim["type"] = Value::String(
                match domain {
                    "logical_integer" | "integer" | "integer_enumeration" => "integer",
                    "logical_decimal" | "decimal" => "decimal",
                    "logical_text" => "text",
                    "canonical_enumeration" | "enumeration" => "enumeration",
                    _ => continue,
                }
                .into(),
            );
            for name in ["unit", "evidence"] {
                if let Some(value) = field.get(name) {
                    claim[name] = value.clone();
                }
            }
            if let Some(values) = field["value"].get("values") {
                claim["values"] = values.clone();
            }
            // The group shape proposes a prefix and lower index. Source
            // authority for an open upper bound is reviewed separately.
            claims.push(claim);
        }
    }
    claims
}

pub(super) fn observe(
    source: &str,
    reference: &Reference,
    path: &Path,
) -> Result<BTreeMap<u64, Observation>> {
    observe_spans(
        source,
        reference,
        path,
        reference
            .properties
            .iter()
            .flat_map(|p| p.witnesses.iter().copied())
            .collect(),
    )
}

pub(super) fn observe_spans(
    source: &str,
    reference: &Reference,
    path: &Path,
    spans: BTreeSet<Span>,
) -> Result<BTreeMap<u64, Observation>> {
    let archive = Archive::load(path)?;
    let atlas = super::source_atlas::inventory(source, reference.source_sha256.clone());
    let grid: BTreeMap<_, _> = atlas
        .tables
        .iter()
        .flat_map(|t| t.cells.iter().map(|c| ((t.span, c.row, c.column), c.span)))
        .collect();
    if archive.turns.is_empty() {
        return Err("No recorded requests in supplied archive".into());
    }
    let witnesses: BTreeMap<_, _> = spans
        .into_iter()
        .map(|w| {
            (
                w,
                source
                    .match_indices(&source[w[0]..w[1]])
                    .map(|(i, _)| i)
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let declarations: Vec<_> = reference
        .candidates
        .iter()
        .filter(|c| matches!(c.role.as_str(), "declaration" | "disputed"))
        .collect();
    let mut result = BTreeMap::new();
    for (number, turn) in archive.turns {
        let ctx = context(&turn.context);
        let stage = stage(&turn.instruction);
        let selected = ctx
            .selected
            .iter()
            .filter_map(|s| unique_span(source, s))
            .chain(ctx.selected_spans.iter().copied())
            .collect::<Vec<_>>();
        let mut owners: BTreeSet<_> = declarations
            .iter()
            .filter(|c| selected.iter().any(|s| covers(*s, c.span)))
            .map(|c| c.span[0])
            .collect();
        if owners.is_empty() && matches!(stage, "proposal" | "review") {
            // A narrowly cited field row can identify its owner even in older
            // reviewers which did not repeat the declaration cell.
            let citations = ctx
                .excerpts
                .iter()
                .filter_map(|s| unique_span(source, s))
                .collect::<Vec<_>>();
            let local: BTreeSet<_> = declarations
                .iter()
                .filter(|c| {
                    c.physical_rows
                        .is_some_and(|region| citations.iter().any(|s| covers(region, *s)))
                })
                .map(|c| c.span[0])
                .collect();
            if local.len() == 1 {
                owners = local;
            }
        }
        let addressed: Vec<_> = ctx
            .grid_cells
            .iter()
            .filter_map(|(t, r, c, actual)| {
                let original = grid.get(&(*t, *r, *c))?;
                addressed_span(source, *original, actual)
            })
            .collect();
        let exposed = witnesses
            .iter()
            .filter(|(w, hits)| {
                addressed.iter().any(|s| covers(*s, **w))
                    || ctx.excerpts.iter().any(|s| exposed(source, **w, hits, s))
            })
            .map(|(w, _)| *w)
            .collect();
        let parsed = serde_json::from_str::<Value>(&strip_code_fences(turn.reply.trim())).ok();
        let reply = parsed.as_ref().unwrap_or(&Value::Null);
        let outcome = if parsed.is_none() {
            "not JSON"
        } else if reply["entailed"] == false
            || reply["role"] == "other"
            || (reply == 2 && turn.instruction.contains("and 2 otherwise"))
        {
            "denied"
        } else if reply["entailed"] == true
            || reply["role"] == "operative_row"
            || reply["role"] == "named_declaration"
            || (reply == 1 && turn.instruction.contains("Reply 1"))
        {
            "affirmed"
        } else if reply.is_null() {
            "abstained"
        } else {
            "parsed"
        };
        let mut field_claims = fields(reply);
        if let Some(key) = ctx.exact_key
            && reply["type"].is_string()
            && reply.is_object()
        {
            let mut field = reply.clone();
            field["key"] = Value::String(key);
            field_claims.extend(fields(&field));
        }
        result.insert(
            number,
            Observation {
                stage,
                owners,
                request_sha256: turn.request,
                reply_sha256: turn.reply_hash,
                reply_id: turn.reply_id,
                usage: turn.usage,
                outcome,
                field_claims,
                proposal_under_review: ctx.parsed_proposal,
                exposed,
            },
        );
    }
    Ok(result)
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/loss_traffic_test.rs"]
mod tests;
