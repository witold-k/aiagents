// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Bounded interpretation of document framing from original source excerpts.

use super::*;
use crate::workflows::message_semantics::{Fact, Finding};

pub(super) const TARGET: &str = "document";
pub(super) const RECORD: &str = "message_semantic:document_framing";
pub(super) const ENCODING_RECORD: &str = "message_semantic:document_frame_encoding";
const TERMINATORS_RECORD: &str = "message_semantic:document_frame_terminators";
const COMMENTS_RECORD: &str = "message_semantic:document_frame_comments";
const SEPARATORS_RECORD: &str = "message_semantic:document_frame_separators";
const PROPERTIES: [&str; 4] = [
    ENCODING_RECORD,
    TERMINATORS_RECORD,
    COMMENTS_RECORD,
    SEPARATORS_RECORD,
];
const PROPERTY_REVIEW: &str = r#"Independently verify the proposed framing property against the cited source and check the surrounding excerpts for contradictions. Require the exact complete value and shared applicability to ordinary text frames. A null comment prefix requires explicit absence. Distinguish frame endings, comments and between-field separators. Do not repair damaged grammar. Reply exactly {"entailed":true} or {"entailed":false}."#;

pub(super) fn is_property(id: &str) -> bool {
    PROPERTIES.contains(&id)
}
const ENCODING_REVIEW: &str = r#"Independently verify the proposed encoding for ordinary text frames against the cited original source. Check that the source explicitly names it as applicable to ordinary frames. Reject conflicting, narrower, or merely illustrative uses. Reply exactly {"entailed":true} or {"entailed":false}."#;
const MAX_EXCERPT: usize = 4200;
const PROPOSE: &str = r#"Read the original prose for shared text message framing. Extract the text encoding as explicitly named in the document, every permitted frame termination sequence (not body whitespace), and the comment introducer. Include all termination alternatives from the source, including multicharacter sequences. Give the exact characters using JSON escapes. Return JSON keys encoding (the exact source encoding name), delimiters (an array), comment_prefix (one exact token, or null only for explicit absence), and evidence (the numbered excerpts). Return null if any of these aspects is unknown or not globally applicable."#;
const SEPARATORS: &str = r#"Find the permitted whitespace or delimiters between the fields of the text message. If the grammar gives a rule that lists the literal field separators, return its exact name in rule and give an empty tokens array. Otherwise give rule:null and all literal field separator characters in tokens if prose establishes them. Do not select frame terminators. Return JSON with keys rule, tokens and evidence (numbered excerpts), or null if incomplete."#;
const RECOVER_PROPOSAL: &str = r#"Extract shared text framing from the numbered original excerpts. Return only a JSON object with encoding, delimiters, comment_prefix and evidence. Use JSON escapes for each complete frame ending and cite excerpt numbers as integers. Include comment_prefix explicitly: use null only if the source explicitly rules out comments. Return null if any requested property cannot be established. Use unambiguous prose when a grammar production is damaged."#;
const RECOVER_SEPARATORS: &str = r#"Identify only the exact field separators established by the original numbered excerpts. Return a JSON object with tokens (an array containing each literal separator), rule (null), and evidence (an array of excerpt numbers). Do not treat frame terminators as field separators. An imperfect production is evidence for an exact, visibly present literal only when both the literal and its role are unambiguous. Do not repair ambiguous grammar or infer tokens from examples. Return null if the excerpts do not establish the complete list."#;
pub(super) const PROPOSE_BNF_IDENTIFIER: &str = r#"The original grammar contains a malformed definition header and an unresolved reference. Given the graph-backed candidate, propose the replacement only when surrounding source distinguishes the intended definition from an unrelated rule. Return the exact candidate rule name as a JSON string or null. Do not invent identifiers."#;
pub(super) const RECONSTRUCT_SEPARATOR_RULE: &str = r#"A selected grammar production contains narrowly diagnosed identifier or delimiter damage. Review the bounded reconstruction candidates against the original production and surrounding source. Select a candidate only if the exact reconstructed production is unambiguous, preserves every intact alternative, and is independently supported by applicable source context. Verify the repaired rule name and references as well as the expression. Return JSON with rule (the exact selected rule), reconstructed (the candidate expression exactly as supplied), evidence (excerpt numbers), and entailed:true; return null otherwise."#;
const REVIEW_REPEATED_ATOM: &str = "Check the proposed single quote insertion against the original grammar and its use between ordinary message fields. Does the selected rule repeat this literal rule one or more times, and does the original evidence unambiguously support exactly the proposed literal alphabet after the indicated typographical correction? Reject ambiguous damage, alternative definitions and line endings mistaken for field separators. Reply 1 only if all are established, otherwise reply 2.";
const INDEPENDENT_SEPARATOR_RULE: &str = r#"The selected separator evidence contains an incomplete literal production. Choose a different rule only if the original excerpts explicitly establish that it independently defines every permitted field separator for the same scope. Do not repair the original rule or drop any of its intact alternatives. Cite the independent source excerpt. Return either its exact rule name with an empty tokens array, or its complete literal tokens with rule set to null. Return null if there is no such rule."#;
const RECOVER_SEPARATOR_ROLES: &str = r#"Read only the original rule for whitespace or delimiters BETWEEN ordinary fields. The supplied frame endings and comment introducer have different roles. Exclude those complete tokens from the separator list. An independently shown separator can be a prefix of a longer frame ending. Use exact literal strings and cite the numbered original excerpts. Return only {"tokens":[" "],"rule":null,"evidence":[1]} with the actual tokens and excerpt numbers, or null if the complete list is unresolved. Do not repair ambiguous grammar."#;
const TERMINATORS: &str = r#"Identify only the complete text frame endings shared by ordinary messages. Return JSON with delimiters, an array of complete strings using JSON escapes, and evidence, an array of original excerpt numbers. Include each explicitly allowed alternative. Use clear operative prose if a production is damaged. Return null if the evidence is incomplete, contradictory or limited to a narrower scope."#;
const COMMENTS: &str = r#"Identify only the trailing comment rule for ordinary text frames. Return JSON with status, evidence (an array of excerpt numbers), and prefix only if status is present. Use present for a shared, exact comment introducer, absent only for explicit prohibition, local_only for a narrower rule, conflicting for incompatible applicable rules and unknown for insufficient evidence. Use the exact literal token. Return only this JSON object."#;
const ENCODING: &str = r#"Extract only the explicitly named text encoding of protocol messages. Copy its spelling from the excerpt, together with the excerpt number. Return exactly {"encoding":"the source spelling","evidence":[1]} or null if absent. Do not infer the encoding from example characters."#;
const REVIEW: &str = r#"Audit the shared framing of ordinary logical text messages against the original prose and detailed grammar. A prose summary such as 'space separated' can be refined by the grammar's explicit whitespace rule. Distinguish permitted body separators from message terminators. Check the actual escaped control tokens and do not infer missing tokens. Exceptional message payload layouts are outside this shared framing claim. Return exactly {"entailed":true} if the four proposed aspects match or {"entailed":false} otherwise."#;
const OUTBOUND_EMPTY_REVIEW: &str = r#"Independently review this limited outgoing frame. Does the original source explicitly permit transmitting an ordinary message consisting of its identifier alone followed directly by the proposed delimiter, when the message's own complete definition requires and permits no payload? Check the exact encoding, delimiter and absence of additional required frame fields against the original source. No claim is made about comments, separator alphabets or any accepted input. Reply {"entailed":true} only if the cited source supports every stated outgoing property. Otherwise reply {"entailed":false}."#;
const RECOVER_REVIEW: &str = r#"Do the cited original passages establish all four proposed shared framing properties for ordinary text messages? Check encoding, complete frame endings, field separators and comment syntax independently. Account for explicit grammar and prose together. Answer false if any exact value or its shared applicability is unsupported or contradicted. Return only {"entailed":true} or {"entailed":false}."#;
pub(super) const REVIEW_JSON: &str = r#"root ::= "{" ws "\"entailed\"" ws ":" ws ("true" | "false") ws "}" ws
ws ::= [ \t\r\n]*"#;

const FRAMING_RECOVERY_JSON: &str = r#"
joint ::= "{" ws encoding-field ws "," ws delimiters-field ws "," ws "\"comment_prefix\"" ws ":" ws (string | "null") ws "," ws citations-field ws "}"
terminators ::= "{" ws delimiters-field ws "," ws citations-field ws "}"
encoding ::= "{" ws encoding-field ws "," ws citations-field ws "}"
separators ::= "{" ws "\"tokens\"" ws ":" ws tokens ws "," ws "\"rule\"" ws ":" ws "null" ws "," ws citations-field ws "}"
separator-selection ::= "{" ws "\"rule\"" ws ":" ws separator-value ws "," ws citations-field ws "}"
separator-value ::= string ws "," ws "\"tokens\"" ws ":" ws "[" ws "]" | "null" ws "," ws "\"tokens\"" ws ":" ws tokens
comments ::= "{" ws "\"status\"" ws ":" ws comment-fields ws "}"
comment-fields ::= comment-present | comment-with-evidence | comment-unknown
comment-present ::= "\"present\"" ws "," ws "\"prefix\"" ws ":" ws string ws "," ws citations-field
comment-with-evidence ::= ("\"absent\"" | "\"local_only\"" | "\"conflicting\"") ws "," ws citations-field
comment-unknown ::= "\"unknown\"" ws "," ws "\"evidence\"" ws ":" ws "[" ws "]"
encoding-field ::= "\"encoding\"" ws ":" ws string
delimiters-field ::= "\"delimiters\"" ws ":" ws tokens
citations-field ::= "\"evidence\"" ws ":" ws "[" ws reference (ws "," ws reference)* ws "]"
tokens ::= "[" ws string (ws "," ws string)* ws "]"
string ::= "\"" ([^"\\\x00-\x1F] | "\\" (["\\/bfnrt] | "u" hex hex hex hex))* "\""
hex ::= [0-9a-fA-F]
ws ::= [ \t\n\r]*
"#;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    #[serde(alias = "text_encoding")]
    encoding: Option<String>,
    delimiters: Vec<String>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    comment_prefix: Option<String>,
    evidence: Vec<Citation>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Separators {
    rule: Option<String>,
    tokens: Vec<String>,
    evidence: Vec<Citation>,
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum Citation {
    Number(usize),
    Quote(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Encoding {
    encoding: String,
    evidence: Vec<Citation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Terminators {
    delimiters: Vec<String>,
    evidence: Vec<Citation>,
}

#[derive(Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
enum CommentRule {
    Present {
        prefix: String,
        evidence: Vec<Citation>,
    },
    Absent {
        evidence: Vec<Citation>,
    },
    Unknown {
        #[serde(default, rename = "evidence")]
        _evidence: Vec<Citation>,
    },
    Conflicting {
        evidence: Vec<Citation>,
    },
    LocalOnly {
        evidence: Vec<Citation>,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Assessment {
    entailed: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct FramingProgress {
    failed_joint_proposals: usize,
    proposal: Option<Cited<FrameBoundaries>>,
    terminators: Option<Cited<Vec<String>>>,
    encoding: Option<Cited<String>>,
    separators: Option<Cited<Vec<String>>>,
    separator_recovery: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    unresolved_separator_rule: Option<String>,
    separator_role_recovery: bool,
    confirmed_comment_absence: bool,
    review_recovery: bool,
    full_framing_unresolved: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    repeated_atom_reviewed: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Cited<T> {
    value: T,
    evidence: BTreeSet<usize>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct FrameBoundaries {
    encoding: Option<String>,
    delimiters: Vec<String>,
    comment_prefix: Option<String>,
}

impl<T> Cited<T> {
    fn valid_evidence(&self, excerpt_count: usize) -> bool {
        !self.evidence.is_empty()
            && self
                .evidence
                .iter()
                .all(|index| (1..=excerpt_count).contains(index))
    }
}

impl FramingProgress {
    fn valid(&self, excerpt_count: usize) -> bool {
        self.failed_joint_proposals <= 2
            && self.proposal.as_ref().is_none_or(|part| {
                part.valid_evidence(excerpt_count)
                    && valid_tokens(&part.value.delimiters)
                    && part
                        .value
                        .comment_prefix
                        .as_ref()
                        .is_none_or(|prefix| !prefix.is_empty() && prefix.len() <= 16)
            })
            && [&self.terminators, &self.separators]
                .into_iter()
                .flatten()
                .all(|part| part.valid_evidence(excerpt_count) && valid_tokens(&part.value))
            && self
                .encoding
                .as_ref()
                .is_none_or(|part| part.valid_evidence(excerpt_count))
    }
}

pub(super) struct Offer<'a> {
    source: &'a str,
    excerpts: Vec<Range<usize>>,
    previous_excerpts: Vec<Range<usize>>,
    legacy_excerpts: Vec<Range<usize>>,
}

impl<'a> Offer<'a> {
    pub(super) fn new(ir: &SemanticIr, source: &'a str) -> Option<Self> {
        let legacy_excerpts = Self::legacy_excerpts(ir, source);
        let mut excerpts = legacy_excerpts.clone();
        let mut offered_bytes: usize = excerpts.iter().map(Range::len).sum();
        let mut candidates: Vec<_> = ir
            .graph
            .nodes
            .iter()
            .filter_map(|node| {
                let span = match &node.data {
                    NodeData::Block { span, .. } | NodeData::Table { span, .. } => span,
                    _ => return None,
                };
                if span.len() > MAX_EXCERPT {
                    return None;
                }
                let text = source.get(span.clone())?.to_ascii_lowercase();
                let cues = framing_evidence_cues(&text);
                let expanded = expanded_framing_evidence_cues(&text, cues);
                (expanded != 0).then_some((
                    std::cmp::Reverse(cues.count_ones()),
                    span.start,
                    span.end,
                    expanded,
                ))
            })
            .collect();
        candidates.sort_unstable();
        let threshold = if legacy_excerpts.is_empty() { 2 } else { 3 };
        let fits = |excerpts: &[Range<usize>], bytes, start, end| {
            bytes + end - start <= 2 * MAX_EXCERPT
                && excerpts.len() < 12
                && !excerpts
                    .iter()
                    .any(|span| span.start < end && start < span.end)
        };
        for &(score, start, end, _) in &candidates {
            if score.0 >= threshold && fits(&excerpts, offered_bytes, start, end) {
                excerpts.push(start..end);
                offered_bytes += end - start;
            }
        }
        excerpts.sort_unstable_by_key(|span| span.start);
        let previous_excerpts = excerpts.clone();
        let oversized_tables: Vec<_> = ir
            .graph
            .nodes
            .iter()
            .filter_map(|node| match &node.data {
                NodeData::Table { span, .. } if span.len() > MAX_EXCERPT => Some(span),
                _ => None,
            })
            .collect();
        if !oversized_tables.is_empty() {
            let rows: BTreeSet<_> = ir
                .graph
                .edges
                .iter()
                .filter_map(|edge| match edge.relation {
                    EdgeKind::Evidence {
                        role: EvidenceRole::TableRow,
                        ..
                    } => Some(edge.to.as_str()),
                    _ => None,
                })
                .collect();
            candidates.extend(ir.graph.nodes.iter().filter_map(|node| {
                let NodeData::Evidence { span, quote } = &node.data else {
                    return None;
                };
                if !rows.contains(node.id.as_str())
                    || span.len() > MAX_EXCERPT
                    || !oversized_tables
                        .iter()
                        .any(|table| table.start <= span.start && table.end >= span.end)
                {
                    return None;
                }
                let text = quote.to_ascii_lowercase();
                let cues = expanded_framing_evidence_cues(&text, framing_evidence_cues(&text));
                (cues != 0).then_some((
                    std::cmp::Reverse(cues.count_ones()),
                    span.start,
                    span.end,
                    cues,
                ))
            }));
            candidates.sort_unstable();
        }
        let mut covered_cues = excerpts.iter().fold(0, |covered, span| {
            let text = source[span.clone()].to_ascii_lowercase();
            covered | expanded_framing_evidence_cues(&text, framing_evidence_cues(&text))
        });
        for (_, start, end, cues) in candidates {
            if cues & !covered_cues != 0 && fits(&excerpts, offered_bytes, start, end) {
                excerpts.push(start..end);
                offered_bytes += end - start;
                covered_cues |= cues;
            }
        }
        excerpts.sort_unstable_by_key(|span| span.start);
        (!excerpts.is_empty()).then_some(Self {
            source,
            excerpts,
            previous_excerpts,
            legacy_excerpts,
        })
    }

    fn legacy_excerpts(ir: &SemanticIr, source: &str) -> Vec<Range<usize>> {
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
                || source
                    .get(span.clone())
                    .is_none_or(|text| text.matches("::=").take(3).count() < 3)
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
        if excerpts.values().map(Range::len).sum::<usize>() <= 2 * MAX_EXCERPT {
            excerpts.into_values().collect()
        } else {
            Vec::new()
        }
    }

    fn context(&self) -> String {
        self.numbered(&self.excerpts)
    }

    fn numbered(&self, spans: &[Range<usize>]) -> String {
        serde_json::json!({"numbered_excerpts":spans.iter().enumerate().map(|(i, span)| {
            serde_json::json!({"n":i+1, "text":&self.source[span.clone()]})
        }).collect::<Vec<_>>()})
        .to_string()
    }

    pub(super) fn fingerprint(&self) -> String {
        extraction_fingerprint(&self.context(), &[PROPOSE, SEPARATORS, ENCODING, REVIEW])
    }

    fn matches_fingerprint(&self, fingerprint: &str) -> bool {
        [
            &self.excerpts,
            &self.previous_excerpts,
            &self.legacy_excerpts,
        ]
        .into_iter()
        .filter(|excerpts| !excerpts.is_empty())
        .any(|excerpts| {
            fingerprint
                == extraction_fingerprint(
                    &self.numbered(excerpts),
                    &[PROPOSE, SEPARATORS, ENCODING, REVIEW],
                )
        })
    }

    fn repeated_atom_candidate(
        &self,
        wrapper: &str,
    ) -> Option<(Cited<Vec<String>>, serde_json::Value)> {
        let rules = self.literal_rules();
        let (wrapper_number, production) = rules.get(wrapper)?.as_ref()?;
        let repetition = production.repetition.as_ref()?;
        if repetition.complete_alphabet {
            return None;
        }
        let atom = &repetition.repeated_rule;
        let (atom_number, damaged) = rules.get(atom)?.as_ref()?;
        let (offset, expression, repaired) = self.reconstruct_rule(atom, damaged)?;
        let mut evidence = repaired.dependencies;
        evidence.extend([*wrapper_number, *atom_number]);
        let proposal = serde_json::json!({
            "selected_repetition": wrapper, "repeated_rule":atom, "rule_excerpts":evidence,
            "source_byte_offset":offset, "insertion":damaged.unconfirmed_quote_insertions[0],
            "reconstructed_expression":expression, "field_separators":repaired.tokens,
        });
        Some((
            Cited {
                value: repaired.tokens,
                evidence,
            },
            proposal,
        ))
    }

    pub(super) fn pending_atom_review(&self, progress: &FramingProgress) -> bool {
        progress.full_framing_unresolved
            && progress.valid(self.excerpts.len())
            && !progress.repeated_atom_reviewed
            && progress.separators.is_none()
            && progress
                .unresolved_separator_rule
                .as_deref()
                .and_then(|rule| self.repeated_atom_candidate(rule))
                .is_some()
    }

    pub(super) fn attempt_fingerprint(&self) -> String {
        extraction_fingerprint(
            &self.context(),
            &[
                PROPOSE,
                SEPARATORS,
                ENCODING,
                REVIEW,
                RECOVER_PROPOSAL,
                RECOVER_SEPARATORS,
                RECOVER_SEPARATOR_ROLES,
                TERMINATORS,
                COMMENTS,
                FRAMING_RECOVERY_JSON,
                RECOVER_REVIEW,
                REVIEW_JSON,
                "finite-separator-references-v2",
                "one-or-more-bnf-alphabet-v1",
                INDEPENDENT_SEPARATOR_RULE,
                RECONSTRUCT_SEPARATOR_RULE,
                "bounded-quote-reconstruction-v1",
                "retain-separators-without-encoding-v1",
                "independent-production-candidates-v2",
                "unconfirmed-quote-insertions-v1",
                OUTBOUND_EMPTY_REVIEW,
                ENCODING_REVIEW,
                PROPERTY_REVIEW,
            ],
        )
    }

    fn resolve_citations(&self, citations: &[Citation]) -> Option<BTreeSet<usize>> {
        if citations.is_empty() {
            return None;
        }
        citations
            .iter()
            .map(|citation| match citation {
                Citation::Number(number) => (1..=self.excerpts.len())
                    .contains(number)
                    .then_some(*number),
                Citation::Quote(quote) if !quote.trim().is_empty() => {
                    let mut matches = self
                        .excerpts
                        .iter()
                        .enumerate()
                        .filter(|(_, span)| self.source[(*span).clone()].contains(quote));
                    matches
                        .next()
                        .filter(|_| matches.next().is_none())
                        .map(|(index, _)| index + 1)
                }
                Citation::Quote(_) => None,
            })
            .collect()
    }

    fn encoding_supported(&self, encoding: &str, cited: &BTreeSet<usize>) -> bool {
        !encoding.trim().is_empty()
            && cited.iter().any(|&index| {
                self.source[self.excerpts[index - 1].clone()]
                    .to_ascii_lowercase()
                    .contains(&encoding.to_ascii_lowercase())
            })
    }

    fn evidence_id(span: &Range<usize>) -> String {
        format!("evidence:{}:{}", span.start, span.end)
    }

    pub(super) fn supports_record(&self, id: &str, record: &Record) -> bool {
        let valid = match (id, record.finding.supported_fact()) {
            (TERMINATORS_RECORD, Some(Fact::TextFrameTerminators { delimiters })) => {
                valid_tokens(delimiters)
            }
            (SEPARATORS_RECORD, Some(Fact::TextFrameSeparators { tokens })) => valid_tokens(tokens),
            (COMMENTS_RECORD, Some(Fact::TextFrameComments { prefix })) => prefix
                .as_ref()
                .is_none_or(|prefix| !prefix.is_empty() && prefix.len() <= 16),
            (ENCODING_RECORD, Some(Fact::TextFrameEncoding { encoding })) => {
                let evidence = self
                    .excerpts
                    .iter()
                    .enumerate()
                    .filter(|(_, span)| record.evidence.contains(&Self::evidence_id(span)))
                    .map(|(index, _)| index + 1)
                    .collect();
                self.encoding_supported(encoding, &evidence)
            }
            (
                RECORD,
                Some(Fact::Framing {
                    encoding,
                    delimiters,
                    field_separators,
                    comment_prefix,
                }),
            ) => {
                !encoding.trim().is_empty()
                    && valid_tokens(delimiters)
                    && valid_tokens(field_separators)
                    && comment_prefix
                        .as_ref()
                        .is_none_or(|prefix| !prefix.is_empty() && prefix.len() <= 16)
            }
            (
                RECORD,
                Some(Fact::EmptyTextOutboundFraming {
                    encoding,
                    delimiter,
                }),
            ) => outbound_empty_grammar(encoding, delimiter),
            _ => false,
        };
        valid
            && (record.requires.is_empty()
                || (id == RECORD
                    && matches!(record.finding.supported_fact(), Some(Fact::Framing { .. }))
                    && record
                        .requires
                        .iter()
                        .map(String::as_str)
                        .collect::<BTreeSet<_>>()
                        == BTreeSet::from(PROPERTIES)))
            && !record.evidence.is_empty()
            && record.evidence.iter().all(|id| {
                self.excerpts
                    .iter()
                    .any(|span| Self::evidence_id(span) == *id)
            })
    }

    pub(super) fn bind(&self, review: &FormalizationReview) -> Result<Vec<Node>, String> {
        if !self.matches_fingerprint(&review.fingerprint) {
            return Err(
                "Saved framing interpretation has different original syntax evidence".into(),
            );
        }
        if review.records.is_empty() {
            return Ok(Vec::new());
        }
        if review
            .records
            .iter()
            .any(|(id, record)| record.finding.is_reviewed() || !self.supports_record(id, record))
        {
            return Err("Invalid recorded framing interpretation".into());
        }
        if let Some(record) = review.records.get(RECORD)
            && !record.requires.is_empty()
            && derived_contract(&review.records).as_ref() != Some(record)
        {
            return Err("Invalid recorded framing property dependencies".into());
        }
        Ok(self
            .excerpts
            .iter()
            .filter_map(|span| {
                let id = Self::evidence_id(span);
                review
                    .records
                    .values()
                    .any(|record| record.evidence.contains(&id))
                    .then(|| Node {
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
        self.interpret_resumable(llm, &mut FramingProgress::default(), &mut Vec::new())
    }

    pub(super) fn interpret_resumable(
        &self,
        llm: &LlmCall<'_>,
        progress: &mut FramingProgress,
        issues: &mut Vec<String>,
    ) -> Result<FormalizationReview, LlmCallResult> {
        let mut ask = |prompt: &str, data: &str| {
            let tokens = llm.max_tokens().min(512);
            let response = if prompt == REVIEW_REPEATED_ATOM {
                llm.evidence_review(|| llm.run_text_choice_step(prompt, data, 2))
            } else if let Some(grammar) = response_grammar(prompt, self.excerpts.len()) {
                let run = || llm.run_text_grammar_step(prompt, data, tokens, &grammar);
                if matches!(
                    prompt,
                    RECOVER_REVIEW | OUTBOUND_EMPTY_REVIEW | ENCODING_REVIEW | PROPERTY_REVIEW
                ) {
                    llm.evidence_review(run)
                } else {
                    run()
                }
            } else {
                llm.run_semantic_text_step(
                    prompt,
                    data,
                    tokens,
                    matches!(prompt, REVIEW | RECONSTRUCT_SEPARATOR_RULE),
                )
            };
            match response {
                Err(LlmCallResult::BlankTextCompletion) => Ok(String::new()),
                result => result,
            }
        };
        self.interpret_with_partial(progress, issues, &mut ask)
    }

    fn interpret_with_partial<E>(
        &self,
        progress: &mut FramingProgress,
        issues: &mut Vec<String>,
        ask: &mut impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<FormalizationReview, E> {
        if self.pending_atom_review(progress) {
            // Previous property reviews are already checkpointed. Only the new
            // separator hypothesis and the full contract need a decision.
            progress.full_framing_unresolved = false;
            let result = self.interpret_from(progress, issues, &mut *ask)?;
            progress.full_framing_unresolved = result.records.is_empty();
            return Ok(result);
        }
        let mut review =
            if !progress.full_framing_unresolved || !progress.valid(self.excerpts.len()) {
                let review = self.interpret_from(progress, issues, &mut *ask)?;
                if !review.records.is_empty() {
                    return Ok(review);
                }
                if progress.separators.is_none() {
                    progress.full_framing_unresolved = true;
                    self.review_empty_outbound(progress, issues, &mut *ask)?
                } else {
                    review
                }
            } else {
                self.review_empty_outbound(progress, issues, &mut *ask)?
            };
        let proposal = progress.proposal.as_ref();
        let endings = progress
            .terminators
            .as_ref()
            .map(|part| (&part.value, &part.evidence))
            .or_else(|| proposal.map(|part| (&part.value.delimiters, &part.evidence)));
        let candidates = [
            progress.encoding.as_ref().map(|part| {
                (
                    ENCODING_RECORD,
                    Fact::TextFrameEncoding {
                        encoding: part.value.clone(),
                    },
                    &part.evidence,
                )
            }),
            endings.map(|(delimiters, evidence)| {
                (
                    TERMINATORS_RECORD,
                    Fact::TextFrameTerminators {
                        delimiters: delimiters.clone(),
                    },
                    evidence,
                )
            }),
            proposal.map(|part| {
                (
                    COMMENTS_RECORD,
                    Fact::TextFrameComments {
                        prefix: part.value.comment_prefix.clone(),
                    },
                    &part.evidence,
                )
            }),
            progress.separators.as_ref().map(|part| {
                (
                    SEPARATORS_RECORD,
                    Fact::TextFrameSeparators {
                        tokens: part.value.clone(),
                    },
                    &part.evidence,
                )
            }),
        ];
        for (id, fact, cited) in candidates.into_iter().flatten() {
            let request = format!(
                "Original source excerpts\n{}\nCited excerpt numbers\n{}\nProposed property\n{}",
                self.context(),
                serde_json::json!(cited),
                serde_json::json!(&fact),
            );
            let prompt = if id == ENCODING_RECORD {
                ENCODING_REVIEW
            } else {
                PROPERTY_REVIEW
            };
            if let Ok(Assessment { entailed: true }) = parse_stage_response(&ask(prompt, &request)?)
            {
                review.records.insert(
                    id.into(),
                    Record {
                        evidence: cited
                            .iter()
                            .map(|index| Self::evidence_id(&self.excerpts[index - 1]))
                            .collect(),
                        requires: BTreeSet::new(),
                        finding: Finding::ModelSupported { fact },
                    },
                );
            }
        }
        if !issues.iter().any(|issue| {
            issue.starts_with("review/") && issue.ends_with("/semantic_review_rejection")
        }) && let Some(contract) = derived_contract(&review.records)
        {
            let request = format!(
                "Original source excerpts\n{}\nProposed framing\n{}",
                self.context(),
                serde_json::json!(contract.finding.supported_fact())
            );
            if let Ok(Assessment { entailed: true }) =
                parse_stage_response(&ask(RECOVER_REVIEW, &request)?)
            {
                review.records.insert(RECORD.into(), contract);
            }
        }
        Ok(review)
    }

    fn review_empty_outbound<E>(
        &self,
        progress: &FramingProgress,
        issues: &mut Vec<String>,
        mut ask: impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<FormalizationReview, E> {
        let empty = || FormalizationReview {
            position_reviews: Vec::new(),
            fingerprint: self.fingerprint(),
            records: BTreeMap::new(),
        };
        let (Some(proposal), Some(encoding)) = (&progress.proposal, &progress.encoding) else {
            return Ok(empty());
        };
        let Some(delimiter) = proposal
            .value
            .delimiters
            .iter()
            .filter(|delimiter| outbound_empty_grammar(&encoding.value, delimiter))
            .min_by_key(|delimiter| (delimiter.len(), *delimiter))
        else {
            return Ok(empty());
        };
        let fact = Fact::EmptyTextOutboundFraming {
            encoding: encoding.value.clone(),
            delimiter: delimiter.clone(),
        };
        let spans = proposal
            .evidence
            .union(&encoding.evidence)
            .map(|&index| &self.excerpts[index - 1])
            .collect::<Vec<_>>();
        let source = spans
            .iter()
            .map(|span| &self.source[(*span).clone()])
            .collect::<Vec<_>>()
            .join("\n");
        let context = format!(
            "Cited source\n{source}\nProposed scope\n{}",
            serde_json::json!(fact)
        );
        match parse_stage_response::<Assessment>(&ask(OUTBOUND_EMPTY_REVIEW, &context)?) {
            Ok(Assessment { entailed: true }) => {
                Ok(self.review_result(Ok(Assessment { entailed: true }), 1, fact, spans, issues))
            }
            Ok(_) => {
                issues.push("outbound_empty/1/semantic_review_rejection".into());
                Ok(empty())
            }
            Err(reason) => {
                issues.push(format!("outbound_empty/1/{reason}"));
                Ok(empty())
            }
        }
    }

    fn rule_definitions(&self) -> BTreeMap<String, Option<RuleDefinition>> {
        let mut definitions = BTreeMap::new();
        for (index, span) in self.excerpts.iter().enumerate() {
            let mut lines = self.source[span.clone()].lines().peekable();
            while let Some(line) = lines.next() {
                if production_expression(line).is_none() {
                    continue;
                }
                let mut lines_of_rule = line.to_owned();
                while let Some(continuation) =
                    lines.next_if(|line| line.trim_start().starts_with(['|', '/']))
                {
                    lines_of_rule.push('\n');
                    lines_of_rule.push_str(continuation);
                }
                let Some((name, expression, dialect)) = production_expression(&lines_of_rule)
                else {
                    continue;
                };
                definitions
                    .entry(name)
                    .and_modify(|previous| *previous = None)
                    .or_insert(Some(RuleDefinition {
                        excerpt: index + 1,
                        expression: expression.into(),
                        expression_start: {
                            let mut matches =
                                self.source[span.clone()].match_indices(&lines_of_rule);
                            let first = matches.next();
                            first
                                .filter(|_| matches.next().is_none())
                                .map(|(offset, _)| {
                                    span.start
                                        + offset
                                        + (expression.as_ptr() as usize
                                            - lines_of_rule.as_ptr() as usize)
                                })
                        },
                        dialect,
                    }));
            }
        }
        definitions
    }

    fn literal_rules(&self) -> BTreeMap<String, Option<(usize, LiteralProduction)>> {
        let definitions = self.rule_definitions();
        definitions
            .iter()
            .map(|(name, definition)| {
                let rule = definition.as_ref().map(|definition| {
                    let mut budget = 64;
                    let resolved = resolve_production(
                        name,
                        definition,
                        &definitions,
                        &mut BTreeSet::new(),
                        &mut budget,
                    );
                    (definition.excerpt, resolved)
                });
                (name.clone(), rule)
            })
            .collect()
    }

    #[cfg(test)]
    fn interpret_with<E>(
        &self,
        issues: &mut Vec<String>,
        ask: impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<FormalizationReview, E> {
        self.interpret_from(&mut FramingProgress::default(), issues, ask)
    }

    fn interpret_from<E>(
        &self,
        progress: &mut FramingProgress,
        issues: &mut Vec<String>,
        mut ask: impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<FormalizationReview, E> {
        if !progress.valid(self.excerpts.len()) {
            *progress = FramingProgress::default();
        }
        let context = self.context();
        let empty = || FormalizationReview {
            position_reviews: Vec::new(),
            fingerprint: self.fingerprint(),
            records: BTreeMap::new(),
        };
        if progress.proposal.is_none() {
            for (index, prompt) in [PROPOSE, RECOVER_PROPOSAL]
                .into_iter()
                .enumerate()
                .skip(progress.failed_joint_proposals)
            {
                match self.proposal(&ask(prompt, &context)?) {
                    Ok(proposal) => {
                        progress.proposal = Some(proposal);
                        break;
                    }
                    Err(reason) => {
                        progress.failed_joint_proposals = index + 1;
                        issues.push(format!("proposal/{}/{reason}", index + 1));
                    }
                }
            }
        }
        if progress.proposal.is_none() {
            match self.focused_proposal(&context, &mut progress.terminators, &mut ask)? {
                Ok(proposal) => progress.proposal = Some(proposal),
                Err(reason) => {
                    issues.push(reason);
                    return Ok(empty());
                }
            }
        }
        let proposal = progress
            .proposal
            .as_mut()
            .expect("assigned framing proposal");
        if progress
            .encoding
            .as_ref()
            .is_some_and(|part| !self.encoding_supported(&part.value, &part.evidence))
        {
            progress.encoding = None;
        }
        if progress.encoding.is_none() {
            let proposed_encoding = proposal
                .value
                .encoding
                .as_ref()
                .filter(|encoding| self.encoding_supported(encoding, &proposal.evidence))
                .map(|encoding| Cited {
                    value: encoding.clone(),
                    evidence: proposal.evidence.clone(),
                });
            progress.encoding = if proposed_encoding.is_some() {
                proposed_encoding
            } else {
                match self.encoding(&ask(ENCODING, &context)?) {
                    Ok(encoding) => Some(encoding),
                    Err(reason) => {
                        issues.push(format!("encoding/1/{reason}"));
                        None
                    }
                }
            };
        }
        if progress.failed_joint_proposals == 1
            && proposal.value.comment_prefix.is_none()
            && !progress.confirmed_comment_absence
        {
            match self.comment_rule(&ask(COMMENTS, &context)?) {
                Ok(comment) => {
                    progress.confirmed_comment_absence = comment.value.is_none();
                    proposal.value.comment_prefix = comment.value;
                    proposal.evidence.extend(comment.evidence);
                }
                Err(reason) => {
                    issues.push(reason);
                    return Ok(empty());
                }
            }
        }
        if progress.separators.is_none() {
            let rules = self.literal_rules();
            let roles = serde_json::json!({
                "frame_endings": proposal.value.delimiters,
                "comment_introducer": proposal.value.comment_prefix,
            });
            let separator_roles =
                format!("{context}\nProposed frame boundaries and comment role\n{roles}");
            let check_roles = |part: Cited<Vec<String>>| {
                if part.value.iter().any(|token| {
                    proposal.value.delimiters.contains(token)
                        || proposal.value.comment_prefix.as_ref() == Some(token)
                }) {
                    return Err("overlapping_framing_roles");
                }
                Ok(part)
            };
            let parse = |response: &str| self.separators(response, &rules).and_then(check_roles);
            if !progress.separator_recovery {
                let available: Vec<_> = rules
                    .iter()
                    .map(|(name, rule)| (name, rule.as_ref()))
                    .collect();
                let separator_context = format!(
                    "{context}\nLiteral grammar observations (complete describes a finite language; repetition.complete_alphabet describes only the alphabet of one-or-more repetitions). Unconfirmed quote insertions are diagnostics and must not be used as evidence.\n{}",
                    serde_json::json!(available)
                );
                let response = ask(SEPARATORS, &separator_context)?;
                match parse(&response) {
                    Ok(separators) => progress.separators = Some(separators),
                    Err(reason @ ("incomplete_literal_rule" | "ambiguous_literal_rule")) => {
                        issues.push(format!("separators/1/{reason}"));
                        progress.unresolved_separator_rule =
                            self.unresolved_separator_rule(&response, &rules);
                        if progress.unresolved_separator_rule.is_none() {
                            issues.push("separators/independent/ambiguous_source_binding".into());
                            return Ok(empty());
                        }
                        progress.separator_recovery = true;
                    }
                    Err(reason) => {
                        progress.separator_recovery = true;
                        issues.push(format!("separators/1/{reason}"));
                    }
                }
            }
            if progress.separators.is_none()
                && !progress.repeated_atom_reviewed
                && let Some((separators, proposal)) = progress
                    .unresolved_separator_rule
                    .as_deref()
                    .and_then(|rule| self.repeated_atom_candidate(rule))
            {
                let request =
                    format!("{separator_roles}\nProposed repair to the repeated atom\n{proposal}");
                let verdict = ask(REVIEW_REPEATED_ATOM, &request)?;
                progress.repeated_atom_reviewed = true;
                if verdict.trim() == "1"
                    && let Ok(accepted) = check_roles(separators)
                {
                    issues.push(format!("separators/verified_repeated_atom/{proposal}"));
                    progress.separators = Some(accepted);
                } else {
                    issues.push("separators/repeated_atom_not_confirmed".into());
                }
            }
            if progress.separators.is_none()
                && let Some(rule) = &progress.unresolved_separator_rule
            {
                // A competing definition has no single set of intact literals
                // against which an independently complete rule can be checked.
                let Some(Some((damaged_index, damaged))) = rules.get(rule) else {
                    return Ok(empty());
                };
                if !damaged.unconfirmed_quote_insertions.is_empty() {
                    let source_span = &self.excerpts[*damaged_index - 1];
                    let provenance = serde_json::json!({
                        "rule": rule,
                        "excerpt": damaged_index,
                        "source_span": source_span,
                        "insertions": damaged.unconfirmed_quote_insertions,
                    });
                    let issue = format!("separators/unconfirmed_quote_insertions/{provenance}");
                    if !issues.contains(&issue) {
                        issues.push(issue);
                    }
                }
                if let Some((offset, expression, reparsed)) = self.reconstruct_rule(rule, damaged) {
                    let candidates = [serde_json::json!({
                        "expression": expression,
                        "source_byte_offset": offset,
                        "insertion": damaged.unconfirmed_quote_insertions[0],
                    })];
                    let request = serde_json::json!({
                        "rule": rule, "original_excerpt": damaged_index,
                        "source": serde_json::from_str::<serde_json::Value>(&context).expect("numbered excerpts"),
                        "candidates": candidates,
                    });
                    let response = ask(RECONSTRUCT_SEPARATOR_RULE, &request.to_string())?;
                    if let Ok(separators) = self
                        .verified_reconstruction(
                            &response,
                            rule,
                            *damaged_index,
                            &expression,
                            reparsed,
                        )
                        .and_then(check_roles)
                    {
                        let provenance = serde_json::json!({
                            "rule": rule, "candidate": candidates[0], "evidence": separators.evidence,
                        });
                        issues.push(format!(
                            "separators/verified_quote_reconstruction/{provenance}"
                        ));
                        progress.separators = Some(separators);
                    }
                }
                if progress.separators.is_none() {
                    let candidates = rules
                        .iter()
                        .filter_map(|(name, definition)| {
                            let (index, production) = definition.as_ref()?;
                            (name != rule
                                && production.has_complete_alphabet()
                                && damaged
                                    .tokens
                                    .iter()
                                    .all(|token| production.tokens.contains(token)))
                            .then_some((name, (index, production)))
                        })
                        .collect::<BTreeMap<_, _>>();
                    if candidates.is_empty() {
                        return Ok(empty());
                    }
                    let context = format!(
                        "{separator_roles}\nUnresolved separator rule: {rule}\nIndependent literal candidates: {}",
                        serde_json::json!(candidates)
                    );
                    let response = ask(INDEPENDENT_SEPARATOR_RULE, &context)?;
                    let independent = self
                        .independent_separators(&response, &candidates)
                        .and_then(check_roles);
                    match independent {
                        Ok(mut separators) => {
                            separators.evidence.insert(*damaged_index);
                            progress.separators = Some(separators);
                        }
                        Err(reason) => {
                            issues.push(format!("separators/independent/{reason}"));
                            return Ok(empty());
                        }
                    }
                }
            }
            if progress.separators.is_none() && !progress.separator_role_recovery {
                match parse(&ask(RECOVER_SEPARATORS, &separator_roles)?) {
                    Ok(separators) => progress.separators = Some(separators),
                    Err("overlapping_framing_roles") => {
                        progress.separator_role_recovery = true;
                        issues.push("separators/2/overlapping_framing_roles".into());
                    }
                    Err(reason) => {
                        issues.push(format!("separators/2/{reason}"));
                        return Ok(empty());
                    }
                }
            }
            if progress.separators.is_none() {
                match parse(&ask(RECOVER_SEPARATOR_ROLES, &separator_roles)?) {
                    Ok(separators) => progress.separators = Some(separators),
                    Err(reason) => {
                        issues.push(format!("separators/3/{reason}"));
                        return Ok(empty());
                    }
                }
            }
        }
        let Some(encoding) = progress.encoding.as_ref() else {
            return Ok(empty());
        };
        let separators = progress
            .separators
            .as_ref()
            .expect("assigned field separators");
        let cited_indices: BTreeSet<_> =
            [&proposal.evidence, &encoding.evidence, &separators.evidence]
                .into_iter()
                .flatten()
                .copied()
                .collect();
        let spans = cited_indices
            .into_iter()
            .map(|index| &self.excerpts[index - 1])
            .collect::<Vec<_>>();
        let cited = spans
            .iter()
            .map(|span| &self.source[(*span).clone()])
            .collect::<Vec<_>>()
            .join("\n");
        let fact = Fact::Framing {
            encoding: encoding.value.clone(),
            delimiters: proposal.value.delimiters.clone(),
            field_separators: separators.value.clone(),
            comment_prefix: proposal.value.comment_prefix.clone(),
        };
        let request = format!(
            "Original cited sections\n{cited}\nProposed framing\n{}",
            serde_json::json!(fact)
        );
        if !progress.review_recovery {
            match parse_stage_response::<Assessment>(&ask(REVIEW, &request)?) {
                Err(reason) => {
                    issues.push(format!("review/1/{reason}"));
                    progress.review_recovery = true;
                }
                result => return Ok(self.review_result(result, 1, fact, spans, issues)),
            }
        }
        let result = parse_stage_response::<Assessment>(&ask(RECOVER_REVIEW, &request)?);
        Ok(self.review_result(result, 2, fact, spans, issues))
    }

    fn review_result(
        &self,
        result: Result<Assessment, &'static str>,
        attempt: usize,
        fact: Fact,
        spans: Vec<&Range<usize>>,
        issues: &mut Vec<String>,
    ) -> FormalizationReview {
        let mut records = BTreeMap::new();
        match result {
            Ok(Assessment { entailed: true }) => {
                records.insert(
                    RECORD.into(),
                    Record {
                        evidence: spans.into_iter().map(Self::evidence_id).collect(),
                        requires: BTreeSet::new(),
                        finding: Finding::ModelSupported { fact },
                    },
                );
            }
            Ok(Assessment { entailed: false }) => {
                issues.push(format!("review/{attempt}/semantic_review_rejection"));
            }
            Err(reason) => {
                issues.push(format!("review/{attempt}/{reason}"));
            }
        }
        FormalizationReview {
            position_reviews: Vec::new(),
            fingerprint: self.fingerprint(),
            records,
        }
    }

    fn focused_proposal<E>(
        &self,
        context: &str,
        saved_terminators: &mut Option<Cited<Vec<String>>>,
        ask: &mut impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<Result<Cited<FrameBoundaries>, String>, E> {
        if saved_terminators.is_none() {
            let response = ask(TERMINATORS, context)?;
            match self.terminators(&response) {
                Ok(terminators) => *saved_terminators = Some(terminators),
                Err(reason) => return Ok(Err(format!("terminators/1/{reason}"))),
            }
        }
        let terminal = saved_terminators.as_ref().expect("assigned frame endings");
        Ok(self.comment_rule(&ask(COMMENTS, context)?).map(|comment| {
            let mut evidence = comment.evidence;
            evidence.extend(&terminal.evidence);
            Cited {
                value: FrameBoundaries {
                    encoding: None,
                    delimiters: terminal.value.clone(),
                    comment_prefix: comment.value,
                },
                evidence,
            }
        }))
    }

    fn comment_rule(&self, response: &str) -> Result<Cited<Option<String>>, String> {
        let rule = parse_stage_response::<CommentRule>(response)
            .map_err(|reason| format!("comments/1/{reason}"))?;
        let (prefix, citations, issue) = match rule {
            CommentRule::Present { prefix, evidence }
                if !prefix.is_empty() && prefix.len() <= 16 =>
            {
                (Some(prefix), evidence, None)
            }
            CommentRule::Present { evidence, .. } => {
                (None, evidence, Some("unsupported_interpretation"))
            }
            CommentRule::Absent { evidence } => (None, evidence, None),
            CommentRule::Unknown { .. } => {
                return Err("comments/1/insufficient_source_evidence".into());
            }
            CommentRule::Conflicting { evidence } => {
                (None, evidence, Some("contradictory_interpretation"))
            }
            CommentRule::LocalOnly { evidence } => (None, evidence, Some("local_applicability")),
        };
        let evidence = self
            .resolve_citations(&citations)
            .ok_or("comments/1/invalid_evidence_reference")?;
        if let Some(issue) = issue {
            return Err(format!("comments/1/{issue}"));
        }
        Ok(Cited {
            value: prefix,
            evidence,
        })
    }

    fn terminators(&self, response: &str) -> Result<Cited<Vec<String>>, &'static str> {
        let mut termini = parse_stage_response::<Terminators>(response)?;
        termini.delimiters.iter_mut().for_each(normalize_controls);
        let evidence = self
            .resolve_citations(&termini.evidence)
            .ok_or("invalid_evidence_reference")?;
        if !valid_tokens(&termini.delimiters) {
            return Err("unsupported_interpretation");
        }
        Ok(Cited {
            value: termini.delimiters,
            evidence,
        })
    }

    fn encoding(&self, response: &str) -> Result<Cited<String>, &'static str> {
        let encoding = parse_stage_response::<Encoding>(response)?;
        let evidence = self
            .resolve_citations(&encoding.evidence)
            .ok_or("invalid_evidence_reference")?;
        if !self.encoding_supported(&encoding.encoding, &evidence) {
            return Err("unsupported_interpretation");
        }
        Ok(Cited {
            value: encoding.encoding,
            evidence,
        })
    }

    fn proposal(&self, response: &str) -> Result<Cited<FrameBoundaries>, &'static str> {
        let mut proposal = parse_stage_response::<Proposal>(response)?;
        let evidence = self
            .resolve_citations(&proposal.evidence)
            .ok_or("invalid_evidence_reference")?;
        proposal.delimiters.iter_mut().for_each(normalize_controls);
        if !valid_tokens(&proposal.delimiters)
            || proposal
                .comment_prefix
                .as_ref()
                .is_some_and(|prefix| prefix.is_empty() || prefix.len() > 16)
        {
            return Err("unsupported_interpretation");
        }
        Ok(Cited {
            value: FrameBoundaries {
                encoding: proposal.encoding,
                delimiters: proposal.delimiters,
                comment_prefix: proposal.comment_prefix,
            },
            evidence,
        })
    }

    fn independent_separators(
        &self,
        response: &str,
        candidates: &BTreeMap<&String, (&usize, &LiteralProduction)>,
    ) -> Result<Cited<Vec<String>>, &'static str> {
        let selection = parse_stage_response::<Separators>(response)?;
        let mut evidence = self
            .resolve_citations(&selection.evidence)
            .ok_or("invalid_evidence_reference")?;
        let (index, production) = if let Some(rule) = selection.rule {
            if !selection.tokens.is_empty() {
                return Err("contradictory_interpretation");
            }
            let name = canonical_rule_name(&rule).map_err(|()| "invalid_rule_name")?;
            candidates
                .get(&name)
                .copied()
                .ok_or("no_supported_definition")?
        } else {
            let mut tokens = selection.tokens;
            tokens.iter_mut().for_each(normalize_controls);
            if !valid_tokens(&tokens) {
                return Err("unsupported_interpretation");
            }
            let mut matches = candidates.values().copied().filter(|(index, production)| {
                evidence.contains(index)
                    && production.tokens.len() == tokens.len()
                    && production.tokens.iter().all(|token| tokens.contains(token))
            });
            let selected = matches.next().ok_or("no_supported_definition")?;
            if matches.next().is_some() {
                return Err("ambiguous_source_binding");
            }
            selected
        };
        if !evidence.contains(index) {
            return Err("invalid_evidence_reference");
        }
        evidence.extend(&production.dependencies);
        Ok(Cited {
            value: production.tokens.clone(),
            evidence,
        })
    }

    fn unresolved_separator_rule(
        &self,
        response: &str,
        rules: &BTreeMap<String, Option<(usize, LiteralProduction)>>,
    ) -> Option<String> {
        let selection = parse_stage_response::<Separators>(response).ok()?;
        if let Some(rule) = selection.rule {
            return canonical_rule_name(&rule).ok();
        }
        let evidence = self.resolve_citations(&selection.evidence)?;
        let mut tokens = selection.tokens;
        tokens.iter_mut().for_each(normalize_controls);
        let mut damaged = damaged_literal_rules(rules, &evidence, &tokens);
        let name = damaged.next()?;
        damaged.next().is_none().then(|| name.clone())
    }

    pub(super) fn verify_wire_repairs<E>(
        source: &'a str,
        excerpts: Vec<Range<usize>>,
        ask: &mut impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<Vec<serde_json::Value>, E> {
        let offer = Self {
            source,
            excerpts,
            previous_excerpts: Vec::new(),
            legacy_excerpts: Vec::new(),
        };
        let mut verified = Vec::new();
        for (rule, definition) in offer
            .literal_rules()
            .into_iter()
            .filter(|(_, definition)| {
                definition.as_ref().is_some_and(|(_, production)| {
                    !production.unconfirmed_quote_insertions.is_empty()
                })
            })
            .take(4)
        {
            let Some((index, damaged)) = definition else {
                continue;
            };
            let Some((offset, expression, reparsed)) = offer.reconstruct_rule(&rule, &damaged)
            else {
                continue;
            };
            let candidate = serde_json::json!({
                "expression": expression, "source_byte_offset": offset,
                "insertion": damaged.unconfirmed_quote_insertions[0],
            });
            let request = serde_json::json!({
                "rule": rule, "original_excerpt": index,
                "source": serde_json::from_str::<serde_json::Value>(&offer.context()).expect("numbered excerpts"),
                "candidates": [candidate.clone()],
            });
            let response = ask(RECONSTRUCT_SEPARATOR_RULE, &request.to_string())?;
            if let Ok(accepted) =
                offer.verified_reconstruction(&response, &rule, index, &expression, reparsed)
            {
                verified.push(serde_json::json!({
                    "rule": rule, "candidate": candidate,
                    "source_spans": accepted.evidence.iter().map(|number| &offer.excerpts[number - 1]).collect::<Vec<_>>(),
                }));
            }
        }
        for (index, rule, expression, candidate, dependencies) in offer
            .bounded_bnf_repairs()
            .into_iter()
            .take(4usize.saturating_sub(verified.len()))
        {
            if verified.iter().any(|entry| entry["rule"] == rule) {
                continue;
            }
            let request = serde_json::json!({
                "rule": rule, "original_excerpt": index,
                "source": serde_json::from_str::<serde_json::Value>(&offer.context()).expect("numbered excerpts"),
                "candidates": [candidate.clone()],
            });
            if candidate["requires_identifier_proposal"] == true
                && parse_stage_response::<String>(&ask(
                    PROPOSE_BNF_IDENTIFIER,
                    &request.to_string(),
                )?)
                .ok()
                .as_deref()
                    != Some(rule.as_str())
            {
                continue;
            }
            let response = ask(RECONSTRUCT_SEPARATOR_RULE, &request.to_string())?;
            if let Ok(accepted) = offer.verified_reconstruction(
                &response,
                &rule,
                index,
                &expression,
                LiteralProduction {
                    dependencies,
                    ..LiteralProduction::new(Vec::new(), false)
                },
            ) {
                verified.push(serde_json::json!({
                    "rule": rule, "candidate": candidate,
                    "source_spans": accepted.evidence.iter().map(|number| &offer.excerpts[number - 1]).collect::<Vec<_>>(),
                }));
            }
        }
        Ok(verified)
    }

    fn bounded_bnf_repairs(&self) -> Vec<BnfRepair> {
        let definitions = self.rule_definitions();
        let defined: BTreeSet<_> = definitions
            .iter()
            .filter(|(_, definition)| {
                definition
                    .as_ref()
                    .is_some_and(|rule| rule.dialect == GrammarDialect::Bnf)
            })
            .map(|(name, _)| name.clone())
            .collect();
        let referenced: BTreeSet<_> = definitions
            .values()
            .flatten()
            .filter(|rule| rule.dialect == GrammarDialect::Bnf)
            .filter_map(|rule| bnf_references(&rule.expression))
            .flatten()
            .collect();
        let dangling = referenced
            .iter()
            .filter(|name| !definitions.contains_key(*name))
            .cloned()
            .collect();
        let mut candidates = Vec::new();
        for (index, span) in self.excerpts.iter().enumerate() {
            let mut offset = span.start;
            let mut lines = self.source[span.clone()].split_inclusive('\n').peekable();
            while let Some(line) = lines.next() {
                let start = offset;
                offset += line.len();
                // Do not repair a partial view of a multiline production.
                if lines
                    .peek()
                    .is_some_and(|next| next.trim_start().starts_with('|'))
                {
                    continue;
                }
                let line = line.trim_end();
                let Some((header, operator, expression)) = bnf_production_parts(line) else {
                    continue;
                };
                if header.trim().len() > 64 || expression.len() > 512 {
                    continue;
                }
                let header_text = header.trim();
                let Some(name) = bnf_delimited_name(header_text) else {
                    continue;
                };
                let spelled = format!("<{name}>");
                let mut requires_identifier_proposal = false;
                let rule = if let Some(matched) = unique_bnf_neighbor(&spelled, &dangling)
                    .filter(|_| header_text != spelled || !referenced.contains(&spelled))
                {
                    matched.to_owned()
                } else {
                    // Do not prefer one plausible dangling name over another.
                    if dangling.iter().any(|name| bnf_one_edit(&spelled, name)) {
                        continue;
                    }
                    if !header_text.starts_with(['<', '('])
                        && header_text.ends_with('>')
                        && !referenced.contains(&spelled)
                        && dangling.len() == 1
                        && let Some(candidate) = dangling.first()
                    {
                        requires_identifier_proposal = true;
                        candidate.clone()
                    } else {
                        spelled
                    }
                };
                let mut edits = Vec::new();
                if header_text != rule {
                    if definitions.contains_key(&rule) {
                        continue;
                    }
                    edits.push(BnfEdit {
                        offset: start + header.len() - header.trim_start().len(),
                        original: header_text.into(),
                        replacement: rule.clone(),
                    });
                } else if (operator == "::="
                    && !definitions.get(&rule).is_some_and(Option::is_some))
                    || (operator != "::=" && definitions.contains_key(&rule))
                {
                    continue;
                }
                if operator != "::=" {
                    edits.push(BnfEdit {
                        offset: start + header.len(),
                        original: operator.into(),
                        replacement: "::=".into(),
                    });
                }
                let expression_start = start + header.len() + operator.len();
                let header_edits = edits.len();
                let mut repaired = String::new();
                if bnf_references(expression).is_some() {
                    repaired.push_str(expression);
                } else {
                    let mut alternative_start = expression_start;
                    for (n, alternative) in expression.split('|').enumerate() {
                        // A pipe inside a possible quoted literal is not a safe edit boundary.
                        let remainder = &expression[alternative_start - expression_start..];
                        let mut chars = remainder.trim_start().chars();
                        if quoted_literal(&mut chars).is_some_and(|literal| literal.contains('|')) {
                            break;
                        }
                        if n > 0 {
                            repaired.push('|');
                        }
                        let token = alternative.trim();
                        if bnf_references(alternative).is_some() {
                            repaired.push_str(alternative);
                        } else {
                            let replacement = if let Some(edit) = quote_insertion(token, 0) {
                                let mut value = token.to_owned();
                                value.insert(edit.expression_byte_offset, edit.quote);
                                Some(value)
                            } else if token.starts_with(['<', '(']) || token.ends_with(['>', ')']) {
                                bnf_delimited_name(token).map(|name| {
                                    let spelled = format!("<{name}>");
                                    if definitions.contains_key(&spelled) || spelled == rule {
                                        spelled
                                    } else {
                                        unique_bnf_neighbor(&spelled, &defined)
                                            .unwrap_or(&spelled)
                                            .to_owned()
                                    }
                                })
                            } else {
                                None
                            };
                            let Some(replacement) = replacement else {
                                break;
                            };
                            let prefix = alternative.len() - alternative.trim_start().len();
                            edits.push(BnfEdit {
                                offset: alternative_start + prefix,
                                original: token.into(),
                                replacement: replacement.clone(),
                            });
                            repaired.push_str(&alternative[..prefix]);
                            repaired.push_str(&replacement);
                            repaired.push_str(&alternative[prefix + token.len()..]);
                        }
                        alternative_start += alternative.len() + 1;
                    }
                    if alternative_start != expression_start + expression.len() + 1 {
                        continue;
                    }
                }
                if let Some(references) = bnf_reference_spans(&repaired) {
                    let mut reference_edits = Vec::new();
                    for span in references {
                        let name = &repaired[span.clone()];
                        if name == rule || definitions.contains_key(name) {
                            continue;
                        }
                        let Some(replacement) = unique_bnf_neighbor(name, &defined) else {
                            continue;
                        };
                        // Map the reference back through any earlier literal or bracket edits.
                        let mut delta = 0isize;
                        for edit in edits.iter().skip(header_edits) {
                            let mapped =
                                (edit.offset - expression_start).saturating_add_signed(delta);
                            if mapped >= span.end {
                                break;
                            }
                            if mapped + edit.replacement.len() > span.start {
                                delta = isize::MIN;
                                break;
                            }
                            delta += edit.replacement.len() as isize - edit.original.len() as isize;
                        }
                        if delta != isize::MIN {
                            reference_edits.push((
                                span.clone(),
                                BnfEdit {
                                    offset: expression_start
                                        + span.start.saturating_add_signed(-delta),
                                    original: name.to_owned(),
                                    replacement: replacement.to_owned(),
                                },
                            ));
                        }
                    }
                    for (span, edit) in reference_edits.into_iter().rev() {
                        repaired.replace_range(span, &edit.replacement);
                        edits.push(edit);
                    }
                    edits.sort_by_key(|edit| edit.offset);
                }
                if edits.is_empty() || edits.len() > 4 {
                    continue;
                }
                let Some(mut pending) = bnf_references(&repaired) else {
                    continue;
                };
                let mut visited = BTreeSet::from([rule.clone()]);
                let mut dependencies = BTreeSet::new();
                let mut valid = true;
                while let Some(reference) = pending.pop() {
                    if !visited.insert(reference.clone()) {
                        continue;
                    }
                    if visited.len() > 32 {
                        valid = false;
                        break;
                    }
                    let Some(Some(dependency)) = definitions.get(&reference) else {
                        valid = false;
                        break;
                    };
                    let Some(references) = (dependency.dialect == GrammarDialect::Bnf)
                        .then(|| bnf_references(&dependency.expression))
                        .flatten()
                    else {
                        valid = false;
                        break;
                    };
                    dependencies.insert(dependency.excerpt);
                    pending.extend(references);
                }
                if !valid {
                    continue;
                }
                let candidate = serde_json::json!({
                    "expression": repaired, "original_production_span": start..start + line.len(),
                    "reconstructed_header": rule, "edits": edits,
                    "requires_identifier_proposal": requires_identifier_proposal,
                });
                candidates.push((index + 1, rule, repaired, candidate, dependencies));
            }
        }
        let mut counts = BTreeMap::new();
        for (_, rule, _, _, _) in &candidates {
            *counts.entry(rule.clone()).or_insert(0) += 1;
        }
        candidates.retain(|(_, rule, _, _, _)| counts[rule] == 1);
        candidates
    }

    fn reconstruct_rule(
        &self,
        rule: &str,
        damaged: &LiteralProduction,
    ) -> Option<(usize, String, LiteralProduction)> {
        let [edit] = damaged.unconfirmed_quote_insertions.as_slice() else {
            return None;
        };
        let definitions = self.rule_definitions();
        let original = definitions.get(rule)?.as_ref()?;
        let offset = original.expression_start? + edit.expression_byte_offset;
        let mut repaired = original.clone();
        if !repaired
            .expression
            .is_char_boundary(edit.expression_byte_offset)
        {
            return None;
        }
        repaired
            .expression
            .insert(edit.expression_byte_offset, edit.quote);
        let reparsed =
            resolve_production(rule, &repaired, &definitions, &mut BTreeSet::new(), &mut 64);
        (reparsed.has_complete_alphabet()
            && reparsed.tokens.contains(&edit.token)
            && damaged
                .tokens
                .iter()
                .all(|token| reparsed.tokens.contains(token))
            && damaged.dependencies.is_subset(&reparsed.dependencies))
        .then_some((offset, repaired.expression, reparsed))
    }

    fn verified_reconstruction(
        &self,
        response: &str,
        rule: &str,
        source_index: usize,
        expression: &str,
        reparsed: LiteralProduction,
    ) -> Result<Cited<Vec<String>>, &'static str> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Review {
            rule: String,
            reconstructed: String,
            evidence: Vec<Citation>,
            entailed: bool,
        }
        let review: Review = parse_stage_response(response)?;
        if !review.entailed
            || canonical_rule_name(&review.rule).ok().as_deref() != Some(rule)
            || review.reconstructed != expression
        {
            return Err("reconstruction_not_verified");
        }
        let mut evidence = self
            .resolve_citations(&review.evidence)
            .ok_or("invalid_evidence_reference")?;
        if !evidence.contains(&source_index) {
            return Err("source_not_cited");
        }
        evidence.extend(reparsed.dependencies);
        Ok(Cited {
            value: reparsed.tokens,
            evidence,
        })
    }

    fn separators(
        &self,
        response: &str,
        rules: &BTreeMap<String, Option<(usize, LiteralProduction)>>,
    ) -> Result<Cited<Vec<String>>, &'static str> {
        let mut separators = parse_stage_response::<Separators>(response)?;
        let mut evidence = self
            .resolve_citations(&separators.evidence)
            .ok_or("invalid_evidence_reference")?;
        if let Some(rule) = &separators.rule {
            let key = canonical_rule_name(rule).map_err(|()| "invalid_rule_name")?;
            let (index, production) = rules
                .get(&key)
                .ok_or("unsupported_literal_rule")?
                .as_ref()
                .ok_or("ambiguous_literal_rule")?;
            if !separators.tokens.is_empty() {
                return Err("contradictory_interpretation");
            }
            if !production.has_complete_alphabet() {
                return Err(if production.tokens.is_empty() {
                    "unsupported_literal_rule"
                } else {
                    "incomplete_literal_rule"
                });
            }
            separators.tokens.clone_from(&production.tokens);
            evidence.insert(*index);
            evidence.extend(&production.dependencies);
        } else {
            separators.tokens.iter_mut().for_each(normalize_controls);
            if damaged_literal_rules(rules, &evidence, &separators.tokens)
                .next()
                .is_some()
            {
                return Err("incomplete_literal_rule");
            }
        }
        if !valid_tokens(&separators.tokens) {
            return Err("unsupported_interpretation");
        }
        Ok(Cited {
            value: separators.tokens,
            evidence,
        })
    }
}

pub(super) fn derived_contract(records: &BTreeMap<String, Record>) -> Option<Record> {
    let [encoding, terminators, comments, separators] = PROPERTIES.map(|id| records.get(id));
    let (encoding, terminators, comments, separators) =
        (encoding?, terminators?, comments?, separators?);
    let (
        Fact::TextFrameEncoding { encoding: name },
        Fact::TextFrameTerminators { delimiters },
        Fact::TextFrameComments { prefix },
        Fact::TextFrameSeparators { tokens },
    ) = (
        encoding.finding.supported_fact()?,
        terminators.finding.supported_fact()?,
        comments.finding.supported_fact()?,
        separators.finding.supported_fact()?,
    )
    else {
        return None;
    };
    if tokens
        .iter()
        .any(|token| delimiters.contains(token) || prefix.as_ref() == Some(token))
        || prefix
            .as_ref()
            .is_some_and(|prefix| delimiters.contains(prefix))
    {
        return None;
    }
    Some(Record {
        evidence: [encoding, terminators, comments, separators]
            .into_iter()
            .flat_map(|record| record.evidence.iter().cloned())
            .collect(),
        requires: PROPERTIES.into_iter().map(str::to_owned).collect(),
        finding: Finding::ModelSupported {
            fact: Fact::Framing {
                encoding: name.clone(),
                delimiters: delimiters.clone(),
                field_separators: tokens.clone(),
                comment_prefix: prefix.clone(),
            },
        },
    })
}

pub(super) fn outbound_empty_grammar(encoding: &str, delimiter: &str) -> bool {
    encoding.eq_ignore_ascii_case("ascii")
        && !delimiter.is_empty()
        && delimiter.bytes().all(|byte| byte.is_ascii_control())
}

fn damaged_literal_rules<'a>(
    rules: &'a BTreeMap<String, Option<(usize, LiteralProduction)>>,
    evidence: &'a BTreeSet<usize>,
    tokens: &'a [String],
) -> impl Iterator<Item = &'a String> {
    rules.iter().filter_map(move |(name, definition)| {
        let (index, production) = definition.as_ref()?;
        (evidence.contains(index)
            && !production.has_complete_alphabet()
            && production
                .local_tokens
                .iter()
                .chain(
                    production
                        .unconfirmed_quote_insertions
                        .iter()
                        .map(|candidate| &candidate.token),
                )
                .any(|token| tokens.contains(token)))
        .then_some(name)
    })
}

fn response_grammar(prompt: &str, excerpt_count: usize) -> Option<String> {
    let rule = match prompt {
        RECOVER_REVIEW | OUTBOUND_EMPTY_REVIEW | ENCODING_REVIEW | PROPERTY_REVIEW => {
            return Some(REVIEW_JSON.into());
        }
        RECOVER_PROPOSAL => "joint",
        SEPARATORS | INDEPENDENT_SEPARATOR_RULE => "separator-selection",
        RECOVER_SEPARATORS | RECOVER_SEPARATOR_ROLES => "separators",
        TERMINATORS => "terminators",
        COMMENTS => "comments",
        ENCODING => "encoding",
        _ => return None,
    };
    let references = (1..=excerpt_count)
        .map(|index| format!("\"{index}\""))
        .collect::<Vec<_>>()
        .join(" | ");
    Some(format!(
        "root ::= ws (\"null\" | {rule}) ws\n{FRAMING_RECOVERY_JSON}reference ::= {references}\n"
    ))
}

// Lexical retrieval serves only to offer bounded passages to the interpreter.
// A cue is a retrieval signal. It confers no semantic authority.
fn framing_evidence_cues(text: &str) -> u8 {
    [
        ["ascii", "utf-", "encoding", "character set"],
        ["terminat", "end of frame", "end of message", "line ending"],
        ["delimiter", "separator", "separated", "whitespace"],
        ["comment", "remark", "annotation", "comment prefix"],
        ["::=", "syntax", "grammar", "production"],
    ]
    .iter()
    .enumerate()
    .filter(|(_, terms)| terms.iter().any(|term| text.contains(term)))
    .fold(0, |cues, (index, _)| cues | (1 << index))
}

fn expanded_framing_evidence_cues(text: &str, cues: u8) -> u8 {
    if text.contains("field") && text.contains("separat") {
        cues | (1 << 2)
    } else {
        cues
    }
}

fn normalize_controls(token: &mut String) {
    let mut chars = token.chars();
    let mut controls = String::new();
    while let Some(c) = chars.next() {
        let ('\\', Some(escaped)) = (c, chars.next()) else {
            return;
        };
        controls.push(match escaped {
            'r' => '\r',
            'n' => '\n',
            't' => '\t',
            '0' => '\0',
            _ => return,
        });
    }
    if !controls.is_empty() {
        *token = controls;
    }
}

fn canonical_rule_name(rule: &str) -> Result<String, ()> {
    let rule = rule.trim();
    let rule = rule
        .strip_prefix('<')
        .and_then(|name| name.strip_suffix('>'))
        .unwrap_or(rule);
    (!rule.is_empty()
        && rule
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')))
    .then(|| format!("<{rule}>"))
    .ok_or(())
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct LiteralProduction {
    tokens: Vec<String>,
    complete: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    repetition: Option<RepetitionAlphabet>,
    #[serde(skip)]
    dependencies: BTreeSet<usize>,
    #[serde(skip)]
    local_tokens: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unconfirmed_quote_insertions: Vec<QuoteInsertion>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct QuoteInsertion {
    original_alternative: String,
    expression_byte_offset: usize,
    quote: char,
    token: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct RepetitionAlphabet {
    repeated_rule: String,
    complete_alphabet: bool,
}

impl LiteralProduction {
    fn has_complete_alphabet(&self) -> bool {
        self.complete
            || self
                .repetition
                .as_ref()
                .is_some_and(|rule| rule.complete_alphabet)
    }

    fn new(tokens: Vec<String>, complete: bool) -> Self {
        Self {
            complete: complete && valid_tokens(&tokens),
            repetition: None,
            local_tokens: tokens.clone(),
            unconfirmed_quote_insertions: Vec::new(),
            tokens,
            dependencies: BTreeSet::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GrammarDialect {
    Bnf,
    Ebnf,
    Abnf,
}

#[derive(Clone)]
struct RuleDefinition {
    excerpt: usize,
    expression: String,
    expression_start: Option<usize>,
    dialect: GrammarDialect,
}

type BnfRepair = (usize, String, String, serde_json::Value, BTreeSet<usize>);

#[derive(Serialize)]
struct BnfEdit {
    offset: usize,
    original: String,
    replacement: String,
}

fn bnf_delimited_name(text: &str) -> Option<&str> {
    let name = text.strip_prefix(['<', '(']).unwrap_or(text);
    let name = name.strip_suffix(['>', ')']).unwrap_or(name);
    (!name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')))
    .then_some(name)
}

fn bnf_production_parts(line: &str) -> Option<(&str, &str, &str)> {
    let source = line.trim_start();
    let name = source.strip_prefix(['<', '(']).unwrap_or(source);
    let len = name
        .bytes()
        .take_while(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        .count();
    if len == 0 {
        return None;
    }
    let rest = &name[len..];
    let closing = rest.starts_with(['>', ')']);
    let rest = if closing { &rest[1..] } else { rest };
    let before_operator = rest;
    let rest = rest.trim_start();
    let op_len = rest
        .bytes()
        .take_while(|byte| matches!(byte, b':' | b'='))
        .count();
    let (operator, expression) = rest.split_at(op_len);
    let marked = source.starts_with(['<', '(']) || closing;
    if operator != "::="
        && (!marked
            || op_len > 3
            || (!closing && op_len == 0)
            || !expression.trim_start().starts_with(['<', '\'', '"']))
    {
        return None;
    }
    if operator.is_empty() {
        Some((
            &line[..line.len() - before_operator.len()],
            operator,
            before_operator,
        ))
    } else {
        Some((&line[..line.len() - rest.len()], operator, expression))
    }
}

fn bnf_one_edit(left: &str, right: &str) -> bool {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    let (short, long) = if left.len() <= right.len() {
        (left, right)
    } else {
        (right, left)
    };
    let prefix = short.iter().zip(long).take_while(|(a, b)| a == b).count();
    match long.len() - short.len() {
        0 => prefix < short.len() && short[prefix + 1..] == long[prefix + 1..],
        1 => short[prefix..] == long[prefix + 1..],
        _ => false,
    }
}

fn unique_bnf_neighbor<'a>(name: &str, names: &'a BTreeSet<String>) -> Option<&'a str> {
    let mut candidates = names
        .iter()
        .filter(|candidate| bnf_one_edit(name, candidate));
    let first = candidates.next()?;
    candidates.next().is_none().then_some(first)
}

// Parse a bounded BNF subset without expanding recursive productions.
fn bnf_references(expression: &str) -> Option<Vec<String>> {
    bnf_reference_spans(expression)?
        .into_iter()
        .map(|span| canonical_rule_name(&expression[span]).ok())
        .collect()
}

fn bnf_reference_spans(original: &str) -> Option<Vec<Range<usize>>> {
    let mut expression = original;
    let mut references = Vec::new();
    let mut have_atom = false;
    loop {
        expression = expression.trim_start();
        match expression.as_bytes().first()? {
            b'<' => {
                let end = expression.find('>')?;
                canonical_rule_name(&expression[..=end]).ok()?;
                let start = original.len() - expression.len();
                references.push(start..start + end + 1);
                expression = &expression[end + 1..];
                have_atom = true;
            }
            b'\'' | b'"' => {
                let mut chars = expression.chars();
                quoted_literal(&mut chars)?;
                expression = chars.as_str();
                have_atom = true;
            }
            b'|' if have_atom => {
                expression = &expression[1..];
                have_atom = false;
            }
            _ => return None,
        }
        if expression.trim().is_empty() {
            return have_atom.then_some(references);
        }
    }
}

fn production_expression(line: &str) -> Option<(String, &str, GrammarDialect)> {
    if let Some((name, expression)) = line.split_once("::=") {
        let name = name.trim();
        name.strip_prefix('<')?.strip_suffix('>')?;
        return Some((
            canonical_rule_name(name).ok()?,
            expression,
            GrammarDialect::Bnf,
        ));
    }
    let (name, expression) = line.split_once('=')?;
    let name = name.trim();
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let name = canonical_rule_name(name).ok()?;
    let expression = expression.trim();
    Some(if let Some(expression) = expression.strip_suffix(';') {
        (name, expression, GrammarDialect::Ebnf)
    } else {
        (name, expression, GrammarDialect::Abnf)
    })
}

#[cfg(test)]
fn separator_production(line: &str) -> Option<(String, LiteralProduction)> {
    let (name, expression, dialect) = production_expression(line)?;
    Some((name, parse_production(expression, dialect, |_| None)))
}

fn resolve_production(
    name: &str,
    definition: &RuleDefinition,
    definitions: &BTreeMap<String, Option<RuleDefinition>>,
    active: &mut BTreeSet<String>,
    budget: &mut usize,
) -> LiteralProduction {
    if *budget == 0 || active.len() >= 8 || !active.insert(name.into()) {
        return LiteralProduction::new(Vec::new(), false);
    }
    *budget -= 1;
    let mut resolve = |reference: &str| {
        let target = definitions.get(reference)?.as_ref()?;
        if target.excerpt != definition.excerpt || target.dialect != definition.dialect {
            return None;
        }
        let mut result = resolve_production(reference, target, definitions, active, budget);
        result.dependencies.insert(target.excerpt);
        Some(result)
    };
    let production = if definition.dialect == GrammarDialect::Bnf
        && let Some(repeated_rule) = repetition_atom(name, &definition.expression)
    {
        let mut alphabet =
            resolve(&repeated_rule).unwrap_or_else(|| LiteralProduction::new(Vec::new(), false));
        alphabet.repetition = Some(RepetitionAlphabet {
            repeated_rule,
            complete_alphabet: alphabet.complete,
        });
        // The strings are the repeated rule's alphabet. The enclosing
        // language includes arbitrarily long concatenations of those strings.
        alphabet.complete = false;
        alphabet.local_tokens.clear();
        alphabet.unconfirmed_quote_insertions.clear();
        alphabet
    } else {
        parse_production(&definition.expression, definition.dialect, resolve)
    };
    active.remove(name);
    production
}

/// Recognize a single base alternative and a direct, one-token step.
fn repetition_atom(name: &str, expression: &str) -> Option<String> {
    let (left, right) = expression.split_once('|')?;
    [(left, right), (right, left)]
        .into_iter()
        .find_map(|(base, step)| {
            let (atom, rest) = bnf_reference(base)?;
            if !rest.trim().is_empty() || atom == name {
                return None;
            }
            let (first, rest) = bnf_reference(step)?;
            let (second, rest) = bnf_reference(rest)?;
            let direct_step =
                (first == name && second == atom) || (first == atom && second == name);
            (direct_step && rest.trim().is_empty()).then_some(atom)
        })
}

/// Verify a literal first field in a single, unambiguous original BNF grammar.
pub(super) fn bnf_declares_first_literal(grammar: &str, selector: &str) -> bool {
    let checked = || {
        let mut definitions = BTreeMap::new();
        let mut referenced = BTreeSet::new();
        for line in grammar.lines().filter(|line| line.contains("::=")) {
            let (name, expression, GrammarDialect::Bnf) = production_expression(line)? else {
                return None;
            };
            referenced.extend(bnf_references(expression)?);
            if definitions.insert(name, expression).is_some() || definitions.len() > 64 {
                return None;
            }
        }
        let mut roots = definitions
            .iter()
            .filter(|(name, _)| !referenced.contains(*name));
        let (_, expression) = roots.next()?;
        if roots.next().is_some() || expression.contains('|') {
            return None;
        }
        let (first, rest) = bnf_reference(expression)?;
        if rest.trim().is_empty() {
            return None;
        }
        let production = parse_production(definitions.get(&first)?, GrammarDialect::Bnf, |_| None);
        (production.complete && production.tokens.iter().any(|token| token == selector))
            .then_some(())
    };
    checked().is_some()
}

pub(super) fn bnf_reference(expression: &str) -> Option<(String, &str)> {
    let expression = expression.trim_start();
    expression.strip_prefix('<')?;
    let end = expression.find('>')? + 1;
    let (name, rest) = expression.split_at(end);
    Some((canonical_rule_name(name).ok()?, rest))
}

/// Expand a bounded product of exact BNF literals and resolved references.
fn bnf_sequence(
    expression: &str,
    resolve: &mut impl FnMut(&str) -> Option<LiteralProduction>,
) -> Option<LiteralProduction> {
    let mut remaining = expression.trim();
    if remaining.is_empty() {
        return None;
    }
    let mut values = vec![String::new()];
    let mut dependencies = BTreeSet::new();
    let mut complete = true;
    for _ in 0..16 {
        let terms = if let Some((name, rest)) = bnf_reference(remaining) {
            remaining = rest.trim_start();
            let part = resolve(&name)?;
            complete &= part.complete;
            dependencies.extend(part.dependencies);
            part.tokens
        } else {
            let mut chars = remaining.chars();
            let literal = quoted_literal(&mut chars)?;
            remaining = chars.as_str().trim_start();
            vec![literal]
        };
        if values.len() * terms.len() > 16 {
            return None;
        }
        let mut next = Vec::new();
        for left in &values {
            for right in &terms {
                if left.len() + right.len() > 16 {
                    return None;
                }
                next.push(format!("{left}{right}"));
            }
        }
        values = next;
        if remaining.is_empty() {
            let mut result = LiteralProduction::new(values, complete);
            result.dependencies = dependencies;
            return Some(result);
        }
    }
    None
}

fn abnf_bytes(alternative: &str) -> Option<String> {
    let alternative = alternative.trim().strip_prefix('%')?;
    let mut chars = alternative.chars();
    let radix = match chars.next()?.to_ascii_lowercase() {
        'b' => 2,
        'd' => 10,
        'x' => 16,
        _ => return None,
    };
    chars
        .as_str()
        .split('.')
        .map(|byte| {
            if byte.is_empty() || !byte.chars().all(|digit| digit.is_digit(radix)) {
                return None;
            }
            let byte = u8::from_str_radix(byte, radix).ok()?;
            byte.is_ascii().then_some(char::from(byte))
        })
        .collect()
}

fn parse_production(
    expression: &str,
    dialect: GrammarDialect,
    mut resolve: impl FnMut(&str) -> Option<LiteralProduction>,
) -> LiteralProduction {
    let separator = match dialect {
        GrammarDialect::Bnf | GrammarDialect::Ebnf => '|',
        GrammarDialect::Abnf => '/',
    };
    let mut dependencies = BTreeSet::new();
    let mut local_tokens = Vec::new();
    let mut insertions = Vec::new();
    let mut result =
        split_literal_alternatives(expression, separator, |start, raw: &str, tokens| {
            let alternative = raw.trim();
            let literal = match dialect {
                GrammarDialect::Bnf | GrammarDialect::Ebnf => {
                    let mut chars = alternative.chars();
                    quoted_literal(&mut chars).filter(|_| chars.as_str().is_empty())
                }
                GrammarDialect::Abnf => abnf_bytes(alternative),
            };
            if let Some(literal) = literal {
                local_tokens.push(literal.clone());
                tokens.push(literal);
                return true;
            }
            let part = match dialect {
                GrammarDialect::Bnf => bnf_sequence(alternative, &mut resolve),
                GrammarDialect::Ebnf
                    if alternative.starts_with(|c: char| c.is_ascii_alphabetic()) =>
                {
                    canonical_rule_name(alternative)
                        .ok()
                        .and_then(|name| resolve(&name))
                }
                GrammarDialect::Ebnf | GrammarDialect::Abnf => None,
            };
            if let Some(part) = part {
                dependencies.extend(part.dependencies);
                let fits = tokens.len() + part.tokens.len() <= 16;
                if fits {
                    tokens.extend(part.tokens);
                }
                return part.complete && fits;
            }
            if dialect != GrammarDialect::Abnf
                && insertions.len() < 16
                && let Some(candidate) =
                    quote_insertion(alternative, start + raw.len() - raw.trim_start().len())
            {
                insertions.push(candidate);
            }
            false
        });
    result.dependencies = dependencies;
    result.local_tokens = local_tokens;
    result.unconfirmed_quote_insertions = insertions;
    result
}

/// Alternative separators inside quoted literals or grammar groups do not
/// mark standalone alternatives. A damaged alternative with an unclosed
/// quote or group can hide delimiters, so only its preceding boundaries survive.
fn split_literal_alternatives(
    expression: &str,
    separator: char,
    mut parse: impl FnMut(usize, &str, &mut Vec<String>) -> bool,
) -> LiteralProduction {
    let mut quote = None;
    let mut escaped = false;
    let mut groups = Vec::new();
    let mut tokens = Vec::new();
    let mut complete = true;
    let mut start = 0;
    let mut end = expression.len();
    let mut collect = |start, end| {
        complete &= parse(start, &expression[start..end], &mut tokens);
    };
    for (offset, ch) in expression.char_indices() {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if ch == open {
                quote = None;
            } else if ch == '\\' && separator == '|' {
                escaped = true;
            }
        } else if ch == '"' || (ch == '\'' && separator == '|') {
            quote = Some(ch);
        } else if groups.last() == Some(&ch) {
            groups.pop();
        } else if separator == '/' && ch == ';' && groups.is_empty() {
            end = offset;
            break;
        } else if ch == separator && groups.is_empty() {
            collect(start, offset);
            start = offset + ch.len_utf8();
        } else {
            match ch {
                '(' => groups.push(')'),
                '[' => groups.push(']'),
                '{' => groups.push('}'),
                '<' => groups.push('>'),
                _ => {}
            }
        }
    }
    collect(start, end);
    LiteralProduction::new(tokens, complete && !expression[end..].contains('\n'))
}

/// A diagnostic for one bounded, isolated literal alternative. An insertion
/// never contributes a token or completeness to the parsed production.
fn quote_insertion(alternative: &str, start: usize) -> Option<QuoteInsertion> {
    if alternative.len() > 34 || alternative.contains(['|', '\n', '\r']) {
        return None;
    }
    let is_quote = |ch| matches!(ch, '\'' | '"');
    let first = alternative.chars().next()?;
    let last = alternative.chars().next_back()?;
    let (offset, quote, proposed) = match (is_quote(first), is_quote(last)) {
        (true, false) => (alternative.len(), first, format!("{alternative}{first}")),
        (false, true) if !matches!(first, '<' | '(' | '[' | '{') => {
            (0, last, format!("{last}{alternative}"))
        }
        _ => return None,
    };
    let mut chars = proposed.chars();
    let token = quoted_literal(&mut chars)?;
    if !chars.as_str().is_empty() || token.is_empty() || token.len() > 16 {
        return None;
    }
    Some(QuoteInsertion {
        original_alternative: alternative.into(),
        expression_byte_offset: start + offset,
        quote,
        token,
    })
}

fn quoted_literal(chars: &mut impl Iterator<Item = char>) -> Option<String> {
    let quote = chars.next()?;
    if !matches!(quote, '\'' | '"') {
        return None;
    }
    let mut value = String::new();
    loop {
        let next = chars.next()?;
        if next == quote {
            return Some(value);
        }
        value.push(if next == '\\' {
            match chars.next()? {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                '0' => '\0',
                '\\' => '\\',
                '\'' => '\'',
                '"' => '"',
                _ => return None,
            }
        } else {
            next
        });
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
#[path = "../../../../tests/workflows/message_framing_test.rs"]
mod tests;
