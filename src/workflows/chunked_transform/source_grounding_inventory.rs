// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Read-only source-grounded triage. Never changes message identity or published facts.
use super::message_identity::{
    CandidateIdentity, MessageCandidate, classify_candidate, source_window_index,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn exact_span(source: &str, start: usize, quote: &str) -> Option<(usize, usize)> {
    let end = start.checked_add(quote.len())?;
    (source.get(start..end) == Some(quote)).then_some((start, end))
}

/// Advisory row context; never infers a parameter name or message owner.
fn row_context(document: &str, offset: usize) -> Value {
    let Some(line_start) = document
        .get(..offset)
        .map(|prefix| prefix.rfind('\n').map_or(0, |i| i + 1))
    else {
        return Value::Null;
    };
    let line_end = document[offset..]
        .find('\n')
        .map_or(document.len(), |i| offset + i);
    let Some(current) = document.get(line_start..line_end) else {
        return Value::Null;
    };
    let previous = document[..line_start].lines().next_back().unwrap_or("");
    let next = document[line_end..]
        .trim_start_matches('\n')
        .lines()
        .next()
        .unwrap_or("");
    let table_like = current.contains('|');
    json!({
        "line_text": current,
        "previous_line": previous,
        "next_line": next,
        "table_like": table_like,
        "previous_table_like": previous.contains('|'),
        "next_table_like": next.contains('|'),
        "possible_continuation": table_like && previous.contains('|')
            && current.trim_start().starts_with('|')
            && current.trim_start().trim_start_matches('|').split('|').next().is_some_and(|cell| cell.trim().is_empty()),
        "relationship_verified": false,
        "parameter_identity_verified": false
    })
}

/// Evidence-backed context links are observations, never message ownership.
fn source_relations(
    document: &str,
    tree: &super::source_tree::SourceTree,
    lines: &[&str],
    offset: usize,
) -> Value {
    let line = document[..offset].bytes().filter(|&b| b == b'\n').count();
    let mut links = Vec::new();
    let context = tree.context_at_line(line);
    if let Some(context) = &context {
        for &index in &context.section_path {
            let heading = tree.sections[index].heading_line;
            if let Some(source) = lines.get(heading) {
                links.push(json!({
                    "relation": "within_section",
                    "target_line": heading + 1,
                    "source_quote": source,
                    "status": "observed_syntax",
                    "message_ownership_verified": false
                }));
            }
        }
        if let Some(super::source_tree::BlockKind::Table(index)) = context.block
            && let Some(row) = tree.tables[index].rows.iter().find(|row| row.line == line)
            && let Some(source) = lines.get(row.line)
        {
            links.push(json!({
                "relation": "within_table_row",
                "target_line": row.line + 1,
                "source_quote": source,
                "status": "observed_syntax",
                "message_ownership_verified": false
            }));
        }
    }
    // A declaration is a candidate only when the source itself contains it.
    // Nearby prose, another table row, and proposed filenames are not evidence.
    if !context
        .is_some_and(|context| context.block == Some(super::source_tree::BlockKind::FencedCode))
        && let Some(source) = lines.get(line)
        && let Some(token) =
            super::explicit_type_label(source.trim().trim_start_matches('#').trim())
    {
        links.push(json!({
            "relation": "explicit_type_on_evidence_line",
            "target_line": line + 1,
            "source_quote": source,
            "declared_type": token,
            "status": "source_declaration_candidate",
            "message_ownership_verified": false
        }));
    }
    json!({
        "links": links,
        "ownership_decision": "unresolved",
        "reason": "structural proximity or a declaration candidate alone does not prove fact ownership"
    })
}

/// Report evidence positions, not positions of paraphrased statements.
/// A semantic category is a hypothesis and never a destination or ownership claim.
pub(super) fn build_inventory(
    candidates: &[MessageCandidate],
    windows: &[&str],
    starts: &[usize],
    document: &str,
) -> Value {
    let tree = super::source_tree::SourceTree::parse(document);
    let lines: Vec<&str> = document.lines().collect();
    let mut items = Vec::new();
    let mut located = 0usize;
    let mut unlocated = 0usize;
    let mut table_row_occurrences: BTreeMap<usize, usize> = BTreeMap::new();
    for candidate in candidates {
        let unresolved = matches!(classify_candidate(candidate), CandidateIdentity::Unresolved);
        if !unresolved {
            continue;
        }
        let window_id = source_window_index(&candidate.id);
        for fact in &candidate.facts {
            let window = window_id.and_then(|i| windows.get(i).zip(starts.get(i)));
            let evidence = fact.evidence_quote.as_deref().unwrap_or("");
            let anchor = if fact.source_locator_ambiguous || evidence.is_empty() {
                None
            } else {
                window.and_then(|(source, base)| {
                    fact.source_byte_offset.and_then(|offset| {
                        exact_span(source, offset, evidence).and_then(|_| {
                            base.checked_add(offset)
                                .and_then(|absolute| exact_span(document, absolute, evidence))
                        })
                    })
                })
            };
            let (
                location_status,
                source_span,
                source_line,
                section_hint,
                category_hint,
                row_details,
            ) = if let Some((start, end)) = anchor {
                located += 1;
                let line = document[..start].bytes().filter(|b| *b == b'\n').count() + 1;
                if document[..start]
                    .rsplit_once('\n')
                    .is_some_and(|(_, tail)| tail.contains('|'))
                    || document[start..].lines().next().unwrap_or("").contains('|')
                {
                    *table_row_occurrences.entry(line).or_default() += 1;
                }
                let preceding = &document[..start];
                let section = preceding
                    .lines()
                    .rev()
                    .find(|line| line.trim_start().starts_with('#'))
                    .map(|line| line.trim().to_owned());
                let evidence_line = document[start..].lines().next().unwrap_or("");
                let category = if evidence_line.contains('|') {
                    "possible_table_or_parameter"
                } else if evidence_line.trim_start().starts_with("Type:") {
                    "possible_message_declaration"
                } else {
                    "unclassified"
                };
                (
                    "exact_evidence",
                    Some(json!({"start":start,"end":end})),
                    Some(line),
                    section,
                    category,
                    row_context(document, start),
                )
            } else {
                unlocated += 1;
                (
                    "unlocated_or_ambiguous",
                    None,
                    None,
                    None,
                    "unclassified",
                    Value::Null,
                )
            };
            let relationships = source_span
                .as_ref()
                .and_then(|span| span["start"].as_u64())
                .map_or(Value::Null, |start| {
                    source_relations(document, &tree, &lines, start as usize)
                });
            items.push(json!({
                "candidate_id": candidate.id,
                "segment_id": fact.segment_id,
                "statement": fact.statement,
                "evidence_quote": fact.evidence_quote,
                "location_status": location_status,
                "normalized_source_span": source_span,
                "normalized_source_line": source_line,
                "nearest_heading_hint": section_hint,
                "semantic_category_hint": category_hint,
                "source_row_context": row_details,
                "source_relationships": relationships,
                "semantic_category_verified": false,
                "message_ownership_verified": false,
                "source_locator_ambiguous": fact.source_locator_ambiguous
            }));
        }
    }
    json!({
        "version": 1,
        "read_only": true,
        "coordinate_system": "normalized_document_utf8_bytes",
        "located_exact_evidence": located,
        "unlocated_or_ambiguous": unlocated,
        "table_row_summary": {
            "distinct_source_lines": table_row_occurrences.len(),
            "fact_occurrences": table_row_occurrences.values().sum::<usize>(),
            "lines": table_row_occurrences.iter().map(|(line, count)| json!({"line": line, "fact_occurrences": count})).collect::<Vec<_>>()
        },
        "items": items
    })
}

#[cfg(test)]
#[path = "../../../tests/workflows/source_grounding_inventory_test.rs"]
mod tests;
