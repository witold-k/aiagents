// SPDX-License-Identifier: Apache-2.0
//! Check original cell and row citations through the actual published graph.
use super::{
    field_history::master_folder,
    fixtures::{Result, write},
    loss_records::span,
    metrics::{load_master, sha_bytes, text, values},
    source_atlas::{Atlas, Span, inventory},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

struct Graph<'a> {
    nodes: BTreeMap<&'a str, &'a Value>,
    children: BTreeMap<&'a str, Vec<&'a str>>,
    citations: BTreeMap<(&'a str, &'a str), Vec<&'a str>>,
}

impl<'a> Graph<'a> {
    fn new(ir: &'a Value) -> Result<Self> {
        let mut nodes = BTreeMap::new();
        let mut children = BTreeMap::<_, Vec<_>>::new();
        let mut citations = BTreeMap::<_, Vec<_>>::new();
        for node in values(&ir["graph"]["nodes"]) {
            let id = text(&node["id"])?;
            if nodes.insert(id, node).is_some() {
                return Err(format!("Repeated graph node {id}").into());
            }
        }
        for edge in values(&ir["graph"]["edges"]) {
            let (from, to) = (text(&edge["from"])?, text(&edge["to"])?);
            match edge["kind"].as_str() {
                Some("contains") => children.entry(from).or_default().push(to),
                Some("evidence") => citations
                    .entry((from, text(&edge["role"])?))
                    .or_default()
                    .push(to),
                _ => continue,
            }
        }
        Ok(Self {
            nodes,
            children,
            citations,
        })
    }

    fn children(&self, parent: &str, kind: &str) -> Result<Vec<&'a Value>> {
        let mut selected = Vec::new();
        for id in self.children.get(parent).into_iter().flatten() {
            let node = self.nodes.get(id).ok_or("Missing contained node")?;
            if node["kind"] == kind {
                selected.push(*node);
            }
        }
        Ok(selected)
    }

    fn citation(&self, id: &str, role: &str, source: &str, [start, end]: Span) -> Result<()> {
        let ids = self.citations.get(&(id, role)).map(Vec::as_slice);
        let Some([proof]) = ids else {
            return Err(format!("Expected one {role} citation on {id}").into());
        };
        let node = self.nodes.get(proof).ok_or("Missing evidence node")?;
        let original = source
            .get(start..end)
            .ok_or("Span outside original source")?;
        if node["kind"] != "evidence"
            || span(&node["span"]) != Some([start, end])
            || node["quote"] != original
        {
            return Err(format!("{id} does not cite its original {role} at {start}..{end}").into());
        }
        Ok(())
    }
}

fn verify(source: &str, ir: &Value, atlas: &Atlas) -> Result<Value> {
    let graph = Graph::new(ir)?;
    let mut tables = BTreeMap::new();
    for node in graph.nodes.values().filter(|n| n["kind"] == "table") {
        let range = span(&node["span"]).ok_or("Published table lacks byte span")?;
        if tables.insert(range, text(&node["id"])?).is_some() {
            return Err("Duplicate published table at original occurrence".into());
        }
    }
    if atlas.tables.len() != tables.len() {
        return Err("Physical table inventories differ".into());
    }
    let mut result = BTreeMap::new();
    let mut total_cells = 0;
    let mut total_rows = 0;
    for table in &atlas.tables {
        let id = tables
            .get(&table.span)
            .ok_or("Original table missing from graph")?;
        let mut seen_rows = BTreeSet::new();
        let mut expected = BTreeMap::new();
        for cell in &table.cells {
            if expected.insert((cell.row, cell.column), cell).is_some() {
                return Err("Multiple original cells at the same grid coordinate".into());
            }
        }
        for logical in graph.children(id, "logical_row")? {
            for row in graph.children(text(&logical["id"])?, "physical_row")? {
                let row_id = text(&row["id"])?;
                let nr = serde_json::from_value::<usize>(row["grid_row"].clone())?;
                if !seen_rows.insert(nr) {
                    return Err(format!("Repeated row {nr} in {id}").into());
                }
                let row_span = *table
                    .rows
                    .get(nr)
                    .ok_or("Extra physical row in published table")?;
                graph.citation(row_id, "table_row", source, row_span)?;
                for cell in graph.children(row_id, "cell")? {
                    let col = serde_json::from_value::<usize>(cell["grid_column"].clone())?;
                    let orig = expected
                        .remove(&(nr, col))
                        .ok_or("Extra or repeated published cell")?;
                    if cell["rowspan"] != orig.extent[0] || cell["colspan"] != orig.extent[1] {
                        return Err(
                            format!("Changed cell extent at {id} row {nr} column {col}").into()
                        );
                    }
                    graph.citation(text(&cell["id"])?, "table_cell", source, orig.span)?;
                }
            }
        }
        if seen_rows.len() != table.rows.len() || !expected.is_empty() {
            return Err(format!("Missing physical rows or cells in {id}").into());
        }
        total_rows += table.rows.len();
        total_cells += table.cells.len();
        result.insert(id, json!({"span":table.span,"rows":table.rows.len(),"cells":table.cells.len(),"placement_issues":table.placement_issues}));
    }
    Ok(
        json!({"source_sha256":atlas.source_sha256,"physical_rows":total_rows,"physical_cells":total_cells,"tables":result}),
    )
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [document, output] = args else {
        return Err("Usage: table-cell-witnesses DOCUMENT OUTPUT".into());
    };
    let master = load_master(&master_folder(Path::new(document))?)?;
    let atlas = inventory(&master.source, sha_bytes(master.source.as_bytes())?);
    write(
        Path::new(output),
        &verify(&master.source, &master.ir, &atlas)?,
    )
}

#[cfg(test)]
#[path = "../../../tests/bin/aifix_qualify/table_cell_witnesses_test.rs"]
mod tests;
