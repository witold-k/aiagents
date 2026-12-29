// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Source-reviewed message semantics shared by the Semantic IR and task preparation.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    marker::PhantomData,
    ops::Range,
};

use serde::{Deserialize, Deserializer, Serialize, de};

use super::chunked_transform::extraction_fingerprint;

pub(super) fn message_category(category: &str) -> bool {
    let category = crate::utils::stringutils::normalize_category_label(category);
    [
        "message",
        "message type",
        "command",
        "message command",
        "request message",
        "response message",
    ]
    .iter()
    .any(|label| category == *label)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageReview {
    schema_version: u32,
    source_fingerprint: String,
    #[serde(deserialize_with = "unique_records")]
    evidence: BTreeMap<String, Witness>,
    #[serde(deserialize_with = "unique_records")]
    records: BTreeMap<String, Record>,
}

/// A repeated ID may represent conflicting reviews. Reject replacement by JSON key order.
pub(super) fn unique_records<'de, D, V>(deserializer: D) -> Result<BTreeMap<String, V>, D::Error>
where
    D: Deserializer<'de>,
    V: Deserialize<'de>,
{
    struct UniqueRecords<V>(PhantomData<V>);

    impl<'de, V: Deserialize<'de>> de::Visitor<'de> for UniqueRecords<V> {
        type Value = BTreeMap<String, V>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a map with unique semantic IDs")
        }

        fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut records = BTreeMap::new();
            while let Some((id, value)) = map.next_entry::<String, V>()? {
                match records.entry(id) {
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        entry.insert(value);
                    }
                    std::collections::btree_map::Entry::Occupied(entry) => {
                        return Err(de::Error::custom(format!("duplicate ID {}", entry.key())));
                    }
                }
            }
            Ok(records)
        }
    }

    deserializer.deserialize_map(UniqueRecords(PhantomData))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Witness {
    span: Range<usize>,
    quote: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    pub(super) evidence: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) requires: BTreeSet<String>,
    pub(super) finding: Finding,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Finding {
    Reviewed { fact: Fact },
    ModelSupported { fact: Fact },
    Structural { fact: Fact },
    Absent {},
    NotApplicable {},
    Missing { issue: String },
    Unknown { issue: String },
    UnsupportedAssumption { issue: String },
    ImplementationDecision { issue: String },
    Conflicting { issue: String },
}

impl Finding {
    pub(super) fn supported_fact(&self) -> Option<&Fact> {
        match self {
            Self::Reviewed { fact } | Self::ModelSupported { fact } => Some(fact),
            _ => None,
        }
    }

    pub(super) fn is_reviewed(&self) -> bool {
        matches!(self, Self::Reviewed { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PrintedSpelling {
    pub(super) start_byte: usize,
    pub(super) spelling: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Fact {
    Subject {
        entity: String,
        #[serde(default, skip_serializing_if = "PayloadDirection::is_outgoing")]
        direction: PayloadDirection,
    },
    OperativeDefinition {
        message: String,
    },
    /// The unit of a named quantity corroborated by the primary definition
    /// and an attributed explanation. Its wire position is a separate fact.
    DocumentedFieldUnit {
        message: String,
        label: String,
        unit: String,
    },
    /// An exact integer range in the definition of a bound field. A
    /// conflicting inferred value domain remains independently reviewable.
    DocumentedIntegerInterval {
        parameter: String,
        minimum: i64,
        maximum: i64,
    },
    /// One proved facet of a source-bound field. A property cannot be
    /// consumed as a parameter or establish an executable payload.
    DocumentedFieldProperty {
        message: String,
        binding: Binding,
        property: FieldProperty,
        /// A local original applicability clause, held as evidence rather
        /// than treated as an executable predicate.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<String>,
    },
    AsynchronousSendPermitted {
        message: String,
    },
    /// The literal in an owned omission clause, independent of whether the
    /// value domain or a complete field interpretation has been established.
    NamedOmissionDefault {
        message: String,
        key: String,
        spelling: String,
    },
    /// Literal keyed selector in a documented minimum-format occurrence.
    /// This does not assign a presence rule or a complete field domain.
    DocumentedFrameSelector {
        message: String,
        key: String,
        value: String,
    },
    /// One response on omission of a printed key, independent of its value type.
    SingleResponseOnOmission {
        request: String,
        key: String,
        response: String,
    },
    NamedPresenceGroup {
        message: String,
        keys: BTreeSet<String>,
        exactly_one: bool,
    },
    /// The exact spelling set in an owned wire definition and its printed
    /// value table, independently of admission of a complete parameter.
    NamedValueDomain {
        message: String,
        key: String,
        values: BTreeSet<String>,
    },
    /// Original descriptions associated with exact literals in a named wire domain.
    NamedValueMeanings {
        message: String,
        key: String,
        labels: BTreeMap<String, String>,
    },
    EnumerationMeanings {
        parameter: String,
        labels: BTreeMap<String, String>,
    },
    /// Words actually printed in fenced text for a labelled numeric field.
    /// Each observation carries its original UTF-8 byte offset.
    IllustrativeFieldSpellings {
        parameter: String,
        observations: Vec<PrintedSpelling>,
    },
    TimeQuantity {
        parameter: String,
        epoch_based: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source_reference: Option<String>,
    },
    PayloadContract {
        message: String,
        parameters: BTreeSet<String>,
        cardinality: String,
    },
    PayloadAlternatives {
        message: String,
        complete: bool,
        variants: Vec<PayloadVariant>,
    },
    BehaviorRule {
        message: String,
        modality: Modality,
        applicability: Applicability,
        effect: Effect,
    },
    Message {
        identifier: Literal,
        sender: String,
        receiver: String,
    },
    Framing {
        encoding: String,
        delimiters: Vec<String>,
        field_separators: Vec<String>,
        comment_prefix: Option<String>,
    },
    TextFrameEncoding {
        encoding: String,
    },
    TextFrameTerminators {
        delimiters: Vec<String>,
    },
    TextFrameComments {
        prefix: Option<String>,
    },
    TextFrameSeparators {
        tokens: Vec<String>,
    },
    EmptyTextOutboundFraming {
        encoding: String,
        delimiter: String,
    },
    TextWireSyntax {
        framing: String,
        integer: Option<IntegerSyntax>,
        tail: Option<TrailingFields>,
        short: Option<ShortMessage>,
        layout: Option<TextBodyLayout>,
        comment: Option<CommentBody>,
    },
    TextWireMessage {
        message: String,
        syntax: String,
        selector: String,
        sender: String,
        receiver: String,
        behavior: TextMessageBehavior,
    },
    TextWireUse {
        message: String,
        syntax: String,
        selector: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        direction: Option<MessageDirection>,
    },
    TextDecimalSyntax {
        syntax: String,
        fraction_separator: u8,
    },
    TextCommentMinimum {
        syntax: String,
        minimum: u8,
    },
    LengthDelimitedPayload {
        encoding: String,
        terminator: u8,
        length_includes_terminator: bool,
    },
    LengthDelimitedPayloadUse {
        message: String,
        encoding: String,
    },
    PacketHeader {
        payload_encoding: String,
        table: String,
        byte_count: u8,
        fields: Vec<PacketHeaderField>,
    },
    PacketHeaderRoles {
        header: String,
        roles: Vec<PacketRole>,
    },
    PacketRules {
        subject: String,
        rules: Vec<PacketRule>,
    },
    PacketIntegrity {
        rules: String,
        roles: String,
        algorithm: IntegrityAlgorithm,
        coverage: IntegrityCoverage,
        trailer_byte_order: OctetOrder,
    },
    StreamEnvelopeReceive {
        envelope: String,
        empty_delimiter: EmptyDelimiterPolicy,
    },
    Parameter {
        message: String,
        binding: Binding,
        value: ValueType,
        presence: Presence,
        unit: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        default: Option<Literal>,
    },
    Cardinality {
        message: String,
        minimum: usize,
        maximum: usize,
    },
    OpenCardinality {
        message: String,
        minimum: usize,
    },
    Relationship {
        from: String,
        to: String,
        relation: Relation,
    },
    Requirement {
        modality: Modality,
        applicability: Applicability,
        effect: Effect,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MessageDirection {
    pub(super) sender: String,
    pub(super) receiver: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum IntegerSyntax {
    SignedDecimal,
    UnsignedDecimal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum TextBodyLayout {
    SelectorThenDelimitedFields,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum CommentBody {
    NonemptyPrintableAscii,
    PrintableAscii,
    NoComment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum TrailingFields {
    Ignore,
    Reject,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ShortMessage {
    ContinueWithoutValue,
    Reject,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum TextMessageBehavior {
    PeriodicReport {
        report: String,
        report_entity: String,
        zero_disables: bool,
        positive_interval: PositiveInterval,
    },
    CodecOnly {},
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum PositiveInterval {
    Maximum,
    Exact,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PacketHeaderField {
    pub(super) byte_offset: u8,
    pub(super) low_bit: u8,
    pub(super) width: u8,
    pub(super) label: String,
    pub(super) evidence: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PacketRole {
    /// Original cell evidence IDs, most significant segment first.
    pub(super) segments: Vec<String>,
    pub(super) evidence: String,
    pub(super) meaning: PacketRoleMeaning,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum PacketRoleMeaning {
    Direction { request: u64, response: u64 },
    CommandCode {},
    ResponseStatus { success: u64 },
    Version { current: u64 },
    Sequence {},
    PayloadLength {},
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PacketRule {
    pub(super) evidence: BTreeSet<String>,
    pub(super) rule: PacketRuleKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum PacketRuleKind {
    PayloadLimit {
        maximum_bytes: u16,
    },
    EmptyTerminator {
        policy: EmptyTerminator,
    },
    Integrity {
        width_bits: u16,
        algorithm_reference: String,
        coverage: IntegrityCoverage,
    },
    EscapedEnvelope {
        scheme: String,
        delimiter: u8,
        escape: u8,
        substitutions: Vec<OctetSubstitution>,
        initial_delimiter_optional: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        placement: Option<EscapePlacement>,
    },
    SingleMessageDatagram {
        transport: String,
    },
    StopAndWait {},
    Sequence {
        initial: u64,
        increment: u64,
        echo_in_response: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        echo_modality: Option<Modality>,
    },
    SequenceRollover {
        maximum: u64,
        wraps_to: u64,
    },
    ResponseTimeout {
        seconds: u16,
    },
    InterOctetTimeout {
        seconds: u16,
        response_code: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        comparison: Option<TimeoutComparison>,
    },
    DeviceCapability {
        capability: String,
        unsupported_response_codes: BTreeSet<u8>,
    },
    RequestApplicability {
        capability: String,
    },
    ResponsePayload {
        optional: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum EmptyTerminator {
    Omitted,
    Optional,
    Required,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum IntegrityCoverage {
    PrecedingOctets,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum EscapePlacement {
    /// Escape the complete application packet, then append the uncounted delimiter.
    WholePacketThenDelimiter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum EmptyDelimiterPolicy {
    Ignore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum TimeoutComparison {
    StrictlyGreater,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum IntegrityAlgorithm {
    /// RFC 1171 appendix B and RFC 1662 appendix C.2 define the calculation.
    Crc16IbmSdlc,
}

impl IntegrityAlgorithm {
    /// Width, reflected polynomial, initial register and final XOR.
    pub(super) const fn reflected_parameters(self) -> (u8, u16, u16, u16) {
        match self {
            Self::Crc16IbmSdlc => (16, 0x8408, 0xffff, 0xffff),
        }
    }

    pub(super) fn checksum(self, bytes: &[u8]) -> u16 {
        let (_, polynomial, mut register, final_xor) = self.reflected_parameters();
        for &byte in bytes {
            register ^= u16::from(byte);
            for _ in 0..8 {
                let feedback = if register & 1 == 1 { polynomial } else { 0 };
                register = (register >> 1) ^ feedback;
            }
        }
        register ^ final_xor
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum OctetOrder {
    MostSignificantFirst,
    LeastSignificantFirst,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OctetSubstitution {
    pub(super) original: u8,
    pub(super) escaped: u8,
}

impl PacketRoleMeaning {
    pub(super) fn values(&self) -> Vec<u64> {
        match *self {
            Self::Direction { request, response } => vec![request, response],
            Self::ResponseStatus { success } => vec![success],
            Self::Version { current } => vec![current],
            _ => Vec::new(),
        }
    }
}
pub(super) fn valid_packet_geometry(byte_count: u8, fields: &[PacketHeaderField]) -> bool {
    let mut occupied = vec![0u8; usize::from(byte_count)];
    let mut witnesses = BTreeSet::new();
    byte_count > 0
        && fields.iter().all(|field| {
            let Some(byte) = occupied.get_mut(usize::from(field.byte_offset)) else {
                return false;
            };
            let end = u16::from(field.low_bit) + u16::from(field.width);
            if end > 8
                || field.width == 0
                || field.label.trim().is_empty()
                || field.evidence.is_empty()
                || !witnesses.insert(&field.evidence)
            {
                return false;
            }
            let mask = (((1u16 << field.width) - 1) << field.low_bit) as u8;
            if *byte & mask != 0 {
                return false;
            }
            *byte |= mask;
            true
        })
        && occupied.iter().all(|&bits| bits == u8::MAX)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum PayloadDirection {
    #[default]
    Outgoing,
    Response,
}

impl PayloadDirection {
    fn is_outgoing(&self) -> bool {
        *self == Self::Outgoing
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub(super) enum Literal {
    Text(String),
    Integer(i64),
    Boolean(bool),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Binding {
    Position {
        index: usize,
    },
    Key {
        name: String,
        separator: String,
    },
    IndexedKey {
        prefix: String,
        separator: String,
        domain: IndexDomain,
    },
    Payload {},
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum FieldProperty {
    Binding {},
    PrimitiveType { value: PrimitiveType },
    Unit { unit: String },
    LiteralDomain { values: BTreeSet<String> },
    IntegerInterval { minimum: i64, maximum: i64 },
}

/// The printed representation class alone. An integer can still have a
/// finite domain, a fixed literal, signedness rules or a bounded range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum PrimitiveType {
    Integer,
    Decimal,
    Text,
}

impl PrimitiveType {
    pub(super) fn from_value(value: &ValueType) -> Option<Self> {
        match value {
            ValueType::LogicalInteger {}
            | ValueType::Integer { .. }
            | ValueType::IntegerEnumeration { .. } => Some(Self::Integer),
            ValueType::LogicalDecimal {} | ValueType::Decimal { .. } => Some(Self::Decimal),
            ValueType::LogicalText {} => Some(Self::Text),
            ValueType::CanonicalEnumeration { .. } | ValueType::Enumeration { .. } => None,
        }
    }
}
/// An unsigned base-ten index. Bounds constrain the numerical suffix without
/// imposing an implementation-sized cap on an open source domain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct IndexDomain {
    pub minimum: u64,
    pub maximum: Option<u64>,
}

impl IndexDomain {
    pub(super) fn contains(&self, digits: &str) -> bool {
        if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return false;
        }
        let value = digits.trim_start_matches('0').parse::<u64>();
        match value {
            Ok(value) => value >= self.minimum && self.maximum.is_none_or(|bound| value <= bound),
            Err(_) if digits.bytes().all(|byte| byte == b'0') => self.minimum == 0,
            Err(_) => self.maximum.is_none(),
        }
    }

    fn valid(&self) -> bool {
        self.maximum.is_none_or(|maximum| self.minimum <= maximum)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PayloadVariant {
    pub id: String,
    pub selector: VariantSelector,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract: Option<String>,
    pub evidence: BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum VariantSelector {
    Value { parameter: String, equals: Literal },
    PositionalCount { minimum: usize, maximum: usize },
    Context { predicate: Predicate },
    Unresolved {},
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum VariantResolution {
    Disjoint,
    Incomplete,
    Ambiguous,
}

impl PayloadVariant {
    fn references<'a>(&'a self, ids: &mut BTreeSet<(&'a str, ReferenceKind)>) -> bool {
        if let Some(contract) = &self.contract {
            ids.insert((contract, ReferenceKind::PayloadContract));
        }
        !self.id.trim().is_empty()
            && !self.evidence.is_empty()
            && match &self.selector {
                VariantSelector::Value { parameter, .. } => {
                    ids.insert((parameter, ReferenceKind::Parameter));
                    true
                }
                VariantSelector::PositionalCount { minimum, maximum } => minimum <= maximum,
                VariantSelector::Context { predicate } => predicate.references(ids),
                VariantSelector::Unresolved {} => true,
            }
    }

    fn members<'a>(
        &self,
        subject: &str,
        records: &'a BTreeMap<String, Record>,
    ) -> Option<&'a BTreeSet<String>> {
        let fact = |id: &str| records.get(id)?.finding.supported_fact();
        let Fact::PayloadContract {
            message,
            parameters,
            cardinality,
        } = fact(self.contract.as_deref()?)?
        else {
            return None;
        };
        let count = fact(cardinality)?;
        if message != subject
            || !matches!(count, Fact::Cardinality { message, .. } | Fact::OpenCardinality { message, .. } if message == subject)
            || !parameters.iter().all(|id| matches!(fact(id), Some(Fact::Parameter { message, .. }) if message == subject))
        {
            return None;
        }
        Some(parameters)
    }

    fn grounded_in_own_contract(&self, subject: &str, records: &BTreeMap<String, Record>) -> bool {
        let parameters = self.members(subject, records);
        if self.contract.is_some() && parameters.is_none() {
            return false;
        }
        match &self.selector {
            VariantSelector::Value { parameter, equals } => {
                parameters.is_none_or(|fields| fields.contains(parameter))
                    && matches!(records.get(parameter).and_then(|record| record.finding.supported_fact()),
                    Some(Fact::Parameter { message, value, .. }) if message == subject && value.contains_literal(equals))
            }
            VariantSelector::Context { predicate } => {
                let mut references = BTreeSet::new();
                predicate.references(&mut references)
                    && references.iter().all(|(id, _)| {
                        parameters.is_none_or(|fields| fields.contains(*id))
                            && matches!(records.get(*id).and_then(|record| record.finding.supported_fact()),
                                Some(Fact::Parameter { message, .. }) if message == subject)
                    })
                    && predicate.matches_parameters(records)
            }
            VariantSelector::PositionalCount { minimum, maximum } => {
                let Some(parameters) = parameters else {
                    return true;
                };
                let mut positions = BTreeMap::new();
                for id in parameters {
                    if let Some(Fact::Parameter {
                        binding: Binding::Position { index },
                        presence,
                        ..
                    }) = records[id].finding.supported_fact()
                        && positions.insert(*index, presence).is_some()
                    {
                        return false;
                    }
                }
                positions.keys().copied().eq(0..*maximum)
                    && positions.values().enumerate().all(|(index, presence)| {
                        if index < *minimum {
                            matches!(presence, Presence::Required {})
                        } else {
                            matches!(presence, Presence::Optional {})
                        }
                    })
            }
            VariantSelector::Unresolved {} => true,
        }
    }
}

/// Prove disjointness only for observable selectors with comparable bindings.
/// Other conditions remain in the IR and withhold automatic dispatch.
pub(super) fn variant_resolution(
    variants: &[PayloadVariant],
    complete: bool,
    records: &BTreeMap<String, Record>,
) -> VariantResolution {
    use VariantResolution::*;
    if variants.is_empty() {
        return Incomplete;
    }
    let binding = |id: &str| match records.get(id)?.finding.supported_fact()? {
        Fact::Parameter {
            binding,
            value,
            presence: Presence::Required {},
            ..
        } => Some((binding, value)),
        _ => None,
    };
    for (index, left) in variants.iter().enumerate() {
        if match &left.selector {
            VariantSelector::Unresolved {} | VariantSelector::Context { .. } => true,
            VariantSelector::Value { parameter, .. } => binding(parameter).is_none(),
            VariantSelector::PositionalCount { .. } => false,
        } {
            return Ambiguous;
        }
        for right in &variants[index + 1..] {
            let disjoint = match (&left.selector, &right.selector) {
                (
                    VariantSelector::Value {
                        parameter: left,
                        equals: first,
                    },
                    VariantSelector::Value {
                        parameter: right,
                        equals: second,
                    },
                ) => binding(left).zip(binding(right)).is_some_and(
                    |((left, left_domain), (right, right_domain))| {
                        let case_sensitive = |domain: &ValueType| {
                            !matches!(
                                domain,
                                ValueType::Enumeration {
                                    case_sensitive: false,
                                    ..
                                }
                            )
                        };
                        left == right
                            && first != second
                            && case_sensitive(left_domain)
                            && case_sensitive(right_domain)
                            && std::mem::discriminant(first) == std::mem::discriminant(second)
                    },
                ),
                (
                    VariantSelector::PositionalCount {
                        minimum: left_min,
                        maximum: left_max,
                    },
                    VariantSelector::PositionalCount {
                        minimum: right_min,
                        maximum: right_max,
                    },
                ) => left_max < right_min || right_max < left_min,
                _ => false,
            };
            if !disjoint {
                return Ambiguous;
            }
        }
    }
    if complete && variants.iter().all(|variant| variant.contract.is_some()) {
        Disjoint
    } else {
        Incomplete
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum ValueType {
    LogicalInteger {},
    LogicalDecimal {},
    LogicalText {},
    IntegerEnumeration {
        values: BTreeSet<i64>,
    },
    CanonicalEnumeration {
        values: BTreeSet<String>,
    },
    Decimal {
        allow_exponent: bool,
        allow_plus: bool,
    },
    Integer {
        radix: u8,
        allow_plus: bool,
    },
    Enumeration {
        values: BTreeSet<String>,
        case_sensitive: bool,
    },
}

impl ValueType {
    pub(super) fn is_numeric(&self) -> bool {
        matches!(
            self,
            Self::LogicalInteger {}
                | Self::LogicalDecimal {}
                | Self::IntegerEnumeration { .. }
                | Self::Integer { .. }
                | Self::Decimal { .. }
        )
    }

    pub(super) fn contains_literal(&self, value: &Literal) -> bool {
        match (self, value) {
            (Self::LogicalText {}, Literal::Text(_)) => true,
            (Self::IntegerEnumeration { values }, Literal::Integer(value)) => {
                values.contains(value)
            }
            (
                Self::LogicalInteger {}
                | Self::LogicalDecimal {}
                | Self::Integer { .. }
                | Self::Decimal { .. },
                Literal::Integer(_),
            ) => true,
            (
                Self::CanonicalEnumeration { values }
                | Self::Enumeration {
                    values,
                    case_sensitive: true,
                },
                Literal::Text(value),
            ) => values.contains(value),
            (
                Self::Enumeration {
                    values,
                    case_sensitive: false,
                },
                Literal::Text(value),
            ) => values
                .iter()
                .any(|member| member.eq_ignore_ascii_case(value)),
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Presence {
    Required {},
    Optional {},
    Conditional {
        when: Predicate,
        otherwise: Otherwise,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Otherwise {
    Optional,
    Forbidden,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Relation {
    RespondsTo,
    RespondsImmediatelyTo,
    ControlsPeriodOf,
    UsesConfigurationOf,
    RequiresPrior,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Modality {
    Must,
    Should,
    May,
    Will,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Applicability {
    Unconditional {},
    When { predicate: Predicate },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Predicate {
    All {
        terms: Vec<Predicate>,
    },
    Any {
        terms: Vec<Predicate>,
    },
    Absent {
        parameter: String,
    },
    LessThan {
        parameter: String,
        context: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    ParameterEquals {
        parameter: String,
        value: Literal,
    },
    RuntimeFlag {
        input: String,
        enabled: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source_condition: Option<String>,
    },
    Equals {
        context: String,
        value: Literal,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Effect {
    ExecuteImmediately {},
    DisablePeriodicSending {},
    RequireForSending { message: String },
    RequireEmptyPayload { nul_optional: bool },
    SetState { state: String, value: Literal },
    RequestValueChange { state: String, parameter: String },
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ReferenceKind {
    Message,
    Parameter,
    Cardinality,
    PayloadContract,
    Framing,
    TextWireSyntax,
    LengthDelimitedPayload,
    PacketHeader,
    PacketHeaderRoles,
    PacketRules,
}

impl ReferenceKind {
    fn accepts(self, finding: &Finding) -> bool {
        match finding {
            Finding::Reviewed { fact }
            | Finding::ModelSupported { fact }
            | Finding::Structural { fact } => matches!(
                (self, fact),
                (Self::Message, Fact::Message { .. } | Fact::Subject { .. })
                    | (Self::Parameter, Fact::Parameter { .. })
                    | (
                        Self::Cardinality,
                        Fact::Cardinality { .. } | Fact::OpenCardinality { .. }
                    )
                    | (Self::PayloadContract, Fact::PayloadContract { .. })
                    | (
                        Self::Framing,
                        Fact::Framing { .. } | Fact::EmptyTextOutboundFraming { .. }
                    )
                    | (Self::TextWireSyntax, Fact::TextWireSyntax { .. })
                    | (
                        Self::LengthDelimitedPayload,
                        Fact::LengthDelimitedPayload { .. }
                    )
                    | (Self::PacketHeader, Fact::PacketHeader { .. })
                    | (Self::PacketHeaderRoles, Fact::PacketHeaderRoles { .. })
                    | (Self::PacketRules, Fact::PacketRules { .. })
            ),
            Finding::Absent {} | Finding::NotApplicable {} => false,
            _ => true,
        }
    }
}

impl Fact {
    fn references<'a>(&'a self, ids: &mut BTreeSet<(&'a str, ReferenceKind)>) -> bool {
        match self {
            Self::Subject { entity, .. } => !entity.is_empty(),
            Self::OperativeDefinition { message } => {
                ids.insert((message, ReferenceKind::Message));
                true
            }
            Self::NamedOmissionDefault {
                message,
                key,
                spelling,
            } => {
                ids.insert((message, ReferenceKind::Message));
                !key.is_empty() && !spelling.is_empty()
            }
            Self::NamedPresenceGroup { message, keys, .. } => {
                ids.insert((message, ReferenceKind::Message));
                keys.len() >= 2 && keys.iter().all(|key| !key.is_empty())
            }
            Self::DocumentedIntegerInterval {
                parameter,
                minimum,
                maximum,
            } => {
                ids.insert((parameter, ReferenceKind::Parameter));
                minimum <= maximum
            }
            Self::DocumentedFieldProperty {
                message,
                binding,
                property,
                when,
            } => {
                ids.insert((message, ReferenceKind::Message));
                let bound = match binding {
                    Binding::Key { name, separator } => !name.is_empty() && !separator.is_empty(),
                    Binding::IndexedKey {
                        prefix,
                        separator,
                        domain,
                    } => !prefix.is_empty() && !separator.is_empty() && domain.valid(),
                    Binding::Position { .. } | Binding::Payload {} => true,
                };
                bound
                    && when.as_ref().is_none_or(|id| !id.is_empty())
                    && match property {
                        FieldProperty::Binding {} | FieldProperty::PrimitiveType { .. } => true,
                        FieldProperty::Unit { unit } => !unit.trim().is_empty(),
                        FieldProperty::LiteralDomain { values } => {
                            values.len() >= 2 && values.iter().all(|v| !v.is_empty())
                        }
                        FieldProperty::IntegerInterval { minimum, maximum } => minimum <= maximum,
                    }
            }
            Self::DocumentedFieldUnit {
                message,
                label,
                unit,
            } => {
                ids.insert((message, ReferenceKind::Message));
                !label.trim().is_empty() && !unit.trim().is_empty()
            }
            Self::AsynchronousSendPermitted { message } => {
                ids.insert((message, ReferenceKind::Message));
                true
            }
            Self::DocumentedFrameSelector {
                message,
                key,
                value,
            } => {
                ids.insert((message, ReferenceKind::Message));
                !key.is_empty() && !value.is_empty()
            }
            Self::SingleResponseOnOmission {
                request,
                key,
                response,
            } => {
                ids.insert((request, ReferenceKind::Message));
                ids.insert((response, ReferenceKind::Message));
                request != response && !key.trim().is_empty()
            }
            Self::NamedValueDomain {
                message,
                key,
                values,
            } => {
                ids.insert((message, ReferenceKind::Message));
                !key.is_empty() && values.len() >= 2 && values.iter().all(|value| !value.is_empty())
            }
            Self::NamedValueMeanings {
                message,
                key,
                labels,
            } => {
                ids.insert((message, ReferenceKind::Message));
                !key.is_empty()
                    && labels.len() >= 2
                    && labels
                        .iter()
                        .all(|(literal, label)| !literal.is_empty() && !label.trim().is_empty())
            }
            Self::EnumerationMeanings { parameter, labels } => {
                ids.insert((parameter, ReferenceKind::Parameter));
                !labels.is_empty()
                    && labels
                        .iter()
                        .all(|(literal, label)| !literal.is_empty() && !label.trim().is_empty())
            }
            Self::IllustrativeFieldSpellings {
                parameter,
                observations,
            } => {
                ids.insert((parameter, ReferenceKind::Parameter));
                !observations.is_empty()
                    && observations.iter().all(|word| !word.spelling.is_empty())
            }
            Self::TimeQuantity { parameter, .. } => {
                ids.insert((parameter, ReferenceKind::Parameter));
                true
            }
            Self::PayloadContract {
                message,
                parameters,
                cardinality,
            } => {
                ids.insert((message, ReferenceKind::Message));
                ids.insert((cardinality, ReferenceKind::Cardinality));
                ids.extend(
                    parameters
                        .iter()
                        .map(|id| (id.as_str(), ReferenceKind::Parameter)),
                );
                true
            }
            Self::PayloadAlternatives {
                message, variants, ..
            } => {
                ids.insert((message, ReferenceKind::Message));
                !variants.is_empty()
                    && variants
                        .iter()
                        .map(|variant| &variant.id)
                        .collect::<BTreeSet<_>>()
                        .len()
                        == variants.len()
                    && variants.iter().all(|variant| variant.references(ids))
            }
            Self::BehaviorRule {
                message,
                applicability,
                effect,
                ..
            } => {
                ids.insert((message, ReferenceKind::Message));
                Self::requirement_references(applicability, effect, ids)
            }
            Self::Parameter {
                message,
                value,
                presence,
                binding,
                default,
                ..
            } => {
                ids.insert((message, ReferenceKind::Message));
                let valid_value = match value {
                    ValueType::Integer { radix, .. } => (2..=36).contains(radix),
                    ValueType::Enumeration {
                        values,
                        case_sensitive,
                    } => {
                        !values.is_empty()
                            && !values.contains("")
                            && (*case_sensitive
                                || values
                                    .iter()
                                    .map(|value| value.to_ascii_lowercase())
                                    .collect::<BTreeSet<_>>()
                                    .len()
                                    == values.len())
                    }
                    ValueType::CanonicalEnumeration { values } => {
                        !values.is_empty() && values.iter().all(|value| !value.trim().is_empty())
                    }
                    ValueType::IntegerEnumeration { values } => !values.is_empty(),
                    ValueType::LogicalInteger {}
                    | ValueType::LogicalDecimal {}
                    | ValueType::LogicalText {}
                    | ValueType::Decimal { .. } => true,
                };
                let valid_binding = match binding {
                    Binding::Key { name, separator } => !name.is_empty() && !separator.is_empty(),
                    Binding::IndexedKey {
                        prefix,
                        separator,
                        domain,
                    } => {
                        prefix
                            .as_bytes()
                            .first()
                            .is_some_and(u8::is_ascii_alphabetic)
                            && prefix
                                .bytes()
                                .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
                            && !separator.is_empty()
                            && domain.valid()
                            && matches!(presence, Presence::Optional {})
                            && default.is_none()
                    }
                    Binding::Position { .. } | Binding::Payload {} => true,
                };
                valid_value
                    && valid_binding
                    && default.as_ref().is_none_or(|default| {
                        !matches!(presence, Presence::Required {})
                            && value.contains_literal(default)
                    })
                    && match presence {
                        Presence::Conditional { when, .. } => when.references(ids),
                        _ => true,
                    }
            }
            Self::Cardinality {
                message,
                minimum,
                maximum,
            } => {
                ids.insert((message, ReferenceKind::Message));
                minimum <= maximum
            }
            Self::OpenCardinality { message, .. } => {
                ids.insert((message, ReferenceKind::Message));
                true
            }
            Self::Relationship { from, to, .. } => {
                ids.extend([
                    (from.as_str(), ReferenceKind::Message),
                    (to.as_str(), ReferenceKind::Message),
                ]);
                from != to
            }
            Self::Requirement {
                applicability,
                effect,
                ..
            } => Self::requirement_references(applicability, effect, ids),
            Self::Message {
                sender, receiver, ..
            } => !sender.is_empty() && !receiver.is_empty(),
            Self::Framing {
                encoding,
                delimiters,
                ..
            } => {
                !encoding.is_empty()
                    && !delimiters.is_empty()
                    && delimiters.iter().all(|d| !d.is_empty())
            }
            Self::TextFrameEncoding { encoding } => !encoding.trim().is_empty(),
            Self::TextFrameTerminators { delimiters }
            | Self::TextFrameSeparators { tokens: delimiters } => {
                !delimiters.is_empty() && delimiters.iter().all(|token| !token.is_empty())
            }
            Self::TextFrameComments { prefix } => {
                prefix.as_ref().is_none_or(|prefix| !prefix.is_empty())
            }
            Self::EmptyTextOutboundFraming {
                encoding,
                delimiter,
            } => !encoding.trim().is_empty() && !delimiter.is_empty(),
            Self::TextWireSyntax { framing, .. } => {
                ids.insert((framing, ReferenceKind::Framing));
                true
            }
            Self::LengthDelimitedPayload { encoding, .. } => !encoding.trim().is_empty(),
            Self::LengthDelimitedPayloadUse { message, encoding } => {
                ids.insert((message, ReferenceKind::Message));
                ids.insert((encoding, ReferenceKind::LengthDelimitedPayload));
                true
            }
            Self::PacketHeader {
                payload_encoding,
                table,
                byte_count,
                fields,
            } => {
                ids.insert((payload_encoding, ReferenceKind::LengthDelimitedPayload));
                !table.is_empty() && valid_packet_geometry(*byte_count, fields)
            }
            Self::PacketHeaderRoles { header, roles } => {
                ids.insert((header, ReferenceKind::PacketHeader));
                !roles.is_empty()
            }
            Self::PacketRules { subject, rules } => {
                let kind = if rules.iter().any(|entry| {
                    matches!(
                        entry.rule,
                        PacketRuleKind::DeviceCapability { .. }
                            | PacketRuleKind::RequestApplicability { .. }
                            | PacketRuleKind::ResponsePayload { .. }
                    )
                }) {
                    ReferenceKind::Message
                } else {
                    ReferenceKind::PacketHeader
                };
                ids.insert((subject, kind));
                !rules.is_empty()
            }
            Self::PacketIntegrity { rules, roles, .. } => {
                ids.insert((rules, ReferenceKind::PacketRules));
                ids.insert((roles, ReferenceKind::PacketHeaderRoles));
                true
            }
            Self::StreamEnvelopeReceive { envelope, .. } => {
                ids.insert((envelope, ReferenceKind::PacketRules));
                true
            }
            Self::TextWireMessage {
                message,
                syntax,
                selector,
                sender,
                receiver,
                behavior,
            } => {
                ids.insert((message, ReferenceKind::Message));
                ids.insert((syntax, ReferenceKind::TextWireSyntax));
                !selector.is_empty()
                    && !sender.trim().is_empty()
                    && !receiver.trim().is_empty()
                    && sender != receiver
                    && match behavior {
                        TextMessageBehavior::PeriodicReport {
                            report,
                            report_entity,
                            ..
                        } => !report.is_empty() && !report_entity.is_empty(),
                        TextMessageBehavior::CodecOnly {} => true,
                    }
            }
            Self::TextWireUse {
                message,
                syntax,
                selector,
                direction,
            } => {
                ids.insert((message, ReferenceKind::Message));
                ids.insert((syntax, ReferenceKind::TextWireSyntax));
                !selector.is_empty()
                    && direction.as_ref().is_none_or(|flow| {
                        !flow.sender.trim().is_empty()
                            && !flow.receiver.trim().is_empty()
                            && flow.sender != flow.receiver
                    })
            }
            Self::TextDecimalSyntax {
                syntax,
                fraction_separator,
            } => {
                ids.insert((syntax, ReferenceKind::TextWireSyntax));
                fraction_separator.is_ascii_punctuation() && *fraction_separator != b'-'
            }
            Self::TextCommentMinimum { syntax, minimum } => {
                ids.insert((syntax, ReferenceKind::TextWireSyntax));
                *minimum <= 1
            }
        }
    }
    fn requirement_references<'a>(
        applicability: &'a Applicability,
        effect: &'a Effect,
        ids: &mut BTreeSet<(&'a str, ReferenceKind)>,
    ) -> bool {
        match effect {
            Effect::RequireForSending { message } => {
                ids.insert((message, ReferenceKind::Message));
            }
            Effect::SetState { state, .. } if state.trim().is_empty() => return false,
            Effect::RequestValueChange { state, parameter } => {
                if state.trim().is_empty() {
                    return false;
                }
                ids.insert((parameter, ReferenceKind::Parameter));
            }
            _ => {}
        }
        match applicability {
            Applicability::When { predicate } => predicate.references(ids),
            Applicability::Unconditional {} => !matches!(effect, Effect::RequireForSending { .. }),
        }
    }

    pub(super) fn dependencies(&self) -> BTreeSet<String> {
        let mut ids = BTreeSet::new();
        self.references(&mut ids);
        ids.into_iter().map(|(id, _)| id.into()).collect()
    }
}

impl Predicate {
    pub(super) fn source_conditions<'a>(&'a self, results: &mut Vec<&'a str>) {
        match self {
            Self::All { terms } | Self::Any { terms } => {
                for term in terms {
                    term.source_conditions(results);
                }
            }
            Self::RuntimeFlag {
                source_condition: Some(condition),
                ..
            } => results.push(condition),
            _ => {}
        }
    }

    fn matches_parameters(&self, records: &BTreeMap<String, Record>) -> bool {
        let field = |parameter: &str| match records
            .get(parameter)
            .and_then(|record| record.finding.supported_fact())
        {
            Some(Fact::Parameter {
                value,
                presence,
                unit,
                ..
            }) => Some((value, presence, unit)),
            _ => None,
        };
        match self {
            Self::All { terms } | Self::Any { terms } => {
                terms.iter().all(|term| term.matches_parameters(records))
            }
            Self::Absent { parameter } => field(parameter)
                .is_some_and(|(_, presence, _)| !matches!(presence, Presence::Required {})),
            Self::ParameterEquals { parameter, value } => {
                field(parameter).is_some_and(|(domain, _, _)| domain.contains_literal(value))
            }
            Self::LessThan {
                parameter, unit, ..
            } => field(parameter)
                .is_some_and(|(domain, _, field_unit)| domain.is_numeric() && field_unit == unit),
            Self::RuntimeFlag { .. } | Self::Equals { .. } => true,
        }
    }

    fn references<'a>(&'a self, ids: &mut BTreeSet<(&'a str, ReferenceKind)>) -> bool {
        match self {
            Self::All { terms } | Self::Any { terms } => {
                !terms.is_empty() && terms.iter().all(|term| term.references(ids))
            }
            Self::Absent { parameter } | Self::ParameterEquals { parameter, .. } => {
                ids.insert((parameter, ReferenceKind::Parameter));
                true
            }
            Self::LessThan {
                parameter,
                context,
                unit,
            } => {
                ids.insert((parameter, ReferenceKind::Parameter));
                !context.trim().is_empty()
                    && unit.as_ref().is_none_or(|unit| !unit.trim().is_empty())
            }
            Self::Equals { context, .. } => !context.is_empty(),
            Self::RuntimeFlag {
                input,
                source_condition,
                ..
            } => {
                !input.trim().is_empty()
                    && source_condition
                        .as_ref()
                        .is_none_or(|condition| !condition.trim().is_empty())
            }
        }
    }
}

impl MessageReview {
    /// Bind exact source excerpts and validate the reviewed records and their references.
    pub fn from_source(json: &str, source: &str) -> Result<Self, String> {
        let model: Self = serde_json::from_str(json).map_err(|error| error.to_string())?;
        if !matches!(model.schema_version, 1 | 2)
            || model.source_fingerprint != extraction_fingerprint(source, &[])
        {
            return Err("Message review schema or original source fingerprint mismatch".into());
        }
        for (id, witness) in &model.evidence {
            let span = &witness.span;
            if id != &format!("evidence:{}:{}", span.start, span.end)
                || witness.quote.trim().is_empty()
                || source.get(span.clone()) != Some(witness.quote.as_str())
            {
                return Err(format!("Invalid exact evidence {id}"));
            }
        }
        if model.records.is_empty() {
            return Err("Message review contains no semantic records".into());
        }
        if model.is_canonical()
            && (!model.records.values().any(|r| {
                matches!(
                    r.finding,
                    Finding::Structural {
                        fact: Fact::Subject { .. }
                    }
                )
            }) || model.records.values().any(|r| {
                !matches!(
                    r.finding,
                    Finding::Structural { .. } | Finding::Reviewed { .. } | Finding::Unknown { .. }
                )
            }))
        {
            return Err("Canonical message review requires structural subjects and explicit reviewed findings".into());
        }
        model.validate_records(|evidence_id| model.evidence.contains_key(evidence_id))?;
        Ok(model)
    }

    pub(super) fn is_canonical(&self) -> bool {
        self.schema_version == 2
    }

    fn validate_records(&self, evidence_exists: impl Fn(&str) -> bool) -> Result<(), String> {
        validate_records(&self.records, evidence_exists)
    }

    /// Select a bounded dependency closure. Unresolved prerequisites stop generation.
    /// Source quotations stay in the review and the IR graph, while tasks carry their IDs.
    pub fn prepare(&self, required: &[String]) -> Result<String, String> {
        if self.is_canonical() {
            return Err(
                "Canonical message reviews require a source-validated Semantic IR export".into(),
            );
        }
        prepare_records(&self.records, required)
    }

    pub(super) fn into_graph_parts(self) -> (BTreeMap<String, Record>, Vec<Range<usize>>) {
        (
            self.records,
            self.evidence
                .into_values()
                .map(|witness| witness.span)
                .collect(),
        )
    }
}

pub(super) fn validate_records(
    records: &BTreeMap<String, Record>,
    evidence_exists: impl Fn(&str) -> bool,
) -> Result<(), String> {
    let mut complete = BTreeSet::new();
    for (id, record) in records {
        validate_record(id, record, records, &evidence_exists)?;
        visit(records, id, &mut BTreeSet::new(), &mut complete)?;
    }
    Ok(())
}

fn visit<'a>(
    records: &'a BTreeMap<String, Record>,
    id: &'a str,
    active: &mut BTreeSet<&'a str>,
    selected: &mut BTreeSet<&'a str>,
) -> Result<(), String> {
    if selected.contains(id) {
        return Ok(());
    }
    let record = records
        .get(id)
        .ok_or_else(|| format!("Unknown message semantic record {id}"))?;
    if !active.insert(id) {
        return Err(format!("Cyclic message semantic dependency at {id}"));
    }
    for dependency in &record.requires {
        visit(records, dependency, active, selected)?;
    }
    active.remove(id);
    selected.insert(id);
    Ok(())
}

pub(super) fn prepare_records(
    records: &BTreeMap<String, Record>,
    required: &[String],
) -> Result<String, String> {
    prepare_records_with_policy(records, required, false)
}

pub(super) fn prepare_records_with_policy(
    records: &BTreeMap<String, Record>,
    required: &[String],
    allow_model_supported: bool,
) -> Result<String, String> {
    if required.is_empty() {
        return Err("Select at least one required record".into());
    }
    let mut selected = BTreeSet::new();
    for id in required {
        visit(records, id, &mut BTreeSet::new(), &mut selected)?;
    }
    let records: BTreeMap<_, _> = selected.into_iter().map(|id| (id, &records[id])).collect();
    let blocked: Vec<_> = records
        .iter()
        .filter_map(|(id, record)| match &record.finding {
            Finding::ModelSupported { .. } if !allow_model_supported => {
                Some(format!("{id}: explicit model-supported policy required"))
            }
            Finding::Missing { issue }
            | Finding::Unknown { issue }
            | Finding::UnsupportedAssumption { issue }
            | Finding::ImplementationDecision { issue }
            | Finding::Conflicting { issue } => Some(format!("{id}: {issue}")),
            _ => None,
        })
        .collect();
    if !blocked.is_empty() {
        return Err(format!(
            "Implementation-critical uncertainty: {}",
            blocked.join("; ")
        ));
    }
    serde_json::to_string_pretty(&records).map_err(|error| error.to_string())
}

fn validate_record(
    id: &str,
    record: &Record,
    records: &BTreeMap<String, Record>,
    evidence_exists: impl Fn(&str) -> bool,
) -> Result<(), String> {
    let mut implicit = BTreeSet::new();
    let valid = match &record.finding {
        Finding::Reviewed { fact } | Finding::ModelSupported { fact } => {
            !matches!(
                fact,
                Fact::DocumentedIntegerInterval { .. } | Fact::DocumentedFieldProperty { .. }
            ) && fact.references(&mut implicit)
                && !record.evidence.is_empty()
                && match fact {
                    Fact::BehaviorRule {
                        applicability: Applicability::When { predicate },
                        ..
                    }
                    | Fact::Parameter {
                        presence:
                            Presence::Conditional {
                                when: predicate, ..
                            },
                        ..
                    } => predicate.matches_parameters(records),
                    Fact::PayloadAlternatives {
                        message, variants, ..
                    } => variants.iter().all(|variant| {
                        variant.evidence.is_subset(&record.evidence)
                            && variant.grounded_in_own_contract(message, records)
                    }),
                    _ => true,
                }
        }
        Finding::Structural { fact } => {
            matches!(
                fact,
                Fact::Subject { .. }
                    | Fact::PacketIntegrity { .. }
                    | Fact::StreamEnvelopeReceive { .. }
                    | Fact::TextDecimalSyntax { .. }
                    | Fact::TextCommentMinimum { .. }
                    | Fact::NamedOmissionDefault { .. }
                    | Fact::DocumentedFrameSelector { .. }
                    | Fact::NamedValueDomain { .. }
                    | Fact::NamedValueMeanings { .. }
                    | Fact::SingleResponseOnOmission { .. }
                    | Fact::NamedPresenceGroup { .. }
                    | Fact::TimeQuantity { .. }
                    | Fact::DocumentedFieldUnit { .. }
                    | Fact::DocumentedIntegerInterval { .. }
                    | Fact::DocumentedFieldProperty { .. }
                    | Fact::AsynchronousSendPermitted { .. }
                    | Fact::EnumerationMeanings { .. }
                    | Fact::IllustrativeFieldSpellings { .. }
                    | Fact::Relationship { .. }
            ) && fact.references(&mut implicit)
                && match fact {
                    Fact::DocumentedFieldProperty {
                        when: Some(condition),
                        ..
                    } => record.evidence.contains(condition),
                    _ => true,
                }
                && !record.evidence.is_empty()
        }
        Finding::Absent {} | Finding::NotApplicable {} => !record.evidence.is_empty(),
        Finding::Missing { issue } | Finding::Unknown { issue } => !issue.trim().is_empty(),
        Finding::UnsupportedAssumption { issue } | Finding::ImplementationDecision { issue } => {
            !issue.trim().is_empty() && !record.evidence.is_empty()
        }
        Finding::Conflicting { issue } => !issue.trim().is_empty() && record.evidence.len() >= 2,
    };
    if !id.starts_with("message_semantic:")
        || id == "message_semantic:"
        || !valid
        || !implicit.into_iter().all(|(reference, kind)| {
            record.requires.contains(reference)
                && records
                    .get(reference)
                    .is_some_and(|target| kind.accepts(&target.finding))
        })
        || record
            .requires
            .iter()
            .any(|reference| !records.contains_key(reference))
        || !record.evidence.iter().all(|id| evidence_exists(id))
    {
        return Err(format!("Invalid message semantic record {id}"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../tests/workflows/message_semantics_test.rs"]
mod tests;
