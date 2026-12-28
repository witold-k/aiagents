// SPDX-License-Identifier: Apache-2.0

//! Diagnostic interpretation and independently reviewed assertion staging.

use super::{CitationBridge, Envelope, Region, evidence_segments, stage_with_fragments};
use crate::utils::stringutils::{overlapping_match_offsets, strip_code_fences};
use crate::workflows::chunked_transform::entity_registry::name_offsets;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, ops::Range};

const INTERPRET: &str = "Read the original SOURCE as a technical specification. State each independent assertion in concise plain language, identifying its actual subject and preserving any limits, conditions, exceptions and whether the language requires, permits or recommends it. Include genuine disagreements and explicit unknowns without resolving them by guesswork. Keep examples and historical notes distinct from operative rules. Each fact has a statement and quotes, a list of verbatim supporting substrings of SOURCE. Use more than one short quote for disconnected support. Do not copy a paragraph as a substitute for stating its meaning. READ_ONLY_CONTEXT is background. Return a JSON object with a facts array.";

const REVIEW: &str = "Independently test each proposal against the original SOURCE, including potentially conflicting clauses. Check actual subject, applicability, direction, modality, conditions, exceptions, and the quoted evidence. A narrower proposition may be supported if it preserves its limits and does not imply an exhaustive rule. Use supported only if the proposition follows from its witnesses and its scope is established. Use contradicted when the source explicitly disagrees; use insufficient when evidence, ownership or qualifiers are missing or unclear. Do not repair a proposal, add a new claim, or substitute a new witness for its content. Give a short source-based reason. For each supported fact provide one property label and normalized value, condition, direction and modality where established. For a shared rule set scope to document; for a named subject use entity and give its exact case-sensitive owner and a short verbatim owner_quote containing its operative declaration. READ_ONLY_CONTEXT is background. Preserve the input numbers. Return a JSON object with a facts array.";

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Interpretation {
    statement: String,
    quotes: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum QuoteLocation {
    Missing,
    Ambiguous { spans: Vec<Range<usize>> },
    OutsideCitationFragment { span: Range<usize> },
    Unique { span: Range<usize>, fragment: usize },
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum InterpretationResult {
    Parsed {
        entry: usize,
        interpretation: Interpretation,
        locations: Vec<QuoteLocation>,
    },
    Malformed {
        entry: usize,
        error: String,
    },
}

#[derive(Debug, Serialize)]
pub struct BoundInterpretations<'a> {
    locator_origin: &'static str,
    entries: Vec<InterpretationResult>,
    #[serde(skip)]
    source: &'a str,
    #[serde(skip)]
    region: &'a Region,
    #[serde(skip)]
    fragments: Vec<Range<usize>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Verdict {
    Supported,
    Contradicted,
    Insufficient,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    entry: usize,
    verdict: Verdict,
    reason: String,
    scope: Option<String>,
    owner: Option<String>,
    owner_quote: Option<String>,
    property: Option<String>,
    value: Option<String>,
    condition: Option<String>,
    direction: Option<String>,
    modality: Option<String>,
}

fn request(
    source: &str,
    region: &Region,
    system: &str,
    mut input: Value,
    schema: Value,
    model: &str,
    profile: (u64, u32),
) -> Value {
    input["SOURCE"] = json!(source[region.source.clone()]);
    input["READ_ONLY_CONTEXT"] = json!(
        region
            .context
            .iter()
            .map(|span| &source[span.clone()])
            .collect::<Vec<_>>()
    );
    json!({
        "model": model, "temperature": 0, "seed": profile.0, "max_tokens": profile.1,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": input.to_string()}
        ],
        "response_format": {"type": "json_schema", "json_schema": {
            "name": "atomic_assertions",
            "schema": {"type": "object", "additionalProperties": false, "required": ["facts"],
                "properties": {"facts": {"type": "array", "items": schema}}}
        }}
    })
}

pub fn interpretation_request(
    source: &str,
    region: &Region,
    model: &str,
    profile: (u64, u32),
) -> Value {
    request(
        source,
        region,
        INTERPRET,
        json!({}),
        json!({"type": "object", "additionalProperties": false, "required": ["statement", "quotes"],
            "properties": {"statement": {"type": "string"}, "quotes": {"type": "array", "items": {"type": "string"}}}}),
        model,
        profile,
    )
}

fn locate(text: &str, start: usize, quote: &str, fragments: &[Range<usize>]) -> QuoteLocation {
    if quote.trim().is_empty() {
        return QuoteLocation::Missing;
    }
    let spans: Vec<_> = overlapping_match_offsets(text, quote)
        .map(|offset| start + offset..start + offset + quote.len())
        .collect();
    match spans.as_slice() {
        [] => QuoteLocation::Missing,
        [span] => match fragments
            .iter()
            .position(|fragment| fragment.start <= span.start && span.end <= fragment.end)
        {
            Some(fragment) => QuoteLocation::Unique {
                span: span.clone(),
                fragment,
            },
            None => QuoteLocation::OutsideCitationFragment { span: span.clone() },
        },
        _ => QuoteLocation::Ambiguous { spans },
    }
}

fn fragments(source: &str, region: &Region, bridges: &[CitationBridge]) -> Vec<Range<usize>> {
    let segments = evidence_segments(&source[region.source.clone()]);
    super::segment_spans(&segments, region.source.start)
        .into_iter()
        .chain(bridges.iter().map(|bridge| bridge.span.clone()))
        .collect()
}

pub fn bind<'a>(
    source: &'a str,
    region: &'a Region,
    bridges: &[CitationBridge],
    reply: &str,
) -> serde_json::Result<BoundInterpretations<'a>> {
    let fragments = fragments(source, region, bridges);
    let clean = strip_code_fences(reply.trim());
    let envelope: Envelope<'_> = serde_json::from_str(clean.trim())?;
    let entries = envelope
        .facts
        .into_iter()
        .enumerate()
        .map(
            |(entry, raw)| match serde_json::from_str::<Interpretation>(raw.get()) {
                Ok(interpretation) if !interpretation.statement.trim().is_empty() => {
                    let locations = interpretation
                        .quotes
                        .iter()
                        .map(|quote| {
                            locate(
                                &source[region.source.clone()],
                                region.source.start,
                                quote,
                                &fragments,
                            )
                        })
                        .collect();
                    InterpretationResult::Parsed {
                        entry,
                        interpretation,
                        locations,
                    }
                }
                Ok(_) => InterpretationResult::Malformed {
                    entry,
                    error: "Empty statement".into(),
                },
                Err(error) => InterpretationResult::Malformed {
                    entry,
                    error: error.to_string(),
                },
            },
        )
        .collect();
    Ok(BoundInterpretations {
        entries,
        locator_origin: "deterministic_exact_original_source",
        source,
        region,
        fragments,
    })
}

impl BoundInterpretations<'_> {
    fn citable(&self) -> impl Iterator<Item = (usize, &Interpretation, &[QuoteLocation])> {
        self.entries.iter().filter_map(|result| match result {
            InterpretationResult::Parsed {
                entry,
                interpretation,
                locations,
            } if !locations.is_empty()
                && locations
                    .iter()
                    .all(|loc| matches!(loc, QuoteLocation::Unique { .. })) =>
            {
                Some((*entry, interpretation, locations.as_slice()))
            }
            _ => None,
        })
    }

    pub fn review_request(
        &self,
        model: &str,
        profile: (u64, u32),
        require_scope: bool,
    ) -> Option<Value> {
        let proposals: Vec<_> = self.citable().map(|(entry, interpretation, _)| {
            json!({"entry": entry, "statement": interpretation.statement, "quotes": interpretation.quotes})
        }).collect();
        if proposals.is_empty() {
            return None;
        }
        let optional = json!({"type": ["string", "null"]});
        let mut required = vec!["entry", "verdict", "reason"];
        if require_scope {
            required.extend(["scope", "owner", "owner_quote"]);
        }
        Some(request(
            self.source,
            self.region,
            REVIEW,
            json!({"proposals": proposals}),
            json!({"type": "object", "additionalProperties": false,
                "required": required,
            "properties": {
                "entry": {"type": "integer"},
                "verdict": {"enum": ["supported", "contradicted", "insufficient"]},
                "reason": {"type": "string"},
                "scope": {"enum": ["document", "entity", null]},
                "owner": optional, "owner_quote": optional, "property": optional, "value": optional,
                "condition": optional, "direction": optional, "modality": optional
            }}),
            model,
            profile,
        ))
    }

    pub fn stage_review(&self, reply: &str) -> serde_json::Result<Vec<Value>> {
        let mut reviews: BTreeMap<_, Vec<_>> = BTreeMap::new();
        let mut results = Vec::new();
        let clean = strip_code_fences(reply.trim());
        let envelope: Envelope<'_> = serde_json::from_str(clean.trim())?;
        for raw in envelope.facts {
            match serde_json::from_str::<Review>(raw.get()) {
                Ok(review) => reviews.entry(review.entry).or_default().push(review),
                Err(error) => results.push(json!({"status": "malformed_review", "detail": error.to_string(), "review": raw})),
            }
        }
        let source = self.source;
        let region = self.region;
        let fragments = &self.fragments;
        let segments = evidence_segments(&source[region.source.clone()]);
        let text = &source[region.source.clone()];
        for (entry, interpretation, locations) in self.citable() {
            let Some(reviews) = reviews.remove(&entry) else {
                results.push(json!({"entry": entry, "status": "missing_review"}));
                continue;
            };
            let [review] = reviews.as_slice() else {
                results.push(json!({"entry": entry, "status": "duplicate_review"}));
                continue;
            };
            let status = match review.verdict {
                Verdict::Contradicted => "contradicted",
                Verdict::Insufficient => "insufficient",
                Verdict::Supported if review.reason.trim().is_empty() => "missing_review_reason",
                Verdict::Supported => "supported",
            };
            let mut result = json!({
                "entry": entry, "status": status, "reason": review.reason,
                "reviewed_scope": review.scope, "reviewed_owner": review.owner,
                "reviewed_owner_quote": review.owner_quote,
            });
            if status == "supported" {
                let owner = match (
                    review.scope.as_deref(),
                    review.owner.as_deref(),
                    review.owner_quote.as_deref(),
                ) {
                    (Some("document"), None, None) => Some(Value::Null),
                    (Some("entity"), Some(name), Some(quote))
                        if !name.trim().is_empty() && name_offsets(quote, name).count() == 1 =>
                    {
                        match locate(
                            text,
                            region.source.start,
                            quote,
                            &fragments[..segments.len()],
                        ) {
                            QuoteLocation::Unique { fragment, .. } => {
                                Some(json!([{"name": name, "segment_id": segments[fragment].id}]))
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                };
                let primary = locations.iter().find_map(|location| match location {
                    QuoteLocation::Unique { span, .. } => fragments[..segments.len()]
                        .iter()
                        .position(|fragment| fragment.contains(&span.start)),
                    _ => None,
                });
                if let (Some(owner), Some(primary), Some(property)) =
                    (owner, primary, &review.property)
                    && !property.trim().is_empty()
                {
                    let mut assertion = json!({
                        "statement": interpretation.statement, "scope": review.scope,
                        "segment_id": segments[primary].id
                    });
                    if !owner.is_null() {
                        assertion["owners"] = owner;
                    }
                    let evidence: Vec<_> = locations
                        .iter()
                        .zip(&interpretation.quotes)
                        .enumerate()
                        .filter_map(|(index, (loc, quote))| match loc {
                            QuoteLocation::Unique { fragment, .. } => Some(json!({
                                "fragment": fragment, "quote": quote,
                                "role": if index == 0 { "operative" } else { "definition" }
                            })),
                            _ => None,
                        })
                        .collect();
                    let wrapped = json!({"facts": [{
                        "assertion": assertion, "evidence": evidence,
                        "property": property, "value": review.value, "condition": review.condition,
                        "direction": review.direction, "modality": review.modality
                    }]});
                    let staged = stage_with_fragments(
                        source,
                        region,
                        &wrapped.to_string(),
                        fragments,
                        true,
                    )?;
                    result["staging"] = json!(staged);
                } else {
                    result["status"] = json!("unresolved_formalization");
                }
            }
            results.push(result);
        }
        results.extend(
            reviews
                .into_keys()
                .map(|entry| json!({"entry": entry, "status": "unrequested_review"})),
        );
        Ok(results)
    }
}
