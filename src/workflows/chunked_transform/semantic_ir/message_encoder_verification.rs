// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Exercise the public encoder API against cases from the validated source contract.

use super::*;
use std::fmt::Write as _;
use std::fs;
use std::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(in super::super) enum EncoderVerification {
    Verified,
    CasesUnavailable,
    CompilerUnavailable,
    CompilationFailed,
    ExecutionUnavailable,
    BehaviorFailed,
}

pub(in super::super) fn verify_encoder(
    ir: &SemanticIr,
    entity: &str,
    scope: &str,
    rust: &str,
) -> EncoderVerification {
    use EncoderVerification::*;
    let assertions = match scope {
        "text_empty_frame_encoder" => outbound_empty_frame(ir, entity)
            .map(|wire| format!("assert_eq!(encode(), {wire:?}.as_bytes());")),
        "text_frame_encoder" => frame_assertions(ir, entity),
        _ => None,
    };
    let Some(assertions) = assertions else {
        return CasesUnavailable;
    };

    // The test harness is ephemeral and does not participate in fingerprints or checkpoints.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let scratch = std::env::temp_dir().join(format!(
        "aiagents-encoder-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
    ));
    if fs::create_dir(&scratch).is_err() {
        return ExecutionUnavailable;
    }
    let result = (|| {
        let harness = format!(
            "#[path = \"encoder.rs\"]\npub mod encoder;\nuse encoder::*;\nfn main() {{\n{assertions}\n}}\n"
        );
        if fs::write(scratch.join("encoder.rs"), rust)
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

fn frame_assertions(ir: &SemanticIr, entity: &str) -> Option<String> {
    let key = message_wire::record_id(&format!("{}{entity}", message_wire::CODEC_PREFIX));
    let Fact::TextWireUse {
        syntax, selector, ..
    } = fact(ir, &key)?
    else {
        return None;
    };
    let frame = outbound_frame(ir, syntax, selector)?;
    let payload = text_payload(ir, &message_formalization::subject(entity))?;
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
    let mut accept = |constructor: String, fields: &[String]| {
        let wire = std::iter::once(selector.as_str())
            .chain(fields.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(separator)
            + ending;
        writeln!(
            assertions,
            "assert_eq!(({constructor}).unwrap().canonical_wire().as_deref(), Some({wire:?}));"
        )
        .unwrap();
    };

    match payload {
        TextPayload::Positional(fields) => {
            let decimal_only = fields.capability() == "positional_decimals";
            let mut input = Vec::new();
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
                input.push(match kind {
                    FieldKind::Integer | FieldKind::IntegerEnum(_) => {
                        format!("Value::Integer(Integer::parse({raw:?}).unwrap())")
                    }
                    FieldKind::Decimal if decimal_only => {
                        format!("Decimal::parse({raw:?}).unwrap()")
                    }
                    FieldKind::Decimal => {
                        format!("Value::Decimal(Decimal::parse({raw:?}).unwrap())")
                    }
                    FieldKind::TextEnum(_) => format!("Value::Text({raw:?})"),
                });
                expected.push(wire);
            }
            let construct =
                |values: &[String]| format!("Message::new(vec![{}])", values.join(", "));
            for count in fields.minimum..=input.len() {
                accept(construct(&input[..count]), &expected[..count]);
            }
            if fields.minimum != 0 {
                reject(&mut assertions, &construct(&input[..fields.minimum - 1]));
            }
            input.push(
                input
                    .last()
                    .cloned()
                    .unwrap_or_else(|| "Value::Integer(Integer::parse(\"1\").unwrap())".into()),
            );
            reject(&mut assertions, &construct(&input));
        }
        TextPayload::Keyed(field) => {
            let (raw, wire) = number(0, signed, Some(fraction?));
            accept(
                format!("Message::new(Some(Decimal::parse({raw:?}).unwrap()))"),
                &[format!("{}={wire}", field.name)],
            );
            if field.required {
                reject(&mut assertions, "Message::new(None)");
            } else {
                accept("Message::new(None)".into(), &[]);
            }
        }
        TextPayload::Structured(layout) => {
            use structured::Domain;
            let mut fields = Vec::new();
            for (index, field) in layout.fields.iter().enumerate() {
                let (raw, wire) = match field.domain {
                    Domain::Integer => number(index, signed, None),
                    Domain::Decimal => number(index, signed, Some(fraction?)),
                    Domain::Text => {
                        let value = (b'a'..=b'z').map(char::from).map(|c| c.to_string())
                            .find(|token| {
                                spelling(token, frame.field_separators, frame.comment_prefix)
                                    && !layout.fields.iter().any(|field| {
                                        matches!(field.binding, Binding::Key { name, .. } if name == token)
                                    })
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
                let required = match field.presence {
                    Presence::Required {} => true,
                    Presence::Optional {} => false,
                    // Conditional presence needs witnesses for both branches.
                    _ => return None,
                };
                fields.push((key, assignment, raw, wire, required));
            }
            // Stable sort preserves positional order. Named output is ordered by actual key.
            fields.sort_by(|left, right| left.0.cmp(&right.0));
            let case = |include: &dyn Fn(usize, bool) -> bool| {
                let mut input = Vec::new();
                let mut expected = Vec::new();
                for (index, (key, assignment, raw, wire, required)) in fields.iter().enumerate() {
                    if include(index, *required) {
                        let key = key.as_deref().unwrap_or_default();
                        input.push(format!("{key}{assignment}{raw}"));
                        expected.push(format!("{key}{assignment}{wire}"));
                    }
                }
                (format!("Message::from_fields({input:?})"), expected)
            };
            let (full, expected) = case(&|_, _| true);
            accept(full, &expected);
            let (minimum, expected) = case(&|_, required| required);
            accept(minimum, &expected);
            // Dropping the last required positional value preserves earlier positional bindings.
            if let Some(missing) = fields.iter().rposition(|field| field.4) {
                let (invalid, _) = case(&|index, required| required && index != missing);
                reject(&mut assertions, &invalid);
            }
        }
        TextPayload::Alternatives(_) => return None,
    }
    Some(assertions)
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
