// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Bounded document-level framing interpretation around original syntax blocks.

use super::*;
use crate::utils::stringutils::strip_code_fences;
use crate::workflows::message_semantics::{Fact, Finding};

pub(super) const TARGET: &str = "document";
pub(super) const RECORD: &str = "message_semantic:document_framing";
const MAX_EXCERPT: usize = 4200;
const PROPOSE: &str = r#"Read the original prose for shared text message framing. Extract the text encoding as explicitly named in the document, every permitted frame termination sequence (not body whitespace), and the comment introducer. Include all termination alternatives from the source, including multicharacter sequences. Give the exact characters using JSON escapes. Return JSON keys encoding (the exact source encoding name), delimiters (an array), comment_prefix (one exact token, or null only for explicit absence), and evidence (the numbered excerpts). Return null if any of these aspects is unknown or not globally applicable."#;
const SEPARATORS: &str = r#"Find the permitted whitespace or delimiters between the fields of the text message. If the grammar gives a rule that lists the literal field separators, return its exact name in rule and give an empty tokens array. Otherwise give rule:null and all literal field separator characters in tokens if prose establishes them. Do not select frame terminators. Return JSON with keys rule, tokens and evidence (numbered excerpts), or null if incomplete."#;
const ENCODING: &str = r#"Extract only the explicitly named text encoding of protocol messages. Copy its spelling from the excerpt, together with the excerpt number. Return exactly {"encoding":"the source spelling","evidence":[1]} or null if absent. Do not infer the encoding from example characters."#;
const REVIEW: &str = r#"Audit the shared framing of ordinary logical text messages against the original prose and detailed grammar. A prose summary such as 'space separated' can be refined by the grammar's explicit whitespace rule. Distinguish permitted body separators from message terminators. Check the actual escaped control tokens and do not infer missing tokens. Exceptional message payload layouts are outside this shared framing claim. Return exactly {"entailed":true} if the four proposed aspects match or {"entailed":false} otherwise."#;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    #[serde(alias = "text_encoding")]
    encoding: Option<String>,
    delimiters: Vec<String>,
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

    pub(super) fn fingerprint(&self) -> String {
        extraction_fingerprint(&self.context(), &[PROPOSE, SEPARATORS, ENCODING, REVIEW])
    }

    fn resolve_citations(&self, citations: &[Citation]) -> BTreeSet<usize> {
        citations
            .iter()
            .filter_map(|citation| match citation {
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
        self.interpret_with(|prompt, data| {
            match llm.run_semantic_text_step(
                prompt,
                data,
                llm.max_tokens().min(512),
                prompt == REVIEW,
            ) {
                Err(LlmCallResult::BlankTextCompletion) => Ok(String::new()),
                result => result,
            }
        })
    }

    fn literal_rules(&self) -> BTreeMap<String, Option<(usize, Vec<String>)>> {
        let mut rules = BTreeMap::new();
        for (index, span) in self.excerpts.iter().enumerate() {
            for line in self.source[span.clone()].lines() {
                let Some((name, expression)) = line.split_once("::=") else {
                    continue;
                };
                let name = name.trim();
                let Some(inner) = name
                    .strip_prefix('<')
                    .and_then(|name| name.strip_suffix('>'))
                else {
                    continue;
                };
                if inner.is_empty()
                    || !inner
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
                {
                    continue;
                }
                let definition = literal_alternatives(expression).map(|tokens| (index + 1, tokens));
                rules
                    .entry(name.into())
                    .and_modify(|previous| *previous = None)
                    .or_insert(definition);
            }
        }
        rules
    }

    fn interpret_with<E>(
        &self,
        mut ask: impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<FormalizationReview, E> {
        let context = self.context();
        let response = ask(PROPOSE, &context)?;
        let mut review = FormalizationReview {
            fingerprint: self.fingerprint(),
            records: BTreeMap::new(),
        };
        let Ok(mut proposal) = serde_json::from_str::<Proposal>(&strip_code_fences(&response))
        else {
            return Ok(review);
        };
        let mut cited_indices = self.resolve_citations(&proposal.evidence);
        proposal.delimiters.iter_mut().for_each(normalize_controls);
        if cited_indices.is_empty()
            || !valid_tokens(&proposal.delimiters)
            || proposal
                .comment_prefix
                .as_ref()
                .is_some_and(|prefix| prefix.is_empty() || prefix.len() > 16)
        {
            return Ok(review);
        }
        let encoding = if let Some(encoding) = proposal
            .encoding
            .filter(|encoding| self.encoding_supported(encoding, &cited_indices))
        {
            encoding
        } else {
            let response = ask(ENCODING, &context)?;
            let Ok(encoding) = serde_json::from_str::<Encoding>(&strip_code_fences(&response))
            else {
                return Ok(review);
            };
            let evidence = self.resolve_citations(&encoding.evidence);
            if !self.encoding_supported(&encoding.encoding, &evidence) {
                return Ok(review);
            }
            cited_indices.extend(evidence);
            encoding.encoding
        };
        let rules = self.literal_rules();
        let available: Vec<_> = rules
            .iter()
            .filter_map(|(name, rule)| rule.as_ref().map(|(_, tokens)| (name, tokens)))
            .collect();
        let separator_context = format!(
            "{context}\nLiteral grammar rules (already parsed)\n{}",
            serde_json::json!(available)
        );
        let response = ask(SEPARATORS, &separator_context)?;
        let Ok(mut separators) = serde_json::from_str::<Separators>(&strip_code_fences(&response))
        else {
            return Ok(review);
        };
        let mut separator_evidence = self.resolve_citations(&separators.evidence);
        if separator_evidence.is_empty() {
            return Ok(review);
        }
        if let Some(rule) = &separators.rule {
            let Ok(key) = canonical_rule_name(rule) else {
                return Ok(review);
            };
            let Some((index, tokens)) = rules.get(&key).and_then(Option::as_ref) else {
                return Ok(review);
            };
            if !separators.tokens.is_empty() {
                return Ok(review);
            }
            separators.tokens.clone_from(tokens);
            separator_evidence.insert(*index);
        } else {
            separators.tokens.iter_mut().for_each(normalize_controls);
        }
        if !valid_tokens(&separators.tokens) {
            return Ok(review);
        }
        let spans = cited_indices
            .union(&separator_evidence)
            .map(|&index| &self.excerpts[index - 1])
            .collect::<Vec<_>>();
        let cited = spans
            .iter()
            .map(|span| &self.source[(*span).clone()])
            .collect::<Vec<_>>()
            .join("\n");
        let fact = Fact::Framing {
            encoding,
            delimiters: proposal.delimiters,
            field_separators: separators.tokens,
            comment_prefix: proposal.comment_prefix,
        };
        let request = format!(
            "Original cited sections\n{cited}\nProposed framing\n{}",
            serde_json::json!(fact)
        );
        if serde_json::from_str::<Assessment>(&strip_code_fences(&ask(REVIEW, &request)?))
            .is_ok_and(|verdict| verdict.entailed)
        {
            review.records.insert(
                RECORD.into(),
                Record {
                    evidence: spans.into_iter().map(Self::evidence_id).collect(),
                    requires: BTreeSet::new(),
                    finding: Finding::ModelSupported { fact },
                },
            );
        }
        Ok(review)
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
    if rule.is_empty() {
        Err(())
    } else if rule.starts_with('<') && rule.ends_with('>') {
        Ok(rule.into())
    } else {
        Ok(format!("<{rule}>"))
    }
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
