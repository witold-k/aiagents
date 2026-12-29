// SPDX-License-Identifier: Apache-2.0

//! Trace citations and dependencies for an original byte interval. An enclosing
//! node is a retrieval observation. Only separately graded assertions of the
//! specified property are counted as semantic matches.

use super::{
    fixtures::{Result, read, sha, write},
    loss_records::{Records, covers},
    loss_reference::Reference,
    metrics::{entries, load_master, sha_bytes, values},
    source_atlas::Span,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

fn intersect(a: Span, b: Span) -> Option<Span> {
    let s = [a[0].max(b[0]), a[1].min(b[1])];
    (s[0] < s[1]).then_some(s)
}

fn dependencies<'a>(records: &'a Value, direct: &BTreeSet<&'a str>) -> BTreeSet<&'a str> {
    let mut reached = direct.clone();
    loop {
        let added: Vec<_> = entries(records)
            .filter(|(id, r)| {
                !reached.contains(id.as_str())
                    && values(&r["requires"])
                        .filter_map(Value::as_str)
                        .any(|s| reached.contains(s))
            })
            .map(|(id, _)| id.as_str())
            .collect();
        if added.is_empty() {
            break;
        }
        reached.extend(added);
    }
    reached.difference(direct).copied().collect()
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [reference, history, master, start, end, out] = args else {
        return Err("Usage: loss-passage REFERENCE HISTORY MASTER START END OUTPUT".into());
    };
    let hash = sha(Path::new(reference))?;
    let reference: Reference = serde_json::from_value(read(Path::new(reference))?)?;
    let history = read(Path::new(history))?;
    let master = Path::new(master);
    if history["reference_sha256"] != hash
        || history["master_manifest_sha256"] != sha(&master.join("manifest.json"))?
    {
        return Err("Source reference or publication differs from the history".into());
    }
    let master = load_master(master)?;
    let range = [start.parse()?, end.parse()?];
    if range[0] >= range[1]
        || master.source.get(range[0]..range[1]).is_none()
        || sha_bytes(master.source.as_bytes())? != reference.source_sha256
    {
        return Err("Invalid original interval or source".into());
    }
    let typed = Records::new(&master.ir, &master.source);
    let enclosing: BTreeMap<_, _> = typed
        .evidence
        .iter()
        .filter(|(_, r)| covers(**r, range))
        .map(|(&id, &r)| (id, r))
        .collect();
    let direct: BTreeSet<_> = entries(typed.records)
        .filter(|(_, r)| {
            values(&r["evidence"])
                .filter_map(Value::as_str)
                .any(|id| enclosing.contains_key(id))
        })
        .map(|(id, _)| id.as_str())
        .collect();
    let cited:Vec<_>=direct.iter().map(|id|{
        let r=&history["reverse_records"][id];
        json!({"id":id,"kind":r["kind"],"assurance":r["assurance"],"matching_properties_anywhere":r["matched_reference_properties"],"requires":r["requires"]})
    }).collect();
    let properties:Vec<_>=reference.properties.iter().enumerate().filter(|(_,p)|p.witnesses.iter().any(|s|covers(range,*s))).map(|(i,p)|{
        let r=&history["properties"][i];
        json!({"id":i,"owner":p.subject.owner,"binding":p.subject.binding,"property":p.subject.property,
            "outcome":r["outcome"],"supported":r["master"]["supported"],"delivery":r["delivery"]})
    }).collect();
    let plan = |key: &str| {
        values(&history[key])
            .filter_map(|s| intersect(range, [s[0].as_u64()? as usize, s[1].as_u64()? as usize]))
            .collect::<Vec<_>>()
    };
    write(
        Path::new(out),
        &json!({"source_sha256":reference.source_sha256,"interval":range,
        "enclosing_verified_original_nodes":enclosing,"directly_citing_records":cited,"transitive_dependents_only":dependencies(typed.records,&direct),
        "direct_plan_overlap":(history["audit_sidecars_observed"]==true).then(||plan("plan_region_union")),
        "including_continuations":(history["audit_sidecars_observed"]==true).then(||plan("plan_with_continuation_union")),
        "independent_properties":properties}),
    )
}
#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/loss_passages_test.rs"]
mod tests;
