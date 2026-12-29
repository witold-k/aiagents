// SPDX-License-Identifier: Apache-2.0

use super::atomic_two_stage::{call, content, safe_label, transport};
use super::experiment_receipts::Receipts;
use super::fixtures::{Result, output_directory, read, sha, write};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Experiment {
    source_sha256: String,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    question: String,
    excerpts: Vec<[usize; 2]>,
    expected: Value,
    witness: Option<Witness>,
    literal_control: Option<[String; 2]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Witness {
    excerpt: usize,
    contains: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    answer: Value,
    #[serde(deserialize_with = "Option::deserialize")]
    excerpt: Option<usize>,
    #[serde(deserialize_with = "Option::deserialize")]
    quote: Option<String>,
}

fn unique_in(text: &str, part: &str) -> bool {
    // rfind also detects overlapping occurrences of the same byte sequence.
    !part.is_empty()
        && text
            .find(part)
            .is_some_and(|first| text.rfind(part) == Some(first))
}

fn decode<T: DeserializeOwned>(choice: &Value) -> std::result::Result<T, &'static str> {
    if choice["finish_reason"] == "length" {
        return Err("truncated");
    }
    let raw = content(choice).ok_or("incomplete_completion")?;
    serde_json::from_str(raw).map_err(|error| {
        if error.is_data() {
            "schema_error"
        } else {
            "invalid_json"
        }
    })
}

fn consistent(answer: Answer) -> std::result::Result<Answer, &'static str> {
    match &answer.answer {
        Value::Null if answer.excerpt.is_none() && answer.quote.is_none() => Ok(answer),
        Value::String(_) if answer.excerpt.is_some() && answer.quote.is_some() => Ok(answer),
        Value::Null | Value::String(_) => Err("inconsistent_answer_and_citation"),
        _ => Err("schema_error"),
    }
}

fn grade_parsed(
    parsed: std::result::Result<Answer, &'static str>,
    case: &Case,
    texts: &[&str],
) -> Value {
    let reply = parsed.as_ref().ok();
    let correct = reply.is_some_and(|r| r.answer == case.expected);
    let cited = reply.and_then(|r| Some((r.excerpt?, r.quote.as_deref()?)));
    let exact = cited.is_some_and(|(n, quote)| {
        n.checked_sub(1)
            .and_then(|i| texts.get(i))
            .is_some_and(|s| unique_in(s, quote))
    });
    let witness = match (cited, &case.witness) {
        (None, _) => "no_citation",
        (Some(_), _) if !exact => "missing_or_nonunique_quote",
        (Some(_), None) => "no_supporting_witness",
        (Some((n, _)), Some(w)) if n != w.excerpt => "different_excerpt",
        (Some((_, quote)), Some(w)) if quote.contains(&w.contains) => "decisive_witness",
        _ => "different_passage",
    };
    let grounded = correct && witness == "decisive_witness";
    let outcome = match &parsed {
        Err(reason) => *reason,
        Ok(r) if r.answer.is_null() && correct => "correct_abstention",
        Ok(r) if r.answer.is_null() => "missed_answer",
        Ok(_) if !correct => "wrong_answer",
        Ok(_) if grounded => "grounded_positive",
        Ok(_) => "correct_without_witness",
    };
    json!({
        "id":case.id, "expected":case.expected, "outcome":outcome,"citation":witness,
        "answer_correct":correct, "grounded_positive":grounded,
        "correct_abstention":correct && case.expected.is_null(),
        "unsupported_positive":reply.is_some_and(|r| !r.answer.is_null()) && !grounded,
        "schema_or_completion_failure":parsed.is_err(), "exact_quote":exact,
    })
}

fn grade(choice: &Value, case: &Case, texts: &[&str]) -> Value {
    grade_parsed(decode(choice).and_then(consistent), case, texts)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReferenceAnswer {
    answer: Value,
    #[serde(deserialize_with = "Option::deserialize")]
    excerpt: Option<usize>,
    #[serde(deserialize_with = "Option::deserialize")]
    reference: Option<usize>,
}

// Keep the entire excerpt visible in its original order, including adjacent
// cells and continued rows. Only the citation unit changes.
fn clauses(text: &str) -> Vec<&str> {
    let mut ends = Vec::new();
    for boundary in ["</td>", "</th>", "\n", ". "] {
        ends.extend(text.match_indices(boundary).map(|(i, s)| i + s.len()));
    }
    ends.push(text.len());
    ends.sort_unstable();
    ends.dedup();
    let mut start = 0;
    ends.into_iter()
        .filter_map(|end| {
            let part = &text[start..end];
            start = end;
            (!part.is_empty()).then_some(part)
        })
        .collect()
}

fn grade_reference(choice: &Value, case: &Case, texts: &[&str], refs: &[Vec<&str>]) -> Value {
    let parsed = decode::<ReferenceAnswer>(choice).and_then(|r| {
        let quote = r.reference.map(|id| {
            r.excerpt
                .and_then(|n| n.checked_sub(1))
                .and_then(|i| refs.get(i))
                .and_then(|list| id.checked_sub(1).and_then(|i| list.get(i)))
                .copied()
                .unwrap_or("")
                .trim()
                .to_owned()
        });
        consistent(Answer {
            answer: r.answer,
            excerpt: r.excerpt,
            quote,
        })
    });
    grade_parsed(parsed, case, texts)
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [
        source,
        cases,
        output,
        mode,
        endpoint,
        model,
        seed,
        cap,
        options @ ..,
    ] = args
    else {
        return Err("Usage: paired-properties SOURCE CASES OUTPUT --port PORT|--replay DIR MODEL SEED OUTPUT_TOKENS [--references|--interpretation] [CASE_ID]".into());
    };
    let (variant, selection) = match options {
        [v, rest @ ..] if matches!(v.as_str(), "--references" | "--interpretation") => {
            (v.as_str(), rest)
        }
        rest => ("control", rest),
    };
    let selected = match selection {
        [] => None,
        [id] if safe_label(id) => Some(id.as_str()),
        _ => return Err("Expected at most one comparison case ID".into()),
    };
    let source_path = Path::new(source);
    let source_hash = sha(source_path)?;
    let source = fs::read_to_string(source_path)?;
    let cases_path = Path::new(cases);
    let cases_hash = sha(cases_path)?;
    let experiment: Experiment = serde_json::from_value(read(cases_path)?)?;
    if source_hash != experiment.source_sha256 {
        return Err("Source differs from the frozen comparison".into());
    }
    let (seed, cap) = (seed.parse::<u64>()?, cap.parse::<u32>()?);
    let mut ids = BTreeSet::new();
    let mut prepared = Vec::new();
    for case in &experiment.cases {
        if !safe_label(&case.id) || !ids.insert(&case.id) {
            return Err("Invalid or duplicate comparison case ID".into());
        }
        let texts: Vec<_> = case
            .excerpts
            .iter()
            .map(|[a, b]| {
                source
                    .get(*a..*b)
                    .filter(|text| !text.is_empty())
                    .ok_or("Invalid source excerpt")
            })
            .collect::<std::result::Result<_, _>>()?;
        if case.expected.is_null() != case.witness.is_none()
            || case.witness.as_ref().is_some_and(|w| {
                !texts
                    .get(w.excerpt.wrapping_sub(1))
                    .is_some_and(|text| unique_in(text, &w.contains))
            })
        {
            return Err(format!("Invalid frozen reference for {}", case.id).into());
        }
        if selected.is_none_or(|id| id == case.id) {
            prepared.push((case, texts));
        }
    }
    if prepared.is_empty() {
        return Err("No matching comparison cases".into());
    }
    let output = output_directory(Path::new(output))?;
    let receipts = Receipts {
        output: &output,
        source: transport(mode, endpoint)?,
    };
    let mut results = Vec::new();
    for (case, texts) in prepared {
        let excerpts: Vec<_> = texts
            .iter()
            .enumerate()
            .map(|(i, text)| json!({"number":i+1, "original":text}))
            .collect();
        let task = json!({"question":case.question, "excerpts":excerpts});
        let mut request = json!({
            "model": model, "seed": seed, "temperature": 0, "max_tokens": cap,
            "messages": [
                {"role":"system","content":"Answer the exact source question. Return a JSON object with answer (one string or null when the supplied source cannot establish the claim), excerpt (its one-based number or null on abstention), and quote (one verbatim decisive substring copied from that excerpt or null on abstention). Follow the requested answer form. Check the original owner, direction, role and conditions. Treat examples and other owners as distinct from the current definition."},
                {"role":"user","content":task.to_string()}
            ],
            "response_format":{"type":"json_schema","json_schema":{"name":"source_property","schema":{
                "type":"object","additionalProperties":false,"required":["answer","excerpt","quote"],
                "properties":{
                    "answer":{"type":["string","null"]},
                    "excerpt":{"type":["integer","null"]},
                    "quote":{"type":["string","null"]}
                }
            }}}
        });
        let mut refs = Vec::new();
        if variant == "--references" {
            refs = texts.iter().map(|text| clauses(text)).collect();
            let excerpts: Vec<_> = refs
                .iter()
                .enumerate()
                .map(|(i, list)| {
                    let clauses: Vec<_> = list
                        .iter()
                        .enumerate()
                        .map(|(j, text)| json!({"reference":j+1, "original":text}))
                        .collect();
                    json!({"number":i+1, "clauses":clauses})
                })
                .collect();
            request["messages"][1]["content"] =
                json!(json!({"question":case.question,"excerpts":excerpts}).to_string());
            request["messages"][0]["content"] = json!(
                "Answer the exact source question. Return a JSON object with answer (one string or null when the supplied source cannot establish the claim), excerpt (its one-based number or null on abstention), and reference (the number of one decisive clause in that excerpt or null on abstention). Follow the requested answer form. Check the original owner, direction, role and conditions. Treat examples and other owners as distinct from the current definition."
            );
            let schema = &mut request["response_format"]["json_schema"]["schema"];
            schema["required"] = json!(["answer", "excerpt", "reference"]);
            schema["properties"]
                .as_object_mut()
                .unwrap()
                .remove("quote");
            schema["properties"]["reference"] = json!({"type":["integer","null"]});
        } else if variant == "--interpretation" {
            let instruction = request["messages"][0]["content"].as_str().unwrap();
            request["messages"][0]["content"] = json!(format!(
                "{instruction} Identify which clause governs the actor and circumstance in the question. Apply its requirement, permission or recommendation only under its stated condition. An example illustrates a value; a consequence describes an effect. If the requested property is unspecified, return all three fields as JSON null."
            ));
        }
        let (choice, usage) = call(&receipts, &case.id, request)?;
        let mut result = if variant == "--references" {
            grade_reference(&choice, case, &texts, &refs)
        } else {
            grade(&choice, case, &texts)
        };
        let mechanical = case.literal_control.as_ref().and_then(|[before, after]| {
            let mut candidates = texts.iter().filter_map(|text| {
                let (_, tail) = text.split_once(before)?;
                let (literal, _) = tail.split_once(after)?;
                Some(literal.trim())
            });
            candidates.next().filter(|_| candidates.next().is_none())
        });
        result["mechanical_answer"] = json!(mechanical);
        result["mechanical_correct"] =
            json!(mechanical.is_some_and(|literal| case.expected == literal));
        result["call"] = usage;
        results.push(result);
    }
    write(
        &output.join("result.json"),
        &json!({
            "source_sha256":source_hash, "cases_sha256":cases_hash, "model":model,
            "seed":seed, "output_tokens":cap, "mode":mode, "variant":variant, "cases":results,
        }),
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/paired_properties_test.rs"]
mod tests;
