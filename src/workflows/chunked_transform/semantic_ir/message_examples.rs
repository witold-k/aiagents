// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Keep illustrative text separately attributable from a field's normative wire domain.

use super::*;
use crate::workflows::message_semantics::{Binding, Fact, Finding, PrintedSpelling, ValueType};

pub(super) const SUFFIX: &str = ":illustrative_field_spellings";

fn printed_words(source: &str, selector: &str, key: &str, separator: &str) -> Vec<PrintedSpelling> {
    let mut words = Vec::new();
    for block in crate::utils::stringutils::iter_fenced_blocks(source) {
        if !matches!(block.lang, None | Some("text" | "txt")) {
            continue;
        }
        for line in block.content.lines() {
            let mut tokens = line.split_ascii_whitespace();
            if tokens.next() == Some(selector)
                && let Some(literal) = tokens
                    .next()
                    .and_then(|token| token.strip_prefix(key)?.strip_prefix(separator))
                && !literal.is_empty()
                && literal.bytes().all(|b| b.is_ascii_alphabetic())
            {
                let offset = literal.as_ptr().addr() - source.as_ptr().addr();
                words.push(PrintedSpelling {
                    start_byte: offset,
                    spelling: literal.into(),
                });
            }
        }
    }
    words
}

pub(super) fn observations(
    records: &BTreeMap<String, Record>,
    source: &str,
) -> BTreeMap<String, Record> {
    let mut observations = BTreeMap::new();
    let bindings = records
        .iter()
        .filter_map(|(id, record)| match record.finding.supported_fact()? {
            Fact::TextWireUse {
                message, selector, ..
            }
            | Fact::TextWireMessage {
                message, selector, ..
            } => Some((message, selector, id)),
            _ => None,
        })
        .collect::<Vec<_>>();
    for (meaning_id, meaning) in records {
        let Finding::Structural {
            fact: Fact::EnumerationMeanings { parameter, .. },
        } = &meaning.finding
        else {
            continue;
        };
        let Some(Fact::Parameter {
            message,
            binding: Binding::Key { name, separator },
            value: ValueType::IntegerEnumeration { .. },
            ..
        }) = records
            .get(parameter)
            .and_then(|r| r.finding.supported_fact())
        else {
            continue;
        };
        let selectors: BTreeSet<_> = bindings
            .iter()
            .filter(|(owner, _, _)| *owner == message)
            .map(|(_, selector, _)| *selector)
            .collect();
        let mut selectors = selectors.into_iter();
        let Some(selector) = selectors.next().filter(|_| selectors.next().is_none()) else {
            continue;
        };
        if bindings
            .iter()
            .any(|(owner, other, _)| *other == selector && *owner != message)
        {
            continue;
        }
        let spellings = printed_words(source, selector, name, separator);
        if spellings.is_empty() {
            continue;
        }
        let mut requires = BTreeSet::from([parameter.clone(), meaning_id.clone()]);
        requires.extend(
            bindings
                .iter()
                .filter(|(owner, _, _)| *owner == message)
                .map(|(_, _, id)| (*id).clone()),
        );
        observations.insert(
            format!("{parameter}{SUFFIX}"),
            Record {
                requires,
                evidence: meaning.evidence.clone(),
                finding: Finding::Structural {
                    fact: Fact::IllustrativeFieldSpellings {
                        parameter: parameter.clone(),
                        observations: spellings,
                    },
                },
            },
        );
    }
    observations
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn illustrative_spellings_round_trip_through_the_tagged_semantic_record() {
        let finding = Finding::Structural {
            fact: Fact::IllustrativeFieldSpellings {
                parameter: "message_semantic:state".into(),
                observations: vec![PrintedSpelling {
                    start_byte: 37,
                    spelling: "enable".into(),
                }],
            },
        };
        let json = serde_json::to_string(&finding).unwrap();
        assert_eq!(serde_json::from_str::<Finding>(&json).unwrap(), finding);
    }

    #[test]
    fn only_owned_alphabetic_spellings_in_original_text_frames_are_observed() {
        let source = "intro é\n```txt\nSET mode=on # comment\nset mode=no\nSET Mode=off\nSET mode=01\nSET mode=1 # mode=maybe\nSET other=none # mode=bad\n```\n```rust\nSET mode=wrong\n```";
        assert_eq!(
            printed_words(source, "SET", "mode", "="),
            vec![PrintedSpelling {
                start_byte: source.find("on #").unwrap(),
                spelling: "on".into()
            }]
        );
    }
}
