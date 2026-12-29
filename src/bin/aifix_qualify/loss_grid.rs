// SPDX-License-Identifier: Apache-2.0

//! Measure original cells and prose independently of the property denominator.
// Whole-span exposure is conservative. Repeated and clipped text needs its
//! occurrence or physical table coordinates to be attributable.

use super::{
    fixtures::{Result, read, write},
    loss_records::{Records, covers},
    loss_reference::Reference,
    loss_traffic::observe_spans,
    metrics::{load_master, sha_bytes, values},
    source_atlas::{Span, inventory, union},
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

fn span(s: &Value) -> Option<Span> {
    Some([s[0].as_u64()? as usize, s[1].as_u64()? as usize])
}

fn bytes(spans: Vec<Span>) -> usize {
    union(spans).into_iter().map(|[a, b]| b - a).sum()
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [reference, history, master, receipts, out] = args else {
        return Err("Usage: loss-grid REFERENCE HISTORY MASTER RECEIPTS|- OUTPUT".into());
    };
    let reference_hash = super::fixtures::sha(Path::new(reference))?;
    let reference: Reference = serde_json::from_value(read(Path::new(reference))?)?;
    let history = read(Path::new(history))?;
    let master = Path::new(master);
    if history["reference_sha256"] != reference_hash
        || history["master_manifest_sha256"] != super::fixtures::sha(&master.join("manifest.json"))?
    {
        return Err("Inputs do not match history".into());
    }
    let master = load_master(master)?;
    if sha_bytes(master.source.as_bytes())? != reference.source_sha256 {
        return Err("Different original bytes".into());
    }
    let atlas = inventory(&master.source, reference.source_sha256.clone());
    let mut atoms = Vec::new();
    for t in atlas.tables {
        for c in t.cells {
            atoms.push((
                c.span,
                json!({"table":t.span[0],"row":c.row,"column":c.column,"extent":c.extent}),
            ));
        }
    }
    atoms.extend(
        atlas
            .passages
            .into_iter()
            .map(|p| (p.span, json!({"passage":p.role}))),
    );
    atoms.sort_by_key(|(s, _)| *s);
    let spans: BTreeSet<_> = atoms
        .iter()
        .filter(|(s, _)| s[0] < s[1])
        .map(|(s, _)| *s)
        .collect();
    let receipts_observed = receipts != "-";
    let traffic = if receipts_observed {
        observe_spans(&master.source, &reference, Path::new(receipts), spans)?
    } else {
        BTreeMap::new()
    };
    let typed = Records::new(&master.ir, &master.source);
    let plan: Vec<_> = values(&history["plan_with_continuation_union"])
        .filter_map(span)
        .collect();
    let mut counts = BTreeMap::<&str, Vec<Span>>::new();
    let mut rows = Vec::new();
    for (s, origin) in atoms {
        let nonempty = s[0] < s[1];
        let graph: Vec<_> = typed
            .evidence
            .iter()
            .filter(|(_, r)| nonempty && covers(**r, s))
            .map(|(&id, _)| id)
            .collect();
        let coverage = bytes(plan.iter().filter_map(|r| intersect(s, *r)).collect());
        if nonempty && !graph.is_empty() {
            counts
                .entry("graph encloses whole atom")
                .or_default()
                .push(s);
        }
        let mut turns = BTreeMap::<_, Vec<_>>::new();
        for (n, t) in &traffic {
            if t.exposed.contains(&s) {
                turns.entry(t.stage).or_default().push(n);
            }
        }
        for &stage in turns.keys() {
            counts.entry(stage).or_default().push(s);
        }
        let properties: Vec<_> = reference
            .properties
            .iter()
            .enumerate()
            .filter(|(_, p)| p.witnesses.iter().any(|w| covers(s, *w)))
            .map(|(i, _)| i)
            .collect();
        rows.push(json!({"span":s,"origin":origin,"empty":!nonempty,"graph":graph,"plan_overlap_bytes":(history["audit_sidecars_observed"]==true).then_some(coverage),"whole_atom_turns":receipts_observed.then_some(turns),"properties_witnessed_inside":properties}));
    }
    let counts: BTreeMap<_, _> = counts
        .into_iter()
        .map(|(k, spans)| (k, json!({"atoms":spans.len(),"unique_bytes":bytes(spans)})))
        .collect();
    write(
        Path::new(out),
        &json!({"source_sha256":reference.source_sha256,"reference_sha256":reference_hash,"counts":counts,"atoms":rows}),
    )
}
