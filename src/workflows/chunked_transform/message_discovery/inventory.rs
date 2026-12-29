// SPDX-License-Identifier: Apache-2.0
//! Source occurrences and hypotheses. This view has no declaration or payload authority.

use super::super::semantic_ir::message_payload_cardinality::{Bound, count_cell};
use super::*;
use crate::workflows::chunked_transform::logical_rows::SourceFragment;
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(in super::super) enum Role {
    DeclarationCandidate,
    SupplementalReference,
    Example,
    Historical,
    Reserved,
    Uncertain,
}

#[derive(Serialize)]
pub(in super::super) struct PrintedBound {
    pub(in super::super) bound: Bound,
    heading: Range<usize>,
    pub(in super::super) cell: Range<usize>,
}

#[derive(Clone, Serialize)]
struct FieldDescriptionName {
    name: Range<usize>,
    field_description: Range<usize>,
}

/// A field description can explicitly name a different command from the
/// selector cell. Preserve both spellings and the enclosing cell for review.
fn field_description_name(cell: &SourceFragment<'_>) -> Option<FieldDescriptionName> {
    let (name, predicate, offset) = if let Some(quoted) = quoted_message_introduction(cell.quote) {
        quoted
    } else {
        let line = cell.quote.trim_start();
        let tail = line
            .strip_prefix("The ")
            .or_else(|| line.strip_prefix("the "))?
            .trim_start();
        let (name, rest) = tail.split_once(char::is_whitespace)?;
        let (role, predicate) = rest.trim_start().split_once(char::is_whitespace)?;
        if !["message", "command", "request", "response", "event"].contains(&role)
            || name
                .chars()
                .any(|c| matches!(c, '\'' | '"' | '`' | '‘' | '’' | '“' | '”'))
        {
            return None;
        }
        (name, predicate, cell.quote.len() - tail.len())
    };
    let mut words = predicate.split_whitespace();
    if !["parameter", "field", "operand"].contains(&words.next()?)
        || !["is", "must", "shall"].contains(&words.next()?)
    {
        return None;
    }
    let at = cell.span.start + offset;
    Some(FieldDescriptionName {
        name: at..at + name.len(),
        field_description: cell.span.clone(),
    })
}

#[derive(Serialize)]
pub(in super::super) struct Section {
    pub(in super::super) heading: Range<usize>,
    pub(in super::super) parent_headings: Vec<Range<usize>>,
    pub(in super::super) local_content: Range<usize>,
    pub(in super::super) possible_roles: Vec<&'static str>,
}

#[derive(Serialize)]
pub(in super::super) struct Occurrence<'a> {
    pub(in super::super) token: &'a str,
    pub(in super::super) span: Range<usize>,
    pub(in super::super) role: Role,
    pub(in super::super) region: Range<usize>,
    pub(in super::super) table: Option<Range<usize>>,
    pub(in super::super) heading_path: Vec<Range<usize>>,
    header: Option<Range<usize>>,
    caption: Option<Range<usize>>,
    corroboration: Option<Range<usize>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(in super::super) ambiguously_scoped_examples: Vec<Range<usize>>,
    explicit_definition_header: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    other_spelling_in_owned_field_description: Vec<FieldDescriptionName>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    caption_origin: Vec<Range<usize>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    example_heading: Option<Range<usize>>,
    continuation: Vec<Range<usize>>,
    direction_context: Option<Range<usize>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(in super::super) printed_bounds: Vec<PrintedBound>,
}

#[derive(Serialize)]
pub(in super::super) struct Inventory<'a> {
    pub(in super::super) sections: Vec<Section>,
    pub(in super::super) occurrences: Vec<Occurrence<'a>>,
    pub(in super::super) unresolved_tables: Vec<Range<usize>>,
}

fn terms(text: &str, needles: &[&str]) -> bool {
    text.split(|c: char| !c.is_alphabetic())
        .any(|w| needles.iter().any(|needle| w.eq_ignore_ascii_case(needle)))
}

fn path(analysis: &DocumentAnalysis<'_>, at: usize) -> Vec<Range<usize>> {
    analysis
        .heading_path_at(at)
        .into_iter()
        .map(|n| {
            let span = analysis.headings[n].span;
            span.start..span.end
        })
        .collect()
}

fn heading_example(source: &str, headings: &[Range<usize>]) -> bool {
    headings.iter().any(|span| {
        terms(
            &source[span.clone()],
            &["example", "examples", "sample", "samples"],
        )
    })
}

fn first_field(line: &str) -> Option<&str> {
    let line = line.trim();
    if line.starts_with(['#', '|', '<']) || line.starts_with("```") {
        return None;
    }
    let token = line.split_whitespace().next()?;
    (token.len() <= 128).then_some(token)
}

fn caption_span(source: &str, start: usize) -> Option<Range<usize>> {
    let caption = super::super::source_tree::preceding_source_line(source, start)?;
    let at = source[..start].rfind(caption)?;
    Some(at..at + caption.len())
}

pub(in super::super) fn quoted_message_introduction(text: &str) -> Option<(&str, &str, usize)> {
    let line = text.trim();
    let line = line
        .strip_prefix("The ")
        .or_else(|| line.strip_prefix("the "))
        .unwrap_or(line);
    let opening = line.chars().next()?;
    let closing = match opening {
        '"' | '\'' | '`' => opening,
        '“' => '”',
        '‘' => '’',
        _ => return None,
    };
    let after_open = &line[opening.len_utf8()..];
    let (name, tail) = after_open.split_once(closing)?;
    let name_offset = text.trim_end().len() - after_open.len();
    if name.is_empty() || name.len() > 96 || name.chars().any(char::is_control) {
        return None;
    }
    let (role, qualifier) = tail.trim_start().split_once(char::is_whitespace)?;
    [
        "message",
        "command",
        "event",
        "request",
        "response",
        "instruction",
    ]
    .iter()
    .any(|r| role.eq_ignore_ascii_case(r))
    .then_some((name, qualifier.trim(), name_offset))
}

/// Section roles are retrieval hints. A heading and the immediately following
/// body delimit a local region even when Markdown flattened the hierarchy.
fn sections(analysis: &DocumentAnalysis<'_>) -> Vec<Section> {
    analysis
        .headings
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let heading = item.span.start..item.span.end;
            let text = &analysis.source[heading.clone()];
            let roles: &[(&str, &[&str])] = &[
                ("purpose", &["purpose", "scope", "overview", "introduction"]),
                (
                    "participants_or_direction",
                    &[
                        "participant",
                        "participants",
                        "sender",
                        "receiver",
                        "recipient",
                        "from",
                    ],
                ),
                (
                    "definitions",
                    &["definition", "definitions", "terminology", "glossary"],
                ),
                (
                    "shared_syntax",
                    &["syntax", "grammar", "framing", "encoding", "delimiters"],
                ),
                (
                    "shared_requirements",
                    &[
                        "requirements",
                        "rules",
                        "constraints",
                        "compatibility",
                        "tolerance",
                    ],
                ),
                ("examples", &["sample", "samples", "example", "examples"]),
                ("extensions", &["extension", "extensions", "vendor"]),
                ("history", &["history", "revisions", "changelog"]),
            ];
            let mut possible_roles: Vec<_> = roles
                .iter()
                .filter(|(_, words)| terms(text, words))
                .map(|(role, _)| *role)
                .collect();
            if possible_roles.is_empty() {
                possible_roles.push("uncertain");
            }
            let mut parent_headings = path(analysis, heading.start);
            parent_headings.retain(|span| span != &heading);
            Section {
                local_content: heading.end
                    ..analysis
                        .headings
                        .get(index + 1)
                        .map_or(analysis.source.len(), |next| next.span.start),
                heading,
                parent_headings,
                possible_roles,
            }
        })
        .collect()
}

impl<'a> Inventory<'a> {
    pub(in super::super) fn build(
        analysis: &DocumentAnalysis<'a>,
        tables: &[LogicalTable<'a>],
    ) -> Self {
        let source = analysis.source;
        let mut plan = Self {
            sections: sections(analysis),
            occurrences: Vec::new(),
            unresolved_tables: Vec::new(),
        };
        let mut frames = BTreeMap::<&str, Vec<Range<usize>>>::new();
        let mut at = 0;
        for line in source.split_inclusive('\n') {
            let start = at;
            at += line.len();
            let text = line.trim();
            if text.is_empty() || analysis.source_row_at(start).is_some() {
                continue;
            }
            let headings = path(analysis, start);
            let fenced = analysis
                .fences
                .iter()
                .any(|s| s.start <= start && start < s.end);
            let illustrated = fenced || heading_example(source, &headings);
            let mention = quoted_message_introduction(line);
            let (token, offset, role) = if let Some((token, tail, offset)) = mention {
                let clause = tail
                    .split_terminator(['.', ';', '!', '?'])
                    .next()
                    .unwrap_or(tail);
                let predicate = clause.split_whitespace().next().unwrap_or("");
                let role = if illustrated {
                    Role::Example
                } else if terms(
                    clause,
                    &["explanation", "explained", "used", "described", "conveys"],
                ) {
                    Role::SupplementalReference
                } else if terms(predicate, &["declares", "defines", "shall", "must"]) {
                    Role::DeclarationCandidate
                } else {
                    Role::Uncertain
                };
                (token, offset, role)
            } else if fenced && let Some(token) = first_field(line) {
                let offset = line.find(token).unwrap();
                frames.entry(token).or_default().push(start..at);
                (token, offset, Role::Example)
            } else {
                continue;
            };
            plan.occurrences.push(Occurrence {
                token,
                span: start + offset..start + offset + token.len(),
                role,
                region: start..at,
                table: None,
                heading_path: headings,
                header: None,
                caption: None,
                corroboration: None,
                ambiguously_scoped_examples: Vec::new(),
                explicit_definition_header: false,
                other_spelling_in_owned_field_description: Vec::new(),
                caption_origin: Vec::new(),
                example_heading: None,
                continuation: Vec::new(),
                direction_context: None,
                printed_bounds: Vec::new(),
            });
        }
        for table in tables {
            plan.inspect_table(analysis, table, tables, &frames);
        }
        // A shared spelling in distinct catalogues cannot select which definition
        // an unscoped example describes. Keep the occurrences for review.
        let mut definitions = BTreeMap::<_, Vec<usize>>::new();
        for (index, item) in plan.occurrences.iter().enumerate() {
            if item.role == Role::DeclarationCandidate {
                definitions.entry(item.token).or_default().push(index);
            }
        }
        for (token, indices) in definitions.iter().filter(|(_, group)| group.len() > 1) {
            for &index in indices {
                plan.occurrences[index].corroboration = None;
            }
            for frame in frames.get(token).into_iter().flatten() {
                let frame_path = path(analysis, frame.start);
                let owners = indices
                    .iter()
                    .copied()
                    .filter(|&index| {
                        let headings = &plan.occurrences[index].heading_path;
                        !headings.is_empty() && frame_path.starts_with(headings)
                    })
                    .collect::<Vec<_>>();
                if let [index] = owners.as_slice() {
                    plan.occurrences[*index]
                        .corroboration
                        .get_or_insert_with(|| frame.clone());
                } else {
                    for index in owners {
                        plan.occurrences[index]
                            .ambiguously_scoped_examples
                            .push(frame.clone());
                    }
                }
            }
        }
        for item in &mut plan.occurrences {
            item.example_heading = item
                .corroboration
                .as_ref()
                .and_then(|span| path(analysis, span.start).pop());
        }
        plan.occurrences.sort_by_key(|item| item.span.start);
        plan
    }

    fn inspect_table(
        &mut self,
        analysis: &DocumentAnalysis<'a>,
        table: &LogicalTable<'a>,
        tables: &[LogicalTable<'a>],
        frames: &BTreeMap<&str, Vec<Range<usize>>>,
    ) {
        let source = analysis.source;
        let mut rows = table
            .rows
            .iter()
            .flat_map(|r| r.source_rows.iter().map(move |row| (r.status, row)));
        let Some((_, first)) = rows.next() else {
            return;
        };
        let headings = path(analysis, table.source_span.start);
        let caption = caption_span(source, table.source_span.start);
        let caption_origin =
            super::super::message_fragments::caption_origin(source, table.source_span.start)
                .map(|[heading, caption]| {
                    let header = tables
                        .iter()
                        .find(|t| {
                            t.source_span.start >= caption.span.end
                                && source[caption.span.end..t.source_span.start]
                                    .trim()
                                    .is_empty()
                        })
                        .and_then(|t| t.rows.first()?.source_rows.first())
                        .map(|r| r.source.span.clone());
                    [Some(heading.span), Some(caption.span), header]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
        let context = caption
            .iter()
            .chain(headings.last())
            .map(|r| &source[r.clone()])
            .collect::<Vec<_>>();
        let direction_context = caption
            .iter()
            .chain(headings.iter().rev())
            .find(|r| {
                let text = &source[(*r).clone()];
                terms(
                    text,
                    &["sender", "recipient", "receiver", "outbound", "inbound"],
                ) || text.contains(" -> ")
                    || terms(text, &["from"]) && terms(text, &["to"])
            })
            .cloned();
        let illustrative = heading_example(source, &headings);
        // Flattened Markdown may leave a history heading above every later
        // section. Limit its force to the local section or its own caption.
        let historical = context
            .iter()
            .any(|s| terms(s, &["history", "revisions", "changelog"]));
        let class_words = [
            "message",
            "messages",
            "command",
            "commands",
            "request",
            "requests",
            "response",
            "responses",
            "event",
            "events",
            "notice",
            "notices",
            "instruction",
            "instructions",
        ];
        let class_context = context.iter().any(|s| terms(s, &class_words));
        // Two distinct frame selectors in the same column can locate an unlabelled
        // catalogue. Neither example conveys authority over a row.
        let mut matched = BTreeMap::<usize, BTreeSet<&str>>::new();
        for row in table.rows.iter().flat_map(|g| &g.source_rows) {
            for cell in &row.cells {
                let literal = cell.source.quote.trim();
                if cell.colspan == 1 && frames.contains_key(literal) {
                    matched.entry(cell.grid_column).or_default().insert(literal);
                }
            }
        }
        let columns = first
            .cells
            .iter()
            .filter(|c| {
                let label = c.source.quote;
                !terms(
                    label,
                    &[
                        "parameter",
                        "parameters",
                        "field",
                        "fields",
                        "data",
                        "count",
                        "number",
                    ],
                ) && (terms(label, &class_words)
                    || class_context
                        && terms(
                            label,
                            &[
                                "type",
                                "identifier",
                                "id",
                                "key",
                                "opcode",
                                "name",
                                "selector",
                                "symbol",
                                "token",
                            ],
                        )
                    || matched
                        .get(&c.grid_column)
                        .is_some_and(|tokens| tokens.len() >= 2))
            })
            .collect::<Vec<_>>();
        let [column] = columns.as_slice() else {
            self.unresolved_tables.push(table.source_span.clone());
            return;
        };
        let combined = terms(column.source.quote, &["description", "meaning"]);
        let explicit_definition_header = terms(column.source.quote, &class_words)
            && context.iter().any(|text| {
                terms(
                    text,
                    &[
                        "definitions",
                        "declarations",
                        "catalogue",
                        "catalog",
                        "allocations",
                    ],
                )
            });
        let field_descriptions = table
            .rows
            .iter()
            .flat_map(|group| &group.source_rows)
            .flat_map(|row| &row.cells)
            .filter(|cell| !cell.header && cell.grid_column != column.grid_column)
            .filter_map(|cell| field_description_name(&cell.source))
            .collect::<Vec<_>>();
        let header_words: Vec<_> = first.cells.iter().map(|c| c.source.quote.trim()).collect();
        // Keep the first row when an external frame identifies its cell as data.
        let first_is_data = frames.contains_key(column.source.quote.trim()) && !column.header;
        let data = first_is_data
            .then_some((RowStatus::PhysicalRow, first))
            .into_iter()
            .chain(rows);
        for (status, row) in data {
            if matches!(
                status,
                RowStatus::Header | RowStatus::Separator | RowStatus::RepeatedHeaderCandidate
            ) || row
                .cells
                .iter()
                .map(|c| c.source.quote.trim())
                .eq(header_words.iter().copied())
                && !std::ptr::eq(row, first)
            {
                continue;
            }
            let Some(cell) = row
                .cells
                .iter()
                .find(|c| !c.header && c.grid_column == column.grid_column && c.colspan == 1)
            else {
                continue;
            };
            let literal = cell.source.quote.trim();
            let token = if combined {
                literal.split_whitespace().next().unwrap_or("")
            } else {
                literal
            };
            if token.is_empty() || token.len() > 128 || token.chars().any(char::is_control) {
                continue;
            }
            let corroboration = frames.get(token).and_then(|v| v.first()).cloned();
            let role = if historical {
                Role::Historical
            } else if illustrative {
                Role::Example
            } else if row.cells.iter().any(|c| {
                ["reserved", "unassigned"]
                    .iter()
                    .any(|w| c.source.quote.trim().eq_ignore_ascii_case(w))
            }) {
                Role::Reserved
            } else if (combined
                && (corroboration.is_none()
                    || !row.cells.iter().any(|c| {
                        c.grid_column != column.grid_column
                            && c.source
                                .quote
                                .split_whitespace()
                                .next()
                                .is_some_and(|word| word.parse::<usize>().is_ok())
                    })))
                || !row.cells.iter().any(|c| {
                    c.grid_column != column.grid_column && !c.source.quote.trim().is_empty()
                })
            {
                Role::Uncertain
            } else {
                Role::DeclarationCandidate
            };
            let offset = cell.source.span.start + cell.source.quote.len()
                - cell.source.quote.trim_start().len();
            let continuation: Vec<Range<usize>> = if combined && role == Role::DeclarationCandidate
            {
                use super::super::message_fragments::{Cell, joined_entry};
                let remaining = table
                    .rows
                    .iter()
                    .flat_map(|group| &group.source_rows)
                    .skip_while(|r| r.grid_row < row.grid_row)
                    .map_while(|r| {
                        let [a, b] = r.cells.as_slice() else {
                            return None;
                        };
                        (column.grid_column == a.grid_column
                            && a.colspan == 1
                            && b.colspan == 1
                            && !a.header
                            && !b.header)
                            .then(|| {
                                [a, b].map(|c| Cell {
                                    span: c.source.span.clone(),
                                    quote: c.source.quote,
                                })
                            })
                    });
                joined_entry(remaining)
                    .filter(|entry| entry.selector == token)
                    .into_iter()
                    .flat_map(|entry| {
                        entry
                            .cells
                            .into_iter()
                            .map(|c| c.span)
                            .filter(|s| s.start >= row.source.span.end)
                    })
                    .collect()
            } else {
                table
                    .rows
                    .iter()
                    .find(|g| {
                        g.status == RowStatus::ExplicitRowspan
                            && g.source_rows
                                .first()
                                .is_some_and(|r| r.grid_row == row.grid_row)
                            && cell.rowspan > 1
                    })
                    .into_iter()
                    .flat_map(|g| {
                        g.source_rows
                            .iter()
                            .skip(1)
                            .take(cell.rowspan - 1)
                            .map(|r| r.source.span.clone())
                    })
                    .collect()
            };
            let other_spelling_in_owned_field_description = field_descriptions
                .iter()
                .filter(|description| {
                    role == Role::DeclarationCandidate
                        && &source[description.name.clone()] != token
                        && std::iter::once(&row.source.span)
                            .chain(&continuation)
                            .any(|span| {
                                span.start <= description.field_description.start
                                    && description.field_description.end <= span.end
                            })
                })
                .cloned()
                .collect();
            let printed_bounds = if first_is_data || role != Role::DeclarationCandidate {
                Vec::new()
            } else {
                first
                    .cells
                    .iter()
                    .filter(|h| {
                        h.colspan == 1
                            && terms(
                                h.source.quote,
                                &["field", "parameter", "parameters", "fields"],
                            )
                    })
                    .filter_map(|h| {
                        let c = row.cells.iter().find(|c| {
                            c.grid_column == h.grid_column && !c.header && c.colspan == 1
                        })?;
                        Some(PrintedBound {
                            bound: count_cell(h.source.quote, c.source.quote)?,
                            heading: h.source.span.clone(),
                            cell: c.source.span.clone(),
                        })
                    })
                    .collect()
            };
            self.occurrences.push(Occurrence {
                printed_bounds,
                token,
                span: offset..offset + token.len(),
                role,
                region: row.source.span.clone(),
                table: Some(table.source_span.clone()),
                header: (!first_is_data).then(|| first.source.span.clone()),
                caption: caption.clone(),
                heading_path: headings.clone(),
                corroboration,
                ambiguously_scoped_examples: Vec::new(),
                direction_context: direction_context.clone(),
                explicit_definition_header,
                other_spelling_in_owned_field_description,
                caption_origin: caption_origin.clone(),
                example_heading: None,
                continuation,
            });
        }
    }
}

impl Occurrence<'_> {
    pub(in super::super) fn actionable(&self) -> bool {
        self.role == Role::DeclarationCandidate
            && self.table.is_some()
            && (self.corroboration.is_some() || self.explicit_definition_header)
    }

    pub(super) fn misplaced_authority_witness(
        &self,
        analysis: &DocumentAnalysis<'_>,
        review: &super::super::semantic_ir::message_identifier::IdentifierReview,
    ) -> Option<serde_json::Value> {
        use super::super::semantic_ir::message_identifier::{
            IdentifierAssessment, IdentifierIssue, SourceRole,
        };
        let IdentifierAssessment::Unresolved {
            issue:
                IdentifierIssue::SourceAuthority {
                    role,
                    evidence: Some(evidence),
                },
        } = &review.assessment
        else {
            return None;
        };
        // An independently bounded continuation and its original caption
        // supply context absent from the adverse assessment of the other cell.
        if *role == SourceRole::Unclear
            || self.caption_origin.is_empty()
            || self.continuation.is_empty()
            || self.corroboration.is_none()
        {
            return None;
        }
        let (_, row) = analysis.source_row_at(self.span.start)?;
        if row.span.start != self.region.start || row.span.end != self.region.end {
            return None;
        }
        let cell = row.cells.iter().find(|cell| {
            !(cell.span.start <= self.span.start && self.span.start < cell.span.end)
                && *evidence == format!("evidence:{}:{}", cell.span.start, cell.span.end)
        })?;
        Some(
            serde_json::json!({"role":role,"cell":{"start":cell.span.start,"end":cell.span.end,"quote":cell.text}}),
        )
    }

    pub(in super::super) fn context(&self, source: &str) -> Option<String> {
        self.review_context(source, None)
    }

    pub(super) fn review_context(
        &self,
        source: &str,
        adverse: Option<serde_json::Value>,
    ) -> Option<String> {
        let witness = |span: &Range<usize>| SourceFragment {
            span: span.clone(),
            quote: &source[span.clone()],
        };
        let mut ctx = serde_json::json!({"table_span":self.table, "selected_row_span":self.region, "proposed_name":self.token,
            "original_identifier":witness(&self.span),"declaration_row":witness(&self.region),
            "local_heading_path":self.heading_path.iter().map(witness).collect::<Vec<_>>(),
            "unique_original_catalogue_heading_caption_and_header":self.caption_origin.iter().map(witness).collect::<Vec<_>>(),
            "example_section_for_direction_only":self.example_heading.as_ref().map(witness),
            "header":self.header.as_ref().map(witness),"caption":self.caption.as_ref().map(witness),
            "owned_continuation":self.continuation.iter().map(witness).collect::<Vec<_>>(),
            "direction_context":self.direction_context.as_ref().map(witness),"illustrative_use_only":self.corroboration.as_ref().map(witness)});
        if let Some(adverse) = adverse {
            ctx["previous_authority_assessment_on_another_cell"] = adverse;
        }
        let encoded = ctx.to_string();
        const LIMIT: usize = 16_000;
        if encoded.len() <= LIMIT {
            return Some(encoded);
        }

        // This question concerns the identity at the complete declaration row.
        // Leave the full source inventory intact and distinguish every omitted
        // continuation from a missing row or an empty field description.
        let fragments = ctx["owned_continuation"].take();
        ctx["owned_continuation"] = serde_json::json!([]);
        ctx["omitted_owned_continuation_spans"] = serde_json::json!(self.continuation);
        ctx["review_scope"] = serde_json::json!(
            "Some owned continuation text is omitted. Review only the identifier in its complete declaration row. Return other if the visible authority is insufficient."
        );
        let mut available = LIMIT.checked_sub(ctx.to_string().len())?;
        let mut retained = Vec::new();
        let mut omitted = Vec::new();
        for (span, fragment) in self.continuation.iter().zip(fragments.as_array()?) {
            let bytes = fragment.to_string().len() + 1;
            if bytes <= available {
                available -= bytes;
                retained.push(fragment);
            } else {
                if self
                    .other_spelling_in_owned_field_description
                    .iter()
                    .any(|entry| span.contains(&entry.name.start))
                {
                    return None;
                }
                omitted.push(span);
            }
        }
        ctx["owned_continuation"] = serde_json::json!(retained);
        ctx["omitted_owned_continuation_spans"] = serde_json::json!(omitted);
        let encoded = ctx.to_string();
        (encoded.len() <= LIMIT).then_some(encoded)
    }
}
