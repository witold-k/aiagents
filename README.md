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
    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px
    classDef det fill:#1756A9,stroke:#0B2545,color:#FFFFFF
    classDef hybrid fill:#404040,stroke:#111827,color:#FFFFFF,stroke-width:3px,stroke-dasharray:5 3
    class C,L det
    class P,R,B,I hybrid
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

- [Documentation map](docs/README.md) — guides, diagrams, task prompts and historical reports
- [Quickstart](QUICKSTART.md) — installation and first run
- [Configuration](docs/README_CONFIG.md) — settings and file-access rules
- [Tasks](docs/tasks/README.md) — one README per task, including maturity and scope
- [Architecture diagrams](docs/architecture_diagrams.md) — workflow diagrams separated by topic
- [Runtime repair / BLT](docs/blt_execute.md) — build, lint, test and repair
- [On-demand source context](docs/reviews/on_demand_source_context.md) — request captures and compatibility checks
- [Source-context CI repair](docs/reviews/source_context_ci_repair.md) — diagnostic source lookup with colored Cargo output
- [Chunked extraction](docs/chunked_transform.md) — protocol facts, provenance and limitations
- [Semantic IR](docs/semantic_ir.md) — versioned graph, source evidence and verification status
- [Autonomous semantic recovery and qualification](docs/reviews/autonomous_semantic_recovery.md)
- [AIAGENTS9 end-to-end wire generation](docs/reviews/end_to_end_message_generation9.md) — readiness, deterministic Rust and independent verification
- [Binary packet contract](docs/reviews/binary_packet_contract9.md) — header roles, packet constraints and readiness results
- [AIAGENTS8 semantic consolidation](docs/reviews/semantic_message_consolidation8.md) — corrected request and response payloads, canonical ownership review and Rust verification
- [AIAGENTS4 post-merge review](docs/reviews/aiagents4_post_merge.md) — merged prototype, known semantic defects and next steps
- [AIAGENTS7 automatic formalization](docs/reviews/automated_message_semantics7.md) — schema-4 payload/behaviour facts and independently verified Rust
- [Message implementation readiness](docs/reviews/implementation_ready_message_model.md) — OpenAMIP and OpenBMIP Rust experiments
- [Extraction quality criteria](docs/extraction-quality-audit.md) — protocol-neutral acceptance tests and failure modes
- [Scoped source context and selective proposals](docs/reviews/hybrid_source_context.md) — independent field review and grouped qualification
- [Runtime tests](runtests/README.md) — fixtures and local results
- [TODO](TODO.md) — pending work
- [Current status and metrics](docs/current_status.md) — dated checkpoint numbers, readiness and pipeline graphs
- [Detailed status and historical results](docs/project_status_history.md) — experimental metrics and design history

## Example

Source workflows include explicitly selected files and available project or
workspace `AGENTS.md` instructions. Repair uses bounded excerpts from exact
compiler diagnostic locations. Use `load_file_part` for a known path,
`load_file_by_symbol` for a declaration whose path is unknown, or `list_dir`
with a specific directory and an optional filename prefix.

```sh
aifix -l rust -t fix_code -m "Keep the constructor private and update the tests." -f "$(pwd)"
```

Use `-m` for additional literal task instructions; place it before `-a/--args`, which consumes remaining arguments.

## Task catalog

| Task | Purpose |
| --- | --- |
| [`analyze`](docs/tasks/analyze/README.md) | Analysis |
| [`build`](docs/tasks/build/README.md) | Build |
| [`extract_message_tables`](docs/tasks/extract_message_tables/README.md) | Source-grounded document assertions and entities |
| [`fix_code`](docs/tasks/fix_code/README.md) | Code repair |
| [`gen_code`](docs/tasks/gen_code/README.md) | Code generation |
| [`release_doc`](docs/tasks/release_doc/README.md) | Release notes, technical review and optional validation/revision |
| [`review_code`](docs/tasks/review_code/README.md) | Code review |
| [`review_doc`](docs/tasks/review_doc/README.md) | Document review |
| [`setup_build`](docs/tasks/setup_build/README.md) | Build setup |
| [`transpile_code`](docs/tasks/transpile_code/README.md) | Project translation |
| [`write_block_doc`](docs/tasks/write_block_doc/README.md) | Type/block documentation |
| [`write_item_doc`](docs/tasks/write_item_doc/README.md) | Item documentation |
| [`write_module_doc`](docs/tasks/write_module_doc/README.md) | Module documentation |
| [`write_test_code`](docs/tasks/write_test_code/README.md) | Test generation |

## Current implementation

The existing `aifix` runtime provides build/lint/test repair, documentation
tasks and experimental source-grounded document extraction. Task selection
does not imply a complete implementation; consult the [task maturity index](docs/tasks/README.md).

The extraction workflow preserves original source spans, declarations,
assertions, applicability, qualifications and relationships in a versioned
Semantic IR. The normal workflow indexes source-backed message candidates
by registry identity. It can optionally formalize wire discriminators and,
without a reviewed sidecar, typed framing, payload contracts, parameters
and bounded behaviour rules. Automatic facts stay `model_supported` with
exact evidence. An explicit canonical review can bind independently checked
facts to the same message identities. Task preparation requires opt-in for
model-supported facts and blocks profiles whose required semantics are missing.
[Semantic IR and message task preparation](docs/semantic_ir.md#automatic-message-formalization)

The scoped generation profiles produce standalone Rust for fixed-header request
packets, correlated current-version successful replies, bounded escaped stream
frames and source-defined text layouts. Text scopes can include mixed
positional and named fields, indexed keys and disjoint payload alternatives.
Preparation reports the selected scope,
source assurance, dependency roots, generator capabilities and caller
responsibilities. Use `--assess-ir PROFILE SOURCE IR MESSAGE_ID` to see which
requirements resolve. The `complete_message` profile retains the full-wire gate.
[Scoped wire generation](docs/semantic_ir.md#scoped-wire-generation)

```sh
aifix -t extract_message_tables -a document.md

# Extraction and graph diagnostics
aifix -t extract_message_tables -a document.md --extract-only
# Replay a completed checkpoint
AIFIX_IDENTITY_REPLAY=1 aifix -t extract_message_tables -a document.md
aifix_message_context --inspect-ir document.md coverage-audit.json.semantic-ir.json
```

By default, document-wide generation uses `generated/` and admits source-validated model-supported facts. Use `--document-wide DIRECTORY` to change the destination, `--reviewed-only` to restrict assurance, or `--no-codegen` to complete the IR without publishing Rust.

Completion follows newly supported local prerequisites within its call and time budgets. An explicit `--message-passes` caps the number of passes. See the [completion budgets and online continuation procedure](docs/reviews/semantic_consistency_and_convergence.md#next-local-run).

Failure-specific recovery, real provider measurements and the matched production continuation are documented in the [adaptive semantic recovery qualification](docs/reviews/adaptive_semantic_recovery.md).

The default extractor also writes a source inventory beside the coverage audit as
`*.source-plan.json`. It links original catalogue cells, uncertain occurrences,
missing declarations, reviewed alternatives and remaining property gaps to the
validated message identities. If several declarations share a spelling, the
planner uses an example for focused review only when its section identifies a
single occurrence. The audit retains the locations of ambiguous examples.
Supplemental field-unit evidence must match at least two distinct field labels
in the primary definition. Each matching explanation retains its source span.
The per-message JSON master supplies the input to
generation. [Source-driven qualification](docs/reviews/source_driven_semantic_completeness.md)

On a compatible online continuation the scheduler rechecks open semantic
properties against the current evidence and their dependencies. An incomplete
message can retain independently supported fields, time references and closed
value domains. The completion report records the remaining obligations, attempted
strategies, source cells and reason for stopping. A fixed point can still contain
unsupported layouts, disputed declarations or rejected field interpretations.
The revision F qualification includes a matched continuation from nine to eleven
verified identities and a separate fresh production run.
[Obligation-driven semantic completeness](docs/reviews/obligation_driven_semantic_completeness.md)

A compatible online continuation can reconsider a rejected indexed binding using
its spelling, extent and referenced configuration. It can correct the unit and
sender presence of an existing positional operand while retaining the operand's
identity and original witnesses. The per-message completion audit records each
scoped decision, its evidence and whether the current invocation used the
provider. The [reliable recovery qualification](docs/reviews/reliable_semantic_recovery.md)
includes exact-input comparisons and instructions for continuing a saved run.

After a rejected payload count repair, the completion workflow can review the
primary and optional keys against both original source columns. It separately
reviews an incomplete named operand's epoch unit when its definition and wire
slot agree. A malformed indexed-member citation has a bounded retry. For a
continued catalogue row, the workflow can re-review an identifier when the
adverse finding cited another cell of that row. A separate review can confirm
integer semantics for an exact set of already supported numeric spellings
with source-backed labels. The original decisions and
the evidence supporting each new review remain available in the checkpoint.
[Production codec recovery](docs/reviews/production_codec_recovery.md)

The [Revision F information-loss audit](docs/reviews/revision_f_document_loss.md) traces original field and message witnesses through actual Qwen requests, decisions, saved readers and wire checks. It includes a reproducible offline trace and the default documented-integer-interval behavior.

The ordinary JSON master also retains independently established field
properties for incomplete messages. A documented field property carries an
exact binding, source evidence and any original condition. The audit
`*.field-property-review.json` inventories typed bindings, earlier review
decisions and separately supported properties. Both standalone readers check
the original proof again. Generation still requires a verified contract.
[Field property verification and Qwen qualification](docs/reviews/field_property_verification.md)

The paired catalogue qualification recovered five additional supported field facets and measured a remaining cross-occurrence citation error on independent inputs. [Catalogue and property results](docs/reviews/catalogue_and_properties.md)

The initial extraction qualification compares source-fragment citations,
paragraph and table context, and structured response layouts using isolated
model receipts. It measures extraction, grounding, production admission and
executable verification at their respective boundaries.
[Initial extraction experiments](docs/reviews/initial_semantic_extraction_experiments.md)

The JSON master can retain an explicitly documented measurement for a named
field while its typed domain is unresolved. The original description and wire
key must belong to the same operative row. When a named wire definition and
its owned continuation rows agree on a complete set of case-sensitive
literals, the master can also retain the original value descriptions.
Admission of a new typed enumeration still requires independent review of its
binding, presence and domain. Reporting-interval relationships use the exact
operative declarations and the controlling field’s source witnesses.
[Revision F semantic loss qualification](docs/reviews/semantic_information_loss.md)

The ordinary JSON publisher can retain the first named assignment in an
explicitly attributed minimum format. The `documented_frame_selector` record
identifies that occurrence by its original evidence. Its value has no implied
presence, exhaustive domain or global count. Competing selector lists and a
finite payload bound contradicted by a documented minimum are published as
conflicts. The source validator reconstructs the witnesses on read. A projected
Semantic IR containing this new fact uses schema 19. Existing compatible
checkpoints can be resumed directly.

When an aggregate field proposal exceeds its review limit, the individual
workflow can still review distinct positions in the original counted operand
column. A documented field unit can survive independently of wire readiness.
A one-off response on omission requires a matching, case-sensitive report
relationship and corroboration in the request definition and the named key’s
own description. The [field-condition qualification](docs/reviews/semantic_field_conditions.md)
covers the resulting JSON, executable sender and receiver behavior, and
portable interruption and replay histories.

When a document has complete outgoing payloads and shared text framing but no
generated scopes, the completion report identifies the missing shared syntax
review or local applicability decisions and lists the affected declarations.
[Wire applicability qualification](docs/reviews/wire_applicability.md)

Document-wide runs publish the JSON master under `<stem>_messages-json-ir`
before Rust generation. Its manifest identifies an immutable snapshot with the
validated Semantic IR, one JSON file per projected identity, the original
source as a JSON string, and the generation policy. Incomplete and conflicting
identities remain in the collection. `--no-codegen` publishes the master without
Rust. Analysis-only and graph-only emit the diagnostic IR and reports, while
the legacy assertion exporter remains available with `--extract-only`.

Generate Rust from a copied collection without the original document file,
an extraction checkpoint, or a model server.

```sh
aifix_message_context --generate-from-json document_messages-json-ir/manifest.json --output generated
aifix_message_context --generate-from-json document_messages-json-ir/manifest.json --message B --output generated-B
```

Select a single message by stable identity or an unambiguous exact-case name.
The importer checks the manifest, original-source fingerprint, IR, and every
message file before using the persisted policy to generate and verify Rust.

After a successful run, use the directory named by `cargo_crate.path` in the
batch manifest as a Cargo path dependency. Its README gives the package name,
import paths and a tested construction example. `messages` exposes the typed
application API. Binary request and reply codecs are grouped under each message.
`runtime` holds shared numeric types and errors. A `transport` module appears
when its framing contract passes verification.

```sh
crate=$(jq -er '.cargo_crate.path' generated/manifest.json)
cargo test --manifest-path "generated/$crate/Cargo.toml" --offline --locked \
  --target-dir target/generated-protocol-check --all-targets
```

Every verified scope has a persistent integration test. The crate's
`generation.json` links wire identities and evidence to the exact formatted
source, executable tests and file fingerprints. Generation runs strict Clippy,
debug and release tests, rustdoc consumer examples and an external Cargo
path-dependency test before publishing. See the review for the matched
qualification results. [Typed Rust generation review](docs/reviews/generalized_typed_rust_codegen.md)

The individual `--generate-*-rust` commands still print a self-contained Rust
module. They also publish the JSON master, batch manifest, and verified package
under `generated/`. Use `--output DIRECTORY` to choose their destination.

`--catalogue-tables N` overrides `AIFIX_MESSAGE_DISCOVERY_TABLE_LIMIT`. Without
either limit, discovery can reach all structural tables within its call and
time budgets. A table limit of zero disables discovery.
Live continuation resumes unfinished catalogue reviews from the checkpoint,
reusing exact completed requests and keeping inference exhaustion separate from
a negative classification. Coverage signals prioritize remaining source regions.
Local completion considers shared prerequisites first, prioritizes actionable
authority and payload gaps, and gives less-served identities the next local
turn. An interrupted round retains bounded exact-request responses so the next
run can advance without repeating completed substeps.
If the provider disconnects during catalogue review or semantic completion,
the workflow publishes the validated partial JSON master and returns the
request error. Completion reports are included in the Rust manifest and
written to the audit sidecar when Rust generation is disabled or analysis-only
mode is used.
The shared text framing summary reports short-message, trailing-field and
comment-body policies under `receive_policies`, with the admitted syntax
evidence and the shared syntax review's disposition when available.
If an independent grammar review preserves the sending syntax after a
receive-policy rejection, completion can review the missing policy separately
against the original recipient prose. Each proposal is constrained to one
policy and numbered citations. A supported policy is retained even
when the other is unresolved. The completion report records the distinct
strategy under `receive_rule:trailing_fields` or `receive_rule:short_message`.
`AIFIX_OFFLINE_REPLAY=1` with `AIFIX_IDENTITY_REPLAY=1` overrides inherited
inference flags and uses only saved extraction and semantic evidence.

Document-wide generation discovers targets from the source-backed message
index and exports typed facts in the Semantic IR. Shared text framing can be
completed from original document evidence before local message identity is
resolved. Bounded recovery can request individual framing properties after
an invalid joint reply, retry a malformed review with constrained JSON, and
reconsider tokens assigned to incompatible framing roles. Literal grammar
analysis retains recognizable alternatives from a damaged production and
reports unresolved separator coverage. For an isolated BNF or EBNF
alternative, the parser can diagnose a possible missing opening or closing
quote from Markdown alone. The diagnostic records the original alternative,
the insertion and its source excerpt. The original source and parsed token
set are preserved. A token-only response can trigger
independent recovery when its citations identify one damaged production.
Recovery requires an independently complete rule and preserves both passages
for the shared framing review. Individual framing observations remain in the
checkpoint when another required property is unresolved.

When the original PDF is available, a separate conversion preflight can
restore a dropped opening literal quote from an exact, uniquely anchored
publisher production. It writes a new Markdown file and a provenance JSON
with hashes, PDF page and extracted line, and original and recovered
Markdown byte offsets. The extractor takes that Markdown as its source.

```sh
cargo run --locked --bin aifix_qualify -- recover-bnf document.md publisher.pdf recovered
aifix -t extract_message_tables -a recovered/document.md
```

The preflight uses Poppler's `pdftotext` executable. If the publisher pages
were already extracted, supply UTF-8 text with form-feed page boundaries
through `--publisher-text`. The conversion provenance identifies which
extractor supplied the text.

Authority review uses enclosing headings and unambiguous numbered parent
chains as source context. A rejected selector occurrence is bound to its
exact source anchor so a worked example cannot veto authority at a separate
declaration of the same graph identity.

An operative declaration and admitted shared syntax can establish local text
applicability independently of its payload. The workflow propagates exact
literals from independently reviewed declaration cells when the original
first-field rule establishes their wire role. This covers closed grammar
literals and role-labelled catalogue columns. Case, occurrence authority,
and applicable direction remain part of the proof. Illustrative occurrences
remain visible in the JSON master without competing with normative wire
identities.

The workflow checks complete payload claims against fields and constraints
visible in their original declaration cells and continuations. Named keys,
optional positions, open index evidence, fixed values and omission defaults can reopen
an accepted contract. A narrow repair preserves the old interpretation in
the checkpoint and reassesses dependent facts. Unresolved or conflicting
source obligations remain in the JSON master and block affected payload or
wire scopes. Successful executable verification measures the generated
codec against its wire contract and any explicitly applicable source vectors.

When the receive separator alphabet remains unresolved, a separate source
review can establish an outgoing frame for a payload-free message. The
`text_empty_frame_encoder` scope requires a complete empty payload contract
and a locally applicable text discriminator. It exposes `encode()` and has
no receive API. With verified frame layout, separators, and payload
syntax, `text_frame_encoder` can emit canonical outgoing frames while
receive rules remain unresolved. It uses the same source and assurance
checks for the discriminator, framing, and complete payload contract.
Publication uses local `rustc` to compile and run outgoing encoder checks
derived from those contracts. A scope counts as independently verified
after its wire and field-presence assertions pass. Explicitly valid or canonical
wire frame examples can add independent decoder checks with original source
spans in the manifest. A verification failure leaves the source contract
assessment available and places the generated file in the diagnostic output.
The bidirectional `text_frame_codec` also requires verified comment-body,
missing-field, and trailing-field rules. Checkpoint schema 36 requires a
fresh workspace for earlier checkpoints.

The output directory contains a manifest, a
human-readable coverage report, and a Rust library root for the ready
modules. The manifest reports framing and wire attempt outcomes, source
applicability, scope blockers and the selected assurance and operator policy.
[Document-wide workflow](docs/semantic_ir.md#document-wide-completion-and-generation) ·
[AIAGENTS12 evaluation](docs/reviews/reliable_semantic_completion12.md) ·
[AIAGENTS13 evaluation](docs/reviews/automatic_message_semantic_completeness13.md) ·
[Structure-grounded qualification](docs/reviews/structure_grounded_semantic_completion.md)
When a document has reviewed or model-supported text framing, no generation-ready
message scopes and multiple complete outgoing payloads with unknown text applicability,
the manifest lists the affected owners under `withheld_text_scopes`. The report
identifies the shared syntax review or the missing local binding reviews and
includes the original framing witnesses. The completion stage retries an unanswered
boolean shared syntax audit once with its original criteria and a constrained verdict.

See [extraction task guide](docs/tasks/extract_message_tables/README.md),
[Semantic IR](docs/semantic_ir.md), [current status](docs/current_status.md)
and [implementation readiness](docs/reviews/implementation_ready_message_model.md).
The [historical README snapshot](docs/readme_history_2026-12-05.md)
preserves earlier detailed architecture notes and diagnostic contracts;
use the current technical guides for operational details.

## Rust qualification

The qualification runner uses the repository's Rust toolchain. Build and run it
from the repository root.

```sh
cargo build --locked --bin aifix_qualify
cargo run --locked --bin aifix_qualify -- guard .
```

Use `aifix_qualify replay` for archived model replies, `checkpoint` for offline
round-trips, `matrix` for matched comparisons, and `historical-consumer` for the
independent Cargo oracles. The [qualification review](docs/reviews/rust_qualification.md)
maps the retired commands to their replacements and records the verified inputs.

For private or ignored qualification directories, pass each task-owned root
with `inventory . --scope DIRECTORY`. The output identifies repository
entries and explicit-scope findings. CI uses `guard .` for the working tree.
The [private tooling cleanup review](docs/reviews/rust_only_cleanup.md) records
the scoped inventory and the offline checks for saved review material.

Use `aifix_qualify production-history SNAPSHOT OUTPUT --bin-dir DIR` to qualify
a frozen clean run through saved-master generation, saved-IR publication and
offline checkpoint replay. The report compares verified owners and scope kinds,
published records and generated crate files. `paired-properties` runs the same
source questions and exact witness grading against separate local models.
[Paired production qualification](docs/reviews/paired_production_codec_recovery.md)
Use `aifix_qualify owner-state DOCUMENT OWNER SPELLING OUTPUT --expect SNAPSHOT` to check a case-sensitive owner, its semantic-record witnesses and its verified scopes in an ordinary run. The field, native and fresh response-owner fixtures pin distinct acquisition histories.
The D9 comment correction has an exact reviewed archive reference. Pass
`--reviewed-output tests/qualification/fixtures/paired-production-comment-correction.json`
to check its three regenerated boundaries. [Wire correction and live Qwen results](docs/reviews/live_qwen_production_recovery.md)

Use `aifix_qualify atomic-reference`, `atomic-extract` and `atomic-compare` to
audit source-region coverage and compare proposed values, evidence and ownership
against a frozen reference. The commands write diagnostic reports. See the
[source-first extraction review](docs/reviews/source_first_atomic_extraction.md).
The diagnostic contracts can record pending source intervals and replay exact
receipts. Use `atomic-review-omission` to qualify one staged named default
against the ordinary typed validator and per-message JSON publisher.
The [response recovery review](docs/reviews/source_first_response_recovery.md)
records the live results and includes an offline replay.

Use `atomic-two-stage` to capture a matched interpretation and binding
experiment and `atomic-review-conditions` to review known condition
propositions against original clauses. The replay fixtures and measured
limits are in the [two-stage qualification](docs/reviews/source_first_two_stage_extraction.md).

For an incomplete outgoing payload, a reviewed declaration and a documented
field quantity can span the same continuation rows. The publisher preserves
those original cells under an unresolved finding in the owner's JSON.
`aifix_qualify field-presence-trial` tests whether a model can distinguish
conditional presence from recommendations, omission consequences and
receiver tolerance using those witnesses. [Conditional field qualification](docs/reviews/conditional_obligations.md)

When importing a model-supported conditional parameter, the reader requires
a named key whose presence depends on the value of a parameter belonging to
the same message. It checks the selector dependency and its literal domain.
A source-described operation can remain unresolved with its original
witnesses. The [regression qualification](docs/reviews/conditional_regression_qualification.md)
records the supported selector example, the unresolved timestamp and the limits
of rechecking historical field reviews from a saved IR.

When an oversized outgoing field proposal receives individual positional
reviews, each completed judgment travels with its normalized field, inference
profile and numbered original source occurrences. The saved-IR reader and
standalone master generator check those decisions offline. The owner's JSON
component contains the same decisions. Historical inputs without receipts
retain their original representation. A model's rejection of an unconditional
field leaves the actual conditional policy open.
An extended citation set within an already reviewed occurrence needs an affirmative assessment of the revised field. Replacement citations within that occurrence must still establish its claimed unit. A separate occurrence can support a new assessment. The live review includes the exact two previously admitted inputs, the independent positive controls and both public reader outcomes.
[Claim bindings and source controls](docs/reviews/partial_field_review_binding.md) · [Reader limits and reproduction](docs/reviews/partial_field_regression_qualification.md)

The `structural-binding` and `structural-contrast` qualification commands
replay occurrence choices from captured requests. `structural-owners` limits
owner choices to local occurrences of names from the original catalogue.
`structural-score` checks returned roles against the graded blind properties.
Its optional `--sole-owner-control` measures what changing the owner alone
would do to the original answers. `structural-publication`
checks original source, per-message JSON, verified scopes and generated
packages against an untouched publication. [Experiment and reproduction](docs/reviews/research_guided_structural_binding.md)

## Design and safety

- Prefer deterministic algorithms over LLM calls where practical.
- Treat verbatim source quotations as evidence of text presence, **not** semantic proof.
- File operations use configured access restrictions, but invoked build tools may execute code. Use a container or VM for untrusted projects.
- The project focuses on inspectable workflows and smaller locally hosted models rather than autonomous unsupervised changes.
- Test files live under `tests/`, mirroring the source-module directory hierarchy. See **Test layout** below.

## Workflow source layout

Task-specific implementations now live in dedicated directories under `src/workflows/`. See [ownership rules](src/workflows/README.md) and [message extraction file dependencies](docs/message_extraction_files.md). Physical separation preserves existing Rust module paths; independent service interfaces and enforced dependency boundaries remain future work.

## Test layout

Keep Rust tests separate from production source files while preserving the `src/` → `tests/` module mapping:

- `src/workflows/chunked_transform/source_tree.rs` → `tests/workflows/source_tree_test.rs`
- `src/workflows/chunked_transform/message_identity.rs` → `tests/workflows/message_identity_test.rs` (plus focused `message_identity_*_tests.rs` modules)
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

Apache-2.0 © 2026 Witold Kaminski. See [LICENSE](LICENSE).

Classifier category comparisons normalize ASCII case, whitespace and underscores; original labels and source identifiers remain unchanged. This does not resolve genuine semantic identity conflicts.
