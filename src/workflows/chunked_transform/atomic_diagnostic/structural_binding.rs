// SPDX-License-Identifier: Apache-2.0

//! A source-addressed choice set for a diagnostic review. Every returned byte
//! range is relative to the original document, including repeated spellings.

use super::super::logical_rows;
use crate::utils::stringutils::overlapping_match_offsets;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use simplelexer::tablelexer::DocumentAnalysis;
use std::ops::Range;

#[derive(Debug, Serialize)]
pub struct Occurrence<'a> {
    pub id: String,
    pub span: Range<usize>,
    pub text: &'a str,
    pub cell: Option<Cell>,
}

#[derive(Debug, Serialize)]
pub struct Cell {
    table: usize,
    row: usize,
    column: usize,
    rowspan: usize,
    colspan: usize,
    logical_group: usize,
    status: logical_rows::RowStatus,
    header: bool,
}

#[derive(Debug, Serialize)]
pub struct Menu<'a> {
    pub window: Range<usize>,
    pub occurrences: Vec<Occurrence<'a>>,
    pub heading_path: Vec<Range<usize>>,
    pub partial_cells: Vec<Range<usize>>,
}

impl<'a> Menu<'a> {
    pub fn from_source(source: &'a str, window: Range<usize>) -> Result<Self, &'static str> {
        if source.get(window.clone()).is_none() || window.is_empty() || window.len() > 4096 {
            return Err("Invalid original source window (maximum 4096 bytes)");
        }
        let analysis = DocumentAnalysis::parse(source);
        let heading_path = analysis
            .heading_path_at(window.start)
            .into_iter()
            .map(|index| analysis.headings[index].span)
            .map(|span| span.start..span.end)
            .collect();
        let tables = logical_rows::reconstruct(&analysis);
        let mut occurrences = Vec::new();
        let mut partial_cells = Vec::new();
        let mut table_spans = Vec::new();
        for table in &tables {
            if table.source_span.start >= window.end || table.source_span.end <= window.start {
                continue;
            }
            table_spans.push(table.source_span.clone());
            for (group, logical) in table.rows.iter().enumerate() {
                for row in &logical.source_rows {
                    for cell in &row.cells {
                        let span = &cell.source.span;
                        if span.is_empty() || span.end <= window.start || span.start >= window.end {
                            continue;
                        }
                        if span.start < window.start || span.end > window.end {
                            partial_cells.push(span.clone());
                            continue;
                        }
                        occurrences.push(Occurrence {
                            id: String::new(),
                            span: span.clone(),
                            text: &source[span.clone()],
                            cell: Some(Cell {
                                table: table.source_span.start,
                                row: row.grid_row,
                                column: cell.grid_column,
                                rowspan: cell.rowspan,
                                colspan: cell.colspan,
                                logical_group: group,
                                status: logical.status,
                                header: cell.header,
                            }),
                        });
                    }
                }
            }
        }
        // Prose, headings and fences outside recognized tables keep their
        // physical line occurrence. No table markup is offered as a cell.
        table_spans.sort_by_key(|s| s.start);
        let mut cursor = window.start;
        for table in table_spans
            .into_iter()
            .chain(std::iter::once(window.end..window.end))
        {
            let end = table.start.min(window.end);
            if cursor < end {
                for line in source[cursor..end].split_inclusive('\n') {
                    let text = line.trim();
                    if !text.is_empty() {
                        let start = text.as_ptr().addr() - source.as_ptr().addr();
                        occurrences.push(Occurrence {
                            id: String::new(),
                            span: start..start + text.len(),
                            text,
                            cell: None,
                        });
                    }
                }
            }
            cursor = cursor.max(table.end);
        }
        occurrences.sort_by_key(|entry| (entry.span.start, entry.span.end));
        if occurrences.len() > 120 {
            return Err("Window exceeds 120 occurrences; partition it before review");
        }
        for (i, entry) in occurrences.iter_mut().enumerate() {
            entry.id = format!("e{}", i + 1);
        }
        Ok(Self {
            window,
            occurrences,
            heading_path,
            partial_cells,
        })
    }

    pub fn request(
        &self,
        source: &str,
        question: Option<&str>,
        menu: bool,
        model: &str,
        seed: u64,
        cap: u32,
    ) -> Value {
        let target = question.unwrap_or("Discover independent concrete properties in the source. Return each separately with its owner, operative witness and any necessary condition. Preserve exact values, normative force and direction. Include different subjects when present.");
        let locator = if menu {
            let ids: Vec<_> = std::iter::once("none")
                .chain(self.occurrences.iter().map(|e| e.id.as_str()))
                .collect();
            json!({"enum":ids})
        } else {
            json!({"type":"string"})
        };
        let rule = if menu {
            "Identify each source role using one listed occurrence ID. A structural coordinate or rowspan describes coverage only. Use none when there is no suitable occurrence."
        } else {
            "Identify each source role by copying a sufficient exact substring of the original text. Use none when there is no suitable occurrence."
        };
        let mut packet = json!({"question":target,"original":source[self.window.clone()]});
        if menu {
            packet["occurrences"] = json!(self.occurrences);
        }
        let system = format!(
            "Answer from the original technical source only. {rule} In owner cite the actual declaration of the subject. In witness cite the operative source answering the question. Use qualifier for an independent corroboration, branch, condition or competing clause if needed. Report supported for an established assertion, contradicted for a source counterexample, conflict for disagreement, ambiguous for unresolved alternatives, missing for an absent necessary source candidate and insufficient for other unestablished assertions. Do not silently strengthen an example, a minimum or a recommendation. Preserve the role of each quantity. Write a concise assertion with the answer."
        );
        let item = json!({"type":"object","additionalProperties":false,
          "required":["status","owner","witness","qualifier","assertion"],"properties":{
          "status":{"enum":["supported","contradicted","conflict","ambiguous","missing","insufficient"]},
          "owner":locator,"witness":locator,"qualifier":locator,"assertion":{"type":"string"}}});
        json!({"model":model,"seed":seed,"temperature":0,"max_tokens":cap,
           "messages":[{"role":"system","content":system},{"role":"user","content":packet.to_string()}],
           "response_format":{"type":"json_schema","json_schema":{"name":"source_selection","schema":{
             "type":"object","additionalProperties":false,"required":["findings"],
             "properties":{"findings":{"type":"array","items":item}}}}}})
    }

    pub fn bind(&self, source: &str, raw: &str, menu: bool) -> Result<Value, String> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Answer {
            findings: Vec<Finding>,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Finding {
            status: String,
            owner: String,
            witness: String,
            qualifier: String,
            assertion: String,
        }
        let reply: Answer = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        let locate = |value: &str| -> Result<Vec<Range<usize>>, String> {
            if value == "none" {
                return Ok(Vec::new());
            }
            if value.is_empty() {
                return Err("Empty source role".into());
            }
            if menu {
                let entry = self
                    .occurrences
                    .iter()
                    .find(|e| e.id == value)
                    .ok_or("Unknown source occurrence ID")?;
                if source.get(entry.span.clone()) != Some(entry.text) {
                    return Err("Source bytes changed".into());
                }
                Ok(vec![entry.span.clone()])
            } else {
                Ok(
                    overlapping_match_offsets(&source[self.window.clone()], value)
                        .map(|offset| {
                            self.window.start + offset..self.window.start + offset + value.len()
                        })
                        .collect(),
                )
            }
        };
        let mut bound = Vec::new();
        for item in reply.findings {
            if ![
                "supported",
                "contradicted",
                "conflict",
                "ambiguous",
                "missing",
                "insufficient",
            ]
            .contains(&item.status.as_str())
                || item.assertion.trim().is_empty()
            {
                return Err("Invalid review disposition or empty assertion".into());
            }
            bound.push(json!({"status":item.status,"assertion":item.assertion,
                "owner":locate(&item.owner)?,"witness":locate(&item.witness)?,"qualifier":locate(&item.qualifier)?}));
        }
        Ok(json!(bound))
    }
}

#[cfg(test)]
#[path = "../../../../tests/workflows/chunked_transform/atomic_diagnostic/structural_binding_test.rs"]
mod tests;
