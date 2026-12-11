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
    PayloadContract {
        message: String,
        parameters: BTreeSet<String>,
        cardinality: String,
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
    Position { index: usize },
    Key { name: String, separator: String },
    Payload {},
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
    ControlsPeriodOf,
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
                    | (Self::Cardinality, Fact::Cardinality { .. })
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
            fact.references(&mut implicit)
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
                    _ => true,
                }
        }
        Finding::Structural { fact } => {
            matches!(fact, Fact::Subject { .. })
                && fact.references(&mut implicit)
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
#[path = "../../tests/workflows/message_semantics_test.rs"]
mod tests;
