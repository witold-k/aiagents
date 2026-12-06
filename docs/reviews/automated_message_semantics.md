# AIAGENTS6 automated message semantics

## Baseline and scope

The branch starts at merged master
`f985fb2461e8bf6446ed510004f10fc3fe3243ca`. The two implementation
commits are `e164d7b1fe13e91d51db6d11bc45181530f3b1d1` and
`284e33f50fcd09860420f62eb5181e64c09187ea`.

The historical regular OpenAMIP clean run reported 600 staged
source-attributed facts, 433 distinct statement/evidence pairs, 144
supported assertions, 3 partially supported assertions, 44 unresolved
assertions, 98 supported and 6 unresolved qualifications, 4 relationships,
31 enum members, 4,334 graph nodes and 4,790 edges. Schema 1 construction
and validation took 16 ms. The matched comparison below uses the archived
AIAGENTS5 corpus-run profile. That profile uses different extraction
and diagnostic settings. [Historical regular clean run](implementation_ready_message_model.md#regular-clean-run-baseline-2026-12-05)

The implementation adds automatic structural message candidates and an
opt-in, bounded wire-discriminator review. Full payload, framing,
dependencies, behavior, timing and error semantics remain open. The
historical codec and behavior pilots cannot start from current automatic
task contexts.

Repository review began at approximately 07:20 UTC. Consolidation began
at 07:45 UTC with the remaining work focused on clean/replay regression,
independent verification, review and branch publication.

## Architecture

- Schema 3 projects a message index from the consolidated graph. It
  retains existing declaration and entity identifiers, separate homonyms,
  competing categories, verified assertion applicability, relationships
  and unresolved candidates.
- The wire review starts with declarations and verified applicable
  assertions. It uses original row and cell geometry and exact evidence.
  It derives the matched column heading mechanically. The model
  proposes one text token or numeric code, then checks source authority
  and wire meaning. Uncorroborated table witnesses receive a separate
  source-authority check. The stage records withheld reasons and reuses
  compatible saved outcomes during offline replay.
- The task CLI validates the source and graph and selects a bounded
  profile. Its missing-aspect checks work even when there are no facts to
  traverse. The existing typed-record dependency closure also works
  directly from schema 2 IR. The reviewed sidecar remains available for
  reference comparisons.
- Checkpoint schema 34, legacy export and publication formats remain
  available. Review state is additive, optional and fingerprinted with
  the original offered context. Unchanged profiles reuse completed
  checkpoint data. [Semantic IR contract](../semantic_ir.md#automatic-message-projection)

## Matched evaluation

The two original documents and completed schema 34 checkpoints were
copied into a sibling evaluation workspace. The automated arm used
Qwen3 4B Instruct 2507 Q4_K_M with the historical model checksum
`3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597`.
The historical reviewed facts and test expectations stayed outside
model extraction and interpretation. The technical projection preserves
the baseline graph exactly in both corpora.

| Metric on matched checkpoints | OpenAMIP before → after | OpenBMIP before → after |
| --- | ---: | ---: |
| Semantic IR schema | 1 → 3 | 1 → 3 |
| Staged assertions / distinct statement-quote pairs | 434 / 286 → same | 761 / 476 → same |
| Supported / partial / unresolved assertions | 97 / 3 / 15 → same | 112 / 3 / 39 → same |
| Supported / unresolved qualifications | 25 / 8 → same | 16 / 6 → same |
| Relationship nodes / supported relationships | 30 / 2 → same | 42 / 0 → same |
| Graph nodes / edges | 3,927 / 4,372 → same | 8,741 / 9,201 → same |
| Exact evidence fragments checked | 1,396 | 3,265 |
| Automatically indexed message candidates | 0 → 11 | 0 → 5 |
| Registry-resolved / conflicting / unresolved projected identities | — → 11 / 0 / 0 | — → 4 / 1 / 0 |
| Independently correct discriminator facts on fixed occurrences | 0 → 2 of 8 | 0 → 1 of 1 |
| Fixed reference discriminators still missing | 8 → 6 | 1 → 0 |
| Incorrect or unsupported discriminator findings on checked occurrences | 0 → 0 | 0 → 0 |
| Candidates ready for discriminator-only preparation | 0 → 2 | 0 → 1 |
| Candidates blocked by missing wire and behavior semantics | — → 11 | — → 5 |
| Complete historical pilot fact groups available automatically | 0 of 9 → 0 of 9 | 0 of 7 → 0 of 7 |

Registry identity counts describe existing declarations, including
provisional message-category classifications. Recall across the specification
remains unmeasured. Independent discriminator scoring
uses current operative source and checks unsupported occurrences
separately. The graph's assertion and qualification counts describe
model decisions. Qualification and applicability accuracy across the
corpus remain unevaluated in this cycle.

| Interpretation cycle | OpenAMIP correct / wrong or unsupported | OpenBMIP correct / wrong or unsupported |
| --- | ---: | ---: |
| Declaration and assertion excerpts | 1 / 3 | 0 / 1 |
| Add original headings and exact table columns | 4 / 1 | 0 / 1 |
| Classify scope and literal role separately | 6 / 2 | 0 / 2 |
| Require an exact name and same-column heading witness | 1 / 0 | 0 / 0 |
| Derive the heading witness mechanically | 7 / 0 | 1 / 1 |
| Require separate authority review where graph corroboration is absent | 2 / 0 | 1 / 0 |

Parameter counts in OpenAMIP and the numeric code from a worked OpenBMIP
frame were early false acceptances. The mechanical heading witness recovers
the normative OpenBMIP code 7. The final authority gate withholds code 7
from the worked example while retaining code 7 from command syntax.
The final gate also withholds five valid OpenAMIP table definitions that
the authority model misclassified as examples. OpenAMIP `A` remains
unresolved after a payload-value interpretation. These are recall
regressions against the penultimate arm. The final checked OpenAMIP
literals are `C` and `W`.

The final interpretation runs took 11.780 s for OpenAMIP and 10.405 s for
OpenBMIP on an RTX 5080 with the same model weights. llama-server recorded
25 requests, 27,918 evaluated prompt tokens and 518 completion tokens
for OpenAMIP, and 8 requests, 7,111 evaluated prompt tokens and 189
completion tokens for OpenBMIP. Prompt-evaluation counts reflect server
caching. Other model-backed regression work used a separate local
endpoint on the same GPU, so the timings are descriptive. The automated arm
used original evidence and model responses throughout. A reviewer selected
the bounded evaluation cases and checked them against the source.

## Generated Rust

The full automated pilot is blocked for both protocols. The final
projected model can prepare selected discriminator-only tasks. The
historical generator received the automatically prepared typed literal
and the bounded Rust signature. Test code and expected results stayed
outside the initial model prompt. The archived verifier compiled and
executed generated Rust in its filesystem sandbox.

| Task | First compilation | Independent checks | Repair |
| --- | --- | ---: | --- |
| OpenAMIP literal `C` | Passed | 2/2 | Unused |
| OpenAMIP literals `A` and `E` | Preparation blocked | — | — |
| OpenBMIP numeric field `7` from command syntax | Passed | 2/2 | Unused |
| OpenAMIP historical codec and behavior pilot | Preparation blocked | — | — |
| OpenBMIP historical codec and behavior pilot | Preparation blocked | — | — |

The `C` generator used 102 prompt tokens and 25 completion tokens in
0.259 s. The numeric field generator used 93 prompt tokens and 22
completion tokens in 0.216 s. These tests exercise exact discrimination. Framing,
cardinality, state and error behavior remain unevaluated in this benchmark. Separately, the archived generated modules based on
reviewed input still pass the historical 4/4 checks per protocol and one
supplemental suite per protocol with the sandboxed verifier. The direct
schema 2 IR context matches the standalone sidecar context byte for byte
for a reviewed behavior in each protocol.

## Focused source audit

On the historical pilot witnesses, staged evidence overlaps five OpenAMIP
occurrences for `F.time` and `F.execution`. Two occurrences identify the
wrong command and the remaining associations with `F` are unresolved.
The sampled `a` interval and cadence witnesses have no overlapping staged
claim in this graph. In OpenBMIP the `IFLCALSTATUS` witness overlaps two
unresolved occurrences which give the payload fields and success-dependent
IFL values but omit the proxy authorization and prior successful permission
response. The sampled power-query and calibration-permission witnesses have
no overlapping staged claim. No consolidated assertion cited an overlap of
at least ten bytes with any of these eight sampled fact groups.

The held-out OpenAMIP `s` source row names optional parameters, source
defaults, and an RF-chain upper bound dependent on the number of connected
antennas. OpenBMIP `IFLCALSTATUS` requires zero IFL values during
calibration or after failure. The matched graphs lack the operative
projected identities needed to prepare either bounded task.

A separate strict spot-check reviewed the first six source-ordered,
supported condition, precondition, exception or temporal qualifications
in each graph. Two OpenAMIP and three OpenBMIP paraphrases preserved the
cited meaning and modality within their parent context. Examples of
errors include OpenAMIP exclusivity and an OpenBMIP `should` strengthened
to `must`. The OpenAMIP sample includes a legal licensing passage treated
as a supported relationship. The OpenBMIP sample includes supported
qualifications attached to unresolved component assertions. This small,
correlated sample remains identical across the before/after graph and
cannot estimate corpus-wide authority or applicability accuracy. Notes
and original graph references are in the evaluation workspace.

## Earliest remaining failures

| Earliest stage | Evidence from the two corpora |
| --- | --- |
| Source extraction and entity resolution | OpenAMIP `a` and `s` lack projected operative declarations. The indexed `F message` occurrence is in revision history. The OpenBMIP power query and IFL calibration pilot identities lack operative indexed declarations under the matched profile. |
| Source authority | The authority model withholds current OpenAMIP table rows as examples. The candidate OpenBMIP worked frame duplicates an operative wire code on a different registry identity. The final wire review withholds its example occurrence without merging the identities. |
| Applicability and relationships | Nearby assertions can mention a message without establishing ownership. The graph preserves the candidates and relationships. Their existence supplies no typed payload or behavior rule. |
| Qualification completeness and semantic formalization | The new stage covers one unconditional wire literal only. Conditional fields, parameter comparisons, defaults, effects, and context guards remain unformalized. Legacy model qualification decisions are still available for review. |
| Task context | Complete task profiles correctly remain blocked. The archived independent pilots require field bindings, absence semantics, framing or payload boundaries, and behavior predicates. |

## Regression and reproduction

The saved model-reviewed IR and an offline identity replay of each
resumed checkpoint copy were byte-identical. Original source and
checkpoint hashes stayed unchanged during replay. The offline provider
address was closed, so successful replay establishes zero inference
requests. With projection disabled, schema 1 exports match the baseline
bytes. Independent UTF-8 byte slicing confirmed all 4,661 exact evidence
quotes. The final release also passed the synthetic clean/resume/replay
regression with the mock inference endpoint closed during identity replay. Normal
analysis resume with all evaluations cached also succeeded for both
archived checkpoints with the provider address closed and emitted the
same IR bytes.

Fresh end-to-end runs with the final binary and interpretation enabled
matched the resumed and offline-replayed IR byte for byte for both
protocols. OpenAMIP took 15m 57s and OpenBMIP took 21m 37s on separate
local endpoints sharing the GPU. The two clean runs recorded 197 and
248 requests, respectively. OpenAMIP evaluated 216,731 prompt tokens
and produced 83,107 completion tokens. OpenBMIP evaluated 301,294 prompt
tokens and produced 145,985 completion tokens. The publications matched
the historical drafts across 78 OpenAMIP and 90 OpenBMIP files after
accounting for the relocated source path in each manifest.

| Corpus | Identical fresh, resumed and offline replay IR SHA-256 |
| --- | --- |
| OpenAMIP | `71eb49149a9d25a0c09cc69b5537f66c79bbf0793d0ecb70095232c7e0be6e4a` |
| OpenBMIP | `aa59aa915510b518c9fdbf93ed723d66800ba7349727d55a3ed6d87e5b943e91` |

The baseline Cargo run passed 565 tests. The final candidate passed 573
tests with `cargo test --locked --offline --all-targets`, strict Clippy
with `cargo clippy --locked --offline --all-targets -- -D warnings`, and
`CARGO_NET_OFFLINE=true TERM=dumb just build-release`. Formatting of changed
Rust files passed. Repository-wide formatting still reports existing
differences in `src/bin/aifix.rs` and `src/cli/commandline.rs`.

The sibling workspace `../aiagents6-evaluation` contains pinned binaries,
the generated Cargo lockfile, copied sources and checkpoints, logs,
independent verification, exact inference requests for Rust generation,
and `metrics.json`. Its scripts retain the matched extraction settings
and explicitly unset the review path. The historical harness is available
from `git archive 12ec7c9 experiments/message_model`. For reproduction
with a compatible completed checkpoint, set the original matching
profile, run a normal resumed analysis with
`AIFIX_MESSAGE_IDENTIFIER_LIMIT=32`, and compare its schema 3 export
with offline `AIFIX_IDENTITY_REPLAY=1`. Reproduce the task-selection
commands using the original source and emitted graph identifiers.
Use the archived generator and sandboxed verifier with fixed independent
tests. [Task commands](../semantic_ir.md#automatic-message-projection)

## Changed files

The production workflow changes are in `chunked_transform.rs`,
`semantic_ir.rs`, `message_projection.rs`, `message_identifier.rs`,
`message_semantics.rs` and the `aifix_message_context` binary. Mirrored
regressions cover exact witnesses, table column evidence, dependency
handling, identity ambiguity, workflow integration and offline replay.
README, TODO, current status and the Semantic IR contract describe the
new behavior. Protocol sources, reviewed fixtures, generated Rust and
benchmark outputs remain in the sibling workspace.

## Merge readiness

The merge blockers are missing operative pilot declarations, incomplete
payload and behavior facts, and the authority recall regression in
OpenAMIP. The finished branch provides an independently exercised
discriminator task and a readiness gate that withholds the larger tasks.

Non-blocking limitations include the optional model configuration,
scope limited to a small independently audited discriminator set, and
pre-existing repository-wide formatting differences. The graph-only
export supports legacy consumers during the schema 3 transition.

AIAGENTS7 should recover operative pilot declarations before broadening
the formalization schema. Use the existing table geometry, source
authority and applicability review to distinguish normative definitions,
worked examples and revision entries. Then evaluate one optional or
conditional payload and one behavioral predicate per protocol against
the existing independent verifier.

Suggested squash-merge commit message

`Project source-grounded message identities and gate implementation tasks`

**NOT READY FOR MANUAL MERGE**
