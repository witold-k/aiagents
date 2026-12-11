# Semantic Graph and Semantic IR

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
