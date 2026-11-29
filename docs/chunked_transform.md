# Chunked extraction — current implementation

[Current status and checkpoint metrics](current_status.md) · [Architecture diagrams](architecture_diagrams.md)

> Experimental workflow. Source quotations and structural diagnostics do **not** establish semantic correctness or completeness.

## Purpose

`aifix -t extract_message_tables -a document.md` extracts candidate protocol assertions from overlapping document windows. Rust manages source attribution, checkpoints, identity projection and JSON publication; an LLM proposes assertions. The workflow does not generate protocol code.

## Source and candidate processing

- The source is processed in document order, with bounded overlapping windows.
- `simplelexer` supplies source-table information before normalization. Table structure is supplementary; documents without tables must remain supported.
- The extraction and coverage passes stage source-attributed assertions in the existing `MessageCandidate` collection. They share the same runtime response contract. Each fact carries a statement and a numbered source segment, with an optional document or infrastructure scope proposal.
- Identity handling is case-sensitive. Repeated explicit original declarations with the same spelling remain unresolved. Unresolved candidates remain available for investigation rather than being assigned to a guessed message.
- Evidence quotations are checked against source text, but an exact quotation alone does not validate the full assertion.
- Source resolution derives typed assertion targets. The protocol projection assigns output destinations. The task description and runtime prompts participate in checkpoint fingerprinting.

For example, an assertion with unresolved scope can be expressed as
`{"facts":[{"statement":"The valve remains closed unless primed.","segment_id":"S6"}]}`.
The parser retrieves the numbered segment bytes. A coverage assertion with
the same statement, segment position, segment text, and scope as a primary
assertion is skipped. Distinct occurrences, alternate scopes, and changed
qualifications remain available.

> Detailed window boundaries, recovery behavior and scoped context design: [Window and context README](window_context/README.md).

## Window sizing and LLM context

The P4 source window target is currently `CHUNK_CHARS = 8_000` Unicode characters, with `CHUNK_OVERLAP_CHARS = 1_000` characters repeated across adjacent windows. Windows are produced in source order; the overlap protects boundary-spanning text, but does not constitute a persistent document-level semantic context.

The CLI option `-k` / `--tokens` (default: 30,000) configures the maximum LLM **output** tokens. P4 extraction, coverage, their retries, and structure inference now use the configured cap rather than a fixed 2,048-token constant. A small classification request remains capped at `min(configured_tokens, 512)`. This output budget is independent of the input window size.

The primary pass supplies numbered source, bounded preceding context, and
table syntax hints. The coverage pass supplies numbered source and up to
4,000 characters of primary assertions with matching locators in that
window. It checks for missing semantics, including additional facts on an
already cited segment. The primary inventory is comparison material.
Coverage omits the unnumbered source prefix because it can lead to claims
for details absent from the cited window. Recovery windows carry literal byte
ranges in their parent window, so repeated text retains its distinct position.
The full-document identity context is used by Rust during resolution.

Changing chunk size or overlap can alter chunk numbering, source-window-relative offsets, and checkpoint compatibility. For before/after quality comparisons, prefer fresh runs rather than assuming old checkpoints remain comparable.

## Internal data and checkpoint responsibilities

The following types live in `src/workflows/chunked_transform.rs`:

| Type | Current role |
| --- | --- |
| `ExtractionCheckpoint` | Serialized extraction, coverage, recovery and typed assertion review state |
| `AssertionGroup` | A typed applicability target and its source facts |
| `SourceFact` | Deduplicated assertion, initial source location and segment quote, additional occurrences, and separate review status and review quote |
| `FactEvidenceOccurrence` | One source occurrence, with chunk index, line range, optional quotation, and optional byte offset **within that source chunk** |
| `FactReview` | `pending`, `supported`, or `unresolved` review state |
| `FactEvidence` | Strict JSON response shape (`evidence_quote`) for a fact-quotation check |
| `EvidenceSegment` | Numbered source segment with text, line index and byte offset relative to its source window |

`ExtractionCheckpoint` contains several distinct responsibilities:

- **Compatibility:** `version`, `source_fingerprint`.
- **Progress:** `next_chunk`, `coverage_next_chunk`, `assertions_resolved`, `fact_audit_cursor`.
- **Accumulated results:** `assertion_groups`, `candidates`, `unresolved_findings`.
- **Interrupted-window recovery:** `recovery_chunk`, `recovery_pending` (parent-relative byte ranges), `recovery_candidates`.

A `SourceFact` stores a primary source location and all other retained physical occurrences. Typed assertion groups are reviewed before the protocol adapter derives filenames. The checkpoint retains original model assertions and review decisions. Incompatible checkpoints require fresh extraction.

Publication review validates exact positioned citations. A message assertion
that exactly matches its entire citation can use a verbatim proof. The model
reviews message paraphrases using the first valid citation and bounded
adjacent context. The returned supporting quotation must occur within that
citation.

Ownerless prose can enter section review when its citation maps exactly into
the original source beneath a heading. An explicit document or
supporting-component proposal can also enter review for original prose at
the root. Heading text, fenced content, tables, witnessed heading references, conflicting
ownership and evidence without an exact map remain staged on this path.
Navigation evidence requires list entries that match multiple distinct headings
in the source. The containing heading text has no special meaning.

For each eligible shared claim, Rust recovers the entire original physical
line within the parent window and limits it to 1,200 characters. The reviewer
classifies the content role and decides whether the proposed applicability is
supported by the excerpt. Rust binds that decision to the one presented
source occurrence. A malformed scope response gets one constrained retry. The accepted excerpt has `origin: "literal_source"`. Its proof is
the complete source text. A conflicting model paraphrase stays in the
checkpoint, along with historical, illustrative, administrative, fragmentary
and unresolved outcomes. Supported section excerpts publish under
`sections/line-<original-heading-line>.json`. A complete physical line can
still depend on neighboring lines, so the role and applicability remain model
judgments. Open questions include joins across source spans and verified
shared-entity applicability.

`review_evidence_quote` records that quotation and
`review_evidence_occurrence` indexes the selected citation.
For a shared excerpt, `scope_review.original_span` stores the half-open byte
range and one-based line in the original input. Resume validates the span
against the exact source again.
`evidence_quote` and `source_byte_offset` retain the primary staging
location. A quotation match establishes source presence. Semantic
interpretation remains subject to review. A blank completion triggers a
single review retry. A second blank leaves the fact unresolved.
Transport errors and malformed provider envelopes remain terminal.

### Context lifetime and reset boundaries (design requirement; not implemented)

Context must be **scoped**, not an ever-growing history. Distinguish document/section context from the currently active message-definition context. Retain relevant source-grounded section information across windows, but expire message-specific context when source structure establishes that the definition has ended or a new independent definition has begun. Chunk boundaries alone must never reset message context; a message boundary may also occur inside one chunk.

Derive context transitions deterministically from document order, structural boundaries and source positions (including simplelexer information where available). An LLM-suggested boundary is a hypothesis, not sufficient evidence for irrevocably discarding context. When boundaries are ambiguous, preserve the uncertainty rather than silently treating the next window as a continuation or a new message. The 1,000-character raw-source overlap remains separate from semantic context lifetime.

Tests should cover a message spanning windows, two messages in one window, a clear message termination, ambiguous boundaries, and tableless documents. Avoid adding a separate HTML parser or source reconstruction in aiagents.


## Checkpoints and resume

The workflow uses checkpoint schema 25. Checkpoint discovery retains the
`.v10.checkpoint.json` filename suffix. Use a separate fresh workspace when
the schema or workflow fingerprint differs.

Use `AIFIX_ANALYSIS_ONLY=1` for fresh typed analysis without publication. The
checkpoint retains staged evidence, reviewed groups and unresolved outcomes.
An extraction with no eligible target can still produce a completed analysis.
A compatible normal run uses the saved mandatory review state when it
publishes. Configured diagnostic stages still follow their own flags.

A completed checkpoint can be inspected without rerunning the model:

```sh
AIFIX_IDENTITY_REPLAY=1 aifix -t extract_message_tables -a document.md
```

Replay writes diagnostic reports and preserves the checkpoint and any
published output. Model-backed diagnostics require explicit opt-in during replay. Replay counts derived scope targets before the publication review.
An invalid assertion entry is logged and valid siblings are retained from a
complete response. Truncated responses trigger recovery with smaller source
ranges.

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
| `coverage-audit.json.assertion-verification.json` | Optional assertion judgments and their quote alignment with the original citation (schema 5) |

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
