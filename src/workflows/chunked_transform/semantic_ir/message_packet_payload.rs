// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Source-bound nonempty text payloads carried in length-delimited packets.

use super::*;
use crate::workflows::message_semantics::{
    Binding, Fact, Finding, PayloadDirection, Presence, ValueType,
};

pub(super) const PREFIX: &str = "wire:packet:";
pub(super) const RESPONSE_PREFIX: &str = "wire:packet:response:";
pub(super) const TARGET: &str = "wire:packet:document";
pub(super) const RECORD: &str = "message_semantic:document_length_delimited_payload";

const EXTRACT: &str = r#"Read the source for one shared length-delimited NONEMPTY text payload inside a packet. Determine the explicitly named character encoding, the exact one-byte terminator, and whether that terminator counts toward the declared payload length in bytes. Return JSON with keys encoding (exact printed encoding name), terminator (decimal byte), length_includes_terminator (true or false), evidence (array of excerpt numbers as JSON integers). Return null if any aspect, including the byte value, is unclear. Do not decide rules for empty payloads."#;
const RECOVER_EXTRACT: &str = r#"Resolve the length rule for an ordinary nonempty text field inside a binary packet. Identify the exact counted octets and the exact terminator from the original source. Return one JSON object with encoding (the source name), terminator (one decimal byte), length_includes_terminator (a boolean) and evidence (the excerpt numbers as integers). The three properties must describe the same packet field. A text frame ending by itself is insufficient. Return null if the byte count, encoding, or terminator remains unknown or conditional."#;
const APPLY: &str = r#"Check whether the selected outgoing message's entire nonempty payload is encoded by the proposed shared length-delimited text encoding. Compare the scope of the original shared packet clauses with the selected message's detailed source slots. Return exactly {"entailed":true} only when the whole value in the selected outgoing slot is subject to that common encoding, including its nonempty terminator and length rule. Otherwise return {"entailed":false}. Do not assume case-insensitive validation, a response format, empty-payload rules or transport framing."#;
const APPLY_RESPONSE: &str = r#"Check whether a nonempty successful response for this selected command uses the shared packet payload encoding. Compare the common data field's encoding, terminator and counted length with the original successful response data slot. Ignore request data, error responses, empty-payload conventions and transport. Return exactly {"entailed":true} when the entire nonempty successful response payload uses the shared format, otherwise {"entailed":false}."#;
const APPLY_EMPTY: &str = r#"Check whether the selected message's explicitly empty outgoing data slot is the ordinary payload of the shared packet format. Read the actual command data row, distinguishing it from response data and examples. Verify that the shared packet header carries the length for this message. Leave the choice to include or omit a terminator to the separate empty-payload rules. Return exactly {"entailed":true} when applicability is established, otherwise {"entailed":false}."#;
const APPLY_EMPTY_RESPONSE: &str = r#"Verify that this current command has an explicitly empty successful response data slot in the shared application packet format. Check the response row, not empty request data or an error response. An example alone does not establish that successful data is always absent. The shared header still carries a length. Leave empty terminator behavior to the separate framing rules. Return exactly {"entailed":true} if established, otherwise {"entailed":false}."#;
const VERIFY: &str = r#"Check that the original cited source explicitly establishes all three proposed values for the same nonempty length-delimited text payload. Verify whether the byte count includes the terminator. Return exactly {"entailed":true} or {"entailed":false}."#;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    encoding: String,
    terminator: u8,
    length_includes_terminator: bool,
    evidence: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Verdict {
    entailed: bool,
}

pub(super) fn record_id(target: &str) -> String {
    if target == TARGET {
        RECORD.into()
    } else if let Some(entity) = target.strip_prefix(RESPONSE_PREFIX) {
        format!(
            "{}:length_delimited_payload",
            message_formalization::subject_for(entity, PayloadDirection::Response)
        )
    } else {
        format!(
            "{}:length_delimited_payload",
            message_formalization::subject(target.trim_start_matches(PREFIX))
        )
    }
}

pub(super) struct Offer<'a> {
    source: &'a str,
    excerpts: BTreeMap<String, Range<usize>>,
    subject: Option<String>,
    encoding: Option<&'a Record>,
    direction: PayloadDirection,
    empty: bool,
}

fn evidence_id(span: &Range<usize>) -> String {
    format!("evidence:{}:{}", span.start, span.end)
}

fn paragraph_score(text: &str) -> Option<usize> {
    let text = text.to_ascii_lowercase();
    let score = ["length", "terminat", "byte", "encoding", "ascii", "payload"]
        .iter()
        .filter(|term| text.contains(**term))
        .count();
    (score >= 3 && text.contains("terminat")).then_some(score)
}

impl<'a> Offer<'a> {
    pub(super) fn new(ir: &'a SemanticIr, source: &'a str, target: &str) -> Option<Self> {
        if target == TARGET {
            // Lexical retrieval of candidate clauses. The reviewer determines
            // whether the length, terminator and encoding refer to the same field.
            let mut candidates: Vec<_> = ir
                .graph
                .nodes
                .iter()
                .filter_map(|node| {
                    let NodeData::Block {
                        block_kind: StructuralBlock::Prose,
                        span,
                    } = &node.data
                    else {
                        return None;
                    };
                    if span.len() > 2_500 {
                        return None;
                    }
                    let score = paragraph_score(source.get(span.clone())?)?;
                    Some((std::cmp::Reverse(score), span.start, span))
                })
                .collect();
            if candidates.is_empty() {
                candidates.extend(ir.graph.nodes.iter().filter_map(|node| {
                    let span = match &node.data {
                        NodeData::Table { span, .. }
                        | NodeData::Block {
                            block_kind: StructuralBlock::FencedCode,
                            span,
                        } => span,
                        _ => return None,
                    };
                    (span.len() <= 2_500).then_some(())?;
                    let score = paragraph_score(source.get(span.clone())?)?;
                    Some((std::cmp::Reverse(score), span.start, span))
                }));
            }
            candidates.sort_unstable_by_key(|(score, start, _)| (*score, *start));
            let excerpts: BTreeMap<_, _> = candidates
                .into_iter()
                .take(6)
                .map(|(_, _, span)| (evidence_id(span), span.clone()))
                .collect();
            return (!excerpts.is_empty()).then_some(Self {
                source,
                excerpts,
                subject: None,
                encoding: None,
                direction: PayloadDirection::Outgoing,
                empty: false,
            });
        }
        let (entity, direction) = match target.strip_prefix(RESPONSE_PREFIX) {
            Some(entity) => (entity, PayloadDirection::Response),
            None => (target.strip_prefix(PREFIX)?, PayloadDirection::Outgoing),
        };
        ir.message_index
            .as_ref()?
            .get(entity)?
            .resolved_declarations()?;
        let subject = message_formalization::subject_for(entity, direction);
        let encoding = ir.message_semantics.get(RECORD)?;
        let contract = ir
            .message_semantics
            .get(&format!("{subject}:payload_contract"))?;
        let Fact::PayloadContract {
            parameters,
            cardinality,
            ..
        } = contract.finding.supported_fact()?
        else {
            return None;
        };
        let Fact::Cardinality {
            minimum, maximum, ..
        } = ir
            .message_semantics
            .get(cardinality)?
            .finding
            .supported_fact()?
        else {
            return None;
        };
        let empty = *minimum == 0 && *maximum == 0 && parameters.is_empty();
        let Some(Fact::LengthDelimitedPayload {
            encoding: charset, ..
        }) = encoding.finding.supported_fact()
        else {
            return None;
        };
        if !charset.eq_ignore_ascii_case("ASCII") {
            return None;
        }
        if !empty {
            if parameters.len() != 1
                || *maximum != 1
                || *minimum > 1
                || (direction == PayloadDirection::Outgoing && *minimum != 1)
            {
                return None;
            }
            let Fact::Parameter {
                binding: Binding::Position { index: 0 } | Binding::Payload {},
                value:
                    ValueType::CanonicalEnumeration { values } | ValueType::Enumeration { values, .. },
                presence,
                ..
            } = ir
                .message_semantics
                .get(parameters.first()?)?
                .finding
                .supported_fact()?
            else {
                return None;
            };
            if !matches!(
                (minimum, presence),
                (0, Presence::Optional {}) | (1, Presence::Required {})
            ) || !values
                .iter()
                .all(|member| !member.is_empty() && member.is_ascii())
            {
                return None;
            }
        }
        let excerpts: BTreeMap<_, _> = ir
            .graph
            .nodes
            .iter()
            .filter_map(|node| {
                let NodeData::Evidence { span, .. } = &node.data else {
                    return None;
                };
                (contract.evidence.contains(&node.id) || encoding.evidence.contains(&node.id))
                    .then(|| (node.id.clone(), span.clone()))
            })
            .collect();
        (excerpts.len() >= 2 && excerpts.values().map(Range::len).sum::<usize>() <= 12_000)
            .then_some(Self {
                source,
                excerpts,
                subject: Some(subject),
                encoding: Some(encoding),
                direction,
                empty,
            })
    }

    fn context(&self) -> String {
        serde_json::json!({
            "shared_packet_payload": self.encoding.and_then(|record| record.finding.supported_fact()),
            "excerpts": self.excerpts.values().enumerate().map(|(index, span)| {
                serde_json::json!({"n": index + 1, "text": &self.source[span.clone()]})
            }).collect::<Vec<_>>()
        }).to_string()
    }

    pub(super) fn fingerprint(&self) -> String {
        if self.empty {
            return extraction_fingerprint(
                &self.context(),
                &[match self.direction {
                    PayloadDirection::Outgoing => APPLY_EMPTY,
                    PayloadDirection::Response => APPLY_EMPTY_RESPONSE,
                }],
            );
        }
        if self.direction == PayloadDirection::Response {
            return extraction_fingerprint(&self.context(), &[APPLY_RESPONSE]);
        }
        extraction_fingerprint(&self.context(), &[EXTRACT, APPLY, VERIFY])
    }

    pub(super) fn attempt_fingerprint(&self) -> String {
        extraction_fingerprint(&self.fingerprint(), &[RECOVER_EXTRACT])
    }

    pub(super) fn requirements(&self) -> BTreeSet<String> {
        self.subject.as_ref().map_or_else(BTreeSet::new, |subject| {
            BTreeSet::from([
                subject.clone(),
                format!("{subject}:payload_contract"),
                RECORD.into(),
            ])
        })
    }

    pub(super) fn supports_record(&self, record: &Record) -> bool {
        if record.evidence.is_empty()
            || record
                .evidence
                .iter()
                .any(|id| !self.excerpts.contains_key(id))
        {
            return false;
        }
        match (record.finding.supported_fact(), &self.subject) {
            (
                Some(Fact::LengthDelimitedPayload {
                    encoding,
                    terminator,
                    ..
                }),
                None,
            ) => {
                let exact_byte = format!("{terminator:02x}");
                record.requires.is_empty()
                    && record
                        .evidence
                        .iter()
                        .any(|id| self.source[self.excerpts[id].clone()].contains(encoding))
                    && record.evidence.iter().any(|id| {
                        self.source[self.excerpts[id].clone()]
                            .split(|c: char| !c.is_ascii_alphanumeric())
                            .any(|token| {
                                token
                                    .get(..2)
                                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case("0x"))
                                    && token[2..].eq_ignore_ascii_case(&exact_byte)
                            })
                    })
            }
            (Some(Fact::LengthDelimitedPayloadUse { message, encoding }), Some(subject)) => {
                let Some(shared) = self.encoding.map(|record| &record.evidence) else {
                    return false;
                };
                message == subject
                    && encoding == RECORD
                    && record.requires
                        == BTreeSet::from([
                            subject.clone(),
                            format!("{subject}:payload_contract"),
                            RECORD.into(),
                        ])
                    && !record.evidence.is_disjoint(shared)
                    && record.evidence.iter().any(|id| !shared.contains(id))
            }
            _ => false,
        }
    }

    pub(super) fn bind(
        &self,
        target: &str,
        review: &FormalizationReview,
    ) -> Result<Vec<Node>, String> {
        let record = review
            .records
            .get(&record_id(target))
            .filter(|record| {
                review.fingerprint == self.fingerprint()
                    && review.records.len() == 1
                    && !record.finding.is_reviewed()
                    && self.supports_record(record)
            })
            .ok_or_else(|| {
                format!("Invalid checkpointed packet payload interpretation for {target}")
            })?;
        Ok(record
            .evidence
            .iter()
            .map(|id| {
                let span = self.excerpts[id].clone();
                Node {
                    id: id.clone(),
                    data: NodeData::Evidence {
                        span: span.clone(),
                        quote: self.source[span].into(),
                    },
                }
            })
            .collect())
    }

    pub(super) fn interpret(
        &self,
        target: &str,
        llm: &LlmCall<'_>,
        issues: &mut Vec<String>,
    ) -> Result<FormalizationReview, LlmCallResult> {
        self.interpret_with(target, issues, |prompt, context| {
            match llm.run_semantic_text_step(
                prompt,
                context,
                llm.max_tokens().min(512),
                prompt == VERIFY,
            ) {
                Err(LlmCallResult::BlankTextCompletion) => Ok(String::new()),
                result => result,
            }
        })
    }

    fn interpret_with<E>(
        &self,
        target: &str,
        issues: &mut Vec<String>,
        mut ask: impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<FormalizationReview, E> {
        let mut review = FormalizationReview {
            position_reviews: Vec::new(),
            fingerprint: self.fingerprint(),
            records: BTreeMap::new(),
        };
        let proposed = if let Some(subject) = &self.subject {
            let prompt = match (self.direction, self.empty) {
                (PayloadDirection::Outgoing, true) => APPLY_EMPTY,
                (PayloadDirection::Outgoing, false) => APPLY,
                (PayloadDirection::Response, true) => APPLY_EMPTY_RESPONSE,
                (PayloadDirection::Response, false) => APPLY_RESPONSE,
            };
            let response = ask(prompt, &self.context())?;
            if let Err(reason) = accepted(&response) {
                issues.push(format!("packet_payload_applicability/1/{reason}"));
                return Ok(review);
            }
            Record {
                evidence: self.excerpts.keys().cloned().collect(),
                requires: self.requirements(),
                finding: Finding::ModelSupported {
                    fact: Fact::LengthDelimitedPayloadUse {
                        message: subject.clone(),
                        encoding: RECORD.into(),
                    },
                },
            }
        } else {
            let context = self.context();
            let record = match self.proposal(&ask(EXTRACT, &context)?) {
                Ok(record) => record,
                Err(reason) => {
                    issues.push(format!("packet_payload/1/{reason}"));
                    if reason == "incomplete_response" || reason == "unsupported_interpretation" {
                        return Ok(review);
                    }
                    match self.proposal(&ask(RECOVER_EXTRACT, &context)?) {
                        Ok(record) => record,
                        Err(reason) => {
                            issues.push(format!("packet_payload/2/{reason}"));
                            return Ok(review);
                        }
                    }
                }
            };
            let request = serde_json::json!({
                "proposal": record.finding.supported_fact(),
                "original_excerpts": record.evidence.iter().map(|id| &self.source[self.excerpts[id].clone()]).collect::<Vec<_>>(),
            }).to_string();
            let response = ask(VERIFY, &request)?;
            if let Err(reason) = accepted(&response) {
                issues.push(format!("packet_payload_review/1/{reason}"));
                return Ok(review);
            }
            record
        };
        if self.supports_record(&proposed) {
            review.records.insert(record_id(target), proposed);
        } else {
            issues.push("packet_payload/1/unsupported_interpretation".into());
        }
        Ok(review)
    }

    fn proposal(&self, response: &str) -> Result<Record, &'static str> {
        let proposal = parse_stage_response::<Proposal>(response)?;
        let ids: Vec<_> = self.excerpts.keys().collect();
        let evidence = proposal
            .evidence
            .into_iter()
            .map(|n| {
                n.checked_sub(1)
                    .and_then(|i| ids.get(i))
                    .map(|&id| id.clone())
            })
            .collect::<Option<BTreeSet<_>>>()
            .filter(|evidence| !evidence.is_empty())
            .ok_or("invalid_evidence_reference")?;
        let record = Record {
            evidence,
            requires: BTreeSet::new(),
            finding: Finding::ModelSupported {
                fact: Fact::LengthDelimitedPayload {
                    encoding: proposal.encoding,
                    terminator: proposal.terminator,
                    length_includes_terminator: proposal.length_includes_terminator,
                },
            },
        };
        self.supports_record(&record)
            .then_some(record)
            .ok_or("unsupported_interpretation")
    }
}

fn accepted(response: &str) -> Result<(), &'static str> {
    parse_stage_response::<Verdict>(response)?
        .entailed
        .then_some(())
        .ok_or("semantic_review_rejection")
}

#[cfg(test)]
#[path = "../../../../tests/workflows/message_packet_payload_test.rs"]
mod tests;
