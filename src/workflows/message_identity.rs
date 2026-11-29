// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! P4 staging model: collect names and facts without equating names with identity.
//! Consolidation must use document-wide source evidence, not string similarity.

use crate::utils::stringutils::{
    contains_delimited_literal, contains_quoted_literal, overlapping_match_offsets,
};
use serde::{Deserialize, Serialize};

/// Optional scope proposed by the extraction model. An omitted scope leaves
/// ownership open for document-wide resolution.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum AssertionScope {
    #[default]
    Unspecified,
    Document,
    Infrastructure,
}

impl AssertionScope {
    pub(super) fn is_unspecified(&self) -> bool {
        *self == Self::Unspecified
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct MessageCandidate {
    /// Stable within a collection; never derived from a suggested filename.
    pub id: String,
    /// Original, potentially free-form model/source label; not an identity.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub proposed_name: String,
    #[serde(default, skip_serializing_if = "AssertionScope::is_unspecified")]
    pub scope: AssertionScope,
    /// Source-attributed assertions pending semantic review.
    pub facts: Vec<CandidateFact>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct CandidateFact {
    pub statement: String,
    pub segment_id: String,
    pub evidence_quote: Option<String>,
    /// Exact byte position in the original source chunk; None in legacy checkpoints.
    #[serde(default)]
    pub source_byte_offset: Option<usize>,
    /// A recovery window matched multiple parent positions; never guess.
    #[serde(default)]
    pub source_locator_ambiguous: bool,
    /// Unique exact statement position in the parent chunk, if available.
    /// Diagnostic only; never substitutes for segment evidence or identity.
    #[serde(default)]
    pub statement_byte_offset: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg(test)]
pub(super) enum IdentityDecision {
    /// A source-grounded equivalence, not just matching normalized names.
    Merge {
        left: String,
        right: String,
        reason: String,
    },
    /// Distinct protocol identities, even if their human-readable names overlap.
    Split {
        left: String,
        right: String,
        reason: String,
    },
    /// Insufficient evidence: preserve both candidates and their facts.
    Unresolved {
        left: String,
        right: String,
        reason: String,
    },
}

/// Stage one candidate per extracted file without coalescing by label.
/// IDs include the source window and response file index to prevent accidental
/// collisions between identically named candidates in different windows.
#[cfg(test)]
pub(super) fn collect_candidates(
    source_window: usize,
    files: impl IntoIterator<Item = (String, Vec<CandidateFact>)>,
) -> Vec<MessageCandidate> {
    files
        .into_iter()
        .enumerate()
        .map(|(index, (proposed_name, facts))| MessageCandidate {
            id: format!("window-{source_window}-candidate-{index}"),
            proposed_name,
            scope: AssertionScope::Unspecified,
            facts,
        })
        .collect()
}

/// Locate a statement exactly once in the model-visible window and convert
/// to the parent chunk's coordinate system. Repeated or paraphrased statements
/// have no statement-specific locator.
fn unique_statement_in_parent(
    source: &str,
    statement: &str,
    parent_start: Option<usize>,
) -> Option<usize> {
    if statement.is_empty() {
        return None;
    }
    let parent_start = parent_start?;
    let mut matches = overlapping_match_offsets(source, statement);
    let at = matches.next()?;
    matches
        .next()
        .is_none()
        .then(|| parent_start.checked_add(at))
        .flatten()
}

#[cfg(test)]
#[path = "../../tests/workflows/message_identity_unique_statement_in_parent_tests.rs"]
mod unique_statement_in_parent_tests;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WindowAssertions<'a> {
    #[serde(borrow)]
    facts: Vec<&'a serde_json::value::RawValue>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WindowAssertion {
    statement: String,
    segment_id: String,
    #[serde(default)]
    scope: AssertionScope,
}

pub(super) type StagedAssertions = Result<(Vec<MessageCandidate>, usize), String>;

/// Recover valid siblings from a complete envelope. Only evidence from the
/// numbered window can enter staging. Scope neither supplies evidence nor
/// influences whether a valid locator can be staged.
pub(super) fn stage_window_assertions(
    response: &str,
    parent: &str,
    range: std::ops::Range<usize>,
    id_prefix: &str,
    offset: usize,
) -> StagedAssertions {
    let response = crate::utils::stringutils::strip_code_fences(response.trim());
    let response = response.trim();
    if !response.starts_with('{') {
        return Err("Assertion response must be a JSON object".into());
    }
    let envelope: WindowAssertions<'_> = serde_json::from_str(response)
        .map_err(|err| format!("Invalid assertion response: {err}"))?;
    let source = &parent[range.clone()];
    let segments = super::evidence_segments(source);
    let by_id: std::collections::HashMap<_, _> = segments
        .iter()
        .map(|segment| (segment.id.as_str(), segment))
        .collect();
    let mut candidates = Vec::new();
    let mut rejected = 0;
    for (index, value) in envelope.facts.into_iter().enumerate() {
        let stage = || -> Result<_, String> {
            if !value.get().starts_with('{') {
                return Err("Assertion entry must be a JSON object".into());
            }
            let entry: WindowAssertion = serde_json::from_str(value.get())
                .map_err(|err| format!("Invalid assertion fields: {err}"))?;
            let statement = entry.statement.trim();
            if statement.is_empty() || statement.chars().count() > 4_000 {
                return Err("Empty or oversized assertion".into());
            }
            let segment = by_id
                .get(entry.segment_id.as_str())
                .ok_or_else(|| format!("Unknown segment locator {:?}", entry.segment_id))?;
            Ok(MessageCandidate {
                id: format!("{id_prefix}{}", offset + candidates.len()),
                proposed_name: String::new(),
                scope: entry.scope,
                facts: vec![CandidateFact {
                    statement: statement.to_owned(),
                    segment_id: entry.segment_id,
                    evidence_quote: Some(segment.text.clone()),
                    source_byte_offset: Some(range.start + segment.byte_offset),
                    source_locator_ambiguous: false,
                    statement_byte_offset: unique_statement_in_parent(
                        source,
                        statement,
                        Some(range.start),
                    ),
                }],
            })
        };
        match stage() {
            Ok(candidate) => candidates.push(candidate),
            Err(reason) => {
                rejected += 1;
                println!(
                    "## [CHUNKED] REJECT ASSERTION {id_prefix} byte {} entry {index}: {reason}",
                    range.start
                );
            }
        }
    }
    Ok((candidates, rejected))
}

/// Conservative document-wide classification. Only an explicit, consistent
/// source type is sufficient to assign a candidate to a canonical identity.
/// The model-proposed filename is never identity evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum CandidateIdentity {
    Resolved(String),
    Unresolved,
}

pub(super) fn declared_candidate_type(candidate: &MessageCandidate) -> Option<String> {
    let mut declared = None;
    for fact in &candidate.facts {
        let Some(quote) = fact.evidence_quote.as_deref() else {
            continue;
        };
        let Some(letter) = explicit_identity_label(quote.trim().trim_start_matches('#').trim())
        else {
            continue;
        };
        if declared
            .as_ref()
            .is_some_and(|previous| previous != &letter)
        {
            return None;
        }
        declared = Some(letter);
    }
    declared
}

pub(super) fn classify_candidate(candidate: &MessageCandidate) -> CandidateIdentity {
    match declared_candidate_type(candidate) {
        Some(identifier) => CandidateIdentity::Resolved(identifier),
        None => CandidateIdentity::Unresolved,
    }
}

pub(super) fn identity_counts(candidates: &[MessageCandidate]) -> (usize, usize, usize) {
    let mut resolved = 0;
    let mut unresolved = 0;
    let mut unresolved_facts = 0;
    for candidate in candidates {
        match classify_candidate(candidate) {
            CandidateIdentity::Resolved(_) => resolved += 1,
            CandidateIdentity::Unresolved => {
                unresolved += 1;
                unresolved_facts += candidate.facts.len();
            }
        }
    }
    (resolved, unresolved, unresolved_facts)
}

/// Count distinct source-backed assertions across all proposed message identities.
/// This is an inventory, not an identity merge: a repeated assertion can still
/// belong to multiple candidates. The evidence text is part of the key so
/// similar wording with different provenance is not silently collapsed.
pub(super) fn distinct_source_fact_count(candidates: &[MessageCandidate]) -> usize {
    let mut distinct = std::collections::BTreeSet::new();
    for candidate in candidates {
        for fact in &candidate.facts {
            distinct.insert((
                fact.statement.trim(),
                fact.evidence_quote.as_deref().unwrap_or(""),
            ));
        }
    }
    distinct.len()
}

/// A candidate ID encodes its original extraction/coverage source window.
/// Never derive provenance from the model's suggested filename.
pub(super) fn source_window_index(id: &str) -> Option<usize> {
    let suffix = id.strip_prefix("coverage-").unwrap_or(id);
    let rest = suffix.strip_prefix("window-")?;
    let (window, _) = rest.split_once("-candidate-")?;
    window.parse().ok()
}

/// Resolve a type within one uninterrupted table-like source block.
/// Unlike the legacy twelve-line lookback, a long table may carry its
/// declaration across arbitrarily many rows. A blank line, heading or
/// non-table prose is a hard boundary; never inherit across sections.
fn table_block_type_for_line(source: &str, line_index: usize) -> Option<String> {
    let lines: Vec<&str> = source.lines().collect();
    let current = lines.get(line_index)?.trim();
    if !current.contains('|') {
        return None;
    }
    for index in (0..=line_index).rev() {
        let line = lines[index].trim();
        if line.is_empty() || line.starts_with('#') {
            break;
        }
        if !line.contains('|') {
            break;
        }
        if let Some(letter) = explicit_identity_label(line) {
            return Some(letter);
        }
    }
    None
}

// A table caption ends a flattened table irrespective of the document's
// numbering scheme (e.g. "Table A-2.", "Table 17.", "Table 2-2.").
fn is_table_caption(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("Table ") else {
        return false;
    };
    let identifier = rest.split_whitespace().next().unwrap_or("");
    identifier
        .chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_alphanumeric())
        && identifier
            .chars()
            .any(|ch| ch.is_ascii_digit() || ch == '-')
}

/// PDF-to-Markdown conversion sometimes flattens a message table into
/// consecutive prose lines. Within the message-type table only, a row's
/// explicit `Type: X |` cell owns following continuation lines until the next
/// declaration, heading or table boundary. Blank lines alone are not
/// sufficient boundaries in these converted tables.
#[cfg(test)]
fn flattened_message_table_type(source: &str, line_index: usize) -> Option<String> {
    let lines: Vec<&str> = source.lines().collect();
    let mut in_message_table = false;
    for line in lines.iter().take(line_index + 1) {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            // Structural context, not a specification-specific section number.
            // A new heading always ends the preceding table's ownership.
            in_message_table = trimmed
                .trim_start_matches('#')
                .trim()
                .to_ascii_lowercase()
                .contains("message types");
        }
    }
    if !in_message_table {
        return None;
    }
    // Follow the table's structural boundaries, not an arbitrary number
    // of lines. Converted table cells can span many physical lines.
    // Stop at any new declaration (including malformed ones), heading,
    // caption, fence or table header. Never infer identity from filenames.
    for index in (0..=line_index).rev() {
        let line = lines[index].trim();
        if line.starts_with('#')
            || line.starts_with("```")
            || is_table_caption(line)
            || line.starts_with("| Type")
            || line.starts_with("| ---")
        {
            break;
        }
        if let Some(letter) = explicit_identity_label(line) {
            return line.contains('|').then_some(letter);
        }
        if line.starts_with("Type:") || line.starts_with("| Type:") {
            break;
        }
    }
    None
}

#[cfg(test)]
#[path = "../../tests/workflows/message_identity_structural_table_ownership_tests.rs"]
mod structural_table_ownership_tests;

/// Structural nodes carry source positions, not inferred protocol identities.
/// A table row may be perfectly located while its message owner remains unknown.
#[derive(Debug)]
#[allow(dead_code)] // Structural metadata is retained for later source-backed consumers.
struct SourceSection {
    heading_line: usize,
    level: usize,
    parent: Option<usize>,
}

#[derive(Debug)]
#[allow(dead_code)] // Structural metadata is retained for later source-backed consumers.
struct SourceTree {
    sections: Vec<SourceSection>,
    /// Each source line's innermost enclosing heading.
    section_at_line: Vec<Option<usize>>,
}

impl SourceTree {
    #[cfg(test)]
    fn from_document(document: &str) -> Self {
        let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(document);
        Self::from_analysis(&analysis)
    }

    fn from_analysis(analysis: &simplelexer::tablelexer::DocumentAnalysis) -> Self {
        let mut sections = Vec::new();
        let mut section_at_line = Vec::new();
        let mut offset = 0;
        let mut next_heading = 0;
        for (line_index, line) in analysis.source.split_inclusive('\n').enumerate() {
            let end = offset + line.len();
            while let Some(heading) = analysis.headings.get(next_heading) {
                if heading.span.start >= end {
                    break;
                }
                let path = analysis.heading_path_at(heading.span.start);
                let parent = path.iter().rev().nth(1).copied();
                sections.push(SourceSection {
                    heading_line: line_index,
                    level: heading.level,
                    parent,
                });
                next_heading += 1;
            }
            section_at_line.push(analysis.heading_path_at(end - 1).last().copied());
            offset = end;
        }
        Self {
            sections,
            section_at_line,
        }
    }

    /// A flattened table may have lost its pipe delimiters on continuation
    /// lines. Require a real table header and an explicit one-letter Type row;
    /// never infer ownership from prose or from a section heading alone.
    fn flattened_table_owner(&self, document: &str, line_index: usize) -> Option<String> {
        let lines: Vec<&str> = document.lines().collect();
        let mut header_seen = false;
        let mut owner = None;
        let mut in_fence = false;
        for (index, raw) in lines.iter().enumerate().take(line_index + 1) {
            let line = raw.trim();
            if line.starts_with("```") {
                in_fence = !in_fence;
                header_seen = false;
                owner = None;
            }
            if in_fence {
                continue;
            }
            if line.starts_with('#') || is_table_caption(line) {
                header_seen = false;
                owner = None;
            } else if line.starts_with("Type | Description |")
                || line.starts_with("| Type | Description |")
            {
                header_seen = true;
                owner = None;
            } else if header_seen && (line.starts_with("Type:") || line.starts_with("| Type:")) {
                owner = explicit_identity_label(line).filter(|_| line.contains('|'));
            }
            if index == line_index {
                return if self.section_at_line.get(index).is_some() {
                    owner
                } else {
                    None
                };
            }
        }
        None
    }

    fn section(&self, line: usize) -> Option<&SourceSection> {
        self.section_at_line
            .get(line)
            .and_then(|index| index.map(|i| &self.sections[i]))
    }
}

#[cfg(test)]
#[path = "../../tests/workflows/message_identity_source_tree_tests.rs"]
mod source_tree_tests;

#[cfg(test)]
#[path = "../../tests/workflows/message_identity_parameter_row_audit_tests.rs"]
mod parameter_row_audit_tests;

/// Source tree projected onto physical lines. Headings delimit sections;
/// explicit table rows can supply ownership evidence within them.
/// No ownership is inferred from candidate filenames or semantic keywords.
struct SourceStructure {
    tree: SourceTree,
    table_owners: Vec<Option<String>>,
    fences: Vec<std::ops::Range<usize>>,
    explicit_table_owners: Vec<Option<String>>,
    table_row_owners: Vec<(std::ops::Range<usize>, String)>,
    original_html_rows: Vec<(std::ops::Range<usize>, Option<String>)>,
    // Every observed message-table row, including rows without a declared type.
    // An untyped row is a boundary, not permission to use line-based fallback.
    table_row_ranges: Vec<std::ops::Range<usize>>,
    explicit_table_lines: Vec<bool>,
    potential_table_lines: Vec<bool>,
}

impl SourceStructure {
    fn from_document(document: &str) -> Self {
        let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(document);
        Self::from_analysis(document, &analysis)
    }

    fn from_analysis(document: &str, analysis: &simplelexer::tablelexer::DocumentAnalysis) -> Self {
        let mut table_owners = Vec::new();
        let mut in_message_table = false;
        let mut table_owner = None;
        let mut in_pipe_table = false;
        let fences: Vec<_> = analysis
            .fences
            .iter()
            .map(|span| span.start..span.end)
            .collect();

        let lines: Vec<&str> = document.lines().collect();
        // Prefilter explicit tables once with simplelexer. Keep pipe-bearing
        // lines as candidates because PDF conversion may have lost separators.
        let mut potential_table_lines = vec![false; lines.len()];
        let mut explicit_table_owners = vec![None; lines.len()];
        let mut table_row_owners = Vec::new();
        let mut table_row_ranges = Vec::new();
        let mut explicit_table_lines = vec![false; lines.len()];
        for item in &analysis.tables {
            let table = analysis.table(item);
            // Resolve table rows through Simplelexer's format-independent
            // logical grid. Source spans are authoritative even when multiple
            // rows occupy the same physical line.
            let grid = &item.grid;
            let cell_at = |row_index: usize, column: usize| {
                grid.placements.iter().find_map(|placement| {
                    (placement.column == column
                        && placement.row <= row_index
                        && row_index < placement.row + placement.rowspan)
                        .then(|| &table.rows[placement.row].cells[placement.cell])
                })
            };
            let is_message_table = (0..table.rows.len()).any(|row_index| {
                cell_at(row_index, 0).is_some_and(|cell| cell.text.trim() == "Type")
                    && grid.placements.iter().any(|placement| {
                        placement.row == row_index
                            && table.rows[placement.row].cells[placement.cell].text.trim()
                                == "Description"
                    })
            });
            if is_message_table {
                for (row_index, row) in table.rows.iter().enumerate() {
                    table_row_ranges.push(row.span.start..row.span.end);
                    let declared = cell_at(row_index, 0).and_then(|cell| {
                        let text = cell.text.trim();
                        // The existing table-role recognizer is still a legacy policy.
                        // Do not interpret its header or multi-word prose as an identifier.
                        (!text.is_empty()
                            && text != "Type"
                            && text.chars().all(|ch| ch.is_alphanumeric() || ch == '_'))
                        .then(|| text.to_owned())
                    });
                    if let Some(letter) = declared {
                        table_row_owners.push((row.span.start..row.span.end, letter));
                    }
                }
            }
            let start = document[..table.span.start]
                .bytes()
                .filter(|&byte| byte == b'\n')
                .count();
            let end = document[..table.span.end]
                .bytes()
                .filter(|&byte| byte == b'\n')
                .count()
                + usize::from(
                    table.span.end > 0 && document.as_bytes()[table.span.end - 1] != b'\n',
                );
            // A lexer-recognized table has an explicit boundary. Resolve
            // declarations only within that table, never across adjacent ones.
            let mut owner = None;
            for line in start..end.min(lines.len()) {
                let raw = lines[line].trim();
                if let Some(letter) = explicit_identity_label(raw) {
                    owner = Some(letter);
                }
                potential_table_lines[line] = true;
                explicit_table_lines[line] = true;
                explicit_table_owners[line] = owner.clone();
            }
        }
        let mut offset = 0;
        let mut fence_index = 0;
        for (index, raw) in document.split_inclusive('\n').enumerate() {
            let end = offset + raw.len();
            while fences
                .get(fence_index)
                .is_some_and(|fence| fence.end <= offset)
            {
                fence_index += 1;
            }
            let fenced = fences
                .get(fence_index)
                .is_some_and(|fence| fence.start < end);
            offset = end;
            if fenced {
                table_owner = None;
                in_pipe_table = false;
                table_owners.push(None);
                continue;
            }
            let line = raw.trim();
            if line.contains('|') {
                potential_table_lines[index] = true;
            }
            if line.starts_with('#') {
                in_message_table = line
                    .trim_start_matches('#')
                    .trim()
                    .to_ascii_lowercase()
                    .contains("message types");
                table_owner = None;
                in_pipe_table = false;
            }
            // A row is owned only inside a declared message-type table.
            // In converted/flattened tables blank lines can occur inside cells;
            // Markdown pipe tables instead end at their first non-row.
            if in_message_table {
                if is_table_caption(line) || line.starts_with("| Type") || line.starts_with("| ---")
                {
                    table_owner = None;
                    in_pipe_table = line.starts_with('|');
                } else if line.starts_with("Type:") || line.starts_with("| Type:") {
                    table_owner = explicit_identity_label(line).filter(|_| line.contains('|'));
                    in_pipe_table = line.starts_with('|');
                } else if in_pipe_table && !line.starts_with('|') && !line.is_empty() {
                    table_owner = None;
                    in_pipe_table = false;
                }
                table_owners.push(table_owner.clone());
            } else {
                table_owners.push(None);
            }
        }
        Self {
            tree: SourceTree::from_analysis(analysis),
            table_owners,
            fences,
            potential_table_lines,
            explicit_table_owners,
            table_row_owners,
            original_html_rows: Vec::new(),
            table_row_ranges,
            explicit_table_lines,
        }
    }

    /// Translate original table-row ownership across normalization. Ordinary prose,
    /// headings and table-free documents retain the existing resolver path.
    fn with_original_table_rows(
        mut self,
        original: &str,
        pre_normalized: &str,
        original_analysis: &simplelexer::tablelexer::DocumentAnalysis,
        row_spans: &[simplelexer::tablelexer::RowTextMapping],
    ) -> Self {
        let original_structure = Self::from_analysis(original, original_analysis);
        for mapping in row_spans {
            let source_span = &mapping.source;
            let normalized_span = &mapping.rendered;
            // Normalization can synthesize labels such as `Type:` from
            // arbitrary HTML headers. Resolve transformed rows using the
            // original grid whenever the mapping names a source HTML row.
            let Some((source_table, source_row)) =
                original_analysis.source_row_at(source_span.start)
            else {
                continue;
            };
            let matched_row = source_row.span.start == source_span.start
                && source_row.span.end == source_span.end
                && original
                    .get(source_span.clone())
                    .is_some_and(|text| pre_normalized.get(source_span.clone()) == Some(text));
            if !matched_row {
                continue;
            }
            let original_owner = original_structure
                .table_row_owners
                .iter()
                .find(|(range, _)| range == source_span)
                .map(|(_, owner)| owner.clone());
            if source_table.table_type == simplelexer::tablelexer::TableType::Html {
                self.original_html_rows
                    .push((normalized_span.clone(), original_owner.clone()));
            }
            if original_structure.table_row_ranges.contains(source_span) {
                self.table_row_ranges.push(normalized_span.clone());
            }
            if let Some(owner) = original_owner {
                self.table_row_owners.push((normalized_span.clone(), owner));
            }
        }
        self
    }

    fn is_message_table_row_at(&self, byte_offset: usize) -> bool {
        self.table_row_ranges
            .iter()
            .any(|range| range.contains(&byte_offset))
    }

    /// Outer Some denotes a rendered original HTML row. The inner value
    /// exists only when the original source established a message owner.
    fn original_html_row_owner(&self, byte_offset: usize) -> Option<Option<&str>> {
        self.original_html_rows
            .iter()
            .find(|(span, _)| span.contains(&byte_offset))
            .map(|(_, owner)| owner.as_deref())
    }

    fn table_row_type_at(&self, byte_offset: usize) -> Option<String> {
        if let Some(owner) = self.original_html_row_owner(byte_offset) {
            return owner.map(str::to_owned);
        }
        self.table_row_owners
            .iter()
            .find(|(range, _)| range.contains(&byte_offset))
            .map(|(_, letter)| letter.clone())
    }

    fn is_explicit_table_line(&self, line_index: usize) -> bool {
        self.explicit_table_lines
            .get(line_index)
            .copied()
            .unwrap_or(false)
    }

    fn explicit_table_type(&self, line_index: usize) -> Option<String> {
        self.explicit_table_owners
            .get(line_index)
            .cloned()
            .flatten()
    }

    fn is_potential_table_line(&self, line_index: usize) -> bool {
        self.potential_table_lines
            .get(line_index)
            .copied()
            .unwrap_or(false)
    }

    fn table_type(&self, line_index: usize) -> Option<String> {
        // Section boundaries are independent of message ownership.
        let _structural_section = self.tree.section(line_index);
        self.table_owners.get(line_index).cloned().flatten()
    }

    fn overlaps_fence(&self, start: usize, end: usize) -> bool {
        self.fences
            .iter()
            .any(|fence| start < fence.end && fence.start < end)
    }
}

/// Resolve an individual fact against its own original source window.
/// An explicit type in the statement or source line wins only if consistent.
/// A preceding standalone Type heading may own contiguous following lines.
/// Multiple occurrences of the same quote are ambiguous unless they all
/// imply the same explicit identity. Never use the proposed filename.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResolutionFailure {
    AmbiguousLocator,
    MissingEvidence,
    InvalidLocator,
    NoSourceType,
    ConflictingType,
}

fn resolve_fact_type(source: &str, fact: &CandidateFact) -> Result<String, ResolutionFailure> {
    use ResolutionFailure as Failure;
    if fact.source_locator_ambiguous {
        return Err(Failure::AmbiguousLocator);
    }
    let quote = fact
        .evidence_quote
        .as_deref()
        .filter(|q| !q.trim().is_empty())
        .ok_or(Failure::MissingEvidence)?;
    let line_index = if let Some(offset) = fact.source_byte_offset {
        let end = offset
            .checked_add(quote.len())
            .ok_or(Failure::InvalidLocator)?;
        if source.get(offset..end) != Some(quote) {
            return Err(Failure::InvalidLocator);
        }
        crate::utils::stringutils::line_index_at_byte_offset(source, offset)
            .ok_or(Failure::InvalidLocator)?
    } else {
        let segments = super::evidence_segments(source);
        if let Some(segment) = segments
            .iter()
            .find(|segment| segment.id == fact.segment_id)
            .filter(|segment| {
                segment.text.trim_end_matches('\n').trim_end_matches('\r')
                    == quote.trim_end_matches('\n').trim_end_matches('\r')
            })
        {
            segment.line_index
        } else {
            let mut matches = overlapping_match_offsets(source, quote);
            let offset = matches.next().ok_or(Failure::InvalidLocator)?;
            if matches.next().is_some() {
                return Err(Failure::AmbiguousLocator);
            }
            crate::utils::stringutils::line_index_at_byte_offset(source, offset)
                .ok_or(Failure::InvalidLocator)?
        }
    };
    // Independent ownership signals must agree. A nearby heading cannot
    // silently override a contradictory declaration in a table.
    let line = source
        .lines()
        .nth(line_index)
        .ok_or(Failure::InvalidLocator)?
        .trim()
        .trim_start_matches('#')
        .trim();
    let signals = [
        explicit_identity_label(line),
        section_identity_label(source, line_index),
        table_block_type_for_line(source, line_index),
    ];
    let mut declared = None;
    for signal in signals.into_iter().flatten() {
        if declared
            .as_ref()
            .is_some_and(|previous| previous != &signal)
        {
            return Err(Failure::ConflictingType);
        }
        declared = Some(signal);
    }
    let source_type = declared.ok_or(Failure::NoSourceType)?;
    if let Some(stated) = explicit_identity_label(&fact.statement)
        && stated != source_type
    {
        return Err(Failure::ConflictingType);
    }
    Ok(source_type)
}

// Resolve against the complete normalized document, using the verified
// chunk-relative byte offset. This preserves ownership across chunk boundaries
// without trusting the model's proposed filename or its remembered context.
#[cfg(test)]
fn resolve_fact_type_in_document(
    window: &str,
    window_start: usize,
    document: &str,
    fact: &CandidateFact,
) -> Result<String, ResolutionFailure> {
    let structure = SourceStructure::from_document(document);
    resolve_fact_type_with_flattened_tables(window, window_start, document, fact, true, &structure)
}

fn resolve_fact_type_with_flattened_tables(
    window: &str,
    window_start: usize,
    document: &str,
    fact: &CandidateFact,
    include_flattened_tables: bool,
    structure: &SourceStructure,
) -> Result<String, ResolutionFailure> {
    let local = resolve_fact_type(window, fact);
    if matches!(
        local,
        Err(ResolutionFailure::AmbiguousLocator
            | ResolutionFailure::MissingEvidence
            | ResolutionFailure::InvalidLocator)
    ) {
        return local;
    }
    let offset = fact
        .source_byte_offset
        .ok_or(ResolutionFailure::InvalidLocator)?;
    let quote = fact
        .evidence_quote
        .as_deref()
        .ok_or(ResolutionFailure::MissingEvidence)?;
    let absolute = window_start
        .checked_add(offset)
        .ok_or(ResolutionFailure::InvalidLocator)?;
    let end = absolute
        .checked_add(quote.len())
        .ok_or(ResolutionFailure::InvalidLocator)?;
    if document.get(absolute..end) != Some(quote) {
        return Err(ResolutionFailure::InvalidLocator);
    }
    // Code blocks can provide evidence for later interpretation. Syntax alone
    // supplies no declaration or ownership for their contents.
    if structure.overlaps_fence(absolute, end) {
        return Err(ResolutionFailure::NoSourceType);
    }
    if let Some(owner) = structure.original_html_row_owner(absolute) {
        let identifier = owner.ok_or(ResolutionFailure::NoSourceType)?;
        if explicit_identity_label(&fact.statement).is_some_and(|stated| stated != identifier) {
            return Err(ResolutionFailure::ConflictingType);
        }
        return Ok(identifier.to_owned());
    }
    if local == Err(ResolutionFailure::ConflictingType) {
        return local;
    }
    // The HTML row is a stronger source locator than its physical line:
    // PDF conversions frequently put an entire multi-message table on one line.
    if let Some(letter) = structure.table_row_type_at(absolute) {
        if explicit_identity_label(&fact.statement).is_some_and(|stated| stated != letter) {
            return Err(ResolutionFailure::ConflictingType);
        }
        if let Ok(local_letter) = local
            && local_letter != letter
        {
            return Err(ResolutionFailure::ConflictingType);
        }
        return Ok(letter);
    }
    // A recognized HTML message row without a type must not inherit an
    // unrelated declaration from the surrounding physical source line.
    if structure.is_message_table_row_at(absolute) {
        return Err(ResolutionFailure::NoSourceType);
    }
    let line = crate::utils::stringutils::line_index_at_byte_offset(document, absolute)
        .ok_or(ResolutionFailure::InvalidLocator)?;
    let source_line = document
        .lines()
        .nth(line)
        .ok_or(ResolutionFailure::InvalidLocator)?;
    let mut declared = None;
    for signal in [
        explicit_identity_label(source_line),
        section_identity_label(document, line),
        structure.explicit_table_type(line).or_else(|| {
            (structure.is_potential_table_line(line) && !structure.is_explicit_table_line(line))
                .then(|| table_block_type_for_line(document, line))
                .flatten()
        }),
        structure.table_type(line),
        include_flattened_tables
            .then(|| structure.tree.flattened_table_owner(document, line))
            .flatten(),
    ]
    .into_iter()
    .flatten()
    {
        if declared.as_ref().is_some_and(|old| old != &signal) {
            return Err(ResolutionFailure::ConflictingType);
        }
        declared = Some(signal);
    }
    if let (Ok(local_letter), Some(document_letter)) = (&local, declared.as_ref())
        && local_letter != document_letter
    {
        return Err(ResolutionFailure::ConflictingType);
    }
    let letter = declared
        .or_else(|| local.ok())
        .ok_or(ResolutionFailure::NoSourceType)?;
    if explicit_identity_label(&fact.statement).is_some_and(|stated| stated != letter) {
        return Err(ResolutionFailure::ConflictingType);
    }
    Ok(letter)
}

#[cfg(test)]
#[path = "../../tests/workflows/message_identity_html_row_identity_tests.rs"]
mod html_row_identity_tests;

#[cfg(test)]
#[path = "../../tests/workflows/message_identity_source_structure_tests.rs"]
mod source_structure_tests;

#[cfg(test)]
#[path = "../../tests/workflows/message_identity_example_identity_tests.rs"]
mod example_identity_tests;

/// A source-ordered history probe. This is deliberately diagnostic: a previous
/// type declaration is context, not automatically proof of ownership. The
/// replay can expose where the current strict resolver loses that context.
pub(super) fn unresolved_history_samples(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    document: &str,
    limit: usize,
) -> Vec<String> {
    let structure = SourceStructure::from_document(document);
    let mut facts = Vec::new();
    for candidate in candidates {
        let Some(index) = source_window_index(&candidate.id) else {
            continue;
        };
        let Some((window, start)) = sources.get(index).zip(starts.get(index)) else {
            continue;
        };
        for fact in &candidate.facts {
            if !matches!(
                resolve_fact_type_with_flattened_tables(
                    window, *start, document, fact, true, &structure
                ),
                Err(ResolutionFailure::NoSourceType)
            ) {
                continue;
            }
            let Some(offset) = fact.source_byte_offset else {
                continue;
            };
            let Some(absolute) = start.checked_add(offset) else {
                continue;
            };
            facts.push((absolute, fact.statement.as_str()));
        }
    }
    facts.sort_unstable();
    // Sample across the whole document instead of showing only the first
    // unresolved rows (which tend to cluster in the same early table).
    facts.dedup_by_key(|(absolute, _)| *absolute);
    let count = facts.len();
    if limit == 0 {
        return Vec::new();
    }
    let stride = count.div_ceil(limit);
    let mut samples = Vec::new();
    for (absolute, statement) in facts.into_iter().step_by(stride.max(1)) {
        let Some(prefix) = document.get(..absolute) else {
            continue;
        };
        let line_number = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
        let mut last_declaration = None;
        let mut last_heading = None;
        for (index, line) in prefix.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with('#') {
                last_heading = Some((index + 1, trimmed));
            }
            // Only a standalone declaration is eligible for a history hint.
            // Inline table references and examples are not active headings.
            let heading = trimmed.trim_start_matches('#').trim();
            if heading.starts_with("Type:")
                && explicit_identity_label(heading).is_some()
                && heading
                    .strip_prefix("Type:")
                    .is_some_and(|rest| rest.trim().len() == 1)
            {
                last_declaration = Some((index + 1, heading));
            }
        }
        let declaration = last_declaration
            .map(|(line, value)| format!("line {line}: {value}"))
            .unwrap_or_else(|| "none".into());
        let heading = last_heading
            .map(|(line, value)| format!("line {line}: {value}"))
            .unwrap_or_else(|| "none".into());
        let excerpt: String = statement.chars().take(100).collect();
        let lines: Vec<&str> = document.lines().collect();
        let from = line_number.saturating_sub(4);
        let to = (line_number + 2).min(lines.len());
        let nearby = (from..to)
            .map(|i| {
                let content: String = lines[i].chars().take(140).collect();
                format!("{}:{content}", i + 1)
            })
            .collect::<Vec<_>>()
            .join(" || ");
        samples.push(format!(
            "line={line_number} last_type=[{declaration}] last_heading=[{heading}] statement={excerpt:?} nearby=[{nearby}]"
        ));
        if samples.len() >= limit {
            break;
        }
    }
    samples
}

/// Read-only triage of facts with no proven message identity. These are
/// structural hints, not assertions of semantic ownership or irrelevance.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct UnresolvedTriage {
    pub fenced_code: usize,
    pub parameter_table_row: usize,
    pub other: usize,
}

fn unresolved_source_shape(document: &str, line_index: usize) -> &'static str {
    let lines: Vec<&str> = document.lines().collect();
    let mut fenced = false;
    for line in lines.iter().take(line_index + 1) {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
    }
    let line = lines.get(line_index).copied().unwrap_or("").trim();
    if fenced {
        return "other";
    }
    if line.starts_with('|') {
        // Look for a column header in this uninterrupted Markdown table.
        for prior in lines[..line_index].iter().rev() {
            let prior = prior.trim();
            if prior.is_empty() || prior.starts_with('#') || !prior.starts_with('|') {
                break;
            }
            let lower = prior.to_ascii_lowercase();
            if lower.contains("parameter") && lower.contains("description") {
                return "parameter";
            }
        }
    }
    "other"
}

pub(super) fn unresolved_triage_in_document(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    document: &str,
) -> UnresolvedTriage {
    let structure = SourceStructure::from_document(document);
    let mut result = UnresolvedTriage::default();
    for candidate in candidates {
        let Some((window, start)) = source_window_index(&candidate.id)
            .and_then(|index| sources.get(index).zip(starts.get(index)))
        else {
            continue;
        };
        for fact in &candidate.facts {
            if !matches!(
                resolve_fact_type_with_flattened_tables(
                    window, *start, document, fact, true, &structure
                ),
                Err(ResolutionFailure::NoSourceType)
            ) {
                continue;
            }
            let Some(absolute) = fact
                .source_byte_offset
                .and_then(|offset| start.checked_add(offset))
            else {
                result.other += 1;
                continue;
            };
            let Some(line) =
                crate::utils::stringutils::line_index_at_byte_offset(document, absolute)
            else {
                result.other += 1;
                continue;
            };
            if structure.overlaps_fence(absolute, absolute + 1) {
                result.fenced_code += 1;
            } else if unresolved_source_shape(document, line) == "parameter" {
                result.parameter_table_row += 1;
            } else {
                result.other += 1;
            }
        }
    }
    result
}

/// Structural evidence roles, not verified semantics of model assertions.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct StructuralRoleStats {
    pub fenced_code: usize,
    pub declaration_context: usize,
    pub unknown: usize,
    pub invalid_evidence: usize,
}

/// Advisory source roles using the existing message-context classifier.
pub(super) fn original_context_roles(
    analysis: &simplelexer::tablelexer::DocumentAnalysis<'_>,
    offsets: &[usize],
) -> std::collections::BTreeMap<usize, &'static str> {
    let structure = SourceStructure::from_analysis(analysis.source, analysis);
    offsets
        .iter()
        .copied()
        .map(|offset| {
            let role = if offset >= analysis.source.len() {
                "unknown"
            } else if let Some(line) =
                crate::utils::stringutils::line_index_at_byte_offset(analysis.source, offset)
            {
                if structure.overlaps_fence(offset, offset + 1) {
                    "fenced_code"
                } else if structure.table_row_type_at(offset).is_some()
                    || structure.explicit_table_type(line).is_some()
                {
                    "declaration_context"
                } else {
                    "unknown"
                }
            } else {
                "unknown"
            };
            (offset, role)
        })
        .collect()
}

pub(super) fn structural_role_stats(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    document: &str,
) -> StructuralRoleStats {
    let structure = SourceStructure::from_document(document);
    let mut stats = StructuralRoleStats::default();
    for candidate in candidates {
        for fact in &candidate.facts {
            let anchor = (|| {
                if fact.source_locator_ambiguous {
                    return None;
                }
                let index = source_window_index(&candidate.id)?;
                let window = sources.get(index)?;
                let start = *starts.get(index)?;
                let offset = fact.source_byte_offset?;
                let quote = fact.evidence_quote.as_deref()?;
                if quote.trim().is_empty()
                    || window.get(offset..offset.checked_add(quote.len())?) != Some(quote)
                {
                    return None;
                }
                let absolute = start.checked_add(offset)?;
                if document.get(absolute..absolute.checked_add(quote.len())?) != Some(quote) {
                    return None;
                }
                let line =
                    crate::utils::stringutils::line_index_at_byte_offset(document, absolute)?;
                let (last_character_at, _) = quote
                    .trim_end_matches(['\r', '\n'])
                    .char_indices()
                    .next_back()?;
                let last = crate::utils::stringutils::line_index_at_byte_offset(
                    document,
                    absolute.checked_add(last_character_at)?,
                )?;
                Some((absolute, line, last))
            })();
            let Some((absolute, line, last)) = anchor else {
                stats.invalid_evidence += 1;
                continue;
            };
            if line != last {
                stats.unknown += 1;
            } else if structure.overlaps_fence(absolute, absolute + 1) {
                stats.fenced_code += 1;
            } else if structure.table_row_type_at(absolute).is_some()
                || structure.explicit_table_type(line).is_some()
            {
                stats.declaration_context += 1;
            } else {
                stats.unknown += 1;
            }
        }
    }
    stats
}

#[cfg(test)]
mod structural_role_tests {
    use super::*;

    #[test]
    fn invalid_and_unknown_evidence_are_distinct() {
        let source = "Ordinary prose.";
        let fact = CandidateFact {
            statement: source.into(),
            segment_id: String::new(),
            evidence_quote: Some(source.into()),
            source_byte_offset: Some(0),
            source_locator_ambiguous: false,
            statement_byte_offset: None,
        };
        let mut invalid = fact.clone();
        invalid.source_locator_ambiguous = true;
        let candidates = collect_candidates(0, [("test".into(), vec![fact, invalid])]);
        let stats = structural_role_stats(&candidates, &[source], &[0], source);
        assert_eq!(
            stats,
            StructuralRoleStats {
                unknown: 1,
                invalid_evidence: 1,
                ..Default::default()
            }
        );
    }
}

/// Original-source table context, independent of message identity and assertion semantics.
#[derive(Debug, Default)]
pub(super) struct OriginalTableRoleStats {
    pub parameter_row: usize,
    pub enum_member_candidate: usize,
    pub key_value_row: usize,
    pub other_table_row: usize,
    pub outside_table: usize,
    pub unmapped: usize,
    pub exact_mapping: usize,
    pub row_mapping: usize,
    pub invalid_anchor: usize,
    pub missing_mapping: usize,
    pub ambiguous_mapping: usize,
    pub changed_source_row: usize,
    pub enum_inventory: Vec<EnumTable>,
    pub assertion_spans: std::collections::BTreeMap<(String, usize), (usize, usize, bool)>,
}

#[derive(Debug, Serialize)]
pub(super) struct EnumTable {
    pub header_offset: usize,
    pub members: Vec<EnumMember>,
}

#[derive(Debug, Serialize)]
pub(super) struct EnumMember {
    pub value: String,
    pub description: String,
    pub row_start: usize,
    pub row_end: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declaration_evidence: Option<EnumDeclarationEvidence>,
    pub duplicate_value: bool,
    pub conflicting_description: bool,
    pub assertion_contexts: Vec<EnumAssertionContext>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub withheld_assertion_contexts: Vec<WithheldEnumAssertionContext>,
    pub overlapping_mapped_assertions: usize,
    pub contained_mapped_assertions: usize,
    pub normalized_quote_coverage: Option<NormalizedEnumQuoteCoverage>,
}

/// Exact original bytes selected by the agreed column hypotheses.
/// The physical table supplies scope for this occurrence. Message ownership
/// and the semantics of the selected cells require independent evidence.
#[derive(Debug, Serialize)]
pub(super) struct EnumDeclarationEvidence {
    row_quote: String,
    value_cell: EnumDeclarationCell,
    description_cell: EnumDeclarationCell,
    status: &'static str,
}

#[derive(Debug, Serialize)]
struct EnumDeclarationCell {
    column: usize,
    start: usize,
    end: usize,
    quote: String,
}

#[derive(Debug, Serialize)]
pub(super) struct NormalizedEnumQuoteCoverage {
    coordinate_space: &'static str,
    row_start: usize,
    row_end: usize,
    containing_source_windows: Vec<usize>,
    overlapping_occurrences: usize,
    contained_occurrences: usize,
    overlapping_without_original_mapping: usize,
}

#[derive(Debug, Serialize)]
pub(super) struct EnumAssertionContext {
    pub candidate_id: String,
    pub fact_index: usize,
    pub statement: String,
    pub evidence_quote: String,
    pub exact_original_mapping: bool,
}

#[derive(Debug, Serialize)]
pub(super) struct WithheldEnumAssertionContext {
    #[serde(flatten)]
    context: EnumAssertionContext,
    competing_values: Vec<String>,
}

fn mark_duplicate_enum_members(members: &mut [EnumMember]) {
    let mut values = std::collections::BTreeMap::<String, (usize, String, bool)>::new();
    for member in &*members {
        let entry = values
            .entry(member.value.clone())
            .or_insert_with(|| (0, member.description.clone(), false));
        entry.0 += 1;
        entry.2 |= entry.1 != member.description;
    }
    for member in members {
        let (count, _, conflict) = &values[&member.value];
        member.duplicate_value = *count > 1;
        member.conflicting_description = *conflict;
    }
}

fn enum_inventory(analysis: &simplelexer::tablelexer::DocumentAnalysis) -> Vec<EnumTable> {
    let mut inventory = Vec::new();
    for block in &analysis.blocks {
        let simplelexer::tablelexer::DocumentChunk::Table(table) = block else {
            continue;
        };
        let Some(header) = table.rows.first() else {
            continue;
        };
        let headers: Vec<_> = header.cells.iter().map(|c| c.text.trim()).collect();
        let mut members = Vec::new();
        for row in table.rows.iter().skip(1) {
            let cells: Vec<_> = row.cells.iter().map(|c| c.text.trim()).collect();
            if table_context_kind(&headers, &cells) != "enum" {
                continue;
            }
            let Some(code) = headers.iter().position(|h| h.eq_ignore_ascii_case("code")) else {
                continue;
            };
            let Some(description) = headers
                .iter()
                .position(|h| h.eq_ignore_ascii_case("description"))
            else {
                continue;
            };
            members.push(EnumMember {
                value: cells[code].to_owned(),
                description: cells[description].to_owned(),
                row_start: row.span.start,
                row_end: row.span.end,
                declaration_evidence: None,
                duplicate_value: false,
                conflicting_description: false,
                assertion_contexts: Vec::new(),
                withheld_assertion_contexts: Vec::new(),
                overlapping_mapped_assertions: 0,
                contained_mapped_assertions: 0,
                normalized_quote_coverage: None,
            });
        }
        mark_duplicate_enum_members(&mut members);
        if !members.is_empty() {
            inventory.push(EnumTable {
                header_offset: header.span.start,
                members,
            });
        }
    }
    inventory
}

/// Advisory logical groups; physical tables and member provenance remain intact.
#[derive(Debug, Serialize)]
pub(super) struct LogicalEnumGroup {
    pub caption: Option<String>,
    pub physical_header_offsets: Vec<usize>,
    pub member_count: usize,
}

fn enum_caption(document: &str, offset: usize) -> Option<(usize, String)> {
    let prefix = document.get(..offset)?;
    let line = prefix.trim_end().lines().next_back()?.trim();
    let rest = line.strip_prefix("Table ")?;
    let (number, title) = rest.split_once(". ")?;
    if number.is_empty()
        || title.trim().is_empty()
        || !number
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'-' || b == b'.')
    {
        return None;
    }
    let position = prefix.rfind(line)?;
    Some((position, line.to_owned()))
}

pub(super) fn logical_enum_groups(document: &str, tables: &[EnumTable]) -> Vec<LogicalEnumGroup> {
    let mut groups: Vec<LogicalEnumGroup> = Vec::new();
    for (index, table) in tables.iter().enumerate() {
        let caption = enum_caption(document, table.header_offset);
        let continuation = index
            .checked_sub(1)
            .and_then(|i| {
                let previous = &tables[i];
                let (position, label) = caption.as_ref()?;
                let (_, previous_label) = enum_caption(document, previous.header_offset)?;
                let last = previous.members.last()?;
                let first = table.members.first()?;
                let gap = document.get(last.row_end..*position)?;
                if *label != previous_label || !gap.trim().is_empty() {
                    return None;
                }
                // Require identical physical header text and a consecutive numeric boundary.
                let header = |offset| document.get(offset..)?.lines().next();
                if header(previous.header_offset)? != header(table.header_offset)? {
                    return None;
                }
                let mut values = std::collections::BTreeSet::new();
                for member in previous.members.iter().chain(&table.members) {
                    if !values.insert(member.value.parse::<u64>().ok()?) {
                        return None;
                    }
                }
                if last.value.parse::<u64>().ok()?.checked_add(1)?
                    != first.value.parse::<u64>().ok()?
                {
                    return None;
                }
                Some(())
            })
            .is_some();
        if continuation && let Some(group) = groups.last_mut() {
            group.physical_header_offsets.push(table.header_offset);
            group.member_count += table.members.len();
        } else {
            groups.push(LogicalEnumGroup {
                caption: caption.map(|(_, label)| label),
                physical_header_offsets: vec![table.header_offset],
                member_count: table.members.len(),
            });
        }
    }
    groups
}

#[cfg(test)]
mod logical_enum_tests {
    use super::*;

    #[test]
    fn repeated_caption_and_adjacent_values_group_tables() {
        let source = "Table 1. Status\n\n| Code | Description |\n| --- | --- |\n| 0 | Ready |\n\nTable 1. Status\n\n| Code | Description |\n| --- | --- |\n| 1 | Busy |\n";
        let tables = enum_inventory(&simplelexer::tablelexer::DocumentAnalysis::parse(source));
        assert_eq!(tables.len(), 2);
        let groups = logical_enum_groups(source, &tables);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].member_count, 2);
        let separate = source.replace(
            "Table 1. Status\n\n| Code | Description |\n| --- | --- |\n| 1",
            "Table 2. Status\n\n| Code | Description |\n| --- | --- |\n| 1",
        );
        let tables = enum_inventory(&simplelexer::tablelexer::DocumentAnalysis::parse(&separate));
        assert_eq!(logical_enum_groups(&separate, &tables).len(), 2);
    }
}

/// Row-level provenance is retained even when a cell is empty.
#[derive(Debug, Serialize)]
pub(super) struct LogicalRowCandidate {
    pub header_offset: usize,
    pub source_rows: Vec<(usize, usize)>,
    pub cells: Vec<Vec<String>>,
    pub status: &'static str,
}

/// Materialize the upstream lexer grid without inferring semantic ownership.
pub(super) fn html_grid_inventory(
    analysis: &simplelexer::tablelexer::DocumentAnalysis,
) -> Vec<serde_json::Value> {
    use simplelexer::tablelexer::{GridSlot, TableType};
    let mut inventory = Vec::new();
    for item in &analysis.tables {
        let table = analysis.table(item);
        if table.table_type != TableType::Html {
            continue;
        }
        let grid = &item.grid;
        let rows: Vec<_> = table.rows.iter().enumerate().map(|(index, row)| {
            let slots: Vec<_> = (0..grid.width).map(|column| {
                let (p, covered) = match grid.cell_at(index, column) {
                    GridSlot::Missing => return serde_json::json!({"state": "missing"}),
                    GridSlot::Conflict => return serde_json::json!({"state": "conflict"}),
                    GridSlot::Origin(p) => (p, false),
                    GridSlot::Covered(p) => (p, true),
                };
                let cell = &table.rows[p.row].cells[p.cell];
                let state = if covered {
                    "covered"
                } else if cell.text.trim().is_empty() {
                    "empty"
                } else {
                    "explicit"
                };
                serde_json::json!({
                    "state": state, "origin_row": p.row, "origin_column": p.column,
                    "source_span": [p.span.start, p.span.end],
                    "text": cell.text, "rowspan": p.rowspan, "colspan": p.colspan,
                })
            }).collect();
            serde_json::json!({"row": index, "source_span": [row.span.start, row.span.end], "slots": slots})
        }).collect();
        let issues: Vec<_> = grid
            .issues
            .iter()
            .map(|issue| {
                serde_json::json!({
                    "kind": format!("{:?}", issue.kind), "row": issue.row,
                    "source_span": [issue.span.start, issue.span.end],
                })
            })
            .collect();
        inventory.push(serde_json::json!({
            "source_span": [table.span.start, table.span.end],
            "width": grid.width, "rows": rows, "issues": issues,
        }));
    }
    inventory
}

#[cfg(test)]
mod html_grid_inventory_tests {
    use super::*;

    #[test]
    fn distinguishes_covered_empty_and_missing_slots() {
        let source = "<table><tr><td rowspan=\"2\">A</td><td colspan=\"2\">B</td></tr><tr><td></td></tr></table>";
        let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
        let tables = html_grid_inventory(&analysis);
        assert_eq!(tables.len(), 1);
        let rows = &tables[0]["rows"];
        assert_eq!(rows[0]["slots"][2]["state"], "covered");
        assert_eq!(rows[1]["slots"][0]["state"], "covered");
        assert_eq!(
            rows[1]["slots"][0]["source_span"],
            rows[0]["slots"][0]["source_span"]
        );
        assert_eq!(rows[1]["slots"][1]["state"], "empty");
        assert_eq!(rows[1]["slots"][2]["state"], "missing");
    }
}

pub(super) fn logical_row_candidates(
    analysis: &simplelexer::tablelexer::DocumentAnalysis,
) -> Vec<LogicalRowCandidate> {
    let document = analysis.source;
    let mut result = Vec::new();
    for block in &analysis.blocks {
        let simplelexer::tablelexer::DocumentChunk::Table(table) = block else {
            continue;
        };
        let Some(header) = table.rows.first() else {
            continue;
        };
        let headers: Vec<_> = header.cells.iter().map(|cell| cell.text.trim()).collect();
        let keys: Vec<_> = headers
            .iter()
            .enumerate()
            .filter(|(_, h)| {
                ["parameter", "code", "key", "type"]
                    .iter()
                    .any(|name| h.eq_ignore_ascii_case(name))
            })
            .map(|(index, _)| index)
            .collect();
        let key = if keys.len() == 1 { Some(keys[0]) } else { None };
        let mut pending: Option<LogicalRowCandidate> = None;
        for row in table.rows.iter().skip(1) {
            let cells: Vec<_> = row
                .cells
                .iter()
                .map(|cell| cell.text.trim().to_owned())
                .collect();
            // Markdown alignment separators are syntax, not data rows.
            if row.span.start >= header.span.end
                && cells.len() == headers.len()
                && !cells.is_empty()
                && cells.iter().all(|cell| {
                    let dashes = cell.trim_matches(':');
                    dashes.len() >= 3 && dashes.bytes().all(|b| b == b'-')
                })
                && document
                    .get(header.span.end..row.span.start)
                    .is_some_and(|gap| gap.trim().is_empty())
                && document
                    .get(row.span.start..row.span.end)
                    .is_some_and(|raw| !raw.trim_start().starts_with('<'))
            {
                continue;
            }
            let span = (row.span.start, row.span.end);
            let continuation = key.is_some_and(|k| {
                cells.len() == headers.len()
                    && cells[k].is_empty()
                    && cells.iter().any(|cell| !cell.is_empty())
            });
            if continuation
                && let Some(previous) = pending.as_mut()
                && previous.source_rows.last().is_some_and(|(_, end)| {
                    document
                        .get(*end..span.0)
                        .is_some_and(|gap| gap.trim().is_empty())
                })
            {
                previous.source_rows.push(span);
                for (column, cell) in previous.cells.iter_mut().zip(cells) {
                    column.push(cell);
                }
                previous.status = "explicit_empty_key_continuation_candidate";
                continue;
            }
            if let Some(previous) = pending.take()
                && previous.source_rows.len() > 1
            {
                result.push(previous);
            }
            if key.is_some_and(|k| cells.len() == headers.len() && !cells[k].is_empty()) {
                pending = Some(LogicalRowCandidate {
                    header_offset: header.span.start,
                    source_rows: vec![span],
                    cells: cells.into_iter().map(|cell| vec![cell]).collect(),
                    status: "single_row",
                });
            } else if cells.len() != headers.len() || key.is_none() || continuation {
                result.push(LogicalRowCandidate {
                    header_offset: header.span.start,
                    source_rows: vec![span],
                    cells: cells.into_iter().map(|cell| vec![cell]).collect(),
                    status: "unresolved_structure",
                });
            }
        }
        if let Some(previous) = pending
            && previous.source_rows.len() > 1
        {
            result.push(previous);
        }
    }
    result
}

#[cfg(test)]
mod logical_row_tests {
    use super::*;

    #[test]
    fn empty_key_preserves_column_fragments_and_row_spans() {
        let source = "| Parameter | Description |\n| --- | --- |\n| speed | First |\n| | Second |\n| mode | Separate |\n";
        let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
        let rows = logical_row_candidates(&analysis);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].source_rows.len(), 2);
        assert_eq!(rows[0].cells[1], vec!["First", "Second"]);
        assert_eq!(rows[0].status, "explicit_empty_key_continuation_candidate");
    }

    #[test]
    fn unknown_schema_does_not_join_rows() {
        let source = "| Text | Details |\n| --- | --- |\n| A | First |\n| | Second |\n";
        let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(source);
        let rows = logical_row_candidates(&analysis);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|row| row.source_rows.len() == 1));
        assert_eq!(rows[0].cells[0], vec!["A"]);
        assert_eq!(rows[1].cells[1], vec!["Second"]);
    }
}

fn table_context_kind(headers: &[&str], cells: &[&str]) -> &'static str {
    if headers.len() != cells.len() || headers.len() < 2 {
        return "other";
    }
    let unique = |name: &str| {
        let mut matches = headers
            .iter()
            .enumerate()
            .filter(|(_, h)| h.eq_ignore_ascii_case(name));
        let (index, _) = matches.next()?;
        matches.next().is_none().then_some(index)
    };
    let populated = |a: usize, b: usize| !cells[a].is_empty() && !cells[b].is_empty();
    if let (Some(a), Some(b)) = (unique("parameter"), unique("description"))
        && populated(a, b)
    {
        return "parameter";
    }
    if let (Some(a), Some(b)) = (unique("code"), unique("description"))
        && populated(a, b)
        && cells[a].bytes().all(|c| c.is_ascii_digit())
    {
        return "enum";
    }
    if let (Some(a), Some(b)) = (unique("key"), unique("value"))
        && populated(a, b)
    {
        return "key_value";
    }
    "other"
}

/// Build the active inventory exclusively from source-mapped classifications.
/// Missing or conflicting classifications never fall back to lexical headers.
pub(super) fn classified_enum_inventory(
    analysis: &simplelexer::tablelexer::DocumentAnalysis,
    reports: &[serde_json::Value],
) -> Vec<EnumTable> {
    let mut inventory = Vec::<EnumTable>::new();
    let mut contested = std::collections::BTreeSet::new();
    for report in reports {
        if report["status"].as_str() != Some("completed") {
            continue;
        }
        let classification = &report["classified_enum_rows"];
        let column = |key| usize::try_from(classification[key].as_u64()?).ok();
        let (Some(value_column), Some(description_column), Some(rows)) = (
            column("value_column"),
            column("description_column"),
            classification["members"].as_array(),
        ) else {
            continue;
        };
        if value_column == description_column {
            continue;
        }
        let mapped = (|| {
            let mut members = Vec::new();
            let mut header = None;
            for row in rows {
                let source = &row["original_source"];
                let offset = usize::try_from(source["table_header_offset"].as_u64()?).ok()?;
                let start = usize::try_from(source["row_start"].as_u64()?).ok()?;
                let end = usize::try_from(source["row_end"].as_u64()?).ok()?;
                if header.is_some_and(|previous| previous != offset) {
                    return None;
                }
                header = Some(offset);
                let (table, original) = analysis.source_row_at(start)?;
                if table.rows.first()?.span.start != offset
                    || original.span.start != start
                    || original.span.end != end
                    || original.kind != simplelexer::tablelexer::RowKind::Body
                    || members.iter().any(|m: &EnumMember| m.row_start == start)
                {
                    return None;
                }
                let evidence_cell = |column: usize, classified: &serde_json::Value| {
                    let cell = original.cells.get(column)?;
                    let quote = analysis.source.get(cell.span.start..cell.span.end)?;
                    if classified.as_str()? != cell.text
                        || quote.trim() != cell.text.trim()
                        || quote.trim().is_empty()
                        || cell.span.start < start
                        || cell.span.end > end
                        || cell.rowspan != 1
                        || cell.colspan != 1
                    {
                        return None;
                    }
                    Some(EnumDeclarationCell {
                        column,
                        start: cell.span.start,
                        end: cell.span.end,
                        quote: quote.to_owned(),
                    })
                };
                let value_cell = evidence_cell(value_column, &row["value"])?;
                let description_cell = evidence_cell(description_column, &row["description"])?;
                members.push(EnumMember {
                    value: value_cell.quote.trim().to_owned(),
                    description: description_cell.quote.trim().to_owned(),
                    row_start: start,
                    row_end: end,
                    declaration_evidence: Some(EnumDeclarationEvidence {
                        row_quote: analysis.source.get(start..end)?.to_owned(),
                        value_cell,
                        description_cell,
                        status: "classified_literal_declaration",
                    }),
                    duplicate_value: false,
                    conflicting_description: false,
                    assertion_contexts: Vec::new(),
                    withheld_assertion_contexts: Vec::new(),
                    overlapping_mapped_assertions: 0,
                    contained_mapped_assertions: 0,
                    normalized_quote_coverage: None,
                });
            }
            Some(EnumTable {
                header_offset: header?,
                members,
            })
        })();
        let Some(mut table) = mapped else {
            eprintln!(
                "## [CHUNKED] ENUM CLASSIFICATION: rejected original mapping for table {}",
                report["table_start"]
            );
            continue;
        };
        if contested.contains(&table.header_offset) {
            continue;
        }
        if inventory
            .iter()
            .any(|old| old.header_offset == table.header_offset)
        {
            contested.insert(table.header_offset);
            inventory.retain(|old| old.header_offset != table.header_offset);
            eprintln!(
                "## [CHUNKED] ENUM CLASSIFICATION: conflicting table mapping at {}",
                table.header_offset
            );
            continue;
        }
        mark_duplicate_enum_members(&mut table.members);
        table.members.sort_by_key(|member| member.row_start);
        inventory.retain(|old| old.header_offset != table.header_offset);
        inventory.push(table);
    }
    inventory.sort_by_key(|table| table.header_offset);
    inventory
}

pub(super) fn original_table_role_stats(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    rendered: &simplelexer::tablelexer::DocumentAnalysis,
    normalized: &simplelexer::tablelexer::NormalizedTableText,
    analysis: &simplelexer::tablelexer::DocumentAnalysis,
    pre_normalized: &str,
) -> OriginalTableRoleStats {
    original_table_role_stats_with_inventory(
        candidates,
        sources,
        starts,
        rendered,
        normalized,
        (analysis, pre_normalized),
        enum_inventory(analysis),
    )
}

pub(super) fn original_table_role_stats_with_inventory(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    rendered: &simplelexer::tablelexer::DocumentAnalysis,
    normalized: &simplelexer::tablelexer::NormalizedTableText,
    original: (&simplelexer::tablelexer::DocumentAnalysis, &str),
    enum_inventory: Vec<EnumTable>,
) -> OriginalTableRoleStats {
    let (analysis, pre_normalized) = original;
    let document = rendered.source;
    let mut normalized_anchors = Vec::new();
    let mut stats = OriginalTableRoleStats {
        enum_inventory,
        ..Default::default()
    };
    for candidate in candidates {
        for (fact_index, fact) in candidate.facts.iter().enumerate() {
            let anchor = (|| {
                if fact.source_locator_ambiguous {
                    return None;
                }
                let index = source_window_index(&candidate.id)?;
                let window = sources.get(index)?;
                let offset = fact.source_byte_offset?;
                let quote = fact.evidence_quote.as_deref()?;
                if quote.trim().is_empty()
                    || window.get(offset..offset.checked_add(quote.len())?) != Some(quote)
                {
                    return None;
                }
                let absolute = starts.get(index)?.checked_add(offset)?;
                let end = absolute.checked_add(quote.len())?;
                if document.get(absolute..end) != Some(quote) {
                    return None;
                }
                Some((absolute, end, quote))
            })();
            let Some((absolute, rendered_end, quote)) = anchor else {
                stats.invalid_anchor += 1;
                stats.unmapped += 1;
                continue;
            };
            let mapped =
                original_source_span(analysis, normalized, pre_normalized, absolute, quote);
            normalized_anchors.push((absolute, rendered_end, mapped.is_ok()));
            let (begin, end, is_exact) = match mapped {
                Ok(span) => span,
                Err(error) => {
                    match error {
                        SourceMappingError::Missing => stats.missing_mapping += 1,
                        SourceMappingError::Ambiguous => stats.ambiguous_mapping += 1,
                        SourceMappingError::ChangedRow => stats.changed_source_row += 1,
                    }
                    stats.unmapped += 1;
                    continue;
                }
            };
            if is_exact {
                stats.exact_mapping += 1;
            } else {
                stats.row_mapping += 1;
            }
            stats
                .assertion_spans
                .insert((candidate.id.clone(), fact_index), (begin, end, is_exact));
            let Some((table, row)) = analysis.source_row_at(begin) else {
                stats.outside_table += 1;
                continue;
            };
            let Some(header) = table.rows.first() else {
                stats.other_table_row += 1;
                continue;
            };
            if end > row.span.end || row.span.start == header.span.start {
                stats.other_table_row += 1;
                continue;
            }
            let headers: Vec<_> = header.cells.iter().map(|c| c.text.trim()).collect();
            let cells: Vec<_> = row.cells.iter().map(|c| c.text.trim()).collect();
            let mut tables = stats
                .enum_inventory
                .iter_mut()
                .filter(|item| item.header_offset == header.span.start);
            let enum_table = tables.next().filter(|_| tables.next().is_none());
            let declaration = enum_table.and_then(|table| {
                let mut matches = table.members.iter().enumerate().filter(|(_, member)| {
                    member.row_start == row.span.start && member.row_end == row.span.end
                });
                let (index, _) = matches.next().filter(|_| matches.next().is_none())?;
                Some((table, index))
            });
            let kind = if declaration.is_some() {
                "enum"
            } else {
                match table_context_kind(&headers, &cells) {
                    "enum" => "other",
                    kind => kind,
                }
            };
            match kind {
                "parameter" => stats.parameter_row += 1,
                "enum" => {
                    stats.enum_member_candidate += 1;
                    if let Some((table, index)) = declaration
                        && !table.members[index].duplicate_value
                    {
                        let member_value = &table.members[index].value;
                        let competing_values =
                            if contains_delimited_literal(&fact.statement, member_value) {
                                Vec::new()
                            } else {
                                table
                                    .members
                                    .iter()
                                    .filter(|member| {
                                        member.value != *member_value
                                            && contains_delimited_literal(
                                                &fact.statement,
                                                &member.value,
                                            )
                                    })
                                    .map(|member| member.value.clone())
                                    .collect::<std::collections::BTreeSet<_>>()
                                    .into_iter()
                                    .collect()
                            };
                        let context = EnumAssertionContext {
                            candidate_id: candidate.id.clone(),
                            fact_index,
                            statement: fact.statement.clone(),
                            evidence_quote: quote.to_owned(),
                            exact_original_mapping: is_exact,
                        };
                        let member = &mut table.members[index];
                        if competing_values.is_empty() {
                            member.assertion_contexts.push(context);
                        } else {
                            member
                                .withheld_assertion_contexts
                                .push(WithheldEnumAssertionContext {
                                    context,
                                    competing_values,
                                });
                        }
                    }
                }
                "key_value" => stats.key_value_row += 1,
                _ => stats.other_table_row += 1,
            }
        }
    }
    // Diagnose missing links independently of table-role classification.
    // A mapped span is positional evidence only, not semantic support.
    for member in stats
        .enum_inventory
        .iter_mut()
        .flat_map(|table| &mut table.members)
    {
        for &(begin, end, _) in stats.assertion_spans.values() {
            if begin < member.row_end && end > member.row_start {
                member.overlapping_mapped_assertions += 1;
                if begin >= member.row_start && end <= member.row_end {
                    member.contained_mapped_assertions += 1;
                }
            }
        }
    }
    audit_normalized_enum_quote_coverage(
        &mut stats.enum_inventory,
        rendered,
        analysis,
        normalized,
        pre_normalized,
        &normalized_anchors,
        (starts, sources),
    );
    stats
}

/// Compare the quote footprint before and after original-source projection.
/// An ambiguous or absent rendered counterpart leaves coverage unavailable.
fn audit_normalized_enum_quote_coverage(
    inventory: &mut [EnumTable],
    rendered: &simplelexer::tablelexer::DocumentAnalysis,
    original: &simplelexer::tablelexer::DocumentAnalysis,
    normalized: &simplelexer::tablelexer::NormalizedTableText,
    pre_normalized: &str,
    anchors: &[(usize, usize, bool)],
    windows: (&[usize], &[&str]),
) {
    use std::collections::{BTreeMap, btree_map::Entry};

    if inventory.is_empty() {
        return;
    }
    let targets: std::collections::BTreeSet<_> = inventory
        .iter()
        .flat_map(|table| &table.members)
        .map(|member| (member.row_start, member.row_end))
        .collect();
    // HTML normalization can flatten a table into prose. Its row map
    // remains available even when the rendered text has no table block.
    let mut converted_rows = BTreeMap::new();
    for mapping in &normalized.rows {
        let key = (mapping.source.start, mapping.source.end);
        if !targets.contains(&key)
            || original.source.get(mapping.source.clone())
                != pre_normalized.get(mapping.source.clone())
            || rendered
                .source
                .get(mapping.rendered.clone())
                .is_none_or(str::is_empty)
        {
            continue;
        }
        let span = Some((mapping.rendered.start, mapping.rendered.end));
        let existing = converted_rows.entry(key).or_insert(span);
        if *existing != span {
            *existing = None;
        }
    }
    let mut rendered_rows = BTreeMap::new();
    for item in &rendered.tables {
        let table = rendered.table(item);
        for row in &table.rows {
            let span = &row.span;
            let quote = &rendered.source[span.start..span.end];
            let Ok((begin, end, _)) =
                original_source_span(original, normalized, pre_normalized, span.start, quote)
            else {
                continue;
            };
            let key = (begin, end);
            if !targets.contains(&key) || converted_rows.contains_key(&key) {
                continue;
            }
            match rendered_rows.entry(key) {
                Entry::Vacant(entry) => {
                    entry.insert(Some((span.start, span.end)));
                }
                Entry::Occupied(mut entry) => {
                    entry.insert(None);
                }
            }
        }
    }
    for member in inventory.iter_mut().flat_map(|table| &mut table.members) {
        let key = (member.row_start, member.row_end);
        let Some(&(row_start, row_end)) = converted_rows
            .get(&key)
            .or_else(|| rendered_rows.get(&key))
            .and_then(Option::as_ref)
        else {
            continue;
        };
        let mut coverage = NormalizedEnumQuoteCoverage {
            coordinate_space: "normalized_masked_source",
            row_start,
            row_end,
            containing_source_windows: windows
                .0
                .iter()
                .zip(windows.1)
                .enumerate()
                .filter_map(|(index, (&start, source))| {
                    (start <= row_start && start.saturating_add(source.len()) >= row_end)
                        .then_some(index + 1)
                })
                .collect(),
            overlapping_occurrences: 0,
            contained_occurrences: 0,
            overlapping_without_original_mapping: 0,
        };
        for &(start, end, mapped) in anchors {
            if start < row_end && end > row_start {
                coverage.overlapping_occurrences += 1;
                coverage.contained_occurrences += usize::from(start >= row_start && end <= row_end);
                coverage.overlapping_without_original_mapping += usize::from(!mapped);
            }
        }
        member.normalized_quote_coverage = Some(coverage);
    }
}

#[cfg(test)]
#[path = "../../tests/workflows/message_identity_original_table_role_tests.rs"]
mod original_table_role_tests;

/// Independent, source-backed parameter assertions. They are deliberately
/// not assigned a message identity and are not yet publication-approved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct ParameterFact {
    pub statement: String,
    pub parameter: String,
    pub section: String,
    pub evidence_quote: String,
    pub source_byte_offset: usize,
}

/// Attach exact original citations to classified parameter rows. With table
/// classification disabled, retain the protocol compatibility inventory.
pub(super) fn parameter_facts_in_document(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    document: &str,
    normalized: &simplelexer::tablelexer::NormalizedTableText,
    original: &str,
    classified: Option<&[ParameterDefinition]>,
) -> Vec<ParameterFact> {
    let lines: Vec<&str> = if classified.is_none() {
        document.lines().collect()
    } else {
        Vec::new()
    };
    let mut inventory = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for candidate in candidates {
        let Some((window, start)) = source_window_index(&candidate.id)
            .and_then(|index| sources.get(index).zip(starts.get(index)))
        else {
            continue;
        };
        for fact in &candidate.facts {
            // Parameter evidence is independent of message ownership.
            // Still reject invalid or ambiguous source locations.
            if fact.source_locator_ambiguous {
                continue;
            }
            let Some(absolute) = fact
                .source_byte_offset
                .and_then(|offset| start.checked_add(offset))
            else {
                continue;
            };
            let Some(quote) = fact.evidence_quote.as_deref() else {
                continue;
            };
            let Some(offset) = fact.source_byte_offset else {
                continue;
            };
            if quote.trim().is_empty()
                || offset
                    .checked_add(quote.len())
                    .and_then(|end| window.get(offset..end))
                    != Some(quote)
                || absolute
                    .checked_add(quote.len())
                    .and_then(|end| document.get(absolute..end))
                    != Some(quote)
            {
                continue;
            }
            // The candidate offset belongs to the normalized view. Only
            // export an exact location in the original document.
            let Some(source_offset) = normalized.source_offset(absolute) else {
                continue;
            };
            let Some(source_end) = source_offset.checked_add(quote.len()) else {
                continue;
            };
            if original.get(source_offset..source_end) != Some(quote)
                || !quote
                    .char_indices()
                    .all(|(i, _)| normalized.source_offset(absolute + i) == Some(source_offset + i))
            {
                continue;
            }
            let content_end = source_offset + quote.trim_end_matches(['\r', '\n']).len();
            let (parameter, section) = if let Some(definitions) = classified {
                let mut matches = definitions.iter().filter(|definition| {
                    source_offset >= definition.source_byte_offset
                        && content_end <= definition.source_byte_offset + definition.row_quote.len()
                });
                let Some(definition) = matches.next().filter(|_| matches.next().is_none()) else {
                    continue;
                };
                (definition.parameter.as_str(), definition.section.as_str())
            } else {
                let Some(line_index) =
                    crate::utils::stringutils::line_index_at_byte_offset(document, absolute)
                else {
                    continue;
                };
                if unresolved_source_shape(document, line_index) != "parameter" {
                    continue;
                }
                let Some(row) = lines.get(line_index) else {
                    continue;
                };
                let parameter = row
                    .trim()
                    .trim_matches('|')
                    .split('|')
                    .next()
                    .unwrap_or_default()
                    .trim();
                if parameter.is_empty()
                    || !parameter
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    continue;
                }
                let section = lines[..line_index]
                    .iter()
                    .rev()
                    .find(|line| line.trim_start().starts_with('#'))
                    .map(|line| line.trim())
                    .unwrap_or_default();
                (parameter, section)
            };
            if seen.insert((source_offset, fact.statement.clone(), quote.to_owned())) {
                inventory.push(ParameterFact {
                    statement: fact.statement.clone(),
                    parameter: parameter.to_owned(),
                    section: section.to_owned(),
                    evidence_quote: quote.to_owned(),
                    source_byte_offset: source_offset,
                });
            }
        }
    }
    inventory.sort_by_key(|fact| fact.source_byte_offset);
    inventory
}

/// A parameter definition observed directly in an explicit source table.
/// The row is the identity boundary; identical names in different rows are not merged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct ParameterDefinition {
    pub parameter: String,
    pub description: String,
    pub section: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table_header_byte_offset: Option<usize>,
    pub header_line: usize,
    pub row_line: usize,
    pub header_quote: String,
    pub row_quote: String,
    pub columns: Vec<String>,
    pub cells: Vec<String>,
    pub source_byte_offset: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    identifier_evidence: Option<ParameterIdentifierEvidence>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ParameterIdentifierEvidence {
    ClassifiedColumnHypothesis,
}

/// Extract explicit definitions without requiring an LLM candidate or message identity.
/// Only unambiguous Parameter and Description columns in original Markdown qualify.
#[cfg(test)]
pub(super) fn parameter_definitions(document: &str) -> Vec<ParameterDefinition> {
    let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(document);
    parameter_definitions_from_analysis(&analysis)
}

#[cfg(test)]
#[path = "../../tests/workflows/message_identity_classified_parameter_tests.rs"]
mod classified_parameter_tests;

pub(super) fn parameter_definitions_from_analysis(
    analysis: &simplelexer::tablelexer::DocumentAnalysis<'_>,
) -> Vec<ParameterDefinition> {
    let document = analysis.source;
    let tree = super::source_tree::SourceTree::from_analysis(analysis);
    let lines: Vec<_> = document.lines().collect();
    let mut offset = 0;
    let offsets: Vec<_> = document
        .split_inclusive('\n')
        .map(|line| {
            let start = offset;
            offset += line.len();
            start
        })
        .collect();
    let mut definitions = Vec::new();
    for table in &tree.tables {
        let Some(header) = table.rows.first() else {
            continue;
        };
        let unique_column = |name: &str| {
            let mut matches = header
                .cells
                .iter()
                .enumerate()
                .filter(|(_, cell)| cell.eq_ignore_ascii_case(name));
            let (index, _) = matches.next()?;
            matches.next().is_none().then_some(index)
        };
        let Some((name, description)) =
            unique_column("parameter").zip(unique_column("description"))
        else {
            continue;
        };
        // Keep the conservative evidence policy. Do not interpret
        // escaped pipes or inline code containing pipes as verified columns.
        if lines[header.line].contains('\\') || lines[header.line].contains('`') {
            continue;
        }
        for row in table.rows.iter().skip(1) {
            let (Some(parameter), Some(detail)) = (row.cells.get(name), row.cells.get(description))
            else {
                continue;
            };
            if parameter.is_empty()
                || !parameter
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                || !parameter.bytes().any(|b| b.is_ascii_alphabetic())
                || parameter.eq_ignore_ascii_case("reserved")
                || detail.is_empty()
                || lines[row.line].contains('\\')
                || lines[row.line].contains('`')
            {
                continue;
            }
            definitions.push(ParameterDefinition {
                parameter: parameter.clone(),
                description: detail.clone(),
                section: table
                    .section
                    .map(|index| lines[tree.sections[index].heading_line].to_owned())
                    .unwrap_or_default(),
                table_header_byte_offset: None,
                header_line: header.line + 1,
                row_line: row.line + 1,
                header_quote: lines[header.line].to_owned(),
                row_quote: lines[row.line].to_owned(),
                columns: header.cells.clone(),
                cells: row.cells.clone(),
                source_byte_offset: offsets[row.line],
                identifier_evidence: None,
            });
        }
    }
    definitions
}

/// Project source-validated parameter columns without interpreting identifier spelling.
pub(super) fn classified_parameter_definitions(
    analysis: &simplelexer::tablelexer::DocumentAnalysis<'_>,
    classified: &std::collections::BTreeMap<usize, (usize, usize)>,
) -> Vec<ParameterDefinition> {
    use simplelexer::tablelexer::{GridSlot, RowKind};

    let document = analysis.source;
    let mut starts = vec![0];
    starts.extend(document.match_indices('\n').map(|(offset, _)| offset + 1));
    let line_number = |offset| starts.partition_point(|&start| start <= offset);
    let mut definitions = Vec::new();
    for item in &analysis.tables {
        let table = analysis.table(item);
        let Some(header) = table.rows.first() else {
            continue;
        };
        let Some(&(name, description)) = classified.get(&header.span.start) else {
            continue;
        };
        let grid = &item.grid;
        // The classifier's indices refer to sampled cells. Use them as
        // logical columns only when the header establishes that alignment.
        let cells_in_row = |index: usize| -> Option<Vec<String>> {
            let row = table.rows.get(index)?;
            if row.cells.len() != grid.width {
                return None;
            }
            (0..grid.width)
                .map(|column| match grid.cell_at(index, column) {
                    GridSlot::Origin(placement)
                        if placement.rowspan == 1
                            && placement.colspan == 1
                            && placement.cell == column =>
                    {
                        Some(row.cells[column].text.trim().to_owned())
                    }
                    _ => None,
                })
                .collect()
        };
        let Some(columns) = cells_in_row(0) else {
            continue;
        };
        if name == description || name >= columns.len() || description >= columns.len() {
            continue;
        }
        let section = item
            .heading_indices
            .last()
            .map(|&index| {
                let line = line_number(analysis.headings[index].span.start);
                document[starts[line - 1]..]
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .to_owned()
            })
            .unwrap_or_default();
        let header_quote =
            document[header.span.start..header.span.end].trim_end_matches(['\r', '\n']);
        for (index, row) in table.rows.iter().enumerate().skip(1) {
            if row.kind != RowKind::Body {
                continue;
            }
            let Some(cells) = cells_in_row(index) else {
                continue;
            };
            if cells[name].is_empty() || cells[description].is_empty() {
                continue;
            }
            definitions.push(ParameterDefinition {
                parameter: cells[name].clone(),
                description: cells[description].clone(),
                section: section.clone(),
                table_header_byte_offset: Some(header.span.start),
                header_line: line_number(header.span.start),
                row_line: line_number(row.span.start),
                header_quote: header_quote.to_owned(),
                row_quote: document[row.span.start..row.span.end]
                    .trim_end_matches(['\r', '\n'])
                    .to_owned(),
                columns: columns.clone(),
                cells,
                source_byte_offset: row.span.start,
                identifier_evidence: Some(ParameterIdentifierEvidence::ClassifiedColumnHypothesis),
            });
        }
    }
    definitions
}

/// Source properties are literal cell values, not inferred constraints.
#[derive(Debug, Serialize)]
pub(super) struct ParameterEntity<'a> {
    pub definition: &'a ParameterDefinition,
    pub properties: Vec<ParameterProperty<'a>>,
    pub assertions: Vec<&'a ParameterFact>,
    pub assertion_semantics_verified: bool,
}

#[derive(Debug, Serialize)]
pub(super) struct ParameterProperty<'a> {
    pub kind: &'static str,
    pub column: usize,
    pub value: &'a str,
}

#[derive(Debug, Serialize)]
pub(super) struct ParameterRowAmbiguity<'a> {
    unresolved_assertion_index: usize,
    table_header_byte_offset: usize,
    anchored_parameter: &'a str,
    other_delimited_parameters: Vec<&'a str>,
}

#[derive(Debug, Serialize)]
pub(super) struct ParameterResolution<'a> {
    pub entities: Vec<ParameterEntity<'a>>,
    pub unresolved_assertions: Vec<&'a ParameterFact>,
    pub ambiguous_row_assertions: Vec<ParameterRowAmbiguity<'a>>,
}

pub(super) struct ClassifiedParameterProperties {
    pub columns: std::collections::BTreeMap<usize, String>,
    pub rows: std::collections::BTreeSet<usize>,
}

pub(super) fn resolve_parameter_entities<'a>(
    document: &str,
    definitions: &'a [ParameterDefinition],
    assertions: &'a [ParameterFact],
    classified_properties: &std::collections::BTreeMap<usize, ClassifiedParameterProperties>,
) -> ParameterResolution<'a> {
    let mut entities: Vec<_> = definitions
        .iter()
        .map(|definition| {
            let roles = definition
                .table_header_byte_offset
                .and_then(|header| classified_properties.get(&header))
                .filter(|table| table.rows.contains(&definition.source_byte_offset))
                .map(|table| &table.columns);
            let properties = definition
                .columns
                .iter()
                .enumerate()
                .filter_map(|(index, header)| {
                    let kind = if definition.identifier_evidence.is_some() {
                        let role = roles?.get(&index)?.as_str();
                        [
                            "data_type",
                            "unit",
                            "constraints",
                            "value",
                            "quantity",
                            "duration",
                            "timestamp",
                            "status",
                        ]
                        .into_iter()
                        .find(|candidate| *candidate == role)?
                    } else {
                        // Protocol compatibility inventory when classification is disabled.
                        match header.to_ascii_lowercase().as_str() {
                            "type" | "data type" | "datatype" => "data_type",
                            "unit" | "units" => "unit",
                            "range" | "value range" => "value_range",
                            "allowed values" | "valid values" => "allowed_values",
                            _ => return None,
                        }
                    };
                    let value = definition.cells.get(index)?.as_str();
                    if value.is_empty() {
                        return None;
                    }
                    Some(ParameterProperty {
                        kind,
                        column: index + 1,
                        value,
                    })
                })
                .collect();
            ParameterEntity {
                definition,
                properties,
                assertions: Vec::new(),
                assertion_semantics_verified: false,
            }
        })
        .collect();
    let mut names_by_table = std::collections::BTreeMap::<_, std::collections::BTreeSet<_>>::new();
    for definition in definitions {
        if let Some(header) = definition.table_header_byte_offset {
            names_by_table
                .entry(header)
                .or_default()
                .insert(definition.parameter.as_str());
        }
    }
    let mut ambiguous_row_assertions = Vec::new();
    let mut unresolved_assertions = Vec::new();
    for assertion in assertions {
        let start = assertion.source_byte_offset;
        let Some(end) = start.checked_add(assertion.evidence_quote.len()) else {
            unresolved_assertions.push(assertion);
            continue;
        };
        if assertion.evidence_quote.trim().is_empty()
            || document.get(start..end) != Some(assertion.evidence_quote.as_str())
        {
            unresolved_assertions.push(assertion);
            continue;
        }
        // A trailing line ending is harmless; any substantive cross-row
        // evidence is not. Names are case-sensitive and never global keys.
        let content_end = start
            + assertion
                .evidence_quote
                .trim_end_matches(['\r', '\n'])
                .len();
        let mut matches = definitions.iter().enumerate().filter(|(_, definition)| {
            definition.parameter == assertion.parameter
                && start >= definition.source_byte_offset
                && content_end
                    <= definition
                        .source_byte_offset
                        .saturating_add(definition.row_quote.len())
                && document.get(
                    definition.source_byte_offset
                        ..definition
                            .source_byte_offset
                            .saturating_add(definition.row_quote.len()),
                ) == Some(definition.row_quote.as_str())
        });
        let Some((index, definition)) = matches.next().filter(|_| matches.next().is_none()) else {
            unresolved_assertions.push(assertion);
            continue;
        };
        if let Some(header) = definition.table_header_byte_offset
            && !contains_quoted_literal(&assertion.statement, &definition.parameter)
        {
            let other_delimited_parameters: Vec<_> = names_by_table[&header]
                .iter()
                .copied()
                .filter(|name| contains_quoted_literal(&assertion.statement, name))
                .collect();
            if !other_delimited_parameters.is_empty() {
                ambiguous_row_assertions.push(ParameterRowAmbiguity {
                    unresolved_assertion_index: unresolved_assertions.len(),
                    table_header_byte_offset: header,
                    anchored_parameter: &definition.parameter,
                    other_delimited_parameters,
                });
                unresolved_assertions.push(assertion);
                continue;
            }
        }
        entities[index].assertions.push(assertion);
    }
    ParameterResolution {
        entities,
        unresolved_assertions,
        ambiguous_row_assertions,
    }
}

#[cfg(test)]
mod parameter_resolution_tests {
    use super::*;

    #[test]
    fn links_only_exact_case_sensitive_single_row_evidence() {
        let source = "| Parameter | Description | Unit |\n| --- | --- | --- |\n| rate | Speed | m/s |\n| rate | Other | Hz |\n";
        let definitions = parameter_definitions(source);
        let fact = |parameter: &str, quote: &str, offset| ParameterFact {
            statement: "Unverified claim".into(),
            parameter: parameter.into(),
            section: String::new(),
            evidence_quote: quote.into(),
            source_byte_offset: offset,
        };
        let offset = source.find("Speed").unwrap();
        let assertions = vec![
            fact("rate", "Speed", offset),
            fact("Rate", "Speed", offset),
            fact("rate", "Wrong", offset),
            fact("rate", "Speed | m/s |\n| rate", offset),
            fact("rate", "Other", source.find("Other").unwrap()),
        ];
        let result =
            resolve_parameter_entities(source, &definitions, &assertions, &Default::default());
        assert_eq!(result.entities.len(), 2);
        assert_eq!(result.entities[0].assertions.len(), 1);
        assert_eq!(result.entities[1].assertions.len(), 1);
        assert_eq!(result.entities[0].properties[0].value, "m/s");
        assert!(!result.entities[0].assertion_semantics_verified);
        assert_eq!(result.unresolved_assertions.len(), 3);
    }
}

#[cfg(test)]
mod parameter_definition_tests {
    use super::*;

    #[test]
    fn explicit_columns_and_source_rows_define_independent_parameters() {
        let source = "# First\n| Description | Parameter | Unit |\n| --- | --- | --- |\n| Speed | rate | m/s |\n| continuation | | |\n\n# Second\n| Parameter | Description |\n| --- | --- |\n| rate | Other rate |\n";
        let definitions = parameter_definitions(source);
        assert_eq!(definitions.len(), 2);
        assert_eq!(definitions[0].parameter, "rate");
        assert_eq!(definitions[0].description, "Speed");
        assert_eq!(definitions[1].section, "# Second");
        for definition in definitions {
            assert!(source[definition.source_byte_offset..].starts_with(&definition.row_quote));
        }
    }

    #[test]
    fn ambiguous_headers_fences_and_reserved_rows_are_not_definitions() {
        let source = "| Parameter | Parameter | Description |\n| --- | --- | --- |\n| a | b | text |\n\n```\n| Parameter | Description |\n| --- | --- |\n| a | text |\n```\n\n| Parameter | Description |\n| --- | --- |\n| Reserved | future |\n| | continuation |\n";
        assert!(parameter_definitions(source).is_empty());
    }
}

/// Read-only audit of unresolved facts against independently verified parameter
/// evidence. Matching is by the exact normalized source anchor, never by a
/// proposed message name or semantic similarity.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct ParameterStructureAudit {
    pub no_source_type: usize,
    pub verified_parameter_assertions: usize,
    pub parameter_shaped_without_verified_evidence: usize,
    pub other_unresolved: usize,
    pub distinct_parameters: usize,
    pub distinct_sections: usize,
    /// Exact source lines for parameter-shaped facts without verified parameter evidence.
    pub unverified_table_lines: Vec<usize>,
    /// Exact source lines for facts outside recognized parameter tables.
    pub other_unresolved_lines: Vec<usize>,
    /// Facts in an explicit message table row declaring its own type.
    pub explicit_message_row_lines: Vec<(usize, String)>,
    /// Facts in a message table row without an explicit type declaration.
    pub untyped_message_row_lines: Vec<usize>,
    /// Facts outside lexer-recognized message table rows.
    pub outside_message_row_lines: Vec<usize>,
    /// Unverified/other occurrences located in any lexer-recognized table row.
    /// The header is descriptive evidence only, not a message identity.
    pub remaining_lexer_table_rows: Vec<(usize, String)>,
    /// Unverified/other occurrences outside all lexer-recognized table rows.
    pub remaining_outside_lexer_tables: Vec<usize>,
    /// Distinct lexer rows containing remaining facts: source line, byte span,
    /// individual cell excerpts. Observational only, no ownership inferred.
    pub remaining_lexer_row_cells: Vec<(usize, usize, usize, Vec<String>)>,
    /// Source-backed row classification, without inferring parameter ownership.
    pub remaining_row_kinds: Vec<(usize, usize, usize, String)>,
    /// Adjacent lexer rows in the same table, with exact source boundaries.
    /// (line, row_start, previous_row_start, next_row_start, empty_first, empty_second).
    /// Neighbor offsets are observations, never parameter or message ownership.
    pub remaining_row_neighbors: Vec<RemainingRowNeighbor>,

    /// Source-backed cells for remaining facts; never interpreted as ownership.
    /// Includes each cell's own source span when the lexer provides one.
    pub remaining_lexer_cell_spans: Vec<(usize, usize, usize, String)>,
    /// Explicit reserved markers, distinguished from parameter definitions.
    pub reserved_marker_lines: Vec<usize>,
    /// Rows with empty first cells or prose-like continuations; observational.
    pub continuation_row_lines: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct RemainingRowNeighbor {
    pub line: usize,
    pub row_start: usize,
    pub previous_row_start: Option<usize>,
    pub next_row_start: Option<usize>,
    pub empty_first: bool,
    pub empty_second: bool,
}

/// Classify observed source cells without attaching continuation text to
/// preceding parameters or inferring semantic entity types.
fn audit_parameter_row_kind(cells: &[String]) -> &'static str {
    let first = cells.first().map(|s| s.trim()).unwrap_or("");
    let second = cells.get(1).map(|s| s.trim()).unwrap_or("");
    if first.is_empty() && second.is_empty() {
        return "empty";
    }
    let tokens: Vec<_> = first.split_whitespace().collect();
    if tokens.len() == 2 && tokens[1].eq_ignore_ascii_case("reserved") {
        return "reserved_marker_candidate";
    }
    // A named optional key can be explicitly repeated in the value cell.
    // This is only a candidate: no ownership or fact verification follows.
    if let Some((_, name)) = first.rsplit_once('(')
        && let Some(name) = name.strip_suffix(')')
    {
        let name = name.trim();
        if !name.is_empty()
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && second
                .strip_prefix(name)
                .is_some_and(|tail| tail.starts_with('='))
        {
            return "named_key_candidate";
        }
    }
    if first.starts_with('(') || first.ends_with(':') {
        return "possible_continuation";
    }
    if tokens.len() == 1
        && tokens[0]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !second.is_empty()
    {
        return "single_token_first_cell";
    }
    "unclassified_row"
}

/// Record lexer-backed row evidence without reconstructing a second table
/// index. Row spans are byte-accurate even when HTML rows share a source line.
fn record_remaining_lexer_row(
    analysis: &simplelexer::tablelexer::DocumentAnalysis<'_>,
    offset: usize,
    line: usize,
    result: &mut ParameterStructureAudit,
) {
    if let Some((table, row)) = analysis.source_row_at(offset) {
        let header = table
            .rows
            .first()
            .map(|header| {
                header
                    .cells
                    .iter()
                    .map(|cell| cell.text.trim())
                    .collect::<Vec<_>>()
                    .join(" | ")
            })
            .unwrap_or_default();
        result.remaining_lexer_table_rows.push((line, header));
        let cells = row
            .cells
            .iter()
            .map(|cell| cell.text.trim().chars().take(120).collect::<String>())
            .collect::<Vec<_>>();
        if let Some(index) = table.rows.iter().position(|candidate| {
            candidate.span.start == row.span.start && candidate.span.end == row.span.end
        }) {
            let previous = index
                .checked_sub(1)
                .and_then(|i| table.rows.get(i))
                .map(|neighbor| neighbor.span.start);
            let next = table
                .rows
                .get(index + 1)
                .map(|neighbor| neighbor.span.start);
            let neighbor = RemainingRowNeighbor {
                line,
                row_start: row.span.start,
                previous_row_start: previous,
                next_row_start: next,
                empty_first: row
                    .cells
                    .first()
                    .is_none_or(|cell| cell.text.trim().is_empty()),
                empty_second: row
                    .cells
                    .get(1)
                    .is_none_or(|cell| cell.text.trim().is_empty()),
            };
            if !result.remaining_row_neighbors.contains(&neighbor) {
                result.remaining_row_neighbors.push(neighbor);
            }
        }
        let kind = audit_parameter_row_kind(&cells);
        let classified = (line, row.span.start, row.span.end, kind.to_owned());
        if !result.remaining_row_kinds.contains(&classified) {
            result.remaining_row_kinds.push(classified);
        }
        let evidence = (line, row.span.start, row.span.end, cells);
        if !result.remaining_lexer_row_cells.contains(&evidence) {
            result.remaining_lexer_row_cells.push(evidence);
        }
        for cell in &row.cells {
            let item = (
                line,
                cell.span.start,
                cell.span.end,
                cell.text.trim().to_owned(),
            );
            if !result.remaining_lexer_cell_spans.contains(&item) {
                result.remaining_lexer_cell_spans.push(item);
            }
        }
        let first = row.cells.first().map(|cell| cell.text.trim()).unwrap_or("");
        if kind == "reserved_marker_candidate" {
            // Record the lexical marker without inferring an entity type.
            result.reserved_marker_lines.push(line);
        } else if first.is_empty() || first.split_whitespace().count() > 5 {
            // A syntactic continuation candidate, not an inferred parameter.
            result.continuation_row_lines.push(line);
        }
    } else {
        result.remaining_outside_lexer_tables.push(line);
    }
}

/// Exact-source coverage of unresolved facts by the independent parameter inventory.
/// This is diagnostic only: coverage never establishes message ownership.
#[derive(Debug, Default)]
pub(super) struct ParameterCoverage {
    pub unresolved: usize,
    pub matched: usize,
    pub unmatched_parameter: usize,
    pub other: usize,
    pub by_section: std::collections::BTreeMap<String, (usize, usize, usize)>,
    pub unmatched_by_lexer_kind: std::collections::BTreeMap<String, usize>,
    pub unmatched_rows: Vec<(usize, usize, String)>,
    /// (lexer row start, quote begins at the stored source anchor and fits in row).
    /// Occurrences are retained; false also covers missing or inconsistent evidence.
    pub unmatched_evidence: Vec<(usize, bool)>,
}

pub(super) fn parameter_coverage_in_document(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    analysis: &simplelexer::tablelexer::DocumentAnalysis,
    normalized: &simplelexer::tablelexer::NormalizedTableText,
    inventory: &[ParameterFact],
) -> ParameterCoverage {
    let document = analysis.source;
    let anchors: std::collections::BTreeSet<_> = inventory
        .iter()
        .map(|fact| {
            (
                fact.source_byte_offset,
                fact.statement.as_str(),
                fact.evidence_quote.as_str(),
            )
        })
        .collect();
    let structure = SourceStructure::from_analysis(document, analysis);
    let lines: Vec<_> = document.lines().collect();
    let mut coverage = ParameterCoverage::default();
    for candidate in candidates {
        let Some((window, start)) = source_window_index(&candidate.id)
            .and_then(|index| sources.get(index).zip(starts.get(index)))
        else {
            continue;
        };
        for fact in &candidate.facts {
            if !matches!(
                resolve_fact_type_with_flattened_tables(
                    window, *start, document, fact, true, &structure
                ),
                Err(ResolutionFailure::NoSourceType)
            ) {
                continue;
            }
            coverage.unresolved += 1;
            let absolute = fact
                .source_byte_offset
                .and_then(|offset| start.checked_add(offset));
            let line_index = absolute.and_then(|offset| {
                crate::utils::stringutils::line_index_at_byte_offset(document, offset)
            });
            let section = line_index
                .and_then(|index| lines.get(..=index))
                .and_then(|prefix| {
                    prefix
                        .iter()
                        .rev()
                        .find(|line| line.trim_start().starts_with('#'))
                })
                .map(|heading| heading.trim().to_owned())
                .unwrap_or_default();
            let counts = coverage.by_section.entry(section).or_default();
            let is_parameter = line_index
                .is_some_and(|index| unresolved_source_shape(document, index) == "parameter");
            let matched = absolute
                .and_then(|offset| normalized.source_offset(offset))
                .zip(fact.evidence_quote.as_deref())
                .is_some_and(|(offset, quote)| {
                    anchors.contains(&(offset, fact.statement.as_str(), quote))
                });
            if matched {
                coverage.matched += 1;
                counts.0 += 1;
            } else if is_parameter {
                coverage.unmatched_parameter += 1;
                counts.1 += 1;
                let (kind, row_start) = absolute
                    .and_then(|offset| analysis.source_row_at(offset))
                    .map(|(_, row)| {
                        let cells = row
                            .cells
                            .iter()
                            .map(|cell| cell.text.trim().to_owned())
                            .collect::<Vec<_>>();
                        (audit_parameter_row_kind(&cells).to_owned(), row.span.start)
                    })
                    .unwrap_or_else(|| ("outside_lexer_table".to_owned(), usize::MAX));
                *coverage
                    .unmatched_by_lexer_kind
                    .entry(kind.clone())
                    .or_default() += 1;
                coverage.unmatched_rows.push((
                    line_index.map_or(0, |index| index + 1),
                    row_start,
                    kind,
                ));
                let evidence_in_row = absolute
                    .and_then(|offset| analysis.source_row_at(offset).map(|(_, row)| (offset, row)))
                    .zip(fact.evidence_quote.as_deref())
                    .is_some_and(|((offset, row), quote)| {
                        !quote.is_empty()
                            && offset >= row.span.start
                            && offset
                                .checked_add(quote.len())
                                .is_some_and(|end| end <= row.span.end)
                            && document.get(offset..offset + quote.len()) == Some(quote)
                    });
                coverage
                    .unmatched_evidence
                    .push((row_start, evidence_in_row));
            } else {
                coverage.other += 1;
                counts.2 += 1;
            }
        }
    }
    coverage
}

pub(super) fn parameter_structure_audit(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    analysis: &simplelexer::tablelexer::DocumentAnalysis,
    normalized: &simplelexer::tablelexer::NormalizedTableText,
    inventory: &[ParameterFact],
) -> ParameterStructureAudit {
    let document = analysis.source;
    let anchors: std::collections::BTreeSet<_> = inventory
        .iter()
        .map(|fact| {
            (
                fact.source_byte_offset,
                fact.statement.as_str(),
                fact.evidence_quote.as_str(),
            )
        })
        .collect();
    let structure = SourceStructure::from_analysis(document, analysis);
    let mut result = ParameterStructureAudit {
        distinct_parameters: inventory
            .iter()
            .map(|fact| fact.parameter.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        distinct_sections: inventory
            .iter()
            .map(|fact| fact.section.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        ..Default::default()
    };
    for candidate in candidates {
        let Some((window, start)) = source_window_index(&candidate.id)
            .and_then(|index| sources.get(index).zip(starts.get(index)))
        else {
            continue;
        };
        for fact in &candidate.facts {
            if !matches!(
                resolve_fact_type_with_flattened_tables(
                    window, *start, document, fact, true, &structure
                ),
                Err(ResolutionFailure::NoSourceType)
            ) {
                continue;
            }
            result.no_source_type += 1;
            let absolute = fact
                .source_byte_offset
                .and_then(|offset| start.checked_add(offset));
            let line = absolute.and_then(|offset| {
                crate::utils::stringutils::line_index_at_byte_offset(document, offset)
            });
            // Observe exact lexer row boundaries independently of the
            // heuristic parameter-shaped triage; never assign identity here.
            if let (Some(offset), Some(index)) = (absolute, line) {
                if let Some(owner) = structure.table_row_type_at(offset) {
                    result.explicit_message_row_lines.push((index + 1, owner));
                } else if structure.is_message_table_row_at(offset) {
                    result.untyped_message_row_lines.push(index + 1);
                } else {
                    result.outside_message_row_lines.push(index + 1);
                }
            }
            let verified_anchor = absolute
                .and_then(|offset| normalized.source_offset(offset))
                .zip(fact.evidence_quote.as_deref())
                .is_some_and(|(offset, quote)| {
                    anchors.contains(&(offset, fact.statement.as_str(), quote))
                });
            if verified_anchor {
                result.verified_parameter_assertions += 1;
            } else if line.map(|index| unresolved_source_shape(document, index))
                != Some("parameter")
            {
                result.other_unresolved += 1;
                if let (Some(offset), Some(index)) = (absolute, line) {
                    record_remaining_lexer_row(analysis, offset, index + 1, &mut result);
                }
                if let Some(index) = line {
                    result.other_unresolved_lines.push(index + 1);
                }
            } else {
                result.parameter_shaped_without_verified_evidence += 1;
                if let (Some(offset), Some(index)) = (absolute, line) {
                    record_remaining_lexer_row(analysis, offset, index + 1, &mut result);
                }
                if let Some(index) = line {
                    result.unverified_table_lines.push(index + 1);
                }
            }
        }
    }
    result.unverified_table_lines.sort_unstable();
    result.other_unresolved_lines.sort_unstable();
    result.explicit_message_row_lines.sort_unstable();
    result.untyped_message_row_lines.sort_unstable();
    result.outside_message_row_lines.sort_unstable();
    result.remaining_lexer_table_rows.sort_unstable();
    result.remaining_outside_lexer_tables.sort_unstable();
    result.remaining_lexer_row_cells.sort_unstable();
    result.remaining_row_kinds.sort_unstable();
    result.remaining_row_neighbors.sort_unstable();
    result.remaining_lexer_cell_spans.sort_unstable();
    result.reserved_marker_lines.sort_unstable();
    result.reserved_marker_lines.dedup();
    result.continuation_row_lines.sort_unstable();
    result.continuation_row_lines.dedup();
    result
}

pub(super) struct DocumentIdentityContext<'a> {
    pub document: &'a str,
    pub analysis: &'a simplelexer::tablelexer::DocumentAnalysis<'a>,
    pub original: &'a str,
    pub pre_normalized: &'a str,
    pub original_analysis: &'a simplelexer::tablelexer::DocumentAnalysis<'a>,
    pub row_spans: &'a [simplelexer::tablelexer::RowTextMapping],
}

pub(super) fn resolution_diagnostics_in_document(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    context: &DocumentIdentityContext<'_>,
) -> ResolutionDiagnostics {
    let document = context.document;
    let structure = SourceStructure::from_analysis(document, context.analysis)
        .with_original_table_rows(
            context.original,
            context.pre_normalized,
            context.original_analysis,
            context.row_spans,
        );
    let mut result = ResolutionDiagnostics::default();
    for candidate in candidates {
        let window = source_window_index(&candidate.id);
        for fact in &candidate.facts {
            let Some((source, start)) = window.and_then(|i| sources.get(i).zip(starts.get(i)))
            else {
                result.invalid_window += 1;
                continue;
            };
            match resolve_fact_type_with_flattened_tables(
                source, *start, document, fact, true, &structure,
            ) {
                Ok(_) => {}
                Err(ResolutionFailure::AmbiguousLocator) => result.ambiguous_locator += 1,
                Err(ResolutionFailure::MissingEvidence) => result.missing_evidence += 1,
                Err(ResolutionFailure::InvalidLocator) => result.invalid_offset_or_quote += 1,
                Err(ResolutionFailure::NoSourceType) => result.no_source_type += 1,
                Err(ResolutionFailure::ConflictingType) => result.conflicting_type += 1,
            }
        }
    }
    result
}

/// Replay-only inventory: one record per unresolved fact occurrence, including
/// its nearest source heading and structural hint. No ownership is inferred.
pub(super) fn unresolved_fact_inventory_in_document(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    context: &DocumentIdentityContext<'_>,
) -> Vec<String> {
    let document = context.document;
    let structure = SourceStructure::from_analysis(document, context.analysis)
        .with_original_table_rows(
            context.original,
            context.pre_normalized,
            context.original_analysis,
            context.row_spans,
        );
    let lines: Vec<&str> = document.lines().collect();
    let mut records = Vec::new();
    for candidate in candidates {
        let window_index = source_window_index(&candidate.id);
        for fact in &candidate.facts {
            let location = window_index.and_then(|i| sources.get(i).zip(starts.get(i)));
            let failure = match location {
                None => Some("invalid_window"),
                Some((window, start)) => match resolve_fact_type_with_flattened_tables(
                    window, *start, document, fact, true, &structure,
                ) {
                    Ok(_) => None,
                    Err(ResolutionFailure::AmbiguousLocator) => Some("ambiguous_locator"),
                    Err(ResolutionFailure::MissingEvidence) => Some("missing_evidence"),
                    Err(ResolutionFailure::InvalidLocator) => Some("invalid_offset_or_quote"),
                    Err(ResolutionFailure::NoSourceType) => Some("no_source_type"),
                    Err(ResolutionFailure::ConflictingType) => Some("conflicting_type"),
                },
            };
            let Some(failure) = failure else { continue };
            let absolute = location.and_then(|(_, start)| {
                fact.source_byte_offset
                    .and_then(|offset| start.checked_add(offset))
            });
            let line_index = absolute.and_then(|byte| {
                crate::utils::stringutils::line_index_at_byte_offset(document, byte)
            });
            let section = line_index
                .and_then(|index| lines.get(..=index))
                .and_then(|prefix| {
                    prefix
                        .iter()
                        .rev()
                        .find(|line| line.trim_start().starts_with('#'))
                })
                .map(|heading| heading.trim())
                .unwrap_or("[no heading]");
            let shape = if absolute.is_some_and(|at| structure.overlaps_fence(at, at + 1)) {
                "fenced_code"
            } else {
                line_index
                    .map(|index| unresolved_source_shape(document, index))
                    .unwrap_or("unknown")
            };
            let line = line_index.map(|index| index + 1).unwrap_or(0);
            records.push((
                line,
                absolute.unwrap_or(usize::MAX),
                format!(
                    "line={line} byte={} cause={failure} hint={shape} section={section:?} candidate={:?} statement={:?}",
                    absolute.map_or_else(|| "unknown".to_owned(), |byte| byte.to_string()),
                    candidate.id,
                    fact.statement,
                ),
            ));
        }
    }
    records.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
    records.into_iter().map(|(_, _, record)| record).collect()
}

/// Conservative lexical mentions only. These are NOT source-proven identities:
/// a nonempty quoted token must be quoted and immediately followed by "message"
/// or "command". The extractor never assigns ownership from these mentions.
fn explicit_message_mentions(statement: &str) -> Vec<String> {
    // Only quoted, nonempty tokens followed by "message"/"command", or
    // connected to such a token through a comma/and/or enumeration.
    // A mention is not an identity and does not establish fact ownership.
    let chars: Vec<char> = statement.chars().collect();
    let mut tokens: Vec<(String, usize, usize)> = Vec::new();
    let mut i = 0;
    while i + 2 < chars.len() {
        let closing = match chars[i] {
            '\'' => '\'',
            '"' => '"',
            '‘' => '’',
            '“' => '”',
            _ => {
                i += 1;
                continue;
            }
        };
        if let Some(end) = (i + 1..chars.len()).find(|&j| chars[j] == closing) {
            let token: String = chars[i + 1..end].iter().collect();
            if !token.trim().is_empty() && !token.chars().any(char::is_whitespace) {
                tokens.push((token, i, end + 1));
            }
            i = end + 1;
        } else {
            i += 1;
        }
    }
    let mut mentions = std::collections::BTreeSet::new();
    for (index, (identifier, _, end)) in tokens.iter().enumerate() {
        let tail: String = chars[*end..].iter().take(32).collect();
        let tail = tail.trim_start().to_ascii_lowercase();
        let is_message = ["message", "command"].iter().any(|word| {
            tail.strip_prefix(word)
                .is_some_and(|rest| !rest.chars().next().is_some_and(|c| c.is_ascii_alphabetic()))
        });
        if !is_message {
            continue;
        }
        mentions.insert(identifier.clone());
        // Walk backwards through a syntactically connected list of quoted
        // tokens, never across ordinary prose or unrelated quoted fields.
        let mut cursor = index;
        while cursor > 0 {
            let (_, _, previous_end) = &tokens[cursor - 1];
            let (_, current_start, _) = &tokens[cursor];
            let separator: String = chars[*previous_end..*current_start].iter().collect();
            let separator = separator.trim().to_ascii_lowercase();
            if !matches!(separator.as_str(), "," | ", or" | ", and" | "or" | "and") {
                break;
            }
            mentions.insert(tokens[cursor - 1].0.clone());
            cursor -= 1;
        }
    }
    mentions.into_iter().collect()
}

/// Protocol examples are a separate lexical category, not a message identity.
/// Require a single-letter command at the start and an inline explanation;
/// never interpret an arbitrary prose sentence as an example.
fn protocol_example_prefix(statement: &str) -> Option<char> {
    let line = statement.trim_start();
    let mut chars = line.chars();
    let command = chars.next()?;
    if !command.is_ascii_alphabetic() || !chars.next()?.is_whitespace() {
        return None;
    }
    if !line.contains('#') {
        return None;
    }
    Some(command)
}

/// Replay-only cross-reference inventory. One row per unresolved fact
/// occurrence; explicit mentions in statements are hints, never identity
/// evidence. Missing locators and conflicting types are retained.
pub(super) fn unresolved_message_reference_inventory(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    context: &DocumentIdentityContext<'_>,
) -> Vec<String> {
    let structure = SourceStructure::from_analysis(context.document, context.analysis)
        .with_original_table_rows(
            context.original,
            context.pre_normalized,
            context.original_analysis,
            context.row_spans,
        );
    let mut records = Vec::new();
    for candidate in candidates {
        let location = source_window_index(&candidate.id)
            .and_then(|index| sources.get(index).zip(starts.get(index)));
        for fact in &candidate.facts {
            let failure = match location {
                None => Some("invalid_window"),
                Some((window, start)) => match resolve_fact_type_with_flattened_tables(
                    window,
                    *start,
                    context.document,
                    fact,
                    true,
                    &structure,
                ) {
                    Ok(_) => None,
                    Err(ResolutionFailure::AmbiguousLocator) => Some("ambiguous_locator"),
                    Err(ResolutionFailure::MissingEvidence) => Some("missing_evidence"),
                    Err(ResolutionFailure::InvalidLocator) => Some("invalid_offset_or_quote"),
                    Err(ResolutionFailure::NoSourceType) => Some("no_source_type"),
                    Err(ResolutionFailure::ConflictingType) => Some("conflicting_type"),
                },
            };
            let Some(cause) = failure else { continue };
            let mentions = explicit_message_mentions(&fact.statement);
            let example = protocol_example_prefix(&fact.statement);
            let byte = location.and_then(|(_, start)| {
                fact.source_byte_offset
                    .and_then(|offset| start.checked_add(offset))
            });
            let line = byte
                .and_then(|offset| {
                    crate::utils::stringutils::line_index_at_byte_offset(context.document, offset)
                })
                .map(|index| index + 1);
            records.push((
                byte.unwrap_or(usize::MAX),
                format!(
                    "line={} cause={cause} mentions={mentions:?} relation={} example_prefix={example:?} provenance=statement_only candidate={:?} statement={:?}",
                    line.map_or_else(|| "unknown".to_owned(), |n| n.to_string()),
                    if mentions.len() > 1 { "multiple" } else if mentions.len() == 1 { "single" } else { "none" },
                    candidate.id,
                    fact.statement
                ),
            ));
        }
    }
    records.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    records.into_iter().map(|(_, record)| record).collect()
}

#[cfg(test)]
#[path = "../../tests/workflows/message_identity_message_reference_inventory_tests.rs"]
mod message_reference_inventory_tests;

/// Replay-only audit of assignments removed by the untyped HTML-row boundary.
/// Compares the same resolver with and without that boundary; no projection changes.
pub(super) fn table_boundary_blocked_assignments(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    context: &DocumentIdentityContext<'_>,
) -> Vec<String> {
    let document = context.document;
    let structure = SourceStructure::from_analysis(document, context.analysis)
        .with_original_table_rows(
            context.original,
            context.pre_normalized,
            context.original_analysis,
            context.row_spans,
        );
    let mut legacy = SourceStructure::from_analysis(document, context.analysis)
        .with_original_table_rows(
            context.original,
            context.pre_normalized,
            context.original_analysis,
            context.row_spans,
        );
    legacy.table_row_ranges.clear();
    let mut unique = std::collections::BTreeMap::new();
    for candidate in candidates {
        let Some(window) = source_window_index(&candidate.id) else {
            continue;
        };
        let Some((source, start)) = sources.get(window).zip(starts.get(window)) else {
            continue;
        };
        for fact in &candidate.facts {
            let Some(offset) = fact.source_byte_offset else {
                continue;
            };
            let Some(absolute) = start.checked_add(offset) else {
                continue;
            };
            if !structure.is_message_table_row_at(absolute)
                || structure.table_row_type_at(absolute).is_some()
            {
                continue;
            }
            if resolve_fact_type_with_flattened_tables(
                source, *start, document, fact, true, &structure,
            ) != Err(ResolutionFailure::NoSourceType)
            {
                continue;
            }
            let Ok(old_type) = resolve_fact_type_with_flattened_tables(
                source, *start, document, fact, true, &legacy,
            ) else {
                continue;
            };
            let line = document.as_bytes()[..absolute]
                .iter()
                .filter(|&&byte| byte == b'\n')
                .count()
                + 1;
            let key = (
                absolute,
                fact.statement.clone(),
                fact.evidence_quote.clone(),
            );
            unique.entry(key).or_insert_with(|| {
                format!(
                    "line={line} byte={absolute} previous_type={} statement={:?} evidence={:?}",
                    old_type,
                    fact.statement.chars().take(160).collect::<String>(),
                    fact.evidence_quote
                        .as_deref()
                        .unwrap_or("")
                        .chars()
                        .take(160)
                        .collect::<String>()
                )
            });
        }
    }
    unique.into_values().collect()
}

/// Replay-only comparison against the previous HTML-only table-row resolver.
/// Reports source-backed assignments, not candidate occurrence counts.
pub(super) fn generic_table_identity_gains(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    context: &DocumentIdentityContext<'_>,
) -> Vec<String> {
    let current = SourceStructure::from_analysis(context.document, context.analysis)
        .with_original_table_rows(
            context.original,
            context.pre_normalized,
            context.original_analysis,
            context.row_spans,
        );
    let mut previous = SourceStructure::from_analysis(context.document, context.analysis)
        .with_original_table_rows(
            context.original,
            context.pre_normalized,
            context.original_analysis,
            context.row_spans,
        );
    // The former resolver used row ownership only for HTML tables.
    // Preserve normalized rows mapped from original HTML, but remove rows
    // discovered solely through Markdown table parsing.
    let translated: std::collections::HashSet<(usize, usize)> = context
        .row_spans
        .iter()
        .map(|mapping| (mapping.rendered.start, mapping.rendered.end))
        .collect();
    let markdown_rows: std::collections::HashSet<(usize, usize)> = context
        .analysis
        .blocks
        .iter()
        .filter_map(|block| match block {
            simplelexer::tablelexer::DocumentChunk::Table(table)
                if table.table_type == simplelexer::tablelexer::TableType::Markdown =>
            {
                Some(table.rows.iter().map(|row| (row.span.start, row.span.end)))
            }
            _ => None,
        })
        .flatten()
        .filter(|span| !translated.contains(span))
        .collect();
    previous
        .table_row_ranges
        .retain(|range| !markdown_rows.contains(&(range.start, range.end)));
    previous
        .table_row_owners
        .retain(|(range, _)| !markdown_rows.contains(&(range.start, range.end)));

    let mut gains = std::collections::BTreeMap::new();
    for candidate in candidates {
        let Some(window) = source_window_index(&candidate.id) else {
            continue;
        };
        let Some((source, start)) = sources.get(window).zip(starts.get(window)) else {
            continue;
        };
        for fact in &candidate.facts {
            let Ok(new_type) = resolve_fact_type_with_flattened_tables(
                source,
                *start,
                context.document,
                fact,
                true,
                &current,
            ) else {
                continue;
            };
            let old = resolve_fact_type_with_flattened_tables(
                source,
                *start,
                context.document,
                fact,
                true,
                &previous,
            );
            if old == Ok(new_type.clone()) {
                continue;
            }
            let Some(absolute) = fact
                .source_byte_offset
                .and_then(|offset| start.checked_add(offset))
            else {
                continue;
            };
            let Some((range, row_type)) = current
                .table_row_ranges
                .iter()
                .find(|range| range.contains(&absolute))
                .map(|range| (range, current.table_row_type_at(absolute)))
            else {
                continue;
            };
            let line = context.document.as_bytes()[..absolute]
                .iter()
                .filter(|&&byte| byte == b'\n')
                .count()
                + 1;
            let key = (
                absolute,
                fact.statement.clone(),
                fact.evidence_quote.clone(),
            );
            gains.entry(key).or_insert_with(|| format!(
                "line={line} byte={absolute} row={}..{} row_type={:?} previous={old:?} new_type={} statement={:?} evidence={:?}",
                range.start, range.end, row_type,
                new_type,
                fact.statement.chars().take(140).collect::<String>(),
                fact.evidence_quote.as_deref().unwrap_or("")
                    .chars().take(140).collect::<String>(),
            ));
        }
    }
    gains.into_values().collect()
}

/// Read-only diff of facts newly resolved by flattened table ownership.
/// One line per unique source-backed fact; duplicate candidate occurrences
/// do not inflate the reported gain.
pub(super) fn flattened_table_identity_gains(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    document: &str,
) -> Vec<String> {
    let structure = SourceStructure::from_document(document);
    let mut gains = std::collections::BTreeMap::new();
    let lines: Vec<&str> = document.lines().collect();
    let tree = &structure.tree;
    for candidate in candidates {
        let Some(window_index) = source_window_index(&candidate.id) else {
            continue;
        };
        let Some((window, start)) = sources.get(window_index).zip(starts.get(window_index)) else {
            continue;
        };
        for fact in &candidate.facts {
            let Ok(letter) = resolve_fact_type_with_flattened_tables(
                window, *start, document, fact, true, &structure,
            ) else {
                continue;
            };
            if !matches!(
                resolve_fact_type_with_flattened_tables(
                    window, *start, document, fact, false, &structure
                ),
                Err(ResolutionFailure::NoSourceType)
            ) {
                continue;
            }
            let Some(absolute) = fact
                .source_byte_offset
                .and_then(|offset| start.checked_add(offset))
            else {
                continue;
            };
            let Some(line_index) =
                crate::utils::stringutils::line_index_at_byte_offset(document, absolute)
            else {
                continue;
            };
            let Some(source_line) = lines.get(line_index) else {
                continue;
            };
            let Some(owner) = tree.flattened_table_owner(document, line_index) else {
                continue;
            };
            if owner != letter {
                continue;
            }
            let mut declaration = None;
            for (i, raw) in lines.iter().enumerate().take(line_index + 1).rev() {
                let line = raw.trim();
                if line.starts_with('#') || is_table_caption(line) {
                    break;
                }
                if explicit_identity_label(line) == Some(letter.clone()) && line.contains('|') {
                    declaration = Some(i + 1);
                    break;
                }
            }
            let evidence = fact.evidence_quote.as_deref().unwrap_or("");
            let snippet =
                |s: &str| -> String { s.chars().take(110).collect::<String>().replace('\n', " ") };
            gains.entry((absolute, fact.statement.clone(), evidence.to_owned()))
                .or_insert_with(|| format!(
                    "line={} type={} declaration_line={} reason=flattened_table_continuation statement={:?} source={:?}",
                    line_index + 1,
                    letter,
                    declaration.map_or("unknown".into(), |n| n.to_string()),
                    snippet(&fact.statement),
                    snippet(source_line)
                ));
        }
    }
    gains.into_values().collect()
}

/// Read-only provenance audit for the flattened-table gains. Do not confuse
/// a valid owner inferred from source structure with a verified assertion span.
/// Byte-level relationship of an evidence quote to its proposed source anchor.
/// Multiple occurrences are kept visible: a common short quote is not proof.
fn quote_anchor_audit(
    document: &str,
    quote: &str,
    anchor: usize,
) -> (&'static str, usize, Option<usize>) {
    if quote.is_empty() || anchor > document.len() {
        return ("missing_quote_or_anchor", 0, None);
    }
    let occurrences: Vec<usize> = overlapping_match_offsets(document, quote).collect();
    let count = occurrences.len();
    if count == 0 {
        return ("quote_not_found", 0, None);
    }
    if occurrences.contains(&anchor) {
        return ("quote_starts_at_anchor", count, Some(anchor));
    }
    if occurrences
        .iter()
        .any(|&at| at < anchor && anchor < at + quote.len())
    {
        return (
            "quote_overlaps_anchor",
            count,
            occurrences
                .iter()
                .copied()
                .find(|&at| at < anchor && anchor < at + quote.len()),
        );
    }
    let nearest = occurrences
        .into_iter()
        .min_by_key(|&at| at.abs_diff(anchor));
    ("quote_disjoint_from_anchor", count, nearest)
}

#[cfg(test)]
#[path = "../../tests/workflows/message_identity_quote_anchor_audit_tests.rs"]
mod quote_anchor_audit_tests;

/// Independently verify the statement text, not just the evidence quote.
/// A quote at the anchor does not establish that a different statement is there.
fn statement_anchor_audit(
    document: &str,
    statement: &str,
    anchor: usize,
    mut belongs_to_owner: impl FnMut(usize) -> bool,
) -> (&'static str, usize, usize) {
    if statement.is_empty() || anchor > document.len() {
        return ("statement_missing", 0, 0);
    }
    let matches: Vec<usize> = overlapping_match_offsets(document, statement).collect();
    let total = matches.len();
    let in_owner = matches.iter().filter(|&&at| belongs_to_owner(at)).count();
    let status = if matches.contains(&anchor) {
        "statement_starts_at_anchor"
    } else if matches
        .iter()
        .any(|&at| at < anchor && anchor < at + statement.len())
    {
        "statement_overlaps_anchor"
    } else if in_owner > 0 {
        "statement_elsewhere_in_owner"
    } else if total > 0 {
        "statement_elsewhere"
    } else {
        "statement_not_found"
    };
    (status, total, in_owner)
}

#[cfg(test)]
#[path = "../../tests/workflows/message_identity_statement_anchor_audit_tests.rs"]
mod statement_anchor_audit_tests;

/// A statement-specific locator is usable for diagnostics only when its exact
/// text occurs once within the proposed owner region. The owner itself is
/// still a structural hypothesis, not an identity proof.
fn unique_statement_offset_in_owner(
    document: &str,
    statement: &str,
    mut belongs_to_owner: impl FnMut(usize) -> bool,
) -> Option<usize> {
    if statement.is_empty() {
        return None;
    }
    let mut matches =
        overlapping_match_offsets(document, statement).filter(|&at| belongs_to_owner(at));
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

#[cfg(test)]
#[path = "../../tests/workflows/message_identity_unique_statement_offset_tests.rs"]
mod unique_statement_offset_tests;

/// Classify a uniquely located statement against the original extraction
/// window. A matching statement outside the window must not silently become
/// evidence for a fact extracted from that window.
fn statement_window_relation(
    statement_at: Option<usize>,
    statement_len: usize,
    window_start: usize,
    window_len: usize,
) -> &'static str {
    let Some(at) = statement_at else {
        return "no_unique_statement";
    };
    let Some(statement_end) = at.checked_add(statement_len) else {
        return "outside_window";
    };
    let Some(window_end) = window_start.checked_add(window_len) else {
        return "outside_window";
    };
    if at >= window_start && statement_end <= window_end {
        "inside_window"
    } else if at < window_end && statement_end > window_start {
        "crosses_window_boundary"
    } else {
        "outside_window"
    }
}

#[cfg(test)]
#[path = "../../tests/workflows/message_identity_statement_window_relation_tests.rs"]
mod statement_window_relation_tests;

/// Read-only inventory of statement locators for every staged fact occurrence.
/// No identity decision is made from these counts.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct StatementLocatorStats {
    pub total: usize,
    pub located: usize,
    pub missing: usize,
    pub exact_match: usize,
    pub mismatch: usize,
    pub different_segment: usize,
    pub invalid_window: usize,
}

pub(super) fn statement_locator_stats(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    document: &str,
) -> StatementLocatorStats {
    let mut stats = StatementLocatorStats::default();
    for candidate in candidates {
        let window = source_window_index(&candidate.id)
            .and_then(|index| sources.get(index).zip(starts.get(index)));
        for fact in &candidate.facts {
            stats.total += 1;
            let Some(offset) = fact.statement_byte_offset else {
                stats.missing += 1;
                continue;
            };
            stats.located += 1;
            let Some((source, start)) = window else {
                stats.invalid_window += 1;
                stats.mismatch += 1;
                continue;
            };
            let valid = offset.checked_add(fact.statement.len()).is_some_and(|end| {
                end <= source.len() && source.get(offset..end) == Some(fact.statement.as_str())
            });
            let absolute = start.checked_add(offset);
            let matches_document = absolute.and_then(|at| {
                at.checked_add(fact.statement.len())
                    .and_then(|end| document.get(at..end))
            }) == Some(fact.statement.as_str());
            if valid && matches_document {
                stats.exact_match += 1;
            } else {
                stats.mismatch += 1;
            }
            if fact
                .source_byte_offset
                .is_some_and(|segment| segment != offset)
            {
                stats.different_segment += 1;
            }
        }
    }
    stats
}

#[cfg(test)]
#[path = "../../tests/workflows/message_identity_statement_locator_stats_tests.rs"]
mod statement_locator_stats_tests;

/// Compare source structures at the evidence anchor and exact statement position.
/// Diagnostic only: an equal section is not proof of equal message identity.
#[derive(Debug, Default)]
pub(super) struct StatementStructureStats {
    pub compared: usize,
    pub same_row: usize,
    pub different_row: usize,
    pub same_section_no_row: usize,
    pub different_section_no_row: usize,
    pub unknown: usize,
    pub missing_anchor: usize,
}

pub(super) fn statement_structure_stats(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    analysis: &simplelexer::tablelexer::DocumentAnalysis,
) -> StatementStructureStats {
    let document = analysis.source;
    let structure = SourceStructure::from_analysis(document, analysis);
    let tree = &structure.tree;
    // Source rows are byte-positioned: multiple HTML rows can share one physical line.
    let line_starts: Vec<usize> = std::iter::once(0)
        .chain(document.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let mut stats = StatementStructureStats::default();
    for candidate in candidates {
        let Some((window, start)) = source_window_index(&candidate.id)
            .and_then(|index| sources.get(index).zip(starts.get(index)))
        else {
            continue;
        };
        for fact in &candidate.facts {
            let Some(statement_offset) = fact.statement_byte_offset else {
                continue;
            };
            let Some(statement_end) = statement_offset.checked_add(fact.statement.len()) else {
                continue;
            };
            if window.get(statement_offset..statement_end) != Some(fact.statement.as_str()) {
                continue;
            }
            let Some(statement_at) = start.checked_add(statement_offset) else {
                continue;
            };
            if document.get(statement_at..statement_at.saturating_add(fact.statement.len()))
                != Some(fact.statement.as_str())
            {
                continue;
            }
            let Some(anchor_offset) = fact.source_byte_offset else {
                stats.missing_anchor += 1;
                continue;
            };
            let Some(anchor_at) = start.checked_add(anchor_offset) else {
                stats.missing_anchor += 1;
                continue;
            };
            if anchor_offset >= window.len() || anchor_at >= document.len() {
                stats.missing_anchor += 1;
                continue;
            }
            stats.compared += 1;
            let statement_line = line_starts
                .partition_point(|at| *at <= statement_at)
                .saturating_sub(1);
            let anchor_line = line_starts
                .partition_point(|at| *at <= anchor_at)
                .saturating_sub(1);
            // Prefer simplelexer's original byte spans over the local line-based
            // Markdown approximation. A physical HTML line can contain many rows.
            let statement_row = analysis
                .source_row_at(statement_at)
                .map(|(_, row)| (row.span.start, row.span.end));
            let anchor_row = analysis
                .source_row_at(anchor_at)
                .map(|(_, row)| (row.span.start, row.span.end));
            // Retain the existing ranges for normalized/flattened message tables.
            let statement_range = structure
                .table_row_ranges
                .iter()
                .position(|r| r.contains(&statement_at));
            let anchor_range = structure
                .table_row_ranges
                .iter()
                .position(|r| r.contains(&anchor_at));
            if let (Some(a), Some(b)) = (statement_range, anchor_range) {
                if a == b {
                    stats.same_row += 1;
                } else {
                    stats.different_row += 1;
                }
            } else if let (Some(a), Some(b)) = (statement_row, anchor_row) {
                if a == b {
                    stats.same_row += 1;
                } else {
                    stats.different_row += 1;
                }
            } else if statement_range.is_some()
                || anchor_range.is_some()
                || statement_row.is_some()
                || anchor_row.is_some()
            {
                stats.unknown += 1;
            } else {
                let a = tree.section(statement_line).map(|s| s.heading_line);
                let b = tree.section(anchor_line).map(|s| s.heading_line);
                match (a, b) {
                    (Some(a), Some(b)) if a == b => stats.same_section_no_row += 1,
                    (Some(_), Some(_)) => stats.different_section_no_row += 1,
                    _ => stats.unknown += 1,
                }
            }
        }
    }
    stats
}

pub(super) fn flattened_gain_provenance_audit(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    document: &str,
) -> Vec<String> {
    let structure = SourceStructure::from_document(document);
    let tree = &structure.tree;
    let lines: Vec<&str> = document.lines().collect();
    let mut audit = std::collections::BTreeMap::new();
    for candidate in candidates {
        let Some(window_index) = source_window_index(&candidate.id) else {
            continue;
        };
        let Some((window, start)) = sources.get(window_index).zip(starts.get(window_index)) else {
            continue;
        };
        for fact in &candidate.facts {
            let Ok(letter) = resolve_fact_type_with_flattened_tables(
                window, *start, document, fact, true, &structure,
            ) else {
                continue;
            };
            if resolve_fact_type_with_flattened_tables(
                window, *start, document, fact, false, &structure,
            ) != Err(ResolutionFailure::NoSourceType)
            {
                continue;
            }
            let Some(absolute) = fact
                .source_byte_offset
                .and_then(|offset| start.checked_add(offset))
            else {
                continue;
            };
            let Some(line_index) =
                crate::utils::stringutils::line_index_at_byte_offset(document, absolute)
            else {
                continue;
            };
            if tree.flattened_table_owner(document, line_index) != Some(letter.clone()) {
                continue;
            }
            let Some(source_line) = lines.get(line_index) else {
                continue;
            };
            let quote = fact.evidence_quote.as_deref().unwrap_or("");
            let (status, occurrences, nearest) = quote_anchor_audit(document, quote, absolute);
            let quote_region = nearest
                .and_then(|at| crate::utils::stringutils::line_index_at_byte_offset(document, at))
                .and_then(|index| tree.flattened_table_owner(document, index));
            let same_owner_region = quote_region == Some(letter.clone());
            let distance = nearest.map(|at| at.abs_diff(absolute));
            let (statement_status, statement_occurrences, statement_in_owner) =
                statement_anchor_audit(document, &fact.statement, absolute, |at| {
                    crate::utils::stringutils::line_index_at_byte_offset(document, at)
                        .and_then(|index| tree.flattened_table_owner(document, index))
                        == Some(letter.clone())
                });
            let unique_statement_byte =
                unique_statement_offset_in_owner(document, &fact.statement, |at| {
                    crate::utils::stringutils::line_index_at_byte_offset(document, at)
                        .and_then(|index| tree.flattened_table_owner(document, index))
                        == Some(letter.clone())
                });
            // Stored offsets are parent-window-relative, unlike the
            // document-absolute diagnostic locator computed above.
            let stored_statement_byte = fact
                .statement_byte_offset
                .and_then(|offset| start.checked_add(offset));
            let stored_statement_matches = stored_statement_byte.map(|at| {
                document.get(at..at.saturating_add(fact.statement.len()))
                    == Some(fact.statement.as_str())
            });
            let stored_statement_agrees = stored_statement_byte
                .zip(unique_statement_byte)
                .map(|(stored, located)| stored == located);
            let statement_window_relation = statement_window_relation(
                unique_statement_byte,
                fact.statement.len(),
                *start,
                window.len(),
            );
            let statement_distance_from_quote =
                unique_statement_byte.map(|at| at.abs_diff(absolute));
            let statement_line = unique_statement_byte
                .and_then(|at| crate::utils::stringutils::line_index_at_byte_offset(document, at))
                .map(|index| index + 1);
            let snippet = |value: &str| {
                value
                    .chars()
                    .take(100)
                    .collect::<String>()
                    .replace('\n', " ")
            };
            audit.entry((absolute, fact.statement.clone(), quote.to_owned()))
                .or_insert_with(|| format!(
                    "line={} byte={} type={} status={} occurrences={} nearest_quote_byte={nearest:?} distance={distance:?} same_owner_region={same_owner_region} statement_status={statement_status} statement_occurrences={statement_occurrences} statement_in_owner={statement_in_owner} unique_statement_byte={unique_statement_byte:?} stored_statement_byte={stored_statement_byte:?} stored_statement_matches={stored_statement_matches:?} stored_statement_agrees={stored_statement_agrees:?} statement_line={statement_line:?} statement_distance_from_quote={statement_distance_from_quote:?} statement_window_relation={statement_window_relation} window_start={start} window_len={} statement={:?} quote={:?} source_line={:?}",
                    line_index + 1, absolute, letter, status, occurrences,
                    window.len(), snippet(&fact.statement), snippet(quote), snippet(source_line)
                ));
        }
    }
    audit.into_values().collect()
}

/// Resolved owner or a shared applicability claim eligible for separate review.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum AssertionTarget {
    Entity(String),
    DocumentClaim,
    SupportingComponentClaim,
    SectionClaim { heading_line: usize },
}

/// An existing lexical declaration is a source occurrence. Equal spelling of
/// independent original declarations does not establish their equivalence.
fn repeated_original_type_declarations<'a>(
    analysis: &simplelexer::tablelexer::DocumentAnalysis<'a>,
) -> std::collections::BTreeSet<&'a str> {
    let mut declared = std::collections::BTreeSet::new();
    let mut repeated = std::collections::BTreeSet::new();
    let mut start = 0;
    for line in analysis.source.split_inclusive('\n') {
        let end = start + line.len();
        if let Some(label) = super::isolated_type_label(line)
            && !analysis
                .fences
                .iter()
                .any(|fence| start < fence.end && fence.start < end)
            && analysis.source_row_at(start).is_none()
            && !declared.insert(label)
        {
            repeated.insert(label);
        }
        start = end;
    }
    repeated
}

pub(super) fn resolve_assertion_targets(
    candidates: &[MessageCandidate],
    sources: &[&str],
    starts: &[usize],
    context: &DocumentIdentityContext<'_>,
    prose_section: impl Fn(usize, &str) -> Option<Option<usize>>,
) -> (
    std::collections::BTreeMap<AssertionTarget, Vec<(usize, CandidateFact)>>,
    usize,
) {
    let document = context.document;
    let structure = SourceStructure::from_analysis(document, context.analysis)
        .with_original_table_rows(
            context.original,
            context.pre_normalized,
            context.original_analysis,
            context.row_spans,
        );
    let repeated = repeated_original_type_declarations(context.original_analysis);
    if !repeated.is_empty() {
        println!("## [CHUNKED] WITHHELD REPEATED ORIGINAL TYPE DECLARATIONS: {repeated:?}");
    }
    let mut groups = std::collections::BTreeMap::new();
    let mut shared = std::collections::BTreeMap::<_, Vec<_>>::new();
    let mut unresolved = 0;
    for candidate in candidates {
        let Some(window) = source_window_index(&candidate.id) else {
            unresolved += candidate.facts.len();
            continue;
        };
        let Some((source, start)) = sources.get(window).zip(starts.get(window)) else {
            unresolved += candidate.facts.len();
            continue;
        };
        for fact in &candidate.facts {
            let outcome = resolve_fact_type_with_flattened_tables(
                source, *start, document, fact, true, &structure,
            );
            match (outcome, candidate.scope) {
                (Ok(identifier), AssertionScope::Unspecified)
                    if !repeated.contains(identifier.as_str()) =>
                {
                    groups
                        .entry(AssertionTarget::Entity(identifier))
                        .or_insert_with(Vec::new)
                        .push((window, fact.clone()));
                }
                (Err(ResolutionFailure::NoSourceType), scope)
                    if explicit_identity_label(&fact.statement).is_none() =>
                {
                    if let Some((at, quote)) = fact
                        .source_byte_offset
                        .and_then(|offset| start.checked_add(offset))
                        .zip(fact.evidence_quote.as_deref())
                        && !structure.is_message_table_row_at(at)
                        && let Some(heading_line) = prose_section(at, quote)
                    {
                        let target = match scope {
                            AssertionScope::Document => Some(AssertionTarget::DocumentClaim),
                            AssertionScope::Infrastructure => {
                                Some(AssertionTarget::SupportingComponentClaim)
                            }
                            AssertionScope::Unspecified => heading_line
                                .map(|heading_line| AssertionTarget::SectionClaim { heading_line }),
                        };
                        shared
                            .entry((at, quote, fact.statement.as_str()))
                            .or_default()
                            .push((target, window, fact));
                    } else {
                        unresolved += 1;
                    }
                }
                _ => unresolved += 1,
            }
        }
    }
    for occurrences in shared.into_values() {
        // An omitted proposal cannot override a more specific claim from
        // another window. Different explicit claims remain unresolved.
        let explicit = occurrences
            .iter()
            .filter_map(|(target, _, _)| match target {
                Some(
                    AssertionTarget::DocumentClaim | AssertionTarget::SupportingComponentClaim,
                ) => target.as_ref(),
                _ => None,
            });
        let mut targets = explicit.peekable();
        let target = targets.peek().copied().or(occurrences[0].0.as_ref());
        if let Some(target) = target
            && targets.all(|other| other == target)
        {
            groups
                .entry(target.clone())
                .or_insert_with(Vec::new)
                .extend(
                    occurrences
                        .into_iter()
                        .map(|(_, window, fact)| (window, fact.clone())),
                );
        } else {
            unresolved += occurrences.len();
        }
    }
    (groups, unresolved)
}

#[cfg(test)]
fn source_fact_type(source: &str, fact: &CandidateFact) -> Option<String> {
    resolve_fact_type(source, fact).ok()
}

#[cfg(test)]
fn canonical_type_path(label: String) -> String {
    super::encoded_message_path(&label)
}

/// Explain unresolved P4 facts without changing the acceptance policy.
/// Counts are per occurrence, including repeated coverage candidates.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct ResolutionDiagnostics {
    pub invalid_window: usize,
    pub ambiguous_locator: usize,
    pub missing_evidence: usize,
    pub invalid_offset_or_quote: usize,
    pub no_source_type: usize,
    pub conflicting_type: usize,
}

#[cfg(test)]
pub(super) fn resolution_diagnostics(
    candidates: &[MessageCandidate],
    sources: &[&str],
) -> ResolutionDiagnostics {
    let mut result = ResolutionDiagnostics::default();
    for candidate in candidates {
        let source = source_window_index(&candidate.id).and_then(|index| sources.get(index));
        for fact in &candidate.facts {
            let Some(source) = source else {
                result.invalid_window += 1;
                continue;
            };
            match resolve_fact_type(source, fact) {
                Ok(_) => {}
                Err(ResolutionFailure::AmbiguousLocator) => result.ambiguous_locator += 1,
                Err(ResolutionFailure::MissingEvidence) => result.missing_evidence += 1,
                Err(ResolutionFailure::InvalidLocator) => result.invalid_offset_or_quote += 1,
                Err(ResolutionFailure::NoSourceType) => result.no_source_type += 1,
                Err(ResolutionFailure::ConflictingType) => result.conflicting_type += 1,
            }
        }
    }
    result
}

/// Consolidate on a per-fact basis, with original source context. Unknown
/// identities remain in the checkpoint and never enter canonical output.
#[cfg(test)]
pub(super) fn resolved_source_facts(
    candidates: &[MessageCandidate],
    sources: &[&str],
) -> (
    std::collections::BTreeMap<String, Vec<(usize, CandidateFact)>>,
    usize,
) {
    let mut groups = std::collections::BTreeMap::new();
    let mut unresolved = 0;
    for candidate in candidates {
        let Some(window) = source_window_index(&candidate.id) else {
            unresolved += candidate.facts.len();
            continue;
        };
        let Some(source) = sources.get(window) else {
            unresolved += candidate.facts.len();
            continue;
        };
        for fact in &candidate.facts {
            let Some(letter) = source_fact_type(source, fact) else {
                unresolved += 1;
                continue;
            };
            groups
                .entry(canonical_type_path(letter))
                .or_insert_with(Vec::new)
                .push((window, fact.clone()));
        }
    }
    (groups, unresolved)
}

#[cfg(test)]
#[path = "../../tests/workflows/message_identity_test.rs"]
mod tests;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum SourceMappingError {
    Missing,
    Ambiguous,
    ChangedRow,
}

/// Map a validated rendered excerpt to original bytes or one unchanged physical row.
pub(super) fn original_source_span(
    analysis: &simplelexer::tablelexer::DocumentAnalysis<'_>,
    normalized: &simplelexer::tablelexer::NormalizedTableText,
    pre_normalized: &str,
    absolute: usize,
    quote: &str,
) -> Result<(usize, usize, bool), SourceMappingError> {
    let end = absolute
        .checked_add(quote.len())
        .ok_or(SourceMappingError::Missing)?;
    if let Some(begin) = normalized.source_offset(absolute)
        && let Some(finish) = begin.checked_add(quote.len())
        && analysis.source.get(begin..finish) == Some(quote)
        // The lexer maps UTF-8 character boundaries. Exact byte equality
        // above accounts for the continuation bytes within each character.
        && quote
            .char_indices()
            .all(|(i, _)| normalized.source_offset(absolute + i) == Some(begin + i))
    {
        return Ok((begin, finish, true));
    }
    let mut rows = normalized
        .rows
        .iter()
        .filter(|row| row.rendered.start <= absolute && end <= row.rendered.end);
    let row = rows.next().ok_or(SourceMappingError::Missing)?;
    if rows.next().is_some() {
        return Err(SourceMappingError::Ambiguous);
    }
    let span = &row.source;
    if analysis.source.get(span.clone()).is_none()
        || analysis.source.get(span.clone()) != pre_normalized.get(span.clone())
        || !analysis
            .source_row_at(span.start)
            .is_some_and(|(_, row)| row.span.start == span.start && row.span.end == span.end)
    {
        return Err(SourceMappingError::ChangedRow);
    }
    Ok((span.start, span.end, false))
}

fn explicit_identity_label(statement: &str) -> Option<String> {
    super::explicit_type_label(statement).map(str::to_owned)
}
fn section_identity_label(source: &str, line: usize) -> Option<String> {
    super::section_type_for_line(source, line).map(str::to_owned)
}

#[cfg(test)]
#[path = "../../tests/workflows/message_identity_assertion_exchange_test.rs"]
mod assertion_exchange_tests;
