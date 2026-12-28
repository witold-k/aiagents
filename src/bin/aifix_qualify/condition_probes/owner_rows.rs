// SPDX-License-Identifier: Apache-2.0

//! Grade an archived clause locator against a registered original declaration and its physical rows.
use super::{Case, occurrences, premises};
use crate::{
    fixtures::{Result, output_directory, read, sha, write},
    historical_records::evidence,
    metrics::{Master, entries, load_master, sha_bytes, text},
};
use serde::Serialize;
use serde_json::json;
use simplelexer::tablelexer::{DocumentAnalysis, TableType};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Serialize)]
pub(super) struct Owner {
    entity: String,
    pub(super) declaration: [usize; 2],
    cells: BTreeSet<[usize; 2]>,
}

fn declarations(master: &Master) -> Result<BTreeSet<(String, String, [usize; 2])>> {
    let nodes: BTreeMap<_, _> = master.ir["graph"]["nodes"]
        .as_array()
        .ok_or("Missing graph")?
        .iter()
        .map(|n| Ok((text(&n["id"])?, n)))
        .collect::<Result<_>>()?;
    let mut anchors = BTreeSet::new();
    for (entity, row) in entries(&master.ir["message_index"]) {
        if row["identity"] != "resolved" {
            continue;
        }
        for declaration in row["declarations"]
            .as_array()
            .ok_or("Missing declarations")?
        {
            let node = nodes.get(text(declaration)?).ok_or("Unknown declaration")?;
            if node["identity_conflict"] != false {
                continue;
            }
            for alternative in node["alternatives"]
                .as_array()
                .ok_or("Missing original alternatives")?
            {
                let name = text(&alternative["name"])?;
                let (start, end, quote) =
                    evidence(&master.source, text(&alternative["name_evidence"])?)?;
                if quote == name {
                    anchors.insert((name.to_owned(), entity.clone(), [start, end]));
                }
            }
        }
    }
    Ok(anchors)
}

fn offered(owner: Option<&Owner>, case: &Case) -> bool {
    owner.is_some_and(|o| {
        case.spans
            .iter()
            .any(|s| s.start <= o.declaration[0] && o.declaration[1] <= s.end)
    })
}

pub(super) fn clause_cell(
    owner: Option<&Owner>,
    case: &Case,
    clause: Option<[usize; 2]>,
) -> Option<[usize; 2]> {
    let clause = clause?;
    let owner = owner.filter(|o| offered(Some(o), case))?;
    let mut cells = owner
        .cells
        .iter()
        .filter(|s| s[0] <= clause[0] && clause[1] <= s[1]);
    let first = *cells.next()?;
    cells.next().is_none().then_some(first)
}

pub(crate) fn execute(args: &[String]) -> Result<()> {
    let [directory, reference, result, output] = args else {
        return Err("Usage: atomic-review-owner-rows MASTER_DIR OCCURRENCE_REFERENCE NUMBERED_RESULT OUTPUT".into());
    };
    let master = load_master(Path::new(directory))?;
    let source_hash = sha_bytes(master.source.as_bytes())?;
    let reference = Path::new(reference);
    let trials = read(Path::new(result))?;
    let (experiment, references, names) =
        occurrences::load(reference, &source_hash, &master.source)?;
    let rows = trials["cases"].as_array().ok_or("Missing trial results")?;
    if trials["source_sha256"] != source_hash
        || trials["cases_sha256"] != sha(reference)?
        || rows.len() != experiment.cases.len()
        || names.len() != 2
        || names[0] == names[1]
    {
        return Err("Source, frozen cases or competing owner inventory differs".into());
    }
    let owners = registered_owners(&master, &names)?;
    let mut grades = Vec::new();
    for (case, row) in experiment.cases.iter().zip(rows) {
        if row["id"] != case.id || row["source_spans"] != json!(case.spans) {
            return Err("Frozen case order or source occurrence differs".into());
        }
        let reference = &references[&case.id];
        let name = &reference.owner_name;
        let owner = owners.get(name).ok_or("Unknown target name")?.as_ref();
        let other_name = names
            .iter()
            .find(|other| *other != name)
            .ok_or("Missing case control")?;
        let other = owners[other_name].as_ref();
        let review = &row["review"];
        let clause = premises::locate(&master.source, case, &review["clause"]);
        let cell = clause_cell(owner, case, clause);
        let other_cell = clause_cell(other, case, clause);
        let positive = review["verdict"] == "supported";
        let grade = reference.grade(case, &master.source, Some(review));
        let correct = reference.expected == "supported"
            && grade["clause_covers_frozen_core"] == true
            && owner.is_some_and(|o| o.declaration == reference.owner);
        grades.push(json!({"case":case.id,"target":name,"registered":owner.is_some(),"declaration_offered":offered(owner,case),
            "verdict":review["verdict"],"expected":reference.expected,"clause":clause,"owned_cell":cell,
            "other_owner":other_name,"other_declaration_offered":offered(other,case),"other_owned_cell":other_cell,
            "structurally_bound_positive":positive&&cell.is_some(),"reference_supported_positive":positive&&cell.is_some()&&correct}));
    }
    let output = output_directory(Path::new(output))?;
    write(
        &output.join("results.json"),
        &json!({"source_sha256":source_hash,"master_manifest_sha256":sha(&Path::new(directory).join("manifest.json"))?,
        "numbered_result_sha256":sha(Path::new(result))?,"provider_calls":0,"registered_owners":owners,"cases":grades}),
    )
}

fn covered_cells(
    source: &DocumentAnalysis,
    anchor: [usize; 2],
    declarations: &BTreeSet<[usize; 2]>,
) -> BTreeSet<[usize; 2]> {
    let mut matched = None;
    for item in &source.tables {
        let grid = &item.grid;
        if source.table(item).table_type != TableType::Html || !grid.issues.is_empty() {
            continue;
        }
        let span = |s: &simplelexer::tablelexer::Span| [s.start, s.end];
        for origin in grid
            .placements
            .iter()
            .filter(|p| span(&p.span) == anchor && p.colspan == 1)
        {
            if matched.is_some() {
                return BTreeSet::new();
            }
            let owner_end = origin.row.saturating_add(origin.rowspan);
            let others: Vec<_> = grid
                .placements
                .iter()
                .filter(|p| p.span != origin.span && declarations.contains(&span(&p.span)))
                .map(|p| p.row..p.row.saturating_add(p.rowspan))
                .collect();
            let cells = grid
                .placements
                .iter()
                .filter(|cell| {
                    let end = cell.row.saturating_add(cell.rowspan);
                    cell.span != origin.span
                        && origin.row <= cell.row
                        && end <= owner_end
                        && !others.iter().any(|r| r.start < end && cell.row < r.end)
                })
                .map(|cell| span(&cell.span))
                .collect();
            matched = Some(cells);
        }
    }
    matched.unwrap_or_default()
}

#[cfg(test)]
#[path = "../../../../tests/bin/aifix_qualify/condition_probes/owner_rows_test.rs"]
mod tests;

pub(super) fn registered_owners(
    master: &Master,
    names: &[String],
) -> Result<BTreeMap<String, Option<Owner>>> {
    let grid = DocumentAnalysis::parse(&master.source);
    let declarations = declarations(master)?;
    let anchors = declarations.iter().map(|(_, _, span)| *span).collect();
    Ok(names
        .iter()
        .map(|name| {
            let mut matches = declarations
                .iter()
                .filter(|(spelling, _, _)| spelling == name);
            let owner = matches.next().filter(|_| matches.next().is_none()).map(
                |(_, entity, occurrence)| Owner {
                    entity: entity.clone(),
                    declaration: *occurrence,
                    cells: covered_cells(&grid, *occurrence, &anchors),
                },
            );
            (name.clone(), owner)
        })
        .collect())
}
