# AIAGENTS4 post-merge review — 2026-12-05

Reviewed master: [37f8e94d](https://github.com/witold-k/aiagents/commit/37f8e94d4d36e7e1db7ba86799819a31ba1a2e3a).
Comparison baseline: f21d1432c09b370190dd2f7161ee645fe9ceb502.
This is a targeted static review of the cumulative merge and the current
semantic modules, not a new execution of the archived regressions or an
exhaustive line-by-line audit of all 34 changed files.

## Assessment

The merged milestone is a generic, source-grounded analysis prototype.
It is not a verified technical specification or a code-generation input.
The original NOT READY recommendations in the cycle reports are historical
quality assessments; the maintainer subsequently merged the milestone.

| Area | Assessment |
| --- | --- |
| Staging | Original malformed optional proposals retained separately from validated locators; mandatory evidence failures remain rejected. |
| Identity | Exact source occurrence identity and independent equivalence review remain separate from ordinary relationships. |
| Applicability | Bounded retrieval and review retain alternatives; coverage remains limited. |
| Evidence | Original UTF-8 fragments and typed qualifications are retained independently. |
| IR | Deterministic namespaced graph projection, explicit unresolved records, source and registry validation, no additional model calls. |
| Publication | Technical role, scope, factual verdict and qualification completeness gate supported assertions; model mistakes can still pass. |

## Findings and follow-up

1. **High — false qualification absence.** In
   `src/workflows/semantic_evidence.rs` (qualification_completeness and
   ProposedQualifications::bind, lines 328–393), an explicit model
   `none` becomes VerifiedAbsence. The consistency check detects a
   separately tagged restriction without a typed qualification, not an
   untagged condition inside the primary operative text. The E,
   OpenAMIP input-power and PA re-enable cases demonstrate the gap.
   Do not interpret VerifiedAbsence as independently established truth.
   Evaluate the focused cases with Devstral; keep conditional records
   unsuitable for automatic implementation until reviewed.
2. **High — source authority is model-dependent.**
   `chunked_transform.rs:252–267` permits current rules and definitions
   at accepted scopes. The gate is coherent, but a wrong role from the
   reviewer passes it. License, intended audience and sample interaction
   are known false positives. The A-to-D converter range interpretation
   is another known semantic error, shared with the baseline.
3. **Medium — historical replay guarantees differ.**
   `chunked_transform.rs:1778–1785,4117–4137,4217–4235` accepts
   predecessor fingerprints only for identity replay. The graph
   validator (`semantic_ir.rs:1356–1450`) permits Unassessed
   qualification completeness for legacy supported records.
   Consumers must distinguish archived approval from current review
   completeness. Do not silently upgrade legacy decisions.
4. **Medium — asymmetric malformed-response retry.**
   `chunked_transform.rs:5110–5132` retries blank completions for
   both targets, but malformed JSON only when requires_scope_review
   is true. Entity review can lose a valid technical interpretation
   to a response-format error without the same retry opportunity.
   Measure this with recorded responses before changing inference cost.
5. **Medium — incomplete generic relationship semantics.**
   `document_relationships.rs:254–381` checks selected declarations,
   distinct endpoint entities, exact operative evidence and qualifications.
   Self-relations are excluded and table proof must cover the complete
   original row. These are conservative restrictions, not a complete
   general relationship model. Revisit only when independent use cases
   demonstrate a need.
6. **Medium — limited recovery yield.** The lossless milestone reported
   only five newly eligible reviews among 832 archived unresolved cases,
   with no resulting additional supported fact from those reviews.
   Retaining proposals is valuable, but retrieval and eligibility are
   not equivalent to semantic recovery. Avoid further corpus-specific
   optimization without evidence of general benefit.

## Reported validation (not rerun in this review)

| Measure | OpenAMIP baseline / final | OpenBMIP baseline / final |
| --- | ---: | ---: |
| Supported assertions | 93 / 96 | 131 / 148 |
| Unresolved applicability | 296 / 290 | 539 / 517 |
| Final IR construction and validation | 12 ms | 75 ms |

The stabilization report records 559 passing tests in debug and release,
both Clippy profiles, release build, changed-file formatting, exact
recorded projections (31 enum declarations, 57 parameter definitions,
57 literal properties, 261 cells), byte-identical replay IR and zero
dangling edges or invalid quotations. Full formatting has two inherited
differences; just rbuild was dry-run. Fresh semantic comparisons used
Qwen3-4B; recorded Devstral table-role votes are not a full Devstral
semantic validation. Counts are model approvals, not accuracy or recall.

## Next milestone

Use a real ADC datasheet as an independent domain test of the existing
IR, without code generation or a new extraction pipeline. Evaluate
registers, fields, literal values, units, reset values, access semantics
and conditions as source-grounded entities and properties. Keep
domain-specific projection separate from generic extraction. Run the
focused Devstral authority/qualification comparison in parallel when
complete weights are available. Defer the workflow-service/MCP redesign
until the independent domain exposes actual architectural requirements.
