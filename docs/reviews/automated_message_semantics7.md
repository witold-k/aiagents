# AIAGENTS7 automatic message semantics and verified generation

## Baseline and scope

The stated starting revision was `b061358`. The working branch
`feature/automated-message-semantics` already contained the AIAGENTS7
implementation when this consolidation began: `f1ae661` is 28 commits
past `b061358`, and the working tree was clean apart from a regenerated,
untracked `Cargo.lock`. This review therefore validates and finishes the
existing attempt instead of repeating it. No application domain or
architectural redesign was started.

The objective is the minimum automatic milestone:

- nonempty outgoing payload semantics for OpenAMIP and OpenBMIP;
- at least one meaningful behaviour rule per protocol;
- a ready typed task for each verified implementation;
- generated Rust code;
- independent tests executed outside the generation prompt.

Source documents, checkpoints, model logs, generated Rust and verifier
tests stay in the sibling evaluation workspace
`../aiagents7-evaluation`. They are not committed to the production
repository. The production change is the generic schema-4 formalization
and task-preparation path.

## Architecture

- Semantic IR schema 4 adds a typed `message_semantics` map on top of the
  schema-3 `message_index`. Records use the existing `Finding` assurance
  vocabulary. Automatic formalization emits `model_supported` facts;
  `structural` subjects remain distinct.
- The automatic stage covers document framing, message subjects and
  operative definitions, payload contracts, cardinality, positional and
  keyed parameters, typed value domains, presence, units, and bounded
  behaviour rules. It records unresolved aspects as `unknown` issues with
  exact evidence instead of inventing facts.
- `aifix_message_context --prepare-ir` walks the dependency closure for
  `framing`, `framed_payload`, `payload`, `behavior`, `response_payload`
  and `empty_wire_payload` profiles. It validates the source fingerprint,
  evidence spans and assurance policy. `--allow-model-supported` is
  required for these tasks, so model-supported facts cannot be mistaken
  for reviewed facts.
- Saved formalization reviews are keyed by a fingerprint of the offered
  interpretation context. A stale fingerprint is withheld during
  identity replay; the workflow never promotes an old model decision
  silently. Prompt or context changes therefore require a fresh model
  pass for that profile.
- The external generator lowers typed contexts to Rust. Framing,
  selectors, payload codecs and behaviour predicates are emitted
  deterministically where the typed model is complete. A model-generated
  behaviour body was also used in the OpenBMIP task. Test code and
  expected results stayed outside the model prompt.

## Matched evaluation

The two original documents and completed schema-34 checkpoints were
copied into the sibling workspace. Both arms resumed the existing
baseline checkpoint; this is a matched automatic-formalization
evaluation, not a from-scratch document extraction. The automated arm
used Qwen3 4B Instruct 2507 Q4_K_M with checksum
`3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597`.
Human-reviewed message semantics and the independent tests were not
available to the extraction or generation prompts.

| Metric | OpenAMIP | OpenBMIP |
| --- | ---: | ---: |
| Semantic IR schema | 1 → 4 | 1 → 4 |
| Graph nodes / edges | 3,927 / 4,372 → 3,977 / 4,457 | 8,741 / 9,201 → 8,813 / 9,333 |
| Indexed identities (resolved / conflicting) | 0 → 33 / 0 | 0 → 37 / 1 |
| Model-supported wire discriminators | 0 → 23 | 0 → 0 in the payload IR |
| Formalized semantic records | 0 → 26 | 0 → 16 |
| Model-supported / structural / unknown records | 0 → 21 / 4 / 1 | 0 → 10 / 3 / 3 |
| Payload contracts | 0 → 3 | 0 → 2 |
| Behaviour rules | 0 → 4 | 0 → 1 |
| Ready implementation tasks | none → `framed_payload` | none → `payload` and `behavior` |
| Independently verified generated suites | 4/4 + 1/1 | 3/3 |

The OpenAMIP representative run made 266 completion calls and produced
86,584 completion tokens in 13m 40s. Its typed records describe ASCII
line framing, `A` interval control, `F` execution timing, `a` alive
interval and `s` transmit control. The `s` payload remains incomplete
and is recorded as an issue; it is not used by the verified task.
`F` has an optional keyed `time` value and an early-execution rule.
`a` has a required integer interval and a stop rule.

The OpenBMIP representative run made 25 completion calls and produced
853 completion tokens in 1m 48s; a later broad gate run made 249 calls
and 20,752 completion tokens. The payload IR formalizes an empty
`GPOLARIZATION` request and the nonempty `SPOLARIZATION` request with a
required canonical `H`, `L`, `R` or `V` value. The behaviour rule changes
the polarization setting only when the device has an internal
polarization switch. Other messages retain explicit `unknown` issues;
they are not presented as complete.

These are model-supported facts. The independent suites verify the
generated Rust against source-derived expectations; they do not
independently prove that every extracted fact is complete or that the
model interpreted every source clause correctly. No model-supported fact
was promoted to `reviewed`.

## Generated Rust

| Task | Input | Generation | Independent checks |
| --- | --- | --- | ---: |
| OpenAMIP `a` and `F` framed payload | `framed_payload` from schema-4 IR | Deterministic codec and timing lowering | 4/4 |
| OpenAMIP numeric bounds | Same context | Supplemental suite | 1/1 |
| OpenBMIP `SPOLARIZATION` payload | `payload` from schema-4 IR | Deterministic codec | 3/3 |

The OpenAMIP module parses and encodes `a` and `F` messages with exact
ASCII delimiters, case-sensitive selectors, optional `time=`, finite
decimal handling and canonical line round-trips. Its timing action runs
immediately when the deadline is absent or already past. The OpenBMIP
module decodes and encodes the four canonical polarization values,
rejects empty, lowercase, compound and unknown tokens, and requests a
value change only when the runtime switch flag is enabled.

`experiments/message_model/verify.py` compiled each module with the
current Rust compiler inside `bwrap --unshare-all --clearenv`. The
sandbox exposes only `/usr`, the Rust sysroot, `/bin`, `/lib`, `/lib64`
and a temporary work directory. Test sources and expectations were fixed
before the run and were not supplied to the model. All three suites
passed in this consolidation.

## Reproduction and replay

The automatic arm ran the extraction task with
`AIFIX_MESSAGE_IDENTIFIER_LIMIT=32`, `AIFIX_ANALYSIS_ONLY=1` and
`AIFIX_FORMALIZE_MESSAGES` naming the selected `document` and message
targets. The evaluation scripts explicitly unset
`AIFIX_MESSAGE_REVIEW_JSON`. The final binary was used to rebuild every
task context:

- OpenAMIP `framed_payload`, `payload` and `behavior` contexts are
  byte-identical to the archived automatic contexts.
- OpenBMIP `payload` and `behavior` contexts are byte-identical to the
  archived contexts when prepared from the archived schema-4 IR.
- `emit_line.py` + `emit_historical_amip.py` reproduce the OpenAMIP
  implementation byte for byte; `emit.py` reproduces the OpenBMIP codec
  byte for byte, and the archived model reply supplies the behaviour body.

An offline identity replay of the OpenAMIP checkpoint with the final
binary reproduces the archived schema-4 IR byte for byte and leaves the
source and checkpoint hashes unchanged. The OpenBMIP archived schema-4
IR was produced before the final prompt-fingerprint change. The final
binary therefore conservatively withholds those saved formalization
reviews on replay and exports schema 3 instead of silently reusing
possibly stale decisions. The archived contexts and generated code remain
reproducible from the archived IR, but reproducing the OpenBMIP schema-4
records from the checkpoint requires a fresh model pass. The local model
wrapper was not present in this environment, so that pass was not run
again during consolidation.

## Verification of the repository

- `cargo test --all-targets`: 602 tests passed (364 unit, 227 integration,
  10 configuration, 1 path-fragment; remaining harnesses have zero
  tests). Log: `/tmp/opencode/aiagents7-test.log`.
- `cargo clippy --all-targets -- -D warnings`: passed.
- `cargo build --release --bin aifix`: passed.
- Changed Rust files pass `rustfmt --check`. Repository-wide formatting
  still reports the pre-existing differences in `src/bin/aifix.rs` and
  `src/cli/commandline.rs`.
- `Cargo.lock` remains untracked, matching master, which deliberately
  removed it at `1d0a628`. No lockfile change is part of this branch.

## Known limitations

- OpenAMIP `s` payload semantics are incomplete; the representative
  verified task uses `a` and `F`.
- OpenBMIP `IFLCALSTATUS`, the IFL calibration response and several other
  messages retain unresolved payload or behaviour issues. The verified
  task covers `SPOLARIZATION` only.
- The final OpenAMIP and OpenBMIP measurements used resumed baseline
  checkpoints. Full document extraction was not repeated from scratch.
- OpenBMIP schema-4 checkpoint replay is conservative under the final
  prompt fingerprint and falls back to schema 3. A fresh model pass is
  required to repopulate those records.
- Model-supported facts are not independently verified source truth.
  Independent evidence scoring of discriminator recall and fact accuracy
  across the full specifications remains outstanding.

## Merge readiness

The minimum milestone is met for the archived automatic runs: both
protocols have nonempty payload semantics, at least one behaviour rule,
a ready typed task, generated Rust and passing independent tests. The
final production path validates evidence, requires an explicit
model-supported assurance policy, and withholds stale or incomplete
facts. The remaining gaps are coverage and reproducibility limitations,
not silent semantic promotion.

Suggested squash-merge commit message

`Formalize automatic message payloads and verified generation tasks`

**READY FOR MANUAL MERGE**
