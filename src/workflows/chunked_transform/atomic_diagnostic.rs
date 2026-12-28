// SPDX-License-Identifier: Apache-2.0

//! Experimental packetization and staging of independent assertions. The
//! separate omission handoff validates a typed record before publication.

use super::{
    ASSERTION_EXCHANGE, assertion_staging, evidence_segments, logical_rows,
    semantic_evidence::Citation,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json, value::RawValue};
use simplelexer::tablelexer::{DocumentAnalysis, DocumentChunk};
use std::collections::BTreeSet;
use std::ops::Range;

pub mod structural_binding;
pub mod two_stage;

pub use super::semantic_ir::atomic_omission::OmissionReview;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Lines,
    Rows,
    Blocks,
}

#[derive(Debug, Serialize)]
pub struct Region {
    pub source: Range<usize>,
    /// Original structural context outside the region. These spans aren't citable.
    pub context: Vec<Range<usize>>,
}

#[derive(Debug, Serialize)]
pub struct Plan {
    pub regions: Vec<Region>,
    pub logical_rows: Vec<Range<usize>>,
    pub headings: Vec<Range<usize>>,
    pub cells: Vec<Range<usize>>,
    pub fences: Vec<Range<usize>>,
    pub prose_paragraphs: Vec<Range<usize>>,
}

#[derive(Debug)]
pub struct CitationBridge {
    first: String,
    last: String,
    split: usize,
    pub span: Range<usize>,
}

/// A citation can cross one fragment boundary inside one original prose line
/// or one original table cell. The ordinary fragments and their IDs stay put.
pub fn citation_bridges(source: &str, plan: &Plan, region: &Region) -> Vec<CitationBridge> {
    let segments = evidence_segments(&source[region.source.clone()]);
    segments
        .windows(2)
        .filter_map(|pair| {
            let [first, last] = pair else { return None };
            let start = region.source.start + first.byte_offset;
            let split = region.source.start + last.byte_offset;
            let end = split + last.text.len();
            if first.line_index != last.line_index || start + first.text.len() != split {
                return None;
            }
            let containing_cell = plan
                .cells
                .iter()
                .filter(|cell| cell.start < split && split < cell.end)
                .min_by_key(|cell| cell.len());
            let span = match containing_cell {
                Some(cell) => start.max(cell.start)..end.min(cell.end),
                None if plan
                    .logical_rows
                    .iter()
                    .any(|row| row.start <= split && split <= row.end) =>
                {
                    return None;
                }
                None => start..end,
            };
            Some(CitationBridge {
                first: first.id.clone(),
                last: last.id.clone(),
                split,
                span,
            })
        })
        .collect()
}

fn prose_paragraphs(analysis: &DocumentAnalysis<'_>) -> Vec<Range<usize>> {
    let mut paragraphs = Vec::new();
    for block in &analysis.blocks {
        let DocumentChunk::Text { text, span } = block else {
            continue;
        };
        let mut at = span.start;
        let mut start = None;
        for line in text.split_inclusive('\n') {
            let end = at + line.len();
            let structural_break = analysis
                .headings
                .iter()
                .any(|heading| at <= heading.span.start && heading.span.start < end)
                || analysis
                    .fences
                    .iter()
                    .any(|fence| fence.start < end && at < fence.end);
            if line.trim().is_empty() || structural_break {
                if let Some(from) = start.take() {
                    paragraphs.push(from..at);
                }
            } else {
                start.get_or_insert(at);
            }
            at = end;
        }
        if let Some(from) = start {
            paragraphs.push(from..at);
        }
    }
    paragraphs
}

pub fn plan(source: &str, budget: usize, layout: Layout) -> Result<Plan, &'static str> {
    if budget < 4 {
        return Err("A source region budget must be at least four bytes");
    }
    let analysis = DocumentAnalysis::parse(source);
    let tables = logical_rows::reconstruct(&analysis);
    let mut protect = Vec::new();
    let mut logical_row_spans = Vec::new();
    let mut cells = Vec::new();
    let mut cuts = BTreeSet::new();
    let mut at = 0;
    for line in source.split_inclusive('\n') {
        at += line.len();
        cuts.insert(at);
    }

    for table in &tables {
        for row in &table.rows {
            let from = row.source_rows.first().unwrap().source.span.start;
            let to = row.source_rows.last().unwrap().source.span.end;
            logical_row_spans.push(from..to);
            if layout != Layout::Lines {
                cuts.extend([from, to]);
                if to - from <= budget {
                    protect.push(from..to);
                }
            }
            for cell in row.source_rows.iter().flat_map(|row| &row.cells) {
                let span = cell.source.span.clone();
                if layout != Layout::Lines {
                    cuts.extend([span.start, span.end]);
                }
                cells.push(span);
            }
        }
    }

    let headings: Vec<_> = analysis
        .headings
        .iter()
        .map(|heading| heading.span.start..heading.span.end)
        .collect();
    let fences: Vec<_> = analysis
        .fences
        .iter()
        .map(|span| span.start..span.end)
        .collect();
    let prose = prose_paragraphs(&analysis);
    if layout != Layout::Lines {
        let preserved_prose = prose.iter().filter(|_| layout == Layout::Blocks);
        for span in headings.iter().chain(&fences).chain(preserved_prose) {
            cuts.extend([span.start, span.end]);
            if span.len() <= budget {
                protect.push(span.clone());
            }
        }
        // Remove interior cuts, including the cell boundaries of short logical rows.
        // Nested lexical objects don't grant ownership to the containing row.
        cuts.retain(|cut| {
            !protect
                .iter()
                .any(|span| span.start < *cut && *cut < span.end)
        });
    }

    let mut regions = Vec::new();
    let mut start = 0;
    while start < source.len() {
        let upper = start.saturating_add(budget).min(source.len());
        let next = cuts
            .range((
                std::ops::Bound::Excluded(start),
                std::ops::Bound::Included(upper),
            ))
            .next_back()
            .copied()
            .unwrap_or_else(|| source.floor_char_boundary(upper));
        let span = start..next;
        let mut context: Vec<_> = analysis
            .heading_path_at(start)
            .into_iter()
            .rev()
            .take(3)
            .map(|id| headings[id].clone())
            .collect();
        if let Some(table) = tables
            .iter()
            .filter(|table| table.source_span.start <= start && start < table.source_span.end)
            .min_by_key(|table| table.source_span.len())
            && let Some(row) = table.rows.first().and_then(|row| row.source_rows.first())
        {
            context.push(row.source.span.clone());
        }
        let mut remaining = 768;
        context.retain(|hint| {
            if hint.end <= start && hint.len() <= remaining {
                remaining -= hint.len();
                true
            } else {
                false
            }
        });
        context.sort_unstable_by_key(|hint| hint.start);
        regions.push(Region {
            source: span,
            context,
        });
        start = next;
    }

    Ok(Plan {
        regions,
        logical_rows: logical_row_spans,
        headings,
        cells,
        fences,
        prose_paragraphs: prose,
    })
}

/// Use the ordinary assertion fields inside an experimental envelope. Claim
/// coordinates, condition and value are evaluation metadata, not typed IR.
const CONTRACT: &str = r#"Discover current named declarations and independent propositions from SOURCE, including prose, table continuations, negative rules and unresolved subjects. Consider examples and historical statements separately from operative rules. Do not use any list of known entities or assume that a nearby name is an owner. A fragment number is a citation, never a field index.

Return a JSON object with a facts array. Each entry has "assertion" (the normal assertion object described below), "evidence" (an array of {"fragment":0,"quote":"exact original substring","role":"operative"}), and optional "property", "value", "condition", "direction", and "modality" describing the proposed proposition. Property is a short field and attribute label. Use null or omit any unresolved detail. Evidence numbers are the explicitly displayed zero-based fragments. Include evidence from the assertion's segment, and keep disconnected evidence separate. CONTEXT is for interpretation and may not be cited. The SOURCE may contain examples, reference names, or contested spellings. Do not supply a declaration for an occurrence unless its source explicitly introduces one.

Within "assertion", use the following schema. The facts envelope described here applies to the wrapped assertion objects:
"#;

pub fn request(source: &str, region: &Region, model: &str, seed: u64, output_tokens: u32) -> Value {
    let source_block = evidence_segments(&source[region.source.clone()]);
    let fragments: Vec<_> = source_block
        .iter()
        .enumerate()
        .map(|(index, segment)| {
            json!({
                "fragment":index, "segment_id":segment.id,
                "start_byte":region.source.start+segment.byte_offset, "text":segment.text,
            })
        })
        .collect();
    let context: Vec<_> = region
        .context
        .iter()
        .map(|hint| &source[hint.clone()])
        .collect();
    json!({
        "model":model, "temperature":0, "seed":seed, "max_tokens":output_tokens,
        "messages":[
            {"role":"system", "content":format!("{CONTRACT}{ASSERTION_EXCHANGE}")},
            {"role":"user", "content": json!({"READ_ONLY_CONTEXT":context, "SOURCE":fragments}).to_string()}
        ]
    })
}

const FLAT_CONTRACT: &str = r#"Read SOURCE and return one JSON object with a facts array. Each flat entry expresses one current technical proposition. Use a short statement, a short property label such as field.unit or field.presence, and one normalized value as a string. Use null for an unknown value. Copy the actual segment_id (such as S1) and a verbatim quote from that segment. Keep conditions, direction and modality in separate fields when the source establishes them. A quote must support the statement, including any material restriction.

Use scope document for a shared rule and entity for an identified subject. Use unspecified when uncertain. For an entity, give its exact case-sensitive name and the segment_id containing its declaration in owners. Give declaration only when the primary segment actually introduces a current named entity. Cite supporting quotes in support when a second source fragment is needed. Treat READ_ONLY_CONTEXT as background and cite only SOURCE. Skip historical names, reserved entries, examples and incidental references as current declarations. Preserve uncertainty and never infer an owner from proximity."#;

const OWNER_INSTRUCTION: &str = "Set owner for every entry. For a property of a named entity, set scope to entity and give the exact case-sensitive name and segment_id of its declaration. For a rule shared across the document, set scope to document and owner to null. Use unspecified and a null owner when attachment is uncertain.";
const OWNER_GUIDANCE: &str = "Decide the rule's subject before writing its entry. A rule governing one command, record, message or its field has entity scope. Give its exact case-sensitive printed name and cite the segment_id of its source declaration. When the rule governs an individual subject but the declaration is absent or ambiguous, use unspecified with a null owner. Reserve document with a null owner for a rule that applies across the document's subjects.";

/// Keep the archived request body reproducible. The flat contract changes only
/// the response instructions and adds a matching decoding schema.
pub fn flat_request(
    source: &str,
    region: &Region,
    model: &str,
    seed: u64,
    output_tokens: u32,
) -> Value {
    flat_body(source, region, model, seed, output_tokens, false)
}

pub fn explicit_owner_request(
    source: &str,
    region: &Region,
    model: &str,
    seed: u64,
    output_tokens: u32,
) -> Value {
    flat_body(source, region, model, seed, output_tokens, true)
}

pub fn owner_guidance_request(
    source: &str,
    region: &Region,
    model: &str,
    seed: u64,
    output_tokens: u32,
) -> Value {
    let mut body = explicit_owner_request(source, region, model, seed, output_tokens);
    let prompt = body["messages"][0]["content"].as_str().unwrap();
    body["messages"][0]["content"] = json!(prompt.replace(OWNER_INSTRUCTION, OWNER_GUIDANCE));
    body
}

pub fn adjacent_citation_request(
    source: &str,
    region: &Region,
    model: &str,
    seed: u64,
    output_tokens: u32,
) -> Value {
    let mut body = explicit_owner_request(source, region, model, seed, output_tokens);
    let prompt = body["messages"][0]["content"].as_str().unwrap_or_default();
    body["messages"][0]["content"] = json!(format!(
        "{prompt}\nA quote may cross one boundary between consecutive source fragments of one original line or one table cell. In that case set end_segment_id to the second fragment ID and copy the contiguous original quote without adding any text. Use separate supporting quotes across different lines or cells."
    ));
    body["response_format"]["json_schema"]["schema"]["properties"]["facts"]["items"]["properties"]
        ["end_segment_id"] = json!({"type":"string"});
    body
}

fn flat_body(
    source: &str,
    region: &Region,
    model: &str,
    seed: u64,
    output_tokens: u32,
    explicit_owner: bool,
) -> Value {
    let mut body = request(source, region, model, seed, output_tokens);
    body["messages"][0]["content"] = json!(FLAT_CONTRACT);
    let string = json!({"type":"string"});
    let nullable = json!({"type":["string","null"]});
    let locator = json!({"type":"object","additionalProperties":false,
        "required":["name","segment_id"],"properties":{"name":string,"segment_id":string}});
    let declaration = json!({"type":"object","additionalProperties":false,
        "required":["name","category"],"properties":{"name":string,"category":string}});
    let support = json!({"type":"object","additionalProperties":false,
        "required":["segment_id","quote"],"properties":{"segment_id":string,"quote":string}});
    let mut required = vec![
        "segment_id",
        "quote",
        "statement",
        "scope",
        "property",
        "value",
    ];
    let mut properties = json!({"segment_id":string,"quote":string,"statement":string,
        "scope":{"enum":["document","entity","unspecified"]},
        "property":string,"value":nullable,"condition":nullable,"direction":nullable,"modality":nullable,
        "declaration":declaration,"support":{"type":"array","items":support}});
    if explicit_owner {
        required.push("owner");
        properties["owner"] = json!({"anyOf":[locator,{"type":"null"}]});
        body["messages"][0]["content"] = json!(FLAT_CONTRACT.replace(
            "Use scope document for a shared rule and entity for an identified subject. Use unspecified when uncertain. For an entity, give its exact case-sensitive name and the segment_id containing its declaration in owners.",
            OWNER_INSTRUCTION,
        ));
    } else {
        properties["owners"] = json!({"type":"array","items":locator});
    }
    body["response_format"] = json!({"type":"json_schema","json_schema":{"name":"atomic_assertions",
        "schema":{"type":"object","additionalProperties":false,"required":["facts"],
            "properties":{"facts":{"type":"array","items":{"type":"object","additionalProperties":false,
                "required":required,"properties":properties}}}}}});
    body
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FlatSupport {
    segment_id: String,
    quote: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FlatEntry<'a> {
    segment_id: String,
    end_segment_id: Option<String>,
    quote: String,
    statement: String,
    scope: String,
    property: String,
    // Keep an explicit null distinct from a missing response field.
    value: Value,
    condition: Option<String>,
    direction: Option<String>,
    modality: Option<String>,
    #[serde(borrow)]
    declaration: Option<&'a RawValue>,
    #[serde(borrow)]
    owners: Option<&'a RawValue>,
    #[serde(borrow, default, deserialize_with = "assertion_staging::present_raw")]
    owner: Option<&'a RawValue>,
    #[serde(default)]
    support: Vec<FlatSupport>,
}

/// Adapt a complete flat response to the same ordinary assertion and exact
/// citation checks as the archived contract. Invalid entries retain their
/// position so adjacent complete entries can be reviewed independently.
pub fn stage_flat(source: &str, region: &Region, reply: &str) -> serde_json::Result<Vec<Value>> {
    stage_flat_reply(source, region, reply, false, None)
}

pub fn stage_explicit_owner(
    source: &str,
    region: &Region,
    reply: &str,
) -> serde_json::Result<Vec<Value>> {
    stage_flat_reply(source, region, reply, true, None)
}

pub fn stage_adjacent_citations(
    source: &str,
    region: &Region,
    reply: &str,
    bridges: &[CitationBridge],
) -> serde_json::Result<Vec<Value>> {
    stage_flat_reply(source, region, reply, true, Some(bridges))
}

fn stage_flat_reply(
    source: &str,
    region: &Region,
    reply: &str,
    explicit_owner: bool,
    bridges: Option<&[CitationBridge]>,
) -> serde_json::Result<Vec<Value>> {
    let reply = crate::utils::stringutils::strip_code_fences(reply.trim());
    let envelope: Envelope = serde_json::from_str(reply.trim())?;
    let segments = evidence_segments(&source[region.source.clone()]);
    let mut fragments = segment_spans(&segments, region.source.start);
    let position = |id: &str| segments.iter().position(|segment| segment.id == id);
    let mut errors = Vec::new();
    let mut facts = Vec::new();
    for (index, raw) in envelope.facts.iter().enumerate() {
        let entry: FlatEntry = match serde_json::from_str(raw.get()) {
            Ok(entry) => entry,
            Err(error) => {
                errors.push((index, error.to_string()));
                facts.push(Value::Null);
                continue;
            }
        };
        if !(entry.value.is_null() || entry.value.is_string())
            || !matches!(entry.scope.as_str(), "document" | "entity" | "unspecified")
        {
            errors.push((
                index,
                "Expected a nullable string value and an explicit scope".into(),
            ));
            facts.push(Value::Null);
            continue;
        }
        let mut assertion =
            json!({"statement":entry.statement,"segment_id":entry.segment_id,"scope":entry.scope});
        if let Some(declaration) = entry.declaration {
            assertion["declaration"] = json!(declaration);
        }
        if explicit_owner {
            match (entry.owner, entry.owners) {
                (Some(owner), None) if owner.get() == "null" || entry.scope == "entity" => {
                    if owner.get() != "null" {
                        assertion["owners"] = json!([owner]);
                    }
                }
                _ => {
                    errors.push((
                        index,
                        "The contract requires an explicit null owner or a single entity owner"
                            .into(),
                    ));
                    facts.push(Value::Null);
                    continue;
                }
            }
        } else if let Some(owners) = entry.owners {
            assertion["owners"] = json!(owners);
        }
        let primary = match entry.end_segment_id.as_deref() {
            None => position(&entry.segment_id),
            Some(last) => bridges.and_then(|bridges| {
                let bridge = bridges
                    .iter()
                    .find(|bridge| bridge.first == entry.segment_id && bridge.last == last)?;
                let citation = json!({"fragment":0,"quote":entry.quote,"role":"operative"});
                let witness = serde_json::from_value::<Citation>(citation)
                    .ok()?
                    .bind(std::slice::from_ref(&bridge.span), source)?;
                if !(witness.span.start < bridge.split && bridge.split < witness.span.end) {
                    return None;
                }
                let index = fragments.len();
                fragments.push(bridge.span.clone());
                Some(index)
            }),
        };
        let mut evidence = vec![json!({"fragment":primary,"quote":entry.quote,"role":"operative"})];
        evidence.extend(entry.support.iter().map(|hint| {
            json!({"fragment":position(&hint.segment_id),"quote":hint.quote,"role":"definition"})
        }));
        facts.push(json!({"assertion":assertion,"evidence":evidence,
            "property":entry.property,"value":entry.value,"condition":entry.condition,
            "direction":entry.direction,"modality":entry.modality}));
    }
    let mut attempts = stage_with_fragments(
        source,
        region,
        &json!({"facts":facts}).to_string(),
        &fragments,
        bridges.is_some(),
    )?;
    for (index, error) in errors {
        attempts[index]["detail"] = json!(error);
    }
    Ok(attempts)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope<'a> {
    #[serde(borrow)]
    facts: Vec<&'a RawValue>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry<'a> {
    #[serde(borrow)]
    assertion: &'a RawValue,
    #[serde(borrow)]
    evidence: Vec<&'a RawValue>,
    property: Option<String>,
    value: Option<Value>,
    condition: Option<String>,
    direction: Option<String>,
    modality: Option<String>,
}

pub fn stage(source: &str, region: &Region, reply: &str) -> serde_json::Result<Vec<Value>> {
    let segments = evidence_segments(&source[region.source.clone()]);
    stage_with_fragments(
        source,
        region,
        reply,
        &segment_spans(&segments, region.source.start),
        false,
    )
}

fn segment_spans(segments: &[super::EvidenceSegment], region_start: usize) -> Vec<Range<usize>> {
    segments
        .iter()
        .map(|part| {
            let start = region_start + part.byte_offset;
            start..start + part.text.len()
        })
        .collect()
}

fn stage_with_fragments(
    source: &str,
    region: &Region,
    reply: &str,
    fragments: &[Range<usize>],
    extended_primary: bool,
) -> serde_json::Result<Vec<Value>> {
    let reply = crate::utils::stringutils::strip_code_fences(reply.trim());
    let envelope: Envelope = serde_json::from_str(reply.trim())?;

    Ok(envelope.facts.into_iter().enumerate().map(|(entry, raw)| {
        let proposal: Entry = match serde_json::from_str(raw.get()) {
            Ok(proposal) => proposal,
            Err(error) => return json!({"entry":entry,"status":"malformed_entry","detail":error.to_string()}),
        };
        let mut result = json!({
            "entry":entry, "proposed_assertion":proposal.assertion,
            "property":proposal.property, "value":proposal.value, "condition":proposal.condition,
            "direction":proposal.direction, "modality":proposal.modality,
        });
        let receipt = format!("{{\"facts\":[{}]}}", proposal.assertion.get());
        let (staged, rejected) = match assertion_staging::stage_window_assertions(
            &receipt, source, region.source.clone(), "atomic-diagnostic-", entry,
        ) {
            Ok(result) => result,
            Err(error) => {
                result["status"] = json!("malformed_assertion");
                result["detail"] = json!(error);
                return result;
            }
        };
        let Some(fact) = staged.first().and_then(|item| item.facts.first()) else {
            result["status"] = json!("ordinary_staging_rejected");
            result["rejections"] = json!(rejected);
            return result;
        };
        // Reuse the production citation binder: a quote must occur uniquely in
        // the cited fragment, and a read-only hint can never authorize it.
        let witnesses: Option<Vec<_>> = proposal.evidence.into_iter().map(|raw| {
            serde_json::from_str::<Citation>(raw.get()).ok()?.bind(fragments, source)
        }).collect();
        let primary = fact.source_byte_offset.zip(fact.evidence_quote.as_ref()).map(|(start, quote)| start..start+quote.len());
        if let Some(witnesses) = witnesses.filter(|proof| proof.iter().any(|witness| {
            primary.as_ref().is_some_and(|span| span.contains(&witness.span.start)
                && (witness.span.end <= span.end || extended_primary))
        })) {
            result["witnesses"] = json!(witnesses);
            result["staged"] = json!(staged);
            result["status"] = if fact.entity.invalid || fact.entity.invalid_reference {
                json!("invalid_entity_binding")
            } else if fact.entity.owners.is_empty() && fact.entity.declaration.is_none() {
                json!("witnessed_without_entity_locator")
            } else {
                json!("witnessed_with_entity_locator")
            };
        } else {
            result["status"] = json!("missing_ambiguous_or_misplaced_quote");
        }
        result
    }).collect())
}
