# Chunked extraction — current implementation

See [source-file architecture and dependency diagrams](message_extraction_files.md) for the current physical module layout.

[Current status and checkpoint metrics](current_status.md) · [Architecture diagrams](architecture_diagrams.md)

> Experimental workflow. Source quotations and structural diagnostics do **not** establish semantic correctness or completeness.

## Purpose

`aifix -t extract_message_tables -a document.md` extracts source-attributed assertions from overlapping document windows. Rust manages source attribution, checkpoints, identity projection and JSON publication; an LLM proposes assertions. The workflow does not generate protocol code.

## Source and candidate processing

- The source is processed in document order, with bounded overlapping windows.
- `simplelexer` supplies source-table information before normalization. Table structure is supplementary; documents without tables must remain supported.
- Extraction and coverage stage the assertion, numbered citation, and optional declaration, owner, reference and shared scope proposals.
- Original name offsets identify physical declaration occurrences. Case-sensitive names and alias spans are retained as properties. Independent occurrences with matching names stay separate unless explicit source evidence passes equivalence review.
- Reconciled targets can refer to one entity, several entities, the document, a section or a supporting component. Unclear associations and conflicting proposals remain staged.
- Rust validates source positions and review quotations. The workflow assigns publication paths after applicability and evidence review. The task description and runtime prompts participate in checkpoint fingerprinting.

The numbered exchange can bind a rule to an explicit declaration.

```json
{
  "facts": [
    {
      "statement": "Reservat-夜 is the western gallery's temporary exhibition.",
      "segment_id": "S2",
      "declaration": {"name": "Reservat-夜", "category": "exhibition"}
    },
    {
      "statement": "The exhibition opens only while a guide is present.",
      "segment_id": "S3",
      "scope": "entity",
      "owners": [{"segment_id": "S2", "name": "Reservat-夜"}]
    }
  ]
}
```

The runtime resolves each locator against the supplied numbered source. An
assertion can omit scope and owners. Optional aliases need exact names in the
declaration segment. An assertion can stage `owner_mentions` with exact names or aliases in its
citation when it lacks a local declaration locator. After both extraction
passes, an otherwise unbound entity-scope assertion can also supply a uniquely
positioned exact indexed mention in its cited segment. The case-sensitive
index retrieves matching declarations from staged prose and classified
tables, including homonyms and later declarations. A spelling that points
to distinct identities stays unresolved with all its declaration candidates.
The applicability review receives the original operative excerpt and up to
12 declaration occurrences including reviewed equivalence group members,
subject to a combined 24,000-byte request limit. It must return one eligible
declaration per mention and an exact quotation covering the positioned
mentions. The existing target reconciler and entity fact review still govern
publication. Empty, conflicting and oversized candidate sets stay unresolved.

A reference requires an exact mention in the assertion citation and can omit
its local target locator. Retrieval records matching declarations in the
registry report. Relationship interpretation stays open for those references.
Explicit local equivalence still requires review of source evidence for
sameness. The model can propose it with `same_entity` as the relation or by
setting `same_entity` to true with a declaration locator.

Staging keeps original optional fields separately from parsed locators and
validated proposals. Optional fields are retained as individual JSON values
encoded in strings, including malformed objects and arrays. The checkpoint
records locator failures by field, including segment lookup, missing spelling
and ambiguous spelling. Invalid mandatory evidence, unrecognized entry keys and
malformed required fields go to the checkpoint rejection inventory and
cannot enter recovery. Each rejection has a request window, response index,
available segment ID and machine-readable reason.
Coverage retains competing proposals and drops only exact repeats.

A single original owner or declaration name can seed retrieval after local
binding fails. An exact, case-sensitive occurrence must agree with the
claim and its source. In a table the recovered name must occupy a whole
original cell. A rendered segment without its identifier can use a
registered declaration in the same original physical row or in a cell
whose explicit rowspan covers that row. Cross-row review requires separate
exact owner and operative quotations. The grid establishes coverage and
the reviewer evaluates applicability.

An unindexed descriptive label can leave the unchanged source-only search
path open when no positioned proposal or competing registered identity is
available. Inferring an owner from source alone after invalid metadata
requires an entity-scoped proposal and a uniquely positioned name in a
verbatim prose claim or a complete table cell. The registry supplies
candidates without inventing declaration occurrences. A failed entity
proposal cannot override conflicting scope or equivalence evidence.
A literal document or component claim with unusable owner metadata may
proceed to the existing shared-scope review when its single unbound label
has no exact support in the operative segment or the registry and there
are no competing alias or equivalence hypotheses.

The registry export distinguishes failed retrieval, candidate ambiguity,
review eligibility, withheld decisions, invalid review proofs and accepted
applicability. It retains candidate IDs even for ineligible requests.

> Detailed window boundaries, recovery behavior and scoped context design: [Window and context README](window_context/README.md).

## Logical table evidence

The original Simplelexer table grid supplies physical rows, column positions
and span declarations. The logical-table view groups body rows when an
explicit HTML rowspan establishes a group with an unambiguous boundary.
Identical span intervals agree on the boundary. Staggered or nested spans,
rowspans crossing headers or table boundaries, and sparse span regions
remain separate. Blank cells do not join adjacent rows. Repeated Markdown
header text in a body row is retained with a candidate label.

Each row and cell retains its original byte range and exact source
quotation. Cell placement records both the physical and grid columns and
each rowspan or colspan. A covered slot refers to the extent of its origin
cell. Empty cells retain their original zero-length content range where the
lexer supplies one. No joined text is generated for a qualifier split
across cells or rows. Consumers can inspect those fragments in row and
column context.

The existing logical-row audit now emits schema 2 with `tables`, also
available as `source_entities.logical_tables` in protocol diagnostics schema 2.
Original table-role classification and literal projections continue to use
their physical source mappings. Logical groups do not drive assertion
ownership or publication. Semantic continuation, multi-table reconstruction
and review of assertions needing multiple disconnected quotations remain open.

## Window sizing and LLM context

The P4 source window target is currently `CHUNK_CHARS = 8_000` Unicode characters, with `CHUNK_OVERLAP_CHARS = 1_000` characters repeated across adjacent windows. Windows are produced in source order; the overlap protects boundary-spanning text, but does not constitute a persistent document-level semantic context.

The CLI option `-k` / `--tokens` (default: 30,000) configures the maximum LLM **output** tokens. P4 extraction, coverage, their retries, and structure inference now use the configured cap rather than a fixed 2,048-token constant. A small classification request remains capped at `min(configured_tokens, 512)`. This output budget is independent of the input window size.

The primary pass supplies numbered source, bounded preceding context, and
table syntax hints. The numbered view shows original cell text when a segment
maps to one complete unchanged physical HTML row. Segment IDs and stored
offsets still use the rendered source for position tracking.
The coverage pass supplies numbered source and up to
4,000 characters of primary assertions with matching locators in that
window. It checks for missing semantics, including additional facts on an
already cited segment. The primary inventory is comparison material.
Coverage omits the unnumbered source prefix because it can lead to claims
for details absent from the cited window. Recovery windows carry literal byte
ranges in their parent window, so repeated text retains its distinct position.
The full-document identity context is used by Rust during resolution.

Changing chunk size or overlap can alter chunk numbering, source-window-relative offsets, and checkpoint compatibility. For before/after quality comparisons, prefer fresh runs rather than assuming old checkpoints remain comparable.

## Internal data and checkpoint responsibilities

The following types live in `src/workflows/chunked_transform/mod.rs`:

| Type | Current role |
| --- | --- |
| `ExtractionCheckpoint` | Serialized extraction, coverage, recovery and typed assertion review state |
| `AssertionGroup` | A typed applicability target and its source facts |
| `SourceFact` | Deduplicated assertion, initial source location and segment quote, additional occurrences, and separate review status and review quote |
| `FactEvidenceOccurrence` | One source occurrence, with chunk index, line range, optional quotation, and optional byte offset **within that source chunk** |
| `FactReview` | `pending`, `supported`, or `unresolved` review state |
| `FactReviewResponse` | Source role, applicability decision, factual verdict, qualifications, and optional additional evidence |
| `EvidenceSegment` | Numbered source segment with text, line index and byte offset relative to its source window |

`ExtractionCheckpoint` contains several distinct responsibilities:

- **Compatibility:** `version`, `source_fingerprint`.
- **Progress:** `next_chunk`, `coverage_next_chunk`, `assertions_resolved`, `fact_audit_cursor`.
- **Accumulated results:** `assertion_groups`, `candidates`, `unresolved_findings`.
- **Interrupted-window recovery:** `recovery_chunk`, `recovery_pending` (parent-relative byte ranges), `recovery_candidates`.

A `SourceFact` stores a primary source location and all other retained physical occurrences. Typed assertion groups are reviewed before filenames are assigned. The checkpoint retains original model assertions and review decisions. Incompatible checkpoints require fresh extraction.

One assertion review contract covers entity and shared claims. The
review receives the original heading, the extraction locator and
numbered original fragments, including any logical row or declaration
fragments required for the interpretation. The positioned primary
fragment is already bound. Additional proof is checked against exact original source bytes.
Source authority, factual verdict, applicability and qualification
completeness independently constrain technical publication. Distinct
source occurrences receive independent reviews.

Multiple category proposals at the same exact name span remain visible as
alternatives. The reference target still resolves to that physical
occurrence. Competing owners and incompatible alias evidence withhold
applicability.

Explicit equivalence has a separate review using the original statement
that establishes identity and both original declaration records. The
registry joins reviewed occurrences under the earliest declaration ID.
A conflicting review across the same connected group withholds its
identities. A distant equivalence requires an independently cited target
spelling and a supporting quotation that covers both positioned mentions.

Unbound entity-scoped assertions can use a single exact name from their
original citation when there is no staged declaration or positioned owner to
supersede. The exact name must occur in the staged claim. To recover invalid
metadata without an explicit owner mention, the name must occupy a complete
original table cell or the complete staged claim must be verbatim original
prose. Malformed metadata stays in staging. An inline qualifier that
matches a heading in only one candidate's original declaration path can make
a homonym eligible for review. Review must cite the qualifier and operative
claim. Scope resolution still reconciles overlapping proposals, and entity
assertion review still checks the entire claim before publication.

Positioned ordinary references enter a separate review after applicability.
Retrieval uses case-sensitive declaration and alias names, or an optional
distinct `target_name` in the staged reference. If an ordinary reference's
requested target segment fails to bind, a grounded mention still enters
retrieval with the unusable locator retained. Repeated proposals for the
same original mention share a review. Rust requires identifiable endpoints
and bounds both declaration context and offered fragments. The model
interprets meaning, direction and qualifications. Rust checks the selected
IDs, exact UTF-8 byte ranges and each evidence role before saving a decision.
A staged reference can supply `target_name` separately from the positioned
mention `name`. The registry retrieves case-sensitive declarations and
aliases for the proposed spelling. A malformed ordinary target locator can
leave its original segment identifier and exact source mention available
for retrieval. Explicit logical rowspan groups can supply additional original cell
fragments. The relationship report retains each declaration, operative
excerpt, condition, exception and qualification independently.
Equivalence review governs identity merging. Assertion review governs
publication.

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
judgments. Joins across separated operative spans remain open.

`review_evidence_quote` records that quotation and
`review_evidence_occurrence` indexes the selected citation.
`scope_review.original_span` stores the half-open byte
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


## Semantic verification

Fact review can cite the original operative segment, declaration excerpts,
the enclosing heading, aligned header cells, cells connected by explicit
rowspans, and original proof from a supported relationship at the same
occurrence. Each review fragment has its own byte range and quotation.
Physical and logical table evidence retain their separate provenance.

Fact assessments distinguish fully supported, partially supported,
unsupported, contradicted, ambiguous and insufficient evidence. An exact
quotation is required for each explicit qualification. Conditions,
preconditions, exceptions, negation, modality, applicability, time and
dependencies carry natural-language interpretations. The same format
represents units and numeric bounds when they restrict the claim. An unresolved
interpretation withholds full support. Entity scope and source-role review
remain publication gates. Relationship review uses the same qualification
and fragment binding and has an additional conflicting outcome.

## Checkpoints and resume

The workflow uses checkpoint schema 34. It stores original proposals,
typed applicability decisions and semantic assessments alongside independent
equivalence and relationship reviews. Replay rebuilds the applicability and
relationship worklists and checks original semantic evidence before reusing
it. The entity-registry diagnostic export uses schema 4. The publication
manifest uses schema 3 and per-target specifications use schema 2. Checkpoint discovery retains the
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
published output. Model-backed diagnostics require explicit opt-in during replay. Replay reports derived targets and any saved review outcomes.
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
| `coverage-audit.json.entity-registry.json` | Original declaration spans, identities, references and unresolved associations |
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

The workflow publishes JSON specifications in an `<input-stem>_messages-json` directory, or an `-unverified` diagnostic destination where appropriate. Manifest schema 2 lists `facts.json`, the `entities.json` declaration and identity projection, and per-target files such as `general.json`, `sections/line-12.json` and `entities/84.json`. A joint target uses sorted numeric entity IDs separated by hyphens and, for long lists, directory boundaries.

Publication is staged and does not silently overwrite an existing output directory. A matching existing output may be recognized on resume. Published facts retain review and source attribution metadata; window-level attribution must not be mistaken for an exact statement span.

`supported` records a model applicability judgment with a source-validated quotation. Independent human validation is still required for a verified specification.

## Implementation and related documentation

- [Implementation](../src/workflows/chunked_transform/mod.rs)
- [Assertion staging](../src/workflows/chunked_transform/assertion_staging.rs)
- [Entity registry](../src/workflows/chunked_transform/entity_registry.rs)
- [Scope resolution](../src/workflows/chunked_transform/scope_resolution.rs)
- [Protocol compatibility diagnostics](../src/workflows/chunked_transform/message_identity.rs)
- [Evidence coverage and semantic review](../src/workflows/chunked_transform/coverage_audit.rs)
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
