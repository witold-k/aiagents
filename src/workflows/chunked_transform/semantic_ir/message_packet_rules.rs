// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Bounded packet boundary, transport and transaction evidence.

use super::*;
use crate::workflows::message_semantics::{
    EmptyDelimiterPolicy, EmptyTerminator, EscapePlacement, Fact, Finding, Modality,
    OctetSubstitution, PacketRule, PacketRuleKind, PayloadDirection, TimeoutComparison,
};
use message_wire::{unsigned_number, words};

pub(super) const SHARED: &str = "wire:packet:scope";
pub(super) const TARGET_PREFIX: &str = "wire:packet:target:";
pub(super) const REQUEST_PREFIX: &str = "wire:packet:request:";
pub(super) const STREAM_TARGET: &str = "wire:packet:envelope:document";
pub(super) const TRANSACTION_TARGET: &str = "wire:packet:transaction:document";
pub(super) const TRANSACTION_ENTITY_PREFIX: &str = "wire:packet:transaction:entity:";
pub(super) const RECORD: &str = "message_semantic:document_packet_rules";
pub(super) const STREAM_RECORD: &str = "message_semantic:document_stream_envelope";
pub(super) const STREAM_RECEIVE_RECORD: &str = "message_semantic:document_stream_envelope_receive";
pub(super) const TRANSACTION_RECORD: &str = "message_semantic:document_packet_transaction_rules";

pub(super) fn shared_rules(ir: &SemanticIr) -> &[PacketRule] {
    match message_wire_rust::fact(ir, RECORD) {
        Some(Fact::PacketRules { rules, .. }) => rules,
        _ => &[],
    }
}

pub(super) fn payload_maximum(ir: &SemanticIr) -> Result<Option<u16>, &'static str> {
    let mut limits = shared_rules(ir)
        .iter()
        .filter_map(|entry| match entry.rule {
            PacketRuleKind::PayloadLimit { maximum_bytes } => Some(maximum_bytes),
            _ => None,
        });
    let first = limits.next();
    if limits.any(|other| Some(other) != first) {
        return Err("Conflicting packet payload limits");
    }
    Ok(first)
}

/// Find the encoding choices common to all admitted empty-payload clauses.
pub(super) fn empty_termination(ir: &SemanticIr) -> Result<Option<EmptyTerminator>, &'static str> {
    let (mut omitted, mut required, mut optional) = (false, false, false);
    for entry in shared_rules(ir) {
        match entry.rule {
            PacketRuleKind::EmptyTerminator {
                policy: EmptyTerminator::Omitted,
            } => omitted = true,
            PacketRuleKind::EmptyTerminator {
                policy: EmptyTerminator::Required,
            } => required = true,
            PacketRuleKind::EmptyTerminator {
                policy: EmptyTerminator::Optional,
            } => optional = true,
            _ => {}
        }
    }
    match (omitted, required, optional) {
        (true, true, _) => Err("Empty-payload clauses have no common encoding"),
        (true, false, _) => Ok(Some(EmptyTerminator::Omitted)),
        (false, true, _) => Ok(Some(EmptyTerminator::Required)),
        (false, false, true) => Ok(Some(EmptyTerminator::Optional)),
        (false, false, false) => Ok(None),
    }
}

const AUDIT: &str = r#"Independently verify these packet rules using only the supplied original excerpts. Return a JSON array containing only the integer IDs whose entire rule and numeric values are established. Preserve separately asserted contradictory rules. Do not infer request behavior from response semantics, transport applicability from application framing, or required rules from worked examples."#;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Topic {
    Payload,
    Integrity,
    Stream,
    StreamContract,
    Datagram,
    Sequence,
    Timing,
    TransactionSequence,
    TransactionTiming,
    Command,
    OutgoingUse,
}

impl Topic {
    fn terms(self) -> &'static [&'static str] {
        match self {
            Self::Payload => &["terminat", "length", "field", "omitted", "maximum"],
            Self::Integrity => &[
                "computed",
                "precede",
                "algorithm",
                "check sequence",
                "checksum",
            ],
            Self::Stream | Self::StreamContract => {
                &["escape", "substitutions", "initial", "final", "byte"]
            }
            Self::Datagram => &[
                "contains a single",
                "each",
                "packet",
                "header",
                "udp",
                "datagram",
            ],
            Self::Sequence | Self::TransactionSequence => {
                &["sequence number", "initial", "wraps", "echo", "increment"]
            }
            Self::Timing | Self::TransactionTiming => &[
                "timeout",
                "elapsed",
                "wait for a response",
                "seconds",
                "receives message characters",
            ],
            Self::Command | Self::OutgoingUse => &[],
        }
    }

    fn prompt(self) -> &'static str {
        match self {
            Self::Payload => {
                r#"Return each explicit shared payload rule. Supported shapes: {"kind":"payload_limit","maximum_bytes":0} for a maximum DATA field size in bytes, {"kind":"empty_terminator","policy":"omitted"} (or "optional" or "required") for the empty payload terminator. Keep inconsistent empty policies as separate entries with their respective original clauses. Do not generalize nonempty rules to empty data."#
            }
            Self::Integrity => {
                r#"Return {"kind":"integrity","width_bits":0,"algorithm_reference":"exact named algorithm or standard from the clause","coverage":"preceding_octets"} only if all three are explicit. Use the short exact source name of the algorithm or referenced standard, and return the width as a decimal integer. Do not fill checksum parameters from background knowledge or conflate transport escapes with checksum coverage."#
            }
            Self::Stream => {
                r#"Return {"kind":"escaped_envelope","scheme":"exact scheme name","delimiter":0,"escape":0,"substitutions":[{"original":100,"escaped":101}],"initial_delimiter_optional":true} if the original defines an escape prefix and exact byte substitutions. Convert each hexadecimal source byte to decimal. Each substitution has the two decimal integer octets, namely the original byte and the byte emitted after the escape prefix. The escaped value excludes the prefix itself. Include outgoing substitutions only. The initial-delimiter flag concerns sender behavior. Do not infer which transports use the envelope."#
            }
            Self::Datagram => {
                r#"Return {"kind":"single_message_datagram","transport":"exact named transport"} if the original explicitly assigns one command or response per datagram. Copy the actual transport name from the text. Do not infer whether an inner byte-escaped envelope is also present."#
            }
            Self::Sequence => {
                r#"Return {"kind":"sequence","initial":0,"increment":0,"echo_in_response":true} only when initial request number, request increment and response correlation are explicit. Do not infer a receive-side rejection rule from numbering."#
            }
            Self::Timing => {
                r#"Extract only shared explicitly defined timing rules. Shapes: {"kind":"stop_and_wait"} when a client must wait for a response before sending another request, {"kind":"response_timeout","seconds":0} for the ordinary client response wait, and {"kind":"inter_octet_timeout","seconds":0,"response_code":0} for the recipient inter-character gap with a specified responder status. Exclude file-transfer exceptions. Convert each hexadecimal code to a JSON decimal integer. In JSON, all numbers must be decimal."#
            }
            Self::Command => {
                r#"For the specified message only, return {"kind":"device_capability","capability":"exact source capability phrase","unsupported_response_codes":[0]} if both its applicability and permitted unsupported response codes are explicit. Return {"kind":"response_payload","optional":true} for an explicitly optional successful response value or false if explicitly required. An optional value can also be present. Put both supported rules in the array. Convert hexadecimal source codes to JSON decimal integers, including any code written with a gap between its digits. Do not infer code bytes for any request header field."#
            }
            Self::OutgoingUse => "Explicit outgoing capability clause, version 1",
            Self::StreamContract => "Explicit outgoing byte-stream envelope, version 1",
            Self::TransactionSequence => "Explicit sequence ownership and rollover, version 1",
            Self::TransactionTiming => "Explicit request timing clauses, version 1",
        }
    }

    fn accepts(self, rule: &PacketRuleKind) -> bool {
        matches!(
            (self, rule),
            (
                Self::Payload,
                PacketRuleKind::PayloadLimit { .. } | PacketRuleKind::EmptyTerminator { .. }
            ) | (Self::Integrity, PacketRuleKind::Integrity { .. })
                | (
                    Self::Stream,
                    PacketRuleKind::EscapedEnvelope {
                        placement: None,
                        ..
                    }
                )
                | (
                    Self::StreamContract,
                    PacketRuleKind::EscapedEnvelope {
                        placement: Some(_),
                        ..
                    }
                )
                | (Self::Datagram, PacketRuleKind::SingleMessageDatagram { .. })
                | (Self::Sequence, PacketRuleKind::Sequence { .. })
                | (
                    Self::TransactionSequence,
                    PacketRuleKind::Sequence {
                        echo_modality: Some(_),
                        ..
                    } | PacketRuleKind::SequenceRollover { .. }
                )
                | (
                    Self::Timing,
                    PacketRuleKind::StopAndWait {}
                        | PacketRuleKind::ResponseTimeout { .. }
                        | PacketRuleKind::InterOctetTimeout { .. }
                )
                | (
                    Self::TransactionTiming,
                    PacketRuleKind::StopAndWait {}
                        | PacketRuleKind::ResponseTimeout { .. }
                        | PacketRuleKind::InterOctetTimeout {
                            comparison: Some(_),
                            ..
                        }
                )
                | (
                    Self::Command,
                    PacketRuleKind::DeviceCapability { .. }
                        | PacketRuleKind::ResponsePayload { .. }
                )
                | (
                    Self::OutgoingUse,
                    PacketRuleKind::RequestApplicability { .. }
                )
        )
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    rule: PacketRuleKind,
    evidence: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Reply {
    Many(Vec<Proposal>),
    One(Proposal),
    Bare(PacketRuleKind),
}

pub(super) fn record_id(target: &str) -> String {
    if target == SHARED {
        RECORD.into()
    } else if target == STREAM_TARGET {
        STREAM_RECORD.into()
    } else if target == TRANSACTION_TARGET {
        TRANSACTION_RECORD.into()
    } else if let Some(entity) = target.strip_prefix(REQUEST_PREFIX) {
        format!(
            "{}:request_packet_rules",
            message_formalization::subject(entity)
        )
    } else {
        let entity = target
            .strip_prefix("wire:packet:transaction:")
            .unwrap_or_else(|| target.trim_start_matches(TARGET_PREFIX));
        format!("{}:packet_rules", message_formalization::subject(entity))
    }
}

pub(super) struct Offer<'a> {
    source: &'a str,
    subject: String,
    requires: BTreeSet<String>,
    response_optional: Option<bool>,
    excerpts: BTreeMap<Topic, Vec<Range<usize>>>,
}

fn evidence_id(span: &Range<usize>) -> String {
    format!("evidence:{}:{}", span.start, span.end)
}

fn section_prefix(source: &str, span: &Range<usize>) -> Option<Range<usize>> {
    let snippet = source.get(span.clone())?;
    let heading = snippet.lines().next()?;
    let tail = snippet[heading.len()..]
        .split_inclusive('\n')
        .take_while(|line| line.len() <= 1500 && !line.trim_start().starts_with('#'))
        .map(str::len)
        .sum::<usize>();
    let span = span.start..span.start + heading.len() + tail;
    (tail > 15 && span.len() <= 3600).then_some(span)
}

fn sentences(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.split_terminator(['.', ';', '!', '?', '\n'])
        .map(|sentence| words(sentence).collect())
}

fn phrase(tokens: &[&str], words: &[&str]) -> bool {
    tokens.windows(words.len()).any(|window| window == words)
}

fn sequence_rule(text: &str) -> Option<PacketRuleKind> {
    let tokens: Vec<_> = words(text).collect();
    let initials = tokens
        .windows(6)
        .filter_map(|window| match window {
            ["starts", "with", value, "for", "the", "initial"] => unsigned_number(value),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    let increments = tokens
        .windows(3)
        .filter_map(|window| match window {
            ["incremented", "by", value] => unsigned_number(value).filter(|value| *value > 0),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    let should = phrase(&tokens, &["response", "should", "echo"]);
    let must = phrase(&tokens, &["response", "must", "echo"]);
    if initials.len() != 1 || increments.len() != 1 || should == must {
        return None;
    }
    Some(PacketRuleKind::Sequence {
        initial: *initials.first()?,
        increment: *increments.first()?,
        echo_in_response: true,
        echo_modality: Some(if should {
            Modality::Should
        } else {
            Modality::Must
        }),
    })
}

fn sequence_value(tokens: &[&str]) -> Option<u64> {
    if let [value] = tokens {
        return unsigned_number(value);
    }
    if !(2..=8).contains(&tokens.len()) {
        return None;
    }
    tokens.iter().try_fold(0u64, |value, token| {
        let hex = token.strip_prefix("0x")?;
        if hex.len() != 2 {
            return None;
        }
        let byte = u8::from_str_radix(hex, 16).ok()?;
        Some((value << 8) | u64::from(byte))
    })
}

fn rollover_rules(text: &str) -> impl Iterator<Item = PacketRuleKind> + '_ {
    sentences(text).filter_map(|tokens| {
        let bound = tokens.strip_prefix(&["after", "the", "value", "reaches"])?;
        let wraps = bound
            .windows(3)
            .position(|window| window == ["it", "wraps", "to"])?;
        let maximum = sequence_value(&bound[..wraps])?;
        let wraps_to = sequence_value(&bound[wraps + 3..])?;
        (wraps_to < maximum).then_some(PacketRuleKind::SequenceRollover { maximum, wraps_to })
    })
}

fn timing_rules(text: &str) -> Vec<PacketRuleKind> {
    let clauses = sentences(text)
        .filter(|tokens| !tokens.is_empty())
        .collect::<Vec<_>>();
    let mut found = Vec::new();
    for (index, tokens) in clauses.iter().enumerate() {
        if tokens.contains(&"client")
            && phrase(
                tokens,
                &["must", "wait", "for", "a", "response", "before", "sending"],
            )
        {
            found.push(PacketRuleKind::StopAndWait {});
        }
        if tokens.contains(&"client") && phrase(tokens, &["no", "response", "is", "received"]) {
            found.extend(tokens.windows(3).filter_map(|window| {
                match window {
                    ["within", value, "seconds" | "second"] => {
                        Some(PacketRuleKind::ResponseTimeout {
                            seconds: u16::try_from(unsigned_number(value)?)
                                .ok()
                                .filter(|value| *value > 0)?,
                        })
                    }
                    _ => None,
                }
            }));
        }
        let gap = tokens.windows(7).find_map(|window| match window {
            [
                "more",
                "than",
                value,
                "seconds" | "second",
                "elapsed",
                "between",
                "characters" | "octets",
            ] => u16::try_from(unsigned_number(value)?)
                .ok()
                .filter(|value| *value > 0),
            _ => None,
        });
        if let Some(seconds) = gap
            && let Some(reply) = clauses.get(index + 1)
            && reply.contains(&"server")
            && phrase(reply, &["should", "send"])
        {
            found.extend(reply.windows(3).filter_map(|window| match window {
                ["rsp" | "response" | "status", "code", value] => {
                    Some(PacketRuleKind::InterOctetTimeout {
                        seconds,
                        response_code: u8::try_from(unsigned_number(value)?).ok()?,
                        comparison: Some(TimeoutComparison::StrictlyGreater),
                    })
                }
                _ => None,
            }));
        }
    }
    found
}

fn payload_limit(text: &str) -> BTreeSet<u64> {
    text.split("\n\n")
        .filter(|paragraph| words(paragraph).any(|token| matches!(token, "data" | "payload")))
        .flat_map(sentences)
        .flat_map(|tokens| {
            tokens
                .windows(4)
                .filter_map(|window| match window {
                    ["maximum", "length", "is", value]
                    | ["payload", "limit", "is", value]
                    | ["at", "most", value, "bytes" | "octets"] => unsigned_number(value),
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn empty_terminator_policy(text: &str, policy: EmptyTerminator) -> bool {
    sentences(text).any(|tokens| {
        let empty = tokens.contains(&"empty") || tokens.windows(3).any(|window| {
            matches!(window, ["length", "is", value] if unsigned_number(value) == Some(0))
        });
        if !empty
            || !tokens
                .iter()
                .any(|token| matches!(*token, "null" | "terminator" | "terminating"))
        {
            return false;
        }
        match policy {
            EmptyTerminator::Omitted => {
                phrase(&tokens, &["is", "omitted"]) || phrase(&tokens, &["must", "be", "omitted"])
            }
            EmptyTerminator::Optional => {
                phrase(&tokens, &["may", "be", "included", "or", "omitted"])
                    || phrase(&tokens, &["terminator", "is", "optional"])
                    || phrase(&tokens, &["terminator", "may", "be", "omitted"])
            }
            EmptyTerminator::Required => {
                phrase(&tokens, &["terminator", "is", "required"])
                    || phrase(&tokens, &["terminator", "must", "be", "included"])
            }
        }
    })
}

fn integrity_clause(text: &str, width: u16, reference: &str) -> bool {
    if width == 0 || reference.is_empty() || !text.contains(reference) {
        return false;
    }
    let has_width = sentences(text).any(|tokens| {
        tokens.windows(2).any(|window| {
            matches!(window, [value, "bits" | "bit"] if unsigned_number(value) == Some(width.into()))
        }) && tokens.iter().any(|token| matches!(*token, "fcs" | "checksum" | "integrity"))
    });
    let has_coverage = sentences(text).any(|tokens| {
        let precedes = ["bytes", "octets"].iter().any(|unit| {
            phrase(&tokens, &["all", "preceding", unit])
                || phrase(&tokens, &["all", unit, "which", "precede"])
                || phrase(&tokens, &["all", unit, "before"])
        });
        precedes
            && tokens
                .iter()
                .any(|token| matches!(*token, "fcs" | "checksum" | "integrity"))
            && !tokens
                .iter()
                .any(|token| matches!(*token, "except" | "not" | "excluding"))
    });
    has_width && has_coverage
}

fn stream_mapping(text: &str, escape: u8, pair: &OctetSubstitution) -> bool {
    sentences(text).any(|tokens| {
        tokens.windows(4).any(|window| {
            matches!(window, [original, "becomes", prefix, escaped]
                if unsigned_number(original) == Some(pair.original.into())
                    && unsigned_number(prefix) == Some(escape.into())
                    && unsigned_number(escaped) == Some(pair.escaped.into()))
        })
    })
}

fn stream_prefix_policy(text: &str, optional: bool) -> bool {
    sentences(text).any(|tokens| {
        if optional {
            phrase(&tokens, &["optionally", "send", "an", "initial"])
                || phrase(&tokens, &["initial", "delimiter", "is", "optional"])
        } else {
            phrase(&tokens, &["initial", "delimiter", "is", "required"])
                || phrase(&tokens, &["must", "send", "an", "initial"])
        }
    })
}

fn complete_stream_rule(original: &str) -> Option<PacketRuleKind> {
    let text = original.to_ascii_lowercase();
    let title = text.lines().next()?;
    // The title explicitly selects the IETF byte-stream framing standard.
    // Parameters and application-packet placement still come from the source.
    if !(title.contains("rfc-1055") || title.contains("rfc 1055"))
        || !words(title).any(|word| word == "slip")
    {
        return None;
    }
    let send = text
        .split_once("to receive")
        .map_or(text.as_str(), |(send, _)| send);
    if send.contains("except") {
        return None;
    }
    let clauses = sentences(send).collect::<Vec<_>>();
    let constructs_before_escaping = clauses.iter().any(|tokens| {
        phrase(
            tokens,
            &["substitutions", "after", "constructing", "the", "message"],
        ) && tokens.contains(&"fcs")
            && tokens.contains(&"unaffected")
    });
    let excludes_delimiter = clauses.iter().any(|tokens| {
        phrase(tokens, &["does", "not", "count", "toward"])
            && tokens.contains(&"final")
            && tokens.contains(&"fcs")
            && tokens
                .iter()
                .any(|token| matches!(*token, "len" | "length"))
    });
    let untouched = clauses
        .iter()
        .any(|tokens| phrase(tokens, &["any", "other", "value", "is", "unchanged"]));
    if !constructs_before_escaping || !excludes_delimiter || !untouched {
        return None;
    }
    let mut delimiters = clauses.iter().filter_map(|tokens| match tokens.as_slice() {
        [
            "send",
            "the",
            "final",
            "end" | "delimiter",
            value,
            "byte",
            ..,
        ] => u8::try_from(unsigned_number(value)?).ok(),
        _ => None,
    });
    let delimiter = delimiters.next()?;
    let optional = stream_prefix_policy(send, true);
    if delimiters.next().is_some() || optional == stream_prefix_policy(send, false) {
        return None;
    }
    let mut pairs = BTreeMap::new();
    let mut prefixes = BTreeSet::new();
    for tokens in &clauses {
        if let [original, "becomes", prefix, escaped] = tokens.as_slice() {
            let original = u8::try_from(unsigned_number(original)?).ok()?;
            let prefix = u8::try_from(unsigned_number(prefix)?).ok()?;
            let escaped = u8::try_from(unsigned_number(escaped)?).ok()?;
            if pairs.insert(original, escaped).is_some() {
                return None;
            }
            prefixes.insert(prefix);
        }
    }
    let escape = *prefixes.first()?;
    if prefixes.len() != 1
        || escape == delimiter
        || !pairs.contains_key(&escape)
        || !pairs.contains_key(&delimiter)
        || pairs.values().collect::<BTreeSet<_>>().len() != pairs.len()
        || pairs.values().any(|value| *value == delimiter)
    {
        return None;
    }
    Some(PacketRuleKind::EscapedEnvelope {
        scheme: "RFC 1055".into(),
        delimiter,
        escape,
        substitutions: pairs
            .into_iter()
            .map(|(original, escaped)| OctetSubstitution { original, escaped })
            .collect(),
        initial_delimiter_optional: optional,
        placement: Some(EscapePlacement::WholePacketThenDelimiter),
    })
}

pub(super) fn complete_envelope(ir: &SemanticIr) -> Result<Option<&PacketRuleKind>, &'static str> {
    let Some(Fact::PacketRules { rules, .. }) = message_wire_rust::fact(ir, STREAM_RECORD) else {
        return Ok(None);
    };
    let mut envelopes = rules.iter().filter_map(|entry| {
        matches!(
            &entry.rule,
            PacketRuleKind::EscapedEnvelope {
                placement: Some(_),
                ..
            }
        )
        .then_some(&entry.rule)
    });
    let first = envelopes.next();
    if envelopes.any(|other| Some(other) != first) {
        return Err("Conflicting complete stream envelope rules");
    }
    Ok(first)
}

fn complete_envelope_receive(
    original: &str,
    delimiter: u8,
    escape: u8,
    substitutions: &[OctetSubstitution],
) -> bool {
    let text = original.to_ascii_lowercase();
    let Some((before, receive)) = text.split_once("to receive") else {
        return false;
    };
    if !sentences(before).any(|tokens| {
        phrase(
            &tokens,
            &[
                "receiver",
                "should",
                "silently",
                "ignore",
                "an",
                "end",
                "with",
                "no",
                "corresponding",
                "message",
            ],
        )
    }) {
        return false;
    }
    let expected: BTreeMap<_, _> = substitutions
        .iter()
        .map(|entry| (entry.escaped, entry.original))
        .collect();
    let mut decoded = BTreeMap::new();
    let mut has_boundary = false;
    for tokens in sentences(receive) {
        match tokens.as_slice() {
            [prefix, escaped, "becomes", original]
                if unsigned_number(prefix) == Some(escape.into()) =>
            {
                let pair = unsigned_number(escaped)
                    .zip(unsigned_number(original))
                    .and_then(|(e, o)| Some((u8::try_from(e).ok()?, u8::try_from(o).ok()?)));
                let Some((escaped, original)) = pair else {
                    return false;
                };
                if decoded
                    .insert(escaped, original)
                    .is_some_and(|previous| previous != original)
                {
                    return false;
                }
            }
            [
                "receive",
                "the",
                "final",
                "end" | "delimiter",
                literal,
                "byte",
                ..,
            ] if unsigned_number(literal) == Some(delimiter.into()) => {
                has_boundary = true;
            }
            _ => {}
        }
    }
    has_boundary && decoded == expected
}

pub(super) fn derive_envelope_receive(ir: &SemanticIr) -> Option<Record> {
    let PacketRuleKind::EscapedEnvelope {
        delimiter,
        escape,
        substitutions,
        ..
    } = complete_envelope(ir).ok()??
    else {
        return None;
    };
    let rule = ir.message_semantics.get(STREAM_RECORD)?;
    let evidence = ir
        .graph
        .nodes
        .iter()
        .filter_map(|node| {
            let NodeData::Evidence { quote, .. } = &node.data else {
                return None;
            };
            (rule.evidence.contains(&node.id)
                && complete_envelope_receive(quote, *delimiter, *escape, substitutions))
            .then(|| node.id.clone())
        })
        .collect::<BTreeSet<_>>();
    if evidence.is_empty() {
        return None;
    }
    Some(Record {
        evidence,
        requires: BTreeSet::from([STREAM_RECORD.into()]),
        finding: Finding::Structural {
            fact: Fact::StreamEnvelopeReceive {
                envelope: STREAM_RECORD.into(),
                empty_delimiter: EmptyDelimiterPolicy::Ignore,
            },
        },
    })
}

fn outgoing_capabilities(text: &str) -> impl Iterator<Item = &str> {
    text.split_terminator(['.', ';', '!', '?', '\n'])
        .filter_map(|sentence| {
            let folded = sentence.to_ascii_lowercase();
            let tokens: Vec<_> = words(&folded).collect();
            if !matches!(
                tokens.as_slice(),
                [
                    "this" | "the",
                    "command" | "request",
                    "is",
                    "only",
                    "used" | "sent",
                    ..
                ] | [
                    "this" | "the",
                    "command" | "request",
                    "may",
                    "only",
                    "be",
                    "used" | "sent",
                    ..
                ]
            ) {
                return None;
            }
            let (before, after) = folded.split_once(" with ")?;
            if after.contains(" with ") {
                return None;
            }
            let at = before.len() + " with ".len();
            let (article, capability) = sentence[at..].split_once(' ')?;
            if !matches!(article.to_ascii_lowercase().as_str(), "a" | "an" | "the") {
                return None;
            }
            let capability = capability.trim_matches(|c: char| c.is_whitespace() || c == '*');
            (!capability.is_empty()
                && capability
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == ' ' || c == '-')
                && !words(capability).any(|word| {
                    ["and", "or"]
                        .iter()
                        .any(|term| word.eq_ignore_ascii_case(term))
                }))
            .then_some(capability)
        })
}

fn unsupported_statuses(text: &str, capability: &str) -> Option<BTreeSet<u8>> {
    let folded = text.to_ascii_lowercase();
    let expected = capability.to_ascii_lowercase();
    let mut matching = folded.split_terminator(['.', '\n']).filter_map(|sentence| {
        let sentence = sentence.trim_matches(|c: char| c.is_whitespace() || c == '*');
        let after = sentence.strip_prefix("for devices without ")?;
        let (predicate, reply) = after.split_once(',')?;
        let (article, named) = predicate.split_once(' ')?;
        if !matches!(article, "a" | "an" | "the")
            || named != expected
            || !reply.ends_with("are acceptable responses")
        {
            return None;
        }
        let values = reply
            .split('(')
            .skip(1)
            .map(|part| {
                let (literal, _) = part.split_once(')')?;
                let digits = literal
                    .trim()
                    .strip_prefix("0x")?
                    .split_ascii_whitespace()
                    .collect::<String>();
                if !matches!(digits.len(), 1 | 2) {
                    return None;
                }
                u8::from_str_radix(&digits, 16).ok()
            })
            .collect::<Option<BTreeSet<_>>>()?;
        (!values.is_empty()).then_some(values)
    });
    let values = matching.next()?;
    matching.all(|other| other == values).then_some(values)
}

fn response_presence(text: &str, optional: bool) -> bool {
    let text = text.to_ascii_lowercase();
    let qualifier = if optional { "optional" } else { "required" };
    sentences(&text).any(|tokens| {
        ["data", "payload"]
            .iter()
            .any(|field| phrase(&tokens, &["response", field, "is", qualifier]))
    })
}

fn explicit_command_rules(text: &str, response_optional: Option<bool>) -> Vec<PacketRuleKind> {
    let mut rules = outgoing_capabilities(text)
        .filter_map(|capability| {
            Some(PacketRuleKind::DeviceCapability {
                capability: capability.into(),
                unsupported_response_codes: unsupported_statuses(text, capability)?,
            })
        })
        .collect::<Vec<_>>();
    if let Some(optional) = response_optional
        && response_presence(text, optional)
    {
        rules.push(PacketRuleKind::ResponsePayload { optional });
    }
    rules
}

pub(super) fn request_capability(record: &Record) -> Result<Option<&str>, &'static str> {
    let Some(Fact::PacketRules { rules, .. }) = record.finding.supported_fact() else {
        return Ok(None);
    };
    let mut capabilities = rules.iter().filter_map(|entry| match &entry.rule {
        PacketRuleKind::RequestApplicability { capability } => Some(capability.as_str()),
        _ => None,
    });
    let first = capabilities.next();
    if capabilities.any(|other| Some(other) != first) {
        return Err("Conflicting outgoing capability clauses");
    }
    Ok(first)
}

impl<'a> Offer<'a> {
    pub(super) fn new(ir: &'a SemanticIr, source: &'a str, target: &str) -> Option<Self> {
        let sections: Vec<_> = ir
            .graph
            .nodes
            .iter()
            .filter_map(|node| match &node.data {
                NodeData::Section { span, .. } => Some(span),
                _ => None,
            })
            .collect();

        if matches!(target, SHARED | STREAM_TARGET | TRANSACTION_TARGET) {
            let header_record = ir.message_semantics.get(message_packet_header::RECORD)?;
            let Some(Fact::PacketHeader { table, .. }) = header_record.finding.supported_fact()
            else {
                return None;
            };
            let NodeData::Table {
                span: header_span, ..
            } = &ir.graph.nodes.iter().find(|node| &node.id == table)?.data
            else {
                return None;
            };
            let mut candidates: Vec<_> = sections
                .iter()
                .filter_map(|section| section_prefix(source, section))
                .filter(|section| section.start >= header_span.start.saturating_sub(3000))
                .collect();
            candidates.sort_by_key(|section| section.start);
            candidates.truncate(45);
            let mut excerpts = BTreeMap::new();
            let shared_topics = [
                Topic::Payload,
                Topic::Integrity,
                Topic::Stream,
                Topic::Datagram,
                Topic::Sequence,
                Topic::Timing,
            ];
            let topics: &[Topic] = match target {
                STREAM_TARGET => &[Topic::StreamContract],
                TRANSACTION_TARGET => &[Topic::TransactionSequence, Topic::TransactionTiming],
                _ => shared_topics.as_slice(),
            };
            for &topic in topics {
                let mut ranked: Vec<_> = candidates
                    .iter()
                    .filter_map(|span| {
                        let text = source[span.clone()].to_ascii_lowercase();
                        let score = topic
                            .terms()
                            .iter()
                            .filter(|term| text.contains(**term))
                            .count();
                        (score >= 3).then_some((
                            std::cmp::Reverse(score),
                            span.start.abs_diff(header_span.start),
                            span,
                        ))
                    })
                    .collect();
                ranked.sort_unstable_by_key(|(score, distance, span)| {
                    (*score, *distance, span.start)
                });
                let mut spans: Vec<_> = ranked
                    .into_iter()
                    .take(3)
                    .map(|(_, _, span)| span.clone())
                    .collect();
                if topic == Topic::Payload
                    && let Some(prefix) = sections
                        .iter()
                        .copied()
                        .filter(|section| {
                            section.start <= header_span.start && section.end >= header_span.end
                        })
                        .min_by_key(|section| section.len())
                        .and_then(|section| section_prefix(source, section))
                    && !spans.contains(&prefix)
                {
                    spans.push(prefix);
                }
                if !spans.is_empty() {
                    excerpts.insert(topic, spans);
                }
            }
            return (!excerpts.is_empty()).then_some(Self {
                source,
                subject: message_packet_header::RECORD.into(),
                requires: BTreeSet::from([message_packet_header::RECORD.into()]),
                response_optional: None,
                excerpts,
            });
        }

        let request_only = target.starts_with(REQUEST_PREFIX);
        let entity = target
            .strip_prefix(TARGET_PREFIX)
            .or_else(|| target.strip_prefix(REQUEST_PREFIX))
            .or_else(|| {
                target
                    .strip_prefix("wire:packet:transaction:")
                    .filter(|id| id.starts_with("entity:"))
            })?;
        let subject = message_formalization::subject(entity);
        let outgoing = format!("{subject}:payload_contract");
        let response = message_formalization::subject_for(entity, PayloadDirection::Response);
        let response_contract = format!("{response}:payload_contract");
        let outgoing_record = ir.message_semantics.get(&outgoing)?;
        let response_record = (!request_only)
            .then(|| ir.message_semantics.get(&response_contract))
            .flatten();
        let response_optional = response_record.and_then(|record| {
            let Fact::PayloadContract { cardinality, .. } = record.finding.supported_fact()? else {
                return None;
            };
            match ir
                .message_semantics
                .get(cardinality)?
                .finding
                .supported_fact()?
            {
                Fact::Cardinality {
                    minimum, maximum, ..
                } if *maximum > 0 => Some(*minimum == 0),
                _ => None,
            }
        });
        let evidence: BTreeSet<_> = outgoing_record
            .evidence
            .iter()
            .chain(response_record.into_iter().flat_map(|r| r.evidence.iter()))
            .collect();
        let mut spans: Vec<_> = ir
            .graph
            .nodes
            .iter()
            .filter_map(|node| match &node.data {
                NodeData::Evidence { span, .. } if evidence.contains(&node.id) => sections
                    .iter()
                    .copied()
                    .filter(|section| section.start <= span.start && section.end >= span.end)
                    .min_by_key(|s| s.len())
                    .and_then(|section| section_prefix(source, section)),
                _ => None,
            })
            .collect();
        spans.sort_by_key(|span| (span.start, span.end));
        spans.dedup();
        let detailed: Vec<_> = spans
            .iter()
            .filter(|span| {
                let text = source[(*span).clone()].to_ascii_lowercase();
                text.contains("response") && text.contains("optional")
            })
            .cloned()
            .collect();
        if !request_only && detailed.len() == 1 {
            spans = detailed;
        }
        let mut requires = BTreeSet::from([subject.clone(), outgoing]);
        if response_optional.is_some() {
            requires.insert(response_contract);
        }
        (!spans.is_empty() && spans.len() <= 5).then_some(Self {
            source,
            subject,
            requires,
            response_optional,
            excerpts: BTreeMap::from([(
                if request_only {
                    Topic::OutgoingUse
                } else {
                    Topic::Command
                },
                spans,
            )]),
        })
    }

    fn context(&self, spans: &[Range<usize>]) -> serde_json::Value {
        serde_json::json!({"subject": self.subject, "excerpts": spans.iter().enumerate().map(|(i, span)| {
            serde_json::json!({"n":i+1, "original": &self.source[span.clone()]})
        }).collect::<Vec<_>>()})
    }

    pub(super) fn fingerprint(&self) -> String {
        let contexts: Vec<_> = self
            .excerpts
            .iter()
            .map(|(topic, spans)| (topic.prompt(), self.context(spans)))
            .collect();
        extraction_fingerprint(&serde_json::json!(contexts).to_string(), &[AUDIT])
    }

    pub(super) fn requirements(&self) -> BTreeSet<String> {
        self.requires.clone()
    }

    fn source_supports(&self, topic: Topic, spans: &[Range<usize>], rule: &PacketRule) -> bool {
        if !topic.accepts(&rule.rule) || rule.evidence.is_empty() {
            return false;
        }
        let cited: Vec<_> = spans
            .iter()
            .filter(|span| rule.evidence.contains(&evidence_id(span)))
            .map(|span| &self.source[span.clone()])
            .collect();
        if cited.len() != rule.evidence.len() {
            return false;
        }
        let folded = cited
            .iter()
            .map(|excerpt| excerpt.to_ascii_lowercase())
            .collect::<Vec<_>>();
        let text = |value: &str| {
            !value.trim().is_empty()
                && folded
                    .iter()
                    .any(|excerpt| excerpt.contains(&value.to_ascii_lowercase()))
        };
        let digits: BTreeSet<_> = cited
            .iter()
            .flat_map(|excerpt| words(excerpt))
            .filter_map(unsigned_number)
            .collect();
        let number = |value: u64| digits.contains(&value);
        match &rule.rule {
            PacketRuleKind::PayloadLimit { maximum_bytes } => {
                *maximum_bytes > 0
                    && folded
                        .iter()
                        .flat_map(|fragment| payload_limit(fragment))
                        .collect::<BTreeSet<_>>()
                        == BTreeSet::from([u64::from(*maximum_bytes)])
            }
            PacketRuleKind::Integrity {
                width_bits,
                algorithm_reference,
                ..
            } => folded.iter().any(|fragment| {
                integrity_clause(
                    fragment,
                    *width_bits,
                    &algorithm_reference.trim().to_ascii_lowercase(),
                )
            }),
            PacketRuleKind::EscapedEnvelope {
                scheme,
                delimiter,
                escape,
                substitutions,
                initial_delimiter_optional,
                placement,
            } => {
                if placement.is_some() {
                    return cited.iter().any(|original| {
                        complete_stream_rule(original).as_ref() == Some(&rule.rule)
                    });
                }
                text(scheme)
                    && delimiter != escape
                    && number((*delimiter).into())
                    && number((*escape).into())
                    && substitutions
                        .iter()
                        .any(|entry| &entry.original == delimiter)
                    && substitutions.iter().any(|entry| &entry.original == escape)
                    && substitutions
                        .iter()
                        .map(|entry| entry.original)
                        .collect::<BTreeSet<_>>()
                        .len()
                        == substitutions.len()
                    && substitutions
                        .iter()
                        .map(|entry| entry.escaped)
                        .collect::<BTreeSet<_>>()
                        .len()
                        == substitutions.len()
                    && substitutions.iter().all(|entry| {
                        folded
                            .iter()
                            .any(|fragment| stream_mapping(fragment, *escape, entry))
                    })
                    && folded
                        .iter()
                        .any(|fragment| stream_prefix_policy(fragment, *initial_delimiter_optional))
            }
            PacketRuleKind::SingleMessageDatagram { transport } => text(transport),
            PacketRuleKind::Sequence {
                initial, increment, echo_in_response, echo_modality,
            } => folded.iter().any(|fragment| {
                matches!(sequence_rule(fragment), Some(PacketRuleKind::Sequence {
                    initial: first, increment: step, echo_in_response: echo, echo_modality: modality,
                }) if first == *initial && step == *increment && echo == *echo_in_response
                    && (echo_modality.is_none() || echo_modality == &modality))
            }),
            PacketRuleKind::SequenceRollover { .. } => folded.iter().any(|fragment| {
                rollover_rules(fragment).any(|candidate| candidate == rule.rule)
            }),
            PacketRuleKind::ResponseTimeout { seconds } => {
                folded.iter().any(|fragment| timing_rules(fragment).contains(&PacketRuleKind::ResponseTimeout { seconds: *seconds }))
            }
            PacketRuleKind::InterOctetTimeout {
                seconds,
                response_code,
                comparison,
            } => folded.iter().flat_map(|fragment| timing_rules(fragment)).any(|candidate| {
                matches!(candidate, PacketRuleKind::InterOctetTimeout { seconds: gap, response_code: code, comparison: relation }
                    if gap == *seconds && code == *response_code && (comparison.is_none() || comparison == &relation))
            }),
            PacketRuleKind::DeviceCapability {
                capability,
                unsupported_response_codes,
            } => {
                cited.iter().any(|fragment| {
                    outgoing_capabilities(fragment).any(|literal| literal == capability)
                        && unsupported_statuses(fragment, capability).as_ref() == Some(unsupported_response_codes)
                })
            }
            PacketRuleKind::RequestApplicability { capability } => cited
                .iter()
                .flat_map(|fragment| outgoing_capabilities(fragment))
                .any(|literal| literal == capability),
            PacketRuleKind::ResponsePayload { optional } => {
                self.response_optional == Some(*optional)
                    && cited.iter().any(|fragment| response_presence(fragment, *optional))
            }
            PacketRuleKind::EmptyTerminator { policy } => folded
                .iter()
                .any(|fragment| empty_terminator_policy(fragment, *policy)),
            PacketRuleKind::StopAndWait {} => folded.iter().any(|fragment| timing_rules(fragment).contains(&PacketRuleKind::StopAndWait {})),
        }
    }

    fn record(&self, rules: Vec<PacketRule>) -> Option<Record> {
        if rules.is_empty()
            || rules.iter().enumerate().any(|(index, rule)| {
                rules[..index].contains(rule)
                    || !self
                        .excerpts
                        .iter()
                        .any(|(&topic, spans)| self.source_supports(topic, spans, rule))
            })
        {
            return None;
        }
        Some(Record {
            evidence: rules
                .iter()
                .flat_map(|entry| entry.evidence.iter().cloned())
                .collect(),
            requires: self.requires.clone(),
            finding: Finding::ModelSupported {
                fact: Fact::PacketRules {
                    subject: self.subject.clone(),
                    rules,
                },
            },
        })
    }

    pub(super) fn supports_record(&self, record: &Record) -> bool {
        let Some(fact @ Fact::PacketRules { rules, .. }) = record.finding.supported_fact() else {
            return false;
        };
        self.record(rules.clone()).is_some_and(|expected| {
            expected.requires == record.requires
                && expected.evidence == record.evidence
                && expected.finding.supported_fact() == Some(fact)
        })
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
            .ok_or("Invalid checkpointed packet rules")?;
        let mut witnesses = BTreeMap::new();
        for span in self.excerpts.values().flatten() {
            let id = evidence_id(span);
            if record.evidence.contains(&id) {
                witnesses.insert(
                    id.clone(),
                    Node {
                        id,
                        data: NodeData::Evidence {
                            span: span.clone(),
                            quote: self.source[span.clone()].into(),
                        },
                    },
                );
            }
        }
        Ok(witnesses.into_values().collect())
    }

    pub(super) fn interpret(
        &self,
        target: &str,
        llm: &LlmCall<'_>,
        issues: &mut Vec<String>,
    ) -> Result<FormalizationReview, LlmCallResult> {
        let ask = |prompt: &str, data: &str| match llm.run_semantic_text_step(
            prompt,
            data,
            llm.max_tokens().min(700),
            prompt == AUDIT,
        ) {
            Err(LlmCallResult::BlankTextCompletion) => Ok(String::new()),
            reply => reply,
        };
        let mut review = FormalizationReview {
            position_reviews: Vec::new(),
            fingerprint: self.fingerprint(),
            records: BTreeMap::new(),
        };
        let mut admitted = Vec::new();
        for (&topic, spans) in &self.excerpts {
            if topic == Topic::Command {
                let exact = spans
                    .iter()
                    .flat_map(|span| {
                        explicit_command_rules(&self.source[span.clone()], self.response_optional)
                            .into_iter()
                            .map(|rule| PacketRule {
                                rule,
                                evidence: BTreeSet::from([evidence_id(span)]),
                            })
                    })
                    .collect::<Vec<_>>();
                if exact
                    .iter()
                    .any(|entry| matches!(entry.rule, PacketRuleKind::DeviceCapability { .. }))
                    && exact
                        .iter()
                        .any(|entry| matches!(entry.rule, PacketRuleKind::ResponsePayload { .. }))
                {
                    admitted.extend(exact);
                    continue;
                }
            }
            if matches!(topic, Topic::TransactionSequence | Topic::TransactionTiming) {
                for span in spans {
                    let text = self.source[span.clone()].to_ascii_lowercase();
                    let facts = if topic == Topic::TransactionSequence {
                        sequence_rule(&text)
                            .into_iter()
                            .chain(rollover_rules(&text))
                            .collect()
                    } else {
                        timing_rules(&text)
                    };
                    admitted.extend(facts.into_iter().map(|rule| PacketRule {
                        rule,
                        evidence: BTreeSet::from([evidence_id(span)]),
                    }));
                }
                continue;
            }
            if topic == Topic::StreamContract {
                admitted.extend(spans.iter().filter_map(|span| {
                    Some(PacketRule {
                        rule: complete_stream_rule(&self.source[span.clone()])?,
                        evidence: BTreeSet::from([evidence_id(span)]),
                    })
                }));
                continue;
            }
            if topic == Topic::OutgoingUse {
                admitted.extend(spans.iter().flat_map(|span| {
                    outgoing_capabilities(&self.source[span.clone()]).map(|capability| PacketRule {
                        rule: PacketRuleKind::RequestApplicability {
                            capability: capability.into(),
                        },
                        evidence: BTreeSet::from([evidence_id(span)]),
                    })
                }));
                continue;
            }
            let prompt = format!(
                "{} Return a JSON array of {{\"rule\":{{...}},\"evidence\":[1]}} using the actual excerpt numbers. Return [] when unsupported.",
                topic.prompt()
            );
            let response = ask(&prompt, &self.context(spans).to_string())?;
            let proposals = match parse_stage_response::<Reply>(&response) {
                Ok(Reply::Many(proposals)) => proposals,
                Ok(Reply::One(proposal)) => vec![proposal],
                Ok(Reply::Bare(rule)) if spans.len() == 1 => vec![Proposal {
                    rule,
                    evidence: vec![1],
                }],
                Ok(Reply::Bare(_)) => {
                    issues.push(format!("packet_rule/{topic:?}/invalid_evidence_reference"));
                    continue;
                }
                Err(reason) => {
                    issues.push(format!("packet_rule/{topic:?}/{reason}"));
                    continue;
                }
            };
            if proposals.is_empty() {
                issues.push(format!(
                    "packet_rule/{topic:?}/insufficient_source_evidence"
                ));
                continue;
            }
            let mut candidates = Vec::new();
            let mut batch = Vec::new();
            for (index, proposal) in proposals.into_iter().take(10).enumerate() {
                let Some(evidence) = proposal
                    .evidence
                    .into_iter()
                    .map(|i| i.checked_sub(1).and_then(|i| spans.get(i)).map(evidence_id))
                    .collect::<Option<BTreeSet<_>>>()
                else {
                    issues.push(format!(
                        "packet_rule/{topic:?}/{}/invalid_evidence_reference",
                        index + 1
                    ));
                    continue;
                };
                let rule = PacketRule {
                    rule: proposal.rule,
                    evidence,
                };
                if rule.evidence.is_empty() {
                    issues.push(format!(
                        "packet_rule/{topic:?}/{}/invalid_evidence_reference",
                        index + 1
                    ));
                } else if !self.source_supports(topic, spans, &rule) {
                    issues.push(format!(
                        "packet_rule/{topic:?}/{}/unsupported_interpretation",
                        index + 1
                    ));
                } else if !candidates.contains(&rule) {
                    batch.push(serde_json::json!({"i":candidates.len()+1, "rule":rule.rule,
                        "original":spans.iter().filter(|span| rule.evidence.contains(&evidence_id(span)))
                         .map(|span| &self.source[span.clone()]).collect::<Vec<_>>()}));
                    candidates.push(rule);
                }
            }
            if !candidates.is_empty() {
                let response = ask(AUDIT, &serde_json::json!(batch).to_string())?;
                match parse_stage_response::<BTreeSet<usize>>(&response) {
                    Ok(indices) if indices.iter().all(|i| (1..=candidates.len()).contains(i)) => {
                        for (index, rule) in candidates.into_iter().enumerate() {
                            if indices.contains(&(index + 1)) {
                                admitted.push(rule);
                            } else {
                                issues.push(format!(
                                    "packet_rule_review/{topic:?}/{}/semantic_review_rejection",
                                    index + 1
                                ));
                            }
                        }
                    }
                    Ok(_) => issues.push(format!(
                        "packet_rule_review/{topic:?}/invalid_evidence_reference"
                    )),
                    Err(reason) => issues.push(format!("packet_rule_review/{topic:?}/{reason}")),
                }
            }
        }
        if let Some(record) = self.record(admitted) {
            review.records.insert(record_id(target), record);
        }
        Ok(review)
    }
}

#[cfg(test)]
#[path = "../../../../tests/workflows/message_packet_rules_test.rs"]
mod tests;
