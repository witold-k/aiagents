// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Corroboration between an explicitly attributed explanatory paragraph and
//! the original definition. Spelling retrieves owners but never establishes one.

use super::*;
use crate::workflows::message_semantics::{Fact, Finding};

#[derive(Debug, Ord, PartialOrd, PartialEq, Eq, Serialize)]
#[serde(tag = "property", rename_all = "snake_case")]
enum Property {
    FieldUnit { label: String, unit: String },
    AsynchronousSend,
}

#[derive(Serialize)]
struct Witness {
    #[serde(flatten)]
    property: Property,
    primary: Range<usize>,
    explanation: Range<usize>,
}

#[derive(Serialize)]
pub(in super::super) struct Association {
    name: String,
    introduction: Range<usize>,
    status: &'static str,
    candidates: Vec<String>,
    witnesses: Vec<Witness>,
}

use super::super::super::message_discovery::inventory::quoted_message_introduction as introduction;

fn unit_statement(text: &str) -> Option<(&str, &str)> {
    let text = text.trim().trim_start_matches(['•', '-']).trim();
    let (label, rest) = text.split_once(" in ")?;
    if label.is_empty() || !label.chars().all(|c| c.is_alphabetic() || c == '_') {
        return None;
    }
    let rest = rest
        .strip_prefix("floating point ")
        .or_else(|| rest.strip_prefix("decimal "))
        .unwrap_or(rest);
    let unit = rest.split_whitespace().next()?.trim_end_matches('.');
    let qualifier = rest.strip_prefix(unit)?.trim();
    (unit.chars().all(char::is_alphabetic)
        && !unit.is_empty()
        && (qualifier.is_empty()
            || qualifier == "."
            || qualifier.starts_with('(') && qualifier.ends_with(')')))
    .then_some((label, unit))
}

fn permits_async(text: &str) -> bool {
    text.split(['.', ';']).any(|clause| {
        let clause = clause.to_ascii_lowercase();
        let words: BTreeSet<_> = clause.split(|c: char| !c.is_alphabetic()).collect();
        ![
            "not", "never", "cannot", "unless", "when", "if", "except", "example",
        ]
        .iter()
        .any(|w| words.contains(w))
            && [
                "can be used to asynchronously send",
                "or to asynchronously send",
                "may asynchronously transmit",
                "may send asynchronously",
                "can transmit asynchronously",
            ]
            .iter()
            .any(|phrase| clause.contains(phrase))
    })
}

fn distinctive_names(text: &str) -> BTreeSet<&str> {
    text.split(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '-'))
        .filter(|word| {
            word.len() > 2
                && word.chars().any(char::is_lowercase)
                && (word.contains('_')
                    || word
                        .chars()
                        .skip(1)
                        .any(|c| c.is_uppercase() || c.is_ascii_digit()))
        })
        .collect()
}

fn printed_units<'a>(text: &'a str, label: &'a str) -> impl Iterator<Item = &'a str> {
    text.match_indices(" (").filter_map(move |(start, _)| {
        let word = text[..start]
            .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
            .next()?;
        let (unit, _) = text[start + 2..].split_once(')')?;
        (word.eq_ignore_ascii_case(label)
            && !unit.is_empty()
            && unit.chars().all(char::is_alphabetic))
        .then_some(unit)
    })
}

/// An explicit receiver mismatch invalidates a proposed association even if
/// useful field names coincide. More complex endpoint expressions stay unbound.
fn recipients(text: &str) -> BTreeSet<String> {
    let mut recipients = BTreeSet::new();
    for clause in text.split(['.', ';', ':']) {
        let words = clause
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_lowercase)
            .collect::<Vec<_>>();
        let mut sending = false;
        for (i, w) in words.iter().enumerate() {
            if matches!(
                w.as_str(),
                "sends" | "send" | "sent" | "transmit" | "transmits" | "transmitted"
            ) {
                sending = true;
            } else if w == "to" && sending {
                if let Some(target) = words[i + 1..]
                    .iter()
                    .find(|word| !matches!(word.as_str(), "a" | "an" | "the"))
                {
                    recipients.insert(target.clone());
                }
                sending = false;
            }
        }
    }
    recipients
}

fn witnesses(
    cells: &[&Cell<'_>],
    prose: &[(&Range<usize>, &str)],
    explanation: bool,
) -> Vec<Witness> {
    let mut found = Vec::new();
    if explanation {
        let mut units = BTreeMap::<String, BTreeSet<&str>>::new();
        for (_, paragraph) in prose.iter().skip(1) {
            if let Some((label, unit)) = unit_statement(paragraph) {
                units.entry(label.to_lowercase()).or_default().insert(unit);
            }
        }
        let mut matched_labels = BTreeSet::new();
        for &(span, paragraph) in prose.iter().skip(1) {
            let Some((label, unit)) = unit_statement(paragraph) else {
                continue;
            };
            if units[&label.to_lowercase()].len() != 1 {
                continue;
            }
            let matching: Vec<_> = cells
                .iter()
                .flat_map(|cell| printed_units(cell.quote, label).map(move |u| (*cell, u)))
                .collect();
            if let [(cell, printed)] = matching.as_slice()
                && *printed == unit
            {
                matched_labels.insert(label.to_lowercase());
                found.push(Witness {
                    property: Property::FieldUnit {
                        label: label.to_owned(),
                        unit: unit.to_owned(),
                    },
                    primary: cell.span.clone(),
                    explanation: span.clone(),
                });
            }
        }
        // A single short label with a common unit is a weak attribution.
        if matched_labels.len() < 2 {
            found.clear();
        }
        found.sort_by(|left, right| left.property.cmp(&right.property));
    } else {
        let (span, text) = prose[0];
        let sentence = text.split(". ").next().unwrap_or(text);
        if permits_async(sentence) {
            let markers = distinctive_names(sentence);
            for cell in cells.iter().filter(|cell| permits_async(cell.quote)) {
                if markers.intersection(&distinctive_names(cell.quote)).count() >= 2 {
                    found.push(Witness {
                        property: Property::AsynchronousSend,
                        primary: cell.span.clone(),
                        explanation: span.clone(),
                    });
                    break;
                }
            }
        }
    }
    found
}

impl<'a> Catalogue<'a> {
    /// Identify the *quoted mention*, not every occurrence of its spelling.
    /// A behavioral paragraph requires a separate reviewed definition with
    /// the same operands and direction before it can lose declaration authority.
    pub(super) fn explanatory_name_spans(&self) -> BTreeSet<(usize, &'a str)> {
        let mut spans = BTreeSet::new();
        let prose: BTreeSet<_> = self
            .nodes
            .values()
            .filter_map(|node| match node {
                NodeData::Block {
                    block_kind: StructuralBlock::Prose,
                    span,
                } => Some((span.start, span.end)),
                _ => None,
            })
            .collect();
        for node in self.nodes.values() {
            let NodeData::Evidence { span, quote } = node else {
                continue;
            };
            if !prose.contains(&(span.start, span.end)) {
                continue;
            }
            let Some((name, tail, offset)) = introduction(quote) else {
                continue;
            };
            let explicit = [
                "parameters require more explanation",
                "fields are explained below",
                "parameters are explained below",
            ]
            .iter()
            .any(|phrase| tail.starts_with(phrase));
            let sentence = quote.split(". ").next().unwrap_or(quote);
            if !explicit
                && !(permits_async(sentence)
                    && self.corroborates_behavior_reference(name, sentence))
            {
                continue;
            }
            let name_at = span.start + offset;
            spans.insert((name_at, name));
        }
        spans
    }

    fn corroborates_behavior_reference(&self, name: &str, text: &str) -> bool {
        let mut primary = self.nodes.iter().filter(|(id, node)| {
            self.declaration_cells.contains_key(**id)
                && matches!(node, NodeData::Declaration{alternatives, identity_conflict:false,..} if
                alternatives.iter().any(|alt|alt.origin.is_reviewed_catalogue() && alt.name==name))
        });
        let Some((&id, _)) = primary.next() else {
            return false;
        };
        if primary.next().is_some() || self.role(id) != DeclarationRole::Candidate {
            return false;
        }
        let markers = distinctive_names(text);
        let direction = recipients(text);
        self.locations(id).into_iter().any(|(index, cell)| {
            self.owned_rows(index, cell)
                .into_iter()
                .flat_map(|i| &self.rows[i].cells)
                .any(|source| {
                    let targets = recipients(source.quote);
                    permits_async(source.quote)
                        && markers
                            .intersection(&distinctive_names(source.quote))
                            .count()
                            >= 2
                        && !direction.is_empty()
                        && targets == direction
                })
        })
    }

    pub(in super::super) fn supplemental(&self, ir: &SemanticIr, source: &str) -> Vec<Association> {
        let mut blocks: Vec<_> = self
            .nodes
            .values()
            .filter_map(|n| match n {
                NodeData::Block { block_kind, span } => Some((span, *block_kind)),
                _ => None,
            })
            .collect();
        blocks.sort_unstable_by_key(|(span, _)| span.start);
        let mut result = Vec::new();
        for (idx, &(span, kind)) in blocks.iter().enumerate() {
            if kind != StructuralBlock::Prose {
                continue;
            }
            let Some(text) = source.get(span.clone()) else {
                continue;
            };
            let Some((name, tail, _)) = introduction(text) else {
                continue;
            };
            let explanation = tail.starts_with("parameters ") || tail.starts_with("fields ");
            let illustrative = tail.starts_with("example") || tail.starts_with("is illustrated");
            let mut prose = vec![(span, text)];
            if explanation {
                let mut end = span.end;
                for &(s, kind) in blocks.iter().skip(idx + 1).take(12) {
                    let Some(paragraph) = source.get(s.clone()) else {
                        break;
                    };
                    if kind != StructuralBlock::Prose
                        || s.start < end
                        || !source[end..s.start].trim().is_empty()
                        || introduction(paragraph).is_some()
                        || paragraph.len() > 600
                    {
                        break;
                    }
                    prose.push((s, paragraph));
                    end = s.end;
                }
            }
            let heading = self
                .sections
                .iter()
                .copied()
                .filter(|s| s.start <= span.start && s.end >= span.end)
                .min_by_key(|s| s.len())
                .and_then(|s| source.get(s.clone())?.lines().next())
                .unwrap_or_default();
            let mentioned_receivers = recipients(heading)
                .into_iter()
                .chain(recipients(text))
                .collect::<BTreeSet<_>>();
            let mut conflicting = false;
            let mut candidates = Vec::new();
            let mut evidence = Vec::new();
            for (id, m) in ir.message_index.iter().flatten() {
                if !m.declarations.iter().any(|id| self.role(id)==DeclarationRole::Candidate
                    && matches!(self.nodes.get(id.as_str()),Some(NodeData::Declaration{alternatives,..})
                    if alternatives.iter().any(|a| a.origin.is_reviewed_catalogue() && a.name==name))) {
                    continue;
                }
                candidates.push(id.clone());
                if !illustrative && m.resolved_declarations().is_some() {
                    let cells = self.payload_cells(m).collect::<Vec<_>>();
                    let declared_receivers = cells
                        .iter()
                        .flat_map(|cell| recipients(cell.quote))
                        .collect::<BTreeSet<_>>();
                    if !mentioned_receivers.is_empty()
                        && !declared_receivers.is_empty()
                        && mentioned_receivers.is_disjoint(&declared_receivers)
                    {
                        conflicting = true;
                        continue;
                    }
                    evidence.extend(witnesses(&cells, &prose, explanation));
                }
            }
            let status = match candidates.len() {
                _ if illustrative => "illustrative",
                0 => "unassociated",
                1 if conflicting => "conflicting_direction",
                1 if evidence.is_empty() => "uncorroborated",
                1 => "associated",
                _ => "ambiguous",
            };
            result.push(Association {
                name: name.to_owned(),
                introduction: span.clone(),
                status,
                candidates,
                witnesses: evidence,
            });
        }
        result
    }
}

impl Association {
    pub(in super::super) fn records(&self, ir: &SemanticIr) -> BTreeMap<String, Record> {
        if self.status != "associated" {
            return BTreeMap::new();
        }
        let subject = message_formalization::subject(&self.candidates[0]);
        let operative = format!("{subject}:operative");
        if !matches!(ir.message_semantics.get(&operative).and_then(|r|r.finding.supported_fact()),Some(Fact::OperativeDefinition{message}) if message==&subject)
        {
            return BTreeMap::new();
        }
        self.witnesses
            .iter()
            .map(|w| {
                let fact = match &w.property {
                    Property::FieldUnit { label, unit } => Fact::DocumentedFieldUnit {
                        message: subject.clone(),
                        label: label.clone(),
                        unit: unit.clone(),
                    },
                    Property::AsynchronousSend => Fact::AsynchronousSendPermitted {
                        message: subject.clone(),
                    },
                };
                (
                    format!(
                        "{subject}:supplemental:{}:{}",
                        self.introduction.start, w.explanation.start
                    ),
                    Record {
                        requires: [subject.clone(), operative.clone()].into(),
                        evidence: [&self.introduction, &w.primary, &w.explanation]
                            .into_iter()
                            .map(message_formalization::evidence_id)
                            .collect(),
                        finding: Finding::Structural { fact },
                    },
                )
            })
            .collect()
    }
    pub(in super::super) fn spans(&self) -> impl Iterator<Item = &Range<usize>> {
        std::iter::once(&self.introduction).chain(
            self.witnesses
                .iter()
                .flat_map(|w| [&w.primary, &w.explanation]),
        )
    }
}
