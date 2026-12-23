# Message extraction: source-file architecture

Baseline: `69a385ef9c671d5ddba51cc27be89c994c6b9cb1`. All file names are relative to [`src/workflows/chunked_transform/`](../src/workflows/chunked_transform/).

Orange **LLM** = executes model requests and handles their results; blue **NON-LLM** = deterministic processing (including prompt preparation and validation); charcoal **HYBRID** = orchestration of both. Labels and border styles supplement color. A solid arrow points from consumer to dependency. These are selected explicit source references and module ownership edges, not an exhaustive compiler-resolved call graph: glob imports, indirect calls and test-only references can affect the actual dependency set. Edges do not imply execution order.

## Workflow ownership and entry points

```mermaid
flowchart LR
    mod["HYBRID: mod.rs"]:::hybrid
    ir["HYBRID: semantic_ir/mod.rs"]:::hybrid
    assertion_staging["NON-LLM: assertion_staging.rs"]:::det
    codegen_readiness["NON-LLM: codegen_readiness.rs"]:::det
    coverage_audit["NON-LLM: coverage_audit.rs"]:::det
    document_applicability["NON-LLM: document_applicability.rs"]:::det
    document_navigation["NON-LLM: document_navigation.rs"]:::det
    document_relationships["NON-LLM: document_relationships.rs"]:::det
    entity_registry["NON-LLM: entity_registry.rs"]:::det
    extraction_quality["NON-LLM: extraction_quality.rs"]:::det
    llm_structure["NON-LLM: llm_structure.rs"]:::det
    logical_rows["NON-LLM: logical_rows.rs"]:::det
    message_discovery["HYBRID: message_discovery.rs"]:::hybrid
    message_identity["NON-LLM: message_identity.rs"]:::det
    protocol_model["NON-LLM: protocol_model.rs"]:::det
    scope_resolution["NON-LLM: scope_resolution.rs"]:::det
    semantic_evidence["NON-LLM: semantic_evidence.rs"]:::det
    source_grounding_inventory["NON-LLM: source_grounding_inventory.rs"]:::det
    source_tree["NON-LLM: source_tree.rs"]:::det
    structure_inference["NON-LLM: structure_inference.rs"]:::det
    table_context["NON-LLM: table_context.rs"]:::det
    message_semantics["NON-LLM: message_semantics.rs"]:::det
    mod --> assertion_staging
    mod --> codegen_readiness
    mod --> coverage_audit
    mod --> document_applicability
    mod --> document_navigation
    mod --> document_relationships
    mod --> entity_registry
    mod --> extraction_quality
    mod --> llm_structure
    mod --> logical_rows
    mod --> message_discovery
    mod --> message_identity
    mod --> protocol_model
    mod --> scope_resolution
    mod --> semantic_evidence
    mod --> source_grounding_inventory
    mod --> source_tree
    mod --> structure_inference
    mod --> table_context
    mod --> ir
    message_semantics --> mod
    ir --> message_semantics
    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF,stroke-width:1px
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-width:3px,stroke-dasharray:5 3
```

`mod.rs` owns extraction, checkpointing, evidence review and publication orchestration. `message_semantics.rs` is physically local but retains the public `workflows::message_semantics` path. `semantic_ir/mod.rs` owns typed IR construction and task preparation.

## Extraction and evidence dependencies

```mermaid
flowchart LR
    assertion_staging["NON-LLM: assertion_staging.rs"]:::det
    codegen_readiness["NON-LLM: codegen_readiness.rs"]:::det
    coverage_audit["NON-LLM: coverage_audit.rs"]:::det
    document_applicability["NON-LLM: document_applicability.rs"]:::det
    document_navigation["NON-LLM: document_navigation.rs"]:::det
    document_relationships["NON-LLM: document_relationships.rs"]:::det
    entity_registry["NON-LLM: entity_registry.rs"]:::det
    extraction_quality["NON-LLM: extraction_quality.rs"]:::det
    llm_structure["NON-LLM: llm_structure.rs"]:::det
    logical_rows["NON-LLM: logical_rows.rs"]:::det
    message_discovery["HYBRID: message_discovery.rs"]:::hybrid
    message_identity["NON-LLM: message_identity.rs"]:::det
    message_semantics["NON-LLM: message_semantics.rs"]:::det
    protocol_model["NON-LLM: protocol_model.rs"]:::det
    scope_resolution["NON-LLM: scope_resolution.rs"]:::det
    semantic_evidence["NON-LLM: semantic_evidence.rs"]:::det
    source_grounding_inventory["NON-LLM: source_grounding_inventory.rs"]:::det
    source_tree["NON-LLM: source_tree.rs"]:::det
    structure_inference["NON-LLM: structure_inference.rs"]:::det
    table_context["NON-LLM: table_context.rs"]:::det
    assertion_staging --> entity_registry
    document_applicability --> assertion_staging
    document_applicability --> entity_registry
    document_applicability --> logical_rows
    document_navigation --> source_tree
    document_relationships --> assertion_staging
    document_relationships --> document_applicability
    document_relationships --> entity_registry
    document_relationships --> logical_rows
    document_relationships --> semantic_evidence
    entity_registry --> assertion_staging
    entity_registry --> source_tree
    extraction_quality --> mod
    message_identity --> entity_registry
    message_identity --> source_tree
    message_semantics --> mod
    protocol_model --> llm_structure
    protocol_model --> message_identity
    protocol_model --> logical_rows
    scope_resolution --> assertion_staging
    scope_resolution --> entity_registry
    semantic_evidence --> entity_registry
    source_grounding_inventory --> message_identity
    source_grounding_inventory --> source_tree
    structure_inference --> source_tree
    table_context --> source_tree
    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF,stroke-width:1px
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-width:3px,stroke-dasharray:5 3
```

Source tree and logical rows preserve source positions; assertion staging and registry exchange declaration evidence. Applicability and relationship modules construct bounded review inputs and validate returned evidence. The orchestration layer executes model requests. Compatibility diagnostics consume structural and identity observations, not verified wire contracts.

## Semantic IR module ownership

```mermaid
flowchart LR
    ir["HYBRID: semantic_ir/mod.rs"]:::hybrid
    message_batch["NON-LLM: message_batch.rs"]:::det
    message_catalogue["NON-LLM: message_catalogue.rs"]:::det
    message_completion["HYBRID: message_completion.rs"]:::hybrid
    message_formalization["LLM: message_formalization.rs"]:::llm
    indexed["LLM: message_formalization/indexed.rs"]:::llm
    message_framing["LLM: message_framing.rs"]:::llm
    message_identifier["LLM: message_identifier.rs"]:::llm
    message_packet_header["LLM: message_packet_header.rs"]:::llm
    message_packet_integrity["NON-LLM: message_packet_integrity.rs"]:::det
    message_packet_payload["LLM: message_packet_payload.rs"]:::llm
    message_packet_roles["LLM: message_packet_roles.rs"]:::llm
    message_packet_rules["LLM: message_packet_rules.rs"]:::llm
    message_packet_rust["NON-LLM: message_packet_rust.rs"]:::det
    message_projection["NON-LLM: message_projection.rs"]:::det
    message_structured_rust["NON-LLM: message_structured_rust.rs"]:::det
    message_wire["LLM: message_wire.rs"]:::llm
    message_wire_rust["NON-LLM: message_wire_rust.rs"]:::det
    ir --> message_batch
    ir --> message_catalogue
    ir --> message_completion
    ir --> message_formalization
    ir --> message_framing
    ir --> message_identifier
    ir --> message_packet_header
    ir --> message_packet_integrity
    ir --> message_packet_payload
    ir --> message_packet_roles
    ir --> message_packet_rules
    ir --> message_packet_rust
    ir --> message_projection
    ir --> message_structured_rust
    ir --> message_wire
    ir --> message_wire_rust
    message_formalization --> indexed
    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF,stroke-width:1px
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-width:3px,stroke-dasharray:5 3
```

## Completion and formalization dependencies

Completion owns stage ordering, attempt outcomes, checkpoint publication
and selective invalidation. The framing offer retrieves original source
positions and parses finite literal grammar alternatives, including
observations from partially recoverable rules. The wire offer fingerprints
the typed prerequisites required for text and packet interpretation. A local
text use review consumes shared syntax and operative authority. Directional
payload preparation and emitter validation remain separate generation
requirements. The selector column review can run before framing and supply
local identity evidence. Indexed and variant refinements can also use local
source independently of text framing when no shared binary format is
admitted. Catalogue authority recovery uses the same logical row
layout as extraction to locate HTML rowspan cells. The identifier offer
constrains recovery to selector column coordinates present in that layout.
When a catalogue row review names text that cannot bind to its original
cell, discovery can ask for one numbered spelling from that cell. The
grammar limits the model to a numbered choice or an unresolved decision.
The framing offer retains validated property proposals across a malformed
review and submits the same claims and citations for a bounded retry.

```mermaid
flowchart LR
    message_completion["HYBRID: message_completion.rs"]:::hybrid
    message_formalization["HYBRID: message_formalization.rs"]:::hybrid
    indexed["LLM: message_formalization/indexed.rs"]:::llm
    message_identifier["LLM: message_identifier.rs"]:::llm
    message_catalogue["NON-LLM: message_catalogue.rs"]:::det
    message_discovery["HYBRID: message_discovery.rs"]:::hybrid
    entity_registry["NON-LLM: entity_registry.rs"]:::det
    coverage_audit["NON-LLM: coverage_audit.rs"]:::det
    source_tree["NON-LLM: source_tree.rs"]:::det
    message_semantics["NON-LLM: message_semantics.rs"]:::det
    message_framing["HYBRID: message_framing.rs"]:::hybrid
    message_wire["HYBRID: message_wire.rs"]:::hybrid
    message_packet_payload["LLM: message_packet_payload.rs"]:::llm
    message_packet_header["LLM: message_packet_header.rs"]:::llm
    message_packet_roles["LLM: message_packet_roles.rs"]:::llm
    message_packet_rules["LLM: message_packet_rules.rs"]:::llm
    message_wire_rust["NON-LLM: message_wire_rust.rs"]:::det
    message_catalogue --> coverage_audit
    message_catalogue --> source_tree
    message_catalogue --> message_formalization
    message_completion --> message_semantics
    message_completion --> message_identifier
    message_completion --> message_catalogue
    message_completion --> message_framing
    message_completion --> message_wire
    message_completion --> message_packet_payload
    message_completion --> message_packet_header
    message_completion --> message_packet_roles
    message_completion --> message_packet_rules
    message_completion --> message_wire_rust
    message_completion --> message_formalization
    message_formalization --> message_semantics
    message_formalization --> message_identifier
    message_formalization --> entity_registry
    message_formalization --> message_discovery
    message_formalization --> message_wire
    message_formalization --> indexed
    indexed --> message_semantics
    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF,stroke-width:1px
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-width:3px,stroke-dasharray:5 3
```

## Projection and deterministic generation dependencies

```mermaid
flowchart LR
    message_batch["NON-LLM: message_batch.rs"]:::det
    message_semantics["NON-LLM: message_semantics.rs"]:::det
    message_catalogue["NON-LLM: message_catalogue.rs"]:::det
    message_formalization["LLM: message_formalization.rs"]:::llm
    message_wire_rust["NON-LLM: message_wire_rust.rs"]:::det
    message_packet_rust["NON-LLM: message_packet_rust.rs"]:::det
    message_packet_roles["LLM: message_packet_roles.rs"]:::llm
    message_identifier["LLM: message_identifier.rs"]:::llm
    message_framing["LLM: message_framing.rs"]:::llm
    message_packet_header["LLM: message_packet_header.rs"]:::llm
    message_packet_payload["LLM: message_packet_payload.rs"]:::llm
    message_packet_integrity["NON-LLM: message_packet_integrity.rs"]:::det
    message_packet_rules["LLM: message_packet_rules.rs"]:::llm
    message_wire["LLM: message_wire.rs"]:::llm
    message_projection["NON-LLM: message_projection.rs"]:::det
    message_structured_rust["NON-LLM: message_structured_rust.rs"]:::det
    message_batch --> message_semantics
    message_batch --> message_catalogue
    message_batch --> message_formalization
    message_batch --> message_wire_rust
    message_batch --> message_packet_rust
    message_batch --> message_packet_roles
    message_batch --> message_identifier
    message_framing --> message_semantics
    message_packet_header --> message_semantics
    message_packet_header --> message_packet_payload
    message_packet_integrity --> message_semantics
    message_packet_integrity --> message_wire_rust
    message_packet_integrity --> message_packet_rules
    message_packet_integrity --> message_packet_roles
    message_packet_payload --> message_semantics
    message_packet_payload --> message_formalization
    message_packet_roles --> message_semantics
    message_packet_roles --> message_wire
    message_packet_roles --> message_packet_header
    message_packet_rules --> message_semantics
    message_packet_rules --> message_wire
    message_packet_rules --> message_wire_rust
    message_packet_rules --> message_formalization
    message_packet_rules --> message_packet_header
    message_packet_rust --> message_semantics
    message_packet_rust --> message_identifier
    message_packet_rust --> message_packet_integrity
    message_packet_rust --> message_catalogue
    message_packet_rust --> message_wire_rust
    message_packet_rust --> message_packet_roles
    message_packet_rust --> message_formalization
    message_packet_rust --> message_packet_rules
    message_projection --> message_identifier
    message_projection --> message_semantics
    message_projection --> message_formalization
    message_projection --> message_wire
    message_projection --> message_framing
    message_projection --> message_packet_payload
    message_projection --> message_catalogue
    message_projection --> message_wire_rust
    message_projection --> message_packet_header
    message_projection --> message_packet_roles
    message_projection --> message_packet_rules
    message_projection --> message_packet_integrity
    message_projection --> message_packet_rust
    message_structured_rust --> message_semantics
    message_structured_rust --> message_formalization
    message_wire --> message_semantics
    message_wire --> message_formalization
    message_wire --> message_packet_header
    message_wire --> message_packet_roles
    message_wire --> message_packet_rules
    message_wire --> message_packet_payload
    message_wire --> message_framing
    message_wire_rust --> message_semantics
    message_wire_rust --> message_wire
    message_wire_rust --> message_identifier
    message_wire_rust --> message_framing
    message_wire_rust --> message_formalization
    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF,stroke-width:1px
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-width:3px,stroke-dasharray:5 3
```

## Runtime interaction (not static dependencies)

```mermaid
flowchart TD
    S["NON-LLM: original source and windows"]:::det --> E["LLM: extraction and coverage proposals"]:::llm
    E --> V["NON-LLM: evidence staging and source checks"]:::det
    V --> R["HYBRID: identity, applicability and relationship review"]:::hybrid
    R --> I["NON-LLM: typed Semantic IR and checkpoint"]:::det
    I --> Q{"NON-LLM: extraction-only or document-wide?"}:::det
    Q -->|extraction-only| P["NON-LLM: reviewed JSON publication"]:::det
    Q -->|document-wide| C["HYBRID: bounded message completion"]:::hybrid
    C --> F["LLM: source-backed formalization"]:::llm
    F --> C
    C --> A["NON-LLM: scope readiness and assurance checks"]:::det
    A -->|ready and supported| G["NON-LLM: Rust emitters and manifest"]:::det
    A -->|blocked| B["NON-LLM: blockers and evidence"]:::det
    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF,stroke-width:1px
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-width:3px,stroke-dasharray:5 3
```

The default document-wide path uses model-supported facts with source validation. The manifest records independent verification separately. `--extract-only` selects the legacy extraction/publication path. `--no-codegen` completes the IR and publishes the JSON master. Bare identity replay also publishes the master and qualified Rust output. Use `--graph-only` during identity replay for diagnostic graph output alone. See [task guide](tasks/extract_message_tables/README.md) and [Semantic IR](semantic_ir.md).
