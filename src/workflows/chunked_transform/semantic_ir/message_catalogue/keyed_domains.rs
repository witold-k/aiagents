// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Cross-check a braced wire domain against literal definitions in the
//! neighboring description column of the same owned physical rows.

use super::*;

pub(super) fn complete_meanings(
    values: &BTreeSet<&str>,
    witnesses: &[DomainWitness<'_>],
) -> Option<(BTreeMap<String, String>, BTreeSet<String>)> {
    let mut labels = BTreeMap::new();
    let mut evidence = BTreeSet::new();
    for witness in witnesses {
        let Some((literal, label)) = witness.assignment else {
            continue;
        };
        if labels
            .insert(literal, label)
            .is_some_and(|earlier| earlier != label)
        {
            return None;
        }
        evidence.insert(message_formalization::evidence_id(witness.span));
    }
    labels.keys().copied().eq(values.iter().copied()).then(|| {
        (
            labels
                .into_iter()
                .map(|(value, label)| (value.to_owned(), label.to_owned()))
                .collect(),
            evidence,
        )
    })
}

fn alternatives(text: &str) -> Option<BTreeSet<&str>> {
    let (intro, tail) = text.trim().split_once('{')?;
    let (keyword, placeholder) = intro.trim().split_once(' ')?;
    let (name, tail_intro) = placeholder.trim().strip_prefix('\'')?.split_once('\'')?;
    if !keyword.eq_ignore_ascii_case("where")
        || name.is_empty()
        || !tail_intro
            .trim()
            .trim_end_matches([',', ':'])
            .trim_end()
            .eq_ignore_ascii_case("may be")
    {
        return None;
    }
    let (items, suffix) = tail.split_once('}')?;
    if !suffix.trim().is_empty() {
        return None;
    }
    let parts: Vec<_> = items.split(',').map(str::trim).collect();
    let literals: BTreeSet<_> = parts.iter().copied().collect();
    (literals.len() >= 2
        && literals.len() == parts.len()
        && literals.iter().all(|word| {
            !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
        }))
    .then_some(literals)
}

impl<'a> Catalogue<'a> {
    /// Field lists sometimes place several literal assignments in a single
    /// cell. Resolve each wire name against its own description in the same
    /// physical row. Two printed lists provide separate source witnesses.
    pub(super) fn paired_braced_domains(
        &self,
        message: &MessageProjection,
    ) -> BTreeMap<&'a str, Vec<DomainWitness<'a>>> {
        let mut domains = BTreeMap::<_, Vec<_>>::new();
        for row in self.payload_rows(message) {
            if !row
                .cells
                .iter()
                .any(|cell| cell.quote.contains('=') && cell.quote.contains('{'))
            {
                continue;
            }
            let Some([_, _, _, fields]) = self.count_and_field_cells(row) else {
                continue;
            };
            if fields.quote.to_ascii_lowercase().contains("example") {
                continue;
            }
            for (key, wire) in message_formalization::keyed_enumerations(fields.quote) {
                let marker = format!("({key})");
                for description in row.cells.iter().filter(|c| c.column != fields.column) {
                    let mut mentions = description.quote.match_indices(&marker);
                    let Some((at, _)) = mentions.next() else {
                        continue;
                    };
                    if mentions.next().is_some()
                        || description.quote[..at]
                            .to_ascii_lowercase()
                            .contains("example")
                    {
                        continue;
                    }
                    let tail = &description.quote[at + marker.len()..];
                    let Some((intro, rest)) = tail.split_once('{') else {
                        continue;
                    };
                    let lower = intro.to_ascii_lowercase();
                    if intro.contains(['(', ')', '{', '}', '=', '\n'])
                        || lower.len() > 240
                        || [
                            "example",
                            "such as",
                            "including",
                            "include",
                            "among",
                            "not limited",
                            "e.g.",
                        ]
                        .iter()
                        .any(|cue| lower.contains(cue))
                    {
                        continue;
                    }
                    let Some((choices, _)) = rest.split_once('}') else {
                        continue;
                    };
                    let Some(listed) = message_formalization::braced_literals(choices) else {
                        continue;
                    };
                    // Both a local name and a literal inventory are needed to
                    // distinguish an operand declaration from a prose example.
                    domains.entry(key).or_default().extend([
                        DomainWitness {
                            values: wire.clone(),
                            span: fields.span,
                            assignment: None,
                        },
                        DomainWitness {
                            values: listed,
                            span: description.span,
                            assignment: None,
                        },
                    ]);
                }
            }
        }
        domains
    }

    pub(super) fn described_key_domains(
        &self,
        message: &MessageProjection,
    ) -> BTreeMap<&'a str, Vec<DomainWitness<'a>>> {
        let known = self.named_slots(message);
        let rows: Vec<_> = self.payload_rows(message).collect();
        let mut domains = self.paired_braced_domains(message);
        for (start, row) in rows.iter().enumerate() {
            for binding in &row.cells {
                let Some((key, rhs)) = binding.quote.trim().split_once('=') else {
                    continue;
                };
                if !known.contains(key) {
                    continue;
                }
                let marker = format!("({key})");
                let mut descriptions = row
                    .cells
                    .iter()
                    .filter(|cell| cell.column != binding.column && cell.quote.contains(&marker));
                let Some(description) = descriptions.next() else {
                    continue;
                };
                let unique_description = descriptions.next().is_none()
                    && description.quote.match_indices(&marker).count() == 1
                    && !description.quote.to_ascii_lowercase().contains("example");
                // Alternative spellings recorded after this binding belong
                // only to consecutive rows in the same table and column.
                let mut assignments = BTreeMap::new();
                let mut declared = None;
                for (offset, candidate) in rows[start..].iter().enumerate() {
                    if candidate.table != row.table
                        || row.grid_row.checked_add(offset) != Some(candidate.grid_row)
                    {
                        break;
                    }
                    let Some(cell) = candidate
                        .cells
                        .iter()
                        .find(|c| c.column == description.column)
                    else {
                        break;
                    };
                    let printed = if offset == 0 {
                        cell.quote
                            .split_once(&marker)
                            .map(|(_, tail)| tail)
                            .unwrap_or_default()
                    } else {
                        cell.quote
                    };
                    let assignment = printed.split_once('=').and_then(|(lhs, meaning)| {
                        let literal = lhs.rsplit(',').next()?.trim();
                        let meaning = meaning.trim();
                        (!meaning.is_empty()
                            && !literal.is_empty()
                            && literal
                                .chars()
                                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-')))
                        .then_some((
                            literal,
                            (unique_description
                                && offset < binding.rowspan
                                && (offset == 0 || lhs.trim() == literal))
                                .then_some(meaning),
                        ))
                    });
                    if let Some((literal, meaning)) = assignment {
                        if assignments.insert(literal, (cell.span, meaning)).is_some() {
                            declared = None;
                            break;
                        }
                    } else if offset > 0 {
                        break;
                    }
                    let wire = if offset == 0 {
                        Some((rhs, binding))
                    } else {
                        candidate
                            .cells
                            .iter()
                            .find(|c| c.column == binding.column)
                            .map(|c| (c.quote, c))
                    };
                    if let Some((text, cell)) = wire
                        && let Some(literals) = alternatives(text)
                    {
                        if declared.is_some() {
                            declared = None;
                            break;
                        }
                        declared = Some((literals, cell.span));
                    }
                }
                let Some((wire, span)) = declared else {
                    continue;
                };
                let names: BTreeSet<_> = assignments.keys().copied().collect();
                if names.len() != wire.len()
                    || !names
                        .iter()
                        .all(|name| wire.iter().any(|token| token.eq_ignore_ascii_case(name)))
                {
                    continue;
                }
                // Differing case is retained as two original witnesses. The
                // existing conflict gate requires exact, case-sensitive equality.
                let entries = domains.entry(key).or_default();
                entries.push(DomainWitness {
                    values: wire,
                    span,
                    assignment: None,
                });
                entries.push(DomainWitness {
                    values: names.clone(),
                    span: binding.span,
                    assignment: None,
                });
                for (literal, (witness, meaning)) in assignments {
                    entries.push(DomainWitness {
                        values: names.clone(),
                        span: witness,
                        assignment: meaning
                            .filter(|_| span == binding.span)
                            .map(|meaning| (literal, meaning)),
                    });
                }
            }
        }
        domains
    }
}
