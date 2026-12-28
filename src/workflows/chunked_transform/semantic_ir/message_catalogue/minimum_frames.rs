// SPDX-License-Identifier: Apache-2.0

//! Independently check an admitted finite count against a literal minimum
//! template. A printed template cannot establish the complete wire grammar.

use super::*;
use crate::{
    utils::stringutils::{PrintedKeyedFrame, printed_keyed_frame, quoted_token},
    workflows::message_semantics::{Fact, Finding, PayloadDirection},
};

pub(in super::super) const ISSUE: &str = ":source_minimum_frame_issue";
pub(in super::super) const SELECTOR: &str = ":source_frame_selector:";

/// Positive, whole captions only. An illustration, a conditional suggestion
/// and a minimum in another quantity must never supply this premise.
fn minimum_caption(caption: &str, original_row: &Row<'_>) -> bool {
    let lower = caption.to_lowercase();
    let words: Vec<_> = lower.split_whitespace().collect();
    let words = match words.as_slice() {
        [
            "request" | "response" | "reply" | "record" | "message",
            rest @ ..,
        ] => rest,
        rest => rest,
    };
    match words {
        ["minimum", "format" | "layout" | "template"] => true,
        [
            "format" | "template" | "layout",
            "with",
            "minimum",
            "set" | "number",
            "of",
            "arguments" | "fields" | "parameters",
        ] => true,
        ["minimum", branch, "format" | "template" | "layout"]
            if branch.chars().all(char::is_alphabetic) =>
        {
            original_row.cells.iter().any(|cell| {
                let text = cell.quote.to_lowercase();
                ["reply", "response", "record", "request"]
                    .iter()
                    .any(|role| {
                        ["a", "an", "the"].iter().any(|article| {
                            text.strip_prefix(&format!("for {article} {branch} {role}"))
                                .is_some_and(|tail| tail.starts_with([',', ' ']))
                        })
                    })
            })
        }
        _ => false,
    }
}

/// A declared literal assignment or a member printed in the original type
/// cell is needed in addition to the independent catalogue key witness.
fn declares_value(text: &str, frame: &PrintedKeyedFrame<'_>) -> bool {
    if text.trim() == format!("{}={}", frame.first_key, frame.first_value) {
        return true;
    }
    super::selector_lists::listing(text).is_some_and(|(prefix, choices)| {
        prefix
            .split_once('=')
            .is_some_and(|(name, _)| name.ends_with(frame.first_key))
            && choices.contains(frame.first_value)
    })
}

fn has_marker(text: &str, markers: &[&str]) -> bool {
    text.split(|c: char| !c.is_alphabetic()).any(|word| {
        markers
            .iter()
            .any(|marker| word.eq_ignore_ascii_case(marker))
    })
}

fn excluded_context(text: &str) -> bool {
    has_marker(
        text,
        &[
            "example",
            "examples",
            "illustrative",
            "historical",
            "obsolete",
            "deprecated",
            "counterexample",
            "hypothetical",
            "proposed",
        ],
    )
}

fn negated_context(text: &str) -> bool {
    has_marker(
        text,
        &["invalid", "forbidden", "prohibited", "never", "not"],
    )
}

/// Outside a rowspan, two names mentioned in one cell do not attach a frame.
/// Require a branch introduction and an explicitly named subject of the same
/// source role as the caption. Other quoted subjects in that role compete.
fn names_frame_branch(text: &str, frame: &PrintedKeyedFrame<'_>) -> bool {
    let role = frame.caption.split_whitespace().next().unwrap_or_default();
    let same_role = |word: &str| {
        let word = word.trim_end_matches(['.', ',', ':', ';']);
        word.eq_ignore_ascii_case(role)
            || (["response", "reply"]
                .iter()
                .any(|r| role.eq_ignore_ascii_case(r))
                && ["response", "reply"]
                    .iter()
                    .any(|r| word.eq_ignore_ascii_case(r)))
    };
    if !["response", "reply", "request", "message", "record"]
        .iter()
        .any(|r| role.eq_ignore_ascii_case(r))
        || has_marker(
            text,
            &[
                "compare",
                "comparison",
                "unlike",
                "except",
                "instead",
                "unless",
            ],
        )
    {
        return false;
    }
    let text = text.trim_start();
    let branch = frame.first_value;
    let introduced = text
        .strip_prefix("For ")
        .or_else(|| text.strip_prefix("for "))
        .and_then(|tail| tail.strip_prefix(branch))
        .is_some_and(|tail| tail.starts_with([' ', ',', ':']))
        || text
            .strip_prefix(branch)
            .and_then(|tail| tail.strip_prefix(' '))
            .is_some_and(|tail| {
                // Text conversion can join a role heading and the opening capital
                // of its sentence, as in "responseIn ...".
                let role_word = tail
                    .split(|c: char| !c.is_ascii_lowercase())
                    .next()
                    .unwrap_or_default();
                same_role(role_word)
            });
    if !introduced {
        return false;
    }
    let words = text.split_whitespace();
    let mut named = words
        .clone()
        .zip(words.skip(1))
        .filter_map(|(name, word)| {
            if same_role(word) {
                quoted_token(name)
            } else {
                None
            }
        })
        .peekable();
    named.peek().is_some() && named.all(|name| name == frame.selector)
}

impl Catalogue<'_> {
    pub(in super::super) fn minimum_frame_records(
        &self,
        message: &MessageProjection,
        subject: &str,
        records: &BTreeMap<String, Record>,
    ) -> Option<BTreeMap<String, Record>> {
        let wire = format!("{subject}:text_wire_use");
        let operative = format!("{subject}:operative");
        if !matches!(
            &records.get(subject)?.finding,
            Finding::Structural {
                fact: Fact::Subject {
                    direction: PayloadDirection::Outgoing,
                    ..
                }
            }
        ) || !matches!(records.get(&operative)?.finding.supported_fact(), Some(Fact::OperativeDefinition{message}) if message==subject)
        {
            return None;
        }
        let Some(Fact::TextWireUse {
            message: wire_owner,
            selector,
            ..
        }) = records.get(&wire)?.finding.supported_fact()
        else {
            return None;
        };
        let (start, owner, alt) = self.reviewed_owner(message)?;
        if owner.quote != selector || wire_owner != subject {
            return None;
        }
        let payload = format!("{subject}:payload_contract");
        let bound = finite_maximum(records, subject, &payload, &alt.declaration_evidence);
        let root = &self.rows[start];
        let last_owned = root.grid_row.checked_add(owner.rowspan)?;
        let table = &root.table;
        let cells = std::cell::OnceCell::new();
        let mut results = BTreeMap::new();
        let mut evidence = BTreeSet::new();
        let mut findings = Vec::new();
        let mut covered = Vec::new();
        for (index, row) in self
            .rows
            .iter()
            .enumerate()
            .skip(start)
            .take_while(|(_, r)| &r.table == table)
        {
            // A new physical owner (including one without an admitted
            // declaration) or other reviewed identity ends this traversal.
            if index > start
                && (row.cells.iter().any(|cell| {
                    cell.column <= owner.column
                        && owner.column < cell.column + cell.colspan
                        && !cell.quote.trim().is_empty()
                }) || self
                    .declaration_cells
                    .values()
                    .any(|locations| locations.iter().any(|(i, _)| *i == index)))
            {
                break;
            }
            let inside = row.grid_row < last_owned;
            if row
                .cells
                .iter()
                .any(|c| excluded_context(c.quote) || (inside && negated_context(c.quote)))
            {
                break;
            }
            if inside {
                covered.push(row);
            }
            for cell in &row.cells {
                let Some(frame) = printed_keyed_frame(cell.quote) else {
                    continue;
                };
                if frame.selector != selector
                    || cell.header
                    || cell.colspan != 1
                    || !minimum_caption(frame.caption, root)
                {
                    continue;
                }
                let Some(known) = cells
                    .get_or_init(|| self.named_witnesses(message))
                    .get(frame.first_key)
                else {
                    continue;
                };
                let mut declarations = root.cells.iter().filter(|c| {
                    c.span != cell.span
                        && known.contains(&c.span)
                        && declares_value(c.quote, &frame)
                });
                let Some(binding) = declarations
                    .next()
                    .filter(|_| declarations.next().is_none())
                else {
                    continue;
                };
                let mut proof = BTreeSet::from([
                    alt.name_evidence.clone(),
                    alt.declaration_evidence.clone(),
                    message_formalization::evidence_id(binding.span),
                    message_formalization::evidence_id(cell.span),
                ]);
                if !inside {
                    // This cell is outside the declaration's explicit rowspan.
                    // It must name the exact owner and selector itself, and an
                    // independently owned clause must refer to that owner and
                    // the very same branch. Empty rows alone cannot attach it.
                    if row
                        .cells
                        .iter()
                        .any(|other| other.span != cell.span && !other.quote.trim().is_empty())
                        || !row.cells.iter().any(|other| {
                            other.column == owner.column && other.quote.trim().is_empty()
                        })
                    {
                        continue;
                    }
                    let mut branches = covered.iter().skip(1).flat_map(|r| &r.cells).filter(|c| {
                        c.rowspan > 1
                            && c.column != binding.column
                            && c.column != owner.column
                            && names_frame_branch(c.quote, &frame)
                    });
                    let Some(branch) = branches.next().filter(|_| branches.next().is_none()) else {
                        continue;
                    };
                    proof.insert(message_formalization::evidence_id(branch.span));
                }
                results.insert(
                    format!("{subject}{SELECTOR}{}", cell.span.start),
                    Record {
                        requires: [subject.to_owned(), operative.clone(), wire.clone()].into(),
                        evidence: proof.clone(),
                        finding: Finding::Structural {
                            fact: Fact::DocumentedFrameSelector {
                                message: subject.to_owned(),
                                key: frame.first_key.to_owned(),
                                value: frame.first_value.to_owned(),
                            },
                        },
                    },
                );
                if !bound.is_some_and(|(_, maximum, _)| frame.whitespace_arguments > maximum) {
                    continue;
                }
                evidence.extend(proof);
                findings.push(format!("{}={} at bytes {}..{} has {} whitespace-separated arguments and {} printed assignments ({})",
                    frame.first_key,frame.first_value,cell.span.start,cell.span.end,frame.whitespace_arguments,frame.printed_keys.len(),frame.printed_keys.join(", ")));
            }
        }
        if let Some((cardinality, maximum, original)) = bound
            && !findings.is_empty()
        {
            evidence.extend(original.evidence.iter().cloned());
            results.insert(format!("{subject}{ISSUE}"),Record {
            requires: [
                subject.to_owned(),
                operative,
                wire,
                payload,
                cardinality.to_owned(),
            ]
            .into(),
            evidence,
            finding: Finding::Conflicting {
                issue: format!(
                    "The supported outgoing maximum of {maximum} conflicts with the documented minimum format for {selector:?}. {}. The global upper bound remains unresolved.",
                    findings.join(". ")
                ),
            },
            });
        }
        (!results.is_empty()).then_some(results)
    }
}

fn finite_maximum<'a>(
    records: &'a BTreeMap<String, Record>,
    subject: &str,
    payload: &str,
    declaration: &str,
) -> Option<(&'a str, usize, &'a Record)> {
    if records.contains_key(&format!("{subject}:payload_alternatives")) {
        return None;
    }
    let Fact::PayloadContract {
        message,
        cardinality,
        ..
    } = records.get(payload)?.finding.supported_fact()?
    else {
        return None;
    };
    let original = records.get(cardinality)?;
    let Fact::Cardinality {
        message: count_owner,
        maximum,
        ..
    } = original.finding.supported_fact()?
    else {
        return None;
    };
    (message == subject && count_owner == subject && original.evidence.contains(declaration))
        .then_some((cardinality, *maximum, original))
}

#[cfg(test)]
#[path = "../../../../../tests/workflows/chunked_transform/semantic_ir/message_catalogue/minimum_frames_test.rs"]
mod tests;
