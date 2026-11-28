# Chunked extraction — current implementation

[Current status and checkpoint metrics](current_status.md) · [Architecture diagrams](architecture_diagrams.md)

> Experimental workflow. Source quotations and structural diagnostics do **not** establish semantic correctness or completeness.

## Purpose

`aifix -t extract_message_tables -a document.md` extracts candidate protocol assertions from overlapping document windows. Rust manages source attribution, checkpoints, identity projection and JSON publication; an LLM proposes assertions. The workflow does not generate protocol code.

## Source and candidate processing

- The source is processed in document order, with bounded overlapping windows.
- `simplelexer` supplies source-table information before normalization. Table structure is supplementary; documents without tables must remain supported.
- P4 stages `MessageCandidate` entries and source-attributed facts before resolving identities. An extracted filename, example or nearby mention is not proof of a message type.
- Identity handling is case-sensitive. Unresolved candidates remain available for investigation rather than being assigned to a guessed message.
- Evidence quotations are checked against source text, but an exact quotation alone does not validate the full assertion.
- Coverage and fact review are separate from extraction. The runtime prompt constants in `src/workflows/chunked_transform.rs` define the extraction/coverage exchange format. The task description in `task_descriptions/tasks/extract_message_tables.md` still contains older Markdown-output and `source_anchor` wording; do **not** treat those portions as the active wire format. Changing that task description can change the extraction fingerprint and invalidate existing checkpoints.

> Detailed window boundaries, recovery behavior and scoped context design: [Window and context README](window_context/README.md).

## Window sizing and LLM context

The P4 source window target is currently `CHUNK_CHARS = 8_000` Unicode characters, with `CHUNK_OVERLAP_CHARS = 1_000` characters repeated across adjacent windows. Windows are produced in source order; the overlap protects boundary-spanning text, but does not constitute a persistent document-level semantic context.

The CLI option `-k` / `--tokens` (default: 30,000) configures the maximum LLM **output** tokens. P4 extraction, coverage, their retries, and structure inference now use the configured cap rather than a fixed 2,048-token constant. A small classification request remains capped at `min(configured_tokens, 512)`. This output budget is independent of the input window size.

The first extraction pass supplies source-window text, a bounded preceding-source tail and a deterministic source-tree summary of headings and explicit declarations. This summary describes the position before the window, **not** a comprehensive document-state model or a reliable identity for every segment inside the window. The later coverage pass additionally supplies an inventory of known message paths. The full-document identity context is used for deterministic identity processing, but is not automatically serialized into every extraction prompt. A complete boundary-aware context model remains a **proposed refactor**, not current behavior. Ambiguous recovery-window locations now suppress preceding context instead of guessing a first occurrence. Table metadata is capped and explicitly marks truncation. Keep source-derived context distinct from unverified LLM hypotheses.

Changing chunk size or overlap can alter chunk numbering, source-window-relative offsets, and checkpoint compatibility. For before/after quality comparisons, prefer fresh runs rather than assuming old checkpoints remain comparable.

## Internal data and checkpoint responsibilities

The following types live in `src/workflows/chunked_transform.rs`:

| Type | Current role |
| --- | --- |
| `ExtractionCheckpoint` | Serialized progress and intermediate results for extraction, coverage, recovery, audit, and identity projection |
| `SourceFact` | Deduplicated assertion plus an initial source location, optional quotation, additional occurrences, and review status |
| `FactEvidenceOccurrence` | One source occurrence, with chunk index, line range, optional quotation, and optional byte offset **within that source chunk** |
| `FactReview` | `pending`, `supported`, or `unresolved` review state |
| `FactEvidence` | Strict JSON response shape (`evidence_quote`) for a fact-quotation check |
| `ExtractedFact`, `ExtractedFile`, `ExtractedWindow` | `#[cfg(test)]` legacy/test-only extraction JSON shapes, including `source_anchor`; not the active segmented extraction contract |
| `ExtractedRecords` | Intermediate `Vec<(path, Vec<(statement, optional_quote)>)>` representation |
| `EvidenceSegment` | Numbered source segment with text, line index and byte offset relative to its source window |

`ExtractionCheckpoint` contains several distinct responsibilities:

- **Identity and compatibility:** `version`, `source_fingerprint`, `fact_audit_version`, `identity_projection_version`.
- **Progress:** `next_chunk`, `coverage_next_chunk`, `audit`, `fact_audit_cursor`.
- **Accumulated results:** `files`, `facts`, `source_windows`, `candidates`, `unresolved_findings`.
- **Interrupted-window recovery:** `recovery_chunk`, `recovery_pending`, `recovery_records`, `recovery_candidates`.

`migrate_identity_projection_version()` recognizes a legacy checkpoint encoding: when the projection version is zero and the fact-audit version equals 7, it records projection version 1. This is compatibility logic, not an extra LLM pass.

A `SourceFact` stores its primary source location directly **and** a list of `evidence_occurrences`. This is a candidate for consolidation, but the migration must preserve every distinct occurrence and all review/provenance information. `files` contains rendered per-path content while `facts` contains structured facts; whether the rendered copy can be derived safely on resume requires call-site and checkpoint analysis. Similarly, `ExtractedRecords` and candidate buffers may represent different pipeline stages rather than redundant information.

`verified_fact_quote()` parses the strict `FactEvidence` JSON and checks the quotation against the attributed source using `resolve_source_quote()`. Finding the quotation establishes source presence, **not** semantic validity of the statement. `FactReview::Supported` must not be presented as independent semantic verification.

### Refactoring questions (not implemented)

1. Trace the actual transformations `EvidenceSegment → LLM response → ExtractedRecords / MessageCandidate → SourceFact → files`; identify where information is copied, lost, or reconstructed.
2. Prefer one explicit collection of source occurrences per fact, if compatible with persisted checkpoints and existing consumers.
3. Prefer absolute, source-grounded positions over chunk-relative coordinates where possible; keep original-source and normalized-source coordinate systems distinct.
4. Review whether rendered `files` and intermediate recovery buffers must be persisted alongside structured facts.
5. Move legacy `#[cfg(test)]` response models to test-owned code if no production dependency requires them, maintaining tests → src and never src → tests.
6. Introduce deterministic per-window context only after defining its source, boundaries, and behavior for tableless documents; retain the 1,000-character overlap unless tests justify changing it.

### Context lifetime and reset boundaries (design requirement; not implemented)

Context must be **scoped**, not an ever-growing history. Distinguish document/section context from the currently active message-definition context. Retain relevant source-grounded section information across windows, but expire message-specific context when source structure establishes that the definition has ended or a new independent definition has begun. Chunk boundaries alone must never reset message context; a message boundary may also occur inside one chunk.

Derive context transitions deterministically from document order, structural boundaries and source positions (including simplelexer information where available). An LLM-suggested boundary is a hypothesis, not sufficient evidence for irrevocably discarding context. When boundaries are ambiguous, preserve the uncertainty rather than silently treating the next window as a continuation or a new message. The 1,000-character raw-source overlap remains separate from semantic context lifetime.

Tests should cover a message spanning windows, two messages in one window, a clear message termination, ambiguous boundaries, and tableless documents. Avoid adding a separate HTML parser or source reconstruction in aiagents.


## Checkpoints and resume

The current code uses `CHECKPOINT_VERSION = 17` in `src/workflows/chunked_transform.rs`. The checkpoint filename is managed separately by `checkpoint_path()` and currently ends in `.v10.checkpoint.json`. This is **not** the schema version; the stored version is 17.

A completed checkpoint can be inspected without rerunning the model:

```sh
AIFIX_IDENTITY_REPLAY=1 aifix -t extract_message_tables -a document.md
```

Replay writes diagnostic reports and preserves the checkpoint and any published output. Model-backed stages require explicit opt-in during replay. A normal run rejects an existing output directory before resuming extraction. Conflicting source locator fields and malformed sibling entries are rejected during parsing. Matching legacy `source_anchor` and `segment_id` values preserve the same source evidence in both records and deferred candidates.

## Provenance and structure diagnostics

The current workflow reports:

- `SOURCE FACT INVENTORY`: candidate fact occurrences and distinct statement/evidence pairs.
- `IDENTITY CLASSIFICATION`: explicitly typed and unresolved candidates.
- `STATEMENT LOCATORS`: exact source-string positions, missing locations and mismatches.
- `STATEMENT STRUCTURE`: deterministic comparison between exact statement positions and evidence anchors, distinguishing same/different table rows, section-only matches and unknown cases.
- `P4 UNRESOLVED DIAGNOSTICS`, structural triage and parameter inventory.

These counters describe *source locations and classification behavior*, not semantic correctness. In particular, `different_segment` in the locator inventory means different byte offsets; it does not prove different table rows or different messages. A shared section does not establish shared message identity. Diagnostic parameter assertions are not automatically published as typed parameters.

Delimiter continuations compare unmerged cells in the same logical grid column
of adjacent body rows. The graph records normalized byte spans, physical cell
indices and original byte spans where the original bytes can be mapped
exactly. These edges remain advisory and independent of model votes.

## Global evidence coverage and semantic review

The read-only global evidence audit combines source-line coverage across overlapping windows, rather than counting the same normalized source line repeatedly. It distinguishes lines with and without exact source-quote evidence, records skipped lines, and keeps a bounded uncovered-line inventory. These counts measure **textual evidence presence**, not whether every implementable requirement has been extracted.

`semantic_review_plan()` builds a prioritized queue from uncovered lines, using source-tree section/block information and simple lexical hints. It suppresses obvious navigation, headings and table metadata; it keeps table rows atomic and may join adjacent prose within source-block boundaries. Short protocol assignments such as `replyTo=getExtAntStatus` are eligible even without explanatory prose. Captions such as `Table A-5. Transceiver` are not treated as requirements solely because they contain technical terms. The heuristic can still omit real requirements or select administrative text. Queue size is **not** a coverage or correctness score.

Optional semantic verification is controlled by `AIFIX_SEMANTIC_VERIFY`; `AIFIX_SEMANTIC_VERIFY_LIMIT` defaults to 12 and is capped at 200. It asks an LLM to review selected source lines against candidate statements. Results are diagnostic judgments, not automatically accepted facts. **A replay with this option enabled can make LLM calls**, even though replay skips the completed extraction passes.

The audit files use the base name `coverage-audit.json`:

| Artifact | Interpretation |
| --- | --- |
| `coverage-audit.json` | Source/fact and parameter coverage |
| `coverage-audit.json.missing-locators.json` | Statement location diagnostics |
| `coverage-audit.json.evidence-coverage.json` | Deduplicated source-line evidence coverage |
| `coverage-audit.json.semantic-review.json` | Pending, heuristic review queue |
| `coverage-audit.json.semantic-verification.json` | Optional LLM review judgments |

## Parameter rows, structure proposals and remaining uncertainty

The runtime reports source-backed parameter assertions separately from message identity. `simplelexer` supplies normalized table rows and cell boundaries; `aiagents` uses them as supplementary evidence, not as a reason to reconstruct HTML tables. Multi-row continuation and heading relationships can be proposed by an LLM, with exact source-row membership tracked separately from the proposed relation. Majority agreement does **not** prove semantic correctness or establish ownership.

A source-tree shadow model records sections, blocks, tables and transitions. The diagnostics distinguish exact lexical anchors, proposed relations, structural headings, and reserved boundaries. Even when all unresolved occurrences have a structural disposition, message ownership and field semantics may remain unknown.

The recent the reference protocol replay retained 25 candidates and 238 source-attributed facts, with 78 distinct source-backed parameter assertions. These are **one checkpoint's diagnostic figures**, not general benchmarks; earlier measurements in this document's history used different checkpoints and must not be compared as equivalent runs.

For each enum member with a unique rendered counterpart,
`normalized_quote_coverage` counts quote occurrences that overlap its row
before original-source mapping and how many of those occurrences have no
original mapping. The member's original-span counters and assertion contexts
remain separate. Position alone establishes evidence coverage.

Classified parameter rows use explicit, unmerged grid columns and original
row byte spans. Their `identifier_evidence` marks the claimed column role
as a hypothesis, while the parameter text is the literal cell content.
The text may still represent a declaration expression or other cell content.

## JSON output and verification boundary

The workflow publishes JSON specifications in an `<input-stem>_messages-json` directory, or an `-unverified` diagnostic destination where appropriate. The JSON output uses schema version 1 and includes `facts.json`, `manifest.json`, and per-topic JSON files such as `general.json`, `infrastructure.json` and `messages/<slug>.json`.

Publication is staged and does not silently overwrite an existing output directory. A matching existing output may be recognized on resume. Published facts retain review and source attribution metadata; window-level attribution must not be mistaken for an exact statement span.

`supported` means that source quotation checks succeeded, **not** that the assertion is semantically valid. Treat output as unverified until independently checked against the protocol source.

## Implementation and related documentation

- [Implementation](../src/workflows/chunked_transform.rs)
- [Identity and source-locator implementation](../src/workflows/message_identity.rs)
- [Evidence coverage and semantic review](../src/workflows/coverage_audit.rs)
- [Task contract](../task_descriptions/tasks/extract_message_tables.md)
- [Task overview](tasks/extract_message_tables/README.md)
- [Architecture diagrams](architecture_diagrams.md)
- [Historical project notes](project_status_history.md)
- [Historical P4 review](reviews/p4_identity_checkpoint_audit.md)

Historical checkpoint schemas, Markdown-output stages and older the reference protocol measurements are deliberately omitted from this current-behavior reference.

## Diagnostic protocol model — implemented boundaries (2026-11-12)

`coverage-audit.json.protocol-model.json` is an **unverified diagnostic projection**. Its current collections include:

| Field | Meaning | Not guaranteed |
| --- | --- | --- |
| `messages` | Candidate messages and lexical/source evidence | Canonical identity or owner |
| `table_evidence` | Observed normalized table structure | Correct interpretation of damaged source tables |
| `semantic_units` | Source-anchored voted row continuations | Verified semantic field boundaries |
| `hypothetical_semantic_units` | Relation-backed continuations without a lexical entry anchor | Verified parameter definitions |
| `reconstructed_table_entries` | First/second column fragments in source row order | Repaired column layout |
| `assembled_parameters` | Explicit lexical declaration syntax with supported type/range/unit hints | Full field schema, optionality, conditions or message ownership |
| `unassembled_semantic_rows` | Uninterpreted source rows with reasons | Absence of a real field in the document |

The earlier `table_repair_hypotheses` output was **removed**: its bare-column pattern was tailored to a particular damaged table shape. Consumers must not depend on that experimental field. No equivalent automatic repair or schema promotion replaces it.

### Interpreting locator diagnostics

The latest supplied checkpoint has 238 facts, 124 exact statement locators and 114 missing exact statement locators. A missing **verbatim statement** may still have an exact source quotation. Each entry in `coverage-audit.json.missing-locators.json` has a statement-level `reason` and a separate `quote_evidence` status. The report distinguishes absent quotes, quotes at the recorded offset and unique or repeated matches at unconfirmed offsets, including overlapping matches. `statement_matches_quote_ignoring_whitespace` compares whole strings when the recorded quote matches exactly. Paraphrase and semantic support still require independent review.

The checkpoint was **resumed**, not freshly re-extracted with the latest branch. LLM-voted relations (3/3 valid attempts in that replay) are structural proposals, not independent verification. For a dated, denominator-aware snapshot, see [current status](current_status.md).
