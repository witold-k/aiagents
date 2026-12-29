// SPDX-License-Identifier: Apache-2.0

use super::{NodeData, SemanticIr, message_framing::bnf_reference, message_wire};
use crate::workflows::message_semantics::{CommentBody, Fact, Finding, Record};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const RECORD: &str = "message_semantic:document_text_comment_minimum";

type Definitions<'a> = BTreeMap<&'a str, Vec<&'a str>>;

fn definitions(text: &str) -> Definitions<'_> {
    let mut rules = BTreeMap::<_, Vec<_>>::new();
    let mut active = None;
    for line in text.lines().map(str::trim) {
        if let Some((name, rhs)) = line.split_once("::=") {
            active = name
                .trim()
                .strip_prefix('<')
                .and_then(|n| n.strip_suffix('>'));
            if let Some(name) = active {
                let alternatives = rules.entry(name).or_default();
                if !alternatives.is_empty() {
                    // A second definition can be a competing interpretation.
                    alternatives.push("");
                }
                alternatives.extend(rhs.split('|').map(str::trim));
            }
        } else if let Some(rest) = line.strip_prefix('|') {
            if let Some(name) = active {
                rules
                    .get_mut(name)
                    .unwrap()
                    .extend(rest.split('|').map(str::trim));
            }
        } else {
            if !line.is_empty()
                && let Some(name) = active
            {
                rules.get_mut(name).unwrap().push("");
            }
            active = None;
        }
    }
    rules
}

enum Atom {
    Terminal(u8),
    Rule(String),
}

// A class of printable characters still has members after excluding one
// explicit character. Other prose and EBNF repetition braces stay unresolved.
fn single_character_class(class: &str) -> bool {
    let (domain, except) = class
        .trim()
        .split_once(" except ")
        .map_or((class.trim(), None), |(domain, literal)| {
            (domain, Some(literal))
        });
    matches!(
        domain,
        "any printable character" | "any printable ASCII character" | "any ASCII character"
    ) && except.is_none_or(|literal| {
        literal
            .strip_prefix('\'')
            .and_then(|s| s.strip_suffix('\''))
            .is_some_and(|s| s.chars().count() == 1 || matches!(s, "\\n" | "\\r" | "\\t" | "\\\\"))
    })
}

fn sequence(mut source: &str) -> Option<Vec<Atom>> {
    let mut atoms = Vec::new();
    while !source.trim_start().is_empty() {
        source = source.trim_start();
        if source.starts_with('<') {
            let (name, rest) = bnf_reference(source)?;
            atoms.push(Atom::Rule(name));
            source = rest;
        } else if source.starts_with(['\'', '"']) {
            let quote = source.chars().next()?;
            let (literal, rest) = source[1..].split_once(quote)?;
            if literal.contains('\\') {
                return None;
            }
            atoms.push(Atom::Terminal(literal.chars().count().min(2) as u8));
            source = rest;
        } else {
            // An explicit single-character lexical class consumes a character.
            // Other braced syntax can denote repetition or prose.
            let (class, rest) = source.strip_prefix('{')?.split_once('}')?;
            if !single_character_class(class) {
                return None;
            }
            atoms.push(Atom::Terminal(1));
            source = rest;
        }
    }
    (!atoms.is_empty()).then_some(atoms)
}

// Resolve only dependencies of the inserted body. Every referenced rule must
// have a finite derivation. A pure cycle cannot establish a minimum.
fn body_minimum(rules: &Definitions<'_>, body: &str) -> Option<u8> {
    let mut needed = vec![body.to_owned()];
    let mut parsed = BTreeMap::new();
    while let Some(name) = needed.pop() {
        if parsed.contains_key(&name) {
            continue;
        }
        let alternatives = rules.get(name.strip_prefix('<')?.strip_suffix('>')?)?;
        let expressions: Vec<_> = alternatives
            .iter()
            .map(|s| sequence(s))
            .collect::<Option<_>>()?;
        for term in expressions.iter().flatten() {
            if let Atom::Rule(name) = term {
                needed.push(name.clone());
            }
        }
        parsed.insert(name, expressions);
    }
    let mut bounds = BTreeMap::<&str, u8>::new();
    loop {
        let mut changed = false;
        for (name, alternatives) in &parsed {
            let shortest = alternatives
                .iter()
                .filter_map(|alternative| {
                    alternative.iter().try_fold(0u8, |n, atom| {
                        let step = match atom {
                            Atom::Terminal(size) => *size,
                            Atom::Rule(name) => *bounds.get(name.as_str())?,
                        };
                        Some((n + step).min(2))
                    })
                })
                .min();
            if let Some(minimum) = shortest
                && bounds.get(name.as_str()).is_none_or(|old| minimum < *old)
            {
                bounds.insert(name, minimum);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    (bounds.len() == parsed.len())
        .then(|| bounds.get(body).copied())
        .flatten()
}

#[derive(Debug, PartialEq, Eq)]
enum Witness {
    Unrelated,
    Ambiguous,
    Minimum(u8),
}

fn grammar_witness(text: &str, prefix: &str) -> Witness {
    let rules = definitions(text);
    let mut bound = None;
    for (name, alternatives) in &rules {
        for alternative in alternatives {
            let mut cursor = *alternative;
            while let Some((_, rest)) = bnf_reference(cursor) {
                cursor = rest;
            }
            // The marker follows a payload in an ordinary frame. A quoted
            // occurrence inside a lexical class or example is insufficient.
            if cursor == *alternative {
                continue;
            }
            let cursor = cursor.trim_start();
            let Some(quote) = cursor.chars().next().filter(|c| matches!(c, '\'' | '"')) else {
                continue;
            };
            let Some(rest) = cursor[1..]
                .strip_prefix(prefix)
                .and_then(|s| s.strip_prefix(quote))
            else {
                continue;
            };
            let Some((body, common_tail)) = bnf_reference(rest) else {
                return Witness::Ambiguous;
            };
            // Both frame alternatives must share their surroundings exactly.
            // In particular, do not interpret or repair a damaged common tail.
            let head = &alternative[..alternative.len() - cursor.len()];
            let without = format!("{head}{common_tail}");
            if alternatives.len() != 2
                || !alternatives.iter().any(|s| s.trim() == without.trim())
                || rules.iter().any(|(other, expressions)| {
                    other != name && expressions.iter().any(|s| s.contains(&format!("<{name}>")))
                })
            {
                return Witness::Ambiguous;
            }
            let Some(n @ (0 | 1)) = body_minimum(&rules, &body) else {
                return Witness::Ambiguous;
            };
            if bound.replace(n).is_some_and(|old| old != n) {
                return Witness::Ambiguous;
            }
        }
    }
    bound.map_or(Witness::Unrelated, Witness::Minimum)
}

fn witness(text: &str, prefix: &str) -> Witness {
    let mut bound = None;
    let mut block = Vec::new();
    let mut fence = None;
    let mut consume = |lines: &mut Vec<&str>| {
        if lines.is_empty() {
            return true;
        }
        let found = grammar_witness(&lines.join("\n"), prefix);
        lines.clear();
        match found {
            Witness::Minimum(n) => bound.replace(n).is_none_or(|old| old == n),
            Witness::Unrelated => true,
            Witness::Ambiguous => false,
        }
    };
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(marker) = fence {
            if trimmed == marker {
                if !consume(&mut block) {
                    return Witness::Ambiguous;
                }
                fence = None;
            } else {
                block.push(line);
            }
        } else if let Some(marker) = ["```", "~~~"].into_iter().find(|f| trimmed.starts_with(f)) {
            if !consume(&mut block) {
                return Witness::Ambiguous;
            }
            fence = Some(marker);
        } else if trimmed.contains("::=") || trimmed.starts_with('|') {
            block.push(line);
        } else if !consume(&mut block) {
            return Witness::Ambiguous;
        }
    }
    if fence.is_some() && grammar_witness(&block.join("\n"), prefix) != Witness::Unrelated {
        return Witness::Ambiguous;
    }
    if !consume(&mut block) {
        return Witness::Ambiguous;
    }
    bound.map_or(Witness::Unrelated, Witness::Minimum)
}

pub(super) fn derive(ir: &SemanticIr) -> Option<Record> {
    let syntax = ir.message_semantics.get(message_wire::SYNTAX_RECORD)?;
    let Fact::TextWireSyntax {
        framing,
        comment: Some(comment),
        ..
    } = syntax.finding.supported_fact()?
    else {
        return None;
    };
    let frame = ir.message_semantics.get(framing)?;
    let Fact::Framing {
        comment_prefix: Some(prefix),
        ..
    } = frame.finding.supported_fact()?
    else {
        return None;
    };
    let old = match comment {
        CommentBody::PrintableAscii => 0,
        CommentBody::NonemptyPrintableAscii => 1,
        CommentBody::NoComment => return None,
    };
    let mut evidence = BTreeSet::new();
    let mut minimum = None;
    for node in &ir.graph.nodes {
        if syntax.evidence.contains(&node.id)
            && let NodeData::Evidence { quote, .. } = &node.data
        {
            match witness(quote, prefix) {
                Witness::Unrelated => {}
                Witness::Ambiguous => return None,
                Witness::Minimum(n) => {
                    if minimum.replace(n).is_some_and(|prior| prior != n) {
                        return None;
                    }
                    evidence.insert(node.id.clone());
                }
            }
        }
    }
    if evidence.is_disjoint(&frame.evidence) {
        return None;
    }
    let minimum = minimum.filter(|&n| n != old)?;
    Some(Record {
        evidence,
        requires: BTreeSet::from([message_wire::SYNTAX_RECORD.into()]),
        finding: Finding::Structural {
            fact: Fact::TextCommentMinimum {
                syntax: message_wire::SYNTAX_RECORD.into(),
                minimum,
            },
        },
    })
}

pub(super) fn effective(
    records: &BTreeMap<String, Record>,
    reviewed: Option<CommentBody>,
) -> Option<CommentBody> {
    match records.get(RECORD).map(|r| &r.finding) {
        Some(Finding::Structural {
            fact: Fact::TextCommentMinimum { minimum: 0, .. },
        }) => Some(CommentBody::PrintableAscii),
        Some(Finding::Structural {
            fact: Fact::TextCommentMinimum { minimum: 1, .. },
        }) => Some(CommentBody::NonemptyPrintableAscii),
        _ => reviewed,
    }
}

#[cfg(test)]
#[path = "../../../../tests/workflows/message_comment_grammar_test.rs"]
mod tests;
