// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Deterministic lowering for the closed subset of text wire semantics.

// Each finding is checked against the emitter's supported subset before a task can
// claim wire readiness. New codec shapes need an explicit lowering and check.

use super::*;
use crate::workflows::message_semantics::{
    Applicability, Binding, CommentBody, Effect, Fact, Finding, IntegerSyntax, PositiveInterval,
    Predicate, Presence, ShortMessage, TextBodyLayout, TextMessageBehavior, TrailingFields,
    ValueType,
};

pub(super) fn fact<'a>(ir: &'a SemanticIr, id: &str) -> Option<&'a Fact> {
    ir.message_semantics.get(id)?.finding.supported_fact()
}

pub(super) fn closure(ir: &SemanticIr, entity: &str) -> Vec<String> {
    let subject = message_formalization::subject(entity);
    let mut ids = vec![message_wire::record_id(&format!("wire:{entity}"))];
    ids.extend(ir.message_semantics.iter().filter(|(_, record)| {
        matches!(record.finding.supported_fact(), Some(Fact::BehaviorRule { message, .. }) if message == &subject)
    }).map(|(id, _)| id.clone()));
    ids
}

pub(super) fn grammar(
    encoding: &str,
    delimiters: &[String],
    separators: &[String],
    comment: Option<&str>,
) -> bool {
    // All supported line endings share a final sentinel. No separator can
    // contain that sentinel, although it may be a prefix of a longer ending.
    let Some(sentinel) = delimiters
        .first()
        .filter(|d| d.is_ascii())
        .and_then(|d| d.as_bytes().last())
    else {
        return false;
    };
    encoding.eq_ignore_ascii_case("ascii")
        && !sentinel.is_ascii_graphic()
        && *sentinel != b' '
        && delimiters.iter().all(|d| {
            d.is_ascii()
                && d.as_bytes().last() == Some(sentinel)
                && d.bytes().filter(|b| b == sentinel).count() == 1
        })
        && !separators.is_empty()
        && separators.iter().all(|s| {
            s.len() == 1
                && s.as_bytes()[0].is_ascii_whitespace()
                && !s.as_bytes().contains(sentinel)
        })
        && comment.is_none_or(|c| c.len() == 1 && c.as_bytes()[0].is_ascii_graphic())
}

pub(super) fn spelling(value: &str, separators: &[String], comment: Option<&str>) -> bool {
    !value.is_empty()
        && value.bytes().all(|b| b.is_ascii_graphic())
        && separators.iter().all(|s| !value.contains(s))
        && comment.is_none_or(|c| !value.contains(c))
}

pub(super) struct Field<'a> {
    pub(super) id: &'a str,
    unit: Option<&'a str>,
}

pub(super) fn positional_integer<'a>(ir: &'a SemanticIr, subject: &str) -> Option<Field<'a>> {
    let Fact::PayloadContract {
        parameters,
        cardinality,
        ..
    } = fact(ir, &format!("{subject}:payload_contract"))?
    else {
        return None;
    };
    let Fact::Cardinality {
        minimum: 1,
        maximum: 1,
        ..
    } = fact(ir, cardinality)?
    else {
        return None;
    };
    let id = parameters.first()?;
    if parameters.len() != 1 {
        return None;
    }
    let Fact::Parameter {
        binding: Binding::Position { index: 0 },
        value: ValueType::LogicalInteger {},
        presence: Presence::Required {},
        unit,
        default: None,
        ..
    } = fact(ir, id)?
    else {
        return None;
    };
    Some(Field {
        id,
        unit: unit.as_deref(),
    })
}

pub(super) fn behavior_supported(
    ir: &SemanticIr,
    subject: &str,
    field: &Field<'_>,
    behavior: &TextMessageBehavior,
) -> bool {
    let mut existing = ir.message_semantics.values().filter_map(|record| {
        let Fact::BehaviorRule {
            message,
            applicability,
            effect,
            ..
        } = record.finding.supported_fact()?
        else {
            return None;
        };
        (message == subject).then_some((applicability, effect))
    });
    match behavior {
        TextMessageBehavior::CodecOnly {} => existing.next().is_none(),
        TextMessageBehavior::PeriodicReport { zero_disables, .. } => {
            let rule = existing.next();
            *zero_disables
                && field.unit.is_some_and(|unit| !unit.trim().is_empty())
                && matches!(rule, Some((
                    Applicability::When { predicate: Predicate::ParameterEquals {
                        parameter, value: Literal::Integer(0),
                    }},
                    Effect::DisablePeriodicSending {},
                )) if parameter == field.id)
                && existing.next().is_none()
        }
    }
}

pub(super) fn has_issue(ir: &SemanticIr, subject: &str) -> bool {
    ["authority_issue", "payload_issue", "behavior_issue"]
        .iter()
        .any(|issue| {
            ir.message_semantics
                .get(&format!("{subject}:{issue}"))
                .is_some_and(|record| {
                    !matches!(
                        record.finding,
                        Finding::Absent {} | Finding::NotApplicable {}
                    )
                })
        })
}

pub(super) struct TextFrame<'a> {
    selector: &'a str,
    delimiters: &'a [String],
    field_separators: &'a [String],
    comment_prefix: Option<&'a str>,
    integer: IntegerSyntax,
    short: ShortMessage,
    tail: TrailingFields,
    comment: CommentBody,
}

pub(super) fn frame<'a>(
    ir: &'a SemanticIr,
    syntax: &str,
    selector: &'a str,
) -> Option<TextFrame<'a>> {
    let Fact::TextWireSyntax {
        framing,
        integer: Some(integer),
        short: Some(short),
        tail: Some(tail),
        layout: Some(TextBodyLayout::SelectorThenDelimitedFields),
        comment: Some(comment),
    } = fact(ir, syntax)?
    else {
        return None;
    };
    let Fact::Framing {
        encoding,
        delimiters,
        field_separators,
        comment_prefix,
    } = fact(ir, framing)?
    else {
        return None;
    };
    let prefix = comment_prefix.as_deref();
    if !grammar(encoding, delimiters, field_separators, prefix)
        || !spelling(selector, field_separators, prefix)
        || (*comment == CommentBody::NoComment) != prefix.is_none()
    {
        return None;
    }
    Some(TextFrame {
        selector,
        delimiters,
        field_separators,
        comment_prefix: prefix,
        integer: *integer,
        short: *short,
        tail: *tail,
        comment: *comment,
    })
}

impl TextFrame<'_> {
    fn write_constants(&self, output: &mut String) -> Result<(), String> {
        use std::fmt::Write as _;
        let Self {
            selector,
            delimiters,
            field_separators,
            comment_prefix,
            integer,
            short,
            tail,
            comment,
        } = self;
        let mut endings: Vec<_> = delimiters.iter().map(String::as_str).collect();
        endings.sort_unstable_by_key(|token| (token.len(), *token));
        let ending = *endings.first().ok_or("Missing frame ending")?;
        let separator = field_separators
            .iter()
            .find(|separator| separator.as_str() == " ")
            .or_else(|| field_separators.first())
            .ok_or("Missing field separator")?;
        endings.reverse();
        let separators: Vec<_> = field_separators.iter().map(|s| s.as_bytes()[0]).collect();
        writeln!(
            output,
            "pub const SELECTOR: &str = {selector:?};\nconst ENDINGS: &[&str] = &{endings:?};"
        )
        .map_err(|error| error.to_string())?;
        writeln!(output, "const ENDING: &str = {ending:?};\nconst SEPARATOR: &str = {separator:?};\nconst SEPARATORS: &[u8] = &{separators:?};")
            .map_err(|error| error.to_string())?;
        writeln!(
            output,
            "const COMMENT: Option<&str> = {comment_prefix:?};\nconst SENTINEL: u8 = {};",
            ending.as_bytes()[ending.len() - 1]
        )
        .map_err(|error| error.to_string())?;
        writeln!(
            output,
            "const SIGNED: bool = {};\nconst IGNORE_TAIL: bool = {};\nconst ALLOW_SHORT: bool = {};\nconst EMPTY_COMMENT_ALLOWED: bool = {};",
            *integer == IntegerSyntax::SignedDecimal,
            *tail == TrailingFields::Ignore,
            *short == ShortMessage::ContinueWithoutValue,
            *comment == CommentBody::PrintableAscii,
        )
        .map_err(|error| error.to_string())
    }

    pub(super) fn supports_decimal(&self, separator: u8, fields: &DecimalFields) -> bool {
        self.comment_prefix
            .is_none_or(|comment| !comment.as_bytes().contains(&separator))
            && self
                .field_separators
                .iter()
                .all(|token| !token.as_bytes().contains(&separator))
            && self
                .delimiters
                .iter()
                .all(|ending| !ending.as_bytes().contains(&separator))
            && (self.integer == IntegerSyntax::SignedDecimal
                || fields
                    .defaults
                    .iter()
                    .flatten()
                    .all(|value| !value.starts_with('-')))
    }
}

pub(super) struct DecimalFields {
    minimum: usize,
    defaults: Vec<Option<String>>,
    units: Vec<Option<String>>,
}

pub(super) fn decimal_fields(ir: &SemanticIr, subject: &str) -> Option<DecimalFields> {
    let Fact::PayloadContract {
        parameters,
        cardinality,
        ..
    } = fact(ir, &format!("{subject}:payload_contract"))?
    else {
        return None;
    };
    let Fact::Cardinality {
        minimum, maximum, ..
    } = fact(ir, cardinality)?
    else {
        return None;
    };
    if *maximum != parameters.len() || *minimum == 0 || *minimum > *maximum {
        return None;
    }
    let mut fields = BTreeMap::new();
    for parameter in parameters {
        let Fact::Parameter {
            binding: Binding::Position { index },
            value:
                ValueType::LogicalDecimal {}
                | ValueType::Decimal {
                    allow_exponent: false,
                    allow_plus: false,
                },
            presence,
            default,
            unit,
            ..
        } = fact(ir, parameter)?
        else {
            return None;
        };
        let required = *index < *minimum;
        if *index >= *maximum
            || (required && !matches!(presence, Presence::Required {}))
            || (!required && !matches!(presence, Presence::Optional {}))
        {
            return None;
        }
        let default = match default {
            None => None,
            Some(Literal::Integer(value)) if !required => Some(value.to_string()),
            _ => return None,
        };
        if fields.insert(*index, (default, unit.clone())).is_some() {
            return None;
        }
    }
    let (defaults, units) = fields.into_values().unzip();
    Some(DecimalFields {
        minimum: *minimum,
        defaults,
        units,
    })
}

pub(super) fn fraction_separator(ir: &SemanticIr, syntax: &str) -> Option<u8> {
    let Finding::Structural {
        fact:
            Fact::TextDecimalSyntax {
                syntax: declared,
                fraction_separator,
            },
    } = &ir
        .message_semantics
        .get(message_wire::DECIMAL_RECORD)?
        .finding
    else {
        return None;
    };
    (declared == syntax).then_some(*fraction_separator)
}

pub(super) fn generate_decimal_frame(
    ir: &SemanticIr,
    entity: &str,
    allow_model_supported: bool,
) -> Result<String, String> {
    use std::fmt::Write as _;
    let subject = message_formalization::subject(entity);
    let key = message_wire::record_id(&format!("{}{entity}", message_wire::CODEC_PREFIX));
    let Some(Fact::TextWireUse {
        syntax, selector, ..
    }) = fact(ir, &key)
    else {
        return Err("Missing validated text frame use".into());
    };
    let frame = frame(ir, syntax, selector).ok_or("Missing validated text frame layout")?;
    let separator = fraction_separator(ir, syntax).ok_or("Missing validated decimal grammar")?;
    let fields = decimal_fields(ir, &subject).ok_or("Unsupported text payload layout")?;
    let policy = if allow_model_supported {
        "model_supported"
    } else {
        "reviewed"
    };
    let mut output = format!(
        "//! Generated codec for one text message frame.\n\n\
         pub const GENERATION_SCOPE: &str = \"text_frame_codec\";\n\
         pub const ASSURANCE_POLICY: &str = {policy:?};\n\
         pub const SOURCE_FINGERPRINT: &str = {:?};\n\
         pub const MESSAGE_ID: &str = {entity:?};\n",
        ir.document.source_fingerprint,
    );
    frame.write_constants(&mut output)?;
    writeln!(
        output,
        "const FRACTION: char = {:?};\npub const MIN_FIELDS: usize = {};\npub const MAX_FIELDS: usize = {};\nconst DEFAULTS: &[Option<&str>] = &{:?};\npub const UNITS: &[Option<&str>] = &{:?};",
        char::from(separator), fields.minimum, fields.defaults.len(), fields.defaults, fields.units,
    ).map_err(|error| error.to_string())?;
    output.push_str(DECIMAL_CODE);
    output.push_str(&PARSE_ERROR.replace("invalid decimal integer", "invalid decimal value"));
    output.push_str(DECIMAL_MESSAGE);
    output.push_str(FRAME_INPUT);
    output.push_str(DECIMAL_TAIL);
    Ok(output)
}

pub(super) fn generate(ir: &SemanticIr, entity: &str) -> Result<String, String> {
    use std::fmt::Write as _;
    let subject = message_formalization::subject(entity);
    let wire_id = message_wire::record_id(&format!("wire:{entity}"));
    let Some(Fact::TextWireMessage {
        selector,
        sender,
        receiver,
        syntax,
        behavior,
        ..
    }) = fact(ir, &wire_id)
    else {
        return Err("Missing validated text wire message".into());
    };
    let frame = frame(ir, syntax, selector).ok_or("Missing validated text wire syntax")?;
    let field = positional_integer(ir, &subject).ok_or("Unsupported text wire field layout")?;
    let mut output = String::new();
    writeln!(
        output,
        "// Generated by AIAGENTS from source fingerprint {}.",
        ir.document.source_fingerprint
    )
    .map_err(|error| error.to_string())?;
    writeln!(
        output,
        "pub const SENDER: &str = {sender:?};\npub const RECEIVER: &str = {receiver:?};"
    )
    .map_err(|error| error.to_string())?;
    writeln!(output, "pub const UNIT: Option<&str> = {:?};", field.unit)
        .map_err(|error| error.to_string())?;
    frame.write_constants(&mut output)?;
    for part in [
        INTEGER_CODE,
        PARSE_ERROR,
        INTEGER_MESSAGE,
        FRAME_INPUT,
        INTEGER_TAIL,
    ] {
        output.push_str(part);
    }
    if let TextMessageBehavior::PeriodicReport {
        report,
        zero_disables,
        positive_interval,
        ..
    } = behavior
    {
        writeln!(output, "\npub const PERIODIC_REPORT_SELECTOR: &str = {report:?};\nconst ZERO_DISABLES: bool = {zero_disables};\nconst INTERVAL_IS_EXACT: bool = {};",
            *positive_interval == PositiveInterval::Exact)
            .map_err(|error| error.to_string())?;
        output.push_str(PERIODIC_REPORT);
    }
    Ok(output)
}

const INTEGER_CODE: &str = r#"
/// An arbitrary-length integer in canonical decimal form.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Integer(Box<str>);

impl Integer {
    pub fn parse(token: &str) -> Result<Self, ParseError> {
        let (negative, digits) = match token.strip_prefix('-') {
            Some(digits) if SIGNED => (true, digits),
            _ => (false, token),
        };
        if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(ParseError::InvalidValue);
        }
        let digits = digits.trim_start_matches('0');
        let canonical = if digits.is_empty() {
            "0".into()
        } else if negative {
            format!("-{digits}").into()
        } else {
            digits.into()
        };
        Ok(Self(canonical))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

"#;

const PARSE_ERROR: &str = r#"#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParseError {
    InvalidCharacter,
    InvalidFraming,
    WrongDiscriminator,
    MissingValue,
    InvalidValue,
    UnexpectedTrailingFields,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::InvalidCharacter => "invalid character in frame",
            Self::InvalidFraming => "expected one complete message frame",
            Self::WrongDiscriminator => "message discriminator does not match",
            Self::MissingValue => "required value is missing",
            Self::InvalidValue => "invalid decimal integer",
            Self::UnexpectedTrailingFields => "unexpected trailing fields",
        })
    }
}

impl std::error::Error for ParseError {}

"#;

const INTEGER_MESSAGE: &str = r#"#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Message {
    value: Option<Integer>,
}

impl Message {
    /// Build a complete outgoing message from a validated integer.
    pub fn new(value: Integer) -> Self {
        Self { value: Some(value) }
    }

    pub fn value(&self) -> Option<&Integer> {
        self.value.as_ref()
    }

    /// Parse exactly one framed message. Errors describe local decoding failures.
    pub fn parse(input: &[u8]) -> Result<Self, ParseError> {
"#;

const FRAME_INPUT: &str = r#"        if !input.is_ascii() {
            return Err(ParseError::InvalidCharacter);
        }
        let input = std::str::from_utf8(input).map_err(|_| ParseError::InvalidCharacter)?;
        let body = ENDINGS.iter().find_map(|ending| input.strip_suffix(ending))
            .ok_or(ParseError::InvalidFraming)?;
        if body.bytes().any(|byte| byte == SENTINEL) {
            return Err(ParseError::InvalidFraming);
        }
        let (fields, comment) = COMMENT.and_then(|marker| body.split_once(marker))
            .map_or((body, None), |(fields, comment)| (fields, Some(comment)));
        let printable = |byte: u8| byte == b' ' || byte.is_ascii_graphic();
        if fields.bytes().any(|byte| !printable(byte) && !SEPARATORS.contains(&byte))
            || comment.is_some_and(|comment| {
                !comment.bytes().all(printable) || comment.is_empty() && !EMPTY_COMMENT_ALLOWED
            })
        {
            return Err(ParseError::InvalidCharacter);
        }
        let separator = |c: char| c.is_ascii() && SEPARATORS.contains(&(c as u8));
        let mut tokens = fields.split(separator);
        if tokens.next() != Some(SELECTOR) {
            return Err(ParseError::WrongDiscriminator);
        }
        let mut tokens = tokens.filter(|token| !token.is_empty());
"#;

const INTEGER_TAIL: &str = r#"        let Some(token) = tokens.next() else {
            return if ALLOW_SHORT {
                Ok(Self { value: None })
            } else {
                Err(ParseError::MissingValue)
            };
        };
        let value = Integer::parse(token)?;
        if !IGNORE_TAIL && tokens.next().is_some() {
            return Err(ParseError::UnexpectedTrailingFields);
        }
        Ok(Self::new(value))
    }

    /// Serialize an outgoing message. An incomplete received message has no outgoing form.
    pub fn canonical_wire(&self) -> Option<String> {
        let value = self.value()?;
        Some(format!("{SELECTOR}{SEPARATOR}{}{ENDING}", value.as_str()))
    }
}
"#;

const PERIODIC_REPORT: &str = r#"
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PeriodicReport<'a> {
    Disable,
    MaximumInterval(&'a Integer),
    ExactInterval(&'a Integer),
    Unspecified,
}

impl Message {
    /// Return the requested effect. Scheduling and report transmission belong to the caller.
    pub fn periodic_report(&self) -> PeriodicReport<'_> {
        match self.value() {
            Some(value) if value.as_str() == "0" && ZERO_DISABLES => PeriodicReport::Disable,
            Some(value) if value.as_str() != "0" && !value.as_str().starts_with('-') => {
                if INTERVAL_IS_EXACT {
                    PeriodicReport::ExactInterval(value)
                } else {
                    PeriodicReport::MaximumInterval(value)
                }
            }
            _ => PeriodicReport::Unspecified,
        }
    }

    pub fn disables_periodic_sending(&self) -> bool {
        self.periodic_report() == PeriodicReport::Disable
    }
}
"#;

const DECIMAL_CODE: &str = r#"
/// A decimal spelling normalized without floating-point rounding.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Decimal(Box<str>);

impl Decimal {
    pub fn parse(token: &str) -> Result<Self, ParseError> {
        let (negative, digits) = match token.strip_prefix('-') {
            Some(digits) if SIGNED => (true, digits),
            _ => (false, token),
        };
        let (whole, fraction) = digits.split_once(FRACTION)
            .map_or((digits, None), |(whole, fraction)| (whole, Some(fraction)));
        let is_digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
        if !is_digits(whole) || fraction.is_some_and(|part| !is_digits(part)) {
            return Err(ParseError::InvalidValue);
        }
        let whole = whole.trim_start_matches('0');
        let whole = if whole.is_empty() { "0" } else { whole };
        let fraction = fraction.unwrap_or_default().trim_end_matches('0');
        let sign = if negative && (whole != "0" || !fraction.is_empty()) { "-" } else { "" };
        let canonical = if fraction.is_empty() {
            format!("{sign}{whole}")
        } else {
            format!("{sign}{whole}{FRACTION}{fraction}")
        };
        Ok(Self(canonical.into_boxed_str()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

"#;

const DECIMAL_MESSAGE: &str = r#"#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Message {
    supplied: Vec<Decimal>,
}

impl Message {
    pub fn new(supplied: Vec<Decimal>) -> Result<Self, ParseError> {
        if supplied.len() < MIN_FIELDS {
            return Err(ParseError::MissingValue);
        }
        if supplied.len() > MAX_FIELDS {
            return Err(ParseError::UnexpectedTrailingFields);
        }
        Ok(Self { supplied })
    }

    pub fn supplied(&self) -> &[Decimal] {
        &self.supplied
    }

    pub fn effective_value(&self, index: usize) -> Option<Decimal> {
        self.supplied.get(index).cloned().or_else(|| {
            let value = DEFAULTS.get(index).copied().flatten()?;
            Some(Decimal(value.into()))
        })
    }

    pub fn parse(input: &[u8]) -> Result<Self, ParseError> {
"#;

const DECIMAL_TAIL: &str = r#"        let supplied = tokens.by_ref().take(MAX_FIELDS)
            .map(Decimal::parse).collect::<Result<Vec<_>, _>>()?;
        if !IGNORE_TAIL && tokens.next().is_some() {
            return Err(ParseError::UnexpectedTrailingFields);
        }
        if !ALLOW_SHORT && supplied.len() < MIN_FIELDS {
            return Err(ParseError::MissingValue);
        }
        Ok(Self { supplied })
    }

    pub fn canonical_wire(&self) -> Option<String> {
        if self.supplied.len() < MIN_FIELDS {
            return None;
        }
        let mut frame = SELECTOR.to_string();
        for value in self.supplied() {
            frame.push_str(SEPARATOR);
            frame.push_str(value.as_str());
        }
        frame.push_str(ENDING);
        Some(frame)
    }
}
"#;
