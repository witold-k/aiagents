// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Cross-check a braced wire domain against literal definitions in the
//! neighboring description column of the same owned physical rows.

use super::*;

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
    pub(super) fn described_key_domains(
        &self,
        message: &MessageProjection,
    ) -> BTreeMap<&'a str, Vec<DomainWitness<'a>>> {
        let known = self.named_slots(message);
        let rows: Vec<_> = self.payload_rows(message).collect();
        let mut domains = BTreeMap::<_, Vec<_>>::new();
        for (start, row) in rows.iter().enumerate() {
            for binding in &row.cells {
                let Some((key, rhs)) = binding.quote.trim().split_once('=') else {
                    continue;
                };
                if !known.contains(key) {
                    continue;
                }
                let Some(description) = row
                    .cells
                    .iter()
                    .find(|c| c.column != binding.column && c.quote.contains(&format!("({key})")))
                else {
                    continue;
                };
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
                            .split_once(&format!("({key})"))
                            .map(|(_, tail)| tail)
                            .unwrap_or_default()
                    } else {
                        cell.quote
                    };
                    let assignment = printed.split_once('=').and_then(|(lhs, meaning)| {
                        let lhs = lhs.rsplit(',').next()?.trim();
                        (!meaning.trim().is_empty()
                            && !lhs.is_empty()
                            && lhs
                                .chars()
                                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-')))
                        .then_some(lhs)
                    });
                    if let Some(literal) = assignment {
                        if assignments.insert(literal, cell.span).is_some() {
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
                entries.push(DomainWitness { values: wire, span });
                for span in std::iter::once(binding.span).chain(assignments.values().copied()) {
                    entries.push(DomainWitness {
                        values: names.clone(),
                        span,
                    });
                }
            }
        }
        domains
    }
}
