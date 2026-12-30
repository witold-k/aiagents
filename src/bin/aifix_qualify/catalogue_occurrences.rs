// SPDX-License-Identifier: Apache-2.0
//! Join published operative authority to independently classified source
//! occurrences, including dictionary rows which never became declarations.
use super::{
    field_history::master_folder,
    fixtures::{Result, read, write},
    loss_records::Records,
    loss_reference::Reference,
    metrics::{entries, load_master, sha_bytes, values},
    source_atlas::Span,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

struct Row {
    span: Span,
    token: String,
    role: String,
    expectation: String,
}

fn extras(path: &Path) -> Result<Vec<Row>> {
    let rows = fs::read_to_string(path)?;
    let mut lines = rows.lines();
    if lines.next() != Some("start\tend\tspelling\trole\texpected") {
        return Err("Expected reviewed occurrence columns".into());
    }
    lines
        .map(|line| {
            let fields = line.split('\t').collect::<Vec<_>>();
            let [start, end, token, role, expectation] = fields.as_slice() else {
                return Err("Incomplete occurrence row".into());
            };
            if !matches!(*expectation, "operative" | "nonoperative" | "unresolved") {
                return Err("Invalid reference expectation".into());
            }
            Ok(Row {
                span: [start.parse()?, end.parse()?],
                token: token.to_string(),
                role: role.to_string(),
                expectation: expectation.to_string(),
            })
        })
        .collect()
}

fn operative(report: &Value) -> bool {
    report["operative"]["outgoing"] == true || report["operative"]["response"] == true
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [folder, reference, extra, out] = args else {
        return Err("Usage: catalogue-occurrences DOCUMENT REFERENCE|- EXTRA_TSV|- OUTPUT".into());
    };
    let folder = Path::new(folder);
    let master = load_master(&master_folder(folder)?)?;
    let digest = sha_bytes(master.source.as_bytes())?;
    let batch = read(&folder.join("generated/manifest.json"))?;
    let records = Records::new(&master.ir, &master.source);
    let mut rows = Vec::new();
    if reference != "-" {
        let base: Reference = serde_json::from_value(read(Path::new(reference))?)?;
        if base.source_sha256 != digest {
            return Err("Wrong source reference".into());
        }
        for c in base.candidates {
            let expectation = match c.role.as_str() {
                "declaration" => "operative",
                "disputed" | "conflicting prose spelling" => "unresolved",
                "reserved"
                | "reservation range"
                | "grammar literal"
                | "worked frame"
                | "payload dictionary field" => "nonoperative",
                role => return Err(format!("Missing reviewed expectation for {role}").into()),
            };
            rows.push(Row {
                span: c.span,
                token: c.token,
                role: c.role,
                expectation: expectation.into(),
            });
        }
    }
    if extra != "-" {
        rows.extend(extras(Path::new(extra))?);
    }
    if rows.is_empty() {
        return Err("Empty occurrence reference".into());
    }
    rows.sort_by_key(|r| r.span);
    let mut seen = BTreeSet::new();
    let mut owners = BTreeSet::new();
    let mut totals = BTreeMap::new();
    let mut result = Vec::new();
    let graph = &master.ir["graph"]["nodes"];
    for row in rows {
        let [start, end] = row.span;
        if !seen.insert(row.span) || master.source.get(start..end) != Some(&row.token) {
            return Err(format!("Repeated or invalid source occurrence at {start}..{end}").into());
        }
        let ids = records.owners(row.span, &row.token);
        owners.extend(ids.iter().copied());
        let active = ids.iter().any(|id| operative(&batch["messages"][id]));
        let outcome = match (row.expectation.as_str(), active) {
            ("operative", true) => "true operative",
            ("operative", false) => "missed operative",
            ("nonoperative", true) => "false operative",
            ("nonoperative", false) => "nonoperative",
            (_, true) => "unresolved operative",
            (_, false) => "unresolved withheld",
        };
        *totals.entry(outcome).or_insert(0usize) += 1;
        let exact = format!("evidence:{start}:{end}");
        let decl = format!("declaration:{start}");
        let node = values(graph).find(|n| n["id"] == decl);
        let original = values(graph).find(|n| n["id"] == exact && n["quote"] == row.token);
        result.push(json!({"span":row.span,"spelling":row.token,"source_role":row.role,"expected":row.expectation,
            "outcome":outcome,"exact_graph_evidence":original.map(|n|&n["id"]),"alternatives":node.map(|n|&n["alternatives"]),
            "owners":ids.iter().map(|id|json!({"id":id,"operative":batch["messages"][id]["operative"]})).collect::<Vec<_>>()}));
    }
    let other = entries(&batch["messages"])
        .filter(|(id, r)| !owners.contains(id.as_str()) && operative(r))
        .map(|(id, r)| json!({"id":id,"names":r["names"],"declarations":r["declarations"]}))
        .collect::<Vec<_>>();
    write(
        Path::new(out),
        &json!({"source_sha256":digest,"totals":totals,"ungraded_operative_owners":other,"occurrences":result,"catalogue":batch["catalogue"],"verified_scopes":batch["counts"]["independently_verified_scopes"]}),
    )
}
