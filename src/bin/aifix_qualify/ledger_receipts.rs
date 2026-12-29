// SPDX-License-Identifier: Apache-2.0

use super::{
    fixtures::Result,
    metrics::{entries, sha_bytes, text, values},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

pub struct Archive {
    pub path: PathBuf,
    pub turns: BTreeMap<u64, Turn>,
}

pub struct Turn {
    pub request: String,
    pub reply_hash: String,
    pub reply: String,
    pub reply_id: Value,
    pub model: String,
    pub instruction: String,
    pub context: String,
    pub usage: Value,
    pub passages: Vec<String>,
}

impl Turn {
    pub fn report(&self, number: u64) -> Value {
        json!({
            "turn":number,"request_sha256":self.request,"reply_sha256":self.reply_hash,
            "reply_id":self.reply_id,"reply":self.reply,"usage":self.usage,
            "model":self.model,"instruction":self.instruction,
        })
    }
}

impl Archive {
    pub fn load(path: &Path) -> Result<Self> {
        let path = path.canonicalize()?;
        let mut turns = BTreeMap::new();
        for entry in fs::read_dir(&path)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(turn) = name
                .to_str()
                .and_then(|name| name.strip_suffix(".request.json"))
            else {
                continue;
            };
            let request = fs::read(entry.path())?;
            let reply = fs::read(path.join(format!("{turn}.reply.json")))?;
            let envelope: Value = serde_json::from_slice(&request)?;
            let response: Value = serde_json::from_slice(&reply)?;
            let content = values(&envelope["messages"])
                .map(|message| text(&message["content"]))
                .collect::<Result<Vec<_>>>()?
                .join("\n");
            let info = Turn {
                request: sha_bytes(&request)?,
                reply_hash: sha_bytes(&reply)?,
                reply: text(&response["choices"][0]["message"]["content"])?.into(),
                reply_id: response["id"].clone(),
                model: text(&envelope["model"])?.into(),
                instruction: content.lines().next().unwrap_or_default().into(),
                usage: response["usage"].clone(),
                passages: source_passages(&content),
                context: content,
            };
            let number = turn.parse()?;
            if turns.insert(number, info).is_some() {
                return Err(format!("Duplicate receipt turn {number}").into());
            }
        }
        Ok(Self { path, turns })
    }

    pub fn turn(&self, number: u64) -> Result<&Turn> {
        self.turns
            .get(&number)
            .ok_or_else(|| format!("Missing receipt turn {number}").into())
    }
}

fn strings<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
    if let Some(string) = value.as_str() {
        out.push(string);
    } else {
        for child in values(value).chain(entries(value).map(|(_, v)| v)) {
            strings(child, out);
        }
    }
}

pub fn source_passages(content: &str) -> Vec<String> {
    let source = content
        .split_once("\n=== CONTEXT ===\n")
        .map_or(content, |(_, body)| body);
    let mut decoder = serde_json::Deserializer::from_str(source).into_iter::<Value>();
    if let Some(Ok(parsed)) = decoder.next() {
        let excerpts = parsed
            .get("numbered_excerpts")
            .or_else(|| parsed.get("original_excerpts"));
        if let Some(body) = excerpts.or_else(|| {
            source[decoder.byte_offset()..]
                .trim()
                .is_empty()
                .then_some(&parsed)
        }) {
            let mut passages = Vec::new();
            strings(body, &mut passages);
            return passages.into_iter().map(str::to_owned).collect();
        }
    }
    let source = source
        .split_once("\nProposed field:")
        .map_or(source, |(head, _)| head);
    let source = source
        .split_once("\nClaim\n")
        .map_or(source, |(head, _)| head);
    vec![source.into()]
}

pub fn align(
    reference: &Archive,
    measured: &Archive,
    cited: &BTreeSet<u64>,
) -> Result<BTreeMap<u64, u64>> {
    fn group(archive: &Archive) -> BTreeMap<(&str, &str), Vec<u64>> {
        let mut result = BTreeMap::<_, Vec<_>>::new();
        for (number, turn) in &archive.turns {
            result
                .entry((turn.request.as_str(), turn.reply.as_str()))
                .or_default()
                .push(*number);
        }
        result
    }
    let before = group(reference);
    let after = group(measured);
    let mut mapping = BTreeMap::new();
    for (key, old) in before {
        if !old.iter().any(|number| cited.contains(number)) {
            continue;
        }
        let new = after.get(&key).map_or([].as_slice(), Vec::as_slice);
        if new.len() != old.len() {
            return Err(format!(
                "Cannot align cited turns: identical bodies and answers occurred {} and {} times",
                old.len(),
                new.len()
            )
            .into());
        }
        mapping.extend(
            old.into_iter()
                .zip(new.iter().copied())
                .filter(|(number, _)| cited.contains(number)),
        );
    }
    if mapping.len() != cited.len() {
        return Err("Missing original cited turns".into());
    }
    Ok(mapping)
}

pub fn cost(archive: &Archive) -> Value {
    let mut groups = BTreeMap::<&str, [u64; 3]>::new();
    for row in archive.turns.values() {
        let prompt = &row.instruction;
        let stage = if prompt.starts_with("# Extract Message Tables") {
            "window_extraction"
        } else if prompt.starts_with("Extract only outgoing logical payload values") {
            "individual_payload_proposal"
        } else if [
            "Does the cited specification support",
            "Audit this individual logical",
            "Independently verify",
            "Independently audit",
        ]
        .iter()
        .any(|prefix| prompt.starts_with(prefix))
        {
            "independent_field_or_payload_review"
        } else if [
            "Read the marked count and ordered field column",
            "Interpret only the exact",
            "Extract only the requested",
            "Reconcile the current outgoing payload",
        ]
        .iter()
        .any(|prefix| prompt.starts_with(prefix))
        {
            "focused_recovery_proposal"
        } else {
            "other"
        };
        let [requests, prompt, completion] = groups.entry(stage).or_default();
        *requests += 1;
        *prompt += row.usage["prompt_tokens"].as_u64().unwrap_or(0);
        *completion += row.usage["completion_tokens"].as_u64().unwrap_or(0);
    }
    Value::Object(groups.into_iter().map(|(stage, [requests,prompt,completion])| (
        stage.into(),json!({"requests":requests,"prompt_tokens":prompt,"completion_tokens":completion})
    )).collect())
}
