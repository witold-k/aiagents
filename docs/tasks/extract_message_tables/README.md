# Source-grounded document extraction (`extract_message_tables`)

[Task index](../README.md) · [Project overview](../../../README.md)

## Purpose

Extract source-attributed assertions from large documents, register declaration occurrences and publish inspectable JSON. The default document-wide workflow follows extraction with typed message formalization and deterministic Rust generation for ready scopes.

## Invocation and replay

```sh
aifix -t extract_message_tables -a document.md

# Extraction-only diagnostic
aifix -t extract_message_tables -a document.md --extract-only

# Complete semantics without publishing Rust
aifix -t extract_message_tables -a document.md --no-codegen

# Inspect a completed checkpoint
AIFIX_IDENTITY_REPLAY=1 aifix -t extract_message_tables -a document.md
```

Normal execution writes ready Rust scopes and a manifest to `generated/`. Use `--document-wide DIRECTORY` to change the destination or `--reviewed-only` to restrict assurance. Bare identity replay remains graph-only.

Replay requires a completed extraction and coverage checkpoint. Model-backed stages are disabled by default during identity replay; explicitly enabling verification or other inference stages can trigger model calls. See the [technical extraction guide](../../chunked_transform.md) for flags.

The task description and [Quickstart](../../../QUICKSTART.md) document invocation details.

## Source architecture

The implementation is grouped in `src/workflows/chunked_transform/`. See [file-level dependency and runtime diagrams](../../message_extraction_files.md).

## How the current workflow works

1. Read overlapping windows with structural context from Simplelexer.
2. Stage assertions and declaration proposals against numbered source segments.
3. Register original declarations from staged evidence and agreed table columns. Resolve explicitly reviewed equivalences and retain unresolved identities.
4. Retrieve document-wide candidates for explicit owner mentions or uniquely positioned names cited by unbound entity proposals. Review eligible applicability and retain competing identities. Reconcile entity, document, section and supporting-component applicability. Review the complete assertion against positioned original evidence.
5. In extraction-only mode, publish reviewed JSON facts and declaration evidence. Record parameter, enum and continuation observations in separate compatibility reports.
6. In the default document-wide mode, complete typed message semantics within bounded inference budgets, assess readiness and generate supported Rust scopes with a manifest. Blocked scopes retain their reasons.

## Diagnostic outputs

The audit base name is `coverage-audit.json`. The workflow can also write:

| File | What it means |
| --- | --- |
| `coverage-audit.json` | Source/fact and parameter coverage diagnostics |
| `coverage-audit.json.entity-registry.json` | Declaration spans, entity identities, reference hypotheses, applicability outcomes and independently reviewed ordinary relationships |
| `coverage-audit.json.missing-locators.json` | Missing or uncertain statement locations |
| `coverage-audit.json.evidence-coverage.json` | Source-line evidence coverage, with overlapping windows deduplicated |
| `coverage-audit.json.semantic-review.json` | Prioritized review tasks for uncovered source material; not a verified completeness score |
| `coverage-audit.json.semantic-verification.json` | Diagnostic LLM judgments enabled by `AIFIX_SEMANTIC_VERIFY` |
| `coverage-audit.json.assertion-verification.json` | Optional assertion review with exact quote alignment against the staged citation |
| `coverage-audit.json.codegen-readiness.json` | Legacy diagnostic inventory of source-anchored candidate facts and unestablished prerequisites |
| `coverage-audit.json.protocol-model.json` | Language-neutral diagnostic model with candidate assertions, exact source-quote status and lexical `key=value` parameter hints |
| `coverage-audit.json.semantic-ir.json` | Original source graph, projected identities, and admitted typed message records |
| `generated/manifest.json` | Document-wide scope readiness, blockers, fingerprints, and links to the Rust collection and human-readable coverage report |

The codegen-readiness report deliberately does **not** infer field names, wire types, message ownership, cardinality, state machines, or parser/serializer behavior. The separate protocol-model report stages explicit assignment-key hints from exactly anchored source quotations; these are **lexical hypotheses**, not verified field definitions. Its status is not a quality score: “not established” does not mean “absent from the document”.

Semantic review uses a bounded, heuristic selection. A source line without extracted evidence is not necessarily a missing protocol fact; conversely, skipped lines are not proven irrelevant. Coverage verification is enabled by default on fresh extraction and disabled by default during identity replay. Control it with `AIFIX_SEMANTIC_VERIFY` and `AIFIX_SEMANTIC_VERIFY_LIMIT` (default 12, capped at 200).

## Output and compatibility

Manifest schema 3 lists `facts.json`, `entities.json` and per-target files in `<input-stem>_messages-json`. A run with unresolved findings writes to the sibling `-unverified` destination when any facts pass review. A schema 33 or earlier checkpoint requires a fresh extraction in a separate workspace for schema 34. Per-target fact files use schema 2.

The [task description](../../../task_descriptions/tasks/extract_message_tables.md)
defines the semantic scope. Primary extraction and coverage share a flat
`facts` response with `statement` and `segment_id`. An optional `scope` proposes
document-wide applicability or a supporting-component contract. A fact can propose one or several owners using exact declaration locators or stage exact source mentions for later document-wide applicability review. Source resolution can also select an original section for review of ownerless prose. Shared review classifies the original prose line that contains the numbered citation. An approved section excerpt preserves the source literal, content role and applicability decision.

## Current limitations and next milestone

The [Semantic IR](../../semantic_ir.md) supports reviewed typed message facts and dependency-based task preparation. The [AIAGENTS5 report](../../reviews/implementation_ready_message_model.md) documents bounded generation experiments with reviewed inputs; ordinary extraction does not yet automatically produce a complete implementation-ready message model.

The extraction and diagnostic JSON are not yet sufficient evidence that a C++ or Rust parser/serializer can be generated safely. In particular, canonical message identities, field definitions and constraints, encoding rules, conditional relationships, and protocol state need explicit source-backed verification.

Bounded semantic verification retains qualifications alongside original operative,
declaration and logical table evidence. Remaining work includes recovery when
the source gives no grounded owner mention, resolving source authority across
sections, and assessing independent cases where reviewers disagree.

## References

- [Detailed chunked extraction and audit](../../chunked_transform.md)
- [Task description](../../../task_descriptions/tasks/extract_message_tables.md)
- [Architecture diagrams](../../architecture_diagrams.md)
- [Historical results](../../project_status_history.md)
