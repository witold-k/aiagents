// SPDX-License-Identifier: Apache-2.0

//! Context offered for review, never a semantic admission. Use three distinct
//! source occurrences: the owning definition, a separate wire discriminator,
//! and the potential governing clause inside the same table.

use serde::Serialize;
use simplelexer::tablelexer::DocumentAnalysis;
use std::collections::{BTreeMap, BTreeSet};

type Span = [usize; 2];
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub(crate) struct Link {
    pub key: String,
    pub value: String,
    pub frame: Span,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub(crate) struct Passage {
    pub span: Span,
    pub anchor: Span,
    pub role: &'static str,
    pub selectors: Vec<Link>,
}

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
fn token(source: &str, needle: &str) -> bool {
    source.match_indices(needle).any(|(i, _)| {
        !source[..i].chars().next_back().is_some_and(word)
            && !source[i + needle.len()..].chars().next().is_some_and(word)
    })
}

fn frames(source: &str, table: Span, owner: &str, row: &str) -> Vec<Link> {
    let mut links = BTreeMap::new();
    for (i, _) in source.match_indices(owner) {
        if (table[0]..table[1]).contains(&i) || source[..i].chars().next_back().is_some_and(word) {
            continue;
        }
        let tail = &source[i + owner.len()..];
        if !tail.starts_with([' ', '\t']) {
            continue;
        }
        let t = tail.trim_start_matches([' ', '\t']);
        let key = t.split(|c: char| !word(c)).next().unwrap_or("");
        if key.is_empty() || !token(row, key) {
            continue;
        }
        let Some(v) = t.strip_prefix(key).and_then(|s| s.strip_prefix('=')) else {
            continue;
        };
        let value = v.split(|c: char| !word(c)).next().unwrap_or("");
        if value.is_empty() || !token(row, value) {
            continue;
        }
        let end = i + owner.len() + tail.len() - t.len() + key.len() + 1 + value.len();
        links
            .entry((key.to_owned(), value.to_owned()))
            .or_insert([i, end]);
    }
    links
        .into_iter()
        .map(|((key, value), frame)| Link { key, value, frame })
        .collect()
}

fn modal(text: &str) -> bool {
    text.split(|c: char| !c.is_alphabetic()).any(|s| {
        ["must", "will", "may", "shall", "requires", "required"]
            .iter()
            .any(|m| s.eq_ignore_ascii_case(m))
    })
}

fn example(text: &str) -> bool {
    let t = text.trim_start().to_ascii_lowercase();
    [
        "for example",
        "example:",
        "worked exchange",
        "worked example",
    ]
    .iter()
    .any(|s| t.starts_with(s))
}

fn refers_to_previous(text: &str, previous: &str) -> bool {
    let mut words = text.split_whitespace();
    if !words
        .next()
        .is_some_and(|s| s.eq_ignore_ascii_case("these") || s.eq_ignore_ascii_case("those"))
    {
        return false;
    }
    let Some(noun) = words.next().map(|s| s.trim_matches(|c: char| !word(c))) else {
        return false;
    };
    noun.len() >= 3
        && previous
            .split(|c: char| !word(c))
            .next_back()
            .filter(|s| !s.is_empty())
            .is_some_and(|s| s.eq_ignore_ascii_case(noun))
}

pub(crate) fn retrieve(source: &str, owner: &str, declaration: Span) -> Vec<Passage> {
    if owner.is_empty() || !owner.chars().all(word) {
        return vec![];
    }
    let analysis = DocumentAnalysis::parse(source);
    for item in &analysis.tables {
        let table = analysis.table(item);
        let Some(start) = table
            .rows
            .iter()
            .position(|row| [row.span.start, row.span.end] == declaration)
        else {
            continue;
        };
        let Some(place) = item.grid.placements.iter().find(|p| {
            p.row == start && p.column == 0 && source.get(p.span.start..p.span.end) == Some(owner)
        }) else {
            continue;
        };
        let text = &source[declaration[0]..declaration[1]];
        let lower = text.to_ascii_lowercase();
        if !lower.contains("respon") && !lower.contains("reply") {
            continue;
        }
        let links = frames(source, [table.span.start, table.span.end], owner, text);
        if links.is_empty() {
            continue;
        }
        let mut result = Vec::new();
        let mut previous: Option<(usize, Span, Vec<Link>)> = None;
        for index in start + 1..table.rows.len() {
            let cells: Vec<_> = item
                .grid
                .placements
                .iter()
                .filter(|p| p.row == index)
                .collect();
            if index >= start + place.rowspan
                && cells
                    .iter()
                    .any(|p| p.column == 0 && !source[p.span.start..p.span.end].trim().is_empty())
            {
                break;
            }
            let mut selected_this_row = None;
            for cell in &cells {
                if cell.column == 0 {
                    continue;
                }
                let span = [cell.span.start, cell.span.end];
                let text = &source[span[0]..span[1]];
                if text.is_empty() || text.len() > 1800 {
                    continue;
                }
                let lower = text.to_ascii_lowercase();
                let found: Vec<_> = links
                    .iter()
                    .filter(|l| token(text, &l.value))
                    .cloned()
                    .collect();
                if example(text) {
                    let forms: Vec<_> = found
                        .into_iter()
                        .filter(|l| text.contains(&format!("{owner} {}={}", l.key, l.value)))
                        .collect();
                    if !forms.is_empty() {
                        result.push(Passage {
                            span,
                            anchor: span,
                            role: "worked example only",
                            selectors: forms,
                        });
                    }
                    continue;
                }
                if lower.contains("format") && token(&lower, "minimum") {
                    let forms: Vec<_> = found
                        .iter()
                        .filter(|l| text.contains(&format!("{owner} {}={}", l.key, l.value)))
                        .cloned()
                        .collect();
                    if forms.len() == 1 {
                        result.push(Passage {
                            span,
                            anchor: span,
                            role: "printed minimum form for matched selector only",
                            selectors: forms,
                        });
                        continue;
                    }
                }
                if !found.is_empty()
                    && (lower.contains("respon") || lower.contains("reply"))
                    && modal(text)
                    && !lower.starts_with("string")
                {
                    result.push(Passage {
                        span,
                        anchor: span,
                        role: "branch clause for review",
                        selectors: found.clone(),
                    });
                    selected_this_row = Some((index, span, found));
                } else if let Some((prior, anchor, selectors)) = &previous
                    && *prior + 1 == index
                    && refers_to_previous(
                        text,
                        source[anchor[0]..anchor[1]].trim_end_matches(|c: char| !word(c)),
                    )
                {
                    result.push(Passage {
                        span,
                        anchor: *anchor,
                        role: "explicit plural reference to preceding clause",
                        selectors: selectors.clone(),
                    });
                }
            }
            if let Some((_, anchor, selectors)) = &selected_this_row {
                for cell in cells {
                    let span = [cell.span.start, cell.span.end];
                    let t = &source[span[0]..span[1]];
                    if span != *anchor
                        && cell.column > 0
                        && t.contains('=')
                        && t.len() <= 800
                        && !example(t)
                    {
                        result.push(Passage {
                            span,
                            anchor: *anchor,
                            role: "field column on branch row",
                            selectors: selectors.clone(),
                        });
                    }
                }
            }
            previous = selected_this_row;
        }
        let bytes: usize = result.iter().map(|p| p.span[1] - p.span[0]).sum();
        // Keep the entire bounded offer or abstain; dropping a later competing
        // alternative to fit a budget would bias the review.
        let unique: BTreeSet<_> = result
            .iter()
            .filter(|p| p.role == "branch clause for review")
            .flat_map(|p| p.selectors.iter().map(|l| &l.value))
            .collect();
        return if bytes <= 5500 && unique.len() >= 2 {
            result
        } else {
            Vec::new()
        };
    }
    vec![]
}
