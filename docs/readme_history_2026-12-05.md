> Historical snapshot of the root README before consolidation. Operational details and milestones may be superseded; see the [current README](../README.md) and [documentation map](README.md).

# aiagents

> **Experimental Rust project under active development.** The runtime is usable for local experiments, but generated changes and extracted specifications require independent validation.

A local-first agent runtime for AI-assisted software engineering. Rust orchestrates controlled tools and deterministic build/test checks; LLMs handle constrained interpretation and proposed edits. This is **not a security sandbox**.

## Design philosophy and target architecture

AIAGENTS is intended to evolve from a central agent runtime into a library
for specialized, independently executable workflows. The goal is not to
replace classical software engineering with LLM inference, but to combine
both approaches where each is most appropriate.

### Deterministic first

The ability of an LLM to perform a task does not justify using it for that
task. A compiler is a useful analogy: even if a model could translate source
code into machine code, a conventional compiler remains the appropriate tool
for a formally defined transformation.

- Prefer deterministic algorithms whenever the problem admits a reliable formal solution.
- Use LLMs for interpretation, ambiguity, discovery and genuinely open-ended decisions.
- Use the smallest model sufficient for the task; larger models remain valuable for difficult reasoning.
- Preserve extracted knowledge in explicit, versioned semantic structures instead of repeatedly inferring it.
- Represent uncertainty, missing information and conflicting evidence explicitly.
- Validate model proposals independently wherever possible; source anchoring alone does not establish semantic truth.
- Measure correctness, inference cost, resource consumption and knowledge reuse together.

Model size alone is neither a guarantee nor a measure of trustworthiness.
Trust should come from inspectable evidence, explicit contracts and independent
verification. Lower inference and hardware requirements are design goals,
not yet established system-wide performance guarantees.

### Workflow-centric target architecture

Each specialized workflow should own its domain model, public interface,
execution policy and tests, and expose an independent binary. AIAGENTS
should supply reusable library mechanisms rather than know every workflow.
Shared contracts should be versioned and independent of their producers and
consumers. Rust APIs and specialized CLIs are the initial target; MCP or
service interfaces can be added where useful without requiring distributed
execution.

```mermaid
flowchart TD
    P[Protocol workflow] --> C[Shared semantic contracts]
    R[Register workflow] --> C
    B[BLT workflow] --> C
    P --> L[AIAGENTS library]
    R --> L
    B --> L
    L --> I[LLM access, execution, evidence, persistence and verification]
```

Technical specification processing resembles a semantic compiler: structural
analysis, knowledge extraction, semantic resolution, typed intermediate
representations and code generation. Unlike programming languages, natural
language has no fully defined formal semantics. Model-assisted interpretation
is therefore necessary in some stages, while sufficiently formalized facts
should increasingly enable deterministic downstream processing.

### Development direction

1. Complete automatic implementation-ready message semantics and independently
   verified Rust generation for OpenAMIP and OpenBMIP.
2. Refactor toward independent workflows and reusable library components,
   preserving established behavior and regression coverage.
3. Validate transferability with ADC register descriptions and typed register
   access generation, initially without a complete device driver.
4. Apply reusable semantic mechanisms to BLT (build, lint, test and repair).
5. Explore a general coding agent composed of proven specialized workflows.

Protocol- and device-specific evaluation artifacts must remain separate from
the generic framework. These are architectural goals, not claims that the
redesign or later workflows are already implemented. Exact library boundaries
and interfaces will be determined from actual dependencies during the redesign.

## Start here

- [Documentation map](../docs/README.md) — guides, diagrams, task prompts and historical reports
- [Quickstart](../QUICKSTART.md) — installation and first run
- [Configuration](../docs/README_CONFIG.md) — settings and file-access rules
- [Tasks](../docs/tasks/README.md) — one README per task, including maturity and scope
- [Architecture diagrams](../docs/architecture_diagrams.md) — workflow diagrams separated by topic
- [Runtime repair / BLT](../docs/blt_execute.md) — build, lint, test and repair
- [Chunked extraction](../docs/chunked_transform.md) — protocol facts, provenance and limitations
- [Semantic IR](../docs/semantic_ir.md) — versioned graph, source evidence and verification status
- [AIAGENTS4 post-merge review](../docs/reviews/aiagents4_post_merge.md) — merged prototype, known semantic defects and next steps
- [Message implementation readiness](../docs/reviews/implementation_ready_message_model.md) — OpenAMIP and OpenBMIP Rust experiments
- [Extraction quality criteria](../docs/extraction-quality-audit.md) — protocol-neutral acceptance tests and failure modes
- [Runtime tests](../runtests/README.md) — fixtures and local results
- [TODO](../TODO.md) — pending work
- [Current status and metrics](../docs/current_status.md) — dated checkpoint numbers, readiness and pipeline graphs
- [Detailed status and historical results](../docs/project_status_history.md) — experimental metrics and design history

## Example

```sh
aifix -l rust -t fix_code -m "Keep the constructor private and update the tests." -f "$(pwd)"
```

Use `-m` for additional literal task instructions; place it before `-a/--args`, which consumes remaining arguments.

## Task catalog

| Task | Purpose |
| --- | --- |
| [`analyze`](../docs/tasks/analyze/README.md) | Analysis |
| [`build`](../docs/tasks/build/README.md) | Build |
| [`extract_message_tables`](../docs/tasks/extract_message_tables/README.md) | Source-grounded document assertions and entities |
| [`fix_code`](../docs/tasks/fix_code/README.md) | Code repair |
| [`gen_code`](../docs/tasks/gen_code/README.md) | Code generation |
| [`release_doc`](../docs/tasks/release_doc/README.md) | Release notes, technical review and optional validation/revision |
| [`review_code`](../docs/tasks/review_code/README.md) | Code review |
| [`review_doc`](../docs/tasks/review_doc/README.md) | Document review |
| [`setup_build`](../docs/tasks/setup_build/README.md) | Build setup |
| [`transpile_code`](../docs/tasks/transpile_code/README.md) | Project translation |
| [`write_block_doc`](../docs/tasks/write_block_doc/README.md) | Type/block documentation |
| [`write_item_doc`](../docs/tasks/write_item_doc/README.md) | Item documentation |
| [`write_module_doc`](../docs/tasks/write_module_doc/README.md) | Module documentation |
| [`write_test_code`](../docs/tasks/write_test_code/README.md) | Test generation |

## Experimental document extraction

Table classification proposes roles, identifier columns, entity categories,
row structure and scope from a bounded sample. Each table receives two
attempts over its first 12 rows, with a 24,000-byte prompt limit and at most
1,024 output tokens. Rust validates the sampled cells and maps agreed
independent declaration columns back to original rows. Enum, parameter and
literal-property inventories remain available as projections.

The workflow records proposals, rejected responses and cache statistics in
`<audit-path>.table-roles.json`. Set `AIFIX_ASSERTION_CACHE_MODEL` to
cache source-validated attempts by exact prompt and model. A required call
failure stops the workflow and preserves the partial classification report.

Each classified enum member in the enum inventory and protocol model carries
`declaration_evidence` with its exact original row quote and the selected value
and description cell quotes, column indices and UTF-8 byte ranges. The physical
table and row offsets identify the occurrence in the protocol projection. This evidence records a classified literal declaration independently
of `assertion_contexts`. Message ownership and semantic verification require
additional evidence. The normalized quote audit lists the one-based primary
source windows that fully contain each mapped row. The table-role report also projects agreed columns from original physical rows. Each literal includes its original UTF-8 span and column-role hypothesis. Rows with ambiguous grid placement remain unresolved. Classified parameter assertions link by exact original row location, and parameter properties use agreed column roles.

`extract_message_tables` stages source-attributed assertions and optional
declaration and applicability proposals in overlapping document windows.
The registry maps declarations to original UTF-8 byte spans, preserves
case-sensitive names and aliases, and keeps homonyms separate. An independent
review of explicit source equivalence can link multiple declaration
occurrences to one document-scoped entity. Assertions can apply to several
entities and require a review of the entire claim and each proposed target.

To inspect a **completed** extraction checkpoint without another model call, checkpoint write or publication:

```sh
AIFIX_IDENTITY_REPLAY=1 aifix -t extract_message_tables -a document.md
```

After declaration discovery and equivalence review, the workflow retrieves
case-sensitive, source-backed names and aliases across all extraction windows.
An explicit owner mention or an unbound entity-scoped citation with one
exact name can enter bounded applicability review. An inline qualifier
that matches a distinguishing declaration heading can make a homonym
eligible. The reviewer must cite the qualifier and the assertion's
applicability. Unqualified homonyms retain all competing declaration IDs.

The workflow also independently reviews ordinary staged references. Each
decision records the original mention, source and target candidates,
proposed predicates and original byte spans for declaration and operative
evidence. Separate spans can preserve conditions or exceptions from cells
in an explicit logical row group. Identity equivalence has its own review
and is the only decision that can combine declarations.

Replay rebuilds the registry from staged declarations, classified rows and saved reviews. The [current status snapshot](../docs/current_status.md) records the latest supplied checkpoint metrics with explicit denominators and limitations. The workflow also emits evidence-coverage, semantic-review, and a **language-neutral diagnostic protocol model** (`coverage-audit.json.protocol-model.json`). That model retains lexical assemblies and voted table continuations separately from verified protocol definitions; it does not establish canonical message owners. See [chunked extraction](../docs/chunked_transform.md) and the [task guide](../docs/tasks/extract_message_tables/README.md) for the boundaries of these reports. Historical measurements belong in [project status history](../docs/project_status_history.md).

The independent parameter inventory retains source-backed assertions even when message ownership is unresolved. Enum values keep their case and leading zeros when the inventory checks for duplicate values. Coverage audit schema 2 separates inventory counts from unresolved-message coverage. Enum definitions are retained structurally, but assertion linking remains incomplete. See the current status for measured limitations.

## Architecture

### Runtime and component boundaries

```mermaid
flowchart TD
    CLI[aifix CLI and task configuration] --> W[Workflow orchestration]
    W --> L[Local LLM interface]
    W --> T[Controlled agent tools]
    W --> B[Build / lint / test engine]
    T --> F[Project files]
    B --> F
    B --> W
    L --> W
    W --> E[Document extraction workflow]
    S[Independent Simplelexer library] --> E
    E --> M[Diagnostic protocol model]
```

Rust owns orchestration, file-access policy, deterministic checks and report
generation. LLM responses are proposals, not trusted instructions or proofs.
Build-wrapper is an independent non-LLM build/test component. Simplelexer
is an independent generic library: it knows nothing about aiagents, protocol
messages, parameter ownership or LLMs. Pin its master revision by commit SHA.
Do not move workflow-specific semantic heuristics into the lexer.

### Document extraction and replay

```mermaid
flowchart TD
    D[Original document] --> S[Simplelexer structure and source mapping]
    S --> W[Numbered windows]
    W --> A[Assertion and declaration proposals]
    S --> T[Classified table roles and exact cells]
    A --> R[Declaration occurrences and entity registry]
    T --> R
    R --> I[Reviewed explicit equivalence]
    R --> F[Explicit reference hypotheses]
    I --> P[Scope and applicability resolution]
    A --> P
    P --> V[Independent assertion and applicability review]
    V --> E[JSON publication]
    V --> K[Checkpoint and entity registry report]
    T --> M[Protocol compatibility and literal projections]
```

Completed extraction checkpoints can be replayed without repeating extraction.
The diagnostic replay does not publish new canonical facts. Model-backed stages are disabled by default during replay and can be enabled explicitly.

| Layer | Responsibility | Main implementation |
| --- | --- | --- |
| Structural analysis | Headings, tables, grids, fences, source spans | Simplelexer |
| Source adapter | Physical line coordinates, transitions, layout hypotheses | `src/workflows/source_tree.rs` |
| Extraction orchestration | Windows, checkpointing, replay, reports | `src/workflows/chunked_transform.rs` |
| Assertion staging | Numbered evidence locators and optional semantic proposals | `src/workflows/assertion_staging.rs` |
| Entity registry | Declarations, aliases, reviewed equivalence and explicit reference hypotheses | `src/workflows/entity_registry.rs` |
| Applicability | Reconcile competing entity and shared scope proposals | `src/workflows/scope_resolution.rs` |
| Protocol compatibility | Historical owner hypotheses and enum and parameter inventories | `src/workflows/message_identity.rs` |
| Voted structure | Proposed row continuations and semantic units | `src/workflows/llm_structure.rs` |
| Model projection | Language-neutral hypotheses, entities, relationships | `src/workflows/protocol_model.rs` |
| Audit and verification | Evidence coverage, review tasks, LLM judgment validation | `src/workflows/coverage_audit.rs` |

### Coordinate and evidence contract

Original-source UTF-8 byte offsets, normalized/masked document offsets,
window-relative byte offsets and physical line numbers are distinct coordinate
spaces. Never compare them directly without an explicit mapping. Exact source
mapping establishes text presence; structural-row mapping establishes context
only. A literal property is not necessarily a verified wire type. A proposed
message identity, row continuation or matching name is not semantic ownership.

### Protocol model

The schema-version-2 export contains message hypotheses, table
evidence, voted and hypothetical semantic units, reconstructed table entries,
assembled parameters and unassembled rows. The independent `source_entities`
inventory contains parameter definitions, assertions and literal properties,
physical enum tables, logical enum groups, logical tables and HTML
grids. Relationships preserve group/table/member anchors. Relationship review
records parameter assertion/property links, message parameter name candidates
and structural conflicts. Indices are local to the current export. Original
source offsets are not normalized message offsets.

No exact-name candidate is automatically promoted to ownership. Message-to-enum
references remain unresolved. Existing sidecars are retained for inspection.

### Semantic verification (P6)

```mermaid
flowchart TD
    K[Checkpoint candidates and source windows] --> C[Coverage review plan]
    K --> A[Exact anchored assertion tasks]
    C --> L[Existing bounded LLM interface]
    A --> L
    L --> V[Response schema validation]
    V --> E[Assertion quote validation]
    V --> R[Coverage verdict report]
    E --> S[Assertion verdict report]
    M[Entity relationship review] -. planned tasks .-> L
    L -. planned cache .-> P[Persistent verification cache]
    S -. planned controlled promotion .-> G[Verified model layer]
```

Coverage review asks whether extracted statements cover a source excerpt.
Assertion review asks whether an existing statement is supported by its source.
Both reuse the existing LLM call infrastructure, temperature zero and a bounded
response budget. They are separate opt-ins.

| Environment variable | Purpose |
| --- | --- |
| `AIFIX_COVERAGE_AUDIT_JSON` | Audit output base path |
| `AIFIX_IDENTITY_REPLAY` | Replay a completed extraction checkpoint |
| `AIFIX_DOCUMENT_PLAN` | Document planning diagnostics |
| `AIFIX_SCOPED_PREFIX` | Scoped source context |
| `AIFIX_LLM_MEMORY_DIAG` | LLM memory diagnostics |
| `AIFIX_LLM_STRUCTURE` | Voted structure analysis (default on) |
| `AIFIX_SEMANTIC_VERIFY` | Coverage verification (default on) |
| `AIFIX_ASSERTION_VERIFY` | Assertion correctness verification (default on) |
| `AIFIX_SEMANTIC_VERIFY_LIMIT` | Per-verifier task limit, default 12, maximum 200 |

Table classification, voted structure analysis, semantic coverage verification, assertion verification and relation extraction are enabled by default on extraction runs and disabled by default on identity replay. Set their respective `AIFIX_LLM_TABLE_ROLES`, `AIFIX_LLM_STRUCTURE`, `AIFIX_SEMANTIC_VERIFY`, `AIFIX_ASSERTION_VERIFY` or `AIFIX_RELATION_EXTRACT` flag to `0` or `false` to disable, or to `1` or `true` to enable. Replay-only flags `AIFIX_IDENTITY_REPLAY`, `AIFIX_EXPORT_PARAMETER_INVENTORY` and `AIFIX_STRUCTURE_LLM_REPLAY` remain opt-in. All eight flags accept `1`/`true` and `0`/`false`; other values are errors. Audit reports default to `coverage-audit.json` in the working directory; override with `AIFIX_COVERAGE_AUDIT_JSON`. Existing per-stage budgets remain unchanged.
Assertion tasks require a nonempty exact quote at the recorded window-relative
UTF-8 offset and a nonambiguous locator. The initial implementation checks the
first eligible tasks in checkpoint order. Verdicts are supported, contradicted,
insufficient_evidence or uncertain. Supported and contradicted require a
nonempty exact substring of the supplied excerpt. Invalid responses remain
invalid rather than becoming accepted judgments. The validator checks grounding
and format, not semantic truth. Broader original-source context, relationship
verification, unresolved-fact classification, task prioritization, persistent
cache and controlled model promotion are planned, not implemented.

### Diagnostic outputs and validation gates

For an audit base of `coverage-audit.json`, suffixes include
`.protocol-model.json`, `.enum-inventory.json`, `.logical-rows.json`,
`.html-grids.json`, `.evidence-coverage.json`, `.missing-locators.json`,
`.semantic-review.json`, `.semantic-verification.json` (optional),
and `.assertion-verification.json` (optional).
These reports are diagnostic; they are not a validated protocol specification.

Before promoting a semantic result, require explicit evidence, valid references,
conflict handling and independent evaluation. Require regression tests across multiple independent documents. Build/test success and stable replay counters alone
cannot establish semantic correctness. Preserve extraction checkpoints when
testing new diagnostic stages.

### Implementation status

R1–R7 structural consolidation and P4 source-entity projection are implemented.
P5 projects structural relationships and unresolved reference candidates.
P6 includes assertion and relation hypotheses, source-context mapping, cached reviews, a document-scoped entity registry, reference candidates and conservative candidate equivalence groups. Semantic reference verification and controlled promotion remain open. See the dated [current status](../docs/current_status.md) for merge gates.

## Structural analysis and semantic resolution

Simplelexer is an independent, generic structural lexer. Aiagents consumes
its source spans, document headings, table grids and logical cell lookups;
protocol identities, evidence interpretation, entity relationships and
semantic verification remain in aiagents.

The R1–R7 structural refactoring reuses document analyses and grid placements,
and delegates heading, table and fence recognition to Simplelexer. Buffered
input is not online streaming. Workflow-specific adapters remain.

The 2026-11-25 checkpoint replay reported 689 fact occurrences, 666 mapped
original-source contexts (301 exact, 365 structural-row), 57 parameter
entities with 103 linked assertions, and 31 enum members in one logical
group. Identity projection previously reported 363 facts and 284 unresolved
occurrences across 33 messages. These are diagnostic counts, not proof of
semantic correctness or complete output equivalence.

## Next extraction milestone

Complete semantic verification and relationship resolution, and explain the missing exact statement locators without confusing normalized statements with source quotations. Complete deterministic scoped-context transitions and validate a source-grounded, language-independent schema against **multiple independent documents**. See [current status](../docs/current_status.md) and [TODO](../TODO.md).

## Design and safety

- Prefer deterministic algorithms over LLM calls where practical.
- Treat verbatim source quotations as evidence of text presence, **not** semantic proof.
- File operations use configured access restrictions, but invoked build tools may execute code. Use a container or VM for untrusted projects.
- The project focuses on inspectable workflows and smaller locally hosted models rather than autonomous unsupervised changes.
- Test files live under `tests/`, mirroring the source-module directory hierarchy. See **Test layout** below.

## Test layout

Keep Rust tests separate from production source files while preserving the `src/` → `tests/` module mapping:

- `src/workflows/source_tree.rs` → `tests/workflows/source_tree_test.rs`
- `src/workflows/message_identity.rs` → `tests/workflows/message_identity_test.rs` (plus focused `message_identity_*_tests.rs` modules)
- `src/agenttools/list_dir.rs` → `tests/agenttools/list_dir_test.rs`

**Target layout:** test code belongs exclusively under `tests/` and is registered by Cargo integration-test entry points (such as `tests/mod.rs`) and their normal `mod` declarations. Production modules under `src/` must not import tests via `#[path = "../../tests/..."]`, `include!`, or equivalent test-only source inclusion. The generated production `include!` declarations in `src/lib.rs` are outside this rule.

**Migration in progress:** several existing tests still rely on private module access through `#[cfg(test)] #[path = ...]` declarations in production files. Those tests must be redesigned around supported public behavior, or their underlying functionality refactored behind a deliberate public API, **before** removing the old declarations. Do not silently drop coverage or expose internals solely to satisfy test imports. Once migrated, run `cargo test --all-targets` and `cargo fmt --check`, and verify no source-to-test inclusions remain.

## Dependencies

- [simplelexer](https://github.com/witold-k/simplelexer) — independent source-preserving structural lexer
- [struct_extractors](https://github.com/witold-k/struct_extractors)
- [fsscanner](https://github.com/witold-k/fsscanner)
- [build-wrapper](https://github.com/witold-k/build-wrapper) — independent, non-LLM build/lint/test engine (library and CLI; private repository, SSH access required while private)
- Planned underlying component: [TokenDB](https://github.com/witold-k/token_db)

## License

Apache-2.0 © 2026 Witold Kaminski. See [LICENSE](../LICENSE).


### Structural consolidation: R4

R4a uses Simplelexer heading paths in the identity source adapter. The
checkpoint replay retained the previous structural counts. R4b–R4d prepare
generic source-range queries and buffered UTF-8 input in Simplelexer
(branch `feature/document-block-lookup`); integration awaits validation.
Buffered input is not online parsing and does not emit incremental events.
The existing local source tree remains until its consumers are migrated
and regression-tested in R5. Semantic interpretation stays in aiagents.

### R5: lexer-backed source tree

The local source tree now adapts Simplelexer document analysis to physical
line coordinates. Heading, table and fence recognition and buffered input
are delegated to the independent lexer. Layout hypotheses and semantic
interpretation remain in aiagents. HTML tables and stricter Markdown
recognition can change structural diagnostics; build, tests and replay
must validate the migration before it is considered complete.

### R6/R7: reuse and regression checks

Reuse the original analysis for parameter definitions and the masked analysis
for the replay source tree. Identity diagnostics share their existing section
adapter rather than parsing the same source twice. Direct string parsing avoids
an unnecessary buffered copy. Ragged rows without required columns are skipped.
Regression tests compare complete structural trees, transitions and hypotheses
for reused versus direct analysis, including UTF-8, CRLF and unclosed fences.
These tests do not establish equivalence to historical semantic output; compare
checkpoint replay sidecars separately. Remaining workflow-specific ownership
heuristics stay in aiagents.

### P4d.1: independent source entities in the protocol model

The diagnostic protocol-model JSON now includes `source_entities` in both the
baseline and optional voted-structure export. It borrows the existing parameter
resolution, physical enum tables and logical enum groups. Original-source UTF-8
byte coordinates remain distinct from normalized message evidence. Definitions
and literal properties are not validated wire types; assertions remain unverified.
No message ownership or canonical fact changes are implied.
The export is additive (schema version 1 retained). Logical groups reference
physical tables by header offset. The corresponding source structure appears under
`source_entities.logical_tables` and `source_entities.html_grids`. Logical
tables retain each physical cell with its original quotation, byte range and
grid coordinates. Explicit HTML rowspans can group related fragments.
Ambiguous continuations and overlapping rowspan groups remain separate.
Both reuse the existing original-source inventories, including unresolved rows
and covered, empty, missing or conflicting grid slots where present. These are
structural observations or proposals, not semantic relationships. The existing
sidecar exports remain available; no additional parsing or LLM calls are needed.

### P5.1: source-anchored enum relationships

`source_entities.relationships` projects logical enum group membership into
explicit group-to-table and group-to-member edges. Group indices are local to
the exported inventory; table and member anchors use original source bytes.
Missing, duplicated or multiply assigned table anchors are excluded. Edges
remain structural hypotheses, not verified semantic relationships. Parameter
ownership and message-to-enum references are deferred to subsequent steps.

### P5.2–P5.5: relationship review

`source_entities.relationship_review` exposes existing parameter assertion and
literal-property links, case-sensitive message parameter name candidates, and
issues for missing or ambiguous enum table anchors, duplicate definitions and
conflicting enum members. Name matches are not ownership edges. Message-to-enum
resolution remains deferred until explicit reference evidence is available.
Indices refer to the current export; original offsets refer to original source.
No semantic verification or canonical message changes are implied.

### Assertion verification v2

The assertion task retains the exact anchor and expands it to physical line
boundaries inside its source window. This is not yet original-source structural
context; a window can still truncate a line. Exact case-sensitive containment
is reported as `verbatim_match` without an LLM call and does not establish
ownership or semantic truth. The verifier prompt requires every clause and
exception to be supported; this is a model instruction, not a deterministic
proof of completeness.

```mermaid
flowchart TD
    A[Exact anchor] --> B[Window line context]
    B --> C{Verbatim containment}
    C -->|yes| D[Lexical evidence]
    C -->|no| E{Valid cached response}
    E -->|yes| F[Revalidate response]
    E -->|no| G[Bounded LLM call]
    G --> F
    F --> H[Diagnostic judgment]
    F --> I[Persistent cache]
```

Set `AIFIX_ASSERTION_CACHE_MODEL` to an explicit model/configuration identity
(e.g. model artifact hash plus backend and inference configuration revision)
to enable persistent reuse. Change it whenever that identity changes.
Without it, cache reads and writes are disabled. The cache key includes the
identity, schema version, full prompt, task JSON, temperature and token budget.
Valid responses are revalidated on reuse. The cache is separate from extraction
checkpoints and uses a temporary file followed by rename; concurrent writers
are not supported. The cache is not a trusted semantic proof.

The assertion report schema is now 2. The limit bounds new LLM calls, not
verbatim matches or cache hits. Reports include llm_calls, cache_hits,
verbatim_matches and pending. Original-source context and relationship review
tasks remain planned.

### Evidence resolution (P6.8–P6.9)

Assertion review preserves the original anchor and searches its source window
for a unique exact statement occurrence when the expanded anchor does not
contain the statement. The report records evidence_resolution and the selected
context offset separately from the original anchor offset. Repeated alternative
matches are not selected. Unresolved anchors remain diagnostic review tasks.
Relocation is lexical evidence, not proof of ownership. The verifier explicitly
distinguishes subject, property, scope, declarations and allowed values.
The changed task and prompt invalidate old cache keys without deleting caches.
Original-source table/section resolution and deterministic semantic relationship
validation remain open.

### P6.10 Original anchor context

Assertion review schema v3 reuses validated original-source spans from the
existing table-role audit and the existing Simplelexer DocumentAnalysis.
Original context records exact versus structural-row mapping, original byte
spans, heading indices, and bounded physical row/header text and cells.
It describes the original anchor, not a relocated statement. Window evidence
and original coordinates remain separate; exact quote validation still uses
the window excerpt. No ownership inference or new parsing is performed.
Original context changes the cache key; existing cache entries are retained.
Heading text, relocated original spans and logical grid-cell context remain
future work.

### P6.10b Relocated original evidence

Schema v4 preserves original_context and independently maps unique relocated
statements into relocated_original_context using exact byte mapping or a
unique unchanged physical source row. Missing or ambiguous mappings remain
null. The verifier must not use the old anchor context for relocated statements.
No cache deletion or canonical model changes occur. Heading text and logical
cell context remain open.

### P6.10c–e Structural verification context

Schema v4 includes heading_path (heading text, level and original byte span)
and table.logical_cells (existing Simplelexer grid slots and origin spans).
Original and relocated anchors use the same source mapping helper, preserving
missing, ambiguous and changed-row diagnostics. Context remains advisory;
covered cells do not establish semantic ownership. Grid context is limited to
128 columns and individual text fields to 8192 bytes. No cache deletion or
schema change is required by the mapping refactor.

### P6.11a Semantic relation hypotheses

Enabled by default; `AIFIX_RELATION_LIMIT` limits new
LLM calls (default 12, maximum 200). All eligible assertion tasks, including
verbatim matches, participate. The independent semantic-relations.json report
contains subject, predicate, object, conditions, scope and exact excerpt quote.
The relation-cache.json uses the explicit AIFIX_ASSERTION_CACHE_MODEL identity,
prompt, task and token budget; existing assertion caches are unchanged.
Validation checks response shape, allowed predicates and quote containment,
not semantic entailment or entity identity. Empty arrays are valid abstentions.
Relations are unverified hypotheses and do not modify the protocol model.

### P6.11b/c Typed relation hypotheses (schema 2)

Relation subjects and objects carry explicit term kinds; predicates and semantic
scopes are closed enums. Signature validation rejects incompatible declared
kinds, invalid unsigned counts and non-boolean optionality values. Parameter
counts, required constants, defaults and allowed values are distinct predicates.
Source coordinate spaces are not semantic scopes. The prompt requests one
relation per allowed value. The report remains diagnostic-only: declared kinds,
scope and exact quotes do not prove entailment or resolve entity identity.
An invalid relation rejects the entire response. Old cache entries are retained;
schema 2 uses a new cache key and does not reuse schema 1 responses.

### P6.11d Partial relation reviews (report schema 3)

This supersedes the all-or-nothing validation described above. Parse the
response as a JSON array and validate each of its first 16 items independently.
Reports retain raw_response, accepted relations, indexed rejected items with
reason/detail, and validation_status (valid, partial, invalid). An empty array
is a valid abstention. response_valid remains true only for fully valid responses.
Malformed JSON cannot be partially recovered. Unknown enum variants are reported
as invalid_schema with the deserialization error detail.

The extraction prompt and cache key version 2 are unchanged: existing valid
responses are reused, and newly returned raw responses are cached even when
invalid. This prevents repeated failed responses from starving later tasks
when caching is enabled. Transport failures still abort the workflow and are
not cached. Previously discarded responses must be requested again. No cache
entries are deleted. All accepted relations remain unverified hypotheses.

### P6.11e/f Recovery and targeted retries (report schema 4)

On JSON EOF errors only, recover a contiguous prefix of up to 16 complete
objects using the JSON deserializer. Each recovered object undergoes normal
validation; truncation remains a rejection and never yields a fully valid
review. Other syntax errors are not repaired.

AIFIX_RELATION_RETRY_LIMIT (default 0, maximum 200) enables additional calls
for partial or invalid primary reviews, with a budget of min(model maximum,
4096). Persistent model identity is required for new retries. Retry responses
have separate cache keys and are reported under retry, without replacing or
merging primary hypotheses. Cached retries are read even when the new-call
limit is zero. One retry per task/configuration is cached, including failures.
Primary cache keys and prompt are unchanged. retry_calls and retry_cache_hits
are separate from primary counters. No semantic verification is performed.

### P6.11g Mixed semantic hypotheses (report schema 5)

The extraction array now supports kind=relation (existing typed relations),
kind=behavior (actor, action, optional target/trigger/timing, conditions,
modality and polarity), and kind=instance (example, entity, property, value).
Legacy untagged static relations remain accepted by the validator. Each kind
has separate field validation and exact evidence checks; all share the
16-item response limit and partial/EOF recovery. Reports expose relations,
behaviors and instances separately, including in retry reviews.
Behavior terms and instance references remain unresolved strings, not formal
events or verified identities. Modality and polarity are model hypotheses.
The changed prompt uses primary cache key version 3 and retry version 2;
older entries remain stored but are not reused for the new prompt.

### P6.11h Conservative normalization (independent diagnostic schema 1)

The relation extraction writes coverage-audit.json.normalized-hypotheses.json
alongside the unchanged schema-5 extraction report. Primary and retry accepted
hypotheses are grouped by assertion review index, kind and identical fields
after trimming outer whitespace of top-level strings. Evidence is excluded
from the grouping key but retained per occurrence with origin and item index.
Case, internal whitespace, condition order, negation and modality are preserved.
No cross-assertion entity identity is inferred. Potential conflicts are
otherwise identical behavior hypotheses with differing modality or default
relations with differing object. These are diagnostics, not proven contradictions.
Group indices refer to this report only. The original report, prompt, cache
keys and cache entries are unchanged. No additional model calls are introduced.

### P6.12a Protocol projection index

The protocol-model report retains the compatibility key
`source_entities.entity_registry` for its original diagnostic index of
message candidates, parameter definitions, physical enum tables and members,
and logical enum groups. The active entity registry is
`<audit-path>.entity-registry.json`. It records source declaration
occurrences, document-scoped identities, associations, explicit reference
hypotheses and review results. Schema 3 includes bounded relationship
reviews and their exact, role-labeled evidence. The publication manifest
has a separate schema and relationships are exported in the diagnostic
report.

## Domain independence

The document is the source of semantic identities and schema hypotheses.
Production extraction must not prefer vocabulary from a particular protocol.
Identifiers are case-sensitive strings in the semantic entity model; filenames
are presentation artifacts, not evidence of identity. Lexical declarations,
references, examples and verified identities must remain distinct.

Simplelexer is an independent structural parsing library. Protocol-specific
schema discovery and semantic interpretation belong in aiagents.

Regression fixtures should cover alphabetic, numeric, hexadecimal, multi-token
and case-distinct identifiers, varied table schemas and example formats.
A successful replay of a single protocol is not sufficient evidence of
generality.

Legacy type, table and parameter heuristics remain in protocol compatibility
reports. For a numbered segment that contains one complete rewritten HTML
row, extraction sees the original cell texts. Partial rendered rows retain
their existing locators and presentation. Entity review checks declarations
and supporting quotations against mapped original evidence.

### Document integrity diagnostics

Before chunk extraction, the workflow reports advisory mixed or unmatched encoded angle delimiters in the original, masked and table-normalized document. With `AIFIX_COVERAGE_AUDIT_JSON` set, it writes `<audit-path>.document-integrity.json` with stage-local byte spans and line numbers. Findings may also represent legitimate literal text or delimiters split across physical lines; they do not prove conversion damage. No source text is repaired or modified by this audit.

The integrity audit also reports adjacent physical row continuation candidates in `<audit-path>.delimiter-continuations.json`. It compares corresponding physical cell positions within a single normalized lexer table, preserves both cell texts and row offsets, and proposes a decoded delimiter fragment without changing source or assigning ownership. Entity decoding shares the quote-matching implementation and preserves character-to-byte spans.

The continuation graph diagnostic (`<audit-path>.continuation-graph.json`) validates adjacent row and cell evidence against the existing source graph, preserving syntactic evidence separately from LLM votes. Competing non-continuation relations mark a candidate contested. It can run without LLM structure calls and does not promote reconstructed fragments to entities.

### Source assertions and coverage

The primary and coverage passes return one array of numbered assertions. A
record contains its statement and a current-window segment ID. Optional
metadata proposes a declaration, exact declaration locators for applicable
entities, explicit references, or document and supporting-component scope. The
workflow stages attached evidence even when it cannot resolve the owner.
Coverage compares each window with up to 4,000 characters of primary
assertions located there, including declarations, constraints, enumerations,
and behavior. The numbered source and matching primary assertion inventory
are its entire input context. Coverage can add a missing qualification on
an already cited segment. Exact repeats at the same occurrence and scope
are dropped.

Rust resolves typed assertion targets before assigning output paths.
When an ownerless citation maps exactly to original prose beneath a heading,
Rust can recover the complete original line for scope review. Supported shared
records publish as `literal_source` excerpts with a content role and applicability
verdict. Section outputs use `sections/line-<original-heading-line>.json`.
Extracted paraphrases, historical content, examples and unresolved claims remain
available in staging.

For entity assertions, `evidence_quote` retains the numbered segment at
`source_byte_offset`. The review quotation must occur in the cited segment
and its mapped original evidence. For shared excerpts, the proof is the complete source
literal selected by Rust. `scope_review.original_span` gives a half-open byte
range and a one-based line in the original source.
`review_evidence_occurrence` indexes the supporting
entry in `evidence_occurrences`.

Set `AIFIX_ANALYSIS_ONLY=1` to run extraction and typed review while retaining
the completed checkpoint for other consumers. This mode skips publication and can complete with unresolved assertions.
The [Semantic IR](../docs/semantic_ir.md) exports the validated graph and original
evidence in analysis, publication and identity replay. Its assertion records
expose factual support, source authority, applicability, and qualification
completeness independently of the final technical projection.

### Workflow failures and checkpoint compatibility

Explicit workflow errors and LLM request failures terminate the agent loop
with exit status 1. Extraction boolean flags accept unset, 0, false, 1, or
true. Invalid values fail before extraction. Checkpoint schema 34 requires
fresh extraction in a separate workspace when the earlier checkpoint uses
another schema. Publication manifest schema 3 indexes `entities.json`,
which includes entity IDs, declaration records and equivalence evidence.
Entity facts publish under `entities/<id>.json` and jointly applicable facts
use the sorted target IDs. Output uses the historical
`<input-stem>_messages-json` directory name. Unresolved assertions stay in
the checkpoint. Published facts must pass their scope and source-evidence
review, including in drafts. Facts carry a semantic verdict, exact original
evidence fragments and explicit natural-language qualifications when present.

### Remaining entity-resolution work

The initial reference report can connect an exact source mention to a
registered declaration. General relationship semantics and documents with
long-distance references or operative qualifications across multiple spans
still need further resolution. Structural location and matching names alone
leave applicability unresolved.

See [merge readiness and measured status](../docs/current_status.md),
[architecture](../docs/architecture_diagrams.md) and [TODO](../TODO.md).

### Automated model-backed regression

After `just build-release`, use `just rcleantest BUILD_DIR DOCUMENT` for a fresh
extraction and `just rreplay BUILD_DIR DOCUMENT` for model-backed diagnostics on
an existing completed checkpoint beside the source or in the clean workspace. Both use the binary's managed inference server mode (`-r default -t ...`). See
[AGENTS.md](../AGENTS.md#model-backed-document-regression-tests) for workspace and
server requirements.

Both targets accept optional `BUILD_DIR/replayenv.json` for document-specific
AIFIX_* overrides; see `scripts/replayenv.example.json` and AGENTS.md.
