// SPDX-License-Identifier: Apache-2.0

//! Measure a narrow English clause grammar on a published unresolved field.
//! A matched phrase has no executable meaning. The caller retains its original
//! offsets and the inactive policy remains unknown.

use super::{
    fixtures::{Result, output_directory, read, sha, write},
    historical_records::evidence,
    metrics::{entries, load_master, text, values},
};
use serde_json::{Value, json};
use std::path::Path;

fn name(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|c| c.is_alphabetic() || c == '-')
}

fn participant(words: &str) -> bool {
    let noun = words
        .strip_prefix("The ")
        .or_else(|| words.strip_prefix("the "))
        .unwrap_or(words);
    name(noun)
        && !["nobody", "someone", "anyone", "it", "example"]
            .contains(&noun.to_ascii_lowercase().as_str())
}

fn sender(sentence: &str) -> Option<&str> {
    let (actor, object) = [" sends ", " transmits "]
        .iter()
        .find_map(|verb| sentence.split_once(verb))?;
    let destination = ["this to ", "this record to ", "this message to "]
        .iter()
        .find_map(|prefix| object.strip_prefix(prefix))?;
    let receiver = destination
        .rsplit_once(' ')
        .filter(|(_, adverb)| name(adverb) && adverb.ends_with("ly"))
        .map_or(destination, |(to, _)| to);
    (participant(actor) && participant(receiver)).then_some(actor)
}

fn one_sender(declaration: &str) -> Option<(&str, &str)> {
    let mut found = declaration
        .split('.')
        .map(str::trim)
        .filter_map(|s| sender(s).map(|actor| (actor, s)));
    let item = found.next()?;
    found.next().is_none().then_some(item)
}

fn field_prefix<'a>(sentence: &'a str, label: &str) -> Option<&'a str> {
    let phrase = sentence
        .strip_prefix("The ")
        .or_else(|| sentence.strip_prefix("the "))?
        .strip_prefix(label)?;
    phrase
        .strip_prefix(" parameter ")
        .or_else(|| phrase.strip_prefix(" field "))
}

fn accompanying_advice(sentence: &str, label: &str, actor: &str) -> bool {
    let Some((condition, response)) = sentence
        .strip_prefix("If ")
        .and_then(|s| s.split_once(", "))
    else {
        return false;
    };
    let condition = condition.strip_prefix("the ").unwrap_or(condition);
    let actor = actor.strip_prefix("The ").unwrap_or(actor);
    condition
        .split_once(' ')
        .is_some_and(|(subject, predicate)| {
            subject.eq_ignore_ascii_case(actor) && !predicate.is_empty()
        })
        && field_prefix(response, label)
            .is_some_and(|s| s.starts_with("should ") && s.len() > "should ".len())
}

fn mandate<'a>(note: &'a str, field: &str, actor: &str) -> Option<(&'a str, &'a str)> {
    let mut found = None;
    for sentence in note.trim().strip_suffix('.')?.split('.').map(str::trim) {
        if accompanying_advice(sentence, field, actor) {
            continue;
        }
        let predicate = field_prefix(sentence, field)?;
        let condition = [
            "is mandatory if ",
            "is mandatory when ",
            "is required if ",
            "is required when ",
        ]
        .iter()
        .find_map(|prefix| predicate.strip_prefix(prefix))?;
        if condition.is_empty() || !condition.split(' ').all(name) || found.is_some() {
            return None;
        }
        found = Some((sentence, condition));
    }
    found
}

fn span(source: &str, part: &str) -> Result<[usize; 2]> {
    let start = (part.as_ptr() as usize)
        .checked_sub(source.as_ptr() as usize)
        .ok_or("Passage outside original")?;
    let end = start.checked_add(part.len()).ok_or("Invalid passage end")?;
    if source.get(start..end) != Some(part) {
        return Err("Passage outside original".into());
    }
    Ok([start, end])
}

fn measure(source: &str, ir: &Value) -> Result<Vec<Value>> {
    let records = &ir["message_semantics"];
    let mut results = Vec::new();
    for (id, dossier) in entries(records) {
        let Some(subject) = id.strip_suffix(":source_field_context_issue") else {
            continue;
        };
        let operative = &records[format!("{subject}:operative")];
        let declaration: Vec<_> = values(&operative["evidence"])
            .map(|v| evidence(source, text(v)?))
            .collect::<Result<_>>()?;
        let [(start, end, _)] = declaration.as_slice() else {
            continue;
        };
        let mut actors = Vec::new();
        for edge in values(&ir["graph"]["edges"])
            .filter(|e| e["kind"] == "evidence" && e["role"] == "table_cell")
        {
            let id = text(&edge["to"])?;
            let (low, high) = id
                .strip_prefix("evidence:")
                .and_then(|s| s.split_once(':'))
                .ok_or("Malformed source cell address")?;
            if low == high {
                continue;
            }
            let (low, high, cell) = evidence(source, id)?;
            if *start <= low
                && high <= *end
                && let Some(actor) = one_sender(cell)
            {
                actors.push(actor);
            }
        }
        for proof in values(&dossier["requires"]) {
            let fact = &records[text(proof)?]["finding"]["fact"];
            if fact["kind"] != "documented_field_unit" || fact["message"] != subject {
                continue;
            }
            let label = text(&fact["label"])?;
            let mut candidates = Vec::new();
            if let [(actor, declaration)] = actors.as_slice() {
                for proof in values(&dossier["evidence"]) {
                    let (low, _, note) = evidence(source, text(proof)?)?;
                    if low >= *end
                        && let Some((clause, condition)) = mandate(note, label, actor)
                    {
                        candidates.push(json!({"actor":span(source,actor)?,"declaration":span(source,declaration)?,
                            "clause":span(source,clause)?,"condition":span(source,condition)?}));
                    }
                }
            }
            results.push(
                json!({"subject":subject,"field":label,"candidates":candidates,"inactive":null}),
            );
        }
    }
    Ok(results)
}

fn control(case: &Value) -> Result<Value> {
    let declaration = text(&case["declaration"])?;
    let note = text(&case["note"])?;
    let field = text(&case["field"])?;
    let actual = one_sender(declaration).and_then(|(sender, _)| {
        let (_, condition) = mandate(note, field, sender)?;
        Some((sender, condition))
    });
    let outcome = match actual {
        Some((sender, condition)) if case["sender"] == sender && case["condition"] == condition => {
            "matched"
        }
        Some(_) if case["sender"].is_null() => "unsupported_attribution",
        Some(_) => "different_witness",
        None if case["sender"].is_null() => "correct_abstention",
        None => "missed",
    };
    Ok(json!({"id":text(&case["id"])?,"outcome":outcome,"actual":actual}))
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let (out, result) = match args {
        [master, out] => {
            let master = load_master(Path::new(master))?;
            (
                out,
                json!({"provenance":"diagnostic_from_published_master","fields":measure(&master.source,&master.ir)?}),
            )
        }
        [mode, fixture, out] if mode == "--controls" => {
            let path = Path::new(fixture);
            let input = read(path)?;
            let cases = input["cases"].as_array().ok_or("Missing source controls")?;
            let results = cases.iter().map(control).collect::<Result<Vec<_>>>()?;
            (
                out,
                json!({"fixture_sha256":sha(path)?,"provenance":"supplied_passages","cases":results}),
            )
        }
        _ => {
            return Err(
                "Usage: field-clause-witness MASTER OUTPUT | --controls FIXTURE OUTPUT".into(),
            );
        }
    };
    let out = output_directory(Path::new(out))?;
    write(&out.join("results.json"), &result)
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/field_clause_witness_test.rs"]
mod tests;
