// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Bounded document-level framing interpretation around original syntax blocks.

use super::*;
use crate::utils::stringutils::strip_code_fences;
use crate::workflows::message_semantics::{Fact, Finding};

pub(super) const TARGET: &str = "document";
pub(super) const RECORD: &str = "message_semantic:document_framing";
const MAX_EXCERPT: usize = 4200;
const PROPOSE: &str = r#"Recover the current shared text-message framing from the numbered prose and grammar. List every legal message terminator and every legal separator between payload fields. Check both prose and grammar for alternatives. Decode named control characters and escaped literal tokens to the exact characters. Keep line terminators separate from whitespace in the body. Example response shape (illustrative values only): {"encoding":"UTF-8","delimiters":["\u0004"],"field_separators":["|","\t"],"comment_prefix":null,"evidence":[1,2]}. Return exactly that JSON shape, using arrays even for a single token, or null if the document does not establish shared framing."#;
const REVIEW: &str = r#"Does this proposal describe the complete current framing for the scope of text messages in the document? Confirm that every delimiter, field separator and comment token is explicitly prescribed. Ordinary space and other whitespace are distinct. Look for omitted alternatives. A sample or localized syntax cannot establish shared message framing. Return exactly {"entailed":true} or {"entailed":false}."#;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    encoding: String,
    delimiters: Vec<String>,
    field_separators: Vec<String>,
    comment_prefix: Option<String>,
    evidence: BTreeSet<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Assessment {
    entailed: bool,
}

pub(super) struct Offer<'a> {
    source: &'a str,
    excerpts: Vec<Range<usize>>,
}

impl<'a> Offer<'a> {
    pub(super) fn new(ir: &SemanticIr, source: &'a str) -> Option<Self> {
        let sections: Vec<_> = ir
            .graph
            .nodes
            .iter()
            .filter_map(|node| match &node.data {
                NodeData::Section { level, span, .. } => Some((*level, span)),
                _ => None,
            })
            .collect();
        let mut excerpts = BTreeMap::new();
        for node in &ir.graph.nodes {
            let NodeData::Block {
                block_kind: StructuralBlock::FencedCode,
                span,
            } = &node.data
            else {
                continue;
            };
            if span.len() > MAX_EXCERPT
                || source.get(span.clone())?.matches("::=").take(3).count() < 3
            {
                continue;
            }
            let Some((level, section)) = sections
                .iter()
                .copied()
                .filter(|(_, section)| section.start <= span.start && section.end >= span.end)
                .min_by_key(|(_, section)| section.len())
            else {
                continue;
            };
            if section.len() > MAX_EXCERPT {
                continue;
            }
            excerpts.insert(section.start, section.clone());
            if let Some((_, previous)) = sections.iter().copied().find(|(other_level, previous)| {
                *other_level == level
                    && previous.end == section.start
                    && previous.len() <= MAX_EXCERPT
            }) {
                excerpts.insert(previous.start, previous.clone());
            }
        }
        (!excerpts.is_empty()
            && excerpts.values().map(Range::len).sum::<usize>() <= 2 * MAX_EXCERPT)
            .then(|| Self {
                source,
                excerpts: excerpts.into_values().collect(),
            })
    }

    fn context(&self) -> String {
        serde_json::json!({"numbered_excerpts":self.excerpts.iter().enumerate().map(|(i, span)| {
            serde_json::json!({"n":i+1, "text":&self.source[span.clone()]})
        }).collect::<Vec<_>>()})
        .to_string()
    }

    fn fingerprint(&self) -> String {
        extraction_fingerprint(&self.context(), &[PROPOSE, REVIEW])
    }

    fn evidence_id(span: &Range<usize>) -> String {
        format!("evidence:{}:{}", span.start, span.end)
    }

    pub(super) fn supports_record(&self, record: &Record) -> bool {
        matches!(&record.finding, Finding::ModelSupported {
                fact: Fact::Framing { encoding, delimiters, field_separators, comment_prefix }
            } if !encoding.trim().is_empty() && valid_tokens(delimiters) && valid_tokens(field_separators)
                 && comment_prefix.as_ref().is_none_or(|prefix| !prefix.is_empty() && prefix.len() <= 16))
            && record.requires.is_empty()
            && !record.evidence.is_empty()
            && record.evidence.iter().all(|id| {
                self.excerpts
                    .iter()
                    .any(|span| Self::evidence_id(span) == *id)
            })
    }

    pub(super) fn bind(&self, review: &FormalizationReview) -> Result<Vec<Node>, String> {
        if review.fingerprint != self.fingerprint() {
            return Err(
                "Saved framing interpretation has different original syntax evidence".into(),
            );
        }
        if review.records.is_empty() {
            return Ok(Vec::new());
        }
        let record = review
            .records
            .get(RECORD)
            .filter(|record| review.records.len() == 1 && self.supports_record(record))
            .ok_or("Invalid recorded framing interpretation")?;
        Ok(self
            .excerpts
            .iter()
            .filter_map(|span| {
                let id = Self::evidence_id(span);
                record.evidence.contains(&id).then(|| Node {
                    id,
                    data: NodeData::Evidence {
                        span: span.clone(),
                        quote: self.source[span.clone()].into(),
                    },
                })
            })
            .collect())
    }

    pub(super) fn interpret(
        &self,
        llm: &LlmCall<'_>,
    ) -> Result<FormalizationReview, LlmCallResult> {
        self.interpret_with(|prompt, data| {
            match llm.run_text_step_limited_with_temperature(
                prompt,
                data,
                llm.max_tokens().min(512),
                0.0,
            ) {
                Err(LlmCallResult::BlankTextCompletion) => Ok(String::new()),
                result => result,
            }
        })
    }

    fn interpret_with<E>(
        &self,
        mut ask: impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<FormalizationReview, E> {
        let context = self.context();
        let response = ask(PROPOSE, &context)?;
        let mut records = BTreeMap::new();
        if let Ok(proposal) = serde_json::from_str::<Proposal>(&strip_code_fences(&response))
            && let Some(evidence) = proposal
                .evidence
                .iter()
                .map(|&index| {
                    self.excerpts
                        .get(index.checked_sub(1)?)
                        .map(Self::evidence_id)
                })
                .collect::<Option<BTreeSet<_>>>()
            && !evidence.is_empty()
            && !proposal.encoding.trim().is_empty()
            && valid_tokens(&proposal.delimiters)
            && valid_tokens(&proposal.field_separators)
            && proposal
                .comment_prefix
                .as_ref()
                .is_none_or(|prefix| !prefix.is_empty() && prefix.len() <= 16)
        {
            let cited = proposal
                .evidence
                .iter()
                .map(|&i| &self.source[self.excerpts[i - 1].clone()])
                .collect::<Vec<_>>()
                .join("\n");
            let request = format!(
                "Original cited sections\n{cited}\nProposed framing\n{}",
                serde_json::json!(proposal)
            );
            if serde_json::from_str::<Assessment>(&strip_code_fences(&ask(REVIEW, &request)?))
                .is_ok_and(|verdict| verdict.entailed)
            {
                records.insert(
                    RECORD.into(),
                    Record {
                        evidence,
                        requires: BTreeSet::new(),
                        finding: Finding::ModelSupported {
                            fact: Fact::Framing {
                                encoding: proposal.encoding,
                                delimiters: proposal.delimiters,
                                field_separators: proposal.field_separators,
                                comment_prefix: proposal.comment_prefix,
                            },
                        },
                    },
                );
            }
        }
        Ok(FormalizationReview {
            fingerprint: self.fingerprint(),
            records,
        })
    }
}

fn valid_tokens(tokens: &[String]) -> bool {
    !tokens.is_empty()
        && tokens.len() <= 16
        && tokens
            .iter()
            .all(|token| !token.is_empty() && token.len() <= 16)
        && tokens.iter().collect::<BTreeSet<_>>().len() == tokens.len()
}

#[cfg(test)]
#[path = "../../tests/workflows/message_framing_test.rs"]
mod tests;
