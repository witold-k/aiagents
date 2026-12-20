// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Independently recover one operand from an owned, counted type column.

use super::*;

pub(in super::super) const EXTRACT: &str = r#"Read the marked count and ordered field column with the surrounding original definition. Extract only the indicated zero-based positional operand, if the sender's declaration actually establishes it. A count alone does not distinguish a named key from a position. Return {"id":"source_label","at":0,"type":"integer","values":[],"unit":null,"optional":false,"default":null,"evidence":[1]} using the actual position and original excerpt numbers. Use decimal, integer, text or enumeration, with all exact transmitted literals for a closed enumeration. Check any conditions, bounds, defaults, and the units of the value itself. Return null if absent, ambiguous, conditional, or subject to an unrepresentable restriction."#;
pub(in super::super) const REVIEW: &str = r#"Independently verify just this outgoing positional field. Read the original field column in wire order and check its actual position, full value domain (including all exact enumeration values or range restrictions), unit, mandatory or optional presence, and effective default on omission. A descriptive label is not a wire value. Reject an ungrounded label, a mistaken index, a missing condition, or an incomplete domain. Other fields and exhaustive coverage are reviewed separately. Reply exactly {"entailed":true} or {"entailed":false}."#;

pub(in super::super) struct PositionTask {
    pub(in super::super) index: usize,
    pub(in super::super) context: String,
    scope: BTreeSet<String>,
    column: usize,
    pub(in super::super) source_proposal: Option<String>,
}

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

impl Offer<'_> {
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
        let context = format!(
            "{}\n{}",
            self.context(Some(&scope)),
            serde_json::json!({"position":index,"count_cell":self.source.get(count_span.clone())?,"field_column":source_column,"original_count_excerpt":count_number,"original_type_excerpt":citation(column)?})
        );
        (context.len() <= 20_000).then_some(PositionTask {
            index,
            context,
            column: column_number,
            source_proposal,
            scope,
        })
    }

    pub(in super::super) fn positional_field(
        &self,
        task: &PositionTask,
        prior: &Review,
        answer: &str,
    ) -> Result<(Review, String), &'static str> {
        let mut field: Field = parse_stage_response(answer)?;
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
        if prior.records.contains_key(&id) {
            return Err("ambiguous_positional_identity");
        }
        field.normalize_closed_domain();
        let context = format!(
            "{}\nProposed field: {}",
            task.context,
            serde_json::json!(field)
        );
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
                fields: vec![field],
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
        candidate.records.insert(id, record.clone());
        Ok((candidate, context))
    }
}
