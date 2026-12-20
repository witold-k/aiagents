# Semantic Graph and Semantic IR

See [source-file architecture and dependency diagrams](message_extraction_files.md) for the current physical module layout.

The document workflow exports `<audit-path>.semantic-ir.json` with
`schema_version: 1`. Its default path is
`coverage-audit.json.semantic-ir.json`. Set `AIFIX_COVERAGE_AUDIT_JSON`
to choose the audit prefix. Analysis-only mode and identity replay both
emit the IR. Normal publication also uses the validated graph to select
supported assertions for the existing compatibility projection.

## Construction

The workflow parses original document structure with Simplelexer. Existing
staging, declaration registration, applicability, relationship review and
assertion review supply the semantic records. Rust then projects those
records, validates the graph against the original UTF-8 input and registry,
and atomically replaces the export. Construction and validation make zero
model calls. Identity replay regenerates the projection from recorded
decisions while preserving the original source and checkpoint bytes.

| Top-level field | Meaning |
| --- | --- |
| `schema_version` | Schema version for the IR envelope and graph |
| `document` | Original filename, source byte length and source-only fingerprint |
| `graph.nodes` | Identified records with a `kind` discriminator and kind-specific fields |
| `graph.edges` | Directed references with `from`, `to` and `kind` |

### Nodes and edges

| Node kinds | Data and outgoing links |
| --- | --- |
| `document_scope`, `section`, `block` | Original outline, byte ranges, and structural `contains` links |
| `table`, `logical_row`, `physical_row`, `cell` | Original grid, logical-row status, grid coordinates, spans and row/cell evidence |
| `entity`, `declaration` | Registry identity and `entity_declaration` membership. Declaration alternatives preserve categories, names, aliases, original declaration evidence, and conflicts |
| `staged_assertion`, `rejected_assertion` | Extracted occurrences, proposed scope, retrieval and review outcomes, or the rejection reason for an unusable extraction record |
| `assertion` | Resolved applicability, semantic assessment, source role, qualification completeness, evidence, and qualification links |
| `relationship` | Reviewed status, directional predicate and qualification completeness, or unresolved hypotheses and candidate endpoints |
| `equivalence` | Separate reviewed equivalence outcome and original declaration endpoints |
| `qualification` | Typed natural-language interpretation and review status with original evidence |
| `evidence` | Original half-open UTF-8 byte `span` and exact `quote` |

`contains` describes document layout. `interpretation` links a staged
occurrence to its consolidated assertion. `applicability` identifies an
entity or structural scope and carries a `verified` Boolean.
`candidate_declaration`, `source_candidate`, and `target_candidate`
retain alternatives. `reviewed_applicability_declaration` records a
selection from independent applicability review. Only successfully
reviewed relationships emit `relationship_source` and
`relationship_target` entity links. Their selected occurrence endpoints
are `source_declaration` and `target_declaration`. `staged_occurrence`
preserves the relationship proposal's originating assertions.
`equivalence_source` and `equivalence_target` link independently reviewed
declarations. Ordinary relationship and structure edges imply neither
equivalence nor transitive semantic predicates.

Each evidence edge supplies a role. Multiple edges can share the same
evidence ID, and the same exact wording at distinct source offsets retains
distinct IDs. A multi-span proof links each fragment separately. Operative
proof, declaration proof, table rows, cells, mentions, and qualification
evidence retain separate roles. Names and aliases refer to their own
original evidence nodes. Cell edges preserve the original grid and
physical locations even when an explicit rowspan covers several rows.

### Status guarantees

| Record and status | Guarantee |
| --- | --- |
| Staged `extracted` | A statement was staged, but an original-source locator could not be validated for the export |
| Staged `structurally_validated` | An exact original-source occurrence is available and no exported interpretation was linked |
| Staged `applicability_resolved` | An exact occurrence maps to a typed assertion target |
| Staged `unresolved` or `conflicting` | The occurrence and explicit scope issue remain, with candidate declarations when available |
| Assertion `resolved` | A typed target exists and independent semantic review is pending |
| Assertion `supported` | The saved review accepted current scope and full semantic support, and its selected source proof still binds |
| Assertion `partially_supported` | The review retained some semantic support while withholding the complete interpretation |
| Assertion `unsupported` or `contradicted` | The reviewer explicitly withheld support or judged the cited source to contradict the claim |
| Assertion `unresolved` | The recorded decision withheld technical support. Inspect `assessed_verdict`, `reviewed_scope`, `content_role`, and the evidence to distinguish authority, applicability, and factual uncertainty |
| Relationship `supported` | The reviewed directional predicate binds to both declared endpoints and original operative evidence |
| Other relationship statuses | Preserve candidate, ineligible, partial, unsupported, conflicting, contradicted, ambiguous, insufficient-evidence, and invalid-evidence outcomes |

An assertion's `assessed_verdict` records the review's factual judgment.
`reviewed_scope` records its separate applicability decision and
`content_role` records source authority. The `supported` status and
`applicability.verified` edge require a bound technical interpretation
eligible for projection. Legal, administrative, historical, informative,
and illustrative excerpts stay available with their factual assessment,
role, applicability decision, and original evidence. Their factual verdict
can be `fully_supported` while the technical projection withholds them.

Assertions and relationships share these qualification completeness states.

| Completeness | Meaning |
| --- | --- |
| `verified_absence` | The reviewer explicitly attested absence of material qualifications |
| `verified_explicit` | The review recorded typed qualifications with source-bound interpretations |
| `source_only` | Restrictions remain in source wording and the review withheld complete typed interpretation |
| `incomplete` | The review identified an omission or the extra evidence cites a restriction with no matching typed qualification |
| `unresolved` | The completeness decision is missing, ambiguous, or lacks a supported interpretation |
| `unassessed` | A historical checkpoint lacks the explicit completeness decision |

An empty array from a new review leaves completeness unresolved unless
the review separately and explicitly attests absence. Missing completeness
withholds full technical support. Partial relationships can carry the
candidate predicate and exact restriction evidence while withholding
verified endpoint links. Qualifications use plain-language interpretations.
A wrong quote fragment index can be recovered only when the exact quote
identifies one original range across the supplied fragments. An assertion's
pre-bound primary occurrence supplies initial proof and the reviewer can
cite each required additional fragment separately. These are model review outcomes
for individual interpretations. In particular, `verified_absence` is an
attestation, not an independently proven absence of conditions. Known
false attestations and source-role errors are documented in the
[post-merge review](reviews/aiagents4_post_merge.md). Legacy supported
records may retain `unassessed` completeness during read-only replay;
consumers must not treat that status as a current qualification review. Graph integrity checks cover the
representations and references, while semantic coverage depends on the
quality and completeness of the review.

### Provenance, stability and validation

Entity and declaration IDs reuse registry byte offsets in separate
namespaces. A reviewed equivalence group uses its earliest declaration
offset as its entity ID. Evidence IDs use original start and end byte
offsets. Structure uses the original offsets and physical grid coordinates.
Staged IDs reuse checkpoint occurrence identities. Resolved assertions and
relationship reviews use deterministic indices in their recorded groups.
Qualification IDs identify a specific typed entry under its owner.
Deterministic ordering uses these namespaced IDs and sorted edge tuples.

All IDs are scoped to one original document snapshot and its recorded
interpretation. Original positions remain repeatable for identical source
bytes. Regrouping recorded interpretations can change review indices.
Document revisions, source edits, and independent extractions may change
IDs. The source fingerprint is the existing deterministic FNV-derived
fingerprint applied to source bytes alone. It detects accidental snapshot
changes and carries no cryptographic guarantee. The filename is provenance
and does not enter entity identity.

Validation checks schema and snapshot identity, node uniqueness, endpoint
types and presence, exact original quotations and UTF-8 spans, structural
parents, exact declaration and alias evidence, registry membership,
selected applicability, and supported predicate evidence. Unresolved
candidates can have absent semantic endpoints. Missing endpoints on
emitted edges fail validation. A graph validation failure fails the
workflow before publication.

Schema 34 checkpoints from the lossless staging milestone and the
first consolidated IR implementation can be opened in read-only identity
replay with their corresponding exact source and review fingerprints.
Resume and fresh inference use the current review fingerprint. Earlier
checkpoint schemas require a fresh run in a separate workspace.

The checkpoint stores an explicit `empty_text_outbound_framing` finding when a
source review confirms the outgoing encoding and a delimiter for
payload-free messages while separator coverage is unresolved. The
`text_empty_frame_encoder` profile also requires source-supported local
selector applicability and complete ownership of an empty payload. The
lowering is limited to alphanumeric ASCII selectors and emits a byte encoder.
The full frame codec retains its original receive requirements. A newly
admitted full framing definition supersedes the limited finding and
invalidates only its wire dependents.
Schema 36 binds a negative discriminator authority assessment to the
original evidence occurrence. Local review can exclude that occurrence
while reviewing another declaration already linked to the same entity.
Numbered heading prefixes can restore review context when conversion
flattened the hierarchy. Headings provide context for the role review.


Relationship completeness and partial proof fields are additive. The
graph shape is substantively shared by Semantic IR schemas 1 through 4. The
compatibility manifest and per-target specification versions remain 3 and 2.
Raw review
responses for the assertion pipeline stay in checkpoint and review diagnostics.

### Read supported records and their evidence

```sh
jq '
  .graph as $graph
  | ($graph.nodes | INDEX(.id)) as $nodes
  | $graph.nodes[]
  | select(.kind == "assertion" and .status == "supported")
  | . as $assertion
  | {statement, applicability, qualification_completeness,
     evidence: [$graph.edges[]
       | select(.from == $assertion.id and .kind == "evidence")
       | {role, span: $nodes[.to].span, quote: $nodes[.to].quote}]}
' coverage-audit.json.semantic-ir.json
```

The [cooling equipment fixture](../tests/workflows/fixtures/cooling-rack.md)
exercises a supported 12 L capacity, a contradicted 30 L interpretation,
a qualified prohibition and two distinct components named `Valve`.
The relationship candidate retains both possible endpoints.

## Reviewed message semantics

Set `AIFIX_MESSAGE_REVIEW_JSON` to an explicit review file. The file's
`schema_version` selects legacy standalone review (version 1, exported as
IR schema 2) or canonical review (version 2, exported as IR schema 4).
Replay with identical inputs binds the same evidence and orders the
records deterministically. The context CLI accepts legacy review files
directly and accepts canonical reviews through a validated IR export.

```sh
aifix_message_context --ir document.md audit.json.semantic-ir.json message_semantic:rule
```

Both review files use the existing source-only `source_fingerprint`,
a map of exact evidence:<start>:<end> fragments, and a map of
message_semantic:<id> records. The exporter checks the fingerprint, UTF-8 byte
ranges and quotes, then reuses or inserts the matching graph evidence nodes.
An IR record carries the evidence IDs. Record IDs are assigned by the reviewer
and scoped to the source snapshot. The requires field holds record IDs for
message references and prerequisites. Task preparation walks this dependency
closure in stable order and preserves semantic and evidence identifiers. The
typed record is shared between the IR exporter and task preparation.

| Finding | Evidence and consequence |
| --- | --- |
| reviewed | Exact evidence and a typed fact |
| absent | Evidence-backed review of absence |
| not_applicable | Evidence-backed finding that the aspect is inapplicable |
| missing | Required aspect has no recorded resolution. Blocks task preparation. |
| unknown | Review issue and any available evidence. Blocks task preparation. |
| unsupported_assumption | The proposed assumption lacks source support. A citation records the scope of the judgment. Blocks task preparation. |
| implementation_decision | The source delegates a decision. A citation records the scope of the finding. Blocks preparation until the task supplies a policy. |
| conflicting | Review issue and at least two distinct fragments. Blocks a task requiring this record. |

Facts cover message identifiers and roles, framing, positional and keyed
bindings, required and optional presence, typed conditional presence,
cardinality, enumerations, relationships, and requirements. A requirement
explicitly gives unconditional or when-predicate applicability. A typed
predicate can name a parameter or a runtime context value. Compound
predicates use nonempty all and any lists. Conditional presence specifies the
other branch explicitly. Context keys name inputs for a bounded task.

Exact binding validates provenance. Source authority, entailment, and policy
choices require review. The automatic assertion and relationship verifiers
still export their original judgments, including unresolved candidates.
Reviews explicitly declare dependencies. A task requests an unknown or
conflicting record when that aspect matters. Closure validation checks the
declared prerequisites.

For a canonical review, use `message_semantic:entity:<offset>` for an
outgoing structural subject and `message_semantic:response:entity:<offset>`
for a successful response subject. Each subject must reference its exact
projected declarations. A reviewed `<subject>:operative` record must cite
a declaration and identify the bounded occurrence supplying the facts.
Additional facts depend on the operative record and cite exact original
excerpts or subspans within the cited occurrence's offered source context.
A reviewed relationship may reference a second validated canonical
subject. A reviewed payload contract must pass the same exhaustive
cardinality, uniqueness and binding checks as an automatic contract.
Independently reviewed facts for a subject take precedence when that
direction also has a saved automatic review. The checkpoint retains the
original automatic findings. A relationship destination with only a
structural subject can still receive its own automatic facts.

```sh
AIFIX_IDENTITY_REPLAY=1 AIFIX_MESSAGE_REVIEW_JSON=review.json \
  aifix -t extract_message_tables -a document.md
aifix_message_context --prepare-ir payload document.md coverage-audit.json.semantic-ir.json entity:123
```

See the [AIAGENTS5 evaluation](reviews/implementation_ready_message_model.md)
and the [Rust experiment](https://github.com/witold-k/aiagents/tree/12ec7c9dfd6f750233e1ddcddf3792ae76250951/experiments/message_model/README.md).

## Automatic message projection

Schema 3 adds `message_index` when the declaration registry contains
message-category candidates. Enabled by default, it uses existing entity IDs
and falls back to occurrence-specific declaration IDs for unresolved
identities. The index references declaration, assertion, relationship and
candidate graph nodes. It retains separate identities with the same spelling.
A resolved identity means registry membership. Category, wire meaning, and
implementation applicability need their own evidence. Exact names and
aliases are read from their original declaration nodes.

`AIFIX_MESSAGE_IDENTIFIER_LIMIT=N` enables up to N new discriminator reviews
on a fresh or normal resumed run. The default limit is zero. Each review
uses a bounded set of declaration and applicable assertion evidence,
including original table rows, cell positions, nearby headings and
qualifier excerpts when available. It first requests one exact text token
or non-negative integer code. A second request checks current source
authority and wire meaning. Table findings require a unique same-column
heading witness. A separate authority check runs when a table cell lacks
corroborating operative proof on a supported graph assertion. A text token from a table must equal a declared name or established
alias byte for byte. Unsupported or incomplete proposals retain a reason.
The resulting `model_supported` finding records the selected source token,
literal value, and evidence IDs. It carries a model assessment of the
source, with accuracy measured separately in corpus evaluation.

The workflow saves attempted outcomes in an optional schema 34 checkpoint
field, keyed by projected identity and fingerprinted interpretation context.
Identity replay uses compatible saved findings and makes no requests for
this stage. A stale context withholds the saved finding. Exports with no
projected candidates remain schema 1. Set
`AIFIX_PROJECT_MESSAGE_SEMANTICS=0` for schema 1 compatibility.
`AIFIX_MESSAGE_REVIEW_JSON` can attach a canonical review to projected messages.

```sh
AIFIX_MESSAGE_IDENTIFIER_LIMIT=16 aifix -t extract_message_tables -a document.md
jq -r '.message_index | keys[]' audit.json.semantic-ir.json
aifix_message_context --assess-ir wire document.md audit.json.semantic-ir.json entity:123
aifix_message_context --prepare-ir discriminator document.md audit.json.semantic-ir.json entity:123
```

Profiles are `identity`, `discriminator`, `framing`, `framed_payload`,
`payload`, `response_payload`, `empty_wire_payload` and `behavior`.
Assessment reports each profile's required aspects and their statuses with
a graph slice. Preparation exits with a blocking diagnostic for a missing,
unresolved or conflicting aspect. The discriminator profile covers a
single wire literal and makes no claim about framing or implementation of
the message. Payload, wire and behavior profiles reserve distinct
requirements for bindings, value domains, constraints, timing, state and
error behavior. Document-wide rules and relationships can remain elsewhere
in the graph even when the index has no verified applicability link.

## Document-wide completion and generation

```sh
aifix -t extract_message_tables -a document.md
```

The document-wide mode builds the same extraction graph and message index
as extraction-only mode. On a fresh extraction it runs bounded original
catalogue review. It considers shared framing, syntax and packet contracts
even when no local identity is eligible for completion, then examines the
indexed entities for typed payload and application
bindings. Local identity, operative source authority, discriminator and
generator support remain separate checks. The local shared text use stage
requires the operative definition and shared syntax. It can record a binding
while the directional payload is incomplete. Reviewed catalogue columns can
supply typed selectors before the document framing contract is complete. An
exact typed selector inside the selected original declaration can supply the
applicability candidate. Its independent applicability audit still runs.
Local indexed and variant review can continue without verified text framing
when a shared binary format is unavailable. The resulting directional
payload cannot authorize generation without its wire prerequisites. Legacy checkpointed bindings
can retain their original payload dependencies on replay. Existing
checkpoints contribute compatible saved formalization results. A documented source conflict, an
ambiguous selector or an unsupported payload leaves the affected scope
blocked.

Catalogue review decisions are checkpointed against the exact bounded request
and inference profile. An interrupted request stays pending, with its source
table span and request fingerprint. Explicit non-message decisions and
malformed replies have distinct diagnostics. Live continuation reuses the
completed decisions, advances the table window, and prioritizes suspicious
regions identified by the original-source coverage audit. The original
assertion ownership registry remains stable when new compatible catalogue
anchors are added to the validated IR. Competing original spellings are
retained as conflicting source candidates in the IR. Repeated leading rows need a separate
occurrence-specific review comparing original contexts before their catalogue
authority qualifies generation. Explicit headers and historical passages
remain excluded.

Completion processes shared dependencies before local work. For local work,
authority gaps, nearly complete payloads and structured source signals order
identities among equally served entries. Turn counts let later identities
advance across budget-limited runs. Confirmed selector columns can be reused
without inference. Completion records outcomes and actionable blockers in the
batch report while the JSON master continues to hold only validated semantic
data. Resumption matches interrupted responses by the exact request, grammar,
sampling settings, dependency scope, model and token cap. Exhausted semantic
attempts are reconsidered when the applicable fingerprint changes.

The workflow writes the Semantic IR to `coverage-audit.json.semantic-ir.json`.
The generated directory holds `manifest.json` with per-entity, per-direction
readiness and an immutable Rust collection and coverage report. Each artifact
has source, prepared contract and artifact fingerprints. The collection
contains a module for each ready scope. Shared transport modules appear once
per document. Use `cargo_crate.path` as the Cargo library. The legacy
`rust_collection` remains available to callers that consume standalone source
modules. Cargo consumers share one definition of each runtime type.
Independent acceptance testing establishes L4 and higher. The manifest
records L0 for operative identity, L1 for a complete directional payload, and
L3 for admitted application-wire lowering. It leaves reference catalogue
completeness open for independent source review.

| Option after the source path | Default and purpose |
| --- | --- |
| `--message-calls N` | 1024 new formalization requests. Reused responses consume no requests. |
| `--message-passes N` | 3 passes. Completion stops when a pass leaves the typed records and discriminator assessments unchanged. |
| `--message-seconds N` | 900 seconds across catalogue and completion inference. Extraction has its existing runtime. |
| `--catalogue-tables N` | Overrides `AIFIX_MESSAGE_DISCOVERY_TABLE_LIMIT`. By default all structurally eligible tables can be reviewed within the catalogue inference budget. Zero disables discovery. |
| `--catalogue-calls N` | 64 catalogue inference requests on a fresh extraction. |
| `--document-wide DIRECTORY` | Override the default output directory, `generated`. |
| `--allow-model-supported` | Default: admit source-validated automatic facts for generation. |
| `--reviewed-only` | Restrict generation to reviewed facts. |
| `--no-codegen` | Complete and export the IR and per-message JSON without publishing a Rust batch. |
| `--extract-only` | Run only the legacy extraction path; cannot be combined with completion options. |
| `--request-status-policy VALUE REASON` | Explicit outgoing request status for this document's supported request encoder and restricted request codec scopes. |

This mode uses the configured local inference provider. Evidence review
and interpretation calls are recorded separately, with prompt and completion
token counts when the provider supplies usage. Request memoization
uses exact request content, grammar and sampling parameters. Dependent packet
requests also use a memoization scope derived from their transitive semantic
inputs. Current checkpoint outcomes retain the stage, input fingerprint,
attempt counts, provider calls and diagnostic reasons. Changing a relevant
input reopens the attempt. A model or output-cap change can reopen an
exhausted attempt while preserving successful source-bound facts.

Framing offers bounded prose, table and grammar evidence. It can recover
individual frame endings, comment syntax and encoding when neither joint
reply is admissible. Field separators can be resolved from finite literal
BNF, EBNF and numeric ABNF rules. An incomplete literal production retains
the identifiable alternatives as observations linked to its exact original
excerpt. A selected partial production cannot establish the complete field
separator list. An affirmative review of the composed framing against its original citations remains required. A malformed review
reply triggers one grammar-constrained retry over the same claim and evidence.
A well-formed negative review ends the attempt. If the retry is interrupted,
the compatible checkpoint retains the acquired properties and retry position.
When the joint fallback proposes no comments, a focused question establishes
whether the source prohibits comments or supplies an introducer. The separator
question constrains citations to the original excerpt numbers. A recovered
separator list that repeats a complete frame ending or the proposed comment
introducer gets one focused attempt using the distinct token roles. The
affirmative review still checks the composed contract against its citations.
Catalogue selector recovery constrains its response to single-span grid
coordinates from the source offer, with an explicit unknown choice.
Shared text syntax
can retain an independently reviewed receive rule after a combined review
rejects a pair of receive rules. If framing is missing, text syntax reports
the prerequisite directly. All requests share the existing inference budget.

When the deadline expires during a request, the workflow stops waiting and proceeds
with completed stages. The pinned HTTP client has no cancellation method.
Use `--extract-only` for extraction-only behavior, including legacy selected formalization diagnostics. Identity replay defaults to the same document-wide completion and Rust generation as normal extraction, using the completed extraction checkpoint. Use `--graph-only` with `AIFIX_IDENTITY_REPLAY=1` for the historical graph-only diagnostic. `--extract-only` remains a compatible alias in replay. Use `--document-wide DIRECTORY` to override the default `generated/` destination. Production replay may make inference calls and update the checkpoint.

With `AIFIX_OFFLINE_REPLAY=1`, replay suppresses inherited inference flags,
validates saved evidence, and leaves the checkpoint untouched. Missing saved
facts remain unresolved. An incompatible checkpoint or invalid saved review is
reported as an error. `AIFIX_ANALYSIS_ONLY=1` retains diagnostics and suppresses
both JSON and Rust artifact publication in document-wide runs.

### JSON master and independent generation

The default path publishes the validated JSON master, reloads it through the
same importer used by the independent generator, and then lowers and verifies
Rust. The active schema-v2 manifest in `<stem>_messages-json-ir` contains the
document identity, immutable snapshot paths, and the generation policy
(model-supported facts allowed or reviewed-only, and any request-status value
and reason). Each snapshot holds:

- `semantic-ir.json`, the complete typed IR and graph.
- `source.json`, a JSON string containing the exact original UTF-8 bytes after
  JSON decoding. Copying the collection suffices for code generation.
- One `<message_name>_<hex_encoded_entity_id>.json` per projected identity.
  The naming label uses the first nonblank declaration spelling in lexical
  order, or `unknown`, with ASCII case preserved and unsafe characters replaced
  with underscores. The full encoded identity distinguishes duplicate names.

The message files contain projections of the same IR, with local graph
material and transitive typed dependencies. Remaining references resolve through
the colocated IR. Import verifies the original source fingerprint and evidence
spans, snapshot fingerprint, generation policy, and canonical manifest and
message bytes. Missing, edited, or inconsistent components are errors. These
checks detect inconsistencies and accidental edits. Establish the collection's
provenance separately when exchanging it.

The batch manifest reports executable verification separately from source
assurance and generation readiness. The verifier derives expected bytes from
validated contracts and executes persistent integration tests against the
generated public Cargo API. The crate stages one build per profile for the
whole collection. Qualification also runs a separate path-dependency consumer.
The package manifest records formatted file fingerprints and the runtime API
version. Each published scope resolves to its exact test and module through
`artifact.verified_crate` and `artifact.qualified_scope`. It covers supported text encoders and codecs, disjoint text variants,
fixed-header request and success-response packets, and escaped transport
frames. A verified codec has passed the applicable wire cases. Model-supported
source interpretations retain their original assurance status.

Compilation and behavior failures appear as diagnostic artifacts outside the
active Rust collection. Missing executable cases and unavailable tools or
verification profiles have separate statuses. A failed shared build isolates
failing scopes and requalifies the surviving collection. A failure confined
to the interaction between otherwise passing modules is recorded as a
collection conflict. The manifest counts verified
scopes and distinct verified message identities. Document transport scopes
contribute to the scope count.

The active manifest is replaced atomically once all immutable files exist.
Production uses the immutable snapshot manifest for its own run so a concurrent
publication can safely update the active manifest. Identical IR and policy
reproduce the same snapshot. Older v1 snapshots stay
available for consumers of that format. To generate from v1 data, republish the
saved IR with its original source. After that step the master is self-contained.
Syntax and provenance remain language-independent. The current generator emits Rust.

```sh
aifix_message_context --generate-from-json document_messages-json-ir/manifest.json --output regenerated
aifix_message_context --generate-from-json document_messages-json-ir/manifest.json --message MyMessage --output selected
aifix_message_context --batch-json document.md saved.semantic-ir.json document_messages-json-ir
```

`--message` accepts a stable identity or an exact, case-sensitive declaration
name. Duplicate names require an identity. The selected scope uses all of its
validated IR dependencies and the full catalogue for scope and selector checks.
Applicable shared transport generation remains available. The saved-IR
`--batch-json` command accepts `--reviewed-only` and
`--request-status-policy VALUE REASON`; both are persisted for later generation.

`--no-codegen` publishes the master even with zero generation-ready messages.
A Rust publication failure leaves the completed master available for an
independent retry. Analysis-only retains its diagnostic Semantic IR and
checkpoint. Graph-only replays the diagnostic graph and IR. Both suppress JSON
master and Rust publication.

Legacy source-window ordinals, normalized citation offsets and raw model review
responses remain checkpoint or diagnostic metadata. The IR supplies original
source byte spans, quoted evidence, assessed verdicts, roles and qualification
status. The compatibility exporter remains available with `--extract-only`.

Rust manifests report readiness separately from the active artifact and
verification result. An encoder whose compilation or behavioral check fails
has a `diagnostic_artifact` entry and is excluded from the generated collection.
Unavailable verification and historical scopes without an automatic verifier
retain their generation status.

Resume production completion from a completed checkpoint, or reproduce a batch without inference from an existing IR using `aifix_message_context`:

```sh
AIFIX_IDENTITY_REPLAY=1 aifix -t extract_message_tables -a document.md \
  --document-wide replayed --allow-model-supported
aifix_message_context --batch-rust document.md \
  coverage-audit.json.semantic-ir.json regenerated --allow-model-supported
```

Supply the same request status policy on replay for artifacts that used it.
The output directory can be reused. Publishing a new manifest retains
immutable files from prior snapshots and reuses an existing file when its
bytes match. The manifest identifies the active collection.

The legacy `.codegen-readiness.json` inventories candidate prerequisites.
Use the batch manifest for typed scope status. It distinguishes ready,
blocked, applicability unknown and explicitly inapplicable scopes.
`source_ready_message_scopes` counts emitting profiles with their source
requirements satisfied under the selected assurance policy.
`prepared_message_scopes` adds applicable implementation-policy checks.
`generation_ready_message_scopes` also requires successful lowering.
Independent verification remains an external ledger.

The batch validates a selector against all admitted bindings and against an
explicit source declaration of its standard lexical domain when one is
available. A repeated leading table row remains an authority ambiguity.
A direction-specific packet slot can block an enumeration or an empty
payload when the original slot describes additional data. Multiple entities
sharing a typed selector remain distinct until variant selection is
established. The catalogue reports shared-contract consumers by distinct
entity to expose reuse without counting encoder and decoder variants as
additional messages.

Focused recovery of missing declaration authority uses the containing table,
the exact identifier column and the original row. A declaration under the
nearest explicit revision section retains its evidence and receives a
historical role in the catalogue. Matching spellings remain separate until
source evidence establishes a shared wire identity. The manifest separates
repeated spellings, authority-blocked entries and wire identity ambiguities.
It also identifies the validated namespace for each canonical selector.

Catalogue discovery independently reviews table authority and local row
authority. It prioritizes source regions with declaration cues, groups row
reviews by original grid and retries viable omitted candidates individually
within the catalogue budget. Continuations and transposed detail tables keep
their original anchors and require local confirmation. The manifest's
`catalogue.source_coverage` audit lists candidate rows lacking an anchor and
the structural signals that prompted review. A coverage finding is a retrieval
diagnostic. Admission still requires evidence of an operative declaration.
Reference denominators and acceptance remain external to the runtime.
[AIAGENTS11 evaluation](reviews/semantic_completeness11.md)

### Structured and alternative payloads

Semantic IR schema 14 adds open cardinality, indexed parameter bindings and
payload alternatives. A decimal index has a minimum and an optional maximum.
Named literals and indexed patterns use explicit separators and are checked
for overlap. An indexed pattern and its nominated domain require source evidence.
Open cardinality allows only the owned patterns in the contract.
Conditional named fields are required or forbidden by a validated field value
where the wire profile can enforce the condition.

A payload alternative records its evidence, variant ID, selector and optional
branch-owned payload contract. Branch contracts retain their own parameters,
presence, domains and cardinality. A selector may use a field value, a
positional-count range or context, or remain unresolved. Automatic dispatch
requires a complete set, a proven disjoint selector and compatible receive
semantics across the branches. Supported text variants lower to an enum that
validates each selected arm against its own contract. Context-selected layouts,
variant-specific replies and incomplete branches remain gated. A selector
alone establishes neither payload completeness nor behavioral assurance.

### Source-backed field qualifications

Semantic IR version 15 can carry field qualifications before a full payload
is admitted. A structural `named_value_domain` identifies the message, key
and exact literal set established by its owned wire cell and separate value
descriptions. An `enumeration_meanings` record depends on a typed closed
parameter and maps transmitted literals to their documented labels. A separate
`illustrative_field_spellings` record can cite a different spelling in fenced
text. Each observation contains the original UTF-8 start byte and spelling.
Validation reconstructs all three record types from original source evidence.
Only the parameter's admitted literal domain participates in wire decoding.

Time and unit checks also apply to unique, partially recovered positions.
The source clause can establish a time reference while leaving its unit
unspecified. The scheduler reports remaining field bindings, attempted strategies
and prerequisite fingerprints alongside the existing checkpoint attempt history.
[Matched semantic recovery qualification](reviews/obligation_driven_semantic_completeness.md)

## Automatic message formalization

Schema 4 supports bounded automatic formalization for selected message
identities and document-level framing. It formalizes:

- document framing (encoding, line delimiters, field separators and
  comment prefix) from original syntax evidence;
- message subjects and operative definitions;
- outgoing and response payload contracts, cardinality, positional and
  keyed parameters, typed value domains, presence, units and defaults;
- behaviour rules with modality, applicability predicates and effects;
- explicitly empty outgoing or response payloads and source-defined
  special scalar values.

An empty value in a table requires a separate original label and a cell
whose entire value is empty braces. The exact row must survive a bounded
direction review. A competing response label can rule out a request row
as response evidence. Response-focused context retains local prose that
qualifies optionality or casing. When an empty alternative accompanies a
value, the complete contract must represent the optional value.

Each record carries exact evidence IDs and a finding status. Automatic
facts are `model_supported`; they are never written as `reviewed`.
Unresolved aspects become `unknown` records with a source-grounded issue
and block the affected task profile. The workflow saves attempted
formalization reviews in the schema-34 checkpoint, keyed by projected
identity and a fingerprint of the offered context. Identity replay reuses
only compatible saved reviews; a stale fingerprint is withheld and the
export falls back to the schema-3 projection.

```sh
AIFIX_MESSAGE_IDENTIFIER_LIMIT=16 aifix -t extract_message_tables -a document.md
AIFIX_FORMALIZE_MESSAGES=document,entity:123 aifix -t extract_message_tables -a document.md
aifix_message_context --prepare-ir framed_payload document.md audit.json.semantic-ir.json entity:123
aifix_message_context --prepare-ir payload document.md audit.json.semantic-ir.json entity:123
aifix_message_context --prepare-ir behavior document.md audit.json.semantic-ir.json entity:123 --allow-model-supported
```

`AIFIX_FORMALIZE_MESSAGES` selects the bounded formalization targets;
`document` requests document-level framing and `entity:<offset>` requests
one indexed message. With no value the stage makes no requests.

Task preparation requires `--allow-model-supported` for profiles that
depend on automatic facts, and the context records the selected assurance
policy. The context is a typed implementation boundary; it is not an
independent verification of the model's interpretation. The external
generator and sandboxed verifier are described in the
[AIAGENTS7 evaluation](reviews/automated_message_semantics7.md).

The [AIAGENTS6 evaluation](reviews/automated_message_semantics.md) covers
the preceding discriminator-only stage and its measured accuracy.

## Wire generation

Schema 5 adds optional wire facts to the existing semantic records. Schema 4
payload and behavior exports remain readable. The wire records keep the
original excerpt IDs and assurance status. Messages reference a shared
document framing and text grammar instead of copying those facts.

```sh
AIFIX_FORMALIZE_MESSAGES=document,entity:123,wire:document,wire:entity:123 \
  aifix -t extract_message_tables -a document.md
aifix_message_context --assess-ir wire document.md audit.json.semantic-ir.json entity:123 --allow-model-supported
aifix_message_context --prepare-ir wire document.md audit.json.semantic-ir.json entity:123 --allow-model-supported
aifix_message_context --generate-rust document.md audit.json.semantic-ir.json entity:123 --allow-model-supported > message.rs
```

The `wire` gate requires the selected message's canonical identity, direction,
selector, framing applicability, complete payload, receive rules and any
message-specific effect. Its prepared context includes the dependency closure
with original source witnesses. The default policy requires reviewed facts.
Pass `--allow-model-supported` for bounded automatic work and verify the
generated Rust independently. Conflicting selectors, unsupported grammar,
missing facts and open scope block generation.

The full-wire text emitter supports ASCII frames with a first-field
discriminator and one required positional decimal integer. Generated Rust
uses an arbitrary-length integer type, validates framing and fields and
serializes the value canonically using permitted delimiters. A shared
compatibility rule can let a receiver retain an incomplete message with no
invented default. Such a value has no outgoing serialized form. When the
source defines periodic reporting, the module exposes the report selector
and requested interval or repeat suppression. The caller implements
transport, timers and report dispatch. Parsing errors are local API results.

For length-delimited packets, `wire:packet:document` and
`wire:packet:entity:<offset>` request the shared encoding and its applicability
to the entire nonempty outgoing payload. A passing payload-encoding
requirement leaves other binary framing and transaction requirements open.

Schema 6 adds fixed packet header geometry. Use
`AIFIX_FORMALIZE_MESSAGES=wire:packet:header` after establishing the shared
packet payload. Bounded interpretation selects the operative bit diagram
and first payload byte. The original grid determines the byte offsets,
low bit, width and label of each header segment. The record cites the
axis, byte labels, field cells and payload boundary. The wire assessment
reports `header_layout` for messages bound to the packet payload. A fixed
layout leaves field roles, cross-byte interpretation, integrity and the
transport envelope to their own evidence.

Schema 7 adds packed unsigned field roles and source-backed packet rules.
`wire:packet:roles` matches original definitions with fixed-header cells.
Each role carries the exact defining passage and its ordered original
cell witnesses. Admission binds selector, sequence and length to their
defining clauses and binds fixed numbers to their direction, status or
current-version roles. `wire:packet:scope` records separately supported payload,
integrity, framing and timing clauses. `wire:packet:target:entity:<offset>`
reviews command-specific capability and response applicability against
the independent request and response payload contracts.

The binary subrequirements expose header layout, numeric roles, request
and response structure, transport and transaction applicability, integrity
and error behavior. Distinct empty-terminator claims remain visible when
they conflict. Each source record retains its separate evidence and assurance.
The [binary packet baseline](reviews/binary_packet_contract9.md) and
[original text evaluation](reviews/end_to_end_message_generation9.md)
document the state before scoped generation.

### Scoped wire generation

The scoped profiles select an implementation boundary from the same
Semantic IR. Assessment records requirements and their current status.
Preparation includes the transitive source dependencies, assurance policy,
generator capability, and any implementation policy. Generated modules
embed their scope and assurance. The `wire` and `complete_message` profiles
continue to require the full wire contract.

| Profile | Implementation boundary |
| --- | --- |
| `application_request` | Encode one outgoing application packet with a fixed header and an empty or exact-match enumerated ASCII payload. |
| `application_request_codec` | Encode and decode one packet in the current source version with the selected outgoing status value. |
| `application_request_parse` | Assess general incoming request parsing, including version and status acceptance and receive behavior. |
| `application_success_response` | Encode one successful reply in the current source version. An optional empty reply uses omission when every applicable clause permits it. |
| `application_success_response_codec` | Encode and decode a successful application reply in the current source version. Decoding takes the expected sequence and checks command, direction, status, length, payload and integrity. |
| `application_response`, `application_codec` | Assess the full response or combined request and response contract. |
| `escaped_stream_envelope` | Escape an already constructed packet and append the required delimiter. |
| `escaped_stream_frame_codec` | Encode and decode one bounded frame using source-supported inverse pairs and empty-delimiter handling. |
| `transport_envelope`, `transaction` | Assess transport applicability or timing, correlation, endpoint applicability and error behavior. |
| `text_frame_codec` | Encode and decode an ASCII frame with a first-field selector and source-bound positional, literal named or indexed fields. Supported layouts include exact enumerations, constrained decimals, trailing optional positions, evidenced omission defaults and complete disjoint alternatives. |

Use the assessment before attempting a supported generator. In a request,
the caller supplies the sequence, checks endpoint capability and selects
the transport. Header direction, command, version and length come from
source-backed roles and the payload. The status field uses an explicit
implementation policy whenever the normative outgoing value is unresolved.
The field must fit its admitted width and carry a reason. The reason is
preserved alongside the unresolved source status.

```sh
aifix_message_context --assess-ir application_request document.md ir.json entity:123 \
  --allow-model-supported --request-status-policy 0 'Compatibility with the worked request'
aifix_message_context --prepare-ir application_request document.md ir.json entity:123 \
  --allow-model-supported --request-status-policy 0 'Compatibility with the worked request'
aifix_message_context --generate-request-rust document.md ir.json entity:123 \
  --allow-model-supported --request-status-policy 0 'Compatibility with the worked request' > request.rs
aifix_message_context --generate-success-response-codec-rust document.md ir.json entity:123 \
  --allow-model-supported > reply.rs
aifix_message_context --generate-text-frame-rust document.md ir.json entity:456 \
  --allow-model-supported > text.rs
```

The example status value is a deployment choice for a contract whose
worked request uses that value. `--generate-request-codec-rust` uses the
same policy. `--generate-success-response-rust` accepts a caller-selected
sequence after the caller has confirmed success.
`--generate-success-response-codec-rust` also decodes the canonical successful
response layout and checks the caller's expected sequence. It rejects error
statuses and unsupported reply conventions. The caller retains transaction
state, negotiation and deployment-specific transport handling.
`--generate-envelope-rust` and `--generate-stream-frame-rust` use the
independently selected stream profiles. The bounded decoder takes a
decoded size limit and returns typed local errors for malformed escape
sequences. Buffering, resynchronization, packet verification and I/O belong
to the enclosing caller. Text decimals retain precision as canonical text.

Schema 8 adds validated packet integrity. The algorithm reference and
calculation parameters are separate from coverage, trailer placement and
serialization order. The current backend supports CRC-16/IBM-SDLC with
the parameters defined by the equivalent PPP FCS calculation. Original
command and reply vectors establish trailer byte order for the selected
application contract. A transport profile must establish its own integrity
ordering. [RFC 1171 appendix B](https://datatracker.ietf.org/doc/html/rfc1171#appendix-B),
[RFC 1662 appendix C](https://www.rfc-editor.org/rfc/rfc1662)

Schema 9 adds independent request applicability, response payload use and
escaped stream records. With the shared header and rules available, request
the corresponding stages through `AIFIX_FORMALIZE_MESSAGES` using
`wire:packet:request:entity:<offset>`,
`wire:packet:response:entity:<offset>`, and
`wire:packet:envelope:document`. Schema 10 adds scoped text codec evidence
through `wire:codec:entity:<offset>`. Schema 11 adds clause-specific shared
transaction rules through `wire:packet:transaction:document` and
message-specific applicability through `wire:packet:transaction:entity:<offset>`.
Schema 12 materializes incoming stream evidence in the selected task from
the admitted original clauses. Replay preserves existing checkpoints and
orders accepted stage records so their dependencies are available at
validation time.

Schema 13 adds a structural periodic-report relationship derived from
an admitted text wire action and an operative target definition. Its
dependencies preserve the underlying assurance, selector evidence and
endpoint identities. The record supports behavior analysis independently
of frame lowering and leaves transaction execution outside the codec.

A passing scoped packet or frame contract leaves any unresolved general
version interoperation, error responses, transport deployment or endpoint
behavior visible in their own assessments. An independently testable
application encoder may be ready while the complete message is gated.

## Canonical message inventory

Each physical declaration is anchored at the byte offset of its original
name. Multiple extraction or classification alternatives at that offset
remain attached to the declaration. The registry starts with these local
identities and groups distinct occurrences through independently reviewed
equivalence links. The lowest original declaration offset identifies a
resolved group. A withheld review inside a proposed group prevents that
group from resolving. Exact spellings and aliases are case-sensitive.
Matching spellings alone flag a retrieval ambiguity.

The Semantic IR validator also checks this invariant when loading an
export for inspection or task preparation. Every declaration in a
multi-occurrence entity must be reachable through supported equivalence
edges with original operative evidence. The entity ID must match the lowest
numeric name offset in its group. Projected identity tasks carry the
equivalence edges, their evidence and all declarations of the selected
identity.

Inspect an export with its exact original source.

```sh
aifix_message_context --inspect-ir document.md coverage-audit.json.semantic-ir.json
aifix_message_context --inspect-ir document.md coverage-audit.json.semantic-ir.json --json
```

The summary reports declarations, same-spelling peers, supported assertions,
candidates, relationships and full-wire readiness. JSON includes exact source
witnesses, equivalence reviews, unbound references, qualifications, wire
discriminator reviews and canonical subjects' typed records. Owned payload
parameters retain their assurance, binding, presence, value and evidence.
Outgoing and response records retain
their distinct subject IDs. Shared or unmatched inventory rows still require
an explicit, independently supported message binding. A partial set of
parameters leaves ownership and binding unresolved for the full-wire profile.
An accepted automatic payload contract requires explicit model assurance.
An unresolved authority or payload issue blocks preparation of the affected
typed task even when a contract is present.

The optional fresh-run catalogue discovery stage
(`AIFIX_MESSAGE_DISCOVERY_TABLE_LIMIT`) prioritizes tables with exact
original anchor cells and separately reviews table authority and each
candidate row. When budget remains, tables without an anchor or previously
admitted layout can be reviewed if the reviewer supplies a valid grid column.
A headerless table's first physical row remains eligible for row review.
A reviewed declaration can clarify a prior non-message classification of the
same exact cell. Reserved entries, references, examples and uncertain rows
stay out of this admission path. Existing completed checkpoints replay
their saved decisions with the same schema.
