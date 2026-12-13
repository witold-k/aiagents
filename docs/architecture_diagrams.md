# Architecture diagrams by topic

[Current status and measured checkpoint](current_status.md) · [Detailed extraction](chunked_transform.md)

These diagrams describe responsibilities, not a claim of semantic correctness.
Orange = LLM, blue = non-LLM, charcoal = hybrid orchestration. Labels and border styles supplement color. See [file-level extraction architecture](message_extraction_files.md) for source dependencies.

## 1. Runtime and repair workflow

```mermaid
flowchart TD
    U["User task and configured access"] --> R["Rust: workflow orchestration"]
    R --> L["LLM: propose actions / repair"]
    L --> T["Rust: validate and dispatch controlled tools"]
    T --> B["Build / lint / test commands"]
    B --> R
    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-width:3px,stroke-dasharray:5 3
    class L llm
    class U,R,T,B det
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
    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-width:3px,stroke-dasharray:5 3
    class E,G llm
    class S,W,V,C,H det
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
    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-width:3px,stroke-dasharray:5 3
    class C,P,I,M,S,U,D,L,O,R det
    class A,T hybrid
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
    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-width:3px,stroke-dasharray:5 3
    class X,V,F,Q,I,D,P,Z det
    class A hybrid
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
    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-width:3px,stroke-dasharray:5 3
    class Q,S,V det
    class M hybrid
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
    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-width:3px,stroke-dasharray:5 3
    class P,C,N,R,V,X llm
    class G,D,O det
    class A,Y hybrid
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
    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-width:3px,stroke-dasharray:5 3
    class X,V llm
    class S,L,N,I,G,U,H,R,P,D,Q,Z det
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
    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-width:3px,stroke-dasharray:5 3
    class A,B,C,D,E,F,H,I,J det
    class G hybrid
```

This is a **verification gate**, not a claim that independent verification already exists. See [current status](current_status.md) for measured counts and remaining gaps.

## 9. Entity registration, applicability and relationships

```mermaid
flowchart TD
    S["Original source structure and source mapping"] --> W["Numbered assertion staging"]
    W --> O["Original proposals and locator rejection reasons"]
    W --> D["Validated declaration, alias, applicability and reference locators"]
    O --> N
    S --> C["Agreed table roles and exact original cells"]
    D --> R["Registry of declaration occurrences"]
    C --> R
    R --> I["Independently reviewed explicit equivalences"]
    I --> E["Document-scoped entity identities"]
    D --> A["Scope and applicability reconciliation"]
    E --> A
    R --> N["Case-sensitive declaration and alias retrieval"]
    D --> N
    N --> H["Reference hypotheses with competing declaration IDs"]
    H --> K["Independent ordinary relationship review"]
    E --> K
    B --> K
    G --> K
    K --> U
    N --> B["Bounded cross-window applicability review"]
    E --> B
    B --> A
    B --> U
    A --> V["Review factual support, authority and qualifications against original fragments"]
    G --> V
    K --> V
    V --> U["Checkpoint and unresolved evidence"]
    V --> M["Validated Semantic IR"]
    E --> M
    G --> M
    K --> M
    U --> M
    M --> P["Technical assertion projection and entity declaration evidence"]
    C --> L["Literal property and protocol compatibility projections"]
    S --> G["Logical groups from explicit source grid spans"]
    G --> L
    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-width:3px,stroke-dasharray:5 3
    class S,W,O,D,C,R,E,A,N,H,U,M,P,L,G det
    class I,K,B,V hybrid
```

Rust indexes original UTF-8 byte positions and exact spelling. Independent
declarations with the same name have distinct occurrence IDs. A reviewed
equivalence can join occurrences under the earliest declaration ID.
Conflicting declaration or equivalence evidence remains available in the
registry. An exact owner mention retrieves matching declarations across all
windows. A bounded review selects eligible declarations from original source
evidence. Distinct identities require explicit inline qualification before
a homonym can enter that review. A malformed owner proposal can enter
review through a separate original mention. A classified, exact owner
cell or covering rowspan can also anchor review. The same assertion
review contract assesses factual support, applicability, authority and
qualifications for entity and shared targets.

Ordinary relationship review connects already indexed declaration
occurrences through original operative evidence. It retains competing
interpretations and independently positioned evidence fragments, including
logical table cells where available. Only independently reviewed identity
equivalence can combine declarations. The protocol compatibility index has
no input to these decisions.

## 10. Scoped message generation

```mermaid
flowchart LR
    I["Validated Semantic IR"] --> R["Readiness for the selected scope"]
    P["Scope, assurance and explicit implementation policy"] --> R
    R -->|missing or conflicting evidence| B["Blocked requirements with provenance"]
    R -->|complete dependency closure| G["Check deterministic emitter capability"]
    G -->|unsupported contract shape| U["Capability limitation"]
    G -->|supported contract shape| S["Standalone Rust with scope metadata"]
    V["Independent source examples and acceptance cases"] --> T["Compile and execute"]
    S --> T
    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-width:3px,stroke-dasharray:5 3
    class I,R,P,B,G,U,S,V,T det
```

An application packet serializer uses the fixed header, application payload
and integrity contract. A separately selected escaped stream frame wraps the
serialized packet. A request decoder accepts the selected version and status
policy. General receive behavior and stateful transactions have their own
readiness requirements. The caller implements sequence allocation, endpoint
behavior and transport I/O. [Scoped wire generation](semantic_ir.md#scoped-wire-generation)
