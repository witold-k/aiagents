// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Discover exact original cells in a message declaration table.

use super::{ExtractionCheckpoint, WorkflowResult, extraction_fingerprint, save_checkpoint};
use super::{
    entity_registry::{
        DeclarationId, EntityLocator, EntityRegistry, ReferenceHypothesis, TableDeclaration,
    },
    logical_rows::{LogicalTable, PhysicalCell, PhysicalRow, RowStatus},
    semantic_ir::message_identifier::{IdentifierReview, equivalent_integer_cell},
};
use crate::{
    runtimetools::llmcall::{LlmCall, LlmCallResult, TextBudgetStatus},
    utils::stringutils::strip_code_fences,
    workflows::message_semantics::message_category,
};
use serde::{Deserialize, Serialize};
use simplelexer::tablelexer::DocumentAnalysis;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

#[path = "message_discovery/inventory.rs"]
pub(super) mod inventory;

const REVIEW_MISSING_OCCURRENCE: &str = r#"Independently review this original occurrence. Does its declaration row in its actual section, caption and headers explicitly define the proposed case-sensitive identifier as a current, independently sent or received message? For a continued table, distinguish its printed catalogue caption and original column headings from intervening document headings. Read the selected row together with its own continuation cells. A combined first column may print both the identifier and its description. An example can corroborate an identifier but cannot authorize a declaration. Reject a parameter of another message, reserved value, header, example, historical entry, unresolved direction, ambiguous name boundary or conflict. Return {"role":"operative_row","name":"exact identifier"} only when the declaration itself establishes that role, otherwise {"role":"other"}."#;

pub(super) const TABLE_AUTHORITY: &str = r#"Classify the purpose of this exact table, using its introduction and data. A current catalogue identifies entire application messages, commands or response types. A continued or damaged catalogue can mix parameter continuations with new declarations. Use the actual rows and caption to decide whether this table contains any rows for whole messages. An enumeration used inside a message, including status, error, state or flag codes, is a parameter value table even if its values are called codes or identifiers. A packet header layout, example frame and revision log also have role other. The nearest heading provides context. Allow an identifier column selected from a combined identifier-and-description column. Return exactly {"role":"catalogue","identifier_column":0} with the actual zero-based grid column containing independent message names or labels, or {"role":"other"}. Use other if uncertain."#;
const ROW_AUTHORITY: &str = r#"Decide what the candidate cell denotes in this exact row. Compare its heading, column labels, introduction and neighboring entries. If it names a data element or a value carried inside a message, return {"role":"other"}. Only an independently sent or received whole message is a declaration. A prior table decision supplies no authority for this row. Treat a row of column labels as a header even when its cells are formatted as body cells. Do not copy a heading, descriptive text, reserved label or reference as a command name. Return exactly {"role":"declaration"} if the entire candidate cell is the identifier, or {"role":"named_declaration","name":"exact leading identifier"} if the same cell begins with an identifier followed by separately spaced description. Return {"role":"reserved"} for reserved or unassigned identifiers, {"role":"reference"} for a reference to a different message, and {"role":"other"} for headers, continuations, examples or uncertainty."#;
pub(super) const ROW_GROUP_AUTHORITY: &str = r#"Independently determine what each candidate names in its own row. A table proposal or matching spelling elsewhere supplies no authority. A candidate that names a field inside a payload, a value that the field takes, or a component of a record must be left out. Use the heading, table introduction, headers, nearby rows and the exact cell at identifier_grid_column. A row is operative only if it declares an entire message or lists its command name in an operative catalogue. Do not list headers, reserved or unassigned codes, examples, references, parameter rows, continuations or ambiguous rows. The name must be the exact full identifier cell, or its separately spaced leading identifier when the cell combines a label and description. Return JSON only: {"role":"row_declarations","rows":[{"row":7,"name":"exact identifier"}]}. Use original row numbers, and an empty array if none qualify."#;
const ROW_NAME_RECOVERY: &str = r#"Review only the numbered name options from the selected original cell of this exact row. Decide whether one option names the entire current application message. Exclude neighboring columns, descriptions, parameter rows, examples, references and reserved entries. Select the whole identifier even when it contains spaces. Return only {"role":"name_choice","choice":1} with the actual option number, or {"role":"other"} if the identifier or operative role is uncertain."#;
const ROW_NAME_JSON: &str = r#"
root ::= ws "{" ws "\"role\"" ws ":" ws ("\"other\"" | "\"name_choice\"" ws "," ws "\"choice\"" ws ":" ws [1-9] [0-9]*) ws "}" ws
ws ::= [ \t\r\n]*
"#;
const ALLOCATED_IDENTIFIER: &str = r#"Independently identify the allocated message identifier in this operative table row. Two different strings occur in the supplied original cells. One may describe what the message does. Using the table caption, selector-column position, identifiers in the comparison context and original row, choose the exact identifier that a sender transmits. Return {"role":"name_choice","choice":1} using the actual option number, or {"role":"other"} if the row or selector is ambiguous. A descriptive name alone is insufficient."#;
const ADJUDICATE_ALLOCATED_ROW: &str = r#"Independently assess the selected row on its own original evidence. The neighboring control is included only to distinguish an allocation from a reserved entry. Does the current table and sender context directly assign the selected identifier to a message with an operative instruction or defined payload? Inspect the exact selected cell, its count, fields and description. Exclude an example, revision, reserved value, reference, or field within another message. Return {"role":"operative_row","name":"exact selected identifier"} if established, otherwise {"role":"other"}."#;
const CONTINUATION_ROW_AUTHORITY: &str = r#"Independently decide whether the selected cell in this exact row names a current application message. The column was retrieved using a matching heading layout or repeated caption elsewhere. That match alone does not establish this table's purpose. Use the actual table caption, row and neighboring rows. A current row may start with a short identifier followed by its description. An example, status or parameter field, revision entry, reserved row or continuation of a previous message's payload is not a declaration. Return exactly {"role":"declaration"} for a full-cell identifier, {"role":"named_declaration","name":"exact leading identifier"} for a separately spaced leading identifier, or {"role":"other"} if uncertain."#;
const TABLE_CONFIRMATION: &str = r#"Verify the proposed current message catalogue classification by first deciding what one body row represents. If the proposed column names measurements, data elements, or allowed values inside another message, return {"role":"other"}. A direction heading applies to both messages and their payloads. Read this table definition independently of the earlier proposal. Its rows must enumerate entire application messages that can be independently sent or received, not data elements carried by another command or report. A catalogue may include reserved rows or parameter continuations as well as definitions. Reject worked examples, filled-in packet layouts, historical lists and tables of status, telemetry or error fields included within an application message. Confirm that the proposed column holds identifiers of entire messages. Return exactly {"role":"catalogue","identifier_column":0} using the actual proposed grid column, or {"role":"other"} if it is unsupported."#;
const DETAIL_AUTHORITY: &str = r#"Determine whether this key/value table directly defines a current individual application command or message. The cited name and numeric field labels also occur as column headings in an independently classified catalogue. Review the local heading, preceding source, full row structure and both exact selected cells. A worked example, reserved code, vendor range, historical record, field value or reference to an implementation elsewhere is insufficient. Return exactly {"role":"declaration"} if this table directly defines a current message whose identifier is all of the selected name cell, otherwise {"role":"other"}."#;
const OPERATIVE_ROW: &str = r#"Independently review this repeated leading row at the selected original occurrence. Other occurrences have identical cells and can be copied headers, examples, or continuations. Compare the selected section, neighbouring rows, heading and table introduction to the other occurrences. Confirm only if the selected occurrence is explicitly a current whole-message declaration and the proposed case-sensitive name occurs in its original identifier cell. Do not equate any two messages based on matching rows. Return {"role":"operative_row","name":"exact proposed name"} only for the selected operative declaration, otherwise {"role":"other"}."#;
pub(super) const ALLOCATION_ROLES: &str = r#"Classify the three original rows in the order supplied. Use the actual table caption, selected identifier column, count and description cells. For each row decide whether the source allocates a current message, marks its identifier reserved, or gives an example, reference or ambiguous entry. Reply with a JSON array, one role per row in source order. The roles are "allocated", "reserved", "other" or "unclear". Do not reproduce the identifiers or append any text."#;
pub(super) const ALLOCATION_ROLES_GRAMMAR: &str = r#"root ::= ws "[" ws role ws "," ws role ws "," ws role ws "]" ws
role ::= "\"allocated\"" | "\"reserved\"" | "\"other\"" | "\"unclear\""
ws ::= [ \t\n\r]*
"#;

const ROWS_PER_REVIEW: usize = 6;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "role", rename_all = "snake_case", deny_unknown_fields)]
enum Authority {
    Catalogue { identifier_column: usize },
    Declaration,
    NamedDeclaration { name: String },
    NameChoice { choice: usize },
    OperativeRow { name: String },
    Reserved,
    Reference,
    Other,
    InvalidReply,
    RowDeclarations { rows: Vec<ReviewedRow> },
    AllocationRoles { roles: [String; 3] },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ReviewedRow {
    row: usize,
    name: String,
}

fn review_authority(
    llm: &LlmCall<'_>,
    prompt: &str,
    context: &str,
    repair: bool,
) -> Result<Authority, LlmCallResult> {
    let tokens = llm.max_tokens().min(if prompt == ROW_GROUP_AUTHORITY {
        420
    } else {
        160
    });
    let request = if repair {
        std::borrow::Cow::Owned(format!(
            "{prompt}\nReturn a single valid JSON object matching the requested fields, with no prose or Markdown. Base the decision on the original evidence."
        ))
    } else {
        std::borrow::Cow::Borrowed(prompt)
    };
    if prompt == ALLOCATION_ROLES {
        return match llm.evidence_review(|| {
            llm.run_text_grammar_step(&request, context, tokens, ALLOCATION_ROLES_GRAMMAR)
        }) {
            Ok(raw) => Ok(
                serde_json::from_str::<[String; 3]>(&strip_code_fences(&raw))
                    .map_or(Authority::InvalidReply, |roles| {
                        Authority::AllocationRoles { roles }
                    }),
            ),
            Err(LlmCallResult::BlankTextCompletion) => Ok(Authority::InvalidReply),
            Err(error) => Err(error),
        };
    }
    let response = if prompt == FRAGMENT_OWNERSHIP {
        let value: serde_json::Value =
            serde_json::from_str(context).expect("internal review request");
        let Some(token) = value["candidate"]["selector"].as_str() else {
            return Ok(Authority::InvalidReply);
        };
        let grammar = ownership_grammar(token);
        llm.evidence_review(|| llm.run_text_grammar_step(&request, context, tokens, &grammar))
    } else if matches!(prompt, ROW_NAME_RECOVERY | ALLOCATED_IDENTIFIER) {
        llm.evidence_review(|| llm.run_text_grammar_step(&request, context, tokens, ROW_NAME_JSON))
    } else {
        llm.run_semantic_text_step(
            &request,
            context,
            tokens,
            matches!(
                prompt,
                ROW_AUTHORITY
                    | ROW_GROUP_AUTHORITY
                    | TABLE_CONFIRMATION
                    | CONTINUATION_ROW_AUTHORITY
                    | CONFIRM_CAPTION_ROW
                    | ADJUDICATE_ALLOCATED_ROW
            ),
        )
    };
    match response {
        Ok(answer) => Ok(
            serde_json::from_str::<Authority>(&strip_code_fences(&answer))
                .unwrap_or(Authority::InvalidReply),
        ),
        Err(LlmCallResult::BlankTextCompletion) => Ok(Authority::InvalidReply),
        Err(error) => Err(error),
    }
}

pub(super) fn row_allocations(
    llm: &LlmCall<'_>,
    context: &str,
) -> Result<Option<BTreeMap<usize, String>>, LlmCallResult> {
    let Authority::RowDeclarations { rows } =
        review_authority(llm, ROW_GROUP_AUTHORITY, context, false)?
    else {
        return Ok(None);
    };
    let mut names = BTreeMap::new();
    for row in rows {
        if names.insert(row.row, row.name).is_some() {
            return Ok(None);
        }
    }
    Ok(Some(names))
}

pub(super) fn catalogue_column(
    llm: &LlmCall<'_>,
    context: &str,
) -> Result<Option<usize>, LlmCallResult> {
    Ok(
        match review_authority(llm, TABLE_AUTHORITY, context, false)? {
            Authority::Catalogue { identifier_column } => Some(identifier_column),
            _ => None,
        },
    )
}

fn name(cell: &PhysicalCell<'_>) -> Option<EntityLocator> {
    let literal = cell.source.quote.trim();
    (!literal.is_empty() && literal.len() <= 128 && !literal.chars().any(char::is_control)).then(
        || EntityLocator {
            name: literal.to_owned(),
            offset: cell.source.span.start + cell.source.quote.len()
                - cell.source.quote.trim_start().len(),
        },
    )
}

fn body_rows<'a, 'doc>(
    table: &'a LogicalTable<'doc>,
) -> impl Iterator<Item = &'a PhysicalRow<'doc>> {
    table.rows.iter().flat_map(|logical| {
        logical
            .source_rows
            .iter()
            .filter(|row| match logical.status {
                RowStatus::PhysicalRow | RowStatus::ExplicitRowspan => true,
                // An uncertain continuation does not erase the first physical definition.
                // Require a row with every grid column explicitly present before offering it.
                RowStatus::Unresolved => {
                    let mut end = 0;
                    let complete = row.cells.iter().all(|cell| {
                        if cell.grid_column != end {
                            return false;
                        }
                        end += cell.colspan;
                        true
                    }) && end == table.grid_width;
                    // This is retrieval only. Require a second populated cell
                    // so incomplete single-cell continuation fragments stay out.
                    complete
                        && row
                            .cells
                            .iter()
                            .filter(|cell| !cell.source.quote.trim().is_empty())
                            .take(2)
                            .count()
                            == 2
                }
                _ => false,
            })
    })
}

fn evidence_row(row: &PhysicalRow<'_>) -> serde_json::Value {
    serde_json::json!({
        "row": row.grid_row,
        "cells": row.cells.iter().map(|cell| serde_json::json!({
            "column": cell.grid_column, "column_span": cell.colspan, "row_span": cell.rowspan,
            "header": cell.header,
            "text": crate::utils::stringutils::mask_embedded_data_uris(cell.source.quote).chars().take(400).collect::<String>(),
            "truncated": cell.source.quote.chars().nth(400).is_some(),
        })).collect::<Vec<_>>(),
    })
}

fn header_rows<'a, 'doc>(table: &'a LogicalTable<'doc>) -> Vec<&'a PhysicalRow<'doc>> {
    table
        .rows
        .iter()
        .take_while(|r| matches!(r.status, RowStatus::Header | RowStatus::Separator))
        .filter(|r| r.status == RowStatus::Header)
        .flat_map(|r| &r.source_rows)
        .take(4)
        .collect()
}

fn retrieval_layout(
    table: &LogicalTable<'_>,
    headers: &[&PhysicalRow<'_>],
) -> Option<HeaderLayout> {
    if headers.is_empty() {
        // HTML tables may represent headings as data cells. Use the first
        // row to prioritize retrieval, but leave its role to the row review.
        header_layout(&[body_rows(table).next()?])
    } else {
        header_layout(headers)
    }
}

type HeaderLayout = Vec<Vec<(usize, usize, usize, String)>>;
type NumericLayouts<'doc> = BTreeMap<(&'doc str, &'doc str), BTreeSet<i64>>;

fn numeric_layouts<'doc>(
    headers: &[&PhysicalRow<'doc>],
    rows: &[&PhysicalRow<'doc>],
    name_column: usize,
    layouts: &mut NumericLayouts<'doc>,
) {
    let [header] = headers else { return };
    let Some(name) = header
        .cells
        .iter()
        .find(|cell| cell.grid_column == name_column)
    else {
        return;
    };
    // Infer a retrieval layout from distinct numeric cells under exact
    // header labels. This does not establish the numeric field's wire role.
    for label in &header.cells {
        if label.grid_column == name_column || label.colspan != 1 || name.colspan != 1 {
            continue;
        }
        let values: Vec<_> = rows
            .iter()
            .filter_map(|row| {
                let cell = row
                    .cells
                    .iter()
                    .find(|cell| cell.grid_column == label.grid_column && cell.colspan == 1)?;
                equivalent_integer_cell(cell.source.quote)
            })
            .collect();
        let distinct: BTreeSet<_> = values.iter().copied().collect();
        if distinct.len() >= 2
            && distinct.len() == values.len()
            && values.len() >= rows.len().div_ceil(2)
        {
            layouts
                .entry((name.source.quote.trim(), label.source.quote.trim()))
                .or_default()
                .extend(distinct);
        }
    }
}

fn detail_candidates<'a, 'doc>(
    table: &'a LogicalTable<'doc>,
    layouts: &NumericLayouts<'doc>,
) -> Vec<(
    &'a PhysicalRow<'doc>,
    &'a PhysicalCell<'doc>,
    &'a PhysicalRow<'doc>,
)> {
    let rows: Vec<_> = body_rows(table).collect();
    let mut fields = BTreeMap::new();
    for row in rows {
        let [label, value] = row.cells.as_slice() else {
            return Vec::new();
        };
        if label.header
            || value.header
            || label.colspan != 1
            || value.colspan != 1
            || label.rowspan != 1
            || value.rowspan != 1
            || fields
                .insert(label.source.quote.trim(), (row, value))
                .is_some()
        {
            return Vec::new();
        }
    }
    let mut found = BTreeMap::new();
    for ((name_label, number_label), known) in layouts {
        if let (Some(&(name_row, name_cell)), Some(&(number_row, number_cell))) =
            (fields.get(name_label), fields.get(number_label))
            && let Some(number) = equivalent_integer_cell(number_cell.source.quote)
            && !known.contains(&number)
        {
            found.insert(
                (name_row.grid_row, number_row.grid_row),
                (name_row, name_cell, number_row),
            );
        }
    }
    found.into_values().collect()
}

struct TableReview<'a, 'doc> {
    table: &'a LogicalTable<'doc>,
    local_heading: Option<&'doc str>,
    introduction: &'doc str,
    headers: Vec<serde_json::Value>,
    sample: Vec<serde_json::Value>,
    column: usize,
    pending: VecDeque<(&'a PhysicalRow<'doc>, &'a PhysicalCell<'doc>)>,
    fallback: VecDeque<(&'a PhysicalRow<'doc>, &'a PhysicalCell<'doc>)>,
    inherited_column: bool,
    repeated_rows: &'a BTreeMap<usize, Vec<serde_json::Value>>,
}

impl TableReview<'_, '_> {
    fn review<E>(
        &mut self,
        limit: usize,
        ask: &mut impl FnMut(&str, &str) -> Result<Authority, E>,
        admitted: &mut Vec<TableDeclaration>,
    ) -> Result<(), E> {
        let rows: Vec<_> = self
            .pending
            .drain(..limit.min(self.pending.len()))
            .collect();
        if let [(row, cell)] = rows.as_slice() {
            let mut context = serde_json::json!({
                "table_span": self.table.source_span,
                "selected_row_span": row.source.span,
                "local_heading": self.local_heading, "table_introduction": self.introduction,
                "headers": self.headers, "identifier_grid_column": self.column,
                "candidate_cell": cell.source.quote.trim().chars().take(400).collect::<String>(),
                "leading_rows": self.sample, "row": evidence_row(row)
            });
            if self.inherited_column
                || cell.rowspan > 1
                || cell.source.quote.split_whitespace().nth(1).is_some()
            {
                let nearby: Vec<_> = self
                    .table
                    .rows
                    .iter()
                    .flat_map(|group| &group.source_rows)
                    .filter(|candidate| {
                        let distance = candidate.grid_row.abs_diff(row.grid_row);
                        (distance != 0 && distance <= 2)
                            || (candidate.grid_row > row.grid_row
                                && candidate.grid_row - row.grid_row < cell.rowspan)
                    })
                    .take(12)
                    .map(evidence_row)
                    .collect();
                if !nearby.is_empty() {
                    context["neighboring_rows_for_context"] = serde_json::json!(nearby);
                }
            }
            let prompt = if self.inherited_column {
                CONTINUATION_ROW_AUTHORITY
            } else {
                ROW_AUTHORITY
            };
            let candidate = match ask(prompt, &context.to_string())? {
                Authority::Declaration => name(cell),
                Authority::NamedDeclaration { name } => {
                    let whole_multiword_cell = name == cell.source.quote.trim()
                        && name.split_whitespace().nth(1).is_some();
                    let anchored = if whole_multiword_cell {
                        None
                    } else {
                        reviewed_name(cell, name)
                    };
                    match anchored {
                        Some(name) => Some(name),
                        None => recover_row_name(cell, &mut context, ask)?,
                    }
                }
                _ => None,
            };
            if let Some(name) = candidate {
                let mut declaration = table_declaration(row, name);
                if let Some(peers) = self.repeated_rows.get(&row.source.span.start) {
                    context["repeated_occurrences"] = serde_json::json!(peers);
                    context["proposed_name"] = serde_json::json!(declaration.name.name);
                    if !matches!(
                        ask(OPERATIVE_ROW, &context.to_string())?,
                        Authority::OperativeRow { name } if name == declaration.name.name
                    ) {
                        return Ok(());
                    }
                    declaration.operative_row_review = true;
                }
                admitted.push(declaration);
            }
        } else if !rows.is_empty() {
            let context = serde_json::json!({
                "table_span": self.table.source_span,
                "candidate_row_spans": rows.iter().map(|(row, _)| &row.source.span).collect::<Vec<_>>(),
                "local_heading": self.local_heading, "table_introduction": self.introduction,
                "headers": self.headers, "identifier_grid_column": self.column,
                "leading_rows": self.sample,
                "candidates": rows.iter().map(|(row, _)| evidence_row(row)).collect::<Vec<_>>(),
            });
            let mut decisions = BTreeMap::new();
            if let Authority::RowDeclarations { rows: reviewed } =
                ask(ROW_GROUP_AUTHORITY, &context.to_string())?
            {
                for decision in reviewed {
                    // More than one proposed name for the same row leaves its
                    // declaration unresolved. Do not select one by reply order.
                    decisions
                        .entry(decision.row)
                        .and_modify(|name| *name = None)
                        .or_insert(Some(decision.name));
                }
            }
            for (row, cell) in rows {
                if self.repeated_rows.contains_key(&row.source.span.start) {
                    self.fallback.push_back((row, cell));
                } else if let Some(name) = decisions
                    .remove(&row.grid_row)
                    .flatten()
                    .and_then(|name| reviewed_name(cell, name))
                {
                    admitted.push(table_declaration(row, name));
                } else if plausible_fallback(row, cell) {
                    self.fallback.push_back((row, cell));
                }
            }
        }
        Ok(())
    }
}

fn plausible_fallback(row: &PhysicalRow<'_>, cell: &PhysicalCell<'_>) -> bool {
    let raw = cell.source.quote.trim();
    let Some(first) = raw.split_whitespace().next() else {
        return false;
    };
    first.len() <= 96
        && (first == raw
            || row.cells.iter().any(|other| {
                other.grid_column != cell.grid_column
                    && other
                        .source
                        .quote
                        .trim_start()
                        .starts_with(|ch: char| ch.is_ascii_digit())
            }))
}

fn reviewed_name(cell: &PhysicalCell<'_>, name: String) -> Option<EntityLocator> {
    if name.len() > 128 {
        return None;
    }
    let local = super::entity_registry::catalogue_name_offset(cell.source.quote, &name)?;
    Some(EntityLocator {
        name,
        offset: cell.source.span.start + local,
    })
}

fn recover_row_name<E>(
    cell: &PhysicalCell<'_>,
    context: &mut serde_json::Value,
    ask: &mut impl FnMut(&str, &str) -> Result<Authority, E>,
) -> Result<Option<EntityLocator>, E> {
    let text = cell.source.quote.trim();
    let options: Vec<_> = text
        .char_indices()
        .take_while(|(end, _)| *end <= 128)
        .filter(|(_, ch)| ch.is_whitespace())
        .map(|(end, _)| text[..end].trim_end())
        .chain(std::iter::once(text))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter_map(|name| reviewed_name(cell, name.to_owned()))
        .collect();
    if options.is_empty() {
        return Ok(None);
    }
    context["name_options"] = serde_json::json!(
        options
            .iter()
            .enumerate()
            .map(|(index, option)| serde_json::json!({"choice":index + 1, "name": option.name}))
            .collect::<Vec<_>>()
    );
    Ok(match ask(ROW_NAME_RECOVERY, &context.to_string())? {
        Authority::NameChoice { choice } => choice
            .checked_sub(1)
            .and_then(|index| options.into_iter().nth(index)),
        _ => None,
    })
}

fn leading_cell_location(cell: &PhysicalCell<'_>) -> Option<DeclarationId> {
    let text = cell.source.quote.trim_start();
    (!text.is_empty())
        .then(|| DeclarationId(cell.source.span.start + cell.source.quote.len() - text.len()))
}

fn table_declaration(row: &PhysicalRow<'_>, name: EntityLocator) -> TableDeclaration {
    TableDeclaration {
        row: row.source.span.clone(),
        name,
        category: "message".into(),
        operative_row_review: false,
    }
}

fn header_layout(rows: &[&PhysicalRow<'_>]) -> Option<HeaderLayout> {
    if rows.is_empty()
        || rows.iter().flat_map(|r| &r.cells).any(|c| {
            let label = c.source.quote.trim();
            label.is_empty() || label.len() > 100
        })
    {
        return None;
    }
    Some(
        rows.iter()
            .map(|r| {
                r.cells
                    .iter()
                    .map(|c| {
                        let label = c
                            .source
                            .quote
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        (c.grid_column, c.colspan, c.rowspan, label.to_lowercase())
                    })
                    .collect()
            })
            .collect(),
    )
}

#[derive(Debug, Default, Deserialize, Serialize)]
pub(super) struct DiscoveryProgress {
    table_window: usize,
    pub(super) stop: Option<DiscoveryStop>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending_review: Option<PendingCatalogueReview>,
    reviews: BTreeMap<String, ReviewReceipt>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) priority_tables: BTreeSet<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum DiscoveryStop {
    Complete,
    TableLimit,
    InferenceBudget,
    Interrupted,
}

#[derive(Debug, Deserialize, Serialize)]
struct PendingCatalogueReview {
    fingerprint: String,
    table_span: Option<std::ops::Range<usize>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    row_span: Option<std::ops::Range<usize>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    candidate_row_spans: Vec<std::ops::Range<usize>>,
}

#[derive(Debug, Deserialize, Serialize)]
struct ReviewReceipt {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    planned_name: Option<String>,
    table_span: Option<std::ops::Range<usize>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    row_span: Option<std::ops::Range<usize>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    candidate_row_spans: Vec<std::ops::Range<usize>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    repair: bool,
    decision: Authority,
}

impl DiscoveryProgress {
    pub(super) fn pending_row_review(
        &self,
        table: Option<&std::ops::Range<usize>>,
        row: &std::ops::Range<usize>,
    ) -> Option<&str> {
        let pending = self.pending_review.as_ref()?;
        (pending.table_span.as_ref() == Some(table?) && pending.row_span.as_ref() == Some(row))
            .then_some(pending.fingerprint.as_str())
    }

    pub(super) fn planned_reviews(
        &self,
        row: &std::ops::Range<usize>,
        token: &str,
    ) -> Vec<serde_json::Value> {
        self.reviews
            .iter()
            .filter(|(_, r)| {
                r.row_span.as_ref() == Some(row) && r.planned_name.as_deref() == Some(token)
            })
            .map(|(key, r)| serde_json::json!({"fingerprint":key,"decision":r.decision}))
            .collect()
    }
    pub(super) fn is_empty(&self) -> bool {
        self.table_window == 0
            && self.stop.is_none()
            && self.pending_review.is_none()
            && self.reviews.is_empty()
            && self.priority_tables.is_empty()
    }

    pub(super) fn validates_operative_rows<'a>(
        &self,
        declarations: impl Iterator<Item = &'a TableDeclaration>,
    ) -> bool {
        declarations
            .filter(|declaration| declaration.operative_row_review)
            .all(|declaration| {
                self.reviews.values().any(|review| {
                    review.row_span.as_ref() == Some(&declaration.row)
                        && matches!(&review.decision,
                        Authority::OperativeRow { name } if name == &declaration.name.name)
                })
            })
    }

    pub(super) fn prioritize_reference_tables(
        &mut self,
        references: &[ReferenceHypothesis],
        tables: &[LogicalTable<'_>],
    ) {
        let names: BTreeSet<_> = references
            .iter()
            .filter(|reference| {
                reference.mention.is_some()
                    && reference.target_entity.is_none()
                    && reference.retrieved_declarations.is_empty()
                    && reference
                        .target_name
                        .as_ref()
                        .is_none_or(|name| name == &reference.mention_name)
            })
            .map(|reference| reference.mention_name.as_str())
            .collect();
        if !names.is_empty() {
            self.priority_tables
                .extend(tables.iter().filter_map(|table| {
                    body_rows(table)
                        .flat_map(|row| &row.cells)
                        .any(|cell| {
                            !cell.header
                                && cell.colspan == 1
                                && names.contains(cell.source.quote.trim())
                        })
                        .then_some(table.source_span.start)
                }));
        }
    }

    pub(super) fn summary(&self) -> serde_json::Value {
        let negatives = self
            .reviews
            .values()
            .filter(|review| {
                matches!(
                    review.decision,
                    Authority::Other | Authority::Reserved | Authority::Reference
                )
            })
            .count();
        let invalid = self
            .reviews
            .values()
            .filter(|review| matches!(review.decision, Authority::InvalidReply))
            .count();
        let exhausted = self
            .reviews
            .values()
            .filter(|review| review.repair && matches!(review.decision, Authority::InvalidReply))
            .count();
        serde_json::json!({
            "stop": self.stop,
            "table_window": self.table_window,
            "saved_reviews": self.reviews.len(),
            "pending_review": self.pending_review,
            "negative_reviews": negatives,
            "invalid_replies": invalid,
            "exhausted_invalid_reviews": exhausted,
            "priority_table_starts": self.priority_tables,
        })
    }
}

#[derive(Default)]
pub(super) struct CatalogueRun {
    pub(super) budget: Option<TextBudgetStatus>,
    pub(super) interruption: Option<LlmCallResult>,
}

fn cached_authority(
    llm: &LlmCall<'_>,
    checkpoint: &mut ExtractionCheckpoint,
    checkpoint_file: &Path,
    prompt: &str,
    context: &str,
    repair: bool,
) -> Result<Authority, WorkflowResult> {
    let token_limit = llm.max_tokens().to_string();
    let mut profile = vec![prompt, llm.text_model(), &token_limit];
    if prompt == FRAGMENT_OWNERSHIP {
        profile.push("role_first_fragment_selector_or_other_v2");
    }
    if prompt == ALLOCATION_ROLES {
        profile.push(ALLOCATION_ROLES_GRAMMAR);
    }
    if repair {
        profile.push("catalogue_json_repair_v1");
    }
    let key = extraction_fingerprint(context, &profile);
    if let Some(decision) = checkpoint.catalogue_discovery.reviews.get(&key) {
        return Ok(decision.decision.clone());
    }
    let document: serde_json::Value =
        serde_json::from_str(context).expect("catalogue requests are JSON");
    let table_span: Option<std::ops::Range<usize>> =
        serde_json::from_value(document["table_span"].clone()).ok();
    let row_span = serde_json::from_value(document["selected_row_span"].clone()).ok();
    let candidate_row_spans: Vec<_> =
        serde_json::from_value(document["candidate_row_spans"].clone()).unwrap_or_default();
    checkpoint.catalogue_discovery.pending_review = Some(PendingCatalogueReview {
        fingerprint: key.clone(),
        table_span: table_span.clone(),
        row_span: row_span.clone(),
        candidate_row_spans: candidate_row_spans.clone(),
    });
    let decision =
        review_authority(llm, prompt, context, repair).map_err(WorkflowResult::LlmCallResult)?;
    checkpoint.catalogue_discovery.pending_review = None;
    checkpoint.catalogue_discovery.reviews.insert(
        key,
        ReviewReceipt {
            table_span,
            row_span,
            candidate_row_spans,
            repair,
            planned_name: (prompt == REVIEW_MISSING_OCCURRENCE)
                .then(|| document["proposed_name"].as_str().map(str::to_owned))
                .flatten(),
            decision: decision.clone(),
        },
    );
    save_checkpoint(checkpoint_file, checkpoint).map_err(WorkflowResult::Error)?;
    Ok(decision)
}

fn ask_catalogue(
    llm: &LlmCall<'_>,
    checkpoint: &mut ExtractionCheckpoint,
    checkpoint_file: &Path,
    prompt: &str,
    context: &str,
) -> Result<Authority, WorkflowResult> {
    match cached_authority(llm, checkpoint, checkpoint_file, prompt, context, false)? {
        Authority::InvalidReply if prompt != ALLOCATION_ROLES => {
            cached_authority(llm, checkpoint, checkpoint_file, prompt, context, true)
        }
        decision => Ok(decision),
    }
}

/// Compare by original location and case-sensitive spelling. The source
/// inventory already exists when the broad scan returns no declarations.
/// Reuse the discovery call budget and persisted review receipts.
fn reconcile_inventory<E>(
    plan: &inventory::Inventory<'_>,
    analysis: &DocumentAnalysis<'_>,
    registry: &EntityRegistry,
    established: &BTreeSet<(usize, String)>,
    previous_authority: &BTreeMap<String, IdentifierReview>,
    admitted: &mut Vec<TableDeclaration>,
    mut review: impl FnMut(&str, &str) -> Result<Authority, E>,
) -> Result<(), E> {
    for occurrence in plan.occurrences.iter().filter(|o| o.actionable()) {
        let id = DeclarationId(occurrence.span.start);
        let adverse = previous_authority
            .get(&format!("entity:{}", id.0))
            .and_then(|review| occurrence.misplaced_authority_witness(analysis, review));
        if registry.conflicting_declarations.contains(&id)
            || registry.declarations.get(&id).is_some_and(|prior| {
                prior.iter().any(|d| {
                    d.name != occurrence.token
                        || (message_category(&d.category) && adverse.is_none())
                })
            })
            || established.contains(&(id.0, occurrence.token.to_owned()))
            || admitted
                .iter()
                .any(|d| d.name.offset == id.0 && d.name.name == occurrence.token)
        {
            continue;
        }
        let Some(context) = occurrence.review_context(analysis.source, adverse) else {
            continue;
        };
        if let Authority::OperativeRow { name } = review(REVIEW_MISSING_OCCURRENCE, &context)?
            && name == occurrence.token
        {
            admitted.push(TableDeclaration {
                row: occurrence.region.clone(),
                name: EntityLocator { offset: id.0, name },
                category: "message".into(),
                operative_row_review: true,
            });
        }
    }
    Ok(())
}

/// Reconstruct the bounded discovery walk using exact reviewed requests.
/// Save each response before advancing so a timeout never records a rejection.
pub(super) fn discover(
    inventory: Option<&inventory::Inventory<'_>>,
    registry: &EntityRegistry,
    tables: &[LogicalTable<'_>],
    analysis: &DocumentAnalysis<'_>,
    llm: &LlmCall<'_>,
    limit: usize,
    (checkpoint, checkpoint_file): (&mut ExtractionCheckpoint, &Path),
) -> Result<(Vec<TableDeclaration>, CatalogueRun), WorkflowResult> {
    let progress = &mut checkpoint.catalogue_discovery;
    let completed = progress.stop == Some(DiscoveryStop::Complete);
    if progress.table_window == 0 || progress.stop == Some(DiscoveryStop::TableLimit) {
        progress.table_window = progress.table_window.saturating_add(limit);
    }
    progress.table_window = progress.table_window.max(limit);
    let window = progress.table_window;
    let priority = progress.priority_tables.clone();
    progress.stop = None;
    let mut admitted = Vec::new();
    let result = if completed {
        Ok(false)
    } else {
        scan(
            registry,
            tables,
            analysis,
            (window, ROWS_PER_REVIEW, &priority),
            &mut admitted,
            |prompt, context| ask_catalogue(llm, checkpoint, checkpoint_file, prompt, context),
        )
    }
    .and_then(|limited| {
        if !limited {
            let peers = caption_recovery_tables(tables, analysis, &checkpoint.catalogue_discovery);
            recover_caption_rows(
                registry,
                analysis,
                tables,
                &peers,
                &mut admitted,
                |prompt, context| ask_catalogue(llm, checkpoint, checkpoint_file, prompt, context),
            )?;
            if let Some(plan) = inventory {
                let established = checkpoint
                    .original_message_declarations
                    .iter()
                    .flatten()
                    .chain(&checkpoint.supplemental_message_declarations)
                    .map(|d| (d.name.offset, d.name.name.clone()))
                    .collect();
                let previous_authority = checkpoint.message_identifier_reviews.clone();
                reconcile_inventory(
                    plan,
                    analysis,
                    registry,
                    &established,
                    &previous_authority,
                    &mut admitted,
                    |prompt, context| {
                        ask_catalogue(llm, checkpoint, checkpoint_file, prompt, context)
                    },
                )?;
            }
        }
        Ok(limited)
    });
    let mut run = CatalogueRun {
        budget: llm.text_budget_status(),
        ..Default::default()
    };
    checkpoint.catalogue_discovery.stop = Some(match result {
        Ok(true) => DiscoveryStop::TableLimit,
        Ok(false) => DiscoveryStop::Complete,
        Err(WorkflowResult::LlmCallResult(LlmCallResult::TextBudgetExhausted(_))) => {
            DiscoveryStop::InferenceBudget
        }
        Err(WorkflowResult::LlmCallResult(error @ LlmCallResult::RequestError(_)))
            if run.budget.is_some() =>
        {
            run.interruption = Some(error);
            DiscoveryStop::Interrupted
        }
        Err(error) => {
            checkpoint.catalogue_discovery.stop = Some(DiscoveryStop::Interrupted);
            save_checkpoint(checkpoint_file, checkpoint).map_err(WorkflowResult::Error)?;
            return Err(error);
        }
    });
    admitted.sort_by_key(|declaration| declaration.name.offset);
    Ok((admitted, run))
}

#[cfg(test)]
fn discover_with<E>(
    registry: &EntityRegistry,
    tables: &[LogicalTable<'_>],
    analysis: &DocumentAnalysis<'_>,
    limit: usize,
    rows_per_review: usize,
    ask: impl FnMut(&str, &str) -> Result<Authority, E>,
) -> Result<Vec<TableDeclaration>, E> {
    let mut admitted = Vec::new();
    scan(
        registry,
        tables,
        analysis,
        (limit, rows_per_review, &BTreeSet::new()),
        &mut admitted,
        ask,
    )?;
    admitted.sort_by_key(|declaration| declaration.name.offset);
    Ok(admitted)
}

type CaptionKey<'a> = (Option<usize>, usize, &'a str);

/// A continuation explicitly names the earlier table within the same
/// source section. Different section or grid coordinates need separate review.
fn caption_key<'a>(
    analysis: &'a DocumentAnalysis<'a>,
    table: &LogicalTable<'_>,
) -> Option<(CaptionKey<'a>, bool)> {
    let caption =
        super::source_tree::preceding_source_line(analysis.source, table.source_span.start)?;
    let named_table = caption.trim_end();
    let base = [" (continued)", " (cont.)"].into_iter().find_map(|suffix| {
        let start = named_table.len().checked_sub(suffix.len())?;
        named_table
            .get(start..)?
            .eq_ignore_ascii_case(suffix)
            .then(|| named_table[..start].trim_end())
    });
    let section = analysis
        .heading_path_at(table.source_span.start)
        .last()
        .copied();
    let title = base.unwrap_or(named_table);
    (!title.is_empty()).then_some(((section, table.grid_width, title), base.is_some()))
}

/// A repeated printed caption can survive even when conversion joins the
/// identifier and description columns. It only retrieves a table for review.
struct CaptionPeer<'a, 'doc> {
    table: &'a LogicalTable<'doc>,
    peer: &'a LogicalTable<'doc>,
    column: usize,
}

fn mapped_identifier_column(
    peer: &HeaderLayout,
    column: usize,
    local: &HeaderLayout,
) -> Option<usize> {
    if peer == local {
        return Some(column);
    }
    let ([original], [merged]) = (peer.as_slice(), local.as_slice()) else {
        return None;
    };
    let index = original
        .iter()
        .position(|(col, width, _, _)| *col == column && *width == 1)?;
    let next = original.get(index + 1)?;
    if next.0 != column + 1 || next.1 != 1 {
        return None;
    }
    let pair = format!("{} {}", original[index].3, next.3);
    let mut matches = merged
        .iter()
        .filter(|(_, width, _, label)| *width == 1 && *label == pair);
    let found = matches.next()?.0;
    matches.next().is_none().then_some(found)
}

fn caption_recovery_tables<'a, 'doc>(
    tables: &'a [LogicalTable<'doc>],
    analysis: &'doc DocumentAnalysis<'doc>,
    progress: &DiscoveryProgress,
) -> Vec<CaptionPeer<'a, 'doc>> {
    let mut rejected = BTreeSet::new();
    let mut allocated = BTreeSet::new();
    let mut columns = BTreeMap::<_, BTreeMap<usize, usize>>::new();
    for receipt in progress.reviews.values() {
        let Some(span) = &receipt.table_span else {
            continue;
        };
        if (receipt.row_span.is_some()
            && matches!(
                receipt.decision,
                Authority::Declaration
                    | Authority::NamedDeclaration { .. }
                    | Authority::OperativeRow { .. }
            ))
            || matches!(&receipt.decision,Authority::RowDeclarations{rows} if !rows.is_empty() && !receipt.candidate_row_spans.is_empty())
        {
            allocated.insert(span.start);
        }
        if receipt.row_span.is_some() || !receipt.candidate_row_spans.is_empty() {
            continue;
        }
        match receipt.decision {
            Authority::Catalogue { identifier_column } => {
                *columns
                    .entry(span.start)
                    .or_default()
                    .entry(identifier_column)
                    .or_default() += 1
            }
            Authority::Other => {
                rejected.insert(span.start);
            }
            _ => {}
        }
    }
    let peers = tables
        .iter()
        .filter_map(|table| {
            let decisions = columns.get(&table.source_span.start)?;
            let (&column, &reviews) = decisions.first_key_value()?;
            if decisions.len() != 1 || reviews < 2 || !allocated.contains(&table.source_span.start)
            {
                return None;
            }
            Some((
                table,
                column,
                caption_key(analysis, table)?,
                retrieval_layout(table, &header_rows(table))?,
            ))
        })
        .collect::<Vec<_>>();
    tables
        .iter()
        .filter_map(|table| {
            if !rejected.contains(&table.source_span.start)
                || columns.contains_key(&table.source_span.start)
            {
                return None;
            }
            let ((section, _, title), continued) = caption_key(analysis, table)?;
            let layout = retrieval_layout(table, &header_rows(table))?;
            let mut matches = peers.iter().filter_map(
                |(peer, column, ((peer_section, _, prior), peer_continued), signature)| {
                    if section != *peer_section
                        || title != *prior
                        || !(continued || *peer_continued)
                    {
                        return None;
                    }
                    Some((
                        *peer,
                        mapped_identifier_column(signature, *column, &layout)?,
                    ))
                },
            );
            let (peer, column) = matches.next()?;
            if !matches.all(|(_, other)| other == column) {
                return None;
            }
            Some(CaptionPeer {
                table,
                peer,
                column,
            })
        })
        .collect()
}

/// Both sides of the ownership decision remain expressible. Copying an
/// entire merged cell is deliberately not a valid answer to this exact-token question.
fn ownership_grammar(token: &str) -> String {
    let literal = serde_json::json!(serde_json::json!(token).to_string());
    format!(
        r#"root ::= ws "{{" ws "\"role\"" ws ":" ws ( "\"operative_row\"" ws "," ws "\"name\"" ws ":" ws {literal} | "\"other\"" ) ws "}}" ws
ws ::= [ \t\n\r]*
"#
    )
}

const FRAGMENT_OWNERSHIP: &str = r#"Compare a candidate catalogue entry with a separately printed wire example. The claim concerns exactly the case-sensitive candidate.selector, excluding its following description. Determine which role that token has in the original table: does it introduce a whole current message with its own operands, or describe one parameter of the preceding message? Inspect the inherited column meanings, operand count and type declarations on the continuation rows. The separate frame is corroboration of use, not authority to define a message. If the definition itself allocates the selector, reply {"role":"operative_row","name":"exact token"}. If the material is only a continuation, illustration, conflict or unclear, reply {"role":"other"}."#;

/// Retrieve a separate complete line inside a fenced example. The example
/// corroborates usage; it cannot change the role of a source table.
fn independent_frame_line<'a>(
    source: &'a str,
    frame: &str,
    table: &std::ops::Range<usize>,
) -> Option<super::message_fragments::Cell<'a>> {
    let mut at = 0;
    let mut fence: Option<(char, usize)> = None;
    for line in source.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let text = line.trim();
        if let Some(ch @ ('`' | '~')) = text.chars().next() {
            let width = text.chars().take_while(|c| *c == ch).count();
            if width >= 3 {
                match fence {
                    Some((marker, open))
                        if ch == marker && width >= open && text.len() == width =>
                    {
                        fence = None
                    }
                    None => fence = Some((ch, width)),
                    _ => {}
                }
                continue;
            }
        }
        if fence.is_some()
            && (at <= table.start || start >= table.end)
            && text.len() <= 400
            && text
                .strip_prefix(frame)
                .is_some_and(|tail| tail.is_empty() || tail.starts_with(char::is_whitespace))
        {
            let start = start + line.len() - line.trim_start().len();
            return Some(super::message_fragments::Cell {
                span: start..start + text.len(),
                quote: text,
            });
        }
    }
    None
}

const CONFIRM_CAPTION_ROW: &str = r#"Independently verify the proposed case-sensitive message name against the original selected row and its neighboring rows. The earlier whole-table assessment did not establish catalogue authority. The matching caption and peer header alone do not prove this row is operative. Does this precise cell declare the proposed entire message? Exclude reserved identities, examples, field names, parameter continuations, references and descriptions. Return {"role":"operative_row","name":"exact name"} only for a current definition, otherwise {"role":"other"}."#;

pub(super) fn single_letter_selector_role(quote: &str) -> Option<&'static str> {
    let text = quote.to_ascii_lowercase();
    text.split('.').map(str::trim).find_map(|sentence| {
        let declaration = sentence.strip_prefix("the first field is ")?;
        let (role, domain) = declaration.split_once(',')?;
        if !matches!(
            domain.trim(),
            "a single alphabetic character"
                | "a single alphabetic character in the standard command set"
        ) {
            return None;
        }
        match role.trim() {
            "a message type" => Some("message type"),
            "a message identifier" => Some("message identifier"),
            "the discriminator" => Some("discriminator"),
            _ => None,
        }
    })
}

fn quoted_frame_for<'a>(mut text: &'a str, token: &str) -> Option<&'a str> {
    while let Some((_, rest)) = text.split_once('"') {
        let (quote, tail) = rest.split_once('"')?;
        let mut fields = quote.split_whitespace();
        if fields.next() == Some(token) && fields.next().is_some() && quote.len() <= 128 {
            return Some(quote);
        }
        text = tail;
    }
    None
}

/// A worked frame corroborates the token boundary only. The original catalogue
/// row, the applicability of the grammar, and the operative role still need review.
fn corroborated_selector_prefix(
    cell: &PhysicalCell<'_>,
    row: &PhysicalRow<'_>,
    rows: &[&PhysicalRow<'_>],
    grammar: &str,
    context: &mut serde_json::Value,
) -> Option<EntityLocator> {
    let (token, description) = cell.source.quote.trim().split_once(char::is_whitespace)?;
    if !matches!(token.as_bytes(), [letter] if letter.is_ascii_alphabetic())
        || description.trim().is_empty()
    {
        return None;
    }
    let (use_row, frame) = rows
        .iter()
        .filter(|r| r.grid_row >= row.grid_row && r.grid_row - row.grid_row <= 3)
        .find_map(|r| {
            r.cells
                .iter()
                .find_map(|cell| quoted_frame_for(cell.source.quote, token))
                .map(|quote| (r, quote))
        })?;
    context["proposed_binding_evidence"] = serde_json::json!({
        "candidate_shared_rule":grammar, "frame_mention":frame, "frame_row_span":use_row.source.span,
        "review_question":"Does this grammar apply to this catalogue's identifier column, and does the declaration assign the same token used at the start of the quoted frame? The frame alone cannot establish an operative definition."
    });
    reviewed_name(cell, token.to_owned())
}

pub(super) fn section_names_selector_role(heading: &str, role: &str) -> bool {
    let words = heading
        .split(|ch: char| !ch.is_ascii_alphabetic())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>();
    let role = role.split_whitespace().collect::<Vec<_>>();
    words.windows(role.len()).any(|window| {
        window
            .iter()
            .zip(&role)
            .enumerate()
            .all(|(index, (word, expected))| {
                word == expected
                    || (index + 1 == role.len() && word.strip_suffix('s') == Some(expected))
            })
    })
}

fn reserved_control(row: &PhysicalRow<'_>, column: usize) -> bool {
    if !row.cells.iter().any(|c| {
        c.grid_column == column
            && c.colspan == 1
            && c.rowspan == 1
            && matches!(c.source.quote.trim().as_bytes(), [letter] if letter.is_ascii_alphabetic())
    }) {
        return false;
    }
    let mut meaning = row
        .cells
        .iter()
        .filter(|c| c.grid_column != column)
        .map(|c| c.source.quote.trim())
        .filter(|value| !value.is_empty());
    meaning
        .next()
        .is_some_and(|text| text.eq_ignore_ascii_case("reserved"))
        && meaning.next().is_none()
}

fn compare_caption_allocation<E>(
    source: &str,
    rows: [&PhysicalRow<'_>; 3],
    caption: &str,
    rule: &str,
    column: usize,
    table_span: &std::ops::Range<usize>,
    ask: &mut impl FnMut(&str, &str) -> Result<Authority, E>,
) -> Result<bool, E> {
    let mut ordered = rows;
    ordered.sort_by_key(|row| row.grid_row);
    let reserved = rows[2].grid_row;
    let expected = ordered.map(|r| {
        if r.grid_row == reserved {
            "reserved"
        } else {
            "allocated"
        }
    });
    let names = ordered
        .iter()
        .filter_map(|row| {
            row.cells
                .iter()
                .find(|c| c.grid_column == column && c.colspan == 1)
        })
        .map(|cell| cell.source.quote.trim())
        .collect::<BTreeSet<_>>();
    if names.len() != ordered.len() || ordered.iter().any(|r| r.source.quote.len() > 2000) {
        return Ok(false);
    }
    let context = serde_json::json!({
        "caption":caption, "shared_first_field_rule":rule, "identifier_grid_column":column,
        "table_span":table_span, "candidate_row_spans":ordered.map(|r| &r.source.span),
        "candidates":ordered.map(|r| serde_json::json!({"row":r.grid_row, "original":r.source.quote})),
    });
    let Authority::AllocationRoles { roles } = ask(ALLOCATION_ROLES, &context.to_string())? else {
        return Ok(false);
    };
    if roles == expected {
        return Ok(true);
    }
    // A group rejection can concern the comparison peer rather than the
    // selected entry. A fresh row-level review must establish the latter.
    if roles.len() != ordered.len()
        || !ordered.iter().zip(&roles).all(|(row, role)| {
            (row.grid_row != rows[0].grid_row || role == "allocated")
                && (row.grid_row != reserved || role == "reserved")
        })
    {
        return Ok(false);
    }
    let Some(cell) = rows[0]
        .cells
        .iter()
        .find(|c| c.grid_column == column && c.colspan == 1)
    else {
        return Ok(false);
    };
    let context = serde_json::json!({
        "caption":caption, "shared_first_field_rule":rule, "table_span":table_span,
        "row_span":rows[0].source.span, "original_row":rows[0].source.quote,
        "selected_cell":cell.source.quote, "reserved_control":rows[2].source.quote,
    });
    let Authority::OperativeRow { name } = ask(ADJUDICATE_ALLOCATED_ROW, &context.to_string())?
    else {
        return Ok(false);
    };
    let identifier = cell.source.quote.trim();
    if name == identifier {
        return Ok(true);
    }
    // A reviewer can affirm the row but return its descriptive title. The
    // different name is never used as a locator. Resolve the specific column
    // independently, only when both competing strings occur in this row.
    if name.trim().is_empty()
        || !rows[0]
            .cells
            .iter()
            .any(|other| other.grid_column != column && other.source.quote.contains(&name))
    {
        return Ok(false);
    }
    let mut options = [identifier, name.as_str()];
    options.sort();
    let mut context = context;
    context["name_options"] = serde_json::json!(
        options
            .iter()
            .enumerate()
            .map(|(i, name)| serde_json::json!({"choice":i+1,"name":name}))
            .collect::<Vec<_>>()
    );
    let examples = crate::utils::stringutils::iter_fenced_blocks(source)
        .into_iter()
        .flat_map(|block| {
            block
                .content
                .lines()
                .filter(|line| {
                    line.len() <= 1500 && line.split_ascii_whitespace().next() == Some(identifier)
                })
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .take(3)
        .collect::<Vec<_>>();
    context["original_transcript_lines_for_comparison"] = serde_json::json!(examples);
    context["identifier_grid_column"] = serde_json::json!(column);
    context["comparison_row"] = serde_json::json!(rows[1].source.quote);
    Ok(
        matches!(ask(ALLOCATED_IDENTIFIER, &context.to_string())?, Authority::NameChoice {choice} if choice.checked_sub(1).and_then(|i| options.get(i)) == Some(&identifier)),
    )
}

fn recover_caption_rows<E>(
    registry: &EntityRegistry,
    analysis: &DocumentAnalysis<'_>,
    tables: &[LogicalTable<'_>],
    offers: &[CaptionPeer<'_, '_>],
    admitted: &mut Vec<TableDeclaration>,
    mut ask: impl FnMut(&str, &str) -> Result<Authority, E>,
) -> Result<(), E> {
    let repeated = repeated_leading_rows(tables, analysis);
    for offer in offers {
        let table = offer.table;
        let heading_rows = header_rows(table);
        let rows: Vec<_> = body_rows(table).collect();
        let repeated_header = if heading_rows.is_empty() {
            rows.first().map(|r| r.grid_row)
        } else {
            None
        };
        let caption =
            super::source_tree::preceding_source_line(analysis.source, table.source_span.start);
        let peer_caption = super::source_tree::preceding_source_line(
            analysis.source,
            offer.peer.source_span.start,
        );
        let headers = retrieval_layout(table, &heading_rows);
        let peer_headers = retrieval_layout(offer.peer, &header_rows(offer.peer));
        let local_heading = table_context(table, analysis).0.last().copied();
        let mut disputed = Vec::new();
        let mut confirmed = None;
        for row in &rows {
            if repeated_header == Some(row.grid_row) {
                continue;
            }
            let Some(cell) = row
                .cells
                .iter()
                .find(|c| !c.header && c.colspan == 1 && c.grid_column == offer.column)
            else {
                continue;
            };
            let Some(id) = leading_cell_location(cell) else {
                continue;
            };
            if !plausible_fallback(row, cell) || registry.conflicting_declarations.contains(&id) {
                continue;
            }
            let nearby = rows
                .iter()
                .filter(|r| r.grid_row != row.grid_row && r.grid_row.abs_diff(row.grid_row) <= 2)
                .map(|r| evidence_row(r))
                .collect::<Vec<_>>();
            let mut context = serde_json::json!({
                "table_span":table.source_span,"selected_row_span":row.source.span,"caption":caption,
                "local_heading":local_heading,"peer_caption":peer_caption,"peer_span":offer.peer.source_span,
                "peer_header":peer_headers,"header":headers,"identifier_grid_column":offer.column,
                "row":evidence_row(row),"candidate_cell":cell.source.quote.chars().take(400).collect::<String>(),
                "neighboring_rows_for_context":nearby,
            });
            if let Some(occurrences) = repeated.get(&row.source.span.start) {
                context["repeated_occurrences"] = serde_json::json!(occurrences);
            }
            let joined = headers != peer_headers;
            let fragment = (joined && offer.column == 0)
                .then(|| {
                    let pairs = table
                        .rows
                        .iter()
                        .flat_map(|group| &group.source_rows)
                        .skip_while(|r| r.grid_row < row.grid_row)
                        .map_while(|r| {
                            let [left, right] = r.cells.as_slice() else {
                                return None;
                            };
                            [left, right]
                                .iter()
                                .all(|c| !c.header && c.colspan == 1 && c.rowspan == 1)
                                .then(|| {
                                    [left, right].map(|c| super::message_fragments::Cell {
                                        span: c.source.span.clone(),
                                        quote: c.source.quote,
                                    })
                                })
                        });
                    super::message_fragments::joined_entry(pairs)
                })
                .flatten();
            let decision = ask(CONTINUATION_ROW_AUTHORITY, &context.to_string())?;
            let locator = match decision {
                Authority::Declaration => name(cell),
                Authority::NamedDeclaration { name } => reviewed_name(cell, name),
                Authority::Other if fragment.is_some() => None,
                _ => continue,
            };
            let whole_description = |loc: &EntityLocator| {
                joined
                    && loc.name.split_whitespace().count() > 1
                    && loc.name == cell.source.quote.trim()
            };
            let locator = locator.filter(|loc| !whole_description(loc));
            let binding_rule = |context: &mut serde_json::Value| {
                if !joined {
                    return None;
                }
                let mut rules = analysis.source[..table.source_span.start]
                    .lines()
                    .filter(|line| {
                        line.len() <= 1600 && single_letter_selector_role(line).is_some()
                    });
                let rule = rules.next()?;
                if rules.next().is_some() {
                    return None;
                }
                corroborated_selector_prefix(cell, row, &rows, rule, context)
            };
            let locator = if let Some(entry) = &fragment {
                if locator
                    .as_ref()
                    .is_some_and(|prior| prior.name != entry.selector)
                {
                    // Distinct admissible names require separate adjudication.
                    continue;
                }
                context["fragmented_entry"] = serde_json::json!(entry);
                binding_rule(&mut context)
                    .or_else(|| reviewed_name(cell, entry.selector.to_owned()))
            } else {
                match locator {
                    Some(loc) => Some(loc),
                    None => recover_row_name(cell, &mut context, &mut ask)?
                        .filter(|loc| !whole_description(loc))
                        .or_else(|| binding_rule(&mut context)),
                }
            };
            let Some(locator) = locator else { continue };
            context["proposed_name"] = serde_json::json!(locator.name);
            let mut confirmation = ask(CONFIRM_CAPTION_ROW, &context.to_string())?;
            if matches!(confirmation, Authority::Other)
                && let Some(entry) = &fragment
                && let Some(witness) =
                    independent_frame_line(analysis.source, entry.frame, &table.source_span)
            {
                let question = serde_json::json!({
                    "table_span":table.source_span, "selected_row_span":row.source.span,
                    "printed_caption":caption, "original_peer_headings":peer_headers,
                    "original_merged_headings":headers, "candidate":entry,
                    "separate_example_line":witness, "grammar":context.get("proposed_binding_evidence")
                        .and_then(|binding| binding.get("candidate_shared_rule")),
                });
                confirmation = ask(FRAGMENT_OWNERSHIP, &question.to_string())?;
            }
            let exact = cell.source.quote.trim() == locator.name
                && matches!(locator.name.as_bytes(), [letter] if letter.is_ascii_alphabetic());
            if matches!(&confirmation, Authority::OperativeRow {name} if name == &locator.name) {
                if exact {
                    confirmed = Some(*row);
                }
                let mut declaration = table_declaration(row, locator);
                declaration.operative_row_review = true;
                admitted.push(declaration);
            } else if matches!(confirmation, Authority::Other)
                && exact
                && !joined
                && !reserved_control(row, offer.column)
            {
                disputed.push((*row, locator));
            }
        }
        let Some(peer) = confirmed else { continue };
        let Some(control) = rows.iter().find(|r| reserved_control(r, offer.column)) else {
            continue;
        };
        let Some(caption) = caption else { continue };
        let mut rules = analysis.source[..table.source_span.start]
            .lines()
            .filter(|line| {
                line.len() <= 1600
                    && single_letter_selector_role(line)
                        .is_some_and(|role| section_names_selector_role(caption, role))
            });
        let Some(rule) = rules.next().filter(|_| rules.next().is_none()) else {
            continue;
        };
        for (row, locator) in disputed.into_iter().take(ROWS_PER_REVIEW) {
            if compare_caption_allocation(
                analysis.source,
                [row, peer, control],
                caption,
                rule,
                offer.column,
                &table.source_span,
                &mut ask,
            )? {
                // A grouped row assessment admits the declaration for ordinary
                // independent operative and wire review, with the original cell offset.
                admitted.push(table_declaration(row, locator));
            }
        }
    }
    Ok(())
}

pub(super) fn has_caption_recovery(
    tables: &[LogicalTable<'_>],
    analysis: &DocumentAnalysis<'_>,
    progress: &DiscoveryProgress,
) -> bool {
    !caption_recovery_tables(tables, analysis, progress).is_empty()
}

fn scan<E>(
    registry: &EntityRegistry,
    tables: &[LogicalTable<'_>],
    analysis: &DocumentAnalysis<'_>,
    (limit, rows_per_review, priority): (usize, usize, &BTreeSet<usize>),
    admitted: &mut Vec<TableDeclaration>,
    mut ask: impl FnMut(&str, &str) -> Result<Authority, E>,
) -> Result<bool, E> {
    let repeated_rows = repeated_leading_rows(tables, analysis);
    let seeds: BTreeSet<_> = registry
        .declarations
        .iter()
        .filter_map(|(&id, alternatives)| {
            (!registry.conflicting_declarations.contains(&id)
                && !alternatives.is_empty()
                && alternatives.iter().all(|d| message_category(&d.category)))
            .then_some(id)
        })
        .collect();
    let reviewed_seeds: BTreeSet<_> = seeds
        .iter()
        .copied()
        .filter(|id| {
            registry.declarations[id]
                .iter()
                .any(|d| d.origin.is_reviewed_catalogue())
        })
        .collect();
    let mut evaluated = 0;
    let mut admitted_layouts = BTreeMap::<HeaderLayout, BTreeSet<usize>>::new();
    let mut admitted_captions = BTreeMap::<_, BTreeSet<usize>>::new();
    let explicit_headers: BTreeSet<_> = tables
        .iter()
        .flat_map(header_rows)
        .filter_map(|row| header_layout(&[row]))
        .flatten()
        .collect();
    let unique =
        |columns: &BTreeSet<usize>| columns.first().copied().filter(|_| columns.len() == 1);
    let mut numeric_layouts_by_label = NumericLayouts::new();
    let (mut seeded, mut unseeded): (Vec<_>, Vec<_>) = tables
        .iter()
        .map(|table| {
            let columns: Vec<_> = body_rows(table)
                .flat_map(|r| &r.cells)
                .filter(|cell| !cell.header && cell.colspan == 1)
                .filter_map(|cell| {
                    leading_cell_location(cell)
                        .filter(|id| seeds.contains(id))
                        .map(|_| cell.grid_column)
                })
                .collect();
            let first = columns
                .first()
                .copied()
                .filter(|first| columns.iter().all(|column| column == first));
            (table, first, columns.len())
        })
        .partition(|(_, column, _)| column.is_some());
    seeded.sort_by_key(|(table, _, count)| {
        (
            !priority.contains(&table.source_span.start),
            std::cmp::Reverse(*count),
            table.source_span.start,
        )
    });
    let mut seeded = VecDeque::from(seeded);
    unseeded.sort_by_key(|(table, _, _)| {
        (
            !priority.contains(&table.source_span.start),
            table.source_span.start,
        )
    });
    let mut unseeded = VecDeque::from(unseeded);
    let mut accepted = VecDeque::new();
    let mut reviewed_details = BTreeSet::new();
    let pending_table = loop {
        let matching = unseeded.iter().position(|(table, _, _)| {
            if caption_key(analysis, table)
                .is_some_and(|(key, _)| admitted_captions.contains_key(&key))
            {
                return true;
            }
            retrieval_layout(table, &header_rows(table)).is_some_and(|layout| {
                admitted_layouts
                    .get(&layout)
                    .is_some_and(|columns| columns.len() == 1)
            })
        });
        if matching.is_none()
            && !numeric_layouts_by_label.is_empty()
            && let Some((table, (row, cell, numeric_row))) = tables.iter().find_map(|table| {
                if reviewed_details.contains(&table.source_span.start) {
                    return None;
                }
                let candidates = detail_candidates(table, &numeric_layouts_by_label);
                let [candidate] = candidates.as_slice() else {
                    return None;
                };
                let locator = name(candidate.1)?;
                (!seeds.contains(&DeclarationId(locator.offset))
                    && !registry
                        .conflicting_declarations
                        .contains(&DeclarationId(locator.offset)))
                .then_some((table, *candidate))
            })
        {
            if evaluated == limit {
                break true;
            }
            evaluated += 1;
            reviewed_details.insert(table.source_span.start);
            let (headings, introduction) = table_context(table, analysis);
            let context = serde_json::json!({
                "table_span": table.source_span,
                "selected_row_span": row.source.span,
                "headings": headings, "table_introduction": introduction,
                "identifier": cell.source.quote, "name_row": evidence_row(row),
                "number_row": evidence_row(numeric_row),
                "body": body_rows(table).take(12).map(evidence_row).collect::<Vec<_>>(),
            });
            if matches!(
                ask(DETAIL_AUTHORITY, &context.to_string())?,
                Authority::Declaration
            ) && let Some(name) = name(cell)
            {
                admitted.push(table_declaration(row, name));
            }
            continue;
        }
        let next = matching
            .and_then(|index| unseeded.remove(index))
            .or_else(|| {
                unseeded
                    .front()
                    .is_some_and(|(table, _, _)| priority.contains(&table.source_span.start))
                    .then(|| unseeded.pop_front())
                    .flatten()
            })
            .or_else(|| seeded.pop_front())
            .or_else(|| unseeded.pop_front());
        let Some((table, seeded_column, _)) = next else {
            break false;
        };
        let header_rows = header_rows(table);
        let layout = retrieval_layout(table, &header_rows);
        let explicit_layout = header_layout(&header_rows);
        let caption = caption_key(analysis, table);
        let matching_layout = layout
            .as_ref()
            .and_then(|signature| admitted_layouts.get(signature))
            .and_then(unique);
        let matching_caption = caption
            .and_then(|(key, _)| admitted_captions.get(&key))
            .and_then(unique);
        let continued_column = caption
            .filter(|(_, continued)| *continued)
            .and(matching_caption)
            .filter(|column| seeded_column.is_none_or(|seed| seed == *column));
        let inherited = matching_layout
            .or(matching_caption)
            .filter(|column| *column < table.grid_width)
            .filter(|column| seeded_column.is_none_or(|seed| seed == *column));
        let proposed_column = seeded_column.or(inherited);
        let rows: Vec<_> = body_rows(table)
            .filter(|r| r.cells.len() <= 20)
            .filter(|row| {
                !header_rows
                    .iter()
                    .any(|header| header.grid_row == row.grid_row)
            })
            .filter(|row| {
                header_layout(&[*row]).is_none_or(|row_layout| {
                    !explicit_headers.contains(&row_layout[0])
                        && explicit_layout
                            .as_ref()
                            .is_none_or(|headers| !headers.contains(&row_layout[0]))
                })
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        if evaluated == limit {
            break true;
        }
        evaluated += 1;
        let (headings, introduction) = table_context(table, analysis);
        let (local_heading, ancestor_headings) = headings
            .split_last()
            .map_or((None, &[][..]), |(local, ancestors)| {
                (Some(*local), ancestors)
            });
        let headers: Vec<_> = header_rows.iter().map(|row| evidence_row(row)).collect();
        let sample: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(index, _)| *index < 3 || index + 3 >= rows.len())
            .map(|(_, row)| evidence_row(row))
            .collect();
        let bound_seeds: Vec<_> = rows
            .iter()
            .filter(|row| {
                row.cells.iter().any(|cell| {
                    cell.grid_column == seeded_column.unwrap_or(usize::MAX)
                        && leading_cell_location(cell).is_some_and(|id| seeds.contains(&id))
                })
            })
            .take(3)
            .map(|row| evidence_row(row))
            .collect();
        let context = serde_json::json!({
            "table_span": table.source_span,
            "local_heading":local_heading,"ancestor_headings":ancestor_headings,"table_introduction":introduction,
            "header_rows":headers,"identifier_grid_column":proposed_column,"body_sample":sample,"already_declared_name_rows":bound_seeds,
        });
        let first = if continued_column.is_some() && rows_per_review > 1 {
            Authority::Other
        } else {
            ask(TABLE_AUTHORITY, &context.to_string())?
        };
        let proposed = match first {
            Authority::Catalogue { identifier_column }
                if identifier_column < table.grid_width
                    && proposed_column.is_none_or(|expected| expected == identifier_column) =>
            {
                Some(identifier_column)
            }
            _ => None,
        };
        let confirmed = if rows_per_review > 1 {
            if let Some(column) = proposed {
                let verification = serde_json::json!({
                    "table_span": table.source_span,
                    "source": context, "proposed_identifier_grid_column": column,
                });
                matches!(
                    ask(TABLE_CONFIRMATION, &verification.to_string())?,
                    Authority::Catalogue { identifier_column } if identifier_column == column
                )
                .then_some(column)
            } else {
                None
            }
        } else {
            proposed
        };
        let Some(column) =
            confirmed.or_else(|| (rows_per_review > 1).then_some(inherited).flatten())
        else {
            continue;
        };
        if confirmed.is_some() {
            println!(
                "## [CHUNKED] CATALOGUE TABLE AUTHORITY: bytes {}..{} column {column}",
                table.source_span.start, table.source_span.end
            );
            if let Some(layout) = layout {
                admitted_layouts.entry(layout).or_default().insert(column);
            }
            if let Some((key, _)) = caption {
                admitted_captions.entry(key).or_default().insert(column);
            }
            numeric_layouts(&header_rows, &rows, column, &mut numeric_layouts_by_label);
        } else {
            println!(
                "## [CHUNKED] CATALOGUE ROW AUTHORITY RETRIEVAL: bytes {}..{} column {column}",
                table.source_span.start, table.source_span.end
            );
        }
        let pending: Vec<_> = rows
            .into_iter()
            .filter_map(|row| {
                let cell = row
                    .cells
                    .iter()
                    .find(|c| c.grid_column == column && c.colspan == 1 && !c.header)?;
                let id = leading_cell_location(cell)?;
                // An exact cell can be reclassified by independent catalogue
                // review even when the only previous classification was non-message.
                let weak_spanning_seed = cell.rowspan > 1 && !reviewed_seeds.contains(&id);
                if (seeds.contains(&id)
                    && !weak_spanning_seed
                    && !repeated_rows.contains_key(&row.source.span.start))
                    || registry.conflicting_declarations.contains(&id)
                {
                    return None;
                }
                (confirmed.is_some() || plausible_fallback(row, cell)).then_some((row, cell))
            })
            .collect();
        let mut review = TableReview {
            table,
            local_heading,
            introduction,
            headers,
            sample,
            column,
            pending: pending.into(),
            fallback: VecDeque::new(),
            inherited_column: confirmed.is_none(),
            repeated_rows: &repeated_rows,
        };
        review.review(
            if review.inherited_column {
                1
            } else {
                rows_per_review
            },
            &mut ask,
            admitted,
        )?;
        if !review.pending.is_empty() || !review.fallback.is_empty() {
            accepted.push_back(review);
        }
    };
    // Each admitted table gets a row review before any existing table
    // consumes the rest of the bounded call budget.
    let mut followups = VecDeque::new();
    while let Some(mut review) = accepted.pop_front() {
        review.review(
            if review.inherited_column {
                1
            } else {
                rows_per_review
            },
            &mut ask,
            admitted,
        )?;
        if !review.pending.is_empty() {
            accepted.push_back(review);
        } else if !review.fallback.is_empty() {
            review.pending = std::mem::take(&mut review.fallback);
            followups.push_back(review);
        }
    }
    while let Some(mut review) = followups.pop_front() {
        review.review(1, &mut ask, admitted)?;
        if !review.pending.is_empty() {
            followups.push_back(review);
        }
    }
    Ok(pending_table)
}

fn repeated_leading_rows(
    tables: &[LogicalTable<'_>],
    analysis: &DocumentAnalysis<'_>,
) -> BTreeMap<usize, Vec<serde_json::Value>> {
    let mut by_signature = BTreeMap::<_, Vec<_>>::new();
    for table in tables {
        for row in body_rows(table).filter(|row| row.grid_row == 0 && row.cells.len() > 1) {
            let signature: Vec<_> = row
                .cells
                .iter()
                .map(|cell| (cell.grid_column, cell.source.quote.trim()))
                .collect();
            by_signature
                .entry(signature)
                .or_default()
                .push((table, row));
        }
    }
    let mut repeated = BTreeMap::new();
    for occurrences in by_signature
        .into_values()
        .filter(|occurrences| occurrences.len() > 1)
    {
        for (_, row) in &occurrences {
            let peers = occurrences
                .iter()
                .filter(|(_, other)| other.source.span != row.source.span)
                .take(4)
                .map(|(table, other)| {
                    let (headings, introduction) = table_context(table, analysis);
                    serde_json::json!({
                        "row_span": other.source.span,
                        "headings": headings,
                        "table_introduction": introduction,
                    })
                })
                .collect();
            repeated.insert(row.source.span.start, peers);
        }
    }
    repeated
}

fn table_context<'doc>(
    table: &LogicalTable<'doc>,
    analysis: &DocumentAnalysis<'doc>,
) -> (Vec<&'doc str>, &'doc str) {
    let path = analysis.heading_path_at(table.source_span.start);
    let section_content_start = path
        .last()
        .map_or(0, |&index| analysis.headings[index].span.end);
    let headings = path
        .into_iter()
        .filter_map(|index| {
            let span = analysis.headings[index].span;
            analysis.source.get(span.start..span.end)
        })
        .collect();
    let before = analysis
        .tables
        .partition_point(|item| analysis.table(item).span.end <= table.source_span.start);
    let previous_end = before
        .checked_sub(1)
        .map_or(0, |index| analysis.table(&analysis.tables[index]).span.end);
    let first_row = table.rows.first().and_then(|row| row.source_rows.first());
    // An HTML caption is inside the table span, before any grid row.
    // Keep that original prefix when bounded, without copying data rows.
    let end = first_row
        .and_then(|row| {
            let prefix = analysis
                .source
                .get(table.source_span.start..row.source.span.start)?;
            (prefix.len() <= 1000 && prefix.to_ascii_lowercase().contains("<caption"))
                .then_some(row.source.span.start)
        })
        .unwrap_or(table.source_span.start);
    let start = analysis.source.ceil_char_boundary(
        table
            .source_span
            .start
            .saturating_sub(1000)
            .max(section_content_start)
            .max(previous_end),
    );
    (headings, &analysis.source[start..end])
}

#[cfg(test)]
#[path = "../../../tests/workflows/message_discovery_test.rs"]
mod tests;
