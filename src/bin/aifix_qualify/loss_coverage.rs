// SPDX-License-Identifier: Apache-2.0

//! Partition all original bytes independently of the extraction pipeline.
// Keeping the residue visible prevents a sampled semantic reference from
//! being mistaken for exhaustive source interpretation.

use super::{
    fixtures::{Result, read, sha, write},
    loss_records::covers,
    loss_reference::Reference,
    source_atlas::{Atlas, Span, inventory},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

fn parse_range(s: &str, source: &str) -> Result<Span> {
    let (a, b) = s.split_once("..").ok_or("Expected start..end")?;
    let (a, b) = (a.parse()?, b.parse()?);
    if a >= b || source.get(a..b).is_none() {
        return Err(format!("Invalid source range {s}").into());
    }
    Ok([a, b])
}

fn rows(path: &Path, cols: usize) -> Result<Vec<Vec<String>>> {
    fs::read_to_string(path)?
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|line| {
            let values: Vec<_> = line.split('|').map(str::to_owned).collect();
            if values.len() != cols {
                return Err(format!("Expected {cols} columns: {line}").into());
            }
            Ok(values)
        })
        .collect()
}

fn partition(
    source: &str,
    atlas: &Atlas,
    reference: &Reference,
    regions: &[(Span, String)],
) -> Result<(Value, BTreeMap<String, usize>)> {
    if regions.first().map(|r| r.0[0]) != Some(0)
        || regions.last().map(|r| r.0[1]) != Some(source.len())
        || regions.windows(2).any(|p| p[0].0[1] != p[1].0[0])
    {
        return Err("Reviewed regions must partition the source exactly".into());
    }
    let cuts = regions
        .iter()
        .flat_map(|(s, _)| *s)
        .chain(atlas.substantive_union.iter().flatten().copied())
        .chain(reference.witness_union.iter().flatten().copied())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let mut intervals: Vec<(Span, String)> = Vec::new();
    let mut counts = BTreeMap::new();
    for pair in cuts.windows(2) {
        let s = [pair[0], pair[1]];
        let label = if reference.witness_union.iter().any(|w| covers(*w, s)) {
            "property witness"
        } else if !atlas.substantive_union.iter().any(|w| covers(*w, s)) {
            "outside cells and prose"
        } else {
            &regions
                .iter()
                .find(|r| covers(r.0, s))
                .ok_or("Missing source disposition")?
                .1
        };
        *counts.entry(label.into()).or_default() += s[1] - s[0];
        if let Some((last, prior)) = intervals.last_mut()
            && prior == label
        {
            last[1] = s[1];
        } else {
            intervals.push((s, label.into()));
        }
    }
    Ok((json!(intervals), counts))
}

fn field_matrix(reference: &Reference) -> Value {
    let mut fields = BTreeMap::<_, BTreeSet<_>>::new();
    let dimensions = [
        "binding",
        "type",
        "range",
        "unit",
        "scale",
        "choices",
        "meaning",
        "fixed",
        "presence",
        "default",
        "omission",
        "repetition",
        "condition",
        "dependency",
        "sender",
        "receiver",
        "order",
    ];
    for p in &reference.properties {
        let s = &p.subject;
        if s.binding == "@"
            || s.owner == "shared"
            || matches!(
                s.property.as_str(),
                "dictionary_role" | "description_at" | "domain_at"
            )
        {
            continue;
        }
        fields
            .entry((&s.owner, &s.branch, &s.binding))
            .or_default()
            .insert(s.property.split('.').next().unwrap_or(&s.property));
    }
    json!(fields.into_iter().map(|((owner,branch,binding),mut graded)|{
        if binding.starts_with('#'){graded.insert("order");}
        let open:Vec<_>=dimensions.iter().filter(|&&k|!graded.contains(k)).collect();
        json!({"owner":owner,"branch":branch,"binding":binding,"graded":graded,"unadjudicated_dimensions":open})
    }).collect::<Vec<_>>())
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [source, reference, guide, out] = args else {
        return Err("Usage: loss-coverage SOURCE REFERENCE GUIDE_DIR OUTPUT".into());
    };
    let path = Path::new(source);
    let guide = Path::new(guide);
    let source = fs::read_to_string(path)?;
    let reference: Reference = serde_json::from_value(read(Path::new(reference))?)?;
    let atlas = inventory(&source, sha(path)?);
    if atlas.source_sha256 != reference.source_sha256 {
        return Err("Coverage and reference source hashes differ".into());
    }
    let regions = rows(&guide.join("regions.tsv"), 3)?
        .into_iter()
        .map(|r| Ok((parse_range(&r[0], &source)?, r[1].clone())))
        .collect::<Result<Vec<_>>>()?;
    let (intervals, counts) = partition(&source, &atlas, &reference, &regions)?;
    let nonclaims=rows(&guide.join("nonclaims.tsv"),6)?.into_iter().map(|r|Ok(json!({"owner":r[0],"scope":r[1],"property":r[2],"disposition":r[3],"witness":parse_range(&r[4],&source)?,"reason":r[5]}))).collect::<Result<Vec<_>>>()?;
    let sections = reference
        .section_bytes
        .iter()
        .map(|(span, title)| {
            let bytes = reference
                .witness_union
                .iter()
                .map(|w| span[1].min(w[1]).saturating_sub(span[0].max(w[0])))
                .sum::<usize>();
            json!({"span":span,"section":title,"property_witness_bytes":bytes})
        })
        .collect::<Vec<_>>();
    write(
        Path::new(out),
        &json!({"source_sha256":atlas.source_sha256,"bytes":atlas.source_bytes,"physical":reference.physical_counts,
        "sections":sections,"disjoint_byte_counts":counts,"disjoint_original_intervals":intervals,"nonclaims":nonclaims,"fields":field_matrix(&reference)}),
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/loss_coverage_test.rs"]
mod tests;
