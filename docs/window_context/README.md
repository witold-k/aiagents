# P4 source windows and context lifetime

[Current workflow](../chunked_transform.md) · [Task overview](../tasks/extract_message_tables/README.md) · [Implementation](../../src/workflows/chunked_transform/mod.rs)

This document distinguishes **implemented behavior** from **proposed deterministic context management**. It is a design reference, not a claim that the proposed context state machine already exists.

## 1. Current source-to-window pipeline (implemented)

1. Read the complete source in document order.
2. Run `simplelexer::tablelexer::DocumentAnalysis::parse(&source)` on the **original** document before normalization.
3. Mask opaque lines and embedded data URIs; normalize tables with `simplelexer::tablelexer::normalize_table_text()`.
4. Parse the normalized text separately. Original-source and normalized-source byte offsets are **different coordinate spaces**.
5. Call `chunks(&masked_source, CHUNK_CHARS)`. The primary extraction and coverage passes both iterate over this same list in source order.

Current constants in `src/workflows/chunked_transform/mod.rs`:

| Parameter | Value | Meaning |
| --- | --- | --- |
| `CHUNK_CHARS` | 8,000 | Maximum number of Unicode scalar values in a primary source window |
| `CHUNK_OVERLAP_CHARS` | 1,000 | Source characters repeated between adjacent primary windows |
| `MIN_RECOVERY_CHARS` | 700 | Lower bound used when subdividing failed windows |
| `MAX_RECOVERY_WINDOWS` | 32 | Recovery processing safety cap per primary window |
| `MAX_COVERAGE_INVENTORY_CHARS` | 4,000 | Maximum characters in the primary assertion inventory for a coverage request |

The `chunks()` function cuts on valid UTF-8 boundaries, **not** on paragraphs, headings, message declarations or table rows. It records `start_byte` in the **normalized** source and informational `start_line` / `end_line`. Adjacent line ranges may overlap. The final window can be shorter than 8,000 characters. For a window budget smaller than the overlap, the effective overlap is reduced to `limit - 1` to guarantee forward progress.

Example, using half-open character intervals:

```text
Normalized source (character offsets)
Window 1: [    0,  8000)
Window 2: [ 7000, 15000)
Window 3: [14000, 22000)
                 ^ 1000 repeated source characters per boundary
```

The overlap is intentional and remains **1,000 characters**. It protects definitions or statements crossing a window boundary, but can produce repeated candidates or facts that must be deduplicated downstream. A chunk boundary does **not** mean a message definition has ended.

## Visual guide: window mechanics (implemented)

The first diagram shows character positions in the **normalized** source. Each subsequent full-size window advances by 7,000 characters, retaining 1,000 characters from the previous window.

![Proportional drawing of three overlapping 8,000-character source windows](windows.svg)

**Primary context prefix:** The primary pass prepends the active heading path and, when available, the columns and last complete row of the preceding table. It also includes up to 4,000 preceding source characters. Only numbered segments in the current window can provide evidence. Coverage uses current numbered source and its local assertion inventory.

The drawing uses a shared horizontal source-position axis. The highlighted 1,000-character regions occur in **both adjacent windows**. Unlike Mermaid Gantt or flowcharts, this SVG preserves the actual relative positions and widths. The graphic is embedded in Markdown and renders as an image on GitHub.

```mermaid
flowchart TB
    subgraph PREP["1 · Source preparation — deterministic Rust / simplelexer"]
        direction TB
        A["Original document"] --> B["Analyze complete original source<br/>simplelexer"]
        B --> C["Mask opaque content and normalize tables"]
        C --> D["Analyze normalized source<br/>keep coordinate systems separate"]
        D --> E["Create primary windows<br/>8,000 characters; 1,000 overlap"]
    end

    subgraph EXTRACT["2 · Extraction — Rust orchestration + LLM proposals"]
        direction TB
        F["For each primary window:<br/>source-derived preceding tail (≤4,000 chars)<br/>+ current S-numbered evidence segments"]
        G["LLM proposes candidates / facts"]
        H{"Response usable?"}
        F --> G --> H
    end

    subgraph RECOVER["3 · Recovery — Rust subdivision, LLM retry"]
        direction TB
        J["Split failed window<br/>smaller overlap; bounded attempts"]
        K["Extract from recovery subwindows"]
        J --> K
    end

    subgraph STAGE["4 · Evidence staging and checkpoint — Rust"]
        direction TB
        I["Parse and retain candidate facts<br/>with source locations"]
        L["Persist checkpoint and advance<br/>to next primary window"]
        I --> L
    end

    subgraph COVER["5 · Coverage — Rust inventory + LLM proposals"]
        direction TB
        M["Revisit primary windows<br/>with located primary assertions"]
        N["Current S-segments + local assertion inventory<br/>identify possible omissions"]
        M --> N
    end

    subgraph VERIFY["6 · Attribution, audit and output — Rust + review steps"]
        direction TB
        O["Deterministic identity projection<br/>and source attribution"]
        P["Fact review / unresolved findings<br/>then draft publication"]
        O --> P
    end

    E --> F
    H -- "Yes" --> I
    H -- "No" --> J
    K --> H
    L -- "Next window" --> F
    L -- "Extraction complete" --> M
    N --> O

    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-dasharray:5 3
    class G,K,N llm
    class A,B,C,D,E,F,H,J,I,L,M,O det
    class P hybrid
```

The numbered boxes group responsibilities: **source preparation**, **LLM-assisted extraction**, **recovery**, **checkpointed staging**, **coverage**, and **attribution/audit/publication**. Yellow nodes indicate LLM-assisted steps; Rust owns source coordinates, parsing, progress and checkpoint state. The diagram is a simplified overview, not a claim that LLM output is verified. Recovery has minimum-size and maximum-window limits; exhausted recovery may stop extraction or mark coverage unresolved. It is **not** an unbounded retry loop. The preceding tail is a source-derived hint, not an authoritative semantic memory.

## Visual guide: scoped context (partially implemented)

```mermaid
stateDiagram-v2
    [*] --> NoActiveMessage
    NoActiveMessage --> ActiveMessage: Source-grounded message start
    ActiveMessage --> ActiveMessage: Window boundary; definition continues
    ActiveMessage --> NoActiveMessage: Deterministic message end
    ActiveMessage --> ActiveMessage: New independent definition; replace context
    ActiveMessage --> AmbiguousBoundary: Boundary cannot be established
    AmbiguousBoundary --> ActiveMessage: Source structure resolves continuation
    AmbiguousBoundary --> NoActiveMessage: Source structure confirms end
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF
    class NoActiveMessage,ActiveMessage,AmbiguousBoundary det
```

This diagram is the **target state machine**. The current runtime implements a conservative subset using explicit headings and `Type:` declarations; ambiguous and implicit boundaries are not yet modeled as distinct states. A message may start or end *inside* a primary window. The 1,000-character source overlap remains unchanged regardless of the active semantic context.

## 2. What the LLM receives today (implemented)

### Extraction

A primary request contains the task requirements, the assertion exchange,
table syntax hints, the normalized source location, and numbered source
segments. `segmented_source()` assigns request-local IDs such as `S1`.
`evidence_segments()` splits by source lines and further splits long lines
into segments of up to 320 Unicode characters, preferring a table-cell
boundary where available.

`preceding_extraction_context()` supplies a structural summary and up to
4,000 preceding source characters. The prefix helps interpret the window.
Only numbered segments in the current window are eligible as evidence.

### Recovery

`recovery_ranges()` subdivides the current source window on UTF-8
boundaries. The overlap is `min(limit / 4, 256)` characters. Ranges carry
their exact parent-relative byte positions, including when identical text
occurs more than once. Primary recovery checkpoints store pending ranges
and previously staged assertions together.

### Coverage

After extraction, the workflow traverses the primary windows again. Each
coverage request supplies a bounded inventory of located primary assertions
with their current segment IDs and the numbered source. The model checks
for missing declarations, properties, constraints, qualifications,
relationships, and behavior. Both passes stage assertions
through the same parser and defer ownership resolution.

### Identity and evidence

The workflow also has a document-wide identity context using original and normalized source analyses and row mappings. It is used for deterministic attribution/projection; it is **not** automatically serialized into every extraction prompt.

An `S`-segment locator and a quotation establish a traceable source location, not the semantic correctness of an extracted assertion. Chunk-relative offsets must not be confused with absolute offsets in the original document.

## 3. Scoped context semantics (partially implemented)

**Goal (partially implemented):** supply each LLM source window with a deterministic, bounded, source-grounded context that can be **created, carried forward, replaced and discarded**. Do not accumulate all previously extracted messages indefinitely.

Distinguish:

- **Document/section context:** applicable heading hierarchy, definitions or constraints supported by source structure; may outlive a message definition.
- **Active message context:** current message declaration and applicable fields/constraints; expires when a deterministic source boundary closes that definition or begins a distinct one.
- **Raw overlap:** the unchanged 1,000 characters repeated between primary windows, independent of semantic context.
- **Unverified LLM hypotheses:** candidate identities/facts; never silently promote these into authoritative context.

Proposed transitions:

| Source event | Intended context action |
| --- | --- |
| A message continues across a chunk boundary | Keep applicable message context |
| A clearly delimited message definition ends | Drop its message-specific context |
| A new independent message definition begins | Replace the prior active message context |
| A containing section ends | Drop context scoped to that section |
| A window contains two message definitions | Change context at the **internal source boundary**, not at the window boundary |
| A boundary is ambiguous | Keep uncertainty explicit; do not silently assign later facts to the prior message |
| A document has no tables | Continue with the same linear source-processing behavior |

The implemented prefix uses complete preceding lines and `simplelexer` structure to report headings and tables. An unnumbered declaration can be visible in the preceding source excerpt. Evidence and applicability decisions are made per assertion after extraction, using its cited location.

**Important design consequence:** a single context prefix for an entire 8,000-character window may be insufficient when the window contains multiple messages. The implementation must either represent source-scoped context changes *within* the window or use a justified boundary-aware subdivision, without changing the requirement that `simplelexer` processes the complete document.

## 4. Determinism, checkpoints and validation

- The same document and configuration should produce the same context boundaries and context text, independently of LLM responses and checkpoint/resume history.
- Context should refer to source ranges in an explicitly identified coordinate system. Keep original and normalized offsets distinct.
- Changes to window sizes, context serialization or prompts can change model inputs and invalidate comparability with existing checkpoints. Treat checkpoint compatibility as an explicit migration/versioning concern.
- Do not equate `FactReview::Supported` with semantic verification.

Required tests for the full context behavior (some initial unit tests have been added):

1. One message spanning two primary windows; the context persists.
2. Two message definitions within one window; context switches at the source boundary.
3. A clearly terminated message; the message context expires.
4. An ambiguous boundary; no unjustified message ownership.
5. A tableless document; unchanged extraction assumptions.
6. UTF-8 boundaries, overlap, recovery subdivisions and deterministic resume.
7. Original versus normalized source coordinates never silently mix.

## 5. Implementation pointers

- `chunks()`: primary overlapping source windows.
- `recovery_ranges()`: smaller recovery subdivisions with parent-relative byte positions.
- `preceding_extraction_context()`: current source-tail hint, **not** semantic state.
- `evidence_segments()` / `segmented_source()`: per-window evidence identifiers.
- `ChunkedTransformWorkflow` extraction and coverage loops: prompt construction and checkpoint progress.
- `message_identity::DocumentIdentityContext`: document-wide identity source information.

See [the workflow reference](../chunked_transform.md) for checkpoint fields, audit semantics and the broader consolidation plan.
