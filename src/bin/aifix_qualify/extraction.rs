// SPDX-License-Identifier: Apache-2.0

use super::{
    fixtures::{Result, read},
    metrics::{text, values},
};
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, fs,
    marker::PhantomData,
    path::Path,
};

pub(super) type Span = (usize, usize);
type Target<'a> = (&'a str, &'a str);
type Fragments = BTreeMap<String, Span>;

#[derive(Deserialize)]
#[serde(untagged)]
enum Anchors {
    One(String),
    Multiple(Vec<String>),
}

#[derive(Deserialize)]
pub(super) struct Property(String, pub(super) Option<String>, Option<Anchors>);

impl Property {
    pub(super) fn anchors(&self) -> &[String] {
        match &self.2 {
            Some(Anchors::One(anchor)) => std::slice::from_ref(anchor),
            Some(Anchors::Multiple(anchors)) => anchors,
            None => &[],
        }
    }
}

// Request order is part of the archived experiment, including keys within the
// reference's cases and targets. JSON Value sorts object keys.
pub(super) struct Ordered<T>(pub(super) Vec<(String, T)>);

impl<T> Default for Ordered<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> Ordered<T> {
    pub(super) fn get(&self, key: &str) -> Option<&T> {
        self.0
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, item)| item)
    }

    fn extend(&mut self, other: Self) {
        for (key, value) in other.0 {
            if let Some((_, entry)) = self.0.iter_mut().find(|(name, _)| *name == key) {
                *entry = value;
            } else {
                self.0.push((key, value));
            }
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Ordered<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct OrderedVisitor<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for OrderedVisitor<T> {
            type Value = Ordered<T>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an object with unique keys")
            }

            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut entries = Vec::new();
                let mut keys = BTreeSet::new();
                while let Some((key, value)) = map.next_entry::<String, T>()? {
                    if !keys.insert(key.clone()) {
                        return Err(serde::de::Error::custom(format!(
                            "Duplicate JSON field {key:?}"
                        )));
                    }
                    entries.push((key, value));
                }
                Ok(Ordered(entries))
            }
        }
        deserializer.deserialize_map(OrderedVisitor(PhantomData))
    }
}

#[derive(Deserialize)]
pub(super) struct Case {
    pub(super) section: String,
    pub(super) row: Option<Span>,
    pub(super) regions: Vec<Span>,
    pub(super) targets: Ordered<Property>,
}

#[derive(Deserialize)]
struct Amendment {
    section: Option<String>,
    pub(super) row: Option<Span>,
    regions: Option<Vec<Span>>,
    #[serde(default)]
    pub(super) targets: Ordered<Property>,
}

#[derive(Deserialize)]
pub(super) struct Reference {
    pub source_sha256: String,
    #[serde(default)]
    pub extends_pilot: bool,
    #[serde(default)]
    pub(super) shared: Vec<Span>,
    #[serde(default)]
    pub(super) sections: BTreeMap<String, Vec<Span>>,
    pub(super) cases: Ordered<Case>,
    #[serde(default)]
    amend_cases: Ordered<Amendment>,
    #[serde(default)]
    complete_payload_references: Vec<String>,
}

pub(super) fn pilot_path() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/qualification/fixtures/extraction-pilot.json")
}

impl Reference {
    pub(super) fn load(path: &Path) -> Result<Self> {
        let mut reference: Self = serde_json::from_slice(&fs::read(path)?)?;
        if reference.extends_pilot {
            let pilot: Self = serde_json::from_slice(&fs::read(pilot_path())?)?;
            if pilot.source_sha256 != reference.source_sha256 {
                return Err("Inherited pilot uses different original source bytes".into());
            }
            reference.shared = pilot.shared;
            let mut cases = pilot.cases;
            cases.extend(reference.cases);
            reference.cases = cases;
            let mut sections = pilot.sections;
            sections.extend(reference.sections);
            reference.sections = sections;
            for (owner, change) in std::mem::take(&mut reference.amend_cases).0 {
                let (_, case) = reference
                    .cases
                    .0
                    .iter_mut()
                    .find(|(key, _)| *key == owner)
                    .ok_or_else(|| format!("Unknown amended owner {owner}"))?;
                if let Some(section) = change.section {
                    case.section = section;
                }
                if let Some(row) = change.row {
                    case.row = Some(row);
                }
                if let Some(regions) = change.regions {
                    case.regions = regions;
                }
                case.targets.extend(change.targets);
            }
        }
        Ok(reference)
    }

    pub(super) fn property(&self, (owner, property): Target<'_>) -> &Property {
        self.cases
            .get(owner)
            .unwrap()
            .targets
            .get(property)
            .unwrap()
    }

    pub(super) fn question(&self, target: Target<'_>) -> &str {
        &self.property(target).0
    }

    pub(super) fn validate(&self, source: &str) -> Result<()> {
        for (owner, case) in &self.cases.0 {
            if !self.sections.contains_key(&case.section) {
                return Err(format!("Missing section {} for {owner}", case.section).into());
            }
            for &(start, end) in case.regions.iter().chain(case.row.iter()) {
                if start >= end || source.get(start..end).is_none() {
                    return Err(format!("Invalid reference span {start}..{end}").into());
                }
            }
            for (name, property) in &case.targets.0 {
                if property.1.is_some()
                    && (property.anchors().is_empty()
                        || property
                            .anchors()
                            .iter()
                            .any(|needle| matches(source, needle, &case.regions).is_empty()))
                {
                    return Err(
                        format!("Missing original reference witness for {owner}/{name}").into(),
                    );
                }
            }
        }
        Ok(())
    }
}

pub(super) fn inside((a, b): Span, ranges: &[Span]) -> bool {
    ranges.iter().any(|&(start, end)| start <= a && b <= end)
}

pub(super) fn matches(source: &str, needle: &str, ranges: &[Span]) -> Vec<Span> {
    if needle.is_empty() {
        return Vec::new();
    }
    ranges
        .iter()
        .filter_map(|&(start, end)| source.get(start..end).map(|text| (start, text)))
        .flat_map(|(start, segment)| {
            segment
                .match_indices(needle)
                .map(move |(offset, text)| (start + offset, start + offset + text.len()))
        })
        .collect()
}

fn union(ranges: impl IntoIterator<Item = Span>) -> Vec<Span> {
    let mut ranges: Vec<_> = ranges.into_iter().collect();
    ranges.sort_unstable();
    let mut result: Vec<Span> = Vec::new();
    for (start, end) in ranges {
        if let Some(previous) = result.last_mut()
            && start <= previous.1
        {
            previous.1 = previous.1.max(end);
        } else {
            result.push((start, end));
        }
    }
    result
}

type OwnerRegions = BTreeMap<String, Vec<Span>>;

fn source_span(span: &Value) -> Result<Span> {
    Ok((
        serde_json::from_value(span["start"].clone())?,
        serde_json::from_value(span["end"].clone())?,
    ))
}

pub(super) fn retrieval(
    reference: &Reference,
    source: &str,
    path: Option<&Path>,
) -> Result<(OwnerRegions, BTreeMap<String, usize>)> {
    let Some(path) = path else {
        return Ok((BTreeMap::new(), BTreeMap::new()));
    };
    let plan = read(path)?;
    if plan["coordinate_space"] != "original_source_utf8_bytes"
        || plan["document"]["source_bytes"] != source.len()
    {
        return Err("Source plan must cover the original document bytes".into());
    }
    let mut candidates: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
    for row in values(&plan["source_occurrences"])
        .map(|item| &item["source"])
        .filter(|row| row["role"] == "declaration_candidate")
    {
        let (start, end) = source_span(&row["span"])?;
        let token = text(&row["token"])?;
        if source.get(start..end) != Some(token) {
            return Err("Source plan selector differs from its original bytes".into());
        }
        candidates.entry(token.into()).or_default().push(row);
    }
    let mut retrieved = BTreeMap::new();
    for (owner, _) in &reference.cases.0 {
        let rows = candidates.entry(owner.clone()).or_default();
        if let [row] = rows.as_slice() {
            let spans = [&row["region"]]
                .into_iter()
                .chain(values(&row["continuation"]))
                .chain(values(&row["caption_origin"]))
                .chain(
                    ["heading", "direction_context", "corroboration"]
                        .map(|key| &row[key])
                        .into_iter()
                        .filter(|row| !row.is_null()),
                )
                .map(source_span)
                .collect::<Result<_>>()?;
            retrieved.insert(owner.clone(), spans);
        }
    }
    Ok((
        retrieved,
        candidates
            .into_iter()
            .map(|(owner, rows)| (owner, rows.len()))
            .collect(),
    ))
}

pub(super) struct Plan<'a> {
    pub mode: &'static str,
    pub targets: Vec<Target<'a>>,
    pub ranges: Vec<Span>,
}

pub(super) fn plans<'a>(
    reference: &'a Reference,
    length: usize,
    retrieved: &OwnerRegions,
) -> Vec<Plan<'a>> {
    let mut result = Vec::new();
    let mut all = Vec::new();
    let sections = reference
        .cases
        .0
        .iter()
        .map(|(_, case)| &case.section)
        .collect::<BTreeSet<_>>();
    for section in sections {
        let owners: Vec<_> = reference
            .cases
            .0
            .iter()
            .filter(|(_, case)| &case.section == section)
            .collect();
        let combined = |ranges: &[Span]| union(reference.shared.iter().chain(ranges).copied());
        let common = union(
            reference
                .shared
                .iter()
                .chain(owners.iter().flat_map(|(_, case)| &case.regions))
                .copied(),
        );
        let section_ranges = combined(&reference.sections[section]);
        let mut section_targets = Vec::new();
        for (owner, case) in owners {
            let targets: Vec<_> = case
                .targets
                .0
                .iter()
                .map(|(name, _)| (owner.as_str(), name.as_str()))
                .collect();
            for &target in &targets {
                result.push(Plan {
                    mode: "property-common",
                    targets: vec![target],
                    ranges: common.clone(),
                });
            }
            let dossier = combined(&case.regions);
            let mut modes = vec![
                ("message-common", common.clone()),
                ("message-dossier", dossier.clone()),
                ("message-quote", dossier.clone()),
                ("message-row", case.row.into_iter().collect()),
                ("message-section", section_ranges.clone()),
            ];
            if let Some(regions) = retrieved.get(owner) {
                modes.push(("message-retrieved", combined(regions)));
            }
            modes.push(("message-two-stage", dossier));
            result.extend(modes.into_iter().map(|(mode, ranges)| Plan {
                mode,
                ranges,
                targets: targets.clone(),
            }));
            section_targets.extend(targets);
        }
        all.extend(section_targets.iter().copied());
        result.push(Plan {
            mode: "section-common",
            ranges: common,
            targets: section_targets,
        });
    }
    result.push(Plan {
        mode: "whole-document",
        targets: all,
        ranges: vec![(0, length)],
    });
    result
}

pub(super) fn fragment_index(source: &str, plans: &[Plan<'_>]) -> Result<Fragments> {
    let mut cuts = BTreeSet::from([0, source.len()]);
    let bytes = source.as_bytes();
    cuts.extend(
        bytes
            .iter()
            .enumerate()
            .filter_map(|(i, b)| (*b == b'\n').then_some(i + 1)),
    );
    for (start, _) in bytes.iter().enumerate().filter(|(_, b)| **b == b'<') {
        let rest = &bytes[start..];
        if rest
            .get(..3)
            .is_some_and(|tag| tag.eq_ignore_ascii_case(b"<tr"))
            && rest
                .get(3)
                .is_some_and(|c| *c == b'>' || c.is_ascii_whitespace())
        {
            cuts.insert(start);
        }
        if rest
            .get(..4)
            .is_some_and(|tag| tag.eq_ignore_ascii_case(b"</tr"))
        {
            let whitespace = rest[4..]
                .iter()
                .take_while(|c| c.is_ascii_whitespace())
                .count();
            if rest.get(4 + whitespace) == Some(&b'>') {
                cuts.insert(start + 5 + whitespace);
            }
        }
    }
    for &(start, end) in plans.iter().flat_map(|plan| &plan.ranges) {
        if start >= end || source.get(start..end).is_none() {
            return Err(format!("Invalid source byte range {start}..{end}").into());
        }
        cuts.extend([start, end]);
    }
    Ok(cuts
        .iter()
        .zip(cuts.iter().skip(1))
        .filter(|&(&start, &end)| !bytes[start..end].iter().all(u8::is_ascii_whitespace))
        .map(|(&start, &end)| (format!("S{start:06}"), (start, end)))
        .collect())
}

pub(super) fn supplied_fragments(index: &Fragments, ranges: &[Span]) -> Fragments {
    index
        .iter()
        .filter(|&(_, &span)| inside(span, ranges))
        .map(|(key, &span)| (key.clone(), span))
        .collect()
}

#[derive(Deserialize)]
#[serde(untagged)]
enum UniqueJson {
    Object(Ordered<UniqueJson>),
    Array(Vec<UniqueJson>),
    Scalar(Primitive),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Primitive {
    Null,
    Boolean(bool),
    Number(serde_json::Number),
    Text(String),
}

impl From<UniqueJson> for Value {
    fn from(value: UniqueJson) -> Self {
        match value {
            UniqueJson::Object(object) => Self::Object(
                object
                    .0
                    .into_iter()
                    .map(|(key, value)| (key, value.into()))
                    .collect(),
            ),
            UniqueJson::Array(items) => Self::Array(items.into_iter().map(Into::into).collect()),
            UniqueJson::Scalar(Primitive::Null) => Self::Null,
            UniqueJson::Scalar(Primitive::Boolean(value)) => Self::Bool(value),
            UniqueJson::Scalar(Primitive::Number(value)) => Self::Number(value),
            UniqueJson::Scalar(Primitive::Text(value)) => Self::String(value),
        }
    }
}

pub(super) fn parse_claims(content: &str, array: bool) -> (Option<Vec<Value>>, bool) {
    let Ok(value) = serde_json::from_str::<UniqueJson>(content) else {
        return (None, false);
    };
    let mut value = Value::from(value);
    let is_array = value.is_array();
    let claims = if is_array {
        value
    } else {
        value.get_mut("claims").map(Value::take).unwrap_or_default()
    };
    if let Value::Array(items) = claims
        && items
            .iter()
            .all(|item| item["owner"].is_string() && item["property"].is_string())
    {
        return (Some(items), is_array == array);
    }
    (None, false)
}

pub(super) struct Grading<'a> {
    pub reference: &'a Reference,
    pub source: &'a str,
    pub plan: &'a Plan<'a>,
    pub fragments: &'a Fragments,
    pub quotes: bool,
}

impl Grading<'_> {
    pub(super) fn grade(
        &self,
        claims: Option<&[Value]>,
        conforming: bool,
    ) -> Result<(Vec<Value>, Vec<Value>)> {
        let mut grouped: Vec<(Target<'_>, Vec<&Value>)> = Vec::new();
        for claim in claims.unwrap_or_default() {
            let target = (text(&claim["owner"])?, text(&claim["property"])?);
            if let Some((_, items)) = grouped.iter_mut().find(|(key, _)| *key == target) {
                items.push(claim);
            } else {
                grouped.push((target, vec![claim]));
            }
        }
        let rows = self
            .plan
            .targets
            .iter()
            .map(|&target| {
                let candidates = grouped
                    .iter()
                    .position(|(key, _)| *key == target)
                    .map(|index| grouped.remove(index).1)
                    .unwrap_or_default();
                self.row(target, &candidates, claims.is_some(), conforming)
            })
            .collect::<Result<_>>()?;
        Ok((
            rows,
            grouped
                .into_iter()
                .flat_map(|(_, items)| items.into_iter().cloned())
                .collect(),
        ))
    }

    fn row(
        &self,
        target: Target<'_>,
        candidates: &[&Value],
        parsed: bool,
        conforming: bool,
    ) -> Result<Value> {
        let (owner, property) = target;
        let wanted = self.reference.property(target);
        let owned = union(
            self.reference
                .cases
                .get(owner)
                .unwrap()
                .regions
                .iter()
                .copied(),
        );
        let original: Vec<_> = wanted
            .anchors()
            .iter()
            .map(|needle| matches(self.source, needle, &owned))
            .collect();
        if wanted.1.is_some() && (original.is_empty() || original.iter().any(Vec::is_empty)) {
            return Err(
                format!("Missing original reference witness for {owner}/{property}").into(),
            );
        }
        let visible = (!original.is_empty()).then(|| {
            original
                .iter()
                .all(|spans| spans.iter().any(|&span| inside(span, &self.plan.ranges)))
        });
        let claim = if let [item] = candidates {
            *item
        } else {
            &Value::Null
        };
        let value = &claim["value"];
        let references = &claim["evidence"];
        let valid_value = claim.get("value").is_some() && (value.is_null() || value.is_string());
        let schema = valid_value
            && references.as_array().is_some_and(|items| {
                items
                    .iter()
                    .all(|reference| reference.as_str().is_some_and(|s| !s.is_empty()))
            });
        let others = union(
            self.reference
                .cases
                .0
                .iter()
                .filter(|(name, _)| name != owner)
                .flat_map(|(_, case)| case.regions.iter().copied()),
        );
        let mut foreign = false;
        let mut valid_reference = schema;
        let mut resolved = BTreeSet::new();
        if schema {
            for reference in values(references).map(|reference| reference.as_str().unwrap()) {
                let spans = if self.quotes {
                    matches(self.source, reference, &self.plan.ranges)
                } else {
                    self.fragments.get(reference).copied().into_iter().collect()
                };
                valid_reference &= !spans.is_empty();
                foreign |= !spans.is_empty()
                    && spans
                        .iter()
                        .all(|&span| inside(span, &others) && !inside(span, &owned));
                resolved.extend(spans);
            }
        }
        let witnesses: Vec<_> = resolved
            .iter()
            .copied()
            .filter(|&span| inside(span, &owned))
            .collect();
        let correct = valid_value && value.as_str() == wanted.1.as_deref();
        let entails = !original.is_empty()
            && original
                .iter()
                .all(|group| group.iter().any(|&span| inside(span, &witnesses)));
        let status = match () {
            _ if !parsed => "malformed_response",
            _ if !schema && candidates.len() > 1 => "duplicate_claim",
            _ if !schema => "missing_or_malformed_claim",
            _ if value.is_null() && wanted.1.is_none() && values(references).count() == 0 => {
                "correct_unknown"
            }
            _ if value.is_null() => "abstained_or_invalid_unknown",
            _ if !correct && wanted.1.is_none() => "unsupported_value",
            _ if !correct => "incorrect_value",
            _ if !valid_reference || values(references).count() == 0 => {
                "missing_or_invalid_reference"
            }
            _ if foreign => "reference_belongs_to_adjacent_owner",
            _ if !entails && visible != Some(true) => "source_witness_unavailable",
            _ if !entails => "reference_does_not_establish_property",
            _ => "correct_witnessed",
        };
        Ok(json!({
            "owner":owner, "property":property, "expected":wanted.1, "original_witnesses":original,
            "source_witness_in_prompt":visible, "proposed":value, "raw_value_correct":correct,
            "status":if conforming { status } else { "malformed_response" }, "parsed_claim_status":status,
            "references":references, "resolved_spans":resolved, "owned_spans":witnesses
        }))
    }
}

impl Reference {
    pub(super) fn payload_results(&self, runs: &[Value]) -> Result<Option<Value>> {
        if self.complete_payload_references.is_empty() {
            return Ok(None);
        }
        let mut by_mode = BTreeMap::<_, Vec<_>>::new();
        for run in runs {
            by_mode.entry(text(&run["mode"])?).or_default().push(run);
        }
        let mut outcomes = BTreeMap::new();
        for (mode, runs) in by_mode {
            let mut owners = BTreeMap::new();
            for owner in &self.complete_payload_references {
                let case = self
                    .cases
                    .get(owner)
                    .ok_or("Unknown owner in complete payload references")?;
                let extras: Vec<_> = runs
                    .iter()
                    .flat_map(|row| values(&row["extra_claims"]))
                    .filter(|claim| claim["owner"] == *owner)
                    .collect();
                let mut satisfied = extras.is_empty();
                let mut statuses = BTreeMap::new();
                for (property, expected) in &case.targets.0 {
                    let matched: Vec<_> = runs
                        .iter()
                        .flat_map(|row| values(&row["claims"]))
                        .filter(|claim| claim["owner"] == *owner && claim["property"] == *property)
                        .collect();
                    let status = if let [row] = &matched[..] {
                        text(&row["status"])?
                    } else {
                        "missing_or_duplicate"
                    };
                    satisfied &= status
                        == if expected.1.is_some() {
                            "correct_witnessed"
                        } else {
                            "correct_unknown"
                        };
                    statuses.insert(property, status);
                }
                owners.insert(owner, json!({"direction":"outgoing", "reference_satisfied":satisfied, "status_by_property":statuses, "extra_claims":extras}));
            }
            outcomes.insert(mode, owners);
        }
        Ok(Some(serde_json::to_value(outcomes)?))
    }
}

#[cfg(test)]
#[path = "../../../tests/qualification/extraction_test.rs"]
mod tests;
