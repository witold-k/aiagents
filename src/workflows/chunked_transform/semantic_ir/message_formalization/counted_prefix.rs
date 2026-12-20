// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Candidate positional fields from a counted type column in an owned row.
use super::*;

pub(in super::super) struct CountedPrefix<'a> {
    fields: Vec<(String, ValueType, &'a str)>,
    pub(in super::super) exact: bool,
    witnesses: [&'a Range<usize>; 2],
}

impl<'a> CountedPrefix<'a> {
    pub(in super::super) fn read(
        heading: &str,
        count: &str,
        count_span: &'a Range<usize>,
        text: &'a str,
        fields_span: &'a Range<usize>,
    ) -> Option<Self> {
        let (size, exact) = if let Ok(size) = count.trim().parse::<usize>() {
            (size, true)
        } else if let Some(message_payload_cardinality::Bound::Minimum(size)) =
            message_payload_cardinality::count_cell(heading, count)
        {
            (size, false)
        } else {
            return None;
        };
        if !(1..=8).contains(&size) {
            return None;
        }
        let text = text.trim();
        let marker = ["float ", "decimal ", "int ", "integer "]
            .into_iter()
            .find(|marker| text.starts_with(marker))?;
        let kind = if matches!(marker, "float " | "decimal ") {
            ValueType::LogicalDecimal {}
        } else {
            ValueType::LogicalInteger {}
        };
        let text = text.strip_prefix(marker)?;
        let text = if exact {
            text
        } else {
            text.strip_suffix("(Optional)").unwrap_or(text)
        };
        let mut fields = Vec::new();
        for part in text.split(marker) {
            let part = part
                .trim()
                .strip_suffix(" and")
                .unwrap_or(part.trim())
                .trim();
            let (label, unit) = if let Some((label, rest)) = part.split_once('(') {
                let (unit, qualifier) = rest.split_once(')')?;
                // Converted cells can append a sentence directly after the final unit.
                if !qualifier.is_empty()
                    && (fields.len() + 1 != size
                        || !qualifier.starts_with(|c: char| c.is_ascii_uppercase())
                        || !qualifier.ends_with('.'))
                {
                    return None;
                }
                (label, unit)
            } else {
                part.rsplit_once(',')?
            };
            let label = label.trim();
            let unit = unit.trim();
            if label.is_empty()
                || label.len() > 48
                || !label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b' ' | b'_' | b'-'))
                || label.split_whitespace().any(|w| {
                    matches!(
                        w.to_ascii_lowercase().as_str(),
                        "or" | "if" | "optional" | "reserved" | "and"
                    )
                })
                || unit.is_empty()
                || unit.len() > 24
                || !unit
                    .bytes()
                    .all(|c| c.is_ascii_alphabetic() || matches!(c, b'/' | b'%'))
            {
                return None;
            }
            let name = label
                .split_whitespace()
                .collect::<Vec<_>>()
                .join("_")
                .to_ascii_lowercase();
            fields.push((name, kind.clone(), unit));
        }
        if fields.len() != size
            || fields
                .iter()
                .map(|(name, _, _)| name)
                .collect::<BTreeSet<_>>()
                .len()
                != size
        {
            return None;
        }
        Some(Self {
            fields,
            exact,
            witnesses: [count_span, fields_span],
        })
    }
}

impl Offer<'_> {
    pub(in super::super) fn counted_position_candidate(
        &self,
        prior: &Review,
        prefix: &CountedPrefix<'_>,
    ) -> Option<(Review, String)> {
        let subject = self.subject();
        let operative = format!("{subject}:operative");
        prior.records.get(&operative)?.finding.supported_fact()?;
        if prior
            .records
            .contains_key(&format!("{subject}:payload_contract"))
            || prior
                .records
                .contains_key(&format!("{subject}:payload_alternatives"))
        {
            return None;
        }
        let scope = self.recovery_scope(prior);
        let proofs: BTreeSet<_> = prefix
            .witnesses
            .iter()
            .map(|witness| {
                scope
                    .iter()
                    .filter(|id| span_contains(&self.excerpts[*id], witness))
                    .min_by_key(|id| self.excerpts[*id].len())
                    .cloned()
            })
            .collect::<Option<_>>()?;
        let mut positions = BTreeMap::new();
        for (id, record) in &prior.records {
            if let Some(Fact::Parameter {
                message, binding, ..
            }) = record.finding.supported_fact()
            {
                if message != &subject {
                    return None;
                }
                match binding {
                    Binding::Position { index }
                        if *index < prefix.fields.len() && !positions.contains_key(index) =>
                    {
                        positions.insert(*index, id);
                    }
                    Binding::Key { .. } if !prefix.exact => {}
                    _ => return None,
                }
            }
        }
        // An exact owned count and type column can ground the first field even
        // when a whole-payload proposal recovered no positions. A minimum
        // alone cannot establish that the remaining layout is unconditional.
        if (positions.is_empty() && (!prefix.exact || self.variant_offer(prior).is_some()))
            || (prefix.exact && !self.named_cells.is_empty())
            || (!prefix.exact && self.named_cells.is_empty())
        {
            return None;
        }
        let mut candidate = prior.clone();
        let mut audited_fields = Vec::new();
        for (index, (name, kind, source_unit)) in prefix.fields.iter().enumerate() {
            let id = if let Some(id) = positions.get(&index) {
                let record = candidate.records.get_mut(*id)?;
                let Finding::ModelSupported {
                    fact:
                        Fact::Parameter {
                            unit,
                            value,
                            presence,
                            default,
                            ..
                        },
                } = &mut record.finding
                else {
                    return None;
                };
                if value != kind
                    || default.is_some()
                    || !matches!(presence, Presence::Required {} | Presence::Optional {})
                    || unit.as_deref().is_some_and(|prior| prior != *source_unit)
                {
                    return None;
                }
                if unit.is_none() || matches!(presence, Presence::Optional {}) {
                    *unit = Some(source_unit.to_string());
                    *presence = Presence::Required {};
                    record.evidence.extend(proofs.clone());
                }
                (*id).clone()
            } else {
                let id = local_id(&subject, name)?;
                if candidate.records.contains_key(&id) {
                    return None;
                }
                candidate.records.insert(
                    id.clone(),
                    Record {
                        requires: BTreeSet::from([subject.clone(), operative.clone()]),
                        evidence: proofs.clone(),
                        finding: Finding::ModelSupported {
                            fact: Fact::Parameter {
                                message: subject.clone(),
                                binding: Binding::Position { index },
                                value: kind.clone(),
                                presence: Presence::Required {},
                                unit: Some(source_unit.to_string()),
                                default: None,
                            },
                        },
                    },
                );
                id
            };
            audited_fields.push(serde_json::json!({"position":index,"source_label":name,"record":candidate.records[&id]}));
        }
        let context = format!(
            "{}\n{}",
            self.context(Some(&scope)),
            serde_json::json!({
                "count_cell":self.source.get(prefix.witnesses[0].clone())?,
                "field_cell":self.source.get(prefix.witnesses[1].clone())?,
                "proposed_positions":audited_fields
            })
        );
        (context.len() <= 20_000).then_some((candidate, context))
    }
}
