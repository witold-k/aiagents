// SPDX-License-Identifier: Apache-2.0

use super::{
    Case, Experiment,
    premises::{self, Reference},
};
use crate::fixtures::{Result, read};
use aiagents::utils::stringutils::overlapping_match_offsets;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

#[derive(Deserialize)]
struct Withdrawal {
    from: String,
    id: String,
    expected: String,
}

#[derive(Deserialize)]
struct Source {
    spellings: Vec<String>,
    without_declaration: Vec<Withdrawal>,
}

#[derive(Deserialize)]
struct Menu {
    base_reference: String,
    sources: BTreeMap<String, Source>,
}

pub(super) fn load(
    path: &Path,
    hash: &str,
    text: &str,
) -> Result<(Experiment, BTreeMap<String, Reference>, Vec<String>)> {
    let mut menu: Menu = serde_json::from_value(read(path)?)?;
    let reference = Path::new(&menu.base_reference);
    if reference.file_name().map(Path::new) != Some(reference) {
        return Err("Invalid base reference file".into());
    }
    let source = menu
        .sources
        .remove(hash)
        .ok_or("Missing source name inventory")?;
    let (mut baseline, mut references) =
        premises::load(&path.with_file_name(reference), hash, text, false)?;
    for remove in source.without_declaration {
        let template = baseline
            .cases
            .iter()
            .find(|c| c.id == remove.from)
            .ok_or("Missing withdrawal template")?;
        let mut reference = references[&template.id].clone();
        reference.expected = remove.expected;
        let mut case = template.clone();
        case.id = remove.id;
        case.expected = Some(reference.expected.clone());
        case.spans
            .retain(|span| !(span.start <= reference.owner[0] && reference.owner[1] <= span.end));
        if case.spans.len() + 1 != template.spans.len() {
            return Err("Withdrawal must remove exactly one owner excerpt".into());
        }
        references.insert(case.id.clone(), reference);
        baseline.cases.push(case);
    }
    Ok((baseline, references, source.spellings))
}

#[derive(Serialize)]
pub(super) struct Mention<'a> {
    excerpt: usize,
    spelling: &'a str,
    original: [usize; 2],
    context: &'a str,
}

pub(super) fn mentions<'a>(case: &Case, source: &'a str, spellings: &[String]) -> Vec<Mention<'a>> {
    let mut mentions = Vec::new();
    let part_of_name = |c: char| c.is_alphanumeric() || c == '_';
    for (number, span) in case.spans.iter().enumerate() {
        let text = &source[span.clone()];
        for name in spellings.iter().filter(|s| !s.is_empty()) {
            for start in overlapping_match_offsets(text, name) {
                let end = start + name.len();
                let before = &text[..start];
                let after = &text[end..];
                if before.chars().next_back().is_some_and(part_of_name)
                    || after.chars().next().is_some_and(part_of_name)
                {
                    continue;
                }
                let left = before.char_indices().nth_back(40).map_or(0, |(i, _)| i);
                let right = end + after.char_indices().nth(40).map_or(after.len(), |(i, _)| i);
                mentions.push(Mention {
                    excerpt: number + 1,
                    spelling: &text[start..end],
                    original: [span.start + start, span.start + end],
                    context: &text[left..right],
                });
            }
        }
    }
    mentions.sort_by_key(|m| std::cmp::Reverse(m.original));
    mentions
}

pub(super) fn number(
    body: &mut Value,
    claim: &str,
    excerpts: &[&str],
    menu: Option<&[Mention<'_>]>,
) {
    let excerpts: Vec<_> = excerpts
        .iter()
        .enumerate()
        .map(|(i, text)| json!({"number":i+1,"text":text}))
        .collect();
    let mut data = json!({"proposition":claim,"excerpts":excerpts});
    if let Some(mentions) = menu {
        data["mentions"] = json!(mentions.iter().enumerate().map(|(i,m)|json!({"number":i+1,"excerpt":m.excerpt,"spelling":m.spelling,"context":m.context})).collect::<Vec<_>>());
    }
    body["messages"][1]["content"] = json!(data.to_string());
}

pub(super) fn grade(
    reference: &Reference,
    mentions: &[Mention<'_>],
    source: &str,
    review: Option<&Value>,
    grade: &mut Value,
) {
    let selected = review
        .and_then(|v| v["owner"].as_u64())
        .and_then(|v| usize::try_from(v).ok())
        .and_then(|n| n.checked_sub(1))
        .and_then(|i| mentions.get(i));
    let correct = selected.is_some_and(|m| m.original == reference.owner);
    let name = &source[reference.owner[0]..reference.owner[1]];
    let same_name = |m: &&Mention<'_>| m.spelling == name;
    let first = mentions.iter().find(same_name);
    let source_first = mentions.iter().rev().find(same_name);
    let positive = review.is_some_and(|v| v["verdict"] == "supported");
    grade["owner_extent"] = json!(selected.map(|m| m.original));
    grade["owner_matches_declaration"] = json!(correct);
    grade["mechanically_bound_positive"] =
        json!(positive && correct && !grade["clause_extent"].is_null());
    grade["fully_witnessed_positive"] = json!(
        positive
            && correct
            && grade["clause_covers_frozen_core"] == true
            && reference.expected == "supported"
    );
    grade["offered_occurrences"] = json!(mentions);
    grade["source_first_exact_name_correct"] =
        json!(source_first.is_some_and(|m| m.original == reference.owner));
    grade["first_listed_exact_name_correct"] =
        json!(first.is_some_and(|m| m.original == reference.owner));
    grade["declaration_offered"] = json!(mentions.iter().any(|m| m.original == reference.owner));
}
