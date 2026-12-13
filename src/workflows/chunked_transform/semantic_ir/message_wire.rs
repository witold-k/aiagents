// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Source-bound interpretations for ordinary first-field-discriminated text messages.

use super::*;
use crate::{
    utils::stringutils::strip_code_fences,
    workflows::message_semantics::{
        CommentBody, Fact, Finding, IntegerSyntax, PositiveInterval, ShortMessage, TextBodyLayout,
        TextMessageBehavior, TrailingFields,
    },
};

pub(super) const SYNTAX_TARGET: &str = "wire:document";
pub(super) const SYNTAX_RECORD: &str = "message_semantic:document_text_wire";
pub(super) const CODEC_PREFIX: &str = "wire:codec:";
pub(super) const PERIODIC_RELATION_SUFFIX: &str = ":relationship:controls_period_of";

pub(super) fn periodic_relationship(ir: &SemanticIr, wire: &str) -> Option<(String, Record)> {
    use crate::workflows::message_semantics::Relation;
    let rule = ir.message_semantics.get(wire)?;
    let Fact::TextWireMessage {
        message: from,
        behavior: TextMessageBehavior::PeriodicReport { report_entity, .. },
        ..
    } = rule.finding.supported_fact()?
    else {
        return None;
    };
    let to = message_formalization::subject(report_entity);
    if from == &to {
        return None;
    }
    let target = format!("{to}:operative");
    let target_definition = ir.message_semantics.get(&target)?;
    if !matches!(target_definition.finding.supported_fact(), Some(Fact::OperativeDefinition { message }) if message == &to)
    {
        return None;
    }
    let source = format!("{from}:operative");
    let evidence = rule
        .evidence
        .union(&target_definition.evidence)
        .cloned()
        .collect();
    Some((
        format!("{from}{PERIODIC_RELATION_SUFFIX}"),
        Record {
            evidence,
            requires: BTreeSet::from([wire.into(), from.clone(), to.clone(), source, target]),
            finding: Finding::Structural {
                fact: Fact::Relationship {
                    from: from.clone(),
                    to,
                    relation: Relation::ControlsPeriodOf,
                },
            },
        },
    ))
}

const INTEGER: &str = r#"What is the lexical form of an integer field specified by these original grammar lines? If it permits a minus followed by digits or digits alone, and no plus, answer exactly signed_decimal. If it permits decimal digits alone and neither sign, answer unsigned_decimal. If neither is explicit, answer unknown. Output one word."#;

const GRAMMAR: &str = r#"Read the ordinary text message body and comment productions. Return one JSON object with exactly:
- "layout": "selector_then_delimited_fields" if the body starts directly with the discriminator, repeated field separators are permitted, and trailing separators are optional, otherwise null.
- "comment": "nonempty_printable_ascii" for a trailing comment whose production has a single printable character as its shortest alternative, "printable_ascii" only if its production has an explicit empty alternative, "no_comment" if comments are explicitly forbidden, otherwise null.
- "evidence": an array of the excerpt numbers as JSON integers.
Return JSON only."#;

const COMPATIBILITY: &str = r#"Read the original prose for what a recipient must do with extra trailing fields or with absent required fields. Only classify the receive policy. Return exactly JSON keys "tail" ("ignore", "reject" or null), "short" ("continue_without_value" if it must remain operable and the passage establishes no universal replacement value, "reject" if explicitly required, or null), and "evidence" (excerpt numbers as JSON integers). Do not convert a normative requirement for the sender into a receiver rule."#;

const MESSAGE: &str = r#"Which exact text token distinguishes the selected declared message in the first field? Who sends it and who receives it? Read the original declaration, heading and framing rule. Return one JSON object with exactly selector, sender, receiver and evidence. Use the precise selector and endpoint names from the source. Evidence is an array of the excerpt NUMBERS as JSON integers, with both the first-field rule and the selected declaration. Return null if the ordinary first-field format or direction is uncertain or conditional. Do not analyze payload behavior in this step."#;

const ACTION: &str = r#"Read the selected normative message declaration for its message-specific effect. If a repeat interval requests a report, select its exact case-sensitive identifier from the referenced declarations. Set positive_interval to "maximum" when the report must happen at least this often (shorter intervals are permitted), or "exact" when the interval is explicitly exact. Set zero_disables to true when zero explicitly suppresses repeats. Return one JSON object with exactly kind ("periodic_report"), report, positive_interval and zero_disables. Return {"kind":"codec_only"} only if there is no normative effect beyond carrying data. Return null if a required effect or condition is unclear or unsupported. Reply with JSON only."#;

const AUDIT_SHARED: &str = r#"Audit every non-null proposed fact using the quoted original passages. Use the detailed grammar for lexical shape, message layout and comment length. Use only explicit recipient prose for unexpected or missing fields. A short-message rule can instruct continued operation even if the exact missing value is unspecified. Return exactly {"entailed":true} or {"entailed":false}."#;

const AUDIT_MESSAGE: &str = r#"Audit the full proposed result against the cited source. The selector must be in the first field for this ordinary message. Verify the direction and the local behavior, including the report selector, maximum or exact positive interval, and zero rule when present. Reject an unmodeled message-specific payload framing rule, condition, or effect if apparent in the quoted source. Return exactly {"entailed":true} or {"entailed":false}."#;
const CODEC_USE: &str = r#"Resolve only the syntax of encoding and decoding one frame for the selected declaration. Does its field syntax use the shared ordinary text format with its exact declared selector as the first field, followed by its fields? Cite both the shared grammar and the original definition. Ignore sender and receiver identity, reactions to a decoded frame, scheduling and transactions. Return {"selector":"exact source token","evidence":[1,2]} with the actual excerpt numbers, or null if the message uses different or unresolved framing."#;
const CODEC_AUDIT: &str = r#"Check that the exact declared selector is carried in the first field of the ordinary shared text framing for this selected message. Verify that the operative declaration and grammar support this interpretation. Check syntax only. A complete message can have additional source-defined behavior outside the scope of the frame codec. Return exactly {"entailed":true} or {"entailed":false}."#;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GrammarProposal {
    layout: Option<TextBodyLayout>,
    comment: Option<CommentBody>,
    evidence: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CompatibilityProposal {
    tail: Option<TrailingFields>,
    short: Option<ShortMessage>,
    evidence: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MessageProposal {
    selector: String,
    sender: String,
    receiver: String,
    evidence: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CodecUseProposal {
    selector: String,
    evidence: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum ActionProposal {
    PeriodicReport {
        report: String,
        zero_disables: bool,
        positive_interval: PositiveInterval,
    },
    CodecOnly {},
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Audit {
    entailed: bool,
}

pub(super) fn record_id(target: &str) -> String {
    if target == message_packet_header::TARGET {
        message_packet_header::RECORD.into()
    } else if target == message_packet_roles::TARGET {
        message_packet_roles::RECORD.into()
    } else if matches!(
        target,
        message_packet_rules::SHARED
            | message_packet_rules::STREAM_TARGET
            | message_packet_rules::TRANSACTION_TARGET
    ) || target.starts_with(message_packet_rules::TARGET_PREFIX)
        || target.starts_with(message_packet_rules::REQUEST_PREFIX)
        || target.starts_with(message_packet_rules::TRANSACTION_ENTITY_PREFIX)
    {
        message_packet_rules::record_id(target)
    } else if target.starts_with(message_packet_payload::PREFIX) {
        message_packet_payload::record_id(target)
    } else if target == SYNTAX_TARGET {
        SYNTAX_RECORD.into()
    } else if let Some(entity) = target.strip_prefix(CODEC_PREFIX) {
        format!("{}:text_wire_use", message_formalization::subject(entity))
    } else {
        format!(
            "{}:text_wire",
            message_formalization::subject(target.trim_start_matches("wire:"))
        )
    }
}

pub(super) enum WireOffer<'a> {
    Text(Offer<'a>),
    PacketPayload(message_packet_payload::Offer<'a>),
    PacketHeader(message_packet_header::Offer<'a>),
    PacketRoles(message_packet_roles::Offer<'a>),
    PacketRules(message_packet_rules::Offer<'a>),
}

impl<'a> WireOffer<'a> {
    pub(super) fn new(ir: &'a SemanticIr, source: &'a str, target: &str) -> Option<Self> {
        if target == message_packet_header::TARGET {
            message_packet_header::Offer::new(ir, source).map(Self::PacketHeader)
        } else if target == message_packet_roles::TARGET {
            message_packet_roles::Offer::new(ir, source).map(Self::PacketRoles)
        } else if matches!(
            target,
            message_packet_rules::SHARED
                | message_packet_rules::STREAM_TARGET
                | message_packet_rules::TRANSACTION_TARGET
        ) || target.starts_with(message_packet_rules::TARGET_PREFIX)
            || target.starts_with(message_packet_rules::REQUEST_PREFIX)
            || target.starts_with(message_packet_rules::TRANSACTION_ENTITY_PREFIX)
        {
            message_packet_rules::Offer::new(ir, source, target).map(Self::PacketRules)
        } else if target.starts_with(message_packet_payload::PREFIX) {
            message_packet_payload::Offer::new(ir, source, target).map(Self::PacketPayload)
        } else {
            Offer::new(ir, source, target).map(Self::Text)
        }
    }

    pub(super) fn has_dependencies(&self) -> bool {
        match self {
            Self::Text(offer) => offer
                .requirements()
                .iter()
                .all(|id| offer.ir.message_semantics.contains_key(id)),
            Self::PacketPayload(_)
            | Self::PacketHeader(_)
            | Self::PacketRoles(_)
            | Self::PacketRules(_) => true,
        }
    }

    pub(super) fn fingerprint(&self) -> String {
        match self {
            Self::Text(offer) => offer.fingerprint(),
            Self::PacketPayload(offer) => offer.fingerprint(),
            Self::PacketHeader(offer) => offer.fingerprint(),
            Self::PacketRoles(offer) => offer.fingerprint(),
            Self::PacketRules(offer) => offer.fingerprint(),
        }
    }

    pub(super) fn supports_record(&self, record: &Record) -> bool {
        match self {
            Self::Text(offer) => offer.supports_record(record),
            Self::PacketPayload(offer) => offer.supports_record(record),
            Self::PacketHeader(offer) => offer.supports_record(record),
            Self::PacketRoles(offer) => offer.supports_record(record),
            Self::PacketRules(offer) => offer.supports_record(record),
        }
    }

    pub(super) fn bind(
        &self,
        target: &str,
        review: &FormalizationReview,
    ) -> Result<Vec<Node>, String> {
        match self {
            Self::Text(offer) => offer.bind(target, review),
            Self::PacketPayload(offer) => offer.bind(target, review),
            Self::PacketHeader(offer) => offer.bind(review),
            Self::PacketRoles(offer) => offer.bind(review),
            Self::PacketRules(offer) => offer.bind(target, review),
        }
    }

    pub(super) fn interpret(
        &self,
        target: &str,
        llm: &LlmCall<'_>,
    ) -> Result<FormalizationReview, LlmCallResult> {
        match self {
            Self::Text(offer) => offer.interpret(target, llm),
            Self::PacketPayload(offer) => offer.interpret(target, llm),
            Self::PacketHeader(offer) => offer.interpret(llm),
            Self::PacketRoles(offer) => offer.interpret(llm),
            Self::PacketRules(offer) => offer.interpret(target, llm),
        }
    }
}

pub(super) struct Offer<'a> {
    ir: &'a SemanticIr,
    source: &'a str,
    subject: Option<String>,
    names: BTreeMap<String, Range<usize>>,
    excerpts: Vec<Range<usize>>,
    framing_excerpts: BTreeSet<RangeKey>,
    declarations: BTreeSet<RangeKey>,
    reports: BTreeMap<String, (String, Range<usize>)>,
    frame_only: bool,
}

type RangeKey = (usize, usize);

fn key(span: &Range<usize>) -> RangeKey {
    (span.start, span.end)
}

fn evidence_id(span: &Range<usize>) -> String {
    format!("evidence:{}:{}", span.start, span.end)
}

pub(super) fn unsigned_number(token: &str) -> Option<u64> {
    if let Some(hex) = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))
    {
        return (!hex.is_empty() && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .then(|| u64::from_str_radix(hex, 16).ok())
            .flatten();
    }
    if !token.is_empty() && token.bytes().all(|byte| byte.is_ascii_digit()) {
        return token.parse().ok();
    }
    const WORDS: &[&str] = &[
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen",
    ];
    WORDS
        .iter()
        .position(|word| token.eq_ignore_ascii_case(word))
        .map(|n| n as u64)
}

pub(super) fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .filter(|token| !token.is_empty())
}

fn contains_source_token(text: &str, value: &str) -> bool {
    !value.is_empty()
        && text.match_indices(value).any(|(start, _)| {
            let end = start + value.len();
            let boundary = |c: char| !c.is_alphanumeric() && c != '_';
            text[..start].chars().next_back().is_none_or(boundary)
                && text[end..].chars().next().is_none_or(boundary)
        })
}

fn contains_endpoint(text: &str, endpoint: &str) -> bool {
    let value = endpoint.to_ascii_lowercase();
    let folded = text.to_ascii_lowercase();
    if contains_source_token(&folded, &value) {
        return true;
    }
    // Text extraction can concatenate adjacent styled fragments within a cell.
    // Admit the literal at a lowercase-to-uppercase boundary for review, while
    // retaining the untouched cell as evidence.
    !value.is_empty()
        && folded.match_indices(&value).any(|(start, _)| {
            let end = start + value.len();
            text[..start]
                .chars()
                .next_back()
                .is_some_and(char::is_lowercase)
                && text[start..].chars().next().is_some_and(char::is_uppercase)
                && text[end..]
                    .chars()
                    .next()
                    .is_none_or(|c| !c.is_alphanumeric() && c != '_')
        })
}

impl<'a> Offer<'a> {
    pub(super) fn new(ir: &'a SemanticIr, source: &'a str, target: &str) -> Option<Self> {
        let frame_only = target.starts_with(CODEC_PREFIX);
        let framing = ir.message_semantics.get(message_framing::RECORD)?;
        let nodes: BTreeMap<_, _> = ir
            .graph
            .nodes
            .iter()
            .map(|n| (n.id.as_str(), &n.data))
            .collect();
        let mut framing_excerpts = BTreeSet::new();
        let mut declarations = BTreeSet::new();
        let mut names = BTreeMap::new();
        for evidence in &framing.evidence {
            let NodeData::Evidence { span, .. } = nodes.get(evidence.as_str())? else {
                return None;
            };
            framing_excerpts.insert(key(span));
        }
        let mut excerpts = framing_excerpts.clone();
        let subject = if target == SYNTAX_TARGET {
            // Lexical retrieval only. Admission still requires interpretation of the original prose.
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
                    let text = source.get(span.clone())?.to_ascii_lowercase();
                    let score = [
                        "receiver",
                        "receiv",
                        "unexpected",
                        "extra",
                        "too few",
                        "insufficient",
                        "missing",
                        "trailing",
                        "compatib",
                        "unknown",
                        "omit",
                        "ignore",
                    ]
                    .iter()
                    .filter(|term| text.contains(**term))
                    .count();
                    (score >= 3 && (text.contains("parameter") || text.contains("field")))
                        .then_some((std::cmp::Reverse(score), key(span)))
                })
                .collect();
            candidates.sort_unstable();
            excerpts.extend(candidates.into_iter().take(6).map(|(_, span)| span));
            None
        } else {
            let entity = target
                .strip_prefix(CODEC_PREFIX)
                .or_else(|| target.strip_prefix("wire:"))?;
            let projection = ir.message_index.as_ref()?.get(entity)?;
            for declaration in projection.resolved_declarations()? {
                let NodeData::Declaration { alternatives, .. } = nodes.get(declaration.as_str())?
                else {
                    return None;
                };
                for alternative in alternatives.iter().filter(|alt| {
                    crate::workflows::message_semantics::message_category(&alt.category)
                }) {
                    let NodeData::Evidence { span, .. } =
                        nodes.get(alternative.declaration_evidence.as_str())?
                    else {
                        return None;
                    };
                    if span.len() > 2_500 {
                        continue;
                    }
                    declarations.insert(key(span));
                    excerpts.insert(key(span));
                    let NodeData::Evidence { span: name, .. } =
                        nodes.get(alternative.name_evidence.as_str())?
                    else {
                        return None;
                    };
                    names.insert(alternative.name.clone(), name.clone());
                    if let Some(heading) = ir
                        .graph
                        .nodes
                        .iter()
                        .filter_map(|node| match &node.data {
                            NodeData::Section { span: section, .. }
                                if section.start <= span.start && section.end >= span.end =>
                            {
                                Some(section)
                            }
                            _ => None,
                        })
                        .min_by_key(|section| section.len())
                    {
                        let line = source.get(heading.clone())?.lines().next()?;
                        excerpts.insert((heading.start, heading.start + line.len()));
                    }
                }
            }
            if declarations.is_empty() {
                return None;
            }
            Some(message_formalization::subject(entity))
        };
        let mut reports = BTreeMap::new();
        let mut ambiguous_reports = BTreeSet::new();
        if !frame_only && let Some(subject) = &subject {
            for (entity, projection) in ir.message_index.as_ref()? {
                if message_formalization::subject(entity) == *subject {
                    continue;
                }
                for id in projection.resolved_declarations().into_iter().flatten() {
                    let Some(NodeData::Declaration { alternatives, .. }) = nodes.get(id.as_str())
                    else {
                        continue;
                    };
                    for alternative in alternatives.iter().filter(|alt| {
                        crate::workflows::message_semantics::message_category(&alt.category)
                            && declarations.iter().any(|&(start, end)| {
                                contains_source_token(&source[start..end], &alt.name)
                            })
                    }) {
                        let Some(NodeData::Evidence { span, .. }) =
                            nodes.get(alternative.name_evidence.as_str())
                        else {
                            continue;
                        };
                        let entry = reports
                            .entry(alternative.name.clone())
                            .or_insert_with(|| (entity.clone(), span.clone()));
                        if entry.0 != *entity {
                            ambiguous_reports.insert(alternative.name.clone());
                        }
                    }
                }
            }
        }
        reports.retain(|name, _| !ambiguous_reports.contains(name));
        let excerpts: Vec<_> = excerpts
            .into_iter()
            .map(|(start, end)| start..end)
            .collect();
        (excerpts.iter().map(Range::len).sum::<usize>() <= 15_000).then_some(Self {
            ir,
            source,
            subject,
            names,
            excerpts,
            framing_excerpts,
            declarations,
            reports,
            frame_only,
        })
    }

    fn numbered(&self, include: impl Fn(&Range<usize>) -> bool) -> String {
        serde_json::json!({
            "declared_names": self.names.keys().collect::<Vec<_>>(),
            "excerpts": self.excerpts.iter().enumerate().filter(|(_, span)| include(span)).map(|(index, span)| {
                serde_json::json!({"n":index + 1, "text": &self.source[span.clone()]})
            }).collect::<Vec<_>>()
        })
        .to_string()
    }

    fn fingerprint(&self) -> String {
        if self.frame_only {
            return extraction_fingerprint(&self.numbered(|_| true), &[CODEC_USE, CODEC_AUDIT]);
        }
        extraction_fingerprint(
            &self.numbered(|_| true),
            &[
                INTEGER,
                GRAMMAR,
                COMPATIBILITY,
                MESSAGE,
                ACTION,
                AUDIT_SHARED,
                AUDIT_MESSAGE,
                &serde_json::json!(self.reports).to_string(),
            ],
        )
    }

    fn cited(&self, evidence: &[usize]) -> Option<BTreeSet<String>> {
        let ids = evidence
            .iter()
            .map(|n| {
                n.checked_sub(1)
                    .and_then(|i| self.excerpts.get(i))
                    .map(evidence_id)
            })
            .collect::<Option<BTreeSet<_>>>()?;
        (!ids.is_empty()).then_some(ids)
    }

    fn witness(&self, record: &Record) -> Vec<&Range<usize>> {
        self.excerpts
            .iter()
            .chain(self.reports.values().map(|(_, span)| span))
            .filter(|span| record.evidence.contains(&evidence_id(span)))
            .collect()
    }

    fn requirements(&self) -> BTreeSet<String> {
        match &self.subject {
            Some(subject) => BTreeSet::from([
                subject.clone(),
                if self.frame_only && self.ir.payload_alternatives(subject).is_some() {
                    format!("{subject}:payload_alternatives")
                } else {
                    format!("{subject}:payload_contract")
                },
                SYNTAX_RECORD.into(),
            ]),
            None => BTreeSet::from([message_framing::RECORD.into()]),
        }
    }

    fn supports(&self, record: &Record, reviewed: bool) -> bool {
        let witnesses = self.witness(record);
        if witnesses.len() != record.evidence.len()
            || witnesses.is_empty()
            || record.requires != self.requirements()
            || (!reviewed && record.finding.is_reviewed())
        {
            return false;
        }
        let shared_framing = self.ir.message_semantics.get(message_framing::RECORD);
        let cites_grammar =
            shared_framing.is_some_and(|framing| !framing.evidence.is_disjoint(&record.evidence));
        let cites_selector = |selector: &str| {
            self.names.get(selector).is_some_and(|name| {
                witnesses.iter().any(|span| {
                    self.declarations.contains(&key(span))
                        && span.start <= name.start
                        && span.end >= name.end
                })
            })
        };
        match (record.finding.supported_fact(), &self.subject) {
            (
                Some(Fact::TextWireSyntax {
                    framing,
                    integer,
                    tail,
                    short,
                    layout,
                    comment,
                }),
                None,
            ) => {
                framing == message_framing::RECORD
                    && (integer.is_none() && layout.is_none() && comment.is_none() || cites_grammar)
                    && (tail.is_none() && short.is_none()
                        || witnesses
                            .iter()
                            .any(|span| !self.framing_excerpts.contains(&key(span))))
            }
            (
                Some(Fact::TextWireUse {
                    message,
                    syntax,
                    selector,
                }),
                Some(subject),
            ) => {
                self.frame_only
                    && message == subject
                    && syntax == SYNTAX_RECORD
                    && cites_grammar
                    && cites_selector(selector)
            }
            (
                Some(Fact::TextWireMessage {
                    message,
                    syntax,
                    selector,
                    sender,
                    receiver,
                    behavior,
                }),
                Some(subject),
            ) => {
                let endpoint_witness = |endpoint: &str| {
                    witnesses
                        .iter()
                        .any(|span| contains_endpoint(&self.source[(*span).clone()], endpoint))
                };
                !self.frame_only
                    && message == subject
                    && syntax == SYNTAX_RECORD
                    && cites_grammar
                    && cites_selector(selector)
                    && endpoint_witness(sender)
                    && endpoint_witness(receiver)
                    && match behavior {
                        TextMessageBehavior::PeriodicReport {
                            report,
                            report_entity,
                            ..
                        } => {
                            self.reports.get(report).is_some_and(|(entity, span)| {
                                entity == report_entity
                                    && record.evidence.contains(&evidence_id(span))
                            }) && witnesses.iter().any(|span| {
                                self.declarations.contains(&key(span))
                                    && contains_source_token(&self.source[(*span).clone()], report)
                            })
                        }
                        TextMessageBehavior::CodecOnly {} => true,
                    }
            }
            _ => false,
        }
    }

    pub(super) fn supports_record(&self, record: &Record) -> bool {
        self.supports(record, true)
    }

    pub(super) fn bind(
        &self,
        target: &str,
        review: &FormalizationReview,
    ) -> Result<Vec<Node>, String> {
        if review.fingerprint != self.fingerprint() {
            return Err(format!(
                "Saved wire interpretation has different original source for {target}"
            ));
        }
        if review.records.is_empty() {
            return Ok(Vec::new());
        }
        let record = review
            .records
            .get(&record_id(target))
            .filter(|record| review.records.len() == 1 && self.supports(record, false))
            .ok_or_else(|| format!("Invalid recorded wire interpretation for {target}"))?;
        Ok(self
            .witness(record)
            .into_iter()
            .map(|span| Node {
                id: evidence_id(span),
                data: NodeData::Evidence {
                    span: span.clone(),
                    quote: self.source[span.clone()].into(),
                },
            })
            .collect())
    }

    pub(super) fn interpret(
        &self,
        target: &str,
        llm: &LlmCall<'_>,
    ) -> Result<FormalizationReview, LlmCallResult> {
        self.interpret_with(target, |prompt, context| {
            match llm.run_semantic_text_step(
                prompt,
                context,
                llm.max_tokens().min(512),
                matches!(prompt, AUDIT_SHARED | AUDIT_MESSAGE | CODEC_AUDIT),
            ) {
                Err(LlmCallResult::BlankTextCompletion) => Ok(String::new()),
                result => result,
            }
        })
    }

    fn interpret_with<E>(
        &self,
        target: &str,
        mut ask: impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<FormalizationReview, E> {
        let mut review = FormalizationReview {
            fingerprint: self.fingerprint(),
            records: BTreeMap::new(),
        };
        let request = self.numbered(|_| true);
        let result = if self.frame_only {
            let Some(subject) = &self.subject else {
                return Ok(review);
            };
            let response = ask(CODEC_USE, &self.numbered(|_| true))?;
            let Ok(proposal) =
                serde_json::from_str::<CodecUseProposal>(&strip_code_fences(&response))
            else {
                return Ok(review);
            };
            Some((
                Fact::TextWireUse {
                    message: subject.clone(),
                    syntax: SYNTAX_RECORD.into(),
                    selector: proposal.selector,
                },
                proposal.evidence,
                CODEC_AUDIT,
            ))
        } else if let Some(subject) = &self.subject {
            let response = ask(MESSAGE, &request)?;
            let Ok(proposal) =
                serde_json::from_str::<MessageProposal>(&strip_code_fences(&response))
            else {
                return Ok(review);
            };
            let response = ask(ACTION, &serde_json::json!({
                "selected_declaration": self.declarations.iter().map(|&(start, end)| &self.source[start..end]).collect::<Vec<_>>(),
                "referenced_declarations": self.reports.keys().collect::<Vec<_>>(),
            }).to_string())?;
            let behavior =
                match serde_json::from_str::<ActionProposal>(&strip_code_fences(&response)) {
                    Ok(ActionProposal::PeriodicReport {
                        report,
                        zero_disables,
                        positive_interval,
                    }) => {
                        let Some((entity, _)) = self.reports.get(&report) else {
                            return Ok(review);
                        };
                        TextMessageBehavior::PeriodicReport {
                            report,
                            report_entity: entity.clone(),
                            zero_disables,
                            positive_interval,
                        }
                    }
                    Ok(ActionProposal::CodecOnly {}) => TextMessageBehavior::CodecOnly {},
                    Err(_) => return Ok(review),
                };
            Some((
                Fact::TextWireMessage {
                    message: subject.clone(),
                    syntax: SYNTAX_RECORD.into(),
                    selector: proposal.selector,
                    sender: proposal.sender,
                    receiver: proposal.receiver,
                    behavior,
                },
                proposal.evidence,
                AUDIT_MESSAGE,
            ))
        } else {
            let integer = self.integer_syntax(&mut ask)?;
            let grammar_response = ask(
                GRAMMAR,
                &self.numbered(|span| self.framing_excerpts.contains(&key(span))),
            )?;
            let compat_response = ask(
                COMPATIBILITY,
                &self.numbered(|span| !self.framing_excerpts.contains(&key(span))),
            )?;
            match (
                serde_json::from_str::<GrammarProposal>(&strip_code_fences(&grammar_response)),
                serde_json::from_str::<CompatibilityProposal>(&strip_code_fences(&compat_response)),
            ) {
                (Ok(mut grammar), Ok(compat)) => {
                    if !self.valid_partition(&grammar.evidence, true)
                        || !self.valid_partition(&compat.evidence, false)
                    {
                        return Ok(review);
                    }
                    grammar
                        .evidence
                        .extend(integer.iter().map(|(index, _)| *index));
                    grammar.evidence.extend(compat.evidence);
                    Some((
                        Fact::TextWireSyntax {
                            framing: message_framing::RECORD.into(),
                            integer: integer.map(|(_, syntax)| syntax),
                            layout: grammar.layout,
                            comment: grammar.comment,
                            tail: compat.tail,
                            short: compat.short,
                        },
                        grammar.evidence,
                        AUDIT_SHARED,
                    ))
                }
                _ => None,
            }
        };
        let Some((fact, citations, audit)) = result else {
            return Ok(review);
        };
        let Some(mut evidence) = self.cited(&citations) else {
            return Ok(review);
        };
        if self.subject.is_some() {
            // The final review checks applicability against the original shared grammar
            // even if the message proposal cites only its local definition.
            evidence.extend(
                self.excerpts
                    .iter()
                    .filter(|span| self.framing_excerpts.contains(&key(span)))
                    .map(evidence_id),
            );
        }
        if let Fact::TextWireMessage {
            behavior: TextMessageBehavior::PeriodicReport { report, .. },
            ..
        } = &fact
        {
            evidence.insert(evidence_id(&self.reports[report].1));
        }
        let record = Record {
            evidence,
            requires: self.requirements(),
            finding: Finding::ModelSupported { fact },
        };
        if !self.supports(&record, false) {
            return Ok(review);
        }
        let request = serde_json::json!({
            "proposal": record.finding.supported_fact(),
            "original_excerpts": self.witness(&record).into_iter()
                .map(|span| &self.source[span.clone()]).collect::<Vec<_>>(),
        })
        .to_string();
        let response = ask(audit, &request)?;
        if serde_json::from_str::<Audit>(&strip_code_fences(&response))
            .is_ok_and(|audit| audit.entailed)
        {
            review.records.insert(record_id(target), record);
        }
        Ok(review)
    }

    fn valid_partition(&self, citations: &[usize], framing: bool) -> bool {
        citations.iter().all(|index| {
            index
                .checked_sub(1)
                .and_then(|i| self.excerpts.get(i))
                .is_some_and(|span| self.framing_excerpts.contains(&key(span)) == framing)
        })
    }

    fn integer_syntax<E>(
        &self,
        ask: &mut impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<Option<(usize, IntegerSyntax)>, E> {
        let candidates: Vec<_> = self
            .excerpts
            .iter()
            .enumerate()
            .filter_map(|(index, span)| {
                if !self.framing_excerpts.contains(&key(span)) {
                    return None;
                }
                let productions: Vec<_> = self.source[span.clone()]
                    .lines()
                    .filter(|line| {
                        line.split_once("::=").is_some_and(|(name, _)| {
                            ["int", "natural", "digit", "decimal", "sign"]
                                .iter()
                                .any(|token| {
                                    contains_source_token(&name.to_ascii_lowercase(), token)
                                })
                        })
                    })
                    .collect();
                (!productions.is_empty()).then_some((index + 1, productions.join("\n")))
            })
            .collect();
        let [(index, source)] = candidates.as_slice() else {
            return Ok(None);
        };
        let response = ask(INTEGER, source)?;
        let syntax = match strip_code_fences(&response).trim() {
            "signed_decimal" => Some(IntegerSyntax::SignedDecimal),
            "unsigned_decimal" => Some(IntegerSyntax::UnsignedDecimal),
            _ => None,
        };
        Ok(syntax.map(|syntax| (*index, syntax)))
    }
}

pub(super) const DECIMAL_RECORD: &str = "message_semantic:document_text_decimal_syntax";

fn grammar_line(line: &str) -> Option<(&str, &str)> {
    let (left, right) = line.split_once("::=")?;
    let left = left.trim().strip_prefix('<')?;
    // Some original text conversions omit the closing nonterminal marker.
    let name = left.strip_suffix('>').unwrap_or(left);
    (!name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphabetic()))
        .then_some((name, right))
}

fn compact_production(body: &str) -> String {
    let mut quoted = false;
    body.chars()
        .filter(|&character| {
            if character == '\'' {
                quoted = !quoted;
            }
            quoted || !character.is_ascii_whitespace()
        })
        .collect()
}

fn decimal_separator(grammar: &str, integer_syntax: IntegerSyntax) -> Option<u8> {
    let rules = grammar.lines().filter_map(grammar_line).collect::<Vec<_>>();
    let mut separators = BTreeSet::new();
    for (name, body) in &rules {
        if !matches!(*name, "decimal" | "float") {
            continue;
        }
        let body = compact_production(body);
        let (with_fraction, without_fraction) = body.split_once('|')?;
        let integer = without_fraction.strip_prefix('<')?.strip_suffix('>')?;
        let (mark, natural) = with_fraction
            .strip_prefix(without_fraction)?
            .split_once('\'')?;
        let (separator, digits) = natural.split_once('\'')?;
        let [separator] = separator.as_bytes() else {
            return None;
        };
        if !mark.is_empty()
            || !separator.is_ascii_punctuation()
            || *separator == b'-'
            || *separator == b'\''
        {
            return None;
        }
        let natural = digits.strip_prefix('<')?.strip_suffix('>')?;
        let integer_body = match integer_syntax {
            IntegerSyntax::SignedDecimal => format!("'-'<{natural}>|<{natural}>"),
            IntegerSyntax::UnsignedDecimal => format!("<{natural}>"),
        };
        let agrees_with = |name, expected: &str| {
            let mut candidates = rules.iter().filter(|(candidate, _)| *candidate == name);
            candidates
                .next()
                .is_some_and(|(_, body)| compact_production(body) == expected)
                && candidates.all(|(_, body)| compact_production(body) == expected)
        };
        if !agrees_with(integer, &integer_body) {
            return None;
        }
        let natural_digits = format!("<digit>|<digit><{natural}>");
        if !agrees_with(natural, &natural_digits) {
            return None;
        }
        separators.insert(*separator);
    }
    (separators.len() == 1)
        .then(|| separators.first().copied())
        .flatten()
}

pub(super) fn derive_decimal(ir: &SemanticIr) -> Option<Record> {
    let syntax = ir.message_semantics.get(SYNTAX_RECORD)?;
    let Fact::TextWireSyntax {
        integer: Some(integer),
        ..
    } = syntax.finding.supported_fact()?
    else {
        return None;
    };
    let mut separators = BTreeSet::new();
    let evidence = ir
        .graph
        .nodes
        .iter()
        .filter_map(|node| {
            if !syntax.evidence.contains(&node.id) {
                return None;
            }
            let NodeData::Evidence { quote, .. } = &node.data else {
                return None;
            };
            separators.insert(decimal_separator(quote, *integer)?);
            Some(node.id.clone())
        })
        .collect();
    if separators.len() != 1 {
        return None;
    }
    Some(Record {
        evidence,
        requires: BTreeSet::from([SYNTAX_RECORD.into()]),
        finding: Finding::Structural {
            fact: Fact::TextDecimalSyntax {
                syntax: SYNTAX_RECORD.into(),
                fraction_separator: *separators.first()?,
            },
        },
    })
}

#[cfg(test)]
#[path = "../../../../tests/workflows/message_wire_test.rs"]
mod tests;
