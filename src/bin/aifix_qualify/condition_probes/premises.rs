// SPDX-License-Identifier: Apache-2.0

use super::{Case, Experiment};
use crate::fixtures::{Result, read};
use aiagents::utils::stringutils::overlapping_match_offsets;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

#[derive(Deserialize)]
struct Additional {
    id: String,
    same_excerpts: String,
    group: String,
    claim: String,
    expected: String,
}

#[derive(Deserialize)]
struct Frozen {
    base_cases: String,
    anchors: BTreeMap<String, [usize; 2]>,
    groups: BTreeMap<String, (String, [usize; 2])>,
    additional: Vec<Additional>,
}

#[derive(Clone)]
pub(super) struct Reference {
    pub(super) owner_name: String,
    pub(super) owner: [usize; 2],
    clause: [usize; 2],
    pub(super) expected: String,
}

pub(super) fn load(
    path: &Path,
    hash: &str,
    source: &str,
    controls: bool,
) -> Result<(Experiment, BTreeMap<String, Reference>)> {
    let mut frozen: BTreeMap<String, Frozen> = serde_json::from_value(read(path)?)?;
    let frozen = frozen
        .remove(hash)
        .ok_or("Source missing from frozen premise reference")?;
    let base = Path::new(&frozen.base_cases);
    if base.file_name().map(Path::new) != Some(base) {
        return Err("Invalid base case file".into());
    }
    let mut experiment: Experiment = serde_json::from_value(read(&path.with_file_name(base))?)?;
    let mut groups = BTreeMap::new();
    let mut additional = Vec::new();
    for extra in frozen.additional {
        let template = experiment
            .cases
            .iter()
            .find(|c| c.id == extra.same_excerpts)
            .ok_or("Missing original evidence template")?;
        groups.insert(extra.id.clone(), extra.group);
        additional.push(Case {
            id: extra.id,
            claim: extra.claim,
            spans: template.spans.clone(),
            synthetic: None,
            expected: Some(extra.expected),
        });
    }
    if controls {
        experiment.cases.clear();
    }
    experiment.cases.extend(additional);
    let mut references = BTreeMap::new();
    for case in &experiment.cases {
        let group = groups
            .get(&case.id)
            .map(String::as_str)
            .or_else(|| case.id.split_once('-').map(|(group, _)| group))
            .ok_or("Missing reference group")?;
        let (owner, clause) = frozen.groups.get(group).ok_or("Unknown reference group")?;
        let anchor = *frozen
            .anchors
            .get(owner)
            .ok_or("Missing original owner occurrence")?;
        if source.get(anchor[0]..anchor[1]) != Some(owner)
            || source.get(clause[0]..clause[1]).is_none_or(str::is_empty)
        {
            return Err("Invalid reference extent".into());
        }
        let expected = case
            .expected
            .clone()
            .filter(|v| matches!(v.as_str(), "supported" | "insufficient" | "contradicted"))
            .ok_or("Missing frozen disposition")?;
        references.insert(
            case.id.clone(),
            Reference {
                owner_name: owner.clone(),
                owner: anchor,
                clause: *clause,
                expected,
            },
        );
    }
    Ok((experiment, references))
}

pub(super) fn request(body: &mut Value, offered: bool) -> Result<()> {
    let system = body["messages"][0]["content"]
        .as_str()
        .ok_or("Missing reviewer instructions")?;
    body["messages"][0]["content"] = if offered {
        json!(format!(
            "{system} Identify the declaration of the owner whose rule is under review and, separately, the decisive clause for your verdict. Select the numbered mention in its declaration, preserving case. A reference to the owner elsewhere is not its declaration. For the clause return its one-based excerpt number and a unique exact quote there. If a necessary premise is absent use null for that locator."
        ))
    } else {
        json!(format!(
            "{system} Identify the declaration of the owner whose rule is under review and, separately, the decisive clause for your verdict. For each locator give the one-based excerpt number and an exact quote long enough to identify its occurrence there. A reference to another owner is not its declaration. If a necessary premise is absent use null for that locator."
        ))
    };
    let locator = json!({"anyOf":[{"type":"null"},{"type":"object","additionalProperties":false,
        "required":["excerpt","quote"],"properties":{"excerpt":{"type":"integer"},"quote":{"type":"string"}}}]});
    let schema = &mut body["response_format"]["json_schema"]["schema"];
    schema["required"] = json!(["verdict", "reason", "owner", "clause"]);
    let properties = schema["properties"]
        .as_object_mut()
        .ok_or("Missing review properties")?;
    properties.remove("quotes");
    properties.insert(
        "owner".into(),
        if offered {
            json!({"anyOf":[{"type":"null"},{"type":"integer"}]})
        } else {
            locator.clone()
        },
    );
    properties.insert("clause".into(), locator);
    Ok(())
}

pub(super) fn locate(source: &str, case: &Case, locator: &Value) -> Option<[usize; 2]> {
    let index = usize::try_from(locator["excerpt"].as_u64()?)
        .ok()?
        .checked_sub(1)?;
    let quote = locator["quote"].as_str().filter(|s| !s.trim().is_empty())?;
    let span = case.spans.get(index)?;
    let mut offsets = overlapping_match_offsets(source.get(span.clone())?, quote);
    let start = span.start + offsets.next()?;
    offsets
        .next()
        .is_none()
        .then_some([start, start + quote.len()])
}

// Diagnostic upper bound when the reviewer copied text but gave the wrong
// excerpt number. Repeated occurrences remain distinct.
fn quote_occurrences(source: &str, case: &Case, locator: &Value) -> Vec<[usize; 2]> {
    let Some(quote) = locator["quote"].as_str().filter(|s| !s.trim().is_empty()) else {
        return Vec::new();
    };
    case.spans
        .iter()
        .flat_map(|span| {
            overlapping_match_offsets(&source[span.clone()], quote).map(|local| {
                let start = span.start + local;
                [start, start + quote.len()]
            })
        })
        .collect()
}

impl Reference {
    pub(super) fn grade(&self, case: &Case, source: &str, review: Option<&Value>) -> Value {
        let verdict = review.and_then(|v| v["verdict"].as_str());
        let owner = review.and_then(|v| locate(source, case, &v["owner"]));
        let clause = review.and_then(|v| locate(source, case, &v["clause"]));
        let includes =
            |outer: [usize; 2], inner: [usize; 2]| outer[0] <= inner[0] && outer[1] >= inner[1];
        let bound_owner = owner.is_some_and(|span| includes(span, self.owner));
        let bound_clause = clause.is_some_and(|span| includes(span, self.clause));
        let owner_anywhere = review
            .map(|v| quote_occurrences(source, case, &v["owner"]))
            .unwrap_or_default();
        let clause_anywhere = review
            .map(|v| quote_occurrences(source, case, &v["clause"]))
            .unwrap_or_default();
        json!({"expected":self.expected,"correct_disposition":verdict == Some(self.expected.as_str()),
            "owner_extent":owner,"clause_extent":clause,"owner_matches_declaration":bound_owner,
            "owner_quote_anywhere":owner_anywhere,"clause_quote_anywhere":clause_anywhere,
            "unique_owner_after_relocation":matches!(owner_anywhere.as_slice(), [span] if includes(*span,self.owner)),
            "unique_core_after_relocation":matches!(clause_anywhere.as_slice(), [span] if includes(*span,self.clause)),
            "clause_covers_frozen_core":bound_clause,"mechanically_bound_positive":verdict == Some("supported") && bound_owner && clause.is_some(),
            "fully_witnessed_positive":self.expected == "supported" && verdict == Some("supported") && bound_owner && bound_clause})
    }
}
