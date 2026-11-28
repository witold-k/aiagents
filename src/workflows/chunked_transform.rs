// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Bounded, source-aware document transformation with independent review.

// P4 staging preserves source-attributed candidates before identity resolution.
#[path = "codegen_readiness.rs"]
mod codegen_readiness;
#[path = "coverage_audit.rs"]
mod coverage_audit;
#[path = "document_navigation.rs"]
mod document_navigation;
#[path = "extraction_quality.rs"]
mod extraction_quality;
#[path = "llm_structure.rs"]
mod llm_structure;
#[path = "message_identity.rs"]
mod message_identity;
#[path = "protocol_model.rs"]
mod protocol_model;
#[path = "source_grounding_inventory.rs"]
mod source_grounding_inventory;
#[path = "source_tree.rs"]
#[allow(dead_code)] // New structural model is not yet used by identity resolution.
mod source_tree;
#[path = "structure_inference.rs"]
#[allow(dead_code)]
mod structure_inference;
#[path = "table_context.rs"]
mod table_context;

use serde::{Deserialize, Serialize};

use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    path::{Path, PathBuf},
};

use crate::generated_tasks::Tasks;
use crate::runtimetools::llmcall::LlmCall;
use crate::utils::stringutils::{
    overlapping_match_offsets, resolve_source_quote, strip_code_fences,
};
// Preserve the existing workflow API while the string processing lives in stringutils.
pub use crate::utils::stringutils::{mask_embedded_data_uris, mask_opaque_lines};
use crate::workflows::workflow::{Workflow, WorkflowResult};

const CHUNK_CHARS: usize = 8_000;
pub const CHUNK_OVERLAP_CHARS: usize = 1_000;
const MIN_RECOVERY_CHARS: usize = 700;
const MAX_RECOVERY_WINDOWS: usize = 32;
const MAX_MERGE_CHARS: usize = 20_000;
const MAX_AUDIT_PASSES: usize = 2;
const AUDIT_VERIFICATION_PASS: usize = MAX_AUDIT_PASSES;

const CHECKPOINT_VERSION: u32 = 17;

#[derive(Debug, Serialize, Deserialize)]
struct ExtractionCheckpoint {
    version: u32,
    source_fingerprint: String,
    next_chunk: usize,
    files: BTreeMap<String, String>,
    #[serde(default)]
    facts: BTreeMap<String, Vec<SourceFact>>,
    #[serde(default)]
    source_windows: BTreeMap<String, Vec<usize>>,
    #[serde(default)]
    coverage_next_chunk: usize,
    unresolved_findings: bool,
    #[serde(default)]
    audit: Option<AuditCheckpoint>,
    #[serde(default)]
    fact_audit_cursor: usize,
    #[serde(default)]
    fact_audit_version: u32,
    /// Version of the deterministic candidate-to-message projection, separate from review.
    #[serde(default)]
    identity_projection_version: u32,
    #[serde(default)]
    recovery_chunk: Option<usize>,
    #[serde(default)]
    recovery_pending: Vec<String>,
    #[serde(default)]
    recovery_records: ExtractedRecords,
    #[serde(default)]
    candidates: Vec<message_identity::MessageCandidate>,
    #[serde(default)]
    recovery_candidates: Vec<message_identity::MessageCandidate>,
}

/// One source-attributed, independently deduplicated specification assertion.
/// A source window is evidence location, not a claim of verbatim verification.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct SourceFact {
    statement: String,
    source_chunk: usize,
    start_line: usize,
    end_line: usize,
    #[serde(default)]
    evidence_quote: Option<String>,
    /// Exact byte offset within source_chunk, if available from P4 staging.
    #[serde(default)]
    source_byte_offset: Option<usize>,
    /// All distinct source occurrences retained when identical statements merge.
    #[serde(default)]
    evidence_occurrences: Vec<FactEvidenceOccurrence>,
    #[serde(default)]
    review: FactReview,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct FactEvidenceOccurrence {
    source_chunk: usize,
    start_line: usize,
    end_line: usize,
    evidence_quote: Option<String>,
    #[serde(default)]
    source_byte_offset: Option<usize>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum FactReview {
    #[default]
    Pending,
    Supported,
    Unresolved,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FactEvidence {
    evidence_quote: String,
}

fn verified_fact_quote(response: &str, source: &str) -> Result<String, String> {
    let normalized = strip_code_fences(response.trim());
    let proof: FactEvidence = serde_json::from_str(&normalized)
        .map_err(|err| format!("Invalid fact evidence JSON: {err}"))?;
    resolve_source_quote(source, &proof.evidence_quote)
        .ok_or_else(|| "Fact quote is too short or absent from the attributed source window".into())
}

// Legacy JSON response format retained only for compatibility tests.
// Keep test-specific wire models out of the production module namespace.
#[cfg(test)]
mod legacy_extraction_format {
    use serde::Deserialize;

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub(super) struct ExtractedFact {
        pub statement: String,
        #[serde(default)]
        pub source_anchor: Option<String>,
        #[serde(default)]
        pub evidence_quote: Option<String>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub(super) struct ExtractedFile {
        pub path: String,
        pub facts: Vec<ExtractedFact>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub(super) struct ExtractedWindow {
        pub files: Vec<ExtractedFile>,
    }
}

type ExtractedRecords = Vec<(String, Vec<(String, Option<String>)>)>;

#[derive(Debug)]
pub struct EvidenceSegment {
    pub id: String,
    pub text: String,
    pub line_index: usize,
    /// Byte offset within the source window passed to evidence_segments.
    pub byte_offset: usize,
}

/// Split normalized source into stable, UTF-8-safe evidence locators.
pub fn evidence_segments(source: &str) -> Vec<EvidenceSegment> {
    let mut segments = Vec::new();
    let mut line_start = 0;
    for (line_index, line) in source.split_inclusive('\n').enumerate() {
        let mut rest = line;
        let mut consumed = 0;
        while !rest.is_empty() {
            let offsets: Vec<usize> = rest
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(rest.len()))
                .collect();
            let limit = 320.min(offsets.len() - 1);
            let mut end = offsets[limit];
            if limit < offsets.len() - 1 {
                // Prefer a complete table cell; fall back to a UTF-8-safe
                // character boundary only for an oversized individual cell.
                if let Some(cell_end) = rest[..end].rfind(" | ")
                    && cell_end > 0
                {
                    end = cell_end + 3;
                }
            }
            let text = &rest[..end];
            if !text.trim().is_empty() {
                segments.push(EvidenceSegment {
                    id: format!("S{}", segments.len() + 1),
                    text: text.to_owned(),
                    line_index,
                    byte_offset: line_start + consumed,
                });
            }
            rest = &rest[end..];
            consumed += end;
        }
        line_start += line.len();
    }
    segments
}

// SourceTree is the single syntax authority for section/table/fence boundaries.
// This is a read-only hint; table cells are never promoted to message identity.
fn scoped_source_context(source: &str, byte_offset: usize) -> String {
    const MAX_CONTEXT_CHARS: usize = 1_200;
    let end = byte_offset.min(source.len());
    if !source.is_char_boundary(end) {
        return String::new();
    }
    let prefix = &source[..end];
    // Never treat a partially visible source line as an authoritative declaration.
    let before = if prefix.ends_with('\n') {
        prefix
    } else {
        prefix
            .rsplit_once('\n')
            .map_or("", |(complete, _)| complete)
    };
    if before.is_empty() {
        return String::new();
    }
    let tree = source_tree::SourceTree::parse(before);
    let source_lines: Vec<&str> = before.lines().collect();
    let Some(last_line) = source_lines.len().checked_sub(1) else {
        return String::new();
    };
    let Some(scope) = tree.context_at_line(last_line) else {
        return String::new();
    };
    let mut lines = Vec::new();
    for section_id in &scope.section_path {
        let section = &tree.sections[*section_id];
        lines.push(format!(
            "Section: {}",
            source_lines[section.heading_line].trim()
        ));
    }
    // Only the nearest explicit Type declaration in the active section can be
    // carried. Fenced examples and table cells are not identity declarations.
    let section_start = scope
        .section_path
        .last()
        .map(|id| tree.sections[*id].heading_line)
        .unwrap_or(0);
    let mut message: Option<&str> = None;
    for (line_no, line) in source_lines.iter().enumerate().skip(section_start) {
        let trimmed = line.trim();
        if matches!(
            tree.block_at_line(line_no).map(|b| b.kind),
            Some(source_tree::BlockKind::FencedCode | source_tree::BlockKind::Table(_))
        ) {
            continue;
        }
        if trimmed.starts_with("Type:")
            && trimmed
                .strip_prefix("Type:")
                .is_some_and(|v| !v.trim().is_empty() && v.trim().len() <= 100)
        {
            message = Some(trimmed);
        }
        if tree.sections.iter().any(|s| s.heading_line == line_no) {
            message = None;
            if trimmed
                .trim_start_matches('#')
                .trim_start()
                .starts_with("Type:")
            {
                message = Some(trimmed);
            }
        }
    }
    if let Some(declaration) = message {
        lines.push(format!("Active declaration: {declaration}"));
    }
    // Table context is structural evidence only. Preserve exact cells and
    // row boundaries; never infer an owning message from a table header.
    if let Some(source_tree::BlockKind::Table(index)) = scope.block {
        let table = &tree.tables[index];
        if let Some(header) = table.rows.first() {
            lines.push(format!("Table columns: {}", header.cells.join(" | ")));
        }
        if let Some(row) = table.rows.last().filter(|row| row.line == last_line) {
            lines.push(format!(
                "Last complete table row (not ownership evidence): {}",
                row.cells.join(" | ")
            ));
            // Empty leading cells can indicate a continuation after lossy
            // Markdown conversion. Keep this as a hypothesis, not an owner.
            if row.cells.first().is_some_and(|cell| cell.is_empty()) {
                lines.push(
                    "Possible continuation row: leading cell is empty; do not infer the owner"
                        .to_owned(),
                );
            } else if let Some(label) = row.cells.first().map(String::as_str)
                && !label.is_empty()
            {
                lines.push(format!("Row label candidate (unverified): {label}"));
            }
        }
    }
    if lines.is_empty() {
        return String::new();
    }
    let bounded: String = lines.join("\n").chars().take(MAX_CONTEXT_CHARS).collect();
    format!(
        "=== DETERMINISTIC SOURCE CONTEXT (read-only; not evidence) ===\n{bounded}\n=== END DETERMINISTIC CONTEXT ===\nThis structure is a hint, not proof of message ownership. It describes the position BEFORE the window, not all positions within it. A new heading, table row, message declaration or section INSIDE CURRENT SOURCE may change scope. Re-evaluate each source segment independently. Cite evidence only from CURRENT SOURCE.\n\n"
    )
}

// Context is read from the source before the current window, never from a
// previous model response. This makes resume and recovery splits deterministic.
// It is a hint to the model, not evidence for a fact or a message identity.
fn preceding_extraction_context(source: &str, part: &Chunk, window: &str) -> String {
    // Recovery substrings may repeat. A guessed first occurrence would attach
    // unrelated section/message context to an ambiguous recovery window.
    let local_offset = if window == part.text {
        Some(0)
    } else {
        let mut occurrences = overlapping_match_offsets(&part.text, window);
        match (occurrences.next(), occurrences.next()) {
            (Some(offset), None) => Some(offset),
            _ => None,
        }
    };
    let Some(local_offset) = local_offset else {
        return "=== CONTEXT LOCATION AMBIGUOUS ===\nNo preceding context is supplied: recovery text has no unique source position. Cite only CURRENT SOURCE.\n\n".to_owned();
    };
    // Recovery windows inherit their exact position in the normalized source.
    // A raw character tail alone can cut off the active section declaration.
    let absolute_offset = (part.start_byte + local_offset).min(source.len());
    let before = &source[..absolute_offset];
    let source_line = before.bytes().filter(|byte| *byte == b'\n').count() + 1;
    let tail_start = before
        .char_indices()
        .rev()
        .nth(3_999)
        .map_or(0, |(offset, _)| offset);
    let tail = &before[tail_start..];
    format!(
        "{}=== SOURCE WINDOW LOCATION (normalized document) ===\nByte offset: {absolute_offset}; line: {source_line}\n=== END SOURCE WINDOW LOCATION ===\n=== PRECEDING SOURCE CONTEXT (read-only; not evidence) ===\n{tail}\n=== END PRECEDING CONTEXT ===\nUse this context only to understand the current section or message type. A type remains applicable only while the source structure supports it. A new heading, message declaration, table boundary or unrelated section may end it. Preserve uppercase/lowercase exactly (Type: G differs from Type: g). Every emitted fact must cite an S-number from CURRENT SOURCE below; never cite the preceding context as evidence.\n\n",
        scoped_source_context(source, part.start_byte + local_offset)
    )
}

fn segmented_source(source: &str) -> String {
    evidence_segments(source)
        .iter()
        .map(|segment| format!("[{}] {}\n", segment.id, segment.text.trim_end_matches('\n')))
        .collect()
}

#[derive(Debug, Deserialize, serde::Serialize)]
#[serde(try_from = "SegmentedFactFields")]
struct SegmentedFact {
    statement: String,
    segment_id: String,
    identity_segment_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SegmentedFactFields {
    statement: String,
    #[serde(default, deserialize_with = "present_locator")]
    segment_id: Option<String>,
    #[serde(default, deserialize_with = "present_locator")]
    source_anchor: Option<String>,
    // Some models repeat the identity locator inside a fact.
    identity_segment_id: Option<String>,
}

fn present_locator<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    String::deserialize(deserializer).map(Some)
}

impl TryFrom<SegmentedFactFields> for SegmentedFact {
    type Error = &'static str;

    fn try_from(fields: SegmentedFactFields) -> Result<Self, Self::Error> {
        // Old responses may use source_anchor. Both names can coexist only
        // when they refer to the same locator.
        let segment_id = match (fields.segment_id, fields.source_anchor) {
            (Some(id), Some(alias)) if id != alias => {
                return Err("Conflicting source_anchor and segment_id");
            }
            (Some(id), _) | (_, Some(id)) => id,
            (None, None) => return Err("missing field `segment_id`"),
        };
        Ok(Self {
            statement: fields.statement,
            segment_id,
            identity_segment_id: fields.identity_segment_id,
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SegmentedFile {
    path: String,
    #[serde(default)]
    identifier: Option<String>,
    #[serde(default)]
    identity_segment_id: Option<String>,
    facts: Vec<SegmentedFact>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SegmentedWindow<T = SegmentedFile> {
    files: Vec<T>,
}

// Protocol identifiers are case-sensitive: an uppercase and lowercase
// one-letter type can denote distinct messages in any source specification.
// Encoded paths preserve case and avoid filesystem-dependent identifier syntax.
fn encoded_message_path(identifier: &str) -> String {
    let encoded: String = identifier
        .bytes()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let name: String = identifier
        .chars()
        .take(32)
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '-'
            }
        })
        .collect();
    format!("messages/id_{name}_{encoded}.md")
}

fn encoded_message_identifier(path: &str) -> Option<String> {
    let slug = path.strip_prefix("messages/id_")?.strip_suffix(".md")?;
    let hex = slug.rsplit_once('_').map_or(slug, |(_, hex)| hex);
    if hex.is_empty() || !hex.len().is_multiple_of(2) || !hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let identifier = String::from_utf8(bytes).ok()?;
    // Accept historical hex-only paths, but require canonical spelling for new paths.
    if slug.contains('_') && encoded_message_path(&identifier) != path {
        return None;
    }
    Some(identifier)
}

fn source_declares_identifier(identifier: &str, source: &str) -> bool {
    source.lines().any(|line| {
        explicit_type_label(line.trim().trim_start_matches('#').trim()) == Some(identifier)
    })
}

pub fn declared_message_identity(path: &str, source: &str) -> bool {
    if let Some(identifier) = encoded_message_identifier(path) {
        return source_declares_identifier(&identifier, source);
    }
    legacy_declared_message_identity(path, source)
}

// Compatibility only: historical single-letter paths and declarations.
// Do not extend these heuristics to new identifier formats.
fn legacy_declared_message_identity(path: &str, source: &str) -> bool {
    let slug = path
        .strip_prefix("messages/")
        .and_then(|s| s.strip_suffix(".md"))
        .unwrap_or("");
    let (wanted, explicit_upper) = if let Some(letter) = slug.strip_prefix("upper_") {
        (letter, true)
    } else {
        (slug, false)
    };
    if wanted.len() != 1 || !wanted.bytes().all(|b| b.is_ascii_lowercase()) {
        return false;
    }
    let letter = wanted.as_bytes()[0];
    let mut has_upper = false;
    let mut has_lower = false;
    for line in source.lines() {
        let text = line.trim().trim_start_matches('#').trim();
        let declared = [
            "Type:", "Command:", "Message:", "Command ", "Message ", "Cmd ",
        ]
        .iter()
        .find_map(|prefix| {
            text.get(..prefix.len())
                .filter(|head| head.eq_ignore_ascii_case(prefix))
                .map(|_| text[prefix.len()..].trim_start())
        })
        .or_else(|| {
            // Markdown tables emitted by PDF-to-text tools also declare
            // types. Only a single-letter first cell is authoritative.
            let rest = text.strip_prefix('|')?.trim_start();
            Some(rest)
        });
        if let Some(value) = declared {
            let token = value
                .trim_start_matches(|c: char| c.is_whitespace() || c == '|')
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .next()
                .unwrap_or("");
            if token.len() == 1 && token.as_bytes()[0].to_ascii_lowercase() == letter {
                has_upper |= token.as_bytes()[0].is_ascii_uppercase();
                has_lower |= token.as_bytes()[0].is_ascii_lowercase();
            }
        }
    }
    if explicit_upper {
        has_upper
    } else {
        has_lower || (has_upper && !has_lower)
    }
}

#[cfg(test)]
fn parse_segmented_window(response: &str, source: &str) -> Result<ExtractedRecords, String> {
    parse_segmented_window_with_identity(response, source, source)
}

// An explicit type label inside an assertion is stronger evidence of ownership
// than the destination chosen by the model. Reject contradictory labels instead
// of allowing a later quote audit to mark the wrong message as supported.
fn explicit_type_label(statement: &str) -> Option<&str> {
    let text = statement.trim_start().trim_start_matches('|').trim_start();
    let rest = text.strip_prefix("Type:")?.trim_start();
    let token = rest
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .next()?;
    (!token.is_empty()).then_some(token)
}

fn message_path_type(path: &str, identity_source: &str) -> Option<String> {
    if let Some(identifier) = encoded_message_identifier(path) {
        return Some(identifier);
    }
    legacy_message_path_type(path, identity_source)
}

fn legacy_message_path_type(path: &str, identity_source: &str) -> Option<String> {
    let slug = path.strip_prefix("messages/")?.strip_suffix(".md")?;
    if let Some(upper) = slug.strip_prefix("upper_") {
        return (upper.len() == 1 && upper.as_bytes()[0].is_ascii_lowercase())
            .then(|| char::from(upper.as_bytes()[0].to_ascii_uppercase()).to_string());
    }
    if slug.len() != 1 || !slug.as_bytes()[0].is_ascii_lowercase() {
        return None;
    }
    let lower = slug.as_bytes()[0];
    let upper_path = format!("messages/upper_{slug}.md");
    let has_upper = declared_message_identity(&upper_path, identity_source);
    let has_lower = identity_source.lines().any(|line| {
        explicit_type_label(line.trim().trim_start_matches('#').trim())
            .is_some_and(|id| id.as_bytes() == [lower])
    });
    if has_upper && has_lower {
        None
    } else {
        Some(
            char::from(if has_upper {
                lower.to_ascii_uppercase()
            } else {
                lower
            })
            .to_string(),
        )
    }
}

// When both cases are declared, a lowercase filename alone is ambiguous.
// Only an explicit statement or source identity may resolve it.
fn fact_message_path(
    path: &str,
    fact_type: Option<&str>,
    identity_source: &str,
) -> Result<String, String> {
    let Some(slug) = path
        .strip_prefix("messages/")
        .and_then(|p| p.strip_suffix(".md"))
    else {
        return Ok(path.to_owned());
    };
    if slug.len() != 1 || !slug.as_bytes()[0].is_ascii_lowercase() {
        return Ok(path.to_owned());
    }
    let lower = slug.as_bytes()[0];
    let upper_path = format!("messages/upper_{slug}.md");
    let has_upper = declared_message_identity(&upper_path, identity_source);
    let has_lower = identity_source.lines().any(|line| {
        explicit_type_label(line.trim().trim_start_matches('#').trim())
            .is_some_and(|id| id.as_bytes() == [lower])
    });
    if has_upper && has_lower {
        return match fact_type {
            Some(letter) if letter.as_bytes() == [lower] => Ok(path.to_owned()),
            Some(letter) if letter.as_bytes() == [lower.to_ascii_uppercase()] => Ok(upper_path),
            Some(letter) => Err(format!(
                "Fact declares Type: {} but destination {} is a different message",
                letter, path
            )),
            None => Err(format!(
                "Ambiguous uppercase/lowercase identity for {path}: fact has no explicit type evidence"
            )),
        };
    }
    Ok(path.to_owned())
}

// Only an isolated Type: heading owns subsequent lines. A table row or a
// descriptive Type: A | ... entry does not establish an open-ended section.
// Blank lines and new headings end ownership; unrelated source material must
// remain unclassified rather than inherit a distant message type.
fn section_type_for_line(source: &str, line_index: usize) -> Option<&str> {
    let lines: Vec<&str> = source.lines().collect();
    if line_index >= lines.len() {
        return None;
    }
    for distance in 0..=12 {
        let Some(index) = line_index.checked_sub(distance) else {
            break;
        };
        let text = lines[index].trim();
        if text.is_empty() {
            break;
        }
        let heading = text.trim_start_matches('#').trim();
        if let Some(letter) = explicit_type_label(heading)
            && heading.strip_prefix("Type:").is_some_and(|rest| {
                let rest = rest.trim();
                rest == letter
            })
        {
            return Some(letter);
        }
        if distance > 0 && (text.starts_with('#') || explicit_type_label(text).is_some()) {
            break;
        }
    }
    None
}

// Legacy output naming adapter. This is not an entity identifier or a
// source declaration. Keep compatibility policy out of extraction parsing.
fn legacy_message_output_path(path: &str, identity_source: &str) -> String {
    if let Some(slug) = path
        .strip_prefix("messages/type_")
        .and_then(|name| name.strip_suffix(".md"))
        && slug.len() == 1
        && slug.bytes().all(|byte| byte.is_ascii_lowercase())
    {
        let candidate = format!("messages/{slug}.md");
        if declared_message_identity(&candidate, identity_source) {
            return candidate;
        }
    }
    path.to_owned()
}

// The declaration may be in a different chunk from the supporting fact.
// Identity comes only from deterministic declarations in the full normalized
// document; fact evidence IDs remain local to the current source window.
fn parse_segmented_window_with_identity(
    response: &str,
    source: &str,
    identity_source: &str,
) -> Result<ExtractedRecords, String> {
    let parsed: SegmentedWindow =
        serde_json::from_str(strip_code_fences(response.trim()).trim())
            .map_err(|err| format!("Invalid segmented extraction JSON: {err}"))?;
    let segments = evidence_segments(source);
    let mut result: ExtractedRecords = Vec::new();
    for file in parsed.files {
        let path = if let Some(identifier) = file.identifier.as_deref() {
            explicit_message_destination(&file.path, identifier)
                .ok_or("Invalid message identifier or destination")?
        } else {
            if !valid_spec_path(&file.path) {
                return Err(format!("Invalid specification path: {}", file.path));
            }
            legacy_message_output_path(&file.path, identity_source)
        };
        let mut identity_id = file.identity_segment_id.as_deref();
        for fact in &file.facts {
            if let Some(id) = fact.identity_segment_id.as_deref() {
                if identity_id.is_some_and(|existing| existing != id) {
                    return Err(format!(
                        "Conflicting identity segment IDs for {}",
                        file.path
                    ));
                }
                identity_id = Some(id);
            }
        }
        let declares_identity = |text: &str| {
            if let Some(identifier) = file.identifier.as_deref() {
                source_declares_identifier(identifier, text)
            } else {
                declared_message_identity(&path, text)
            }
        };
        if path.starts_with("messages/")
            && !declares_identity(identity_source)
            && !identity_id
                .and_then(|id| segments.iter().find(|segment| segment.id == id))
                .is_some_and(|segment| declares_identity(&segment.text))
        {
            return Err(format!(
                "Missing or invalid source-declared identity for {}",
                file.path
            ));
        }
        let expected_identity = file
            .identifier
            .clone()
            .or_else(|| message_path_type(&path, identity_source));
        for fact in file.facts {
            let statement = fact.statement.trim();
            if statement.is_empty() || statement.chars().count() > 4_000 {
                return Err("Empty or oversized extracted fact".into());
            }
            if let (Some(actual), Some(expected)) =
                (explicit_type_label(statement), expected_identity.as_deref())
                && actual != expected
            {
                return Err(format!(
                    "Fact declares Type: {} but destination {} requires Type: {}",
                    actual, path, expected
                ));
            }
            let quote = segments
                .iter()
                .find(|segment| segment.id == fact.segment_id)
                .map(|segment| segment.text.clone())
                .filter(|text| !text.trim().is_empty());
            // A verbatim source segment can prove that a fact belongs to a
            // different message even when the model omits the Type: prefix
            // from its statement. Do not infer ownership from generic rows.
            if let (Some(evidence_type), Some(expected)) = (
                segments
                    .iter()
                    .find(|segment| segment.id == fact.segment_id)
                    .and_then(|segment| {
                        explicit_type_label(&segment.text)
                            .or_else(|| section_type_for_line(source, segment.line_index))
                    }),
                expected_identity.as_deref(),
            ) && evidence_type != expected
            {
                return Err(format!(
                    "Evidence declares Type: {} but destination {} requires Type: {}",
                    evidence_type, path, expected
                ));
            }
            let evidence_type = segments
                .iter()
                .find(|segment| segment.id == fact.segment_id)
                .and_then(|segment| {
                    explicit_type_label(&segment.text)
                        .or_else(|| section_type_for_line(source, segment.line_index))
                });
            let statement_type = explicit_type_label(statement);
            if let (Some(a), Some(b)) = (statement_type, evidence_type)
                && a != b
            {
                return Err(format!("Fact Type: {} contradicts evidence Type: {}", a, b));
            }
            let destination = if file.identifier.is_some() {
                path.clone()
            } else {
                fact_message_path(&path, statement_type.or(evidence_type), identity_source)?
            };
            if let Some((_, existing)) = result
                .iter_mut()
                .find(|(existing_path, _)| existing_path == &destination)
            {
                existing.push((statement.to_owned(), quote));
            } else {
                result.push((destination, vec![(statement.to_owned(), quote)]));
            }
        }
    }
    Ok(result)
}

// Isolate semantically invalid file entries only when the outer JSON is
// complete and valid. This avoids retrying an entire window because one
// hallucinated identity was mixed with legitimate facts. The caller MUST
// mark the resulting output unverified when any entry was discarded.
fn parse_segmented_window_recoverable(
    response: &str,
    source: &str,
    identity_source: &str,
) -> Result<(ExtractedRecords, usize), String> {
    if let Ok(records) = parse_segmented_window_with_identity(response, source, identity_source) {
        return Ok((records, 0));
    }
    let normalized = strip_code_fences(response.trim());
    let root: serde_json::Value = serde_json::from_str(normalized.trim())
        .map_err(|err| format!("Invalid segmented extraction JSON: {err}"))?;
    let object = root
        .as_object()
        .ok_or("Segmented extraction must be an object")?;
    if object.len() != 1 || !object.contains_key("files") {
        return Err("Segmented extraction must contain only files".into());
    }
    let files = object["files"]
        .as_array()
        .ok_or("Segmented extraction files must be an array")?;
    let mut records = Vec::new();
    let mut rejected = 0;
    for file in files {
        let isolated = serde_json::json!({"files": [file]});
        match parse_segmented_window_with_identity(&isolated.to_string(), source, identity_source) {
            Ok(found) => records.extend(found),
            Err(reason) => {
                // Only split a structurally valid file. Malformed fields,
                // paths and conflicting identity declarations are file-level
                // failures, not permission to bypass validation.
                let parsed_file = serde_json::from_value::<SegmentedFile>(file.clone());
                if let Ok(parsed_file) = parsed_file {
                    let mut identity = parsed_file.identity_segment_id.as_deref();
                    let mut conflicting = false;
                    for fact in &parsed_file.facts {
                        if let Some(id) = fact.identity_segment_id.as_deref() {
                            if identity.is_some_and(|previous| previous != id) {
                                conflicting = true;
                                break;
                            }
                            identity = Some(id);
                        }
                    }
                    if !conflicting && !parsed_file.facts.is_empty() {
                        let mut accepted = 0;
                        for fact in &parsed_file.facts {
                            let isolated = serde_json::json!({"files": [{
                                "path": parsed_file.path,
                                "identifier": parsed_file.identifier,
                                "identity_segment_id": parsed_file.identity_segment_id,
                                "facts": [fact],
                            }]});
                            match parse_segmented_window_with_identity(
                                &isolated.to_string(),
                                source,
                                identity_source,
                            ) {
                                Ok(found) => {
                                    records.extend(found);
                                    accepted += 1;
                                }
                                Err(fact_reason) => {
                                    rejected += 1;
                                    println!("## [CHUNKED] REJECT FACT: {fact_reason}");
                                }
                            }
                        }
                        if accepted > 0 {
                            continue;
                        }
                        // All facts were rejected; the count already records
                        // the loss and must not be incremented a second time.
                        continue;
                    }
                }
                rejected += 1;
                println!("## [CHUNKED] REJECT FILE: {reason}");
            }
        }
    }
    // A complete JSON response with only rejected entries is still a
    // completed extraction window, not a transport/JSON failure. The caller
    // records the loss as unresolved and continues with the next window.
    // Otherwise a hallucinated identity can trigger an expensive split tree.
    Ok((records, rejected))
}

fn unsupported_quote_count(records: &ExtractedRecords) -> usize {
    records
        .iter()
        .flat_map(|(_, entries)| entries)
        .filter(|(_, quote)| quote.is_none())
        .count()
}

#[cfg(test)]
fn parse_structured_window(response: &str, source: &str) -> Result<ExtractedRecords, String> {
    let normalized = strip_code_fences(response.trim());
    let parsed: legacy_extraction_format::ExtractedWindow = serde_json::from_str(normalized.trim())
        .map_err(|e| format!("Invalid structured extraction JSON: {e}"))?;
    let mut result = Vec::new();
    for file in parsed.files {
        if !valid_spec_path(&file.path) {
            return Err(format!("Invalid specification path: {}", file.path));
        }
        if file.facts.is_empty() {
            continue;
        }
        let mut entries = Vec::new();
        for fact in file.facts {
            let statement = fact.statement.trim();
            if statement.is_empty() || statement.chars().count() > 4_000 {
                return Err("Empty or oversized extracted fact".into());
            }
            // The model supplies a locator, never the authoritative evidence.
            // Rust copies the matching bytes from the original source window.
            // Keep accepting evidence_quote from earlier model responses.
            let quote = fact
                .source_anchor
                .as_deref()
                .and_then(|anchor| resolve_source_quote(source, anchor))
                .filter(|matched| overlapping_match_offsets(source, matched).nth(1).is_none())
                .or_else(|| {
                    fact.evidence_quote
                        .as_deref()
                        .and_then(|quote| resolve_source_quote(source, quote))
                });
            entries.push((statement.to_owned(), quote));
        }
        result.push((file.path, entries));
    }
    Ok(result)
}

// A segment locator proves that source text exists, not that the model's
// assertion is semantically supported. Always require the later fact audit.
/// Retain each distinct source occurrence while preserving checkpoint fields.
fn retain_evidence_occurrence(fact: &mut SourceFact, occurrence: FactEvidenceOccurrence) {
    if !fact.evidence_occurrences.contains(&occurrence) {
        fact.evidence_occurrences.push(occurrence);
    }
}

fn record_segmented_facts(
    facts: &mut BTreeMap<String, Vec<SourceFact>>,
    path: &str,
    entries: Vec<(String, Option<String>)>,
    chunk: usize,
    start_line: usize,
    end_line: usize,
) {
    let destination = facts.entry(path.to_owned()).or_default();
    for (statement, quote) in entries {
        if let Some(existing) = destination
            .iter_mut()
            .find(|fact| fact.statement == statement)
        {
            let occurrence = FactEvidenceOccurrence {
                source_chunk: chunk,
                start_line,
                end_line,
                evidence_quote: quote.clone(),
                source_byte_offset: None,
            };
            retain_evidence_occurrence(existing, occurrence);
            // A later source locator may replace a missing one, but never
            // silently turn an unreviewed assertion into a supported fact.
            if existing.evidence_quote.is_none()
                && let Some(quote) = quote
            {
                existing.evidence_quote = Some(quote);
                existing.source_chunk = chunk;
                existing.start_line = start_line;
                existing.end_line = end_line;
                existing.source_byte_offset = None;
                existing.review = FactReview::Pending;
            }
            continue;
        }
        destination.push(SourceFact {
            statement,
            source_chunk: chunk,
            start_line,
            end_line,
            source_byte_offset: None,
            evidence_occurrences: vec![FactEvidenceOccurrence {
                source_chunk: chunk,
                start_line,
                end_line,
                evidence_quote: quote.clone(),
                source_byte_offset: None,
            }],
            evidence_quote: quote,
            review: FactReview::Pending,
        });
    }
}

#[cfg(test)]
fn record_verified_facts(
    facts: &mut BTreeMap<String, Vec<SourceFact>>,
    path: &str,
    entries: Vec<(String, Option<String>)>,
    chunk: usize,
    start_line: usize,
    end_line: usize,
) {
    let destination = facts.entry(path.to_owned()).or_default();
    for (statement, quote) in entries {
        if let Some(existing) = destination
            .iter_mut()
            .find(|fact| fact.statement == statement)
        {
            if existing.review != FactReview::Supported
                && let Some(quote) = quote
            {
                existing.evidence_quote = Some(quote);
                existing.review = FactReview::Supported;
                // The accepted evidence belongs to this window, not to the
                // earlier occurrence of the same unsupported assertion.
                existing.source_chunk = chunk;
                existing.start_line = start_line;
                existing.end_line = end_line;
                existing.source_byte_offset = None;
            }
            continue;
        }
        let review = if quote.is_some() {
            FactReview::Supported
        } else {
            FactReview::Unresolved
        };
        destination.push(SourceFact {
            statement,
            source_chunk: chunk,
            start_line,
            end_line,
            evidence_quote: quote,
            source_byte_offset: None,
            evidence_occurrences: Vec::new(),
            review,
        });
    }
}

#[cfg(test)]
fn record_source_facts(
    facts: &mut BTreeMap<String, Vec<SourceFact>>,
    path: &str,
    fragment: &str,
    chunk: usize,
    start_line: usize,
    end_line: usize,
) {
    let entries = facts.entry(path.to_owned()).or_default();
    for statement in markdown_blocks(fragment) {
        if !entries.iter().any(|fact| fact.statement == statement) {
            entries.push(SourceFact {
                statement,
                source_chunk: chunk,
                start_line,
                end_line,
                evidence_quote: None,
                source_byte_offset: None,
                evidence_occurrences: Vec::new(),
                review: FactReview::Pending,
            });
        }
    }
}

/// Record a P4 occurrence with its precise source position, not the full
/// overlapping window line range. Keep older checkpoint fields compatible.
fn record_positioned_candidate_fact(
    facts: &mut BTreeMap<String, Vec<SourceFact>>,
    path: &str,
    statement: String,
    quote: String,
    source_chunk: usize,
    part: &Chunk,
    offset: Option<usize>,
) {
    let (start_line, end_line) = if let Some(offset) = offset {
        let prefix = &part.text[..offset];
        let start_line = part.start_line + prefix.bytes().filter(|b| *b == b'\n').count();
        let end_line = start_line + quote.bytes().filter(|b| *b == b'\n').count()
            - usize::from(quote.ends_with('\n'));
        (start_line, end_line.max(start_line))
    } else {
        (part.start_line, part.end_line)
    };
    let occurrence = FactEvidenceOccurrence {
        source_chunk,
        start_line,
        end_line,
        evidence_quote: Some(quote.clone()),
        source_byte_offset: offset,
    };
    let destination = facts.entry(path.to_owned()).or_default();
    if let Some(existing) = destination
        .iter_mut()
        .find(|fact| fact.statement == statement)
    {
        // Exact position is part of occurrence identity: two quotes on the
        // same line must not overwrite each other's source byte offsets.
        retain_evidence_occurrence(existing, occurrence);
        if existing.evidence_quote.is_none() {
            existing.evidence_quote = Some(quote);
            existing.source_chunk = source_chunk;
            existing.start_line = start_line;
            existing.end_line = end_line;
            existing.source_byte_offset = offset;
            existing.review = FactReview::Pending;
        }
        return;
    }
    destination.push(SourceFact {
        statement,
        source_chunk,
        start_line,
        end_line,
        evidence_quote: Some(quote),
        source_byte_offset: offset,
        evidence_occurrences: vec![occurrence],
        review: FactReview::Pending,
    });
}

/// A reviewed assertion may only be reused for the exact same positioned
/// occurrence. Legacy window-only locations deliberately cannot share reviews.
fn same_source_occurrence_for_audit(previous: &SourceFact, current: &SourceFact) -> bool {
    current.source_byte_offset.is_some()
        && previous.source_byte_offset == current.source_byte_offset
        && previous.source_chunk == current.source_chunk
        && previous.statement == current.statement
        && previous.review != FactReview::Pending
}

fn render_source_facts(facts: &[SourceFact]) -> String {
    facts
        .iter()
        .map(|fact| fact.statement.as_str())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Derive a canonical identity only from an explicit command/message token.
/// An arbitrary descriptive filename is never treated as an identity.
fn canonical_message_path(path: &str, fragment: &str) -> Result<String, String> {
    if !path.starts_with("messages/") {
        return Ok(path.to_owned());
    }
    if let Some(identifier) = encoded_message_identifier(path) {
        return Ok(encoded_message_path(&identifier));
    }
    let slug = path
        .strip_prefix("messages/")
        .and_then(|name| name.strip_suffix(".md"))
        .unwrap_or("");
    // Preserve an already resolved case-sensitive identity. Never collapse
    // messages/upper_a.md into messages/a.md during checkpoint merging.
    let filename_identity = if let Some(letter) = slug.strip_prefix("upper_") {
        (letter.len() == 1 && letter.bytes().all(|b| b.is_ascii_lowercase()))
            .then(|| letter.as_bytes()[0].to_ascii_uppercase())
    } else if slug.len() == 1 && slug.bytes().all(|b| b.is_ascii_lowercase()) {
        Some(slug.as_bytes()[0])
    } else {
        ["_message", "_command"].iter().find_map(|suffix| {
            let letter = slug.strip_suffix(suffix)?;
            (letter.len() == 1 && letter.bytes().all(|b| b.is_ascii_lowercase()))
                .then(|| letter.as_bytes()[0])
        })
    };
    let mut heading_identity: Option<u8> = None;
    for line in fragment.lines().take(12) {
        let trimmed = line.trim();
        if !trimmed.starts_with('#') {
            continue;
        }
        let heading = trimmed.trim_start_matches('#').trim();
        for prefix in ["message ", "command ", "message: ", "command: "] {
            if heading
                .get(..prefix.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
            {
                let token = heading[prefix.len()..]
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_matches(|c: char| !c.is_ascii_alphanumeric());
                if token.len() == 1 && token.as_bytes()[0].is_ascii_alphabetic() {
                    let letter = token.as_bytes()[0];
                    if heading_identity.is_some_and(|old| old != letter) {
                        return Err(format!("Conflicting message headings in {path}"));
                    }
                    heading_identity = Some(letter);
                }
                break;
            }
        }
    }
    if let (Some(filename), Some(heading)) = (filename_identity, heading_identity)
        && filename != heading
    {
        return Err(format!(
            "Conflicting message identity in {path}: filename {}, heading {}",
            filename as char, heading as char
        ));
    }
    match filename_identity.or(heading_identity) {
        Some(identity) if identity.is_ascii_uppercase() => Ok(format!(
            "messages/upper_{}.md",
            (identity as char).to_ascii_lowercase()
        )),
        Some(identity) => Ok(format!("messages/{}.md", identity as char)),
        None => Ok(path.to_owned()),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AuditCheckpoint {
    pass: usize,
    file_index: usize,
}

/// Stable fingerprint of the source and the prompt/configuration affecting extraction.
/// This detects accidental changes between runs without requiring another dependency.
fn extraction_fingerprint(source: &str, prompts: &[&str]) -> String {
    let mut hash = 0xcbf29ce484222325_u64;
    for bytes in std::iter::once(source.as_bytes()).chain(prompts.iter().map(|p| p.as_bytes())) {
        for byte in (bytes.len() as u64)
            .to_le_bytes()
            .iter()
            .chain(bytes.iter())
        {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    format!("{hash:016x}")
}

/// Export the unverified inventory without overwriting any existing artifact.
/// This is deliberately independent of checkpoint and message publication.
fn export_parameter_inventory(path: &Path, facts: &[impl Serialize]) -> Result<(), String> {
    use std::io::Write;
    let data = serde_json::to_vec_pretty(facts)
        .map_err(|err| format!("Cannot serialize parameter inventory: {err}"))?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|err| {
            format!(
                "Cannot create parameter inventory {}: {err}",
                path.display()
            )
        })?;
    file.write_all(&data)
        .and_then(|_| file.write_all(b"\n"))
        .map_err(|err| format!("Cannot write parameter inventory {}: {err}", path.display()))
}

#[cfg(test)]
#[path = "../../tests/workflows/chunked_transform_parameter_inventory_export_tests.rs"]
mod parameter_inventory_export_tests;
fn checkpoint_path(output: &Path) -> PathBuf {
    output.with_extension("v10.checkpoint.json")
}

/// Atomically replace a complete checkpoint; never save a half-merged chunk.
fn save_checkpoint(path: &Path, checkpoint: &ExtractionCheckpoint) -> Result<(), String> {
    let tmp = path.with_extension("checkpoint.tmp");
    let content = serde_json::to_vec_pretty(checkpoint)
        .map_err(|err| format!("Cannot serialize extraction checkpoint: {err}"))?;
    fs::write(&tmp, content).map_err(|err| format!("Cannot write checkpoint: {err}"))?;
    fs::rename(&tmp, path).map_err(|err| format!("Cannot publish checkpoint: {err}"))
}

fn load_checkpoint(
    path: &Path,
    fingerprint: &str,
    total_chunks: usize,
) -> Result<Option<ExtractionCheckpoint>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let data = fs::read(path).map_err(|err| format!("Cannot read checkpoint: {err}"))?;
    let checkpoint: ExtractionCheckpoint = serde_json::from_slice(&data)
        .map_err(|err| format!("Invalid extraction checkpoint: {err}"))?;
    if checkpoint.version != CHECKPOINT_VERSION
        || !matches!(checkpoint.identity_projection_version, 0 | 3)
        || checkpoint.source_fingerprint != fingerprint
        || checkpoint.next_chunk > total_chunks
        || checkpoint.coverage_next_chunk > checkpoint.next_chunk
        || checkpoint
            .recovery_chunk
            .is_some_and(|index| index != checkpoint.next_chunk || index >= total_chunks)
        || (checkpoint.recovery_chunk.is_none()
            && (!checkpoint.recovery_pending.is_empty()
                || !checkpoint.recovery_records.is_empty()
                || !checkpoint.recovery_candidates.is_empty()))
        || checkpoint.files.keys().any(|path| !valid_spec_path(path))
        || checkpoint.source_windows.iter().any(|(path, indices)| {
            !valid_spec_path(path) || indices.iter().any(|index| *index >= total_chunks)
        })
        || checkpoint.audit.as_ref().is_some_and(|audit| {
            checkpoint.next_chunk != total_chunks
                || audit.pass > AUDIT_VERIFICATION_PASS
                || audit.file_index > checkpoint.files.len()
        })
    {
        return Err(format!(
            "Checkpoint {} does not match the current source or workflow; move or delete it to restart",
            path.display()
        ));
    }
    Ok(Some(checkpoint))
}

/// Normalize a model's audit decision. The extraction empty marker means
/// that the evidence supplies no message definitions requiring a revision.
pub fn parse_audit_decision(response: &str) -> Result<bool, String> {
    let decision = response.trim();
    match decision {
        "UNCHANGED" | "NO_MESSAGE_DEFINITIONS" | "=== NO_MESSAGE_DEFINITIONS ===" => Ok(false),
        "REVISE" => Ok(true),
        _ => Err(format!("Invalid audit decision: {decision}")),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Chunk {
    /// Absolute byte position in the normalized document.
    pub start_byte: usize,
    pub start_line: usize,
    pub end_line: usize,
    pub text: String,
}

/// Create overlapping character windows without interpreting the source format.
/// All boundaries are valid UTF-8 boundaries; the final window is not padded.
/// Line ranges are informational, and can overlap between adjacent windows.
pub fn chunks(source: &str, limit: usize) -> Vec<Chunk> {
    if source.is_empty() || limit == 0 {
        return Vec::new();
    }

    // For tiny test budgets, preserve forward progress as well.
    let overlap = CHUNK_OVERLAP_CHARS.min(limit.saturating_sub(1));
    let offsets: Vec<usize> = source
        .char_indices()
        .map(|(byte_offset, _)| byte_offset)
        .chain(std::iter::once(source.len()))
        .collect();
    let character_count = offsets.len() - 1;
    let mut result = Vec::new();
    let mut start = 0;

    loop {
        let end = (start + limit).min(character_count);
        let start_byte = offsets[start];
        let end_byte = offsets[end];
        let start_line = 1 + source[..start_byte]
            .bytes()
            .filter(|byte| *byte == b'\n')
            .count();
        let text = &source[start_byte..end_byte];
        let newlines = text.bytes().filter(|byte| *byte == b'\n').count();
        let end_line = start_line + newlines - usize::from(text.ends_with('\n'));
        result.push(Chunk {
            start_byte,
            start_line,
            end_line,
            text: text.to_owned(),
        });
        if end == character_count {
            break;
        }
        start = end - overlap;
    }

    result
}

/// Recovery-only windows use a smaller overlap than primary chunks to ensure
/// subdivision actually reduces the amount of work and always makes progress.
fn recovery_chunks(source: &str, limit: usize) -> Vec<String> {
    let offsets: Vec<usize> = source
        .char_indices()
        .map(|(offset, _)| offset)
        .chain(std::iter::once(source.len()))
        .collect();
    let total = offsets.len() - 1;
    let overlap = (limit / 4).min(256);
    let mut start = 0;
    let mut result = Vec::new();
    while start < total {
        let end = (start + limit).min(total);
        result.push(source[offsets[start]..offsets[end]].to_owned());
        if end == total {
            break;
        }
        start = end - overlap;
    }
    result
}

/// Coverage may only discover message specifications, never rewrite shared files.
pub fn coverage_message_path(path: &str) -> bool {
    path.starts_with("messages/") && valid_spec_path(path)
}

/// Split Markdown on blank lines outside fenced examples. A table or fenced
/// example stays intact; no semantic interpretation of protocol data occurs.
fn markdown_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current = String::new();
    let mut fence: Option<(char, usize)> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        let marker = trimmed.chars().next().filter(|c| *c == '`' || *c == '~');
        if let Some(marker) = marker {
            let count = trimmed.chars().take_while(|c| *c == marker).count();
            if count >= 3 {
                match fence {
                    None => fence = Some((marker, count)),
                    Some((open, length)) if open == marker && count >= length => fence = None,
                    _ => {}
                }
            }
        }
        if fence.is_none() && line.trim().is_empty() {
            if !current.trim().is_empty() {
                blocks.push(current.trim().to_owned());
                current.clear();
            }
        } else {
            if !current.is_empty() {
                current.push('\n');
            }
            current.push_str(line);
        }
    }
    if !current.trim().is_empty() {
        blocks.push(current.trim().to_owned());
    }
    blocks
}

/// Deterministically consolidate identical reviewed Markdown blocks. Different
/// statements, including contradictions, remain available for the audit.
pub fn append_reviewed_fragment(existing: &str, fragment: &str) -> String {
    let new_fragment = fragment.trim();
    if new_fragment.is_empty() || existing.trim() == new_fragment {
        return existing.to_owned();
    }
    let existing_blocks = markdown_blocks(existing);
    let mut seen: std::collections::BTreeSet<String> = existing_blocks.into_iter().collect();
    let mut additions = Vec::new();
    for block in markdown_blocks(new_fragment) {
        if !seen.insert(block.clone()) {
            continue;
        }
        additions.push(block);
    }
    if additions.is_empty() {
        existing.to_owned()
    } else {
        format!("{existing}\n\n{}", additions.join("\n\n"))
    }
}

/// A merge may add reviewed facts, but must not silently rewrite existing facts.
pub fn merge_preserves_existing(existing: &str, merged: &str) -> bool {
    !merged.trim().is_empty() && merged.contains(existing.trim())
}

/// A narrowly scoped audit edit; the quote must occur in the supplied evidence.
#[derive(Debug, Deserialize)]
struct AuditEdit {
    evidence_quote: String,
    old_text: String,
    new_text: String,
}

pub fn apply_audit_edit(existing: &str, evidence: &str, response: &str) -> Result<String, String> {
    let trimmed = response.trim();
    // Accept only a complete outer fence. The shared filter also extracts
    // embedded JSON blocks from prose, which is too permissive for audit edits.
    if trimmed.starts_with("```") {
        if !trimmed.ends_with("```") {
            return Err("Unclosed audit edit JSON fence or trailing commentary".into());
        }
        let Some((opening, body)) = trimmed.split_once('\n') else {
            return Err("Missing audit edit JSON body".into());
        };
        if opening != "```json" && opening != "```" {
            return Err("Unexpected audit edit fence language".into());
        }
        let inner = body
            .strip_suffix("```")
            .expect("closing fence checked above");
        if inner.contains("```") {
            return Err("Nested audit edit fences are not allowed".into());
        }
    } else if trimmed.contains("```") {
        return Err("Audit edit contains a non-outer code fence".into());
    }
    let normalized = strip_code_fences(trimmed);
    let edit: AuditEdit = serde_json::from_str(&normalized)
        .map_err(|err| format!("Invalid audit edit JSON: {err}"))?;
    let quote = edit.evidence_quote.trim();
    if quote.chars().count() < 12 || !evidence.contains(quote) {
        return Err("Audit edit has no substantial verbatim quote in evidence".into());
    }
    if edit.old_text.is_empty() || edit.new_text.is_empty() {
        return Err("Audit edit must replace nonempty text with nonempty text".into());
    }
    if existing.matches(&edit.old_text).count() != 1 {
        return Err("Audit edit old_text must occur exactly once in specification".into());
    }
    if edit.old_text == edit.new_text {
        return Err("Audit edit makes no change".into());
    }
    Ok(existing.replacen(&edit.old_text, &edit.new_text, 1))
}

const EMPTY_MARKER: &str = "NO_MESSAGE_DEFINITIONS";

/// Internal workflow envelopes are never protocol facts.
fn internal_workflow_marker(line: &str) -> bool {
    matches!(
        line.trim(),
        "=== CONTEXT ==="
            | "=== EXISTING SPECIFICATION ==="
            | "=== NEW REVIEWED FRAGMENT ==="
            | "=== CONSOLIDATED SPECIFICATION ==="
            | "=== SOURCE ==="
            | "=== EVIDENCE ==="
            | "=== PROPOSED EDIT ==="
    )
}

/// Parse the model's explicitly delimited Markdown file fragments. No source
/// format parsing is involved: this is solely the controlled response format.
pub fn parse_file_records(response: &str) -> Result<Vec<(String, String)>, String> {
    let trimmed = response.trim();
    if matches!(trimmed, EMPTY_MARKER | "=== NO_MESSAGE_DEFINITIONS ===") {
        return Ok(Vec::new());
    }

    let mut records = Vec::new();
    let mut current_path: Option<String> = None;
    let mut content = String::new();
    let mut fenced = false;
    for line in response.lines() {
        let line = line.trim_end();
        let stripped = line.trim();
        // Models sometimes wrap each Markdown record body in a code fence.
        // Only discard fences at the edges; retain actual fenced examples
        // within a specification.
        if current_path.is_some() && stripped.starts_with("```") {
            if !fenced && content.trim().is_empty() {
                fenced = true;
                continue;
            }
            if fenced {
                fenced = false;
                continue;
            }
        }
        if let Some(path) = stripped
            .strip_prefix("=== FILE: ")
            .and_then(|s| s.strip_suffix(" ==="))
        {
            if current_path.is_some() {
                return Err("Nested FILE record in model response".into());
            }
            if !valid_spec_path(path) {
                return Err(format!(
                    "Invalid specification path in model response: {path}"
                ));
            }
            current_path = Some(path.to_owned());
            content.clear();
            fenced = false;
        } else if stripped == "=== END FILE ===" {
            let path = current_path.take().ok_or("END FILE without FILE")?;
            if content.trim().is_empty() {
                return Err(format!("Empty specification fragment: {path}"));
            }
            records.push((path, content.trim().to_owned()));
            content.clear();
            fenced = false;
        } else if current_path.is_some() {
            // Internal LLM prompt/merge envelopes must never become published
            // protocol content. They indicate a contaminated model response.
            if internal_workflow_marker(stripped) {
                return Err(format!(
                    "Model leaked internal workflow marker into specification: {stripped}"
                ));
            }
            // A marker inside a Markdown specification is not a control token.
            // Reject it instead of silently accepting a contradictory record.
            if matches!(stripped, EMPTY_MARKER | "=== NO_MESSAGE_DEFINITIONS ===") {
                return Err("Empty marker inside FILE record".into());
            }
            content.push_str(line);
            content.push('\n');
        } else if matches!(stripped, EMPTY_MARKER | "=== NO_MESSAGE_DEFINITIONS ===") {
            // An extra marker after otherwise complete records is model
            // commentary, not a request to discard the already parsed facts.
            if records.is_empty() {
                return Err("Empty marker combined with other text".into());
            }
        } else if stripped.starts_with("```") || stripped.is_empty() {
            // Tolerate an outer Markdown fence around the record exchange.
        } else if records.is_empty() && !stripped.starts_with("===") {
            // Tolerate an introductory sentence before the first FILE marker.
        } else if !stripped.starts_with("===") {
            // Tolerate a closing explanatory sentence after complete records.
        } else {
            return Err(format!(
                "Unexpected text outside FILE records: {}",
                line.chars().take(160).collect::<String>()
            ));
        }
    }
    if current_path.is_some() {
        return Err("Unclosed FILE record in model response".into());
    }
    if records.is_empty() {
        return Err("Model returned neither file records nor the empty marker".into());
    }
    Ok(records)
}

// Interpret model destinations without treating a proposed name as evidence.
fn explicit_message_destination(path: &str, identifier: &str) -> Option<String> {
    if identifier.is_empty() {
        return None;
    }
    let encoded = encoded_message_path(identifier);
    let raw_matches = !identifier.contains(['/', '\\'])
        && path
            .strip_prefix("messages/")
            .and_then(|s| s.strip_suffix(".md"))
            == Some(identifier);
    (path == "messages/" || path == encoded || raw_matches).then_some(encoded)
}

pub fn valid_spec_path(path: &str) -> bool {
    if matches!(path, "general.md" | "infrastructure.md") {
        return true;
    }
    let Some(slug) = path
        .strip_prefix("messages/")
        .and_then(|s| s.strip_suffix(".md"))
    else {
        return false;
    };
    if slug.starts_with("id_") {
        return encoded_message_identifier(path).is_some();
    }
    !slug.is_empty()
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// The output is a deterministic JSON projection of the canonical facts.
/// Source facts may still contain Markdown-formatted statements from the LLM.
#[derive(Serialize)]
struct JsonSpecification<'a> {
    schema_version: u32,
    name: &'a str,
    facts: &'a [SourceFact],
    source_windows: Vec<usize>,
    verification: &'static str,
}

#[derive(Serialize)]
struct JsonManifest<'a> {
    schema_version: u32,
    source: String,
    verification: &'static str,
    files: Vec<String>,
    facts_file: &'a str,
    quality_file: &'a str,
}

/// Stage JSON output in a sibling directory and publish it atomically.
fn write_spec_directory(
    output: &Path,
    files: &BTreeMap<String, String>,
    source: &Path,
    unverified: bool,
    source_windows: &BTreeMap<String, Vec<usize>>,
    facts: &BTreeMap<String, Vec<SourceFact>>,
) -> Result<(), String> {
    if output.exists() {
        return Err(format!(
            "Output directory already exists: {}",
            output.display()
        ));
    }
    let name = output
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Invalid output directory name")?;
    let stage = output.with_file_name(format!(".{name}.tmp-{}", std::process::id()));
    fs::create_dir(&stage).map_err(|e| format!("Cannot stage output: {e}"))?;
    let result = (|| {
        fs::create_dir(stage.join("messages")).map_err(|e| e.to_string())?;
        let mut output_paths = Vec::new();
        for path in files.keys() {
            if !valid_spec_path(path) {
                return Err(format!("Invalid specification path: {path}"));
            }
            let json_path = path
                .strip_suffix(".md")
                .ok_or_else(|| format!("Invalid specification extension: {path}"))?
                .to_owned()
                + ".json";
            let entries = facts.get(path).map(Vec::as_slice).unwrap_or(&[]);
            let mut windows = source_windows.get(path).cloned().unwrap_or_default();
            windows.sort_unstable();
            windows.dedup();
            let verification = if entries
                .iter()
                .any(|fact| fact.review != FactReview::Supported)
            {
                "unresolved"
            } else if entries.is_empty() {
                "no_facts"
            } else {
                "supported_quotes"
            };
            let document = JsonSpecification {
                schema_version: 1,
                name: path.strip_suffix(".md").unwrap_or(path),
                facts: entries,
                source_windows: windows.into_iter().map(|i| i + 1).collect(),
                verification,
            };
            let bytes = serde_json::to_vec_pretty(&document)
                .map_err(|e| format!("Cannot serialize {json_path}: {e}"))?;
            fs::write(stage.join(&json_path), bytes)
                .map_err(|e| format!("Cannot write {json_path}: {e}"))?;
            output_paths.push(json_path);
        }
        let fact_json =
            serde_json::to_vec_pretty(facts).map_err(|e| format!("Cannot serialize facts: {e}"))?;
        fs::write(stage.join("facts.json"), fact_json)
            .map_err(|e| format!("Cannot write facts.json: {e}"))?;
        // Publish diagnostics alongside facts, without changing review statuses.
        let findings = extraction_quality::diagnose(facts);
        let quality_json = serde_json::to_vec_pretty(&findings)
            .map_err(|e| format!("Cannot serialize quality diagnostics: {e}"))?;
        fs::write(stage.join("quality.json"), quality_json)
            .map_err(|e| format!("Cannot write quality.json: {e}"))?;
        let manifest = JsonManifest {
            schema_version: 1,
            source: source.display().to_string(),
            verification: if unverified { "unverified" } else { "reviewed" },
            files: output_paths,
            facts_file: "facts.json",
            quality_file: "quality.json",
        };
        let manifest_json = serde_json::to_vec_pretty(&manifest)
            .map_err(|e| format!("Cannot serialize manifest: {e}"))?;
        fs::write(stage.join("manifest.json"), manifest_json)
            .map_err(|e| format!("Cannot write manifest.json: {e}"))?;
        fs::rename(&stage, output).map_err(|e| format!("Cannot publish output: {e}"))
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&stage);
    }
    result
}

// The runtime prompt contracts are fingerprinted together with the source.
const JSON_EXTRACT_PROMPT: &str = r#"Extract concise atomic protocol facts from numbered SOURCE segments. Return exactly one JSON object: {"files":[{"path":"general.md","facts":[{"statement":"short assertion","segment_id":"S1"}]}]}. Allowed paths: general.md, infrastructure.md, messages/. For messages/ include an identifier field containing the exact declared identifier. For a messages/ file, include "identity_segment_id":"S2" ONLY when a local SOURCE segment explicitly declares its message name. If the declaration is in another chunk, omit identity_segment_id; the workflow verifies identity against the full document. Every fact must cite one supporting segment_id. Never invent IDs. Put identity_segment_id ONLY on each file, NEVER inside facts. Preserve the exact spelling of declared identifiers. Distinguish identifiers that differ in case. Return the identifier verbatim; Rust constructs the output filename. Never lowercase the identifier itself. A filename is not evidence of identity. Omit unsupported facts. Empty: {"files":[]}. No copied quotes, Markdown fences or commentary."#;
const JSON_COVERAGE_PROMPT: &str = r#"Independently discover missing protocol messages from numbered SOURCE segments. Return exactly one JSON object: {"files":[{"path":"messages/","identifier":"exact declared identifier","identity_segment_id":"S1","facts":[{"statement":"short atomic assertion","segment_id":"S2"}]}]}. Empty: {"files":[]}. Include identity_segment_id only when a local SOURCE segment explicitly declares the message, not merely mentions it. Omit it when the declaration is elsewhere; the workflow validates the identity against the full document. Use existing segment IDs only. Put identity_segment_id ONLY on each file, NEVER inside facts. Preserve declared identifier spelling and case. Return the identifier verbatim; Rust constructs the output filename. Never combine facts of distinct identities. Derive declarations from the supplied source rather than assuming a particular identifier syntax. No general.md, infrastructure.md, copied quotes, Markdown or commentary."#;

pub struct ChunkedTransformWorkflow<'a> {
    llm_call: LlmCall<'a>,
    projdir: &'a Path,
    task_args: Vec<String>,
}

impl<'a> ChunkedTransformWorkflow<'a> {
    pub fn new(llm_call: LlmCall<'a>, projdir: &'a Path, task_args: &[String]) -> Self {
        Self {
            llm_call,
            projdir,
            task_args: task_args.to_vec(),
        }
    }

    fn paths(&self) -> Result<(PathBuf, PathBuf), String> {
        if self.task_args.len() != 1 {
            return Err(
                "extract_message_tables requires exactly one input .md or .txt path after -a"
                    .into(),
            );
        }
        let path = self.projdir.join(&self.task_args[0]);
        let input = path
            .canonicalize()
            .map_err(|err| format!("Cannot open {}: {err}", path.display()))?;
        let root = self.projdir.canonicalize().map_err(|err| err.to_string())?;
        if !input.starts_with(&root) {
            return Err("Input must be inside the project directory".into());
        }
        if !matches!(
            input.extension().and_then(|ext| ext.to_str()),
            Some("md" | "txt")
        ) {
            return Err("Input must be a .md or .txt file".into());
        }
        let stem = input
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or("Input filename is not valid UTF-8")?;
        let output = input.with_file_name(format!("{stem}_messages-json"));
        if output == input {
            return Err("Output would overwrite input".into());
        }
        Ok((input, output))
    }
}

impl Workflow for ChunkedTransformWorkflow<'_> {
    fn execute(&self) -> WorkflowResult {
        let read_flag = |name: &str, default: bool| -> Result<bool, String> {
            let result = match std::env::var(name) {
                Ok(value) => crate::utils::stringutils::parse_optional_bool(Some(&value)),
                Err(std::env::VarError::NotPresent) => Ok(default),
                Err(err) => Err(err.to_string()),
            };
            result.map_err(|err| format!("{name}: {err}"))
        };
        let aifix_identity_replay = match read_flag("AIFIX_IDENTITY_REPLAY", false) {
            Ok(enabled) => enabled,
            Err(err) => return WorkflowResult::Error(err),
        };
        let aifix_semantic_verify = match read_flag("AIFIX_SEMANTIC_VERIFY", !aifix_identity_replay)
        {
            Ok(enabled) => enabled,
            Err(err) => return WorkflowResult::Error(err),
        };
        let aifix_assertion_verify =
            match read_flag("AIFIX_ASSERTION_VERIFY", !aifix_identity_replay) {
                Ok(enabled) => enabled,
                Err(err) => return WorkflowResult::Error(err),
            };
        let aifix_relation_extract =
            match read_flag("AIFIX_RELATION_EXTRACT", !aifix_identity_replay) {
                Ok(enabled) => enabled,
                Err(err) => return WorkflowResult::Error(err),
            };
        let aifix_llm_table_roles = match read_flag("AIFIX_LLM_TABLE_ROLES", !aifix_identity_replay)
        {
            Ok(enabled) => enabled,
            Err(err) => return WorkflowResult::Error(err),
        };
        let aifix_llm_structure = match read_flag("AIFIX_LLM_STRUCTURE", !aifix_identity_replay) {
            Ok(enabled) => enabled,
            Err(err) => return WorkflowResult::Error(err),
        };
        let aifix_export_parameter_inventory =
            match read_flag("AIFIX_EXPORT_PARAMETER_INVENTORY", false) {
                Ok(enabled) => enabled,
                Err(err) => return WorkflowResult::Error(err),
            };
        let aifix_structure_llm_replay = match read_flag("AIFIX_STRUCTURE_LLM_REPLAY", false) {
            Ok(enabled) => enabled,
            Err(err) => return WorkflowResult::Error(err),
        };
        let audit_output = std::env::var("AIFIX_COVERAGE_AUDIT_JSON")
            .unwrap_or_else(|_| "coverage-audit.json".to_owned());
        let (input, output) = match self.paths() {
            Ok(paths) => paths,
            Err(err) => return WorkflowResult::Error(err),
        };
        let source = match fs::read_to_string(&input) {
            Ok(source) => source,
            Err(err) => {
                return WorkflowResult::Error(format!("Cannot read {}: {err}", input.display()));
            }
        };
        // Parse the complete source before any destructive normalization or
        // chunking. This is the authoritative observation of original HTML
        // table rows and their byte spans. Normalized offsets are a separate
        // coordinate space and must not be confused with these source spans.
        let source_analysis = simplelexer::tablelexer::DocumentAnalysis::parse(&source);
        let source_table_count = source_analysis
            .blocks
            .iter()
            .filter(|block| matches!(block, simplelexer::tablelexer::DocumentChunk::Table(_)))
            .count();
        let pre_normalized = mask_opaque_lines(&mask_embedded_data_uris(&source));
        let normalized_tables = simplelexer::tablelexer::normalize_table_text(&pre_normalized);
        let masked_source = normalized_tables.text.clone();
        let row_mappings = normalized_tables.rows.clone();
        // Advisory only: each stage has its own byte coordinate space.
        let integrity_stages: Vec<_> = [
            ("original", source.as_str()),
            ("pre_normalized", pre_normalized.as_str()),
            ("normalized_masked_source", masked_source.as_str()),
        ].into_iter().map(|(stage, text)| {
            let issues: Vec<_> = crate::utils::stringutils::encoded_angle_issues(text)
                .into_iter().map(|(start, end, kind)| serde_json::json!({
                    "start": start, "end": end, "kind": kind,
                    "line": crate::utils::stringutils::line_index_at_byte_offset(text, start).map(|line| line + 1),
                })).collect();
            println!("## [CHUNKED] DOCUMENT INTEGRITY: stage={stage} findings={} (advisory)", issues.len());
            serde_json::json!({"coordinate_space": stage, "issues": issues})
        }).collect();
        {
            let path = &audit_output;
            let report = serde_json::json!({
                "schema_version": 1, "diagnostic_only": true, "stages": integrity_stages
            });
            if let Err(err) = fs::write(
                format!("{path}.document-integrity.json"),
                report.to_string(),
            ) {
                return WorkflowResult::Error(format!(
                    "Cannot write document integrity report: {err}"
                ));
            }
        }
        // The normalized view is retained for legacy evidence and checkpoints.
        // Its byte spans are NOT interchangeable with source_analysis spans.
        let table_analysis = simplelexer::tablelexer::DocumentAnalysis::parse(&masked_source);
        let continuation_candidates = table_context::delimiter_continuation_candidates(
            &table_analysis,
            &source_analysis,
            &normalized_tables,
            &pre_normalized,
        );
        println!(
            "## [CHUNKED] DELIMITER CONTINUATIONS: candidates={} (advisory)",
            continuation_candidates.len()
        );
        {
            let path = &audit_output;
            let report = serde_json::json!({
                "schema_version": 1, "diagnostic_only": true,
                "coordinate_space": "normalized_masked_source",
                "candidates": continuation_candidates
            });
            if let Err(err) = fs::write(
                format!("{path}.delimiter-continuations.json"),
                report.to_string(),
            ) {
                return WorkflowResult::Error(format!(
                    "Cannot write delimiter continuation report: {err}"
                ));
            }
        }
        let identity_context = message_identity::DocumentIdentityContext {
            document: &masked_source,
            analysis: &table_analysis,
            original: &source,
            pre_normalized: &pre_normalized,
            original_analysis: &source_analysis,
            row_spans: &row_mappings,
        };
        println!(
            "## [CHUNKED] SOURCE SIMPLELEXER: source_tables={source_table_count} (parsed before normalization; source byte spans)"
        );
        let parts = chunks(&masked_source, CHUNK_CHARS);
        if parts.is_empty() {
            return WorkflowResult::Error("Input document is empty".into());
        }

        // Each review receives the original source excerpt and the draft,
        // never the entire document or an unbounded collection of drafts.
        let requirements = Tasks::ExtractMessageTables.get_prompt();
        // New checkpoint format; previous extraction checkpoints are never loaded.
        let checkpoint_output = output.with_file_name(
            output
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .replace("_messages-json", "_messages"),
        );
        let checkpoint_file = checkpoint_path(&checkpoint_output);
        let fingerprint = extraction_fingerprint(
            &source,
            &[
                requirements,
                JSON_EXTRACT_PROMPT,
                JSON_COVERAGE_PROMPT,
                "segmented-evidence-v12-deferred-candidates",
                "simplelexer-explicit-table-context-v1",
            ],
        );
        let mut checkpoint = match load_checkpoint(&checkpoint_file, &fingerprint, parts.len()) {
            Ok(Some(checkpoint)) => {
                println!(
                    "## [CHUNKED] RESUME at chunk {}/{}",
                    checkpoint.next_chunk + 1,
                    parts.len()
                );
                checkpoint
            }
            Ok(None) => ExtractionCheckpoint {
                version: CHECKPOINT_VERSION,
                source_fingerprint: fingerprint,
                next_chunk: 0,
                files: BTreeMap::new(),
                facts: BTreeMap::new(),
                source_windows: BTreeMap::new(),
                coverage_next_chunk: 0,
                unresolved_findings: false,
                audit: None,
                fact_audit_cursor: 0,
                fact_audit_version: 0,
                identity_projection_version: 0,
                recovery_chunk: None,
                recovery_pending: Vec::new(),
                recovery_records: Vec::new(),
                candidates: Vec::new(),
                recovery_candidates: Vec::new(),
            },
            Err(err) => return WorkflowResult::Error(err),
        };
        if aifix_identity_replay
            && (checkpoint.next_chunk != parts.len()
                || checkpoint.coverage_next_chunk != parts.len()
                || checkpoint.recovery_chunk.is_some()
                || !checkpoint.recovery_pending.is_empty())
        {
            return WorkflowResult::Error(
                "Identity replay requires a completed extraction and coverage checkpoint; no LLM calls were made".into(),
            );
        }
        if !aifix_identity_replay && output.exists() {
            return WorkflowResult::Error(format!(
                "Output directory already exists: {}",
                output.display()
            ));
        }
        let mut files = checkpoint.files.clone();
        for (index, part) in parts.iter().enumerate().skip(checkpoint.next_chunk) {
            if part.text.trim().is_empty() {
                checkpoint.next_chunk = index + 1;
                checkpoint.files = files.clone();
                if let Err(err) = save_checkpoint(&checkpoint_file, &checkpoint) {
                    return WorkflowResult::Error(err);
                }
                continue;
            }
            println!(
                "## [CHUNKED] EXTRACT {}/{} (lines {}-{})",
                index + 1,
                parts.len(),
                part.start_line,
                part.end_line
            );
            let json_prompt = format!("{requirements}\n\n{}", JSON_EXTRACT_PROMPT);
            // Each source window is committed only after all recovery windows succeed.
            // EOF is usually a truncated model response: retrying the identical
            // deterministic request cannot make progress. Subdivide instead.
            let mut pending = if checkpoint.recovery_chunk == Some(index) {
                VecDeque::from(checkpoint.recovery_pending.clone())
            } else {
                VecDeque::from([part.text.clone()])
            };
            let mut records: ExtractedRecords = if checkpoint.recovery_chunk == Some(index) {
                checkpoint.recovery_records.clone()
            } else {
                Vec::new()
            };
            let mut staged_candidates = if checkpoint.recovery_chunk == Some(index) {
                checkpoint.recovery_candidates.clone()
            } else {
                Vec::new()
            };
            let mut recovery_windows = 0_usize;
            while let Some(window) = pending.pop_front() {
                recovery_windows += 1;
                if recovery_windows > MAX_RECOVERY_WINDOWS {
                    return WorkflowResult::Error(format!(
                        "Chunk {} exceeded {MAX_RECOVERY_WINDOWS} recovery windows",
                        index + 1
                    ));
                }
                let preceding = preceding_extraction_context(&masked_source, part, &window);
                // Construct the source section directly. String replacement could
                // accidentally alter header metadata when it repeats source text.
                let window_context = if window == part.text {
                    format!(
                        "{preceding}SOURCE: {}\nCHUNK: {}/{}\nLINES: {}-{}\nADJACENT CHUNKS OVERLAP BY UP TO {} CHARACTERS. Do not count repeated source facts twice.\n\n=== SOURCE ===\n{}",
                        input.display(),
                        index + 1,
                        parts.len(),
                        part.start_line,
                        part.end_line,
                        CHUNK_OVERLAP_CHARS,
                        segmented_source(&window)
                    )
                } else {
                    format!(
                        "{preceding}SOURCE: {}\nCHUNK: {}/{} (recovery window)\nLINES: {}-{}\n\n=== SOURCE ===\n{}",
                        input.display(),
                        index + 1,
                        parts.len(),
                        part.start_line,
                        part.end_line,
                        segmented_source(&window)
                    )
                };
                // Recovery windows can repeat text. Only attach absolute table
                // metadata when the window has an unambiguous source position.
                let window_offset = if window == part.text {
                    Some(part.start_byte)
                } else {
                    let mut matches = overlapping_match_offsets(&part.text, &window);
                    match (matches.next(), matches.next()) {
                        (Some(offset), None) => Some(part.start_byte + offset),
                        _ => None,
                    }
                };
                let window_context = if let Some(start) = window_offset {
                    let tables =
                        table_context::table_context(&table_analysis, start, start + window.len());
                    format!("{tables}{window_context}")
                } else {
                    window_context
                };
                let response = match self.llm_call.run_text_step_limited_with_temperature(
                    &json_prompt,
                    &window_context,
                    self.llm_call.max_tokens(),
                    0.0,
                ) {
                    Ok(text) => text,
                    Err(err) => return WorkflowResult::LlmCallResult(err),
                };
                let parsed = parse_segmented_window_recoverable(&response, &window, &masked_source);
                if let Err(reason) = &parsed {
                    let normalized = strip_code_fences(response.trim());
                    let eof = serde_json::from_str::<SegmentedWindow>(&normalized)
                        .is_err_and(|err| err.is_eof());
                    println!(
                        "## [CHUNKED] EXTRACT INVALID {}/{}: source_chars={}, response_chars={}, eof={}, recovery_window={}; {}",
                        index + 1,
                        parts.len(),
                        window.chars().count(),
                        response.chars().count(),
                        eof,
                        recovery_windows,
                        reason
                    );
                }
                let parsed = match parsed {
                    Ok(found) => Ok((found, response.clone())),
                    Err(reason) => {
                        let is_eof = serde_json::from_str::<SegmentedWindow>(
                            strip_code_fences(response.trim()).trim(),
                        )
                        .is_err_and(|err| err.is_eof());
                        // A truncated response is worth one explicit compact
                        // retry before recursively splitting the source. This
                        // also applies to the smallest recovery windows, where
                        // another split is impossible.
                        {
                            println!(
                                "## [CHUNKED] EXTRACT RETRY {}/{}: {reason}",
                                index + 1,
                                parts.len()
                            );
                            let retry_prompt = if is_eof {
                                format!(
                                    "{json_prompt}\n\nPrevious JSON was truncated. Return a COMPLETE, COMPACT JSON object with a closed files array. Prefer fewer facts over incomplete JSON; do not invent or omit closing delimiters."
                                )
                            } else {
                                format!(
                                    "{json_prompt}\n\nPrevious response was invalid: {reason}. Return valid JSON only."
                                )
                            };
                            let retried =
                                match self.llm_call.run_text_step_limited_with_temperature(
                                    &retry_prompt,
                                    &window_context,
                                    self.llm_call.max_tokens(),
                                    0.0,
                                ) {
                                    Ok(text) => text,
                                    Err(err) => return WorkflowResult::LlmCallResult(err),
                                };
                            parse_segmented_window_recoverable(&retried, &window, &masked_source)
                                .map(|found| (found, retried))
                        }
                    }
                };
                match parsed {
                    Ok(((found, rejected), accepted_response)) => {
                        let next_id = staged_candidates
                            .iter()
                            .filter_map(|candidate| {
                                candidate.id.rsplit('-').next()?.parse::<usize>().ok()
                            })
                            .max()
                            .map_or(0, |last| last + 1);
                        let staged = message_identity::parse_candidates_in_parent(
                            &accepted_response,
                            &window,
                            &part.text,
                            index,
                            next_id,
                        );
                        staged_candidates.extend(staged);
                        if rejected > 0 {
                            checkpoint.unresolved_findings = true;
                            println!(
                                "## [CHUNKED] EXTRACT PARTIAL {}/{}: {rejected} invalid file entries discarded",
                                index + 1,
                                parts.len()
                            );
                        }
                        records.extend(found);
                    }
                    Err(reason) => {
                        let length = window.chars().count();
                        if length <= MIN_RECOVERY_CHARS {
                            return WorkflowResult::Error(format!(
                                "Chunk {} failed even at {length} characters: {reason}",
                                index + 1
                            ));
                        }
                        let limit = length.div_ceil(2).max(MIN_RECOVERY_CHARS);
                        let children = recovery_chunks(&window, limit);
                        if children.len() < 2 || children.iter().any(|child| child == &window) {
                            return WorkflowResult::Error(format!(
                                "Chunk {} could not be subdivided: {reason}",
                                index + 1
                            ));
                        }
                        println!(
                            "## [CHUNKED] EXTRACT SPLIT {}/{}: {length} chars -> {} windows ({reason})",
                            index + 1,
                            parts.len(),
                            children.len()
                        );
                        for child in children.into_iter().rev() {
                            pending.push_front(child);
                        }
                    }
                }
                // Persist progress after each successful subwindow or split. A
                // restart never needs to replay already verified subwindows.
                checkpoint.recovery_chunk = Some(index);
                checkpoint.recovery_pending = pending.iter().cloned().collect();
                checkpoint.recovery_records = records.clone();
                checkpoint.recovery_candidates = staged_candidates.clone();
                if let Err(err) = save_checkpoint(&checkpoint_file, &checkpoint) {
                    return WorkflowResult::Error(err);
                }
            }
            checkpoint.candidates.extend(staged_candidates);
            let unsupported = unsupported_quote_count(&records);
            if unsupported > 0 {
                println!(
                    "## [CHUNKED] EXTRACT UNRESOLVED {}/{}: {unsupported} assertions lack source quotes; retained for audit",
                    index + 1,
                    parts.len()
                );
                // The fact audit decides whether these assertions remain
                // unresolved; a missing locator alone is not a permanent warning.
            }
            for (model_path, entries) in records {
                let fragment = entries
                    .iter()
                    .map(|(statement, _)| statement.as_str())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                let path = match canonical_message_path(&model_path, &fragment) {
                    Ok(path) => path,
                    Err(reason) => {
                        println!("## [CHUNKED] IDENTITY WARNING: {reason}");
                        checkpoint.unresolved_findings = true;
                        // Do not publish facts under a disputed identity.
                        // The source window and checkpoint remain available
                        // for inspection and a corrected extraction.
                        continue;
                    }
                };
                let source_windows = checkpoint.source_windows.entry(path.clone()).or_default();
                if !source_windows.contains(&index) {
                    source_windows.push(index);
                }
                record_segmented_facts(
                    &mut checkpoint.facts,
                    &path,
                    entries,
                    index,
                    part.start_line,
                    part.end_line,
                );
                files.insert(path.clone(), render_source_facts(&checkpoint.facts[&path]));
            }
            checkpoint.recovery_chunk = None;
            checkpoint.recovery_pending.clear();
            checkpoint.recovery_records.clear();
            checkpoint.recovery_candidates.clear();
            checkpoint.next_chunk = index + 1;
            checkpoint.files = files.clone();
            if let Err(err) = save_checkpoint(&checkpoint_file, &checkpoint) {
                return WorkflowResult::Error(err);
            }
        }

        // Independent coverage sweep: every nonempty source window is checked
        // against the assembled file inventory, including windows that emitted
        // NO_MESSAGE_DEFINITIONS during extraction. Persist progress per window.
        // Only genuinely missing identities are admitted; existing specs are
        // never overwritten by the coverage pass.
        let coverage_prompt = format!("{requirements}\n\n{}", JSON_COVERAGE_PROMPT);
        for (index, part) in parts
            .iter()
            .enumerate()
            .skip(checkpoint.coverage_next_chunk)
        {
            if !part.text.trim().is_empty() {
                let inventory = files
                    .keys()
                    .filter(|path| path.starts_with("messages/"))
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ");
                println!("## [CHUNKED] COVERAGE {}/{}", index + 1, parts.len());
                let mut pending = VecDeque::from([part.text.clone()]);
                let mut records = Vec::new();
                let mut coverage_candidates = Vec::new();
                let mut windows_seen = 0;
                while let Some(window) = pending.pop_front() {
                    windows_seen += 1;
                    if windows_seen > MAX_RECOVERY_WINDOWS {
                        println!(
                            "## [CHUNKED] COVERAGE WARNING {}/{}: exceeded {MAX_RECOVERY_WINDOWS} recovery windows; discovery incomplete",
                            index + 1,
                            parts.len()
                        );
                        checkpoint.unresolved_findings = true;
                        break;
                    }
                    let preceding = preceding_extraction_context(&masked_source, part, &window);
                    let context = format!(
                        "{preceding}SOURCE CHUNK {}/{} LINES {}-{}\n\n=== KNOWN MESSAGES ===\n{inventory}\n\n=== SOURCE ===\n{}",
                        index + 1,
                        parts.len(),
                        part.start_line,
                        part.end_line,
                        segmented_source(&window)
                    );
                    if context.chars().count() > MAX_MERGE_CHARS {
                        return WorkflowResult::Error(format!(
                            "Coverage context exceeds {MAX_MERGE_CHARS} characters at chunk {}",
                            index + 1
                        ));
                    }
                    let response = match self.llm_call.run_text_step_limited_with_temperature(
                        &coverage_prompt,
                        &context,
                        self.llm_call.max_tokens(),
                        0.0,
                    ) {
                        Ok(text) => text,
                        Err(err) => return WorkflowResult::LlmCallResult(err),
                    };
                    let parsed = match parse_segmented_window_recoverable(
                        &response,
                        &window,
                        &masked_source,
                    ) {
                        Ok(found) => Ok((found, response)),
                        Err(first_error) => {
                            let is_eof = serde_json::from_str::<SegmentedWindow>(
                                strip_code_fences(response.trim()).trim(),
                            )
                            .is_err_and(|err| err.is_eof());
                            if is_eof {
                                Err(first_error)
                            } else {
                                println!(
                                    "## [CHUNKED] COVERAGE RETRY {}/{}",
                                    index + 1,
                                    parts.len()
                                );
                                let retry_prompt = format!(
                                    "{coverage_prompt}\n\nPrevious JSON response was invalid: {first_error}. Return a single valid JSON object only."
                                );
                                let retried =
                                    match self.llm_call.run_text_step_limited_with_temperature(
                                        &retry_prompt,
                                        &context,
                                        self.llm_call.max_tokens(),
                                        0.0,
                                    ) {
                                        Ok(text) => text,
                                        Err(err) => return WorkflowResult::LlmCallResult(err),
                                    };
                                parse_segmented_window_recoverable(
                                    &retried,
                                    &window,
                                    &masked_source,
                                )
                                .map(|found| (found, retried))
                            }
                        }
                    };
                    match parsed {
                        Ok(((found, rejected), accepted_response)) => {
                            let next_id = coverage_candidates
                                .iter()
                                .filter_map(|candidate: &message_identity::MessageCandidate| {
                                    candidate.id.rsplit('-').next()?.parse::<usize>().ok()
                                })
                                .max()
                                .map_or(0, |last| last + 1);
                            let mut staged = message_identity::parse_candidates_in_parent(
                                &accepted_response,
                                &window,
                                &part.text,
                                index,
                                next_id,
                            );
                            for candidate in &mut staged {
                                candidate.id.insert_str(0, "coverage-");
                            }
                            coverage_candidates.extend(staged);
                            if rejected > 0 {
                                checkpoint.unresolved_findings = true;
                                println!(
                                    "## [CHUNKED] COVERAGE PARTIAL {}/{}: {rejected} invalid file entries discarded",
                                    index + 1,
                                    parts.len()
                                );
                            }
                            records.extend(found);
                        }
                        Err(reason) => {
                            let length = window.chars().count();
                            if length <= MIN_RECOVERY_CHARS {
                                println!(
                                    "## [CHUNKED] COVERAGE WARNING {}/{}: invalid JSON at {length} characters ({reason}); discovery incomplete",
                                    index + 1,
                                    parts.len()
                                );
                                checkpoint.unresolved_findings = true;
                                continue;
                            }
                            let children = recovery_chunks(
                                &window,
                                length.div_ceil(2).max(MIN_RECOVERY_CHARS),
                            );
                            if children.len() < 2 || children.iter().any(|child| child == &window) {
                                println!(
                                    "## [CHUNKED] COVERAGE WARNING {}/{}: could not split window ({reason}); discovery incomplete",
                                    index + 1,
                                    parts.len()
                                );
                                checkpoint.unresolved_findings = true;
                                continue;
                            }
                            println!(
                                "## [CHUNKED] COVERAGE SPLIT {}/{}: {length} chars -> {} windows ({reason})",
                                index + 1,
                                parts.len(),
                                children.len()
                            );
                            for child in children.into_iter().rev() {
                                pending.push_front(child);
                            }
                        }
                    }
                }
                let staged_facts: usize = coverage_candidates
                    .iter()
                    .map(|candidate| candidate.facts.len())
                    .sum();
                println!(
                    "## [CHUNKED] COVERAGE CANDIDATES {}/{}: {} candidates, {} source-attributed facts",
                    index + 1,
                    parts.len(),
                    coverage_candidates.len(),
                    staged_facts
                );
                checkpoint.candidates.extend(coverage_candidates);
                for (model_path, entries) in records {
                    let fragment = entries
                        .iter()
                        .map(|(statement, _)| statement.as_str())
                        .collect::<Vec<_>>()
                        .join("\n\n");
                    let path = match canonical_message_path(&model_path, &fragment) {
                        Ok(path) => path,
                        Err(reason) => {
                            println!("## [CHUNKED] IDENTITY WARNING: {reason}");
                            checkpoint.unresolved_findings = true;
                            // Coverage must not reintroduce facts rejected by
                            // deterministic identity validation.
                            continue;
                        }
                    };
                    if !coverage_message_path(&path) {
                        // Coverage is discovery-only. Non-message destinations
                        // must never modify general or infrastructure files,
                        // but must not trap resume on a deterministic model error.
                        println!("## [CHUNKED] COVERAGE IGNORE non-message path: {path}");
                        checkpoint.unresolved_findings = true;
                        continue;
                    }
                    if fragment.chars().count() > MAX_MERGE_CHARS {
                        return WorkflowResult::Error(format!(
                            "Coverage fragment for {path} exceeds {MAX_MERGE_CHARS} characters"
                        ));
                    }
                    record_segmented_facts(
                        &mut checkpoint.facts,
                        &path,
                        entries,
                        index,
                        part.start_line,
                        part.end_line,
                    );
                    let windows = checkpoint.source_windows.entry(path.clone()).or_default();
                    if !windows.contains(&index) {
                        windows.push(index);
                    }
                    files.insert(path.clone(), render_source_facts(&checkpoint.facts[&path]));
                }
            }
            checkpoint.coverage_next_chunk = index + 1;
            checkpoint.files = files.clone();
            if let Err(err) = save_checkpoint(&checkpoint_file, &checkpoint) {
                return WorkflowResult::Error(err);
            }
        }

        let candidate_facts: usize = checkpoint
            .candidates
            .iter()
            .map(|candidate| candidate.facts.len())
            .sum();
        println!(
            "## [CHUNKED] DEFERRED IDENTITY: {} candidates, {} source-attributed facts retained for later resolution",
            checkpoint.candidates.len(),
            candidate_facts
        );
        let distinct_candidate_facts =
            message_identity::distinct_source_fact_count(&checkpoint.candidates);
        println!(
            "## [CHUNKED] SOURCE FACT INVENTORY: {distinct_candidate_facts} distinct statement/evidence pairs from {candidate_facts} candidate facts; identities not merged"
        );
        let (resolved, unresolved, unresolved_facts) =
            message_identity::identity_counts(&checkpoint.candidates);
        println!(
            "## [CHUNKED] IDENTITY CLASSIFICATION: {resolved} explicitly typed candidates, {unresolved} unresolved candidates ({unresolved_facts} facts); no automatic alias merging"
        );
        let source_windows: Vec<&str> = parts.iter().map(|part| part.text.as_str()).collect();
        let source_starts: Vec<usize> = parts.iter().map(|part| part.start_byte).collect();
        // Advisory triage only: keep source spans and semantic hypotheses separate
        // from canonical message ownership and published extraction output.
        let navigation_regions = document_navigation::classify(&masked_source);
        let regions_path = checkpoint_file.with_extension("regions.json");
        if let Ok(serialized) = serde_json::to_string_pretty(&navigation_regions)
            && let Err(err) = fs::write(&regions_path, format!("{serialized}\n"))
        {
            eprintln!("## [CHUNKED] DOCUMENT REGIONS: report write failed: {err}");
        }
        println!(
            "## [CHUNKED] DOCUMENT REGIONS: {} navigation candidates (advisory), report={}",
            navigation_regions["regions"].as_array().map_or(0, Vec::len),
            regions_path.display(),
        );
        let grounding_inventory = source_grounding_inventory::build_inventory(
            &checkpoint.candidates,
            &source_windows,
            &source_starts,
            &masked_source,
        );
        let grounding_path = checkpoint_file.with_extension("grounding.json");
        if let Ok(serialized) = serde_json::to_string_pretty(&grounding_inventory)
            && let Err(err) = fs::write(&grounding_path, format!("{serialized}\n"))
        {
            eprintln!("## [CHUNKED] SOURCE GROUNDING: report write failed: {err}");
        }
        println!(
            "## [CHUNKED] SOURCE GROUNDING (advisory): exact_evidence={} unlocated_or_ambiguous={} report={}",
            grounding_inventory["located_exact_evidence"],
            grounding_inventory["unlocated_or_ambiguous"],
            grounding_path.display(),
        );
        let locator_stats = message_identity::statement_locator_stats(
            &checkpoint.candidates,
            &source_windows,
            &source_starts,
            &masked_source,
        );
        println!(
            "## [CHUNKED] STATEMENT LOCATORS: total={} located={} missing={} exact_match={} mismatch={} different_segment={} invalid_window={} (diagnostic only)",
            locator_stats.total,
            locator_stats.located,
            locator_stats.missing,
            locator_stats.exact_match,
            locator_stats.mismatch,
            locator_stats.different_segment,
            locator_stats.invalid_window,
        );
        let structure_stats = message_identity::statement_structure_stats(
            &checkpoint.candidates,
            &source_windows,
            &source_starts,
            &table_analysis,
        );
        println!(
            "## [CHUNKED] STATEMENT STRUCTURE: compared={} same_row={} different_row={} same_section_no_row={} different_section_no_row={} unknown={} missing_anchor={} (diagnostic only)",
            structure_stats.compared,
            structure_stats.same_row,
            structure_stats.different_row,
            structure_stats.same_section_no_row,
            structure_stats.different_section_no_row,
            structure_stats.unknown,
            structure_stats.missing_anchor,
        );
        let roles = message_identity::structural_role_stats(
            &checkpoint.candidates,
            &source_windows,
            &source_starts,
            &masked_source,
        );
        println!(
            "## [CHUNKED] STRUCTURAL ROLES: example={} declaration_context={} unknown={} invalid_evidence={} (candidate fact occurrences; assertion semantics unverified)",
            roles.example, roles.declaration_context, roles.unknown, roles.invalid_evidence,
        );
        // Table classification: one bounded table sample per call.
        let mut classified_inventory = None;
        let mut classified_parameter_definitions = None;
        if aifix_llm_table_roles {
            let mut reports = Vec::new();
            let mut parameter_columns = std::collections::BTreeMap::new();
            let mut contested_parameter_headers = std::collections::BTreeSet::new();
            let mut cache_hits = 0usize;
            let mut llm_calls = 0usize;
            let mut failed_calls = 0usize;
            let mut fatal_call_error = None;
            let output = std::env::var("AIFIX_COVERAGE_AUDIT_JSON")
                .unwrap_or_else(|_| "coverage-audit.json".to_owned());
            let cache_dir = std::path::PathBuf::from(format!("{output}.table-role-cache"));
            let cache_model = std::env::var("AIFIX_ASSERTION_CACHE_MODEL")
                .ok()
                .filter(|model| !model.trim().is_empty());
            for block in &table_analysis.blocks {
                let simplelexer::tablelexer::DocumentChunk::Table(table) = block else {
                    continue;
                };
                if fatal_call_error.is_some() {
                    reports.push(serde_json::json!({"table_start": table.span.start, "status": "skipped_after_call_failure"}));
                    continue;
                }
                let rows: Vec<_> = table
                    .rows
                    .iter()
                    .take(12)
                    .map(|row| llm_structure::RowEvidence {
                        line: crate::utils::stringutils::line_index_at_byte_offset(
                            &masked_source,
                            row.span.start,
                        )
                        .unwrap_or(0)
                            + 1,
                        start: row.span.start,
                        previous: None,
                        next: None,
                        cells: row.cells.iter().map(|cell| cell.text.to_string()).collect(),
                    })
                    .collect();
                if rows.is_empty() {
                    reports.push(serde_json::json!({"table_start": table.span.start, "status": "empty_table"}));
                    continue;
                }
                let context = masked_source[..table.span.start]
                    .lines()
                    .rev()
                    .find(|line| line.trim_start().starts_with('#'))
                    .unwrap_or("");
                let prompt = llm_structure::table_role_prompt(table.span.start, context, &rows);
                if prompt.len() > 24000 {
                    reports.push(serde_json::json!({"table_start": table.span.start, "status": "sample_too_large"}));
                    continue;
                }
                let mut responses = Vec::new();
                let mut call_failed = false;
                let mut call_error = None;
                for attempt in 0..2 {
                    let cache_key = cache_model.as_ref().map(|model| {
                        serde_json::json!({
                            "version": 1, "model": model, "prompt": prompt, "attempt": attempt,
                            "temperature": 0.2, "max_tokens": self.llm_call.max_tokens().min(1024)
                        })
                    });
                    let cache_path = cache_dir.join(format!("{}-{attempt}.json", table.span.start));
                    if let Some(key) = &cache_key
                        && let Ok(bytes) = fs::read(&cache_path)
                        && let Ok(entry) = serde_json::from_slice::<serde_json::Value>(&bytes)
                        && entry["key"] == *key
                        && let Some(response) = entry["response"].as_str()
                    {
                        let check = llm_structure::table_role_report(
                            table.span.start,
                            &rows,
                            &[response.to_owned()],
                        );
                        if check["accepted"]
                            .as_array()
                            .is_some_and(|items| !items.is_empty())
                        {
                            cache_hits += 1;
                            responses.push(response.to_owned());
                            continue;
                        }
                    }
                    llm_calls += 1;
                    match self.llm_call.run_text_step_limited_with_temperature(
                        &prompt,
                        "Return only the requested JSON object.",
                        self.llm_call.max_tokens().min(1024),
                        0.2,
                    ) {
                        Ok(response) => {
                            let check = llm_structure::table_role_report(
                                table.span.start,
                                &rows,
                                std::slice::from_ref(&response),
                            );
                            if let Some(key) = cache_key
                                && check["accepted"]
                                    .as_array()
                                    .is_some_and(|items| !items.is_empty())
                            {
                                let entry = serde_json::json!({"key": key, "response": response});
                                let temp = cache_path.with_extension("tmp");
                                if let Err(err) = fs::create_dir_all(&cache_dir)
                                    .and_then(|_| fs::write(&temp, entry.to_string()))
                                    .and_then(|_| fs::rename(&temp, &cache_path))
                                {
                                    eprintln!("## [CHUNKED] TABLE ROLE CACHE: {err}");
                                }
                            }
                            responses.push(response);
                        }
                        Err(err) => {
                            call_failed = true;
                            failed_calls += 1;
                            let detail = err.to_string();
                            eprintln!("## [CHUNKED] TABLE ROLES: LLM call failed: {detail}");
                            fatal_call_error = Some(err);
                            call_error = Some(detail);
                            break;
                        }
                    }
                }
                let mut report =
                    llm_structure::table_role_report(table.span.start, &rows, &responses);
                report["message_declaration_column_candidate"] =
                    serde_json::json!(llm_structure::agreed_message_declaration_column(
                        table.span.start,
                        &rows,
                        &responses
                    ));
                let all_rows: Vec<_> = table
                    .rows
                    .iter()
                    .map(|row| llm_structure::RowEvidence {
                        line: crate::utils::stringutils::line_index_at_byte_offset(
                            &masked_source,
                            row.span.start,
                        )
                        .unwrap_or(0)
                            + 1,
                        start: row.span.start,
                        previous: None,
                        next: None,
                        cells: row.cells.iter().map(|cell| cell.text.to_string()).collect(),
                    })
                    .collect();
                report["classified_enum_rows"] = llm_structure::classified_enum_rows(
                    table.span.start,
                    &rows,
                    &all_rows,
                    &responses,
                )
                .unwrap_or(serde_json::Value::Null);
                if let Some(members) = report
                    .get_mut("classified_enum_rows")
                    .and_then(|classified| classified.get_mut("members"))
                    .and_then(serde_json::Value::as_array_mut)
                {
                    for member in members {
                        let mapped = (|| {
                            let start = usize::try_from(member["row_start"].as_u64()?).ok()?;
                            let mut rows = table.rows.iter().filter(|row| row.span.start == start);
                            let row = rows.next()?;
                            if rows.next().is_some() {
                                return None;
                            }
                            let quote = masked_source.get(row.span.start..row.span.end)?;
                            let (begin, end, _) = message_identity::original_source_span(
                                &source_analysis,
                                &normalized_tables,
                                &pre_normalized,
                                start,
                                quote,
                            )
                            .ok()?;
                            let (original_table, original_row) =
                                source_analysis.source_row_at(begin)?;
                            if original_row.span.start != begin || original_row.span.end != end {
                                return None;
                            }
                            let cells: Vec<_> = original_row
                                .cells
                                .iter()
                                .map(|cell| cell.text.to_string())
                                .collect();
                            if serde_json::json!(cells) != member["cells"] {
                                return None;
                            }
                            let header = original_table.rows.first()?.span.start;
                            Some(serde_json::json!({
                                "table_header_offset": header, "row_start": begin, "row_end": end,
                                "member_id": format!("enum_member:{header}:{begin}"),
                                "coordinate_space": "original_source_utf8_bytes"
                            }))
                        })();
                        member["original_source"] = mapped.unwrap_or(serde_json::Value::Null);
                    }
                }
                // Require both validated votes to agree on parameter columns.
                let columns = (|| {
                    if call_failed {
                        return None;
                    }
                    let accepted = report["accepted"].as_array()?;
                    if accepted.len() != 2 {
                        return None;
                    }
                    let mut agreed = None;
                    for vote in accepted {
                        let h = &vote["hypothesis"];
                        if h["entity_kind"].as_str() != Some("parameter")
                            || h["row_structure"].as_str() != Some("independent")
                            || !matches!(
                                h["role"].as_str(),
                                Some("entity_declarations" | "properties")
                            )
                        {
                            return None;
                        }
                        let unique = |role: &str| {
                            let mut cols = h["columns"]
                                .as_array()?
                                .iter()
                                .filter(|c| c["role"].as_str() == Some(role));
                            let index = usize::try_from(cols.next()?["index"].as_u64()?).ok()?;
                            cols.next().is_none().then_some(index)
                        };
                        let pair = (unique("identifier")?, unique("description")?);
                        if pair.0 == pair.1 || agreed.is_some_and(|old| old != pair) {
                            return None;
                        }
                        agreed = Some(pair);
                    }
                    let header = table.rows.first()?;
                    let quote = masked_source.get(header.span.start..header.span.end)?;
                    let (begin, end, _) = message_identity::original_source_span(
                        &source_analysis,
                        &normalized_tables,
                        &pre_normalized,
                        header.span.start,
                        quote,
                    )
                    .ok()?;
                    let (original_table, original_row) = source_analysis.source_row_at(begin)?;
                    if original_table.rows.first()?.span.start != begin
                        || original_row.span.end != end
                        || !original_row
                            .cells
                            .iter()
                            .map(|c| c.text)
                            .eq(header.cells.iter().map(|c| c.text))
                    {
                        return None;
                    }
                    Some((begin, agreed?))
                })();
                if let Some((header, pair)) = columns
                    && !contested_parameter_headers.contains(&header)
                    && parameter_columns.insert(header, pair).is_some()
                {
                    parameter_columns.remove(&header);
                    contested_parameter_headers.insert(header);
                }
                report["classified_parameter_columns"] = serde_json::json!(columns);
                report["call_failed"] = serde_json::json!(call_failed);
                report["call_error"] = serde_json::json!(call_error);
                report["status"] = serde_json::json!(if call_failed {
                    "call_failed"
                } else {
                    "completed"
                });
                reports.push(report);
            }
            let classified_parameters = message_identity::classified_parameter_definitions(
                &source_analysis,
                &parameter_columns,
            );
            let path = format!("{output}.table-roles.json");
            let complete = fatal_call_error.is_none();
            let report = serde_json::json!({"schema_version": 1, "diagnostic_only": !complete,
                "parameter_inventory_source": if complete { "classified" } else { "incomplete" },
                "parameter_definition_count": classified_parameters.len(),
                "coordinate_space": "normalized_masked_source", "sample_row_limit": 12,
                "cache_hits": cache_hits, "llm_calls": llm_calls, "failed_calls": failed_calls,
                "tables": reports});
            if let Err(err) = fs::write(
                &path,
                serde_json::to_vec_pretty(&report).expect("serialize table roles"),
            ) {
                eprintln!("## [CHUNKED] TABLE ROLES: cannot write {path:?}: {err}");
            } else {
                println!("## [CHUNKED] TABLE ROLES: wrote {path:?} (complete={complete})");
            }
            if let Some(err) = fatal_call_error {
                return WorkflowResult::LlmCallResult(err);
            }
            let inventory = message_identity::classified_enum_inventory(&source_analysis, &reports);
            println!(
                "## [CHUNKED] ENUM INVENTORY SOURCE: classified tables={} members={} (no legacy fallback)",
                inventory.len(),
                inventory
                    .iter()
                    .map(|table| table.members.len())
                    .sum::<usize>()
            );
            classified_inventory = Some(inventory);
            println!(
                "## [CHUNKED] PARAMETER INVENTORY SOURCE: classified definitions={} (no legacy fallback)",
                classified_parameters.len()
            );
            classified_parameter_definitions = Some(classified_parameters);
        }
        let table_roles = if let Some(inventory) = classified_inventory {
            message_identity::original_table_role_stats_with_inventory(
                &checkpoint.candidates,
                &source_windows,
                &source_starts,
                &table_analysis,
                &normalized_tables,
                (&source_analysis, &pre_normalized),
                inventory,
            )
        } else {
            println!("## [CHUNKED] ENUM INVENTORY SOURCE: legacy (table classification disabled)");
            message_identity::original_table_role_stats(
                &checkpoint.candidates,
                &source_windows,
                &source_starts,
                &table_analysis,
                &normalized_tables,
                &source_analysis,
                &pre_normalized,
            )
        };
        println!(
            "## [CHUNKED] ORIGINAL TABLE ROLES: parameter_row={} enum_member_candidate={} key_value_row={} other_table_row={} outside_table={} unmapped={} (candidate fact occurrences; context only)",
            table_roles.parameter_row,
            table_roles.enum_member_candidate,
            table_roles.key_value_row,
            table_roles.other_table_row,
            table_roles.outside_table,
            table_roles.unmapped,
        );
        println!(
            "## [CHUNKED] ORIGINAL SOURCE MAPPING: exact={} structural_row={} invalid_anchor={} missing_mapping={} ambiguous_mapping={} changed_source_row={} (structural context is not exact original evidence)",
            table_roles.exact_mapping,
            table_roles.row_mapping,
            table_roles.invalid_anchor,
            table_roles.missing_mapping,
            table_roles.ambiguous_mapping,
            table_roles.changed_source_row,
        );
        let enum_members = table_roles
            .enum_inventory
            .iter()
            .flat_map(|table| &table.members);
        let member_count = enum_members.clone().count();
        let linked = enum_members
            .clone()
            .map(|member| member.assertion_contexts.len())
            .sum::<usize>();
        println!(
            "## [CHUNKED] ENUM ENTITY RESOLUTION: tables={} members={} linked_contexts={} unlinked_contexts={} duplicate_rows={} conflicting_rows={} members_without_context={} (assertion semantics unverified)",
            table_roles.enum_inventory.len(),
            member_count,
            linked,
            table_roles.enum_member_candidate.saturating_sub(linked),
            enum_members
                .clone()
                .filter(|member| member.duplicate_value)
                .count(),
            enum_members
                .clone()
                .filter(|member| member.conflicting_description)
                .count(),
            enum_members
                .filter(|member| member.assertion_contexts.is_empty())
                .count(),
        );
        let enum_members = table_roles
            .enum_inventory
            .iter()
            .flat_map(|table| &table.members);
        println!(
            "## [CHUNKED] ENUM COVERAGE: no_mapped_overlap={} overlap_without_containment={} contained_without_link={} (positional evidence only)",
            enum_members
                .clone()
                .filter(|member| member.overlapping_mapped_assertions == 0)
                .count(),
            enum_members
                .clone()
                .filter(|member| member.overlapping_mapped_assertions > 0
                    && member.contained_mapped_assertions == 0)
                .count(),
            enum_members
                .filter(|member| member.contained_mapped_assertions > 0
                    && member.assertion_contexts.is_empty())
                .count(),
        );
        let html_grids = message_identity::html_grid_inventory(&source_analysis);
        let mut states = std::collections::BTreeMap::<String, usize>::new();
        let mut grid_rows = 0;
        for table in &html_grids {
            if let Some(rows) = table["rows"].as_array() {
                grid_rows += rows.len();
                for row in rows {
                    if let Some(slots) = row["slots"].as_array() {
                        for slot in slots {
                            if let Some(state) = slot["state"].as_str() {
                                *states.entry(state.to_owned()).or_default() += 1;
                            }
                        }
                    }
                }
            }
        }
        println!(
            "## [CHUNKED] HTML GRID INVENTORY: tables={} rows={} slots={:?} (structural only)",
            html_grids.len(),
            grid_rows,
            states
        );
        {
            let output = audit_output.clone();
            let path = format!("{output}.html-grids.json");
            let report = serde_json::json!({
                "read_only": true,
                "coordinate_space": "original_source_utf8_bytes",
                "assertion_semantics_verified": false,
                "tables": html_grids,
            });
            match serde_json::to_string_pretty(&report) {
                Ok(json) => match std::fs::write(&path, json) {
                    Ok(()) => println!("## [CHUNKED] HTML GRIDS: wrote {path:?} (read-only)"),
                    Err(error) => eprintln!("## [CHUNKED] HTML GRIDS: {error}"),
                },
                Err(error) => eprintln!("## [CHUNKED] HTML GRIDS: {error}"),
            }
        }
        let logical_rows = message_identity::logical_row_candidates(&source_analysis);
        let continuation_rows = logical_rows
            .iter()
            .filter(|row| row.source_rows.len() > 1)
            .count();
        println!(
            "## [CHUNKED] LOGICAL ROW RECONSTRUCTION: continuation_candidates={} unresolved_rows={} (advisory only)",
            continuation_rows,
            logical_rows.len() - continuation_rows,
        );
        {
            let output = audit_output.clone();
            let path = format!("{output}.logical-rows.json");
            let report = serde_json::json!({
                "read_only": true,
                "coordinate_space": "original_source_utf8_bytes",
                "assertion_semantics_verified": false,
                "rows": logical_rows,
            });
            match std::fs::write(
                &path,
                serde_json::to_string_pretty(&report).unwrap_or_default(),
            ) {
                Ok(()) => println!("## [CHUNKED] LOGICAL ROWS: wrote {path:?} (read-only)"),
                Err(error) => eprintln!("## [CHUNKED] LOGICAL ROWS: {error}"),
            }
        }
        let logical_groups =
            message_identity::logical_enum_groups(&source, &table_roles.enum_inventory);
        println!(
            "## [CHUNKED] LOGICAL ENUM GROUPS: physical_tables={} logical_groups={} continuation_groups={} (advisory only)",
            table_roles.enum_inventory.len(),
            logical_groups.len(),
            logical_groups
                .iter()
                .filter(|group| group.physical_header_offsets.len() > 1)
                .count(),
        );
        {
            let output = audit_output.clone();
            let path = format!("{output}.enum-inventory.json");
            let report = serde_json::json!({
                "read_only": true,
                "assertion_semantics_verified": false,
                "coordinate_space": "original_source_utf8_bytes",
                "tables": table_roles.enum_inventory,
                "logical_groups": logical_groups,
            });
            match std::fs::write(
                &path,
                serde_json::to_string_pretty(&report).unwrap_or_default(),
            ) {
                Ok(()) => println!("## [CHUNKED] ENUM INVENTORY: wrote {path:?} (read-only)"),
                Err(error) => eprintln!("## [CHUNKED] ENUM INVENTORY: {error}"),
            }
        }
        let diagnostics = message_identity::resolution_diagnostics_in_document(
            &checkpoint.candidates,
            &source_windows,
            &source_starts,
            &identity_context,
        );
        println!(
            "## [CHUNKED] P4 UNRESOLVED DIAGNOSTICS: invalid_window={}, ambiguous_locator={}, missing_evidence={}, invalid_offset_or_quote={}, no_source_type={}, conflicting_type={}",
            diagnostics.invalid_window,
            diagnostics.ambiguous_locator,
            diagnostics.missing_evidence,
            diagnostics.invalid_offset_or_quote,
            diagnostics.no_source_type,
            diagnostics.conflicting_type,
        );
        let triage = message_identity::unresolved_triage_in_document(
            &checkpoint.candidates,
            &source_windows,
            &source_starts,
            &masked_source,
        );
        println!(
            "## [CHUNKED] P4 UNRESOLVED TRIAGE (STRUCTURAL HINTS): example_line={}, parameter_table_row={}, other={}, total_no_source_type={}; not semantic classifications",
            triage.example_line,
            triage.parameter_table_row,
            triage.other,
            diagnostics.no_source_type,
        );
        let parameter_inventory = message_identity::parameter_facts_in_document(
            &checkpoint.candidates,
            &source_windows,
            &source_starts,
            &masked_source,
            &normalized_tables,
            &source,
        );
        println!(
            "## [CHUNKED] P4 PARAMETER INVENTORY: {} distinct source-backed parameter assertions; separate from message identity, not published",
            parameter_inventory.len()
        );
        let parameter_definitions = classified_parameter_definitions.unwrap_or_else(|| {
            println!(
                "## [CHUNKED] PARAMETER INVENTORY SOURCE: legacy (table classification disabled)"
            );
            message_identity::parameter_definitions_from_analysis(&source_analysis)
        });
        println!(
            "## [CHUNKED] PARAMETER DEFINITIONS: {} explicit original-source table rows (no message ownership inferred)",
            parameter_definitions.len()
        );
        let parameter_resolution = message_identity::resolve_parameter_entities(
            &source,
            &parameter_definitions,
            &parameter_inventory,
        );
        println!(
            "## [CHUNKED] PARAMETER ENTITY RESOLUTION: entities={} linked_assertions={} unresolved_assertions={} literal_properties={} (assertion semantics unverified)",
            parameter_resolution.entities.len(),
            parameter_resolution
                .entities
                .iter()
                .map(|entity| entity.assertions.len())
                .sum::<usize>(),
            parameter_resolution.unresolved_assertions.len(),
            parameter_resolution
                .entities
                .iter()
                .map(|entity| entity.properties.len())
                .sum::<usize>(),
        );
        let audit = message_identity::parameter_structure_audit(
            &checkpoint.candidates,
            &source_windows,
            &source_starts,
            &table_analysis,
            &normalized_tables,
            &source,
        );
        let coverage = message_identity::parameter_coverage_in_document(
            &checkpoint.candidates,
            &source_windows,
            &source_starts,
            &table_analysis,
            &normalized_tables,
            &source,
        );
        println!(
            "## [CHUNKED] PARAMETER COVERAGE: unresolved={} matched_parameter_definitions={} unmatched_parameter_facts={} non_parameter_facts={} (exact source evidence; read-only)",
            coverage.unresolved, coverage.matched, coverage.unmatched_parameter, coverage.other,
        );
        println!(
            "## [CHUNKED] PARAMETER UNCOVERED LEXER KINDS: {:?} (occurrences, source syntax only)",
            coverage.unmatched_by_lexer_kind,
        );
        for (line, row_start, kind) in &coverage.unmatched_rows {
            println!(
                "## [CHUNKED] PARAMETER UNCOVERED ROW: line={line} row_byte={row_start} kind={kind} (no ownership inferred)",
            );
        }
        // Read-only JSON summary; never modifies canonical facts or checkpoint.
        // AIFIX_COVERAGE_AUDIT_JSON overrides the default output filename.
        {
            let output = audit_output.clone();
            let summary = coverage_audit::CoverageAudit::new(
                candidate_facts,
                distinct_candidate_facts,
                resolved,
                unresolved,
                unresolved_facts,
                locator_stats.total,
                locator_stats.located,
                locator_stats.missing,
                locator_stats.exact_match,
                locator_stats.mismatch,
                parameter_inventory.len(),
                coverage.unresolved,
                coverage.matched,
                coverage.unmatched_parameter,
                coverage.other,
            );
            if !summary.passed() {
                eprintln!("## [CHUNKED] COVERAGE AUDIT: inconsistent diagnostic counts (see JSON)");
            }
            let evidence_report = coverage_audit::evidence_coverage_report_global(
                &checkpoint.candidates,
                &source_windows,
                &source_starts,
                &masked_source,
            );
            let staged_model =
                protocol_model::stage(&checkpoint.candidates, &source_windows, &table_analysis);
            let model_output = format!("{output}.protocol-model.json");
            match serde_json::to_string_pretty(&staged_model.with_source_entities(
                &parameter_resolution,
                &table_roles.enum_inventory,
                &logical_groups,
                &logical_rows,
                &html_grids,
            )) {
                Ok(json) => {
                    if let Err(err) = fs::write(&model_output, format!("{json}\n")) {
                        eprintln!(
                            "## [CHUNKED] PROTOCOL MODEL: unable to write {model_output:?}: {err}"
                        );
                    } else {
                        println!(
                            "## [CHUNKED] PROTOCOL MODEL: wrote {model_output:?} (hypotheses only)"
                        );
                    }
                }
                Err(err) => eprintln!("## [CHUNKED] PROTOCOL MODEL: serialization failed: {err}"),
            }
            let readiness = codegen_readiness::audit(&checkpoint.candidates, &source_windows);
            let readiness_output = format!("{output}.codegen-readiness.json");
            match serde_json::to_string_pretty(&readiness) {
                Ok(json) => {
                    if let Err(err) = fs::write(&readiness_output, format!("{json}\n")) {
                        eprintln!(
                            "## [CHUNKED] CODEGEN READINESS: unable to write {readiness_output:?}: {err}"
                        );
                    } else {
                        println!(
                            "## [CHUNKED] CODEGEN READINESS: wrote {readiness_output:?} (diagnostic only)"
                        );
                    }
                }
                Err(err) => {
                    eprintln!("## [CHUNKED] CODEGEN READINESS: serialization failed: {err}")
                }
            }
            let semantic_plan = coverage_audit::semantic_review_plan(
                &checkpoint.candidates,
                &source_windows,
                &source_starts,
                &masked_source,
                &evidence_report,
            );
            let semantic_output = format!("{output}.semantic-review.json");
            match serde_json::to_string_pretty(&semantic_plan) {
                Ok(json) => {
                    if let Err(err) = fs::write(&semantic_output, format!("{json}\n")) {
                        eprintln!(
                            "## [CHUNKED] COVERAGE AUDIT: unable to write {semantic_output:?}: {err}"
                        );
                    } else {
                        println!(
                            "## [CHUNKED] COVERAGE AUDIT: wrote {semantic_output:?} (pending semantic review; read-only)"
                        );
                    }
                }
                Err(err) => eprintln!(
                    "## [CHUNKED] COVERAGE AUDIT: semantic review serialization failed: {err}"
                ),
            }

            // Bounded, diagnostic-only LLM verification.
            if aifix_semantic_verify {
                let limit = std::env::var("AIFIX_SEMANTIC_VERIFY_LIMIT")
                    .ok()
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(12)
                    .min(200);
                let mut report = coverage_audit::SemanticVerificationReport::new();
                for (window_index, line_number, excerpt, statements) in
                    semantic_plan.verifier_tasks(limit)
                {
                    let context = serde_json::json!({
                        "source_excerpt": excerpt,
                        "candidate_statements": statements,
                    })
                    .to_string();
                    let response = match self.llm_call.run_text_step_limited_with_temperature(
                        coverage_audit::SEMANTIC_VERIFIER_PROMPT,
                        &context,
                        self.llm_call.max_tokens().min(512),
                        0.0,
                    ) {
                        Ok(response) => response,
                        Err(err) => return WorkflowResult::LlmCallResult(err),
                    };
                    report.record(
                        window_index,
                        line_number,
                        &excerpt,
                        statements.len(),
                        &response,
                    );
                }
                let verdict_output = format!("{output}.semantic-verification.json");
                match serde_json::to_string_pretty(&report) {
                    Ok(json) => {
                        if let Err(err) = fs::write(&verdict_output, format!("{json}\n")) {
                            eprintln!(
                                "## [CHUNKED] SEMANTIC VERIFY: unable to write {verdict_output:?}: {err}"
                            );
                        } else {
                            println!(
                                "## [CHUNKED] SEMANTIC VERIFY: wrote {verdict_output:?} (LLM judgments; diagnostic only)"
                            );
                        }
                    }
                    Err(err) => {
                        eprintln!("## [CHUNKED] SEMANTIC VERIFY: serialization failed: {err}")
                    }
                }
            }
            // Separate opt-in: assertion correctness, not extraction coverage.
            if aifix_assertion_verify {
                let limit = std::env::var("AIFIX_SEMANTIC_VERIFY_LIMIT")
                    .ok()
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(12)
                    .min(200);
                let mut tasks =
                    coverage_audit::assertion_review_tasks(&checkpoint.candidates, &source_windows);
                coverage_audit::attach_original_context(
                    &mut tasks,
                    &table_roles,
                    &source_analysis,
                    &source_starts,
                    &masked_source,
                    &normalized_tables,
                    &pre_normalized,
                );
                // Explicit model identity is required for persistent reuse.
                let model_key = std::env::var("AIFIX_ASSERTION_CACHE_MODEL")
                    .ok()
                    .filter(|value| !value.trim().is_empty());
                let cache_path = format!("{output}.assertion-cache.json");
                let mut cache: std::collections::BTreeMap<String, String> = if model_key.is_some() {
                    fs::read_to_string(&cache_path)
                        .ok()
                        .and_then(|json| serde_json::from_str(&json).ok())
                        .unwrap_or_default()
                } else {
                    Default::default()
                };
                let mut reviews = Vec::new();
                let mut calls = 0;
                let mut cache_hits = 0;
                let mut verbatim = 0;
                for task in &tasks {
                    if coverage_audit::verbatim_match(task.statement, task.source_excerpt) {
                        verbatim += 1;
                        reviews.push(serde_json::json!({
                            "task": task, "response_valid": true, "method": "deterministic",
                            "judgment": {"verdict": "verbatim_match", "evidence_quote": task.statement.trim(),
                                "rationale": "Exact text containment only; ownership and semantics unverified."},
                        }));
                        continue;
                    }
                    let context = serde_json::to_string(task).expect("serialize assertion task");
                    let budget = self.llm_call.max_tokens().min(512);
                    let key = model_key.as_ref().map(|model| {
                        serde_json::json!([
                            4,
                            model,
                            coverage_audit::ASSERTION_VERIFIER_PROMPT,
                            budget,
                            0.0,
                            context
                        ])
                        .to_string()
                    });
                    let cached = key
                        .as_ref()
                        .and_then(|key| cache.get(key))
                        .and_then(|response| {
                            coverage_audit::validate_assertion_judgment(
                                task.source_excerpt,
                                response,
                            )
                        });
                    let (judgment, method) = if let Some(judgment) = cached {
                        cache_hits += 1;
                        (Some(judgment), "cache")
                    } else {
                        if calls >= limit {
                            continue;
                        }
                        calls += 1;
                        let response = match self.llm_call.run_text_step_limited_with_temperature(
                            coverage_audit::ASSERTION_VERIFIER_PROMPT,
                            &context,
                            budget,
                            0.0,
                        ) {
                            Ok(response) => response,
                            Err(err) => return WorkflowResult::LlmCallResult(err),
                        };
                        let judgment = coverage_audit::validate_assertion_judgment(
                            task.source_excerpt,
                            &response,
                        );
                        if judgment.is_some()
                            && let Some(key) = key
                        {
                            cache.insert(key, response);
                            let temp = format!("{cache_path}.tmp");
                            if let Err(err) = fs::write(
                                &temp,
                                serde_json::to_vec(&cache).expect("serialize cache"),
                            )
                            .and_then(|()| fs::rename(&temp, &cache_path))
                            {
                                eprintln!("## [CHUNKED] ASSERTION CACHE: {err}");
                            }
                        }
                        (judgment, "llm")
                    };
                    reviews.push(serde_json::json!({
                        "task": task, "response_valid": judgment.is_some(), "judgment": judgment, "method": method,
                    }));
                }
                let report = serde_json::json!({
                    "schema_version": 4, "coordinate_space": "source_window_utf8_bytes",
                    "eligible_tasks": tasks.len(), "attempted": reviews.len(),
                    "llm_calls": calls, "cache_hits": cache_hits, "verbatim_matches": verbatim,
                    "pending": tasks.len() - reviews.len(), "cache_enabled": model_key.is_some(),
                    "reviews": reviews, "diagnostic_only": true,
                });
                let path = format!("{output}.assertion-verification.json");
                match serde_json::to_string_pretty(&report) {
                    Ok(json) => {
                        if let Err(err) = fs::write(&path, format!("{json}\n")) {
                            eprintln!(
                                "## [CHUNKED] ASSERTION VERIFY: unable to write {path:?}: {err}"
                            );
                        } else {
                            println!(
                                "## [CHUNKED] ASSERTION VERIFY: wrote {path:?} (diagnostic only)"
                            );
                        }
                    }
                    Err(err) => {
                        eprintln!("## [CHUNKED] ASSERTION VERIFY: serialization failed: {err}")
                    }
                }
            }
            // Independent relation extraction, including verbatim assertions.
            if aifix_relation_extract {
                let limit = std::env::var("AIFIX_RELATION_LIMIT")
                    .ok()
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(12)
                    .min(200);
                let mut tasks =
                    coverage_audit::assertion_review_tasks(&checkpoint.candidates, &source_windows);
                coverage_audit::attach_original_context(
                    &mut tasks,
                    &table_roles,
                    &source_analysis,
                    &source_starts,
                    &masked_source,
                    &normalized_tables,
                    &pre_normalized,
                );
                let model_key = std::env::var("AIFIX_ASSERTION_CACHE_MODEL")
                    .ok()
                    .filter(|value| !value.trim().is_empty());
                let cache_path = format!("{output}.relation-cache.json");
                let mut cache: std::collections::BTreeMap<String, String> = if model_key.is_some() {
                    fs::read_to_string(&cache_path)
                        .ok()
                        .and_then(|json| serde_json::from_str(&json).ok())
                        .unwrap_or_default()
                } else {
                    Default::default()
                };
                let retry_limit = std::env::var("AIFIX_RELATION_RETRY_LIMIT")
                    .ok()
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(0)
                    .min(200);
                let mut retry_calls = 0;
                let mut retry_cache_hits = 0;
                let mut reviews = Vec::new();
                let mut calls = 0;
                let mut cache_hits = 0;
                for task in &tasks {
                    let context = serde_json::to_string(task).expect("serialize relation task");
                    let budget = self.llm_call.max_tokens().min(1024);
                    let key = model_key.as_ref().map(|model| {
                        serde_json::json!([
                            3,
                            model,
                            coverage_audit::RELATION_PROMPT,
                            budget,
                            0.0,
                            context
                        ])
                        .to_string()
                    });
                    let cached = key.as_ref().and_then(|key| cache.get(key)).cloned();
                    let (response, method) = if let Some(response) = cached {
                        cache_hits += 1;
                        (response, "cache")
                    } else {
                        if calls >= limit {
                            continue;
                        }
                        calls += 1;
                        let response = match self.llm_call.run_text_step_limited_with_temperature(
                            coverage_audit::RELATION_PROMPT,
                            &context,
                            budget,
                            0.0,
                        ) {
                            Ok(response) => response,
                            Err(err) => return WorkflowResult::LlmCallResult(err),
                        };
                        if let Some(key) = key {
                            cache.insert(key, response.clone());
                            let temp = format!("{cache_path}.tmp");
                            if let Err(err) = fs::write(
                                &temp,
                                serde_json::to_vec(&cache).expect("serialize relation cache"),
                            )
                            .and_then(|()| fs::rename(&temp, &cache_path))
                            {
                                eprintln!("## [CHUNKED] RELATION CACHE: {err}");
                            }
                        }
                        (response, "llm")
                    };
                    let review = coverage_audit::review_relations(task.source_excerpt, &response);
                    let mut retry = None;
                    if review.status != "valid" {
                        let retry_budget = self.llm_call.max_tokens().min(4096);
                        let retry_key = model_key.as_ref().map(|model| {
                            serde_json::json!([
                                "relation_retry_v2",
                                model,
                                coverage_audit::RELATION_PROMPT,
                                retry_budget,
                                0.0,
                                context
                            ])
                            .to_string()
                        });
                        let cached_retry =
                            retry_key.as_ref().and_then(|key| cache.get(key)).cloned();
                        let retry_response = if let Some(raw) = cached_retry {
                            retry_cache_hits += 1;
                            Some(raw)
                        } else if retry_calls < retry_limit && retry_key.is_some() {
                            retry_calls += 1;
                            let raw = match self.llm_call.run_text_step_limited_with_temperature(
                                coverage_audit::RELATION_PROMPT,
                                &context,
                                retry_budget,
                                0.0,
                            ) {
                                Ok(raw) => raw,
                                Err(err) => return WorkflowResult::LlmCallResult(err),
                            };
                            if let Some(key) = retry_key {
                                cache.insert(key, raw.clone());
                                let temp = format!("{cache_path}.tmp");
                                if let Err(err) = fs::write(
                                    &temp,
                                    serde_json::to_vec(&cache).expect("serialize relation cache"),
                                )
                                .and_then(|()| fs::rename(&temp, &cache_path))
                                {
                                    eprintln!("## [CHUNKED] RELATION CACHE: {err}");
                                }
                            }
                            Some(raw)
                        } else {
                            None
                        };
                        if let Some(raw) = retry_response {
                            let result =
                                coverage_audit::review_relations(task.source_excerpt, &raw);
                            retry = Some(serde_json::json!({
                                "raw_response": raw, "review": result, "token_budget": retry_budget,
                            }));
                        }
                    }
                    reviews.push(serde_json::json!({
                        "task": task, "response_valid": review.status == "valid",
                        "relations": review.relations, "behaviors": review.behaviors, "instances": review.instances, "rejected": review.rejected,
                        "validation_status": review.status, "raw_response": response,
                        "method": method, "status": "unverified_hypotheses", "retry": retry,
                    }));
                }
                let normalized = coverage_audit::normalized_hypotheses(&reviews);
                let references = protocol_model::reference_candidates(
                    &staged_model,
                    &parameter_resolution,
                    &table_roles.enum_inventory,
                    &logical_groups,
                    &normalized,
                    &reviews,
                    (&table_roles, &source_analysis),
                );
                let reference_path = format!("{output}.reference-candidates.json");
                if let Err(err) = fs::write(
                    &reference_path,
                    serde_json::to_vec_pretty(&references).expect("serialize reference candidates"),
                ) {
                    eprintln!("## [CHUNKED] REFERENCE CANDIDATES: {err}");
                } else {
                    println!(
                        "## [CHUNKED] REFERENCE CANDIDATES: wrote {reference_path:?} (diagnostic only)"
                    );
                }
                let referenced = protocol_model::referenced_hypotheses(&normalized, &references);
                let referenced_path = format!("{output}.referenced-hypotheses.json");
                if let Err(err) = fs::write(
                    &referenced_path,
                    serde_json::to_vec_pretty(&referenced)
                        .expect("serialize referenced hypotheses"),
                ) {
                    eprintln!("## [CHUNKED] REFERENCED HYPOTHESES: {err}");
                } else {
                    println!(
                        "## [CHUNKED] REFERENCED HYPOTHESES: wrote {referenced_path:?} (diagnostic only)"
                    );
                }
                let equivalence = protocol_model::candidate_equivalence_groups(&referenced);
                let equivalence_path = format!("{output}.candidate-equivalence.json");
                if let Err(err) = fs::write(
                    &equivalence_path,
                    serde_json::to_vec_pretty(&equivalence)
                        .expect("serialize candidate equivalence"),
                ) {
                    eprintln!("## [CHUNKED] CANDIDATE EQUIVALENCE: {err}");
                } else {
                    println!(
                        "## [CHUNKED] CANDIDATE EQUIVALENCE: wrote {equivalence_path:?} (diagnostic only)"
                    );
                }
                let normalized_path = format!("{output}.normalized-hypotheses.json");
                if let Err(err) = fs::write(
                    &normalized_path,
                    serde_json::to_vec_pretty(&normalized)
                        .expect("serialize normalized hypotheses"),
                ) {
                    eprintln!("## [CHUNKED] NORMALIZED HYPOTHESES: {err}");
                } else {
                    println!(
                        "## [CHUNKED] NORMALIZED HYPOTHESES: wrote {normalized_path:?} (diagnostic only)"
                    );
                }
                let report = serde_json::json!({
                    "schema_version": 5, "diagnostic_only": true, "eligible_tasks": tasks.len(),
                    "attempted": reviews.len(), "pending": tasks.len() - reviews.len(),
                    "retry_calls": retry_calls, "retry_cache_hits": retry_cache_hits, "llm_calls": calls, "cache_hits": cache_hits, "cache_enabled": model_key.is_some(),
                    "reviews": reviews,
                });
                let path = format!("{output}.semantic-relations.json");
                if let Err(err) = fs::write(
                    &path,
                    serde_json::to_vec_pretty(&report).expect("serialize relation report"),
                ) {
                    eprintln!("## [CHUNKED] RELATION EXTRACT: {err}");
                } else {
                    println!(
                        "## [CHUNKED] RELATION EXTRACT: wrote {path:?} (unverified hypotheses)"
                    );
                }
            }
            let evidence_output = format!("{output}.evidence-coverage.json");
            match serde_json::to_string_pretty(&evidence_report) {
                Ok(json) => {
                    if let Err(err) = fs::write(&evidence_output, format!("{json}\n")) {
                        eprintln!(
                            "## [CHUNKED] COVERAGE AUDIT: unable to write {evidence_output:?}: {err}"
                        );
                    } else {
                        println!(
                            "## [CHUNKED] COVERAGE AUDIT: wrote {evidence_output:?} (read-only)"
                        );
                    }
                }
                Err(err) => {
                    eprintln!("## [CHUNKED] COVERAGE AUDIT: evidence serialization failed: {err}")
                }
            }
            let details =
                coverage_audit::missing_locator_details(&checkpoint.candidates, &source_windows);
            let detail_output = format!("{output}.missing-locators.json");
            if details.len() != locator_stats.missing {
                eprintln!(
                    "## [CHUNKED] COVERAGE AUDIT: missing locator detail count {} differs from {}",
                    details.len(),
                    locator_stats.missing
                );
            }
            match serde_json::to_string_pretty(&details) {
                Ok(json) => {
                    if let Err(err) = fs::write(&detail_output, format!("{json}\n")) {
                        eprintln!(
                            "## [CHUNKED] COVERAGE AUDIT: unable to write {detail_output:?}: {err}"
                        );
                    } else {
                        println!(
                            "## [CHUNKED] COVERAGE AUDIT: wrote {detail_output:?} (read-only)"
                        );
                    }
                }
                Err(err) => {
                    eprintln!("## [CHUNKED] COVERAGE AUDIT: detail serialization failed: {err}")
                }
            }
            match serde_json::to_string_pretty(&summary) {
                Ok(json) => {
                    if let Err(err) = fs::write(&output, format!("{json}\n")) {
                        eprintln!("## [CHUNKED] COVERAGE AUDIT: unable to write {output:?}: {err}");
                    } else {
                        println!("## [CHUNKED] COVERAGE AUDIT: wrote {output:?} (read-only)");
                    }
                }
                Err(err) => eprintln!("## [CHUNKED] COVERAGE AUDIT: serialization failed: {err}"),
            }
        }
        for (section, (matched, unmatched, other)) in coverage.by_section {
            println!(
                "## [CHUNKED] PARAMETER COVERAGE BY SECTION: matched={matched} unmatched={unmatched} other={other} section={section:?} (read-only)",
            );
        }
        println!(
            "## [CHUNKED] PARAMETER STRUCTURE AUDIT: no_source_type={} verified_parameter_assertions={} parameter_shaped_without_verified_evidence={} other_unresolved={} distinct_parameters={} distinct_sections={} (read-only; no message ownership inferred)",
            audit.no_source_type,
            audit.verified_parameter_assertions,
            audit.parameter_shaped_without_verified_evidence,
            audit.other_unresolved,
            audit.distinct_parameters,
            audit.distinct_sections,
        );
        println!(
            "## [CHUNKED] PARAMETER STRUCTURE REMAINING: table_lines={:?} other_lines={:?} (source line numbers; duplicates retained)",
            audit.unverified_table_lines, audit.other_unresolved_lines,
        );
        println!(
            "## [CHUNKED] MESSAGE ROW STRUCTURE AUDIT: explicit={:?} untyped={:?} outside={:?} (exact lexer row boundaries; no identity inferred)",
            audit.explicit_message_row_lines,
            audit.untyped_message_row_lines,
            audit.outside_message_row_lines,
        );
        println!(
            "## [CHUNKED] REMAINING LEXER TABLE ROWS: in_table={:?} outside={:?} (unresolved occurrences={}; headers only, no ownership inferred)",
            audit.remaining_lexer_table_rows,
            audit.remaining_outside_lexer_tables,
            audit.remaining_lexer_table_rows.len() + audit.remaining_outside_lexer_tables.len(),
        );
        for (line, start, end, cells) in &audit.remaining_lexer_row_cells {
            println!(
                "## [CHUNKED] REMAINING LEXER ROW CELLS: line={} bytes={}..{} cells={:?} (source syntax only)",
                line, start, end, cells,
            );
        }
        for (line, start, end, kind) in &audit.remaining_row_kinds {
            println!(
                "## [CHUNKED] REMAINING LEXER ROW KIND: line={} bytes={}..{} kind={} (diagnostic only; no ownership inferred)",
                line, start, end, kind,
            );
        }
        for neighbor in &audit.remaining_row_neighbors {
            println!(
                "## [CHUNKED] REMAINING LEXER ROW NEIGHBORS: line={} row_byte={} previous_row_byte={:?} next_row_byte={:?} empty_first={} empty_second={} (same lexer table; no ownership inferred)",
                neighbor.line,
                neighbor.row_start,
                neighbor.previous_row_start,
                neighbor.next_row_start,
                neighbor.empty_first,
                neighbor.empty_second,
            );
        }
        for line in &audit.remaining_outside_lexer_tables {
            println!(
                "## [CHUNKED] REMAINING OUTSIDE LEXER TABLE: line={} (separate investigation; no table relation inferred)",
                line,
            );
        }
        // Opt-in shadow analysis: never changes the checkpoint, facts or identity projection.
        let llm_structure_enabled = aifix_llm_structure;
        if llm_structure_enabled || !continuation_candidates.is_empty() {
            // Include the complete normalized-document lexer row and its immediate neighbors,
            // even when those neighbors have no unresolved facts of their own.
            let mut targets: std::collections::BTreeSet<_> = audit
                .remaining_row_neighbors
                .iter()
                .map(|neighbor| neighbor.row_start)
                .collect();
            for candidate in &continuation_candidates {
                targets.extend([candidate.earlier_row, candidate.later_row]);
            }
            let mut rows = std::collections::BTreeMap::new();
            for block in &table_analysis.blocks {
                let simplelexer::tablelexer::DocumentChunk::Table(table) = block else {
                    continue;
                };
                for (index, row) in table.rows.iter().enumerate() {
                    if !targets.contains(&row.span.start) {
                        continue;
                    }
                    let start = index.saturating_sub(1);
                    let end = (index + 2).min(table.rows.len());
                    for position in start..end {
                        let current = &table.rows[position];
                        rows.entry(current.span.start).or_insert_with(|| {
                            llm_structure::RowEvidence {
                                line: masked_source[..current.span.start]
                                    .bytes()
                                    .filter(|byte| *byte == b'\n')
                                    .count()
                                    + 1,
                                start: current.span.start,
                                previous: position
                                    .checked_sub(1)
                                    .map(|previous| table.rows[previous].span.start),
                                next: table.rows.get(position + 1).map(|next| next.span.start),
                                cells: current
                                    .cells
                                    .iter()
                                    .map(|cell| cell.text.to_string())
                                    .collect(),
                            }
                        });
                    }
                }
            }
            let rows: Vec<_> = rows.into_values().collect();
            if !rows.is_empty() {
                let prompt = llm_structure::prompt(&rows);
                let mut responses = Vec::new();
                for attempt in 0..if llm_structure_enabled { 3 } else { 0 } {
                    let response = match self.llm_call.run_text_step_limited_with_temperature(
                        &prompt,
                        "Return only source-backed structural row relationships in JSON.",
                        self.llm_call.max_tokens(),
                        0.2,
                    ) {
                        Ok(response) => response,
                        Err(err) => return WorkflowResult::LlmCallResult(err),
                    };
                    println!(
                        "## [CHUNKED] LLM STRUCTURE ATTEMPT: {} completed (read-only)",
                        attempt + 1
                    );
                    responses.push(response);
                }
                let llm_structure::RankResult {
                    valid_attempts: valid,
                    ranked,
                    rejected,
                } = llm_structure::rank(&responses, &rows);
                for (attempt, reason) in rejected {
                    println!(
                        "## [CHUNKED] LLM STRUCTURE REJECTED: attempt={} reason={} (read-only)",
                        attempt, reason
                    );
                }
                println!(
                    "## [CHUNKED] LLM STRUCTURE SUMMARY: attempts={} valid={} proposals={} (read-only; no identity inferred)",
                    responses.len(),
                    valid,
                    ranked.len()
                );
                let graph =
                    llm_structure::source_graph(&rows, &ranked, valid, &coverage.unmatched_rows);
                let continuation_report =
                    llm_structure::continuation_graph_report(&graph, &continuation_candidates);
                if let Err(err) = fs::write(
                    format!("{audit_output}.continuation-graph.json"),
                    continuation_report.to_string(),
                ) {
                    return WorkflowResult::Error(format!(
                        "Cannot write continuation graph: {err}"
                    ));
                }
                let units = llm_structure::semantic_units(&graph);
                println!(
                    "## [CHUNKED] SEMANTIC UNITS: count={} (source-anchored, majority-supported continuation links; proposed only)",
                    units.len(),
                );
                for unit in &units {
                    let evidence: Vec<_> = unit
                        .row_starts
                        .iter()
                        .filter_map(|start| graph.rows.iter().find(|row| row.start == *start))
                        .map(|row| {
                            format!("line={} byte={} cells={:?}", row.line, row.start, row.cells)
                        })
                        .collect();
                    println!(
                        "## [CHUNKED] SEMANTIC UNIT: entry_byte={} rows={:?} relation_indices={:?} evidence={:?} (proposed; no ownership inferred)",
                        unit.entry_row, unit.row_starts, unit.supporting_relations, evidence,
                    );
                }
                let hypothetical = llm_structure::hypothetical_units(&graph, &units);
                println!(
                    "## [CHUNKED] HYPOTHETICAL SEMANTIC UNITS: count={} (voted structural boundary, no lexical anchor; excluded from verified coverage and identity)",
                    hypothetical.len(),
                );
                for unit in &hypothetical {
                    println!(
                        "## [CHUNKED] HYPOTHETICAL SEMANTIC UNIT: entry_byte={} rows={:?} relation_indices={:?} (read-only, no fact verification or ownership)",
                        unit.entry_row, unit.row_starts, unit.supporting_relations,
                    );
                }
                // Enrich the diagnostic JSON only after the opt-in structure
                // analysis has produced voted relations. This never changes facts.
                {
                    let output = audit_output.clone();
                    let model = protocol_model::stage(
                        &checkpoint.candidates,
                        &source_windows,
                        &table_analysis,
                    )
                    .with_semantic_units(&graph, &units, &hypothetical);
                    let model_output = format!("{output}.protocol-model.json");
                    match serde_json::to_string_pretty(&model.with_source_entities(
                        &parameter_resolution,
                        &table_roles.enum_inventory,
                        &logical_groups,
                        &logical_rows,
                        &html_grids,
                    )) {
                        Ok(json) => {
                            if let Err(err) = fs::write(&model_output, format!("{json}\n")) {
                                eprintln!(
                                    "## [CHUNKED] SEMANTIC MODEL: unable to write {model_output:?}: {err}"
                                );
                            }
                        }
                        Err(err) => {
                            eprintln!("## [CHUNKED] SEMANTIC MODEL: serialization failed: {err}")
                        }
                    }
                }

                let (unit_counts, outside) =
                    llm_structure::unit_fact_coverage(&units, &coverage.unmatched_rows);
                let covered: usize = unit_counts.iter().map(|(_, count)| count).sum();
                println!(
                    "## [CHUNKED] SEMANTIC UNIT FACT COVERAGE: covered={} outside_or_ambiguous={} total={} (unmatched source-row occurrences; no fact validation or identity inferred)",
                    covered,
                    outside,
                    coverage.unmatched_rows.len(),
                );
                for (entry, count) in unit_counts {
                    println!(
                        "## [CHUNKED] SEMANTIC UNIT FACT COVERAGE ENTRY: entry_byte={} occurrences={} (exact lexer row membership; proposed only)",
                        entry, count,
                    );
                }
                let mut exact = 0usize;
                let mut unverified = 0usize;
                let mut outside = 0usize;
                for (row_start, evidence_ok) in &coverage.unmatched_evidence {
                    let matching_units = units
                        .iter()
                        .filter(|unit| unit.row_starts.contains(row_start))
                        .count();
                    if matching_units != 1 {
                        outside += 1;
                    } else if *evidence_ok {
                        exact += 1;
                    } else {
                        unverified += 1;
                    }
                }
                println!(
                    "## [CHUNKED] SEMANTIC UNIT EVIDENCE: exact_in_row={} unverified_in_unit={} outside_or_ambiguous={} total={} (exact quote at source anchor, within lexer row; read-only, no identity inferred)",
                    exact,
                    unverified,
                    outside,
                    coverage.unmatched_evidence.len(),
                );
                let tiers = llm_structure::tiered_unit_evidence(
                    &units,
                    &hypothetical,
                    &coverage.unmatched_evidence,
                );
                println!(
                    "## [CHUNKED] TIERED SEMANTIC UNIT EVIDENCE: lexical_exact={} lexical_unverified={} relational_exact={} relational_unverified={} outside_or_ambiguous={} total={} (exact quote within source lexer row only; no statement validation or message identity)",
                    tiers.lexical_exact,
                    tiers.lexical_unverified,
                    tiers.relational_exact,
                    tiers.relational_unverified,
                    tiers.outside_or_ambiguous,
                    coverage.unmatched_evidence.len(),
                );
                let remaining = llm_structure::remaining_unit_evidence(
                    &graph,
                    &units,
                    &hypothetical,
                    &coverage.unmatched_rows,
                );
                println!(
                    "## [CHUNKED] SEMANTIC EVIDENCE DISPOSITION: lexical_exact={} relational_exact={} structural_headings={} reserved_boundaries={} unresolved={} total={} (source structure and quote position only; no semantic validation or message identity)",
                    tiers.lexical_exact,
                    tiers.relational_exact,
                    remaining.structural_headings,
                    remaining.reserved_boundaries,
                    remaining.unresolved + tiers.lexical_unverified + tiers.relational_unverified,
                    coverage.unmatched_rows.len(),
                );
                for (line, row_start, reason) in
                    llm_structure::outside_unit_evidence(&graph, &units, &coverage.unmatched_rows)
                {
                    println!(
                        "## [CHUNKED] SEMANTIC UNIT OUTSIDE: line={} row_byte={} reason={} (source structure only; no identity inferred)",
                        line, row_start, reason,
                    );
                }
                println!(
                    "## [CHUNKED] SOURCE GRAPH: rows={} relations={} unresolved_assertions={} (read-only; no identity inferred)",
                    graph.rows.len(),
                    graph.relations.len(),
                    graph.assertions.len(),
                );
                for assertion in &graph.assertions {
                    let hypotheses: Vec<_> = assertion
                        .relations
                        .iter()
                        .map(|index| {
                            let relation = &graph.relations[*index];
                            format!(
                                "{}:{}->{}({}/{})",
                                relation.relation,
                                relation.earlier_row,
                                relation.later_row,
                                relation.votes,
                                relation.valid_attempts,
                            )
                        })
                        .collect();
                    println!(
                        "## [CHUNKED] SOURCE GRAPH ASSERTION: line={} row_byte={} lexer_kind={} hypotheses={:?} (no ownership inferred)",
                        assertion.source_line,
                        assertion.row_start,
                        assertion.lexer_kind,
                        hypotheses,
                    );
                }
                for (earlier, later, relation, votes) in ranked {
                    println!(
                        "## [CHUNKED] LLM STRUCTURE PROPOSAL: earlier_byte={} later_byte={} relation={} votes={}/{} (hypothesis only)",
                        earlier, later, relation, votes, valid,
                    );
                }
            }
        }
        if aifix_export_parameter_inventory {
            if !aifix_identity_replay {
                return WorkflowResult::Error(
                    "Parameter inventory export requires AIFIX_IDENTITY_REPLAY=1".into(),
                );
            }
            let stem = input
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("document");
            let destination = input.with_file_name(format!("{stem}_parameters-unverified.json"));
            if let Err(err) = export_parameter_inventory(&destination, &parameter_inventory) {
                return WorkflowResult::Error(err);
            }
            let definitions_destination =
                input.with_file_name(format!("{stem}_parameter-definitions.json"));
            if let Err(err) =
                export_parameter_inventory(&definitions_destination, &parameter_definitions)
            {
                return WorkflowResult::Error(err);
            }
            let entities_destination =
                input.with_file_name(format!("{stem}_parameter-entities.json"));
            if let Err(err) = export_parameter_inventory(
                &entities_destination,
                std::slice::from_ref(&parameter_resolution),
            ) {
                return WorkflowResult::Error(err);
            }
            println!(
                "## [CHUNKED] PARAMETER DEFINITIONS EXPORTED: {} rows to {}",
                parameter_definitions.len(),
                definitions_destination.display()
            );
            println!(
                "## [CHUNKED] PARAMETER INVENTORY EXPORTED: {} assertions to {} (unverified)",
                parameter_inventory.len(),
                destination.display()
            );
        }
        // Explicit, read-only deterministic replay. This deliberately stops
        // before fact auditing and publication; neither invokes the model nor
        // mutates the checkpoint or an existing output directory.
        if aifix_identity_replay {
            // Shadow-only structural replay. All positions are in the original
            // masked source; this never changes candidates or identity decisions.
            let explicit_tables: Vec<_> = table_analysis
                .blocks
                .iter()
                .filter_map(|block| match block {
                    simplelexer::tablelexer::DocumentChunk::Table(table) => Some(table),
                    _ => None,
                })
                .collect();
            println!(
                "## [CHUNKED] SIMPLELEXER TABLES: explicit={} rows={} cells={} (source syntax; no inferred ownership)",
                explicit_tables.len(),
                explicit_tables
                    .iter()
                    .map(|table| table.rows.len())
                    .sum::<usize>(),
                explicit_tables
                    .iter()
                    .flat_map(|table| table.rows.iter())
                    .map(|row| row.cells.len())
                    .sum::<usize>()
            );
            for item in &table_analysis.tables {
                let table = table_analysis.table(item);
                let grid = &item.grid;
                println!(
                    "## [CHUNKED] SIMPLELEXER TABLE: bytes={}..{} type={:?} rows={} columns={} grid_issues={} (observed only)",
                    table.span.start,
                    table.span.end,
                    table.table_type,
                    table.rows.len(),
                    grid.width,
                    grid.issues.len()
                );
            }
            let structure = source_tree::SourceTree::from_analysis(&table_analysis);
            let transitions = structure.transitions();
            println!(
                "## [CHUNKED] SOURCE TREE SHADOW: sections={} tables={} blocks={} transitions={}",
                structure.sections.len(),
                structure.tables.len(),
                structure.blocks.len(),
                transitions.len(),
            );
            for event in &transitions {
                println!(
                    "## [CHUNKED] SOURCE TREE TRANSITION: line={} kind={:?}",
                    event.line, event.kind
                );
            }
            // Markdown table syntax is not assumed for PDF-flattened rows.
            // Count pipe-containing lines outside recognized tables as a
            // diagnostic only: neither a table nor an owner is inferred.
            let flattened_candidates: Vec<usize> = masked_source
                .lines()
                .enumerate()
                .filter(|(line, text)| {
                    text.contains('|')
                        && !matches!(
                            structure.context_at_line(*line).and_then(|ctx| ctx.block),
                            Some(source_tree::BlockKind::Table(_))
                                | Some(source_tree::BlockKind::FencedCode)
                        )
                })
                .map(|(line, _)| line)
                .collect();
            let hypotheses = structure.layout_hypotheses(&masked_source);
            println!(
                "## [CHUNKED] SOURCE TREE HYPOTHESES: proposed_regions={} proposed_continuations={} (syntax evidence only; no semantic ownership)",
                hypotheses.len(),
                hypotheses
                    .iter()
                    .map(|region| region.relations.len())
                    .sum::<usize>()
            );
            for region in hypotheses.iter().take(40) {
                println!(
                    "## [CHUNKED] SOURCE TREE HYPOTHESIS: lines={}..{} status={:?} evidence={:?} relations={} source_lines={:?}",
                    region.start_line,
                    region.end_line,
                    region.status,
                    region.evidence,
                    region.relations.len(),
                    region
                        .relations
                        .iter()
                        .flat_map(|relation| relation.evidence_lines.iter().copied())
                        .collect::<std::collections::BTreeSet<_>>()
                );
            }
            // Opt-in LLM experiment: still read-only, never changes identity
            // decisions, checkpoint, or output files. Keep the model budget
            // bounded and show competing interpretations rather than a winner.
            if aifix_structure_llm_replay {
                let html_tables =
                    structure_inference::html_table_spans(&masked_source, &table_analysis);
                println!(
                    "## [CHUNKED] STRUCTURE HTML TABLES: observed_spans={:?} (syntax only)",
                    html_tables
                );
                let candidate_spans = hypotheses
                    .iter()
                    .take(12)
                    .map(|region| (region.start_line, region.end_line))
                    .chain(html_tables.iter().copied().take(12));
                let mut observed_regions = Vec::new();
                let mut all_proposals = Vec::new();
                for (region_start, region_end) in candidate_spans {
                    for (start, end) in
                        structure_inference::analysis_windows(&structure, region_start, region_end)
                    {
                        observed_regions.push((start, end));
                        let source_window =
                            structure_inference::source_window(&masked_source, start, end);
                        let response = match self.llm_call.run_text_step_limited_with_temperature(
                            structure_inference::PROMPT,
                            &source_window,
                            self.llm_call.max_tokens(),
                            0.0,
                        ) {
                            Ok(response) => response,
                            Err(err) => return WorkflowResult::LlmCallResult(err),
                        };
                        match structure_inference::evaluate(
                            &response,
                            &masked_source,
                            &structure,
                            start,
                            end,
                        ) {
                            Ok(alternatives) => {
                                println!(
                                    "## [CHUNKED] STRUCTURE LLM: region={}..{} accepted_alternatives={}",
                                    start,
                                    end,
                                    alternatives.len()
                                );
                                for (rank, candidate) in alternatives.iter().enumerate() {
                                    println!(
                                        "## [CHUNKED] STRUCTURE LLM ALTERNATIVE: rank={} kind={:?} lines={}..{} evidence_lines={:?} evidence_count={} structural_score={} reason={:?} (proposed only)",
                                        rank + 1,
                                        candidate.alternative.kind,
                                        candidate.alternative.start_line,
                                        candidate.alternative.end_line,
                                        candidate.alternative.evidence_lines,
                                        candidate.evidence_count,
                                        candidate.structural_score,
                                        candidate.alternative.reason
                                    );
                                }
                                all_proposals.extend(alternatives);
                            }
                            Err(err) => println!(
                                "## [CHUNKED] STRUCTURE LLM REJECTED: region={}..{} reason={}",
                                start, end, err
                            ),
                        }
                    }
                }
                let decisions = structure_inference::reconcile(
                    &masked_source,
                    &structure,
                    &observed_regions,
                    &all_proposals,
                );
                let explicit_rows = decisions
                    .iter()
                    .filter(|d| d.layout == structure_inference::LineLayout::PipeRow)
                    .count();
                let possible_continuations = decisions
                    .iter()
                    .filter(|d| d.layout == structure_inference::LineLayout::PossibleContinuation)
                    .count();
                println!(
                    "## [CHUNKED] STRUCTURE RECONCILED: covered_lines={} explicit_pipe_rows={} possible_continuations={} (read only)",
                    decisions.len(),
                    explicit_rows,
                    possible_continuations
                );
                let alignments = structure_inference::aligned_rows(
                    &masked_source,
                    &structure,
                    &observed_regions,
                    &decisions,
                );
                println!(
                    "## [CHUNKED] STRUCTURE ROW ALIGNMENTS: adjacent_equal_width={} (syntax evidence only; no cell ownership)",
                    alignments.len()
                );
                for edge in alignments.iter().take(40) {
                    println!(
                        "## [CHUNKED] STRUCTURE ROW ALIGNMENT: from={} to={} columns={} (proposed only)",
                        edge.from_line, edge.to_line, edge.columns
                    );
                }
                let fragments = structure_inference::fragment_contexts(
                    &masked_source,
                    &structure,
                    &observed_regions,
                    &decisions,
                );
                let row_candidates = fragments
                    .iter()
                    .filter(|f| f.shape == structure_inference::FragmentShape::RowCandidate)
                    .count();
                let cell_candidates = fragments
                    .iter()
                    .filter(|f| {
                        f.shape == structure_inference::FragmentShape::CellContinuationCandidate
                    })
                    .count();
                let ambiguous = fragments
                    .iter()
                    .filter(|f| f.shape == structure_inference::FragmentShape::Ambiguous)
                    .count();
                println!(
                    "## [CHUNKED] STRUCTURE FRAGMENT CONTEXTS: total={} row_candidates={} cell_continuation_candidates={} ambiguous={} (syntax only; no ownership)",
                    fragments.len(),
                    row_candidates,
                    cell_candidates,
                    ambiguous
                );
                for fragment in &fragments {
                    println!(
                        "## [CHUNKED] STRUCTURE FRAGMENT CONTEXT: line={} previous_row={:?} next_row={:?} shape={:?} (proposed only)",
                        fragment.line, fragment.previous_row, fragment.next_row, fragment.shape
                    );
                }
                for decision in decisions.iter().filter(|d| {
                    d.layout == structure_inference::LineLayout::PossibleContinuation
                        || (d.model_table_votes > 0 && d.model_prose_votes > 0)
                }) {
                    println!(
                        "## [CHUNKED] STRUCTURE RECONCILED LINE: line={} syntax={:?} table_votes={} prose_votes={} (no ownership)",
                        decision.line,
                        decision.layout,
                        decision.model_table_votes,
                        decision.model_prose_votes
                    );
                }
            }
            println!(
                "## [CHUNKED] SOURCE TREE FLATTENED CANDIDATES: pipe_lines_outside_tables={} (unclassified, no ownership inferred)",
                flattened_candidates.len()
            );
            for line in flattened_candidates.iter().take(40) {
                println!("## [CHUNKED] SOURCE TREE FLATTENED CANDIDATE: line={line}");
            }
            let gains = message_identity::flattened_table_identity_gains(
                &checkpoint.candidates,
                &source_windows,
                &source_starts,
                &masked_source,
            );
            println!(
                "## [CHUNKED] IDENTITY STRUCTURAL DIFF: unique_new_facts={}",
                gains.len()
            );
            for gain in gains {
                println!("## [CHUNKED] IDENTITY STRUCTURAL GAIN: {gain}");
            }
            let provenance = message_identity::flattened_gain_provenance_audit(
                &checkpoint.candidates,
                &source_windows,
                &source_starts,
                &masked_source,
            );
            let mut statuses: BTreeMap<String, usize> = BTreeMap::new();
            for record in &provenance {
                if let Some(status) = record
                    .split(" status=")
                    .nth(1)
                    .and_then(|part| part.split_whitespace().next())
                {
                    *statuses.entry(status.to_owned()).or_default() += 1;
                }
            }
            println!(
                "## [CHUNKED] IDENTITY STRUCTURAL PROVENANCE: audited={} statuses={statuses:?} (diagnostic only)",
                provenance.len()
            );
            for record in provenance {
                println!("## [CHUNKED] IDENTITY STRUCTURAL PROVENANCE FACT: {record}");
            }
            let inventory = message_identity::unresolved_fact_inventory_in_document(
                &checkpoint.candidates,
                &source_windows,
                &source_starts,
                &identity_context,
            );
            println!(
                "## [CHUNKED] UNRESOLVED FACT INVENTORY: occurrences={} (all failures, read-only; duplicates retained)",
                inventory.len()
            );
            let mut section_counts: BTreeMap<String, (usize, std::collections::BTreeSet<String>)> =
                BTreeMap::new();
            for record in &inventory {
                if let Some(section) = record
                    .split(" section=")
                    .nth(1)
                    .and_then(|rest| rest.split(" candidate=").next())
                {
                    let entry = section_counts.entry(section.to_owned()).or_default();
                    entry.0 += 1;
                    if let Some(candidate) = record
                        .split(" candidate=")
                        .nth(1)
                        .and_then(|rest| rest.split(" statement=").next())
                    {
                        entry.1.insert(candidate.to_owned());
                    }
                }
            }
            for (section, (count, candidates)) in section_counts {
                println!(
                    "## [CHUNKED] UNRESOLVED SECTION: count={count} distinct_candidates={} section={section} (diagnostic only; no ownership inferred)",
                    candidates.len()
                );
            }
            for record in inventory {
                println!("## [CHUNKED] UNRESOLVED FACT: {record}");
            }
            let references = message_identity::unresolved_message_reference_inventory(
                &checkpoint.candidates,
                &source_windows,
                &source_starts,
                &identity_context,
            );
            let multiple = references
                .iter()
                .filter(|record| record.contains("relation=multiple"))
                .count();
            let single = references
                .iter()
                .filter(|record| record.contains("relation=single"))
                .count();
            println!(
                "## [CHUNKED] UNRESOLVED MESSAGE REFERENCES: total={} multiple={multiple} single={single} none={} (statement-only hints; no ownership inferred)",
                references.len(),
                references.len() - multiple - single,
            );
            for reference in references {
                println!("## [CHUNKED] UNRESOLVED MESSAGE REFERENCE: {reference}");
            }
            for sample in message_identity::unresolved_history_samples(
                &checkpoint.candidates,
                &source_windows,
                &source_starts,
                &masked_source,
                30,
            ) {
                println!("## [CHUNKED] IDENTITY HISTORY UNRESOLVED: {sample}");
            }
            let blocked = message_identity::table_boundary_blocked_assignments(
                &checkpoint.candidates,
                &source_windows,
                &source_starts,
                &identity_context,
            );
            println!(
                "## [CHUNKED] TABLE OWNERSHIP BOUNDARY DIFF: blocked_unique_assignments={}",
                blocked.len()
            );
            for entry in blocked {
                println!("## [CHUNKED] TABLE OWNERSHIP BOUNDARY BLOCKED: {entry}");
            }
            let table_gains = message_identity::generic_table_identity_gains(
                &checkpoint.candidates,
                &source_windows,
                &source_starts,
                &identity_context,
            );
            println!(
                "## [CHUNKED] GENERIC TABLE DIFF: unique_changed_assignments={}",
                table_gains.len()
            );
            for gain in table_gains {
                println!("## [CHUNKED] GENERIC TABLE GAIN: {gain}");
            }
            let (groups, unresolved) = message_identity::resolved_source_facts_in_document(
                &checkpoint.candidates,
                &source_windows,
                &source_starts,
                &identity_context,
            );
            // Compare old resolver's source-backed assignments to structural
            // scopes. A table match is not a new identity decision.
            let mut scope_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
            let mut scope_samples = Vec::new();
            for (path, occurrences) in &groups {
                for (window, fact) in occurrences {
                    let Some(part) = parts.get(*window) else {
                        continue;
                    };
                    let Some(offset) = fact.source_byte_offset else {
                        continue;
                    };
                    let Some(absolute) = part.start_byte.checked_add(offset) else {
                        continue;
                    };
                    if absolute >= masked_source.len() || !masked_source.is_char_boundary(absolute)
                    {
                        continue;
                    }
                    let line = masked_source.as_bytes()[..absolute]
                        .iter()
                        .filter(|&&byte| byte == b'\n')
                        .count();
                    let context = structure.context_at_line(line);
                    let scope = match context.as_ref().and_then(|ctx| ctx.block) {
                        Some(source_tree::BlockKind::Table(_)) => "markdown_table",
                        Some(source_tree::BlockKind::FencedCode) => "fenced_code",
                        Some(source_tree::BlockKind::Prose) => "prose",
                        None => "no_block",
                    };
                    *scope_counts.entry(scope).or_default() += 1;
                    if scope_samples.len() < 40 && scope != "markdown_table" {
                        scope_samples.push(format!(
                            "line={line} legacy={path} syntax={scope} section={:?}",
                            context.map(|ctx| ctx.section_path).unwrap_or_default()
                        ));
                    }
                }
            }
            println!(
                "## [CHUNKED] SOURCE TREE LEGACY COMPARISON: positioned_by_syntax={scope_counts:?}"
            );
            for sample in scope_samples {
                println!("## [CHUNKED] SOURCE TREE LEGACY SAMPLE: {sample}");
            }
            let mut seen = std::collections::BTreeSet::new();
            let mut duplicates = 0_usize;
            let mut positioned = 0_usize;
            let mut projected = 0_usize;
            let mut by_message = BTreeMap::new();
            for (path, occurrences) in groups {
                for (window, fact) in occurrences {
                    let Some(part) = parts.get(window) else {
                        continue;
                    };
                    if let Some(offset) = fact.source_byte_offset {
                        let Some(absolute) = part.start_byte.checked_add(offset) else {
                            continue;
                        };
                        positioned += 1;
                        if !seen.insert((
                            path.clone(),
                            fact.statement.clone(),
                            absolute,
                            fact.evidence_quote.clone(),
                        )) {
                            duplicates += 1;
                            continue;
                        }
                    }
                    projected += 1;
                    *by_message.entry(path.clone()).or_insert(0_usize) += 1;
                }
            }
            println!(
                "## [CHUNKED] IDENTITY REPLAY (READ ONLY): projected={projected} duplicate_occurrences={duplicates} positioned={positioned} unresolved={unresolved} messages={}",
                by_message.len()
            );
            for (path, count) in by_message {
                println!("## [CHUNKED] IDENTITY REPLAY MESSAGE: {path} facts={count}");
            }
            return WorkflowResult::Ok;
        }
        if files.is_empty() {
            return WorkflowResult::Error("No protocol specifications were extracted".into());
        }
        files.entry("general.md".into()).or_insert_with(|| {
            "# General Protocol Rules\n\nNo shared rules were established from the source.".into()
        });
        files.entry("infrastructure.md".into()).or_insert_with(|| "# Infrastructure Contracts\n\nNo helper contracts were established from the source.".into());
        // P4: build the auditable projection from source-backed candidates
        // BEFORE reviewing facts. The model's proposed filenames are never
        // used as canonical identities. Existing non-message facts survive.
        // The version gate makes checkpoint resume idempotent.
        if checkpoint.identity_projection_version == 0 {
            let source_windows: Vec<&str> = parts.iter().map(|part| part.text.as_str()).collect();
            let (groups, mut unresolved) = message_identity::resolved_source_facts_in_document(
                &checkpoint.candidates,
                &source_windows,
                &source_starts,
                &identity_context,
            );
            checkpoint
                .facts
                .retain(|path, _| !path.starts_with("messages/"));
            files.retain(|path, _| !path.starts_with("messages/"));
            let mut accepted = 0_usize;
            let mut overlapping_duplicates = 0_usize;
            let mut seen_locations = std::collections::BTreeSet::new();
            for (path, occurrences) in groups {
                for (source_chunk, candidate_fact) in occurrences {
                    let Some(part) = parts.get(source_chunk) else {
                        unresolved += 1;
                        continue;
                    };
                    let Some(quote) = candidate_fact.evidence_quote else {
                        unresolved += 1;
                        continue;
                    };
                    let source_matches = if let Some(offset) = candidate_fact.source_byte_offset {
                        part.text.get(offset..offset.saturating_add(quote.len()))
                            == Some(quote.as_str())
                    } else {
                        // Checkpoints created before exact source positions.
                        part.text.contains(&quote)
                    };
                    if !source_matches {
                        unresolved += 1;
                        continue;
                    }
                    // Overlapping chunks may report the same physical source
                    // location. Deduplicate only exact positioned occurrences;
                    // legacy facts without offsets remain separate.
                    if let Some(offset) = candidate_fact.source_byte_offset {
                        let Some(absolute) = part.start_byte.checked_add(offset) else {
                            unresolved += 1;
                            continue;
                        };
                        if !seen_locations.insert((
                            path.clone(),
                            candidate_fact.statement.clone(),
                            absolute,
                            quote.clone(),
                        )) {
                            overlapping_duplicates += 1;
                            continue;
                        }
                    }
                    record_positioned_candidate_fact(
                        &mut checkpoint.facts,
                        &path,
                        candidate_fact.statement,
                        quote,
                        source_chunk,
                        part,
                        candidate_fact.source_byte_offset,
                    );
                    accepted += 1;
                }
            }
            if overlapping_duplicates > 0 {
                println!(
                    "## [CHUNKED] P4 OVERLAP DEDUP: {overlapping_duplicates} duplicate source occurrences"
                );
            }
            if unresolved > 0 {
                checkpoint.unresolved_findings = true;
            }
            let consolidated: usize = checkpoint
                .facts
                .iter()
                .filter(|(path, _)| path.starts_with("messages/"))
                .map(|(_, facts)| facts.len())
                .sum();
            println!(
                "## [CHUNKED] IDENTITY CONSOLIDATION: {accepted} source-backed candidate occurrences -> {consolidated} distinct typed message facts; {unresolved} unresolved candidate facts kept in checkpoint, not published"
            );
            checkpoint.identity_projection_version = 3;
            checkpoint.fact_audit_version = 8;
            checkpoint.fact_audit_cursor = 0;
            if checkpoint.audit.is_some() {
                checkpoint.unresolved_findings = true;
            }
            checkpoint.audit = None;
            // Persist the rebuilt projection too: resuming audit v2 must not
            // resurrect stale P3 message files from the checkpoint.
            checkpoint.files = files.clone();
            println!(
                "## [CHUNKED] RESET AUDIT: candidate consolidation before source-grounded fact review"
            );
            if let Err(err) = save_checkpoint(&checkpoint_file, &checkpoint) {
                return WorkflowResult::Error(err);
            }
        }
        let fact_keys: Vec<(String, usize)> = checkpoint
            .facts
            .iter()
            .flat_map(|(path, facts)| (0..facts.len()).map(move |index| (path.clone(), index)))
            .collect();
        if checkpoint.fact_audit_cursor > fact_keys.len() {
            return WorkflowResult::Error("Invalid fact audit checkpoint cursor".into());
        }
        while checkpoint.fact_audit_cursor < fact_keys.len() {
            let (path, index) = &fact_keys[checkpoint.fact_audit_cursor];
            let fact = checkpoint.facts[path][*index].clone();
            // Facts may appear under several candidate identities. Reuse an
            // already completed evidence review only for the same statement
            // and original source window; never infer identity from this.
            // Restrict the lookup to earlier cursor entries so resume behavior
            // is deterministic and an unreviewed sibling cannot be promoted.
            let prior_review = fact_keys[..checkpoint.fact_audit_cursor]
                .iter()
                .filter_map(|(previous_path, previous_index)| {
                    let previous = &checkpoint.facts[previous_path][*previous_index];
                    same_source_occurrence_for_audit(previous, &fact)
                        .then_some((previous.review, previous.evidence_quote.clone()))
                })
                .find(|(review, quote)| {
                    *review == FactReview::Unresolved
                        || quote.as_ref().is_some_and(|quote| {
                            parts.get(fact.source_chunk).is_some_and(|part| {
                                quote.chars().count() >= 12 && part.text.contains(quote)
                            })
                        })
                });
            if let Some((review, quote)) = prior_review {
                let current =
                    &mut checkpoint.facts.get_mut(path).expect("fact path exists")[*index];
                current.review = review;
                current.evidence_quote = quote;
                checkpoint.fact_audit_cursor += 1;
                if let Err(err) = save_checkpoint(&checkpoint_file, &checkpoint) {
                    return WorkflowResult::Error(err);
                }
                continue;
            }
            if fact.review == FactReview::Supported
                && fact.evidence_quote.as_ref().is_some_and(|quote| {
                    parts.get(fact.source_chunk).is_some_and(|part| {
                        quote.chars().count() >= 12 && part.text.contains(quote)
                    })
                })
            {
                checkpoint.fact_audit_cursor += 1;
                if let Err(err) = save_checkpoint(&checkpoint_file, &checkpoint) {
                    return WorkflowResult::Error(err);
                }
                continue;
            }
            let source = parts.get(fact.source_chunk).map(|part| part.text.as_str());
            let result = if let Some(source) = source {
                if fact.statement.chars().count() > 4_000 || source.trim().is_empty() {
                    Err("Oversized fact or empty source window".to_owned())
                } else {
                    // Reuse original source bytes without another model call
                    // when the fact itself is a verbatim, unique source span.
                    let local_quote = resolve_source_quote(source, &fact.statement)
                        .filter(|quote| overlapping_match_offsets(source, quote).nth(1).is_none());
                    if let Some(quote) = local_quote {
                        let current =
                            &mut checkpoint.facts.get_mut(path).expect("fact path exists")[*index];
                        current.evidence_quote = Some(quote);
                        current.review = FactReview::Supported;
                        checkpoint.fact_audit_cursor += 1;
                        if let Err(err) = save_checkpoint(&checkpoint_file, &checkpoint) {
                            return WorkflowResult::Error(err);
                        }
                        continue;
                    }
                    println!(
                        "## [CHUNKED] FACT AUDIT {}/{}: {path} fact {}",
                        checkpoint.fact_audit_cursor + 1,
                        fact_keys.len(),
                        index + 1
                    );
                    let context = format!(
                        "DESTINATION: {path}\nSOURCE WINDOW: {} (lines {}-{})\n\n=== FACT ===\n{}\n\n=== ORIGINAL SOURCE ===\n{}\n",
                        fact.source_chunk + 1,
                        fact.start_line,
                        fact.end_line,
                        fact.statement,
                        source
                    );
                    let prompt = r#"Find a verbatim quotation in ORIGINAL SOURCE that directly supports the FACT. Return ONLY JSON: {"evidence_quote":"exact source substring at least 12 characters"}. If there is no supporting quotation, return exactly UNSUPPORTED. Do not invent quotes or rewrite facts."#;
                    match self.llm_call.run_text_step_limited_with_temperature(
                        prompt,
                        &context,
                        self.llm_call.max_tokens().min(512),
                        0.0,
                    ) {
                        Ok(answer) if answer.trim() == "UNSUPPORTED" => {
                            Err("Model did not find supporting source evidence".to_owned())
                        }
                        Ok(answer) => verified_fact_quote(&answer, source),
                        Err(err) => return WorkflowResult::LlmCallResult(err),
                    }
                }
            } else {
                Err("Missing or unattributed original source window".to_owned())
            };
            let current = &mut checkpoint.facts.get_mut(path).expect("fact path exists")[*index];
            match result {
                Ok(quote) => {
                    current.evidence_quote = Some(quote);
                    current.review = FactReview::Supported;
                }
                Err(reason) => {
                    println!(
                        "## [CHUNKED] FACT WARNING: {path} fact {}: {reason}",
                        index + 1
                    );
                    current.evidence_quote = None;
                    current.review = FactReview::Unresolved;
                    checkpoint.unresolved_findings = true;
                }
            }
            checkpoint.fact_audit_cursor += 1;
            // Persist review outcome and cursor in the same atomic checkpoint.
            if let Err(err) = save_checkpoint(&checkpoint_file, &checkpoint) {
                return WorkflowResult::Error(err);
            }
        }
        // A fact that never passed the audit must prevent verified publication.
        if checkpoint
            .facts
            .values()
            .flatten()
            .any(|fact| fact.review != FactReview::Supported)
        {
            checkpoint.unresolved_findings = true;
        }
        // JSON is the published projection of immutable extracted assertions. The
        // audit never rewrites it independently of the facts in facts.json.
        for (path, facts) in &checkpoint.facts {
            files.insert(path.clone(), render_source_facts(facts));
        }
        checkpoint.files = files.clone();
        if let Err(err) = save_checkpoint(&checkpoint_file, &checkpoint) {
            return WorkflowResult::Error(err);
        }
        // Older checkpoints may already contain prompt envelopes from
        // responses accepted before the parser was hardened.
        for (path, body) in &files {
            if let Some(marker) = body.lines().find(|line| internal_workflow_marker(line)) {
                println!(
                    "## [CHUNKED] OUTPUT WARNING: internal workflow marker in {path}: {}; diagnostic draft only",
                    marker.trim()
                );
                checkpoint.unresolved_findings = true;
            }
        }
        // Never publish an unverified draft at the normal destination.
        // Keep the checkpoint so the unresolved findings can be revisited.
        let destination = if checkpoint.unresolved_findings {
            output.with_file_name(format!(
                "{}-unverified",
                output.file_name().unwrap_or_default().to_string_lossy()
            ))
        } else {
            output.clone()
        };
        // A completed unverified run retains its checkpoint. Re-running it
        // must be idempotent, but never silently accept stale or edited output.
        if destination.exists() {
            let expected_facts = match serde_json::to_value(&checkpoint.facts) {
                Ok(value) => value,
                Err(err) => return WorkflowResult::Error(err.to_string()),
            };
            let published_facts = fs::read(destination.join("facts.json"))
                .ok()
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
            let published_manifest = fs::read(destination.join("manifest.json"))
                .ok()
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
            let expected_paths = files
                .keys()
                .map(|path| path.trim_end_matches(".md").to_owned() + ".json")
                .collect::<Vec<_>>();
            let matching_manifest = published_manifest.as_ref().is_some_and(|manifest| {
                manifest.get("schema_version").and_then(|v| v.as_u64()) == Some(1)
                    && manifest.get("source").and_then(|v| v.as_str())
                        == Some(input.to_string_lossy().as_ref())
                    && manifest.get("verification").and_then(|v| v.as_str())
                        == Some(if checkpoint.unresolved_findings {
                            "unverified"
                        } else {
                            "reviewed"
                        })
                    && manifest.get("facts_file").and_then(|v| v.as_str()) == Some("facts.json")
                    && manifest
                        .get("files")
                        .and_then(|v| v.as_array())
                        .is_some_and(|paths| {
                            paths.iter().filter_map(|p| p.as_str()).collect::<Vec<_>>()
                                == expected_paths
                                    .iter()
                                    .map(String::as_str)
                                    .collect::<Vec<_>>()
                        })
                    && expected_paths
                        .iter()
                        .all(|path| destination.join(path).is_file())
            });
            if published_facts.as_ref() == Some(&expected_facts) && matching_manifest {
                println!(
                    "## [CHUNKED] OUTPUT ALREADY PUBLISHED {}",
                    destination.display()
                );
                return WorkflowResult::Ok;
            }
            return WorkflowResult::Error(format!(
                "Existing output differs from checkpoint or is incomplete: {}; preserved both output and checkpoint",
                destination.display()
            ));
        }
        match write_spec_directory(
            &destination,
            &files,
            &input,
            checkpoint.unresolved_findings,
            &checkpoint.source_windows,
            &checkpoint.facts,
        ) {
            Ok(()) => {
                if checkpoint.unresolved_findings {
                    println!(
                        "## [CHUNKED] WROTE UNVERIFIED DRAFT {}; unresolved verification findings remain; checkpoint retained",
                        destination.display()
                    );
                } else {
                    println!("## [CHUNKED] WROTE {}", destination.display());
                    if let Err(err) = fs::remove_file(&checkpoint_file) {
                        return WorkflowResult::Error(format!(
                            "Output published, but cannot remove checkpoint: {err}"
                        ));
                    }
                }
                WorkflowResult::Ok
            }
            Err(err) => WorkflowResult::Error(err),
        }
    }
}

#[cfg(test)]
#[path = "../../tests/workflows/chunked_transform_internal_test.rs"]
mod internal_tests;

#[cfg(test)]
#[path = "../../tests/workflows/chunked_transform_segmented_evidence_test.rs"]
mod segmented_evidence_tests;

#[cfg(test)]
mod extraction_context_structure_tests {
    use super::scoped_source_context;

    #[test]
    fn table_context_exposes_header_and_row_without_claiming_identity() {
        let source = "# Messages\n| Type | Description |\n| --- | --- |\n| q | lower |\n";
        let context = scoped_source_context(source, source.len());
        assert!(context.contains("Table columns: Type | Description"));
        assert!(context.contains("Row label candidate (unverified): q"));
        assert!(context.contains("not ownership evidence"));
        assert!(!context.contains("Active declaration:"));
    }

    #[test]
    fn continuation_row_is_hypothesis_only() {
        let source =
            "# Messages\n| Type | Description |\n| --- | --- |\n| Q | upper |\n| | continued |\n";
        let context = scoped_source_context(source, source.len());
        assert!(context.contains("Possible continuation row"));
        assert!(!context.contains("Row label candidate (unverified): Q"));
    }

    #[test]
    fn new_section_drops_previous_table_context() {
        let source = "# Messages\n| Type | Description |\n| --- | --- |\n| q | lower |\n# Other\nnew prose\n";
        let context = scoped_source_context(source, source.len());
        assert!(context.contains("Section: # Other"));
        assert!(!context.contains("Table columns:"));
        assert!(!context.contains("Row label candidate"));
    }
}
