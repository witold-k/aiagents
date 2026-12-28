// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Source-bound numeric roles for fields in a packet header diagram.

use super::*;
use crate::{
    utils::stringutils::strip_code_fences,
    workflows::message_semantics::{
        Fact, Finding, PacketHeaderField, PacketRole, PacketRoleMeaning,
    },
};

pub(super) const TARGET: &str = "wire:packet:roles";
pub(super) const RECORD: &str = "message_semantic:document_packet_roles";

const INTERPRET: &str = r#"Read this one field's original normative clause. Identify the unsigned binary role. If the clause assigns distinct numeric values to distinguish command/request and response, return {"kind":"direction","request":N,"response":N}. A field identifying which command is requested is {"kind":"command_code"}. A field giving success or failure is {"kind":"response_status","success":N}. A protocol version field is {"kind":"version","current":N}. A sequence value to match requests and responses is {"kind":"sequence"}. A byte count of the payload is {"kind":"payload_length"}. Replace N with the exact source number in JSON decimal. Return ONLY the JSON object or null."#;
const AUDIT: &str = r#"Is the single proposed unsigned binary role explicitly defined by the original clause? Verify each number and, for two slices, the high-byte/low-byte order. Return exactly {"entailed":true} or {"entailed":false}. Do not explain."#;

const CLASSIFY_CODE_OR_LENGTH: &str = r#"Read the actual definition of this packet field. If it is the numeric code that selects a command, answer command_code. If it is the length of the payload field in bytes, answer payload_length. Otherwise answer unknown. Reply with one word."#;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Audit {
    entailed: bool,
}

struct Group<'a> {
    fields: Vec<&'a PacketHeaderField>,
    span: Range<usize>,
}

impl Group<'_> {
    fn evidence(&self) -> String {
        format!("evidence:{}:{}", self.span.start, self.span.end)
    }
}

pub(super) struct Offer<'a> {
    source: &'a str,
    groups: Vec<Group<'a>>,
}

fn normalized_name(value: &str) -> String {
    value
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase()
}

fn section_number(heading: &str) -> Option<&str> {
    let number = heading
        .trim_start_matches('#')
        .split_whitespace()
        .next()?
        .trim_end_matches('.');
    (number.contains('.')
        && number
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())))
    .then_some(number)
}

fn clause_span(source: &str, section: &Range<usize>) -> Option<Range<usize>> {
    let snippet = source.get(section.clone())?;
    let heading = snippet.lines().next()?;
    let body_bytes = snippet[heading.len()..]
        .split_inclusive('\n')
        .take_while(|line| line.len() <= 800 && !line.trim_start().starts_with('#'))
        .map(str::len)
        .sum::<usize>();
    let span = section.start..section.start + heading.len() + body_bytes;
    (body_bytes > 5 && span.len() <= 2200).then_some(span)
}

fn assigned_values(clause: &str, labels: &[&str]) -> BTreeSet<u64> {
    use message_wire::{unsigned_number, words};
    clause
        .lines()
        .skip(1)
        .filter_map(|line| {
            let (left, right) = line.split_once([':', '='])?;
            let lhs = left.trim_matches(|c: char| c.is_whitespace() || matches!(c, '*' | '•'));
            let lhs = lhs.strip_prefix("- ").unwrap_or(lhs);
            let rhs = right.trim_matches(|c: char| c.is_whitespace() || c == '*');
            let label = |token: &str| labels.iter().any(|label| token.eq_ignore_ascii_case(label));
            if words(rhs).next().is_some_and(label) {
                unsigned_number(lhs)
            } else if label(lhs) {
                unsigned_number(words(rhs).next()?)
            } else {
                None
            }
        })
        .collect()
}

fn current_versions(clause: &str) -> BTreeSet<u64> {
    let text = clause
        .lines()
        .skip(1)
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    let mut result = BTreeSet::new();
    for sentence in text.split_terminator(['.', ';', '!', '?']) {
        let tokens: Vec<_> = message_wire::words(sentence).collect();
        for (index, token) in tokens.iter().enumerate() {
            if *token != "version" {
                continue;
            }
            if tokens[..index].ends_with(&["current", "protocol", "is"])
                || tokens[..index].ends_with(&["current"])
            {
                let rest = &tokens[index + 1..];
                let rest = rest.strip_prefix(&["is"]).unwrap_or(rest);
                result.extend(
                    rest.first()
                        .and_then(|token| message_wire::unsigned_number(token)),
                );
            } else if let [version, "is", "current", ..] = &tokens[index + 1..] {
                result.extend(message_wire::unsigned_number(version));
            }
        }
    }
    result
}

fn role_supported_by_clause(meaning: &PacketRoleMeaning, clause: &str) -> bool {
    let body = clause.split_once('\n').map_or("", |(_, body)| body);
    let body = body.to_ascii_lowercase();
    let tokens: Vec<_> = message_wire::words(&body).collect();
    match *meaning {
        PacketRoleMeaning::Direction { request, response } => {
            request != response
                && assigned_values(clause, &["command", "request"]) == BTreeSet::from([request])
                && assigned_values(clause, &["response", "reply"]) == BTreeSet::from([response])
        }
        PacketRoleMeaning::ResponseStatus { success } => {
            assigned_values(clause, &["success", "successful"]) == BTreeSet::from([success])
        }
        PacketRoleMeaning::Version { current } => {
            current_versions(clause) == BTreeSet::from([current])
        }
        PacketRoleMeaning::CommandCode {} => {
            tokens.windows(2).any(|words| words == ["command", "codes"])
                && tokens
                    .windows(3)
                    .any(|words| words == ["codes", "are", "assigned"])
                || tokens.windows(3).any(|words| {
                    matches!(
                        words,
                        ["selects" | "identifies", "the", "command" | "request"]
                    )
                })
        }
        PacketRoleMeaning::Sequence {} => {
            tokens
                .windows(2)
                .any(|words| matches!(words, ["sequence", "number" | "value"]))
                && tokens
                    .iter()
                    .any(|word| matches!(*word, "request" | "requests" | "command" | "commands"))
                && tokens
                    .iter()
                    .any(|word| matches!(*word, "response" | "responses" | "reply" | "replies"))
                && tokens.iter().any(|word| {
                    matches!(
                        *word,
                        "match" | "matches" | "correlate" | "correlates" | "echo" | "echoes"
                    )
                })
        }
        PacketRoleMeaning::PayloadLength {} => {
            let names_payload_length = tokens
                .windows(2)
                .any(|words| matches!(words, ["payload" | "data", "length" | "size"]))
                || tokens.windows(5).any(|words| {
                    matches!(words, ["length", "of", "the", "ascii", "data" | "payload"])
                })
                || tokens
                    .windows(4)
                    .any(|words| matches!(words, ["length", "of", "the", "data" | "payload"]));
            names_payload_length
                && tokens
                    .iter()
                    .any(|word| matches!(*word, "bytes" | "octets"))
        }
    }
}

impl<'a> Offer<'a> {
    pub(super) fn new(ir: &'a SemanticIr, source: &'a str) -> Option<Self> {
        let Fact::PacketHeader { table, fields, .. } = ir
            .message_semantics
            .get(message_packet_header::RECORD)?
            .finding
            .supported_fact()?
        else {
            return None;
        };
        let NodeData::Table {
            span: table_span, ..
        } = &ir.graph.nodes.iter().find(|node| &node.id == table)?.data
        else {
            return None;
        };
        let sections: Vec<_> = ir
            .graph
            .nodes
            .iter()
            .filter_map(|node| match &node.data {
                NodeData::Section { span, .. } => Some(span),
                _ => None,
            })
            .collect();
        let container = sections
            .iter()
            .copied()
            .filter(|s| s.start <= table_span.start && s.end >= table_span.end)
            .min_by_key(|s| s.len())?;
        let parent_number = source[container.clone()]
            .lines()
            .next()
            .and_then(section_number);
        let mut groups = Vec::new();
        for section in sections.into_iter().filter(|s| {
            s.start >= table_span.end
                && (s.end <= container.end
                    || parent_number.is_some_and(|parent| {
                        source[(*s).clone()]
                            .lines()
                            .next()
                            .and_then(section_number)
                            .is_some_and(|child| {
                                child
                                    .strip_prefix(parent)
                                    .is_some_and(|tail| tail.starts_with('.'))
                            })
                    }))
        }) {
            let Some(title) = source[section.clone()]
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().last())
            else {
                continue;
            };
            let name = normalized_name(title);
            if name.is_empty() {
                continue;
            }
            let mut matching: Vec<_> = fields
                .iter()
                .filter(|field| {
                    field
                        .label
                        .split_whitespace()
                        .next()
                        .is_some_and(|label| normalized_name(label) == name)
                })
                .collect();
            if matching.len() == 2 {
                let rank = |label: &str| {
                    let label = label.to_ascii_lowercase();
                    match (label.contains("high byte"), label.contains("low byte")) {
                        (true, false) => Some(0),
                        (false, true) => Some(1),
                        _ => None,
                    }
                };
                matching.sort_by_key(|field| rank(&field.label));
                if rank(&matching[0].label) != Some(0)
                    || rank(&matching[1].label) != Some(1)
                    || matching
                        .iter()
                        .any(|field| field.width != 8 || field.low_bit != 0)
                    || matching[0].byte_offset.abs_diff(matching[1].byte_offset) != 1
                {
                    continue;
                }
            } else if matching.len() != 1 {
                continue;
            }
            if let Some(span) = clause_span(source, section) {
                groups.push(Group {
                    fields: matching,
                    span,
                });
            }
        }
        groups.sort_by_key(|group| group.span.start);
        (!groups.is_empty() && groups.len() <= 12).then_some(Self { source, groups })
    }

    fn context(&self, group: &Group<'_>) -> serde_json::Value {
        serde_json::json!({"diagram_slices": group.fields, "original_clause": &self.source[group.span.clone()]})
    }

    pub(super) fn fingerprint(&self) -> String {
        let context: Vec<_> = self
            .groups
            .iter()
            .map(|group| self.context(group))
            .collect();
        extraction_fingerprint(
            &serde_json::json!(context).to_string(),
            &[INTERPRET, CLASSIFY_CODE_OR_LENGTH, AUDIT],
        )
    }

    fn matches_role(&self, group: &Group<'_>, role: &PacketRole) -> bool {
        if role.evidence != group.evidence()
            || role
                .segments
                .iter()
                .map(String::as_str)
                .ne(group.fields.iter().map(|field| field.evidence.as_str()))
        {
            return false;
        }
        let width: u32 = group.fields.iter().map(|f| u32::from(f.width)).sum();
        let source = &self.source[group.span.clone()];
        role_supported_by_clause(&role.meaning, source)
            && role
                .meaning
                .values()
                .into_iter()
                .all(|value| value.checked_shr(width).is_none_or(|value| value == 0))
    }

    fn record(&self, roles: Vec<PacketRole>) -> Option<Record> {
        let mut used_cells = BTreeSet::new();
        let mut meanings = BTreeSet::new();
        if roles.is_empty()
            || !roles.iter().all(|role| {
                role.segments
                    .iter()
                    .all(|segment| used_cells.insert(segment))
                    && meanings.insert(role_name(&role.meaning))
                    && self
                        .groups
                        .iter()
                        .any(|group| self.matches_role(group, role))
            })
        {
            return None;
        }
        let evidence = roles
            .iter()
            .flat_map(|role| std::iter::once(role.evidence.clone()).chain(role.segments.clone()))
            .collect();
        Some(Record {
            evidence,
            requires: BTreeSet::from([message_packet_header::RECORD.into()]),
            finding: Finding::ModelSupported {
                fact: Fact::PacketHeaderRoles {
                    header: message_packet_header::RECORD.into(),
                    roles,
                },
            },
        })
    }

    pub(super) fn supports_record(&self, record: &Record) -> bool {
        let Some(fact @ Fact::PacketHeaderRoles { roles, .. }) = record.finding.supported_fact()
        else {
            return false;
        };
        self.record(roles.clone()).is_some_and(|expected| {
            expected.requires == record.requires
                && expected.evidence == record.evidence
                && expected.finding.supported_fact() == Some(fact)
        })
    }

    pub(super) fn bind(&self, review: &FormalizationReview) -> Result<Vec<Node>, String> {
        let record = review
            .records
            .get(RECORD)
            .filter(|record| {
                review.fingerprint == self.fingerprint()
                    && review.records.len() == 1
                    && !record.finding.is_reviewed()
                    && self.supports_record(record)
            })
            .ok_or("Invalid checkpointed packet field roles")?;
        Ok(self
            .groups
            .iter()
            .filter_map(|group| {
                let id = group.evidence();
                record.evidence.contains(&id).then(|| Node {
                    id,
                    data: NodeData::Evidence {
                        span: group.span.clone(),
                        quote: self.source[group.span.clone()].into(),
                    },
                })
            })
            .collect())
    }

    pub(super) fn interpret(
        &self,
        llm: &LlmCall<'_>,
        issues: &mut Vec<String>,
    ) -> Result<FormalizationReview, LlmCallResult> {
        let ask = |prompt: &str, data: &str| match llm.run_semantic_text_step(
            prompt,
            data,
            llm.max_tokens().min(384),
            prompt == AUDIT,
        ) {
            Err(LlmCallResult::BlankTextCompletion) => Ok(String::new()),
            reply => reply,
        };
        let mut review = FormalizationReview {
            position_reviews: Vec::new(),
            fingerprint: self.fingerprint(),
            records: BTreeMap::new(),
        };
        let mut admitted = Vec::new();
        for group in &self.groups {
            let stage = format!("packet_role@{}", group.span.start);
            let data = self.context(group);
            let result = ask(INTERPRET, &data.to_string())?;
            let to_role = |meaning| PacketRole {
                segments: group.fields.iter().map(|f| f.evidence.clone()).collect(),
                evidence: group.evidence(),
                meaning,
            };
            let mut role = match parse_stage_response::<PacketRoleMeaning>(&result).map(to_role) {
                Ok(role) if self.matches_role(group, &role) => Some(role),
                Ok(_) => {
                    issues.push(format!("{stage}/1/unsupported_interpretation"));
                    None
                }
                Err(reason) => {
                    issues.push(format!("{stage}/1/{reason}"));
                    None
                }
            };
            if role.is_none() {
                let retry = ask(CLASSIFY_CODE_OR_LENGTH, &data.to_string())?;
                let retry = strip_code_fences(&retry);
                role = match retry.trim() {
                    "command_code" => Some(to_role(PacketRoleMeaning::CommandCode {})),
                    "payload_length" => Some(to_role(PacketRoleMeaning::PayloadLength {})),
                    _ => None,
                };
                if role.is_none() {
                    let reason = match retry.trim() {
                        "" => "empty_model_response",
                        "unknown" => "insufficient_source_evidence",
                        _ => "invalid_response_schema",
                    };
                    issues.push(format!("{stage}/2/{reason}"));
                } else if role
                    .as_ref()
                    .is_some_and(|role| !self.matches_role(group, role))
                {
                    issues.push(format!("{stage}/2/unsupported_interpretation"));
                    role = None;
                }
            }
            if let Some(role) = role {
                let request = serde_json::json!({"source":data, "role":role.meaning});
                let reply = ask(AUDIT, &request.to_string())?;
                match parse_stage_response::<Audit>(&reply) {
                    Ok(Audit { entailed: true }) => admitted.push(role),
                    Ok(Audit { entailed: false }) => {
                        issues.push(format!("{stage}/review/semantic_review_rejection"));
                    }
                    Err(reason) => issues.push(format!("{stage}/review/{reason}")),
                }
            }
        }
        if let Some(record) = self.record(without_conflicting_roles(admitted, issues)) {
            review.records.insert(RECORD.into(), record);
        }
        Ok(review)
    }
}

fn without_conflicting_roles(roles: Vec<PacketRole>, issues: &mut Vec<String>) -> Vec<PacketRole> {
    let mut counts = BTreeMap::<_, usize>::new();
    for role in &roles {
        *counts.entry(role_name(&role.meaning)).or_default() += 1;
    }
    roles
        .into_iter()
        .filter(|role| {
            let name = role_name(&role.meaning);
            if counts[name] == 1 {
                return true;
            }
            issues.push(format!(
                "packet_role/{name}/contradictory_interpretation/{}",
                role.evidence
            ));
            false
        })
        .collect()
}

pub(super) fn role_name(role: &PacketRoleMeaning) -> &'static str {
    match role {
        PacketRoleMeaning::Direction { .. } => "direction",
        PacketRoleMeaning::CommandCode {} => "command_code",
        PacketRoleMeaning::ResponseStatus { .. } => "response_status",
        PacketRoleMeaning::Version { .. } => "version",
        PacketRoleMeaning::Sequence {} => "sequence",
        PacketRoleMeaning::PayloadLength {} => "payload_length",
    }
}

#[cfg(test)]
#[path = "../../../../tests/workflows/message_packet_roles_test.rs"]
mod tests;
