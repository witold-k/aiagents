// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Independently recover one operand from an owned, counted type column.

use super::*;
use crate::workflows::message_semantics::PrimitiveType;

pub(in super::super) const EXTRACT: &str = r#"Read the marked count and ordered field column with the surrounding original definition. Extract only the indicated zero-based positional operand, if the sender's declaration actually establishes it. A count alone does not distinguish a named key from a position. Return {"id":"source_label","at":0,"type":"integer","values":[],"unit":null,"optional":false,"default":null,"evidence":[1]} using the actual position and original excerpt numbers. Use decimal, integer, text or enumeration, with all exact transmitted literals for a closed enumeration. Check any conditions, bounds, defaults, and the units of the value itself. Return null if absent, ambiguous, conditional, or subject to an unrepresentable restriction."#;
pub(in super::super) const REVIEW: &str = r#"Independently verify just this outgoing positional field. Read the original field column in wire order and check its actual position, full value domain (including all exact enumeration values or range restrictions), unit, mandatory or optional presence, and effective default on omission. A descriptive label is not a wire value. Reject an ungrounded label, a mistaken index, a missing condition, or an incomplete domain. Other fields and exhaustive coverage are reviewed separately. Reply exactly {"entailed":true} or {"entailed":false}."#;

pub(in super::super) const JOINED_REVIEW: &str = r#"Independently read the original caption, separate column headings and original continued cells. Is the proposed sender operand supported in the indicated place? The first operand has zero-based binding 0. Check the transmitted type, the complete literal set if enumerated, unit, outgoing presence and omission rule. Distinguish the printed count column from a field number. A worked frame corroborates order but cannot establish a domain or a requirement. Reject if a supported meaning, condition or restriction is missing or the merged columns have another plausible interpretation. Return {"entailed":true} or {"entailed":false}."#;

pub(in super::super) struct PositionTask {
    pub(in super::super) index: usize,
    pub(in super::super) context: String,
    scope: BTreeSet<String>,
    prior_field: Option<String>,
    column: usize,
    pub(in super::super) source_proposal: Option<String>,
    pub(in super::super) measured_prefix: bool,
}

/// One completed wide positional review. The normalized proposal is replayed
/// through the same source-bound field parser by standalone consumers.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::workflows::chunked_transform) struct Assessment {
    position: usize,
    proposal: Field,
    #[serde(deserialize_with = "numbered_evidence")]
    numbered_evidence: BTreeMap<usize, String>,
    reply: String,
    inference_profile: String,
    binding: String,
}

fn numbered_evidence<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<BTreeMap<usize, String>, D::Error> {
    let values: BTreeMap<String, String> = unique_records(input)?;
    values
        .into_iter()
        .map(|(key, value)| {
            let index = key
                .parse::<usize>()
                .ok()
                .filter(|n| *n > 0 && n.to_string() == key)
                .ok_or_else(|| {
                    serde::de::Error::custom("expected a canonical one-based excerpt number")
                })?;
            Ok((index, value))
        })
        .collect()
}

impl Assessment {
    fn binding(&self, subject: &str, task: &PositionTask, context: &str) -> String {
        extraction_fingerprint(
            context,
            &[
                WIDE_REVIEW,
                subject,
                &serde_json::json!(task.scope).to_string(),
                &self.inference_profile,
                &self.reply,
            ],
        )
    }

    fn decision(&self) -> Option<Entailment> {
        serde_json::from_str(&strip_code_fences(&self.reply)).ok()
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct ReviewSet {
    strategy: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    component_schema_version: Option<u32>,
    #[serde(deserialize_with = "unique_records")]
    owners: BTreeMap<String, Vec<Assessment>>,
    fingerprint: String,
}

impl ReviewSet {
    const STRATEGY: &str = "wide_outgoing_positional_field_v1";

    pub(in super::super) fn for_owner(&self, identity: &str) -> Option<serde_json::Value> {
        self.component_schema_version?;
        let decisions = self.owners.get(identity)?;
        Some(
            serde_json::json!({"strategy":self.strategy,"source":"source.json","decisions":decisions}),
        )
    }

    fn fingerprint(owners: &BTreeMap<String, Vec<Assessment>>, source: &str) -> String {
        let decisions: BTreeMap<_, Vec<_>> = owners
            .iter()
            .map(|(owner, assessments)| (owner, assessments.iter().map(|a| &a.binding).collect()))
            .collect();
        extraction_fingerprint(
            source,
            &[Self::STRATEGY, &serde_json::json!(decisions).to_string()],
        )
    }

    pub(in super::super) fn new(
        owners: BTreeMap<String, Vec<Assessment>>,
        source: &str,
    ) -> Option<Self> {
        (!owners.is_empty()).then(|| Self {
            strategy: Self::STRATEGY.into(),
            component_schema_version: Some(2),
            fingerprint: Self::fingerprint(&owners, source),
            owners,
        })
    }

    pub(in super::super) fn validate(&self, ir: &SemanticIr, source: &str) -> Result<(), String> {
        if self.owners.is_empty()
            || self
                .component_schema_version
                .is_some_and(|version| version != 2)
            || self.strategy != Self::STRATEGY
            || self.fingerprint != Self::fingerprint(&self.owners, &ir.document.source_fingerprint)
        {
            return Err("Invalid positional review set".into());
        }
        for (entity, assessments) in &self.owners {
            let offer = Offer::new(ir, entity, source)
                .filter(|_| !assessments.is_empty())
                .ok_or_else(|| {
                    format!("Missing positional review owner or decisions for {entity}")
                })?;
            offer.validate_position_reviews(assessments, &ir.message_semantics)?;
        }
        Ok(())
    }
}

impl PositionTask {
    fn review_context(&self, field: &Field) -> String {
        format!(
            "{}\nProposed field: {}",
            self.context,
            serde_json::json!(field)
        )
    }

    fn numbered_evidence(&self, offer: &Offer<'_>) -> BTreeMap<usize, String> {
        offer
            .ordered()
            .into_iter()
            .enumerate()
            .filter(|(_, (id, _))| self.scope.contains(*id))
            .map(|(i, (id, _))| (i + 1, id.to_owned()))
            .collect()
    }
}

impl Review {
    /// Refinements may reconstruct an entire review while changing a single
    /// field. Keep a decision only while its operative occurrence and slot
    /// are unchanged. A new review of that slot supersedes it.
    pub(in super::super) fn retain_position_reviews(&mut self, prior: &Review) {
        if prior.position_reviews.is_empty() {
            return;
        }
        let is_operative = |entry: &(&String, &Record)| {
            matches!(
                entry.1.finding.supported_fact(),
                Some(Fact::OperativeDefinition { .. })
            )
        };
        let same_scope = self.fingerprint == prior.fingerprint
            && self
                .records
                .iter()
                .filter(is_operative)
                .eq(prior.records.iter().filter(is_operative));
        let mut current: BTreeMap<_, _> = std::mem::take(&mut self.position_reviews)
            .into_iter()
            .filter(|assessment| {
                !prior
                    .position_reviews
                    .iter()
                    .any(|old| old.binding == assessment.binding)
            })
            .map(|assessment| (assessment.position, assessment))
            .collect();
        if same_scope {
            for assessment in &prior.position_reviews {
                let at_position = |entry: &(&String, &Record)| {
                    matches!(entry.1.finding.supported_fact(),
                    Some(Fact::Parameter { binding: Binding::Position { index }, .. }) if *index == assessment.position)
                };
                if self
                    .records
                    .iter()
                    .filter(at_position)
                    .eq(prior.records.iter().filter(at_position))
                {
                    current
                        .entry(assessment.position)
                        .or_insert_with(|| assessment.clone());
                }
            }
        }
        self.position_reviews = current.into_values().collect();
    }
}

pub(super) const WIDE_REVIEW: &str = r#"Independently verify one proposed outgoing positional field. The cited original field column must establish its actual wire position, value domain, unit, presence and effective default on omission. Inspect the selected declaration and continuation cells for capability restrictions, conditions and exceptions. Reject the proposal if any such restriction or default is omitted. Neither a count nor recipient tolerance alone establishes mandatory sending under every condition. Other fields and exhaustive coverage are reviewed separately. Return exactly {"entailed":true} or {"entailed":false}."#;

/// A short list of explicitly typed, labelled operands can be offered for
/// review without asking the model to transcribe the whole column.
fn labelled_position(column: &str, count: usize, index: usize) -> Option<(String, FieldValue)> {
    let parts: Vec<_> = column
        .split(';')
        .flat_map(|part| part.split(" and "))
        .collect();
    if parts.len() != count {
        return None;
    }
    let fields = parts
        .into_iter()
        .map(|part| {
            let (ty, label) = part.trim().split_once(':')?;
            let label = label.trim();
            if label.is_empty()
                || !label
                    .chars()
                    .all(|ch| ch.is_ascii_alphabetic() || ch == ' ')
            {
                return None;
            }
            let value = match ty.trim().to_ascii_lowercase().as_str() {
                "string" | "text" => FieldValue::Text,
                "int" | "integer" => FieldValue::Integer,
                "decimal" | "float" => FieldValue::Decimal,
                _ => return None,
            };
            let name = label.split_whitespace().collect::<Vec<_>>().join("_");
            Some((name, value))
        })
        .collect::<Option<Vec<_>>>()?;
    fields.into_iter().nth(index)
}

/// A counted column may start with several consecutive, explicitly typed
/// measurements before an untyped operand. Stop at the first unclear boundary.
/// The selected substring remains part of its original numbered cell.
fn measurement_prefix(column: &str, count: usize) -> Vec<(&str, &str, FieldValue)> {
    let mut starts = Vec::new();
    let mut offset = 0;
    for token in column.split_inclusive(char::is_whitespace) {
        let kind = match token.trim() {
            "float" | "decimal" => Some(FieldValue::Decimal),
            "int" | "integer" => Some(FieldValue::Integer),
            _ => None,
        };
        if let Some(kind) = kind {
            starts.push((offset, kind));
        }
        offset += token.len();
    }
    if starts.len() < 2 || starts.len() > count || starts[0].0 != 0 {
        return vec![];
    }
    starts
        .windows(2)
        .map_while(|pair| {
            let clause = column[pair[0].0..pair[1].0].trim();
            if clause.contains(['.', ';', '=', ':']) {
                return None;
            }
            let (name, specification) = clause.split_once(" in ")?;
            if name.split_whitespace().count() < 2 || name.contains(',') {
                return None;
            }
            let (unit, detail) = specification.split_once(',')?;
            let detail = detail.trim();
            if !unit.chars().all(char::is_alphabetic)
                || unit.is_empty()
                || detail.is_empty()
                || !detail
                    .chars()
                    .all(|c| c.is_alphabetic() || c.is_whitespace())
                || clause.split(|c: char| !c.is_alphabetic()).any(|word| {
                    [
                        "or",
                        "if",
                        "when",
                        "may",
                        "might",
                        "optional",
                        "optionally",
                        "unless",
                        "except",
                        "default",
                        "omitted",
                        "absent",
                        "missing",
                        "only",
                        "without",
                    ]
                    .iter()
                    .any(|q| word.eq_ignore_ascii_case(q))
                })
            {
                return None;
            }
            Some((clause, unit, pair[0].1))
        })
        .collect()
}

pub(in super::super) fn measured_position_properties(
    column: &str,
    count: usize,
) -> Vec<(Range<usize>, &str, PrimitiveType)> {
    let mut measurements: Vec<_> = measurement_prefix(column, count)
        .into_iter()
        .map(|(clause, unit, kind)| {
            let start = clause.as_ptr().addr() - column.as_ptr().addr();
            let value = match kind {
                FieldValue::Integer => PrimitiveType::Integer,
                _ => PrimitiveType::Decimal,
            };
            (start..start + clause.len(), unit, value)
        })
        .collect();
    if let Some((previous, _, _)) = measurements.last()
        && measurements.len() < count
        && let Some(field) = following_measurement(column, previous.end)
    {
        measurements.push(field);
    }
    measurements
}

/// A terminal typed clause can independently label its own measurement even
/// when the names or boundaries of later fields are unclear.
fn following_measurement(
    column: &str,
    start: usize,
) -> Option<(Range<usize>, &str, PrimitiveType)> {
    let tail = column.get(start..)?.trim_start();
    let start = column.len() - tail.len();
    let (typed, rest) = tail.split_once(char::is_whitespace)?;
    let value = match typed {
        "float" | "decimal" => PrimitiveType::Decimal,
        "int" | "integer" => PrimitiveType::Integer,
        _ => return None,
    };
    let (label, measured) = rest.split_once(" in ")?;
    let end = measured.find([',', '.']).unwrap_or(measured.len());
    let unit = &measured[..end];
    if label.trim().is_empty()
        || label.contains([',', ';', '.', ':', '='])
        || unit.is_empty()
        || !unit.chars().all(char::is_alphabetic)
    {
        return None;
    }
    let qualification = measured[end..].trim_start_matches(',').split('.').next()?;
    if label
        .split_whitespace()
        .chain(qualification.split(|c: char| !c.is_alphabetic()))
        .any(|word| {
            [
                "or",
                "if",
                "when",
                "optional",
                "unless",
                "except",
                "only",
                "example",
                "alternatively",
            ]
            .iter()
            .any(|cue| word.eq_ignore_ascii_case(cue))
        })
    {
        return None;
    }
    let meaningful = tail.len() - measured.len() + end;
    Some((start..start + meaningful, unit, value))
}

/// Keep the final operand when its ordinal omission clause and ordered
/// numeric declaration survive a rejected whole-tuple interpretation.
fn final_operand<'a>(
    column: &str,
    count: usize,
    index: usize,
    type_excerpt: usize,
    count_excerpt: usize,
    passages: impl Iterator<Item = (usize, &'a str)>,
) -> Option<String> {
    if index.checked_add(1) != Some(count) {
        return None;
    }
    let types = indexed_numeric_fields(column)?;
    if types.len() != count {
        return None;
    }
    let defaults: Vec<_> = passages
        .filter_map(|(id, text)| Some((id, text, final_default_clause(count, text)?)))
        .collect();
    let &(witness, text, value) = defaults.iter().min_by_key(|(_, text, _)| text.len())?;
    if defaults.iter().any(|(_, _, other)| *other != value) {
        return None;
    }
    let qualification =
        explicit_final_omission(count, type_excerpt, column, [(witness, text)].into_iter())?;
    let (_, tail) = column.rsplit_once(',')?;
    let tail = tail
        .trim_start()
        .strip_prefix("and ")
        .unwrap_or(tail.trim_start());
    let (ty, label) = tail.split_once(' ')?;
    numeric_slot(ty)?;
    let (name, _) = label.split_once(" in ")?;
    if name.is_empty() || !name.chars().all(|c| c.is_alphabetic() || c == ' ') {
        return None;
    }
    Some(
        serde_json::json!({"id":name.split_whitespace().collect::<Vec<_>>().join("_"),
        "at":index, "type":types[index], "values":[], "optional":true,
        "unit":qualification.units[index], "default":value,
        "evidence":[count_excerpt,type_excerpt,witness]})
        .to_string(),
    )
}

pub(in super::super) struct PositionCorrection {
    pub(in super::super) index: usize,
    pub(in super::super) id: String,
    pub(in super::super) field: Record,
    pub(in super::super) properties: Vec<&'static str>,
    source_context: String,
    pub(in super::super) context: String,
}

impl PositionCorrection {
    /// Build a narrower candidate from the original field. An unsuccessful
    /// combined review supplies no authority to alter any sibling property.
    pub(in super::super) fn single_property(
        &self,
        original: &Record,
        property: &str,
    ) -> Option<(Record, String)> {
        if self.properties.len() < 2 || !self.properties.contains(&property) {
            return None;
        }
        let mut field = original.clone();
        let Finding::ModelSupported {
            fact:
                Fact::Parameter {
                    value,
                    presence,
                    unit,
                    ..
                },
        } = &mut field.finding
        else {
            return None;
        };
        let Some(Fact::Parameter {
            value: revised_value,
            presence: revised_presence,
            unit: revised_unit,
            ..
        }) = self.field.finding.supported_fact()
        else {
            return None;
        };
        match property {
            "unit" => unit.clone_from(revised_unit),
            "value_domain" => value.clone_from(revised_value),
            "outgoing_presence" => presence.clone_from(revised_presence),
            _ => return None,
        }
        field.evidence.extend(self.field.evidence.iter().cloned());
        let context = format!(
            "{}\n{}",
            self.source_context,
            serde_json::json!({
                "position":self.index, "prior":original, "proposal":field,
                "property_to_adjudicate":property
            })
        );
        Some((field, context))
    }
}

impl Offer<'_> {
    /// Re-evaluate the individual properties of already-bound scalar fields.
    /// A complete numeric column and a distinct omission clause provide a
    /// proposal. Only the subsequent independent review may change a record.
    pub(in super::super) fn position_corrections(
        &self,
        prior: &Review,
        count_span: &Range<usize>,
        column: &Range<usize>,
        units: Option<&message_payload_quality::UnitConflict<'_>>,
        source_marks_optional: impl Fn(usize) -> bool,
    ) -> Vec<PositionCorrection> {
        let subject = self.subject();
        if prior
            .records
            .contains_key(&format!("{subject}:payload_contract"))
            || prior
                .records
                .contains_key(&format!("{subject}:payload_alternatives"))
        {
            return Vec::new();
        }
        let Some(count) = self
            .source
            .get(count_span.clone())
            .and_then(|s| s.trim().parse::<usize>().ok())
        else {
            return Vec::new();
        };
        let Some(types) = self
            .source
            .get(column.clone())
            .and_then(declared_numeric_types)
            .filter(|types| types.len() == count)
        else {
            return Vec::new();
        };
        let scope = self.recovery_scope(prior);
        let covering = |span: &Range<usize>| {
            scope
                .iter()
                .filter(|id| span_contains(&self.excerpts[*id], span))
                .min_by_key(|id| self.excerpts[*id].len())
                .cloned()
        };
        let (Some(count_id), Some(column_id)) = (covering(count_span), covering(column)) else {
            return Vec::new();
        };
        let mut omission = scope
            .iter()
            .filter_map(|id| {
                let quote = &self.source[self.excerpts[id].clone()];
                Some((id, final_default_clause(count, quote)?))
            })
            .collect::<Vec<_>>();
        omission.sort_by_key(|(id, _)| self.excerpts[*id].len());
        let final_omission = omission
            .first()
            .filter(|(_, first)| omission.iter().all(|(_, next)| next == first));
        let mut fields = BTreeMap::<usize, Vec<&String>>::new();
        for (id, record) in &prior.records {
            if let Some(Fact::Parameter {
                message, binding, ..
            }) = record.finding.supported_fact()
            {
                if message != &subject {
                    continue;
                }
                let Binding::Position { index } = binding else {
                    return Vec::new();
                };
                fields.entry(*index).or_default().push(id);
            }
        }
        let mut work = Vec::new();
        for (index, ids) in fields {
            let ([id], Some(declared)) = (ids.as_slice(), types.get(index)) else {
                continue;
            };
            let mut field = prior.records[*id].clone();
            let Finding::ModelSupported {
                fact:
                    Fact::Parameter {
                        value,
                        presence,
                        default,
                        unit,
                        ..
                    },
            } = &mut field.finding
            else {
                continue;
            };
            if !matches!(presence, Presence::Required {} | Presence::Optional {}) {
                continue;
            }
            let mut properties = Vec::new();
            if value != declared
                && matches!(
                    value,
                    ValueType::LogicalInteger {}
                        | ValueType::LogicalDecimal {}
                        | ValueType::LogicalText {}
                )
                && default
                    .as_ref()
                    .is_none_or(|d| declared.contains_literal(d))
            {
                *value = declared.clone();
                properties.push("value_domain");
            }
            if let Some(conflict) = units.filter(|c| c.fields.contains(id.as_str())) {
                *unit = conflict.documented_unit.map(str::to_owned);
                field.evidence.extend(conflict.evidence.iter().cloned());
                properties.push("unit");
            }
            if let Some((witness, _)) = final_omission
                && index + 1 < count
                && !source_marks_optional(index)
                && matches!(presence, Presence::Optional {})
                && default.is_none()
            {
                *presence = Presence::Required {};
                field.evidence.insert((*witness).clone());
                properties.push("outgoing_presence");
            }
            if properties.is_empty() {
                continue;
            }
            field.evidence.extend([count_id.clone(), column_id.clone()]);
            let source_context = self.context(Some(&scope));
            let context = format!(
                "{source_context}\n{}",
                serde_json::json!({
                    "position":index,"field_count_cell":self.source[count_span.clone()],
                    "ordered_type_cell":self.source[column.clone()], "prior":prior.records[*id],
                    "proposal":field,"properties_to_adjudicate":properties
                })
            );
            work.push(PositionCorrection {
                index,
                id: (*id).clone(),
                field,
                properties,
                context,
                source_context,
            });
        }
        work
    }

    pub(in super::super) fn missing_positions(
        &self,
        prior: &Review,
        count: usize,
    ) -> BTreeSet<usize> {
        let subject = self.subject();
        if !matches!(
            prior
                .records
                .get(&format!("{subject}:operative"))
                .and_then(|r| r.finding.supported_fact()),
            Some(Fact::OperativeDefinition { .. })
        ) || prior
            .records
            .contains_key(&format!("{subject}:payload_contract"))
            || prior
                .records
                .contains_key(&format!("{subject}:payload_alternatives"))
        {
            return BTreeSet::new();
        }
        let mut missing: BTreeSet<_> = (0..count).collect();
        for record in prior.records.values() {
            if let Some(Fact::Parameter {
                message,
                binding: Binding::Position { index },
                ..
            }) = record.finding.supported_fact()
                && message == &subject
            {
                missing.remove(index);
            }
        }
        missing
    }

    pub(in super::super) fn measured_prefix_length(
        &self,
        count_span: &Range<usize>,
        column: &Range<usize>,
    ) -> usize {
        self.source
            .get(count_span.clone())
            .and_then(|count| count.trim().parse::<usize>().ok())
            .zip(self.source.get(column.clone()))
            .map_or(0, |(n, cell)| measurement_prefix(cell, n).len())
    }

    pub(in super::super) fn position_task(
        &self,
        prior: &Review,
        index: usize,
        count: usize,
        count_span: &Range<usize>,
        column: &Range<usize>,
    ) -> Option<PositionTask> {
        let scope = self.recovery_scope(prior);
        let ordered = self.ordered();
        let citation = |span| {
            ordered
                .iter()
                .enumerate()
                .filter(|(_, (id, outer))| scope.contains(*id) && span_contains(outer, span))
                .min_by_key(|(_, (_, outer))| outer.len())
                .map(|(i, _)| i + 1)
        };
        let column_number = citation(column)?;
        let source_column = self.source.get(column.clone())?;
        let count_number = citation(count_span)?;
        let source_proposal = labelled_position(source_column, count, index)
            .map(|(id, value)| {
                serde_json::json!({"id":id, "at":index, "type":value, "values":[],
                "optional":false, "unit":null, "default":null,
                "evidence":[count_number, column_number]})
                .to_string()
            })
            .or_else(|| {
                final_operand(
                    source_column,
                    count,
                    index,
                    column_number,
                    count_number,
                    ordered
                        .iter()
                        .enumerate()
                        .filter(|(_, (id, _))| scope.contains(*id))
                        .map(|(i, (_, span))| (i + 1, &self.source[(*span).clone()])),
                )
            });
        let printed = self
            .source
            .get(count_span.clone())?
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|&n| n == count && index < n)
            .and_then(|_| measurement_prefix(source_column, count).get(index).copied());
        let measured_prefix = source_proposal.is_none() && printed.is_some();
        let source_proposal = source_proposal.or_else(|| {
            let (_,unit,kind)=printed?;
            Some(serde_json::json!({"id":format!("position_{}",index+1),"at":index,"type":kind,"unit":unit,
                "optional":false,"default":null,"values":[],"evidence":[count_number,column_number]}).to_string())
        });
        let context = format!(
            "{}\n{}",
            self.context(Some(&scope)),
            serde_json::json!({"position":index,"count_cell":self.source.get(count_span.clone())?,"field_column":source_column,"original_count_excerpt":count_number,"original_type_excerpt":citation(column)?})
        );
        let context = if let Some((clause, _, _)) = printed.filter(|_| measured_prefix) {
            format!(
                "{context}\n{}",
                serde_json::json!({"original_measurement_clause":clause,"operand_number_counted_from_one":index+1})
            )
        } else {
            context
        };
        (context.len() <= 20_000).then_some(PositionTask {
            index,
            context,
            column: column_number,
            measured_prefix,
            prior_field: None,
            source_proposal,
            scope,
        })
    }

    pub(in super::super) fn joined_position_task(
        &self,
        prior: &Review,
        index: usize,
        entry: &super::super::super::message_fragments::Entry<'_>,
    ) -> Option<PositionTask> {
        if entry.qualified_count() {
            return None;
        }
        let field = entry.fields.get(index)?;
        let mut task = self.position_task(
            prior,
            index,
            entry.count,
            &entry.cells.get(1)?.span,
            &field.declaration,
        )?;
        let scope = &task.scope;
        let ordered = self.ordered();
        let citations: Vec<_> = field
            .evidence
            .iter()
            .chain(std::iter::once(&entry.cells[1].span))
            .map(|witness| {
                ordered
                    .iter()
                    .position(|(id, span)| scope.contains(*id) && *span == witness)
                    .map(|i| i + 1)
            })
            .collect::<Option<_>>()?;
        let kind = match field.kind.to_ascii_lowercase().as_str() {
            "int" | "integer" => Some("integer"),
            "float" | "decimal" => Some("decimal"),
            "string" | "text" if !field.alternatives.is_empty() => Some("enumeration"),
            _ => None,
        };
        let hypothesis = kind.map(|kind| {
            serde_json::json!({"id":field.label.replace(' ',"_"),"at":index,
            "type":kind,"values":field.alternatives,"unit":field.unit,"optional":false,
            "default":null,"evidence":citations})
            .to_string()
        });
        let anchor = self.fragment_contexts.iter().find(|(anchor, _)| {
            prior
                .records
                .get(&format!("{}:operative", self.subject()))
                .is_some_and(|r| r.evidence.contains(*anchor))
        })?;
        let mut existing = prior.records.iter().filter(|(_,r)| matches!(r.finding.supported_fact(),
            Some(Fact::Parameter {message,binding:Binding::Position{index:n},..}) if *n==index && message==&self.subject()));
        if let Some((id, previous)) = existing.next() {
            if existing.next().is_some()
                || !matches!(&previous.finding,Finding::ModelSupported{
                fact:Fact::Parameter{unit,presence:Presence::Required{}|Presence::Optional{},default:None,..}
            } if unit.is_none() || field.unit.is_some())
            {
                return None;
            }
            task.prior_field = Some(id.clone());
        }
        task.context = serde_json::json!({
            "original_definition":anchor.1,
            "existing_field_to_recheck":task.prior_field.as_ref().and_then(|id| prior.records.get(id)),
            "operand_number_counted_from_one":index+1,
            "operand_declaration":self.source.get(field.declaration.clone())?,
            "printed_count_and_first_operand":self.source.get(entry.cells[1].span.clone())?,
            "numbered_evidence":ordered.iter().enumerate().filter(|(i,_)|citations.contains(&(i+1)))
                .map(|(i,(_,span))|serde_json::json!({"n":i+1,"text": self.source.get((*span).clone())})).collect::<Vec<_>>(),
        }).to_string();
        task.source_proposal = hypothesis;
        (task.context.len() <= 20_000).then_some(task)
    }

    /// Reuse a wide initial draft only as a source of hypotheses for the
    /// existing counted-position review. An oversized aggregate stays open.
    pub(super) fn wide_position_drafts(&self, fields: &mut [Field]) -> BTreeMap<usize, String> {
        let mut drafts = BTreeMap::new();
        let Some((count, _, _)) = &self.counted_positions else {
            return drafts;
        };
        if fields.len() <= MAX_FIELDS_PER_PAYLOAD_REVIEW {
            return drafts;
        }
        let mut seen_names = BTreeSet::new();
        let mut repeated_names = BTreeSet::new();
        for field in fields.iter() {
            if !seen_names.insert(field.id.clone()) {
                repeated_names.insert(field.id.clone());
            }
        }
        let mut ambiguous = BTreeSet::new();
        for field in fields {
            let FieldBinding::Position(index) = field.at else {
                continue;
            };
            if index >= (*count).min(MAX_FIELDS_PER_PAYLOAD_REVIEW) {
                continue;
            }
            if repeated_names.contains(&field.id) {
                ambiguous.insert(index);
                continue;
            }
            field.unit = field.unit.take().filter(|unit| !unit.trim().is_empty());
            if drafts
                .insert(index, serde_json::json!(field).to_string())
                .is_some()
            {
                ambiguous.insert(index);
            }
        }
        drafts.retain(|index, _| !ambiguous.contains(index));
        drafts
    }

    pub(super) fn review_wide_positions<E>(
        &self,
        review: &mut Review,
        drafts: BTreeMap<usize, String>,
        proposed_count: usize,
        profile: &str,
        ask: &mut impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<(), E> {
        let Some((count, count_span, column)) = &self.counted_positions else {
            return Ok(());
        };
        let mut retained = 0;
        for (index, draft) in drafts {
            let Some(task) = self.position_task(review, index, *count, count_span, column) else {
                continue;
            };
            let Ok(field) = parse_stage_response(&draft) else {
                continue;
            };
            let Ok((candidate, proposal)) = self.prepare_positional_field(&task, review, field)
            else {
                continue;
            };
            let context = task.review_context(&proposal);
            let reply = ask(WIDE_REVIEW, &context)?;
            let mut assessment = Assessment {
                position: index,
                proposal,
                numbered_evidence: task.numbered_evidence(self),
                reply,
                inference_profile: profile.to_owned(),
                binding: String::new(),
            };
            let Some(decision) = assessment.decision() else {
                continue;
            };
            assessment.binding = assessment.binding(&self.subject(), &task, &context);
            if decision.entailed {
                *review = candidate;
                retained += 1;
            }
            review.position_reviews.push(assessment);
        }
        if retained > 0 {
            record_issue(
                &mut review.records,
                &self.subject(),
                "payload",
                &format!(
                    "The proposed {proposed_count} fields exceed the per-review limit of {MAX_FIELDS_PER_PAYLOAD_REVIEW}. Independently verified {retained} positional fields without establishing exhaustive outgoing payload semantics"
                ),
            );
        }
        Ok(())
    }

    pub(in super::super) fn validate_position_reviews(
        &self,
        assessments: &[Assessment],
        records: &BTreeMap<String, Record>,
    ) -> Result<(), String> {
        let subject = self.subject();
        let operative = format!("{subject}:operative");
        let invalid = || format!("Invalid positional review for {subject}");
        let (count, count_span, column) = self.counted_positions.as_ref().ok_or_else(invalid)?;
        let prior = Review {
            fingerprint: self.fingerprint(),
            records: BTreeMap::from([(
                operative.clone(),
                records.get(&operative).ok_or_else(invalid)?.clone(),
            )]),
            position_reviews: Vec::new(),
        };
        let mut positions = BTreeSet::new();
        for assessment in assessments {
            let index = assessment.position;
            if !positions.insert(index) || assessment.inference_profile.is_empty() {
                return Err(invalid());
            }
            let task = self
                .position_task(&prior, index, *count, count_span, column)
                .ok_or_else(invalid)?;
            let (candidate, normalized) = self
                .prepare_positional_field(&task, &prior, assessment.proposal.clone())
                .map_err(|_| invalid())?;
            if normalized != assessment.proposal
                || assessment.numbered_evidence != task.numbered_evidence(self)
                || assessment.binding
                    != assessment.binding(&subject, &task, &task.review_context(&normalized))
            {
                return Err(invalid());
            }
            let (id, claim) = candidate.records.iter().find(|(_, r)| matches!(
                r.finding.supported_fact(), Some(Fact::Parameter { binding: Binding::Position { index: n }, .. }) if *n == index
            )).ok_or_else(invalid)?;
            if assessment.decision().ok_or_else(invalid)?.entailed {
                if records.get(id) != Some(claim) {
                    return Err(format!("Accepted positional review differs from {id}"));
                }
            } else if let Some(reason) = records
                .values()
                .find_map(|record| self.denied_position_issue(record, claim, &task))
            {
                return Err(format!("{reason} for {subject} at {index}"));
            }
        }
        Ok(())
    }

    // A negative receipt covers one proposal. Keep a later occurrence available
    // for independent support, while applying the ordinary unit-witness rule to
    // revised citations taken entirely from the already inspected source window.
    fn denied_position_issue(
        &self,
        record: &Record,
        claim: &Record,
        task: &PositionTask,
    ) -> Option<&'static str> {
        if record.finding != claim.finding {
            return None;
        }
        if record.evidence == claim.evidence {
            return Some("Rejected positional proposal published");
        }
        if !record.evidence.is_subset(&task.scope) {
            return None;
        }
        // Appending context already offered in the denied review is a revised
        // proposal. A separate affirmative assessment can bind that revision.
        if claim.evidence.is_subset(&record.evidence) {
            return Some("Extended positional citations have no affirmative review");
        }
        let Some(Fact::Parameter {
            unit: Some(unit), ..
        }) = claim.finding.supported_fact()
        else {
            return None;
        };
        let unit_witnessed = record.evidence.iter().any(|id| {
            self.excerpts
                .get(id)
                .and_then(|span| self.source.get(span.clone()))
                .is_some_and(|quote| contains_token(quote, unit))
        });
        (!unit_witnessed).then_some("Revised positional citations lack a unit witness")
    }

    pub(in super::super) fn positional_field(
        &self,
        task: &PositionTask,
        prior: &Review,
        answer: &str,
    ) -> Result<(Review, String), &'static str> {
        let (candidate, field) =
            self.prepare_positional_field(task, prior, parse_stage_response(answer)?)?;
        Ok((candidate, task.review_context(&field)))
    }

    fn prepare_positional_field(
        &self,
        task: &PositionTask,
        prior: &Review,
        mut field: Field,
    ) -> Result<(Review, Field), &'static str> {
        if !matches!(field.at,FieldBinding::Position(n) if n==task.index)
            || field.condition.is_some()
        {
            return Err("unbound_positional_proposal");
        }
        let ordered = self.ordered();
        let cited = |n: usize| {
            let (id, span) = ordered.get(n.checked_sub(1)?)?;
            task.scope
                .contains(*id)
                .then(|| &self.source[(*span).clone()])
        };
        if field.evidence.is_empty() || field.evidence.iter().any(|n| cited(*n).is_none()) {
            return Err("invalid_positional_source_locator");
        }
        field.evidence.insert(task.column);
        let quotes = field
            .evidence
            .iter()
            .filter_map(|n| cited(*n))
            .collect::<Vec<_>>();
        let witnesses = |value: &str| quotes.iter().any(|quote| contains_token(quote, value));
        let valid_default = field.default.as_ref().is_none_or(|default| {
            field.optional
                && (witnesses(&default.spelling())
                    || matches!(default, Scalar::Integer(value)
                        if quotes.iter().any(|quote| witnessed_numeric_default(quote, *value))))
        });
        if !valid_default
            || field
                .unit
                .as_deref()
                .is_some_and(|unit| unit.trim().is_empty() || !witnesses(unit))
            || field
                .values
                .iter()
                .any(|value| !witnesses(&value.spelling()))
        {
            return Err("positional_qualification_without_source_witness");
        }
        let subject = self.subject();
        if local_id(&subject, &field.id).is_none()
            || !quotes.iter().any(|quote| {
                quote
                    .to_lowercase()
                    .contains(&field.id.replace('_', " ").to_lowercase())
            })
        {
            field.id = format!("position_{}", task.index + 1);
        }
        let id = local_id(&subject, &field.id).ok_or("invalid_positional_identity")?;
        if prior.records.contains_key(&id) && task.prior_field.as_ref() != Some(&id) {
            return Err("ambiguous_positional_identity");
        }
        field.normalize_closed_domain();
        let operative = &prior.records[&format!("{subject}:operative")].evidence;
        let proof = ordered
            .iter()
            .enumerate()
            .filter(|(_, (id, _))| operative.contains(*id))
            .map(|(i, _)| i + 1)
            .collect();
        let accepted = [field.id.clone()].into();
        let records = self.finish(
            Proposal {
                operative: proof,
                payload: PayloadCoverage::Partial,
                fields: vec![field.clone()],
                rule: None,
                gate: None,
                blank_terminator: None,
                fields_well_formed: true,
            },
            Decision {
                operative: true,
                complete_payload: false,
                accepted,
            },
        );
        let record = records
            .get(&id)
            .filter(|record| {
                matches!(
                    record.finding.supported_fact(),
                    Some(Fact::Parameter { binding: Binding::Position { index }, .. })
                        if *index == task.index
                )
            })
            .ok_or("positional_field_not_supported")?;
        let mut candidate = prior.clone();
        let mut revised = record.clone();
        let id = task.prior_field.as_ref().unwrap_or(&id);
        if let Some(original) = prior.records.get(id) {
            // Keep the existing identity for dependencies and retain the original citations.
            revised.evidence.extend(original.evidence.iter().cloned());
        }
        candidate.records.insert(id.clone(), revised);
        Ok((candidate, field))
    }
}

#[cfg(test)]
#[path = "../../../../../tests/workflows/message_formalization/position_test.rs"]
mod tests;
