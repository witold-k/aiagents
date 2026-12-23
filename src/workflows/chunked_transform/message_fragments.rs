// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Retrieval of counted definitions in two collapsed catalogue columns.
//! All coordinates identify original cells. A match is a review candidate.

use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

#[derive(Clone, Debug, Serialize)]
pub(super) struct Cell<'a> {
    pub span: Range<usize>,
    pub quote: &'a str,
}

#[derive(Debug, Serialize)]
pub(super) struct Entry<'a> {
    pub selector: &'a str,
    pub count: usize,
    pub cells: Vec<Cell<'a>>,
    #[serde(skip)]
    descriptions: Vec<Cell<'a>>,
    pub frame: &'a str,
    pub fields: Vec<Field<'a>>,
}

pub(super) struct PositionalMeanings {
    pub labels: BTreeMap<String, String>,
    pub witnesses: Vec<Range<usize>>,
}

impl Entry<'_> {
    /// Bind an explicit list of glosses in the description column to the only
    /// closed positional domain in this entry. The wire literals and their
    /// human-readable glosses come from different original cells.
    pub(super) fn position_meanings(&self, index: usize) -> Option<PositionalMeanings> {
        let field = self.fields.get(index)?;
        let domain: BTreeSet<_> = field.alternatives.iter().copied().collect();
        if domain.len() < 2
            || domain.len() != field.alternatives.len()
            || self
                .fields
                .iter()
                .filter(|f| !f.alternatives.is_empty())
                .count()
                != 1
        {
            return None;
        }
        let start = self
            .descriptions
            .iter()
            .position(|c| domain.iter().any(|v| c.quote.contains(&format!("({v})"))))?;
        let cells = &self.descriptions[start..];
        let text = cells
            .iter()
            .map(|c| c.quote.trim())
            .collect::<Vec<_>>()
            .join(" ");
        if text.split(|c: char| !c.is_alphabetic()).any(|w| {
            [
                "not",
                "never",
                "unless",
                "if",
                "except",
                "example",
                "formerly",
                "previously",
                "alternatively",
            ]
            .iter()
            .any(|v| w.eq_ignore_ascii_case(v))
        }) {
            return None;
        }
        let mut rest = text.trim().trim_end_matches('.');
        let mut labels = BTreeMap::new();
        loop {
            let (left, tail) = rest.split_once('(')?;
            let (literal, tail) = tail.split_once(')')?;
            let label = if labels.is_empty() {
                // In a sentence the list can follow a colon or preposition.
                let label = left.rsplit_once(':').map_or(left, |(_, s)| s);
                [" on ", " at ", " for "]
                    .iter()
                    .filter_map(|prep| label.rsplit_once(prep).map(|(_, s)| s))
                    .min_by_key(|s| s.len())
                    .unwrap_or(label)
            } else {
                left
            }
            .trim();
            if !domain.contains(literal)
                || label.is_empty()
                || label.len() > 80
                || !label
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
                || labels
                    .insert(literal.to_owned(), label.to_owned())
                    .is_some()
            {
                return None;
            }
            if tail.trim().is_empty() {
                break;
            }
            let tail = tail.trim_start();
            rest = tail
                .strip_prefix(',')
                .map(str::trim_start)
                .map(|s| s.strip_prefix("or ").unwrap_or(s))
                .or_else(|| tail.strip_prefix("or "))?;
        }
        if labels.len() != domain.len() {
            return None;
        }
        let witnesses = field
            .evidence
            .iter()
            .cloned()
            .chain(cells.iter().map(|c| c.span.clone()))
            .collect();
        Some(PositionalMeanings { labels, witnesses })
    }

    /// A count alone cannot settle omission or conditional applicability.
    pub(super) fn qualified_count(&self) -> bool {
        self.cells.iter().any(|cell| {
            cell.quote.split(|c: char| !c.is_alphabetic()).any(|w| {
                [
                    "optional",
                    "unless",
                    "if",
                    "omitted",
                    "default",
                    "sometimes",
                    "except",
                ]
                .iter()
                .any(|q| w.eq_ignore_ascii_case(q))
            })
        })
    }
}

/// A proposed binding from the printed field column. The caller still
/// checks the declaration authority, position and qualifications independently.
#[derive(Debug, Serialize)]
pub(super) struct Field<'a> {
    pub kind: &'a str,
    pub label: &'a str,
    pub unit: Option<&'a str>,
    pub alternatives: Vec<&'a str>,
    pub declaration: Range<usize>,
    pub evidence: Vec<Range<usize>>,
}

fn operand<'a>(
    declaration: &Cell<'a>,
    text: &'a str,
    continuations: &[Cell<'a>],
    cells: &[Cell<'a>],
) -> Option<Field<'a>> {
    let (kind, body) = text.trim().split_once(char::is_whitespace)?;
    let mut label = body.trim();
    let mut unit = None;
    let mut alternatives = Vec::new();
    let mut evidence = vec![declaration.span.clone()];
    if let Some((name, choices)) = label.split_once(':') {
        label = name.trim();
        // Only a list closed by an explicit disjunction is a proposed closed domain.
        let mut words = choices.split_whitespace().chain(
            continuations
                .iter()
                .flat_map(|cell| cell.quote.split_whitespace()),
        );
        let mut closed = false;
        while let Some(word) = words.next() {
            if word == "or" {
                let last = words.next()?.trim_end_matches('.');
                if last.is_empty()
                    || !last
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
                {
                    break;
                }
                alternatives.push(last);
                closed = words.next().is_none_or(|next| next.starts_with('('));
                break;
            }
            let Some(literal) = word.strip_suffix(',') else {
                break;
            };
            if literal.is_empty()
                || !literal
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
            {
                break;
            }
            alternatives.push(literal);
        }
        if !closed || alternatives.len() < 2 {
            alternatives.clear()
        } else {
            evidence.extend(continuations.iter().map(|cell| cell.span.clone()));
        }
    } else if let Some((name, printed)) = label.rsplit_once(char::is_whitespace) {
        // A trailing word can also be part of a name. Require an independent
        // unit clause in these same bounded original cells.
        if let Some(witness) = cells.iter().find(|cell| {
            cell.quote
                .split_whitespace()
                .zip(cell.quote.split_whitespace().skip(1))
                .any(|(before, token)| {
                    before.eq_ignore_ascii_case("in")
                        && token.trim_end_matches(['.', ',']) == printed
                })
        }) {
            label = name.trim();
            unit = Some(printed);
            evidence.push(witness.span.clone());
        }
    }
    (!label.is_empty()).then_some(Field {
        kind,
        label,
        unit,
        alternatives,
        declaration: declaration.span.clone(),
        evidence,
    })
}

/// Follow a continued caption to its unique earlier printed caption and
/// matching section heading. Intervening captions from a different table
/// family or a reused original caption leave the origin unresolved.
pub(super) fn caption_origin(source: &str, table_start: usize) -> Option<[Cell<'_>; 2]> {
    let caption = super::source_tree::preceding_source_line(source, table_start)?;
    let lower = caption.to_ascii_lowercase();
    let suffix = [" (continued)", " (cont.)"]
        .into_iter()
        .find(|suffix| lower.ends_with(suffix))?;
    let base = caption[..caption.len() - suffix.len()].trim_end();
    let (number, title) = base.split_once(". ")?;
    let (family, code) = number.split_once(' ')?;
    if !code.chars().any(|c| c.is_ascii_digit()) || title.is_empty() {
        return None;
    }
    let mut origin = None;
    let mut heading = None;
    let mut intervening = false;
    let mut start = 0;
    for line in source.get(..table_start)?.split_inclusive('\n') {
        let text = line.trim();
        let at = start + line.len() - line.trim_start().len();
        start += line.len();
        if text.starts_with('#') {
            if origin.is_some() {
                // Some conversions promote a reserved range within a table
                // to a heading. An actual section transition ends inheritance.
                let label = text.trim_start_matches('#').trim();
                let words: Vec<_> = label.split_whitespace().collect();
                let inline_range = matches!(words.as_slice(), [lo, "-" | "–", hi, role]
                    if role.eq_ignore_ascii_case("reserved") && [lo,hi].iter().all(|w|w.chars().all(char::is_alphanumeric)));
                if !inline_range {
                    return None;
                }
            }
            heading = Some(Cell {
                span: at..at + text.len(),
                quote: text,
            });
        } else if text == base {
            if origin.is_some() {
                return None;
            }
            let h = heading.as_ref()?;
            if !h.quote.strip_suffix(title).is_some_and(|prefix| {
                prefix
                    .chars()
                    .all(|c| c.is_ascii_digit() || c.is_whitespace() || matches!(c, '#' | '.'))
            }) {
                return None;
            }
            origin = Some([
                h.clone(),
                Cell {
                    span: at..at + text.len(),
                    quote: text,
                },
            ]);
            intervening = false;
        } else if origin.is_some()
            && text != caption
            && text.starts_with(family)
            && text
                .get(family.len()..)?
                .trim_start()
                .starts_with(|c: char| c.is_ascii_digit())
            && text.contains(". ")
        {
            intervening = true;
        }
    }
    (!intervening).then_some(origin).flatten()
}

fn counted_field(text: &str) -> Option<(usize, &str)> {
    let (number, field) = text.trim().split_once(char::is_whitespace)?;
    let count = number.parse::<usize>().ok()?;
    (count > 0 && field_kind(field).is_some()).then_some((count, field))
}

fn field_kind(field: &str) -> Option<&str> {
    let (kind, name) = field.trim().split_once(char::is_whitespace)?;
    (!name.trim().is_empty()
        && [
            "integer", "int", "decimal", "float", "string", "text", "boolean", "bool",
        ]
        .iter()
        .any(|label| kind.eq_ignore_ascii_case(label)))
    .then_some(kind)
}

fn unfinished(text: &str) -> bool {
    let text = text.trim_end();
    text.ends_with([',', ':']) || matches!(text.split_whitespace().last(), Some("or" | "and"))
}

fn quoted_frames(text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn({
        let mut rest = text;
        move || {
            let (_, after_open) = rest.split_once('"')?;
            let (quote, after_close) = after_open.split_once('"')?;
            rest = after_close;
            Some(quote)
        }
    })
}

/// The count and field syntax bound the retrieval. A frame with the same
/// leading selector and arity independently corroborates its token boundary.
/// Neither a nearby example nor adjacency alone establishes ownership.
pub(super) fn joined_entry<'a>(mut rows: impl Iterator<Item = [Cell<'a>; 2]>) -> Option<Entry<'a>> {
    let [name, first] = rows.next()?;
    let (selector, description) = name.quote.trim().split_once(char::is_whitespace)?;
    if selector.len() > 96 || description.trim().is_empty() {
        return None;
    }
    let (count, first_type) = counted_field(first.quote)?;
    let mut operands = vec![(first.clone(), first_type, Vec::new())];
    let mut fields = 1;
    let mut carry = [unfinished(name.quote), unfinished(first.quote)];
    let mut descriptions = Vec::new();
    let mut cells = vec![name, first];
    for [left, right] in rows {
        if counted_field(right.quote).is_some() {
            break;
        }
        let typed = field_kind(right.quote).is_some();
        let continuation = (carry[0] && !left.quote.trim().is_empty())
            || (carry[1] && !right.quote.trim().is_empty());
        if !(typed && fields < count || continuation && !typed) {
            break;
        }
        if typed {
            fields += 1;
            operands.push((right.clone(), right.quote, Vec::new()));
        } else if !right.quote.trim().is_empty() {
            operands.last_mut()?.2.push(right.clone());
        }
        carry = [unfinished(left.quote), unfinished(right.quote)];
        if !left.quote.trim().is_empty() {
            descriptions.push(left.clone());
        }
        cells.extend(
            [left, right]
                .into_iter()
                .filter(|cell| !cell.quote.trim().is_empty()),
        );
    }
    if fields != count {
        return None;
    }
    let frame = cells
        .iter()
        .flat_map(|cell| quoted_frames(cell.quote))
        .find(|frame| {
            let mut tokens = frame.split_whitespace();
            tokens.next() == Some(selector) && tokens.count() == count
        })?;
    let fields = operands
        .iter()
        .map(|(cell, text, wrapped)| operand(cell, text, wrapped, &cells))
        .collect::<Option<_>>()?;
    Some(Entry {
        fields,
        descriptions,
        selector,
        count,
        cells,
        frame,
    })
}

#[cfg(test)]
#[path = "../../../tests/workflows/message_fragments_test.rs"]
mod tests;
