# Architecture diagrams by topic

[Current status and measured checkpoint](current_status.md) · [Detailed extraction](chunked_transform.md)

These diagrams describe responsibilities, not a claim of semantic correctness.
Labels distinguish **LLM** from **deterministic Rust** operations without relying on color.

## 1. Runtime and repair workflow

```mermaid
flowchart TD
    U["User task and configured access"] --> R["Rust: workflow orchestration"]
    R --> L["LLM: propose actions / repair"]
    L --> T["Rust: validate and dispatch controlled tools"]
    T --> B["Build / lint / test commands"]
    B --> R
```

See [BLT execution](blt_execute.md) for the detailed repair cycle and its limitations.

## 2. Chunked document extraction

```mermaid
flowchart TD
    S["Source document"] --> W["Rust: bounded overlapping windows"]
    W --> E["LLM: extract candidate facts"]
    E --> V["Rust: validate evidence and stage candidates"]
    V --> C["Rust: checkpoint"]
    C --> G["LLM: compare window to located primary assertions"]
    G --> H["Rust: validate and stage coverage assertions"]
```

## 3. Identity projection and provenance

```mermaid
flowchart TD
    C["Checkpointed candidates and source windows"] --> P["Rust: verify source locators"]
    P --> I["Rust: resolve explicit source type signals"]
    I -->|consistent| M["Canonical case-sensitive message groups"]
    I -->|no owner, original prose citation| S["Section or explicitly proposed shared applicability"]
    I -->|missing or conflicting scope| U["Unresolved facts retained"]
    M --> D["Rust: deduplicate occurrences, preserve provenance"]
    S --> L["Rust: recover exact original prose excerpt"]
    L --> D
    D --> A["Citation-bound fact or literal applicability review"]
    A -->|shared applicability unsupported| U
    A --> T["Typed review checkpoint"]
    T -->|normal mode| O["Protocol JSON projection"]
    T -->|analysis only| R["Retain complete analysis"]
```

The resolver combines window-local evidence with document-wide structural context. A generic verified declaration index is still missing. An explicit type signal
does not by itself prove that a message is defined rather than reserved or only
mentioned in examples. The diagnostic replay is read-only and stops before
audit/publication.

## 4. Resume and diagnostic replay

```mermaid
flowchart TD
    X["Existing checkpoint"] --> V{"Compatible schema and fingerprint?"}
    V -->|no| F["Fatal error; preserve checkpoint; fresh run required"]
    V -->|yes| Q{"Replay requested?"}
    Q -->|yes| I["Read-only identity projection"]
    I --> D["Diagnostic reports; optional configured LLM stages"]
    Q -->|no| P{"Output already published?"}
    P -->|yes| Z["Return without overwrite"]
    P -->|no| A["Normal workflow / audit / publication"]
```

Checkpoint schema 25 is required for current extraction and replay.
Incompatible checkpoints require fresh extraction. Replay produces
diagnostics, with model calls in explicitly enabled stages.

Replay example:

```sh
AIFIX_IDENTITY_REPLAY=1 aifix -t extract_message_tables -a document.md
```

## 5. Verification boundaries

```mermaid
flowchart LR
    Q["Exact source quotation"] --> S["Quote-supported fact"]
    S --> M["Semantic / identity review still required"]
    M --> V["Independently validated semantic model"]
```

A byte-for-byte matching quotation is **not** semantic verification.
For detailed extraction behavior, see [Chunked Transform](chunked_transform.md).

## 6. Git release documentation and review

```mermaid
flowchart TD
    G["Rust: Git range and changed-file net diffs"] --> P["LLM: per-file chunk analyses"]
    P --> C["LLM: bounded batch consolidation"]
    C --> N["LLM: release notes"]
    G --> D["Rust: select complete diffs within shared 64,000-byte review budget"]
    D --> R["LLM: draft technical review"]
    R --> V{"LLM: validation feedback"}
    V -->|"exact OK"| A["Keep draft review"]
    V -->|"other successful feedback"| X["LLM: one revision attempt"]
    X --> Y["Revised review; not revalidated"]
    N --> O["Rust: assemble document and Git-derived changed-files appendix"]
    A --> O
    Y --> O
```

The review, validation, and revision stages are **best-effort**. Failures retain already generated release notes and produce explicit review-status text; the diagram shows the successful path. Review inputs may omit diffs that do not fit the shared byte budget. See [release documentation](tasks/release_doc/README.md) for failure behavior and diagnostic traces.

## 7. Source graph and diagnostic protocol model (implemented, not verified)

```mermaid
flowchart TD
    S["Original source"] --> L["Rust/simplelexer: table cells + source spans"]
    S --> N["Rust: normalize and preserve coordinate mapping"]
    N --> X["LLM: proposed extracted facts"]
    X --> I["Rust: identity candidates + source evidence"]
    L --> G["Rust: source-row graph"]
    G --> V["LLM: structural relation votes"]
    V --> U["Rust: lexically anchored semantic units"]
    V --> H["Rust: hypothetical units without lexical anchor"]
    L --> R["Rust: observed column fragments"]
    U --> R
    U --> P["Rust: explicit declaration syntax only"]
    I --> D["Diagnostic protocol model"]
    H --> D
    R --> D
    P --> D
    D --> Q["Unverified lexical assemblies and unresolved evidence"]
    Q -.->|future: independent review| Z["Verified protocol schema"]
```

The diagnostic model does not infer missing table cells, canonical owners, or complete wire types. `reconstructed_table_entries` retain observed fragments in order; `assembled_parameters` are syntax-based, explicitly **unverified**. The former bare-column layout repair heuristic was removed because its assumptions were too document-shaped.

## 8. Evidence quality and verification gate

```mermaid
flowchart LR
    A["Exact source quote"] --> B["Source presence only"]
    C["Voted continuation"] --> D["Structural hypothesis only"]
    E["Explicit declaration"] --> F["Lexical type hint only"]
    B --> G["Semantic review + ownership evidence"]
    D --> G
    F --> G
    G --> H{"Complete and independently verified?"}
    H -->|no| I["Unknown / competing evidence retained"]
    H -->|yes, future| J["Versioned verified schema"]
```

This is a **verification gate**, not a claim that independent verification already exists. See [current status](current_status.md) for measured counts and remaining gaps.

## 9. Semantic reference and declaration foundations

```mermaid
flowchart TD
    S["Rust: source cells and anchored facts"] --> R["Rust: document-scoped entity registry"]
    S --> L["LLM: relation and assertion hypotheses"]
    L --> N["Rust: conservative normalization"]
    N --> C["Rust: reference candidates"]
    R --> C
    C --> E["Rust: candidate equivalence and gap diagnostics"]
    E -. future verification .-> V["Verified semantic IR — not implemented"]
    S --> T["LLM: table role hypotheses"]
    T --> A["Rust: exact cell validation and agreement"]
    A --> D["Diagnostic declaration-column candidate"]
    D -. future row validation .-> R
    S --> I["Rust: delimiter integrity and continuation evidence"]
    I --> G["Diagnostic continuation graph"]
    G -. future reconstruction .-> R
```

Agreement is not proof. No diagnostic column, continuation or reference candidate automatically becomes a verified entity. Active legacy declaration and ownership heuristics remain until G8 is complete.
