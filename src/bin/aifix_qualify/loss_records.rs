// SPDX-License-Identifier: Apache-2.0

//! Compare recorded typed values against independent facets. Unsupported
//! comparisons stay open. IDs and matching prose are never sufficient alone.

use super::{
    loss_reference::Property,
    metrics::{entries, values},
    source_atlas::Span,
};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn span(v: &Value) -> Option<Span> {
    Some([
        v["start"].as_u64()?.try_into().ok()?,
        v["end"].as_u64()?.try_into().ok()?,
    ])
}
pub(super) fn covers(a: Span, b: Span) -> bool {
    a[0] <= b[0] && b[1] <= a[1]
}
pub(super) fn binding(f: &Value) -> Option<String> {
    let b = &f["binding"];
    match b["kind"].as_str()? {
        "position" => Some(format!("#{}", b["index"].as_u64()?)),
        "key" => Some(b["name"].as_str()?.into()),
        "indexed_key" => Some(format!("{}*", b["prefix"].as_str()?)),
        _ => None,
    }
}
fn scalar(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn value_set(v: &Value) -> Option<String> {
    let xs = v
        .as_array()?
        .iter()
        .map(scalar)
        .collect::<Option<Vec<_>>>()?;
    Some(xs.join(","))
}

fn norm_unit(s: &str) -> &str {
    match s {
        "second" | "sec" | "s" => "seconds",
        "seconds since GPS epoch" | "seconds since the GPS epoch" | "GPS epoch seconds" => {
            "GPS seconds"
        }
        "degree" | "deg" => "degrees",
        "metres" | "m" => "meters",
        "Hertz" | "hertz" => "Hz",
        other => other,
    }
}
pub(super) fn normalized(k: &str, s: &str) -> String {
    match k {
        "unit" => norm_unit(s).to_owned(),
        "choices" | "terminators" => s
            .split(',')
            .map(str::trim)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
            .join(","),
        "direction" => s.to_ascii_lowercase(),
        _ => s.into(),
    }
}

fn parameter_facet(f: &Value, k: &str) -> Option<String> {
    let value = &f["value"];
    match k {
        "binding" => Some("present".into()),
        "type" => Some(
            match value["kind"].as_str()? {
                "logical_decimal" => "decimal",
                "logical_integer" | "integer_enumeration" => "integer",
                "logical_text" => "text",
                _ => return None,
            }
            .into(),
        ),
        "unit" => scalar(&f["unit"]),
        "presence" => scalar(&f["presence"]["kind"]),
        "choices" => value_set(&value["values"]),
        "fixed" => value["values"]
            .as_array()
            .filter(|v| v.len() == 1)
            .and_then(|v| scalar(&v[0])),
        "default" => scalar(&f["default"]["value"]),
        "lower_index" => scalar(&f["binding"]["domain"]["minimum"]),
        "upper_index" if f["binding"]["kind"] == "indexed_key" => {
            Some(scalar(&f["binding"]["domain"]["maximum"]).unwrap_or_else(|| "unbounded".into()))
        }
        "range" if value["kind"] == "integer_enumeration" => {
            Some(format!("enumerated:{}", value_set(&value["values"])?))
        }
        "range" => Some(format!(
            "{}..{}",
            scalar(&value["minimum"])?,
            scalar(&value["maximum"])?
        )),
        _ => None,
    }
}

pub(super) fn comparable(k: &str) -> bool {
    matches!(
        k,
        "binding"
            | "type"
            | "unit"
            | "presence"
            | "choices"
            | "fixed"
            | "default"
            | "lower_index"
            | "upper_index"
            | "range"
            | "printed_count"
            | "printed_minimum"
            | "minimum"
            | "operative"
            | "direction"
            | "encoding"
            | "separator"
            | "terminators"
            | "comment_prefix"
            | "comment_minimum"
            | "receive_short"
            | "receive_extra"
            | "omission"
    ) || k.starts_with("meaning.")
}

pub(super) struct Records<'a> {
    pub records: &'a Value,
    pub evidence: BTreeMap<&'a str, Span>,
    declarations: BTreeMap<(Span, &'a str), BTreeSet<&'a str>>,
}

#[derive(Default, Serialize, Debug)]
pub(super) struct Matches {
    pub supported: Vec<String>,
    pub different: Vec<(String, String)>,
    pub unwitnessed: Vec<String>,
    pub unscoped: Vec<String>,
    pub other_owner: Vec<String>,
}

impl<'a> Records<'a> {
    pub fn new(ir: &'a Value, source: &str) -> Self {
        let nodes: BTreeMap<_, _> = values(&ir["graph"]["nodes"])
            .filter_map(|n| Some((n["id"].as_str()?, n)))
            .collect();
        let evidence: BTreeMap<_, _> = nodes
            .iter()
            .filter_map(|(&id, n)| {
                let s = span(&n["span"])?;
                (n["kind"] == "evidence"
                    && n["quote"]
                        .as_str()
                        .is_some_and(|q| source.get(s[0]..s[1]) == Some(q)))
                .then_some((id, s))
            })
            .collect();
        let mut declarations: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
        for (owner, index) in entries(&ir["message_index"]) {
            for decl in values(&index["declarations"])
                .filter_map(Value::as_str)
                .filter_map(|id| nodes.get(id))
            {
                for alt in values(&decl["alternatives"]) {
                    if let (Some(name), Some(s)) = (
                        alt["name"].as_str(),
                        alt["name_evidence"]
                            .as_str()
                            .and_then(|id| evidence.get(id)),
                    ) {
                        declarations
                            .entry((*s, name))
                            .or_default()
                            .insert(owner.as_str());
                    }
                }
            }
        }
        Self {
            records: &ir["message_semantics"],
            evidence,
            declarations,
        }
    }
    pub fn owners(&self, s: Span, name: &str) -> Vec<&str> {
        self.declarations
            .get(&(s, name))
            .into_iter()
            .flatten()
            .copied()
            .collect()
    }
    pub fn cited(&self, row: &Value) -> Vec<Span> {
        values(&row["evidence"])
            .filter_map(Value::as_str)
            .filter_map(|id| self.evidence.get(id).copied())
            .collect()
    }
    fn bound(&self, f: &Value) -> Option<String> {
        if let Some(b) = binding(f) {
            return Some(b);
        }
        if let Some(key) = f["key"].as_str() {
            return Some(key.into());
        }
        let parameter = f["parameter"].as_str()?;
        binding(&self.records[parameter]["finding"]["fact"])
    }
    fn facet(&self, p: &Property, f: &Value) -> Option<String> {
        let s = &p.subject;
        let k = s.property.as_str();
        let kind = f["kind"].as_str()?;
        if kind == "documented_field_unit" && k == "unit" && f["label"] == s.binding {
            return scalar(&f["unit"]);
        }
        let sole_documented_operand = kind == "documented_field_property"
            && f["binding"]["kind"] == "payload"
            && s.binding == "#0";
        if s.binding != "@"
            && !sole_documented_operand
            && self.bound(f).as_deref() != Some(&s.binding)
        {
            return None;
        }
        if kind == "parameter" && s.binding != "@" {
            return parameter_facet(f, k);
        }
        if kind == "documented_field_property" {
            let property = &f["property"];
            return match (property["kind"].as_str()?, k) {
                ("binding", "binding") => Some("present".into()),
                ("binding", "lower_index") => scalar(&f["binding"]["domain"]["minimum"]),
                ("binding", "upper_index")
                    if f["binding"]["kind"] == "indexed_key"
                        && f["binding"]["domain"]["maximum"].is_null() =>
                {
                    Some("unbounded".into())
                }
                ("binding", "upper_index") => scalar(&f["binding"]["domain"]["maximum"]),
                ("value_type", "type") => {
                    parameter_facet(&serde_json::json!({"value": property["value"]}), k)
                }
                ("primitive_type", "type") => scalar(&property["value"]),
                ("unit", "unit") => scalar(&property["unit"]),
                ("literal_domain", "choices") => value_set(&property["values"]),
                ("integer_interval", "range") => Some(format!(
                    "{}..{}",
                    property["minimum"].as_i64()?,
                    property["maximum"].as_i64()?
                )),
                _ => None,
            };
        }
        match (kind, k) {
            ("documented_integer_interval", "range") => Some(format!(
                "{}..{}",
                f["minimum"].as_i64()?,
                f["maximum"].as_i64()?
            )),
            ("operative_definition", "operative") => Some("true".into()),
            ("cardinality" | "open_cardinality", "minimum" | "printed_minimum") => {
                scalar(&f["minimum"])
            }
            ("cardinality", "printed_count") => scalar(&f["maximum"]),
            ("text_wire_message", "direction") => Some(format!(
                "{} to {}",
                f["sender"].as_str()?,
                f["receiver"].as_str()?
            )),
            ("named_omission_default", "default") => scalar(&f["spelling"]),
            ("named_value_domain", "choices") => value_set(&f["values"]),
            ("named_value_meanings" | "enumeration_meanings", k) if k.starts_with("meaning.") => {
                scalar(&f["labels"][&k[8..]])
            }
            ("single_response_on_omission", "omission") => Some("single response".into()),
            ("framing", "encoding") => scalar(&f["encoding"]),
            ("framing", "separator") if values(&f["field_separators"]).any(|v| v == " ") => {
                Some("space".into())
            }
            ("framing", "terminators") => Some(
                values(&f["delimiters"])
                    .filter_map(Value::as_str)
                    .map(|d| match d {
                        "\n" => "LF",
                        "\r\n" => "CRLF",
                        v => v,
                    })
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            ("framing", "comment_prefix") => scalar(&f["comment_prefix"]),
            ("text_wire_syntax", "comment_minimum") => Some(
                match f["comment"].as_str()? {
                    "nonempty_printable_ascii" => "1",
                    "printable_ascii" => "0",
                    _ => return None,
                }
                .into(),
            ),
            ("text_wire_syntax", "receive_short") if f["short"] == "continue_without_value" => {
                Some("tolerate".into())
            }
            ("text_wire_syntax", "receive_extra") if f["tail"] == "ignore" => {
                Some("ignore trailing".into())
            }
            _ => None,
        }
    }
    pub fn matches(&self, p: &Property, owners: &[&str]) -> Matches {
        let mut result = Matches::default();
        for (id, row) in entries(self.records) {
            if !matches!(
                row["finding"]["status"].as_str(),
                Some("structural" | "model_supported" | "reviewed")
            ) {
                continue;
            }
            let f = &row["finding"]["fact"];
            let Some(actual) = self.facet(p, f) else {
                continue;
            };
            let owner = owners.iter().any(|o| {
                id.strip_prefix("message_semantic:")
                    .and_then(|s| s.strip_prefix(o))
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))
            });
            let shared = p.declaration.is_none() && !id.starts_with("message_semantic:entity:");
            let cited = self.cited(row);
            let grounded = p
                .witnesses
                .iter()
                .any(|w| cited.iter().any(|c| covers(*c, *w)));
            let actual_normalized = normalized(&p.subject.property, &actual);
            let equal = std::iter::once(&p.subject.expected)
                .chain(&p.equivalent_wording)
                .any(|expected| actual_normalized == normalized(&p.subject.property, expected));
            if !owner && !shared {
                if grounded
                    && equal
                    && p.declaration.is_some()
                    && p.subject.binding != "@"
                    && p.witnesses.iter().any(|w| cited.contains(w))
                {
                    result.other_owner.push(id.clone());
                }
            } else if !grounded {
                if equal {
                    result.unwitnessed.push(id.clone());
                }
            } else if p.subject.branch != "-" || kind_is_conditioned(f) {
                // No branch can be inferred from an owner-wide parameter.
                result.unscoped.push(id.clone());
            } else if equal {
                result.supported.push(id.clone());
            } else {
                result.different.push((id.clone(), actual));
            }
        }
        result
    }
}

fn kind_is_conditioned(fact: &Value) -> bool {
    fact["kind"] == "documented_field_property" && fact["when"].is_string()
}
