// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Exercise public codec APIs against wire cases derived from validated contracts.

use super::super::message_rust_crate::ContractTests;
use super::*;
#[path = "message_condition_verification.rs"]
mod conditions;
use std::fmt::Write as _;
#[cfg(test)]
use std::fs;
#[cfg(test)]
use std::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(in super::super) enum CodecVerification {
    Verified,
    CasesUnavailable,
    CollectionConflict,
    ScopeUnsupported,
    CompilerUnavailable,
    CompilationFailed,
    ExecutionUnavailable,
    BehaviorFailed,
}

#[derive(Clone, Debug)]
pub(in super::super) struct FrameExample<'a> {
    body: &'a str,
    span: Range<usize>,
    expectation: ExampleExpectation,
}

#[derive(Clone, Copy, Debug)]
enum ExampleExpectation {
    Accepted,
    Canonical,
    RejectedByReceiver,
}

/// Require an explicit acceptance, canonicality or receive rejection claim.
/// The source layout and exact selectors bind examples to their codecs.
pub(in super::super) fn frame_examples<'a>(
    graph: &SemanticGraph,
    source: &'a str,
) -> Vec<FrameExample<'a>> {
    let sections = graph
        .nodes
        .iter()
        .filter_map(|node| match &node.data {
            NodeData::Section { span, .. } => Some(span),
            _ => None,
        })
        .collect::<Vec<_>>();
    let mut examples = Vec::new();
    for span in graph.nodes.iter().filter_map(|node| match &node.data {
        NodeData::Block {
            block_kind: StructuralBlock::FencedCode,
            span,
        } => Some(span),
        _ => None,
    }) {
        let Some(section) = sections
            .iter()
            .copied()
            .filter(|section| section.start <= span.start && span.end <= section.end)
            .min_by_key(|section| section.len())
        else {
            continue;
        };
        let Some(heading) = source[section.clone()].lines().next() else {
            continue;
        };
        let title = heading.trim_start_matches('#').trim();
        let expectation = if title.eq_ignore_ascii_case("canonical wire frame examples") {
            ExampleExpectation::Canonical
        } else if title.eq_ignore_ascii_case("valid wire frame examples") {
            ExampleExpectation::Accepted
        } else if title.eq_ignore_ascii_case("wire frame bodies rejected by the receiver") {
            ExampleExpectation::RejectedByReceiver
        } else {
            continue;
        };
        let fenced = crate::utils::stringutils::iter_fenced_blocks(&source[span.clone()]);
        for code in fenced
            .into_iter()
            .filter(|code| matches!(code.lang, None | Some("text" | "txt")))
        {
            let start = code.content.as_ptr().addr() - source.as_ptr().addr();
            let mut end = start;
            for line in code.content.split_inclusive('\n') {
                let from = end;
                end += line.len();
                let body = line.trim_end_matches(['\r', '\n']);
                if !body.is_empty() && body.len() <= 2048 && body.is_ascii() {
                    examples.push(FrameExample {
                        body,
                        span: from..from + body.len(),
                        expectation,
                    });
                }
            }
        }
    }
    examples.sort_by_key(|example| example.span.start);
    examples
}

fn example_assertions(
    ir: &SemanticIr,
    entity: &str,
    examples: &[FrameExample<'_>],
) -> Vec<(Range<usize>, String)> {
    let key =
        super::message_wire::record_id(&format!("{}{entity}", super::message_wire::CODEC_PREFIX));
    let Some(Fact::TextWireUse {
        syntax, selector, ..
    }) = fact(ir, &key)
    else {
        return Vec::new();
    };
    let Some(frame) = frame(ir, syntax, selector) else {
        return Vec::new();
    };
    let Some(ending) = frame
        .delimiters
        .iter()
        .min_by_key(|token| (token.len(), *token))
    else {
        return Vec::new();
    };
    examples.iter().filter(|example| {
        example.body.strip_prefix(selector).is_some_and(|tail| {
            tail.is_empty() || frame.field_separators.iter().map(String::as_str).chain(frame.comment_prefix)
                .any(|separator| tail.starts_with(separator))
        })
    }).take(24).map(|example| {
        let wire = format!("{}{ending}", example.body);
        let assertion = match example.expectation {
            ExampleExpectation::Canonical => format!("assert_eq!(Message::parse({wire:?}.as_bytes()).unwrap().canonical_wire().as_deref(), Some({wire:?}));"),
            ExampleExpectation::Accepted => format!("assert!(Message::parse({wire:?}.as_bytes()).is_ok());"),
            ExampleExpectation::RejectedByReceiver => format!("assert!(Message::parse({wire:?}.as_bytes()).is_err());"),
        };
        (example.span.clone(), assertion)
    }).collect()
}

#[cfg(test)]
pub(in super::super) fn verify_codec(
    ir: &SemanticIr,
    entity: &str,
    scope: &str,
    rust: &str,
) -> CodecVerification {
    verify_codec_with_examples(ir, entity, scope, rust, &[]).0
}

#[cfg(test)]
pub(in super::super) fn verify_codec_with_examples(
    ir: &SemanticIr,
    entity: &str,
    scope: &str,
    rust: &str,
    examples: &[FrameExample<'_>],
) -> (CodecVerification, Vec<Range<usize>>) {
    let (assertions, witnesses, supported) = codec_cases(ir, entity, scope, examples);
    let status = if supported {
        execute_assertions(
            assertions.as_ref().map(|cases| cases.assertions.as_str()),
            rust,
        )
    } else {
        CodecVerification::ScopeUnsupported
    };
    (status, witnesses)
}

pub(in super::super) fn codec_cases(
    ir: &SemanticIr,
    entity: &str,
    scope: &str,
    examples: &[FrameExample<'_>],
) -> (Option<ContractTests>, Vec<Range<usize>>, bool) {
    let mut assertions = match scope {
        "text_empty_frame_encoder" => outbound_empty_frame(ir, entity).map(|wire| {
            let check = format!(
                "let message = Message;\nassert_eq!(message.encode(), {wire:?}.as_bytes());"
            );
            ContractTests {
                assertions: format!("{check}\nassert_eq!(encode(), {wire:?}.as_bytes());"),
                usage: Some(check),
                ..Default::default()
            }
        }),
        "text_frame_encoder" | "text_frame_codec" => {
            frame_assertions(ir, entity, scope == "text_frame_codec")
        }
        "escaped_stream_envelope" | "escaped_stream_frame_codec" => {
            stream_assertions(ir, scope == "escaped_stream_frame_codec")
        }
        "wire" => wire_assertions(ir, entity),
        _ => return (None, Vec::new(), false),
    };
    let mut witnesses = Vec::new();
    if scope == "text_frame_codec"
        && let Some(harness) = &mut assertions
    {
        for (span, assertion) in example_assertions(ir, entity, examples) {
            writeln!(harness.assertions, "{assertion}").unwrap();
            witnesses.push(span);
        }
    }
    (assertions, witnesses, true)
}

#[cfg(test)]
pub(in super::super) fn verify_packet(
    ir: &SemanticIr,
    entity: &str,
    scope: &str,
    policy: Option<&RequestStatusPolicy>,
    rust: &str,
) -> CodecVerification {
    let assertions =
        super::super::message_packet_verification::assertions(ir, entity, scope, policy, &[]);
    execute_assertions(
        assertions.as_ref().map(|cases| cases.assertions.as_str()),
        rust,
    )
}

#[cfg(test)]
pub(in super::super) fn execute_assertions(
    assertions: Option<&str>,
    rust: &str,
) -> CodecVerification {
    use CodecVerification::*;
    let Some(assertions) = assertions else {
        return CasesUnavailable;
    };

    // The test harness is ephemeral and does not participate in fingerprints or checkpoints.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let scratch = std::env::temp_dir().join(format!(
        "aiagents-codec-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
    ));
    if fs::create_dir(&scratch).is_err() {
        return ExecutionUnavailable;
    }
    let result = (|| {
        let harness = format!(
            "#[path = \"artifact.rs\"]\npub mod artifact;\nuse artifact::*;\nfn main() {{\n{assertions}\n}}\n"
        );
        if fs::write(scratch.join("artifact.rs"), rust)
            .and_then(|()| fs::write(scratch.join("check.rs"), harness))
            .is_err()
        {
            return ExecutionUnavailable;
        }
        let Ok(compilation) = Command::new("rustc")
            .current_dir(&scratch)
            .args(["--edition=2024", "check.rs", "-o", "check"])
            .output()
        else {
            return CompilerUnavailable;
        };
        if !compilation.status.success() {
            return CompilationFailed;
        }
        match Command::new(scratch.join("check")).output() {
            Ok(run) if run.status.success() => Verified,
            Ok(_) => BehaviorFailed,
            Err(_) => ExecutionUnavailable,
        }
    })();
    let _ = fs::remove_dir_all(scratch);
    result
}

fn wire_assertions(ir: &SemanticIr, entity: &str) -> Option<ContractTests> {
    let wire = message_wire::record_id(&format!("wire:{entity}"));
    let Fact::TextWireMessage {
        selector, syntax, ..
    } = fact(ir, &wire)?
    else {
        return None;
    };
    let frame = frame(ir, syntax, selector)?;
    let ending = frame
        .delimiters
        .iter()
        .min_by_key(|token| (token.len(), *token))?;
    let separator = frame
        .field_separators
        .iter()
        .find(|token| *token == " ")
        .or_else(|| frame.field_separators.first())?;
    let canonical = format!("{selector}{separator}1{ending}");
    let complete = if frame.short == Some(ShortMessage::ContinueWithoutValue) {
        "Message::try_from(decoded).unwrap()"
    } else {
        "decoded"
    };
    let assertions = format!(
        "let built = Message::new(Integer::from(1)).unwrap(); \
         assert_eq!(built.canonical_wire().as_deref(), Some({canonical:?})); \
         let decoded = Message::parse({canonical:?}.as_bytes()).unwrap(); assert_eq!({complete}, built); \
         assert!(Message::parse(&[0xff]).is_err());"
    );
    Some(ContractTests {
        assertions,
        usage: Some(format!(
            "let message = Message::new(Integer::from(1)).unwrap();\nassert_eq!(message.encode(), {canonical:?});"
        )),
        ..Default::default()
    })
}

pub(in super::super) fn reference_envelope(
    delimiter: u8,
    escape: u8,
    substitutions: &[crate::workflows::message_semantics::OctetSubstitution],
    packet: &[u8],
) -> Vec<u8> {
    let replacements: BTreeMap<_, _> = substitutions
        .iter()
        .map(|pair| (pair.original, [escape, pair.escaped]))
        .collect();
    let mut frame = vec![delimiter];
    for byte in packet {
        match replacements.get(byte) {
            Some(pair) => frame.extend_from_slice(pair),
            None => frame.push(*byte),
        }
    }
    frame.push(delimiter);
    frame
}

fn stream_assertions(ir: &SemanticIr, receive: bool) -> Option<ContractTests> {
    use crate::workflows::message_semantics::PacketRuleKind;
    let PacketRuleKind::EscapedEnvelope {
        delimiter,
        escape,
        substitutions,
        initial_delimiter_optional,
        ..
    } = message_packet_rules::complete_envelope(ir).ok()??
    else {
        return None;
    };
    // Exercise every possible octet, including adjacent substitutions.
    let bytes: Vec<_> = (u8::MIN..=u8::MAX).collect();
    let framed = reference_envelope(*delimiter, *escape, substitutions, &bytes);
    let mut assertions = format!(
        "let plain: Vec<u8> = {bytes:?}.into(); let framed: Vec<u8> = {framed:?}.into();\nassert_eq!(wrap(&plain, true).unwrap(), framed);"
    );
    if *initial_delimiter_optional {
        assertions.push_str("assert_eq!(wrap(&plain, false).unwrap(), framed[1..]);\n");
    } else {
        assertions.push_str("assert!(wrap(&plain, false).is_err());\n");
    }
    if receive {
        message_packet_rules::derive_envelope_receive(ir)?;
        writeln!(
            assertions,
            "assert_eq!(decode_frame(&framed, plain.len()).unwrap().as_deref(), Some(plain.as_slice()));\n\
             assert!(decode_frame(&framed, plain.len() - 1).is_err());\n\
             assert!(decode_frame(&framed[..framed.len() - 1], plain.len()).is_err());\n\
             assert!(decode_frame(&[{escape}, {delimiter}], plain.len()).is_err());\n\
             assert_eq!(decode_frame(&[{delimiter}, {delimiter}], plain.len()).unwrap(), None);\n\
             assert!(decode_frame(&[framed.as_slice(), framed.as_slice()].concat(), plain.len() * 2).is_err());"
        ).unwrap();
        if *initial_delimiter_optional {
            assertions.push_str("assert_eq!(decode_frame(&framed[1..], plain.len()).unwrap().as_deref(), Some(plain.as_slice()));\n");
        }
    }
    let wire = reference_envelope(*delimiter, *escape, substitutions, &[*delimiter]);
    let usage =
        format!("let framed = wrap(&[{delimiter}], true).unwrap();\nassert_eq!(framed, {wire:?});");
    Some(ContractTests {
        assertions,
        usage: Some(usage),
        ..Default::default()
    })
}

fn frame_assertions(ir: &SemanticIr, entity: &str, receive: bool) -> Option<ContractTests> {
    let key = message_wire::record_id(&format!("{}{entity}", message_wire::CODEC_PREFIX));
    let Fact::TextWireUse {
        syntax, selector, ..
    } = fact(ir, &key)?
    else {
        return None;
    };
    let frame = if receive {
        frame(ir, syntax, selector)?
    } else {
        outbound_frame(ir, syntax, selector)?
    };
    let subject = message_formalization::subject(entity);
    let payload = text_payload(ir, &subject)?;
    if let TextPayload::Alternatives(layouts) = &payload {
        let ending = frame
            .delimiters
            .iter()
            .min_by_key(|token| (token.len(), *token))?;
        let separator = frame
            .field_separators
            .iter()
            .find(|token| *token == " ")
            .or_else(|| frame.field_separators.first())?;
        return variant_assertions(
            layouts,
            ir,
            entity,
            &frame,
            fraction_separator(ir, syntax).map(char::from),
            separator,
            ending,
        );
    }
    let layout = structured::Layout::from_contract(ir, &format!("{subject}:payload_contract"))?;
    let member_names = layout.member_names();
    let fraction = fraction_separator(ir, syntax).map(char::from);
    let signed = frame.integer == IntegerSyntax::SignedDecimal;
    // Canonical output uses the shortest supported ending and prefers a space.
    let ending = frame
        .delimiters
        .iter()
        .min_by_key(|token| (token.len(), *token))?;
    let separator = if frame.field_separators.iter().any(|token| token == " ") {
        " "
    } else {
        frame.field_separators.first()?.as_str()
    };
    let mut assertions = String::new();
    let complete = if frame.short == Some(ShortMessage::ContinueWithoutValue)
        && layout
            .fields
            .iter()
            .any(|field| matches!(field.presence, Presence::Required {}))
    {
        "Message::try_from(decoded).unwrap()"
    } else {
        "decoded"
    };
    let mut accept = |constructor: String, raw: &[String], fields: &[String]| {
        let wire = frame_string(selector, fields, separator, ending);
        writeln!(
            assertions,
            "{{ let built = ({constructor}).unwrap(); assert_eq!(built.canonical_wire().as_deref(), Some({wire:?}));"
        )
        .unwrap();
        if receive {
            writeln!(
                assertions,
                "let decoded = Message::parse({wire:?}.as_bytes()).unwrap(); assert_eq!({complete}, built);"
            )
            .unwrap();
            for delimiter in frame.delimiters {
                for separator in frame.field_separators {
                    let spacing = separator.repeat(2);
                    let suffix = format!("{separator}{delimiter}");
                    let input = frame_string(selector, raw, &spacing, &suffix);
                    writeln!(
                        assertions,
                        "let decoded = Message::parse({input:?}.as_bytes()).unwrap(); assert_eq!(decoded.canonical_wire().as_deref(), Some({wire:?})); assert_eq!({complete}, built);"
                    )
                    .unwrap();
                }
            }
        }
        assertions.push_str("}\n");
    };
    let mandatory;
    let full;
    let canonical_full;

    let structured = matches!(&payload, TextPayload::Structured(_));
    match payload {
        TextPayload::Positional(fields) => {
            let mut raw_fields = Vec::new();
            let mut expected = Vec::new();
            for (index, kind) in fields.kinds.iter().enumerate() {
                let (raw, wire) = match kind {
                    FieldKind::Integer => number(index, signed, None),
                    FieldKind::Decimal => number(index, signed, Some(fraction?)),
                    FieldKind::IntegerEnum(values) => {
                        let value = values.first()?.to_string();
                        (value.clone(), value)
                    }
                    FieldKind::TextEnum(values) => {
                        let value = values.first()?.clone();
                        (value.clone(), value)
                    }
                };
                raw_fields.push(raw);
                expected.push(wire);
            }
            let construct = |values: &[String]| format!("Message::from_fields({values:?})");
            for count in fields.minimum..=raw_fields.len() {
                accept(
                    construct(&raw_fields[..count]),
                    &raw_fields[..count],
                    &expected[..count],
                );
            }
            mandatory = fields.minimum != 0;
            full = raw_fields;
            canonical_full = expected;
            if mandatory {
                reject(&mut assertions, &construct(&full[..fields.minimum - 1]));
            }
            let minimum_wire = frame_string(selector, &full[..fields.minimum], separator, ending);
            for (index, default) in fields.defaults.iter().enumerate().skip(fields.minimum) {
                if let Some(value) = default {
                    let field = &member_names[index];
                    writeln!(
                        assertions,
                        "assert_eq!(({}).unwrap().effective_{field}().as_str(), {value:?});",
                        construct(&full[..fields.minimum])
                    )
                    .unwrap();
                    if receive {
                        writeln!(
                            assertions,
                            "assert_eq!(({}).unwrap().effective_{field}().as_str(), {value:?});",
                            decode(&minimum_wire)
                        )
                        .unwrap();
                    }
                }
            }
            let mut extra = full.clone();
            extra.push("1".into());
            reject(&mut assertions, &construct(&extra));
        }
        TextPayload::Keyed(field) => {
            let (raw, wire) = number(0, signed, Some(fraction?));
            mandatory = field.required;
            full = vec![format!("{}={raw}", field.name)];
            canonical_full = vec![format!("{}={wire}", field.name)];
            accept(
                format!("Message::from_fields({full:?})"),
                &full,
                &canonical_full,
            );
            if field.required {
                reject(&mut assertions, "Message::from_fields([])");
            } else {
                accept("Message::from_fields([])".into(), &[], &[]);
                if let Some(default) = &field.default {
                    let name = &member_names[0];
                    writeln!(assertions, "assert_eq!(Message::from_fields([]).unwrap().effective_{name}().as_str(), {default:?});").unwrap();
                    if receive {
                        writeln!(
                            assertions,
                            "assert_eq!(({}).unwrap().effective_{name}().as_str(), {default:?});",
                            decode(&format!("{selector}{ending}"))
                        )
                        .unwrap();
                    }
                }
            }
        }
        TextPayload::Structured(layout) => {
            let fields = structured_samples(&layout, &frame, fraction)?;
            let cases = conditions::cases(&layout, &fields, None, signed)?;
            (full, canonical_full) = cases.valid.iter().max_by_key(|(raw, _)| raw.len())?.clone();
            for (raw, expected) in &cases.valid {
                accept(format!("Message::from_fields({raw:?})"), raw, expected);
            }
            mandatory = fields.iter().any(|field| field.required);
            // Dropping the last required slot preserves earlier positional bindings.
            if let Some(missing) = fields.iter().rposition(|field| field.required) {
                let raw: Vec<_> = fields
                    .iter()
                    .enumerate()
                    .filter(|(index, f)| f.required && *index != missing)
                    .map(|(_, f)| f.token(&f.raw))
                    .collect();
                reject(&mut assertions, &format!("Message::from_fields({raw:?})"));
            }
            for raw in cases.invalid {
                reject(&mut assertions, &format!("Message::from_fields({raw:?})"));
                if receive {
                    reject(
                        &mut assertions,
                        &decode(&frame_string(selector, &raw, separator, ending)),
                    );
                }
            }
            if receive {
                for field in &layout.fields {
                    let Binding::IndexedKey {
                        prefix,
                        domain,
                        separator: assignment,
                    } = field.binding
                    else {
                        continue;
                    };
                    let key = format!("{prefix}{}{assignment}", domain.minimum);
                    let value = full.iter().find_map(|token| token.strip_prefix(&key))?;
                    let parse_extra = |extra: String| {
                        let mut input = full.clone();
                        input.push(extra);
                        decode(&frame_string(selector, &input, separator, ending))
                    };
                    // A second spelling of the same key cannot supply another value.
                    reject(
                        &mut assertions,
                        &parse_extra(format!("{prefix}0{}{assignment}{value}", domain.minimum)),
                    );
                    if let Some(below) = domain.minimum.checked_sub(1) {
                        reject(
                            &mut assertions,
                            &parse_extra(format!("{prefix}{below}{assignment}{value}")),
                        );
                    }
                    let beyond_u64 = "18446744073709551616";
                    if let Some(maximum) = domain.maximum {
                        let above = maximum
                            .checked_add(1)
                            .map_or_else(|| beyond_u64.to_owned(), |value| value.to_string());
                        reject(
                            &mut assertions,
                            &parse_extra(format!("{prefix}{above}{assignment}{value}")),
                        );
                    } else {
                        // Open decimal indices also allow values beyond machine integer width.
                        let huge_key = format!("{prefix}{beyond_u64}{assignment}");
                        let canonical_value = canonical_full
                            .iter()
                            .find_map(|token| token.strip_prefix(&key))?;
                        let mut expected = canonical_full.clone();
                        let first_key =
                            expected.partition_point(|token| !token.contains(assignment));
                        expected.push(format!("{huge_key}{canonical_value}"));
                        expected[first_key..].sort_unstable_by(|left, right| {
                            left.split(assignment)
                                .next()
                                .cmp(&right.split(assignment).next())
                        });
                        let wire = frame_string(selector, &expected, separator, ending);
                        check_decoded(
                            &mut assertions,
                            &parse_extra(format!("{huge_key}{value}")),
                            Some(&wire),
                        );
                    }
                }
            }
        }
        TextPayload::Alternatives(_) => unreachable!("alternatives have branch-level assertions"),
    }
    let wire = frame_string(selector, &canonical_full, separator, ending);
    let sample = typed_sample(
        &layout,
        "Message",
        &canonical_full,
        fraction,
        frame.short == Some(ShortMessage::ContinueWithoutValue),
    )?;
    writeln!(
        assertions,
        "assert_eq!(Message::new({}).unwrap().encode().as_bytes(), {wire:?}.as_bytes());",
        sample.arguments
    )
    .unwrap();

    if receive {
        if !sample.getters.is_empty() {
            writeln!(
                assertions,
                "{{ let decoded = Message::parse({wire:?}.as_bytes()).unwrap(); {} }}",
                sample.getters
            )
            .unwrap();
        }
        let unterminated = frame_string(selector, &full, separator, "");
        reject(&mut assertions, &decode(&unterminated));
        reject(
            &mut assertions,
            &decode(&frame_string(
                &format!("{selector}x"),
                &full,
                separator,
                ending,
            )),
        );
        reject(&mut assertions, "Message::parse(&[0xff])");
        if mandatory {
            let short = decode(&format!("{selector}{ending}"));
            if frame.short == Some(ShortMessage::Reject) {
                reject(&mut assertions, &short);
            } else {
                check_decoded(&mut assertions, &short, None);
            }
        }
        let mut extra = full;
        let token = if frame.comment_prefix == Some("x") {
            "y"
        } else {
            "x"
        };
        // A bare token after structured named fields violates their ordering.
        // Use an unknown assignment to isolate the structured trailing-field policy.
        let max_length = extra.iter().map(String::len).max().unwrap_or_default();
        let token = token.repeat(max_length + 1);
        extra.push(if structured {
            format!("{token}={token}")
        } else {
            token
        });
        let long = decode(&frame_string(selector, &extra, separator, ending));
        if frame.tail == Some(TrailingFields::Reject) {
            reject(&mut assertions, &long);
        } else {
            check_decoded(&mut assertions, &long, Some(&wire));
        }
        if let Some(prefix) = frame.comment_prefix {
            let comment = decode(&format!("{unterminated}{prefix}comment{ending}"));
            check_decoded(&mut assertions, &comment, Some(&wire));
            let empty_comment = decode(&format!("{unterminated}{prefix}{ending}"));
            if frame.comment == Some(CommentBody::NonemptyPrintableAscii) {
                reject(&mut assertions, &empty_comment);
            } else {
                check_decoded(&mut assertions, &empty_comment, Some(&wire));
            }
        }
    }
    let usage = format!(
        "let message = Message::new({}).unwrap();\nassert_eq!(message.encode(), {wire:?});",
        sample.arguments
    );
    Some(ContractTests {
        assertions,
        usage: Some(usage),
        ..Default::default()
    })
}

// Wire samples are selected from the semantic contract above. Adapt their
// logical values to the typed constructor independently of emitting parser code.
struct TypedSample {
    arguments: String,
    getters: String,
}

fn sample_integer(wire: &str) -> String {
    wire.parse::<i128>().map_or_else(
        |_| format!("Integer::parse({wire:?}).unwrap()"),
        |value| format!("Integer::from({value}i128)"),
    )
}

fn typed_sample(
    layout: &structured::Layout<'_>,
    message: &str,
    fields: &[String],
    fraction: Option<char>,
    short: bool,
) -> Option<TypedSample> {
    use structured::Domain;
    let mut args = Vec::new();
    let mut getters = String::new();
    let members = layout.members(message);
    let mut supplied = Vec::new();
    for member in &members {
        let field = member.field;
        let name = &member.name;
        let logical = |wire: &str| {
            Some(match field.domain {
                Domain::Text => format!("Box::<str>::from({wire:?})"),
                Domain::Decimal => {
                    let (whole, decimals) = wire
                        .split_once(fraction.unwrap_or('.'))
                        .unwrap_or((wire, ""));
                    let coefficient = sample_integer(&format!("{whole}{decimals}"));
                    format!(
                        "Decimal::from_scaled({coefficient}, {}).unwrap()",
                        decimals.len()
                    )
                }
                Domain::Integer => sample_integer(wire),
                Domain::IntegerEnum(_) | Domain::TextEnum(_) => {
                    let (variant, _) = member
                        .variants()
                        .into_iter()
                        .find(|(_, literal)| literal == wire)?;
                    format!("{}::{variant}", member.ty)
                }
            })
        };
        let value = match field.binding {
            Binding::Position { index } => fields
                .get(*index)
                .filter(|token| !token.contains('='))
                .map(String::as_str),
            Binding::Key { name, separator } => {
                let key = format!("{name}{separator}");
                fields.iter().find_map(|token| token.strip_prefix(&key))
            }
            Binding::IndexedKey {
                prefix,
                separator,
                domain,
            } => {
                let mut entries = Vec::new();
                for token in fields {
                    if let Some((key, raw)) = token.split_once(separator)
                        && let Some(suffix) = key.strip_prefix(prefix)
                        && domain.contains(suffix)
                    {
                        let key_type = structured::typed::Member::index_type(domain);
                        let key = if domain.maximum.is_some() {
                            format!("{}{key_type}", suffix.parse::<u64>().ok()?)
                        } else if let Ok(value) = suffix.parse::<u128>() {
                            format!("UnsignedInteger::from({value}u128)")
                        } else {
                            format!("{suffix:?}.parse::<UnsignedInteger>().unwrap()")
                        };
                        entries.push(format!("({key}, {})", logical(raw)?));
                    }
                }
                let map = format!("std::collections::BTreeMap::from([{}])", entries.join(", "));
                writeln!(getters, "assert_eq!(decoded.{name}(), &{map});").unwrap();
                args.push(map);
                supplied.push(None);
                continue;
            }
            _ => return None,
        };
        let required = matches!(field.presence, Presence::Required {});
        let Some(wire) = value else {
            if required {
                return None;
            }
            args.push("None".into());
            supplied.push(None);
            writeln!(getters, "assert!(decoded.{name}().is_none());").unwrap();
            continue;
        };
        let value = logical(wire)?;
        let expected = if matches!(field.domain, Domain::Text) {
            format!("{wire:?}")
        } else {
            format!("&{value}")
        };
        let expected = if required && !short {
            expected
        } else {
            format!("Some({expected})")
        };
        writeln!(getters, "assert_eq!(decoded.{name}(), {expected});").unwrap();
        supplied.push(Some((wire, value.clone())));
        args.push(if required {
            value
        } else {
            format!("Some({value})")
        });
    }
    let constructor = structured::typed::constructor::Constructor::for_members(message, &members);
    let mut inputs = Vec::new();
    for (index, _) in &constructor.inputs {
        if let Some(choice) = constructor.choices.get(index) {
            let wire = supplied[*index].as_ref()?.0;
            let arm = choice.arms.iter().find(|arm| arm.literal == wire)?;
            let mut argument = format!("{}::{}", choice.ty, arm.variant);
            if !arm.fields.is_empty() {
                let fields = arm
                    .fields
                    .iter()
                    .map(|&at| {
                        Some(format!(
                            "{}: {}",
                            members[at].name,
                            supplied[at].as_ref()?.1
                        ))
                    })
                    .collect::<Option<Vec<_>>>()?;
                write!(argument, " {{ {} }}", fields.join(", ")).unwrap();
            }
            inputs.push(argument);
        } else {
            inputs.push(args[*index].clone());
        }
    }
    Some(TypedSample {
        arguments: inputs.join(", "),
        getters,
    })
}

/// Rustdoc compiles these independent API misuse examples in a consumer namespace.
/// The positive construction in the executable contract also checks the import and signature.
pub(in super::super) fn type_rejections(ir: &SemanticIr, entity: &str, scope: &str) -> Vec<String> {
    if scope == "text_empty_frame_encoder" {
        return vec![
            "let _ = Message::parse(&[]);".into(),
            "let _ = Message { payload: () };".into(),
        ];
    }
    if !matches!(scope, "text_frame_codec" | "text_frame_encoder" | "wire") {
        return message_packet_verification::type_rejections(ir, entity, scope);
    }
    let subject = message_formalization::subject(entity);
    if let Some(alternatives) = structured::Alternatives::for_subject(ir, &subject) {
        let mut variants = BTreeSet::new();
        let mut checks = Vec::new();
        for (variant, ty, layout) in alternatives.typed_branches() {
            variants.insert(variant.to_owned());
            checks.extend(layout_rejections(layout, ty));
        }
        let missing = structured::typed::unique_name("UndeclaredVariant".into(), &mut variants);
        checks.push(format!("let _ = Message::{missing};"));
        return checks;
    }
    structured::Layout::from_contract(ir, &format!("{subject}:payload_contract"))
        .map_or_else(Vec::new, |layout| layout_rejections(&layout, "Message"))
}

fn layout_rejections(layout: &structured::Layout<'_>, message: &str) -> Vec<String> {
    let members = layout.members(message);
    let mut used = layout.member_names().into_iter().collect();
    let unknown = structured::typed::unique_name("undeclared_parameter".into(), &mut used);
    let mut checks = vec![format!(
        "fn check(message: &{message}) {{ let _ = message.{unknown}(); }}"
    )];
    let constructor = structured::typed::constructor::Constructor::for_members(message, &members);
    let parameters = constructor
        .inputs
        .iter()
        .map(|(at, ty)| format!("{}: {ty}", members[*at].name))
        .collect::<Vec<_>>()
        .join(", ");
    let args: Vec<_> = constructor
        .inputs
        .iter()
        .map(|(at, _)| members[*at].name.as_str())
        .collect();
    for choice in constructor.choices.values() {
        for arm in &choice.arms {
            if !arm.fields.is_empty() {
                checks.push(format!("let _ = {}::{} {{}};", choice.ty, arm.variant));
            }
        }
    }
    if !args.is_empty() {
        let mut wrong = args.clone();
        wrong[0] = "()";
        checks.push(format!(
            "fn build({parameters}) {{ let _ = {message}::new({}); }}",
            wrong.join(", ")
        ));
    }
    if let Some(index) = constructor
        .inputs
        .iter()
        .position(|(at, _)| matches!(members[*at].field.presence, Presence::Required {}))
    {
        let mut missing = args;
        missing.remove(index);
        checks.push(format!(
            "fn build({parameters}) {{ let _ = {message}::new({}); }}",
            missing.join(", ")
        ));
    }
    for member in members {
        let variants = member.variants();
        if !variants.is_empty() {
            let mut used = variants.into_iter().map(|(name, _)| name).collect();
            let missing = structured::typed::unique_name("UndeclaredVariant".into(), &mut used);
            checks.push(format!("let _ = {}::{missing};", member.ty));
        }
    }
    checks
}

struct StructuredSample<'a> {
    id: &'a str,
    key: Option<String>,
    assignment: &'a str,
    raw: String,
    wire: String,
    required: bool,
}

impl StructuredSample<'_> {
    fn token(&self, value: &str) -> String {
        format!(
            "{}{}{value}",
            self.key.as_deref().unwrap_or_default(),
            self.assignment
        )
    }
}

fn structured_samples<'a>(
    layout: &structured::Layout<'a>,
    frame: &TextFrame<'_>,
    fraction: Option<char>,
) -> Option<Vec<StructuredSample<'a>>> {
    use structured::Domain;
    let signed = frame.integer == IntegerSyntax::SignedDecimal;
    let mut samples = Vec::new();
    for (index, field) in layout.fields.iter().enumerate() {
        let (raw, wire) = match field.domain {
            Domain::Integer => number(index, signed, None),
            Domain::Decimal => number(index, signed, Some(fraction?)),
            Domain::Text => {
                let value = (b'a'..=b'z')
                    .map(char::from)
                    .map(|c| c.to_string())
                    .find(|token| {
                        spelling(token, frame.field_separators, frame.comment_prefix)
                            && !layout
                                .fields
                                .iter()
                                .any(|field| named_binding_covers(field.binding, token))
                    })?;
                (value.clone(), value)
            }
            Domain::TextEnum(values) => {
                let value = values.first()?.clone();
                (value.clone(), value)
            }
            Domain::IntegerEnum(values) => {
                let value = values.first()?.to_string();
                (value.clone(), value)
            }
        };
        let (key, assignment) = match field.binding {
            Binding::Position { .. } => (None, ""),
            Binding::Key { name, separator } => (Some(name.clone()), separator.as_str()),
            Binding::IndexedKey {
                prefix,
                domain,
                separator,
            } => (
                Some(format!("{prefix}{}", domain.minimum)),
                separator.as_str(),
            ),
            _ => return None,
        };
        samples.push(StructuredSample {
            id: field.id,
            key,
            assignment,
            raw,
            wire,
            required: matches!(field.presence, Presence::Required {}),
        });
    }
    // Preserve positional order while canonicalizing named slots by actual key.
    samples.sort_by(|left, right| left.key.cmp(&right.key));
    Some(samples)
}

fn variant_assertions(
    layouts: &structured::Alternatives<'_>,
    ir: &SemanticIr,
    entity: &str,
    frame: &TextFrame<'_>,
    fraction: Option<char>,
    separator: &str,
    ending: &str,
) -> Option<ContractTests> {
    use crate::workflows::message_semantics::{VariantResolution, VariantSelector};
    let subject = message_formalization::subject(entity);
    let (_, variants, VariantResolution::Disjoint) = ir.payload_alternatives(&subject)? else {
        return None;
    };
    let mut usage = None;
    let mut assertions = String::new();
    for variant in variants {
        let (label, payload, layout) = layouts.branch(&variant.id)?;
        let fields = structured_samples(layout, frame, fraction)?;
        let selector_value = match &variant.selector {
            VariantSelector::Value { parameter, equals } => Some((
                parameter.as_str(),
                match equals {
                    Literal::Text(value) => value.clone(),
                    Literal::Integer(value) => value.to_string(),
                    Literal::Boolean(_) => return None,
                },
            )),
            VariantSelector::PositionalCount { .. } => None,
            _ => return None,
        };
        let cases = conditions::cases(
            layout,
            &fields,
            selector_value
                .as_ref()
                .map(|(parameter, value)| (*parameter, value.as_str())),
            frame.integer == IntegerSyntax::SignedDecimal,
        )?;
        let mut tested = false;
        for (raw, wire) in cases.valid {
            if let VariantSelector::PositionalCount { minimum, maximum } = variant.selector {
                let count = raw.iter().take_while(|field| !field.contains('=')).count();
                if !(minimum..=maximum).contains(&count) {
                    continue;
                }
            }
            tested = true;
            let expected = frame_string(frame.selector, &wire, separator, ending);
            let sample = typed_sample(layout, payload, &wire, fraction, false)?;
            usage.get_or_insert_with(|| format!("let message = Message::{label}({payload}::new({}).unwrap());\nassert_eq!(message.encode(), {expected:?});", sample.arguments));
            writeln!(assertions, "{{ let built = Message::{label}({payload}::new({}).unwrap()); assert_eq!(built.canonical_wire().as_deref(), Some({expected:?})); let Message::{label}(decoded) = Message::parse({expected:?}.as_bytes()).unwrap() else {{ panic!(\"wrong payload variant\") }}; {} }}", sample.arguments, sample.getters).unwrap();
            for delimiter in frame.delimiters {
                for separator in frame.field_separators {
                    let input = frame_string(frame.selector, &raw, separator, delimiter);
                    writeln!(
                        assertions,
                        "{{ let decoded = ({}).unwrap(); assert_eq!(decoded.variant_id(), {:?}); assert_eq!(decoded.canonical_wire().as_deref(), Some({expected:?})); }}",
                        decode(&input), variant.id,
                    ).unwrap();
                }
            }
            reject(
                &mut assertions,
                &decode(&frame_string(frame.selector, &raw, separator, "")),
            );
            reject(
                &mut assertions,
                &decode(&frame_string(
                    &format!("{}x", frame.selector),
                    &raw,
                    separator,
                    ending,
                )),
            );
        }
        if !tested {
            return None;
        }
        for raw in cases.invalid {
            reject(&mut assertions, &format!("{payload}::from_fields({raw:?})"));
        }
    }
    reject(&mut assertions, "Message::parse(&[0xff])");
    Some(ContractTests {
        assertions,
        usage,
        ..Default::default()
    })
}

fn frame_string(selector: &str, fields: &[String], separator: &str, ending: &str) -> String {
    std::iter::once(selector)
        .chain(fields.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(separator)
        + ending
}

fn decode(input: &str) -> String {
    format!("Message::parse({input:?}.as_bytes())")
}

fn check_decoded(assertions: &mut String, expression: &str, wire: Option<&str>) {
    writeln!(
        assertions,
        "assert_eq!(({expression}).unwrap().canonical_wire().as_deref(), {wire:?});"
    )
    .unwrap();
}

fn reject(assertions: &mut String, constructor: &str) {
    writeln!(assertions, "assert!(({constructor}).is_err());").unwrap();
}

fn number(index: usize, signed: bool, fraction: Option<char>) -> (String, String) {
    let sign = if signed { "-" } else { "" };
    let magnitude = index + 2;
    match fraction {
        Some(point) => (
            format!("{sign}00{magnitude}{point}250"),
            format!("{sign}{magnitude}{point}25"),
        ),
        None => (format!("{sign}00{magnitude}"), format!("{sign}{magnitude}")),
    }
}
