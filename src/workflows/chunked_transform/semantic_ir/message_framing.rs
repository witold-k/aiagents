// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Bounded interpretation of document framing from original source excerpts.

use super::*;
use crate::workflows::message_semantics::{Fact, Finding};

pub(super) const TARGET: &str = "document";
pub(super) const RECORD: &str = "message_semantic:document_framing";
const MAX_EXCERPT: usize = 4200;
const PROPOSE: &str = r#"Read the original prose for shared text message framing. Extract the text encoding as explicitly named in the document, every permitted frame termination sequence (not body whitespace), and the comment introducer. Include all termination alternatives from the source, including multicharacter sequences. Give the exact characters using JSON escapes. Return JSON keys encoding (the exact source encoding name), delimiters (an array), comment_prefix (one exact token, or null only for explicit absence), and evidence (the numbered excerpts). Return null if any of these aspects is unknown or not globally applicable."#;
const SEPARATORS: &str = r#"Find the permitted whitespace or delimiters between the fields of the text message. If the grammar gives a rule that lists the literal field separators, return its exact name in rule and give an empty tokens array. Otherwise give rule:null and all literal field separator characters in tokens if prose establishes them. Do not select frame terminators. Return JSON with keys rule, tokens and evidence (numbered excerpts), or null if incomplete."#;
const RECOVER_PROPOSAL: &str = r#"Extract shared text framing from the numbered original excerpts. Return only a JSON object with encoding, delimiters, comment_prefix and evidence. Use JSON escapes for each complete frame ending and cite excerpt numbers as integers. Include comment_prefix explicitly: use null only if the source explicitly rules out comments. Return null if any requested property cannot be established. Use unambiguous prose when a grammar production is damaged."#;
const RECOVER_SEPARATORS: &str = r#"Identify only the exact field separators established by the original numbered excerpts. Return a JSON object with tokens (an array containing each literal separator), rule (null), and evidence (an array of excerpt numbers). Do not treat frame terminators as field separators. An imperfect production is evidence for an exact, visibly present literal only when both the literal and its role are unambiguous. Do not repair ambiguous grammar or infer tokens from examples. Return null if the excerpts do not establish the complete list."#;
const RECOVER_SEPARATOR_ROLES: &str = r#"Read only the original rule for whitespace or delimiters BETWEEN ordinary fields. The supplied frame endings and comment introducer have different roles. Exclude those complete tokens from the separator list. An independently shown separator can be a prefix of a longer frame ending. Use exact literal strings and cite the numbered original excerpts. Return only {"tokens":[" "],"rule":null,"evidence":[1]} with the actual tokens and excerpt numbers, or null if the complete list is unresolved. Do not repair ambiguous grammar."#;
const TERMINATORS: &str = r#"Identify only the complete text frame endings shared by ordinary messages. Return JSON with delimiters, an array of complete strings using JSON escapes, and evidence, an array of original excerpt numbers. Include each explicitly allowed alternative. Use clear operative prose if a production is damaged. Return null if the evidence is incomplete, contradictory or limited to a narrower scope."#;
const COMMENTS: &str = r#"Identify only the trailing comment rule for ordinary text frames. Return JSON with status, evidence (an array of excerpt numbers), and prefix only if status is present. Use present for a shared, exact comment introducer, absent only for explicit prohibition, local_only for a narrower rule, conflicting for incompatible applicable rules and unknown for insufficient evidence. Use the exact literal token. Return only this JSON object."#;
const ENCODING: &str = r#"Extract only the explicitly named text encoding of protocol messages. Copy its spelling from the excerpt, together with the excerpt number. Return exactly {"encoding":"the source spelling","evidence":[1]} or null if absent. Do not infer the encoding from example characters."#;
const REVIEW: &str = r#"Audit the shared framing of ordinary logical text messages against the original prose and detailed grammar. A prose summary such as 'space separated' can be refined by the grammar's explicit whitespace rule. Distinguish permitted body separators from message terminators. Check the actual escaped control tokens and do not infer missing tokens. Exceptional message payload layouts are outside this shared framing claim. Return exactly {"entailed":true} if the four proposed aspects match or {"entailed":false} otherwise."#;
const RECOVER_REVIEW: &str = r#"Do the cited original passages establish all four proposed shared framing properties for ordinary text messages? Check encoding, complete frame endings, field separators and comment syntax independently. Account for explicit grammar and prose together. Answer false if any exact value or its shared applicability is unsupported or contradicted. Return only {"entailed":true} or {"entailed":false}."#;
const REVIEW_JSON: &str = r#"root ::= "{" ws "\"entailed\"" ws ":" ws ("true" | "false") ws "}" ws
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
    separator_role_recovery: bool,
    confirmed_comment_absence: bool,
    review_recovery: bool,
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

    pub(super) fn supports_record(&self, record: &Record) -> bool {
        matches!(record.finding.supported_fact(),
            Some(Fact::Framing { encoding, delimiters, field_separators, comment_prefix })
            if !encoding.trim().is_empty() && valid_tokens(delimiters) && valid_tokens(field_separators)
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
        if !self.matches_fingerprint(&review.fingerprint) {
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
            .filter(|record| {
                review.records.len() == 1
                    && !record.finding.is_reviewed()
                    && self.supports_record(record)
            })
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
        self.interpret_resumable(llm, &mut FramingProgress::default(), &mut Vec::new())
    }

    pub(super) fn interpret_resumable(
        &self,
        llm: &LlmCall<'_>,
        progress: &mut FramingProgress,
        issues: &mut Vec<String>,
    ) -> Result<FormalizationReview, LlmCallResult> {
        self.interpret_from(progress, issues, |prompt, data| {
            let tokens = llm.max_tokens().min(512);
            let response = if let Some(grammar) = response_grammar(prompt, self.excerpts.len()) {
                let run = || llm.run_text_grammar_step(prompt, data, tokens, &grammar);
                if prompt == RECOVER_REVIEW {
                    llm.evidence_review(run)
                } else {
                    run()
                }
            } else {
                llm.run_semantic_text_step(prompt, data, tokens, prompt == REVIEW)
            };
            match response {
                Err(LlmCallResult::BlankTextCompletion) => Ok(String::new()),
                result => result,
            }
        })
    }

    fn literal_rules(&self) -> BTreeMap<String, Option<(usize, Vec<String>)>> {
        let mut rules = BTreeMap::new();
        for (index, span) in self.excerpts.iter().enumerate() {
            for line in self.source[span.clone()].lines() {
                let Some((name, definition)) = separator_production(line) else {
                    continue;
                };
                rules
                    .entry(name)
                    .and_modify(|previous| *previous = None)
                    .or_insert_with(|| definition.map(|tokens| (index + 1, tokens)));
            }
        }
        rules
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
            if progress.encoding.is_none() {
                return Ok(empty());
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
            let parse = |response: &str| {
                let part = self.separators(response, &rules)?;
                if part.value.iter().any(|token| {
                    proposal.value.delimiters.contains(token)
                        || proposal.value.comment_prefix.as_ref() == Some(token)
                }) {
                    return Err("overlapping_framing_roles");
                }
                Ok(part)
            };
            if !progress.separator_recovery {
                let available: Vec<_> = rules
                    .iter()
                    .filter_map(|(name, rule)| rule.as_ref().map(|(_, tokens)| (name, tokens)))
                    .collect();
                let separator_context = format!(
                    "{context}\nLiteral grammar rules (already parsed)\n{}",
                    serde_json::json!(available)
                );
                match parse(&ask(SEPARATORS, &separator_context)?) {
                    Ok(separators) => progress.separators = Some(separators),
                    Err(reason) => {
                        progress.separator_recovery = true;
                        issues.push(format!("separators/1/{reason}"));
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
        let encoding = progress.encoding.as_ref().expect("assigned text encoding");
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

    fn separators(
        &self,
        response: &str,
        rules: &BTreeMap<String, Option<(usize, Vec<String>)>>,
    ) -> Result<Cited<Vec<String>>, &'static str> {
        let mut separators = parse_stage_response::<Separators>(response)?;
        let mut evidence = self
            .resolve_citations(&separators.evidence)
            .ok_or("invalid_evidence_reference")?;
        if let Some(rule) = &separators.rule {
            let key = canonical_rule_name(rule).map_err(|()| "invalid_rule_name")?;
            let (index, tokens) = rules
                .get(&key)
                .and_then(Option::as_ref)
                .ok_or("unsupported_literal_rule")?;
            if !separators.tokens.is_empty() {
                return Err("contradictory_interpretation");
            }
            separators.tokens.clone_from(tokens);
            evidence.insert(*index);
        } else {
            separators.tokens.iter_mut().for_each(normalize_controls);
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

fn response_grammar(prompt: &str, excerpt_count: usize) -> Option<String> {
    let rule = match prompt {
        RECOVER_REVIEW => return Some(REVIEW_JSON.into()),
        RECOVER_PROPOSAL => "joint",
        SEPARATORS => "separator-selection",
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

fn separator_production(line: &str) -> Option<(String, Option<Vec<String>>)> {
    if let Some((name, expression)) = line.split_once("::=") {
        let name = name.trim();
        name.strip_prefix('<')?.strip_suffix('>')?;
        return Some((
            canonical_rule_name(name).ok()?,
            literal_alternatives(expression),
        ));
    }
    let (name, expression) = line.split_once('=')?;
    let name = name.trim();
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let canonical = canonical_rule_name(name).ok()?;
    let expression = expression.trim();
    let tokens = if let Some(expression) = expression.strip_suffix(';') {
        literal_alternatives(expression)
    } else {
        // The byte-value subset of ABNF. Ranges, references, folding and
        // mixed literal forms require interpretation against original text.
        expression
            .split('/')
            .map(abnf_bytes)
            .collect::<Option<Vec<String>>>()
            .filter(|tokens| valid_tokens(tokens))
    };
    Some((canonical, tokens))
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

fn literal_alternatives(expression: &str) -> Option<Vec<String>> {
    let mut chars = expression.trim().chars().peekable();
    let mut tokens = Vec::new();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        let quote = chars.next()?;
        if !matches!(quote, '\'' | '"') {
            return None;
        }
        let mut value = String::new();
        loop {
            let next = chars.next()?;
            if next == quote {
                break;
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
        tokens.push(value);
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        match chars.next() {
            Some('|') => {}
            None => return valid_tokens(&tokens).then_some(tokens),
            _ => return None,
        }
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
