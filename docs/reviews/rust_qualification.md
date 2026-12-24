# Rust qualification cleanup

The cleanup branch starts from production revision `e73138a6a91ab18097900190c02794272fe54c21` and assignment revision `1af58e7`. It changes build and qualification code. The semantic workflow and checkpoint schema are unchanged. Existing source fixtures, consumer vectors, archives and recorded provider replies are preserved.

## Tool and test inventory

The starting tree contained 50 tracked Python files. Of these, 47 were under `tests/qualification`, with three more covering the build driver, publisher conversion and its tests. The suites defined 23 test methods across four files. The Rust production baseline passed 983 tests. The final tracked inventory reports zero Python files and zero active interpreter dependencies. CI runs the Rust guard, whose test covers a script, an extensionless shebang, a shebang in a file with an unrelated extension, a build recipe and a multiline Rust subprocess invocation.

| Original tool or group | Rust replacement |
| --- | --- |
| `build.py` | `scripts/build_tasks.rs` supports the existing Just build, test and pull recipes. The local build driver was exercised. The remote pull recipe was outside the verification run. |
| \`recover_bnf_conversion.py\` and \`test_recover_bnf_conversion.py\` | `recover-bnf` and two independent Rust tests cover unique anchoring, Unicode and CRLF byte mapping, ambiguity and negative controls. PDF text comes from Poppler or supplied form-feed-separated pages. The supplied-text route passed. The executor lacks Poppler for an end-to-end PDF comparison. |
| `wire_applicability_boundaries.py`, `source_driven_call_cost.py`, `wire_applicability_history.py`, `wire_applicability_gauge.py`, `wire_applicability_trace.py` | `boundaries`, `call-cost`, `wire-history`, `gauge`, and `wire-trace` retain the owner-level checks, receipt costs, positive and declined histories, locator controls and source evidence. `wire-history` stores the controlled input and the replay under separate directories within its output. |
| `replay_completion_responses.py`, `replay_semantic_collection.py` | `replay` and `checkpoint` cover ordered replay, exact matching and archived reply bytes, bounded interruption, unconsumed receipt detection, local comparison, counted offline round-trips and unchanged rejection of incompatible checkpoints. `checkpoint` stores its copied source and generated outputs under `OUTPUT/document`. |
| `semantic_loss_ledger.py`, `semantic_loss_ledger_test.py`, `semantic_field_history.py`, `semantic_recovery_metrics.py`, `semantic_field_conditions.py` | `loss-ledger`, `field-history`, `metrics` and `field-conditions` retain exact request and evidence alignment, stage loss detection, source accounting, per-owner continuation changes, publication invariance and independent field proof. Ten Rust tests port the original ledger and history assertions. The field qualification retained four additions, rejected five forged records and passed three Cargo consumer tests. |
| `matched_rust_corpus.py`, `obligation_snapshot_matrix.py`, `reliable_snapshot_matrix.py`, `source_driven_matrix.py` | `matrix master` runs the same-revision byte comparison, the typed corpus with `--typed-corpus`, or a witnessed cross-revision comparison with `--historical-policy obligation\|reliable\|source`. `historical-master` and `historical-corpus` verify saved outputs and their inventories. |
| `obligation_checkpoint_matrix.py`, `reliable_checkpoint_matrix.py`, `source_driven_checkpoints.py`, `reliable_ir_boundary.py`, `source_driven_ir.py` | `matrix checkpoint` runs the byte comparison or the matching `--historical-policy`. `historical-checkpoints` checks saved outputs, `saved-ir` rebuilds from original saved inputs, and `historical-ir reliable\|source` compares the publications. Historical proof rules retain their original scope, owner, records, witnesses and readiness conditions. |
| `historical_cargo_oracles.py`, `typed_rust_codegen.py`, `typed_interval_api.py`, `obligation_typed_api.py`, `rust_publication_reuse.py` | `historical-consumer`, `consumer`, `typed-codegen`, `interval-api`, `obligation-api` and `publication-reuse` exercise the public API, dynamic historical adapter, relocation, package provenance, type rejection, concurrent publishing and repeat publication. The archived original BMIP batch provides the pinned artifact hashes for the adapter. |
| `obligation_source_records.py`, `openamip_revision_f.py`, `reliable_mixed_presence.py`, `source_driven_contracts.py`, `source_driven_nested_offsets.py` | `obligation-records`, `revf-oracle`, `mixed-presence`, `source-contracts` and `nested-offsets` retain source and case-sensitive wire contracts, altered-witness rejection, blocked mixed presence, scoped source context and the old nested-offset failure. |
| `source_driven_adverse.py`, `source_driven_history.py`, `source_driven_interruption.py`, `source_driven_modes.py`, `source_driven_prose.py`, `reliable_semantic_histories.py`, `unpack_recovery_checkpoint.py` | `source-adverse`, `source-history`, `source-interruption`, `modes`, `source-prose`, `reliable-histories` and `unpack-checkpoint` preserve controlled history, malformed and declined requests, interruption, resume, CLI mode and isolated export checks. |
| `extraction_matrix.py`, `extraction_matrix_trace.py`, `extraction_dossier_ablation.py`, `extraction_losses.py`, `extraction_pilot.py`, `extraction_pilot_validation.py`, `extraction_matrix_test.py` | `extraction-matrix`, `extraction-trace`, `dossier-ablation`, `extraction-losses`, `extraction-pilot` and `extraction-admission`, plus six Rust tests. The commands preserve the original source ranges, prompt field order, per-property scoring, refusal and abstention, exact archived requests, and independent admission controls. |
| \`hybrid_payload_proposals.py\` and \`hybrid_payload_proposals_test.py\` | `hybrid-follow-up` and five Rust tests retain isolated proposals, evidence and ownership checks, case-sensitive recovery, selective retries and preserved interruption evidence. |

The Rust executable uses one loopback provider, archive reader, package loader and family of source-evidence checks across the commands. System utilities handle Git inspection, file digests, archive decompression and optional local HTTP or PDF input. Archived request and response bytes, immutable input hashes and deterministic crate files remain comparable. Tool reports may add fields or use different JSON whitespace and float formatting. The qualification commands provide the current equivalents for Python invocations in historical reports pinned to their original revisions.

## Matched qualification

| Measure | Starting evidence | Rust qualification |
| --- | ---: | ---: |
| Revision F complete directional payload contracts | 8 | 8 |
| Revision F typed parameters / semantic records | 57 / 251 | 57 / 251 |
| Revision F verified full text codecs / identities | 7 / 7 | 7 / 7 |
| Saved JSON master, saved IR and checkpoint HTTP requests | 0 | 0 |
| Archived positive continuation scopes / identities | 13 / 12 | 13 / 12 |
| Exact archived positive requests / live model requests | 49 / 0 | 49 / 0 |
| Historical checkpoint pairs / provider requests | 19 / 0 | 19 / 0 |
| Saved-master cases / expected rejections | 40 / 2 | 40 / 2 |
| OpenBMIP saved IR verified scopes | 40 | 40 |
| Independent historical Cargo consumer cases | 107 | 107 |
| Source-ledger properties / receipts | 29 / 682 | 29 / 682 |
| Tracked interpreter files / original interpreter test cases | 50 / 23 | 0 / 23 ported |
| Interpreter dependency and invocation inventory entries | 56 | 0 |
| Rust tests, per profile | 983 | 1,011 |

All 19 same-revision checkpoint pairs matched the IR, master and generated files byte for byte with zero provider requests. All 40 same-revision saved-master cases matched, including the two original rejections for invalid payload-obligation witnesses. These matrices pin the same release production binaries on identical inputs because the workflow code did not change. Separately, the historical comparison commands checked 16 obligation, 19 reliable and 19 source-driven checkpoint pairs from their matched archived inputs, and 40 obligation, 42 reliable and 40 source-driven snapshot cases. The typed corpus checked 40 saved cases across their original baseline and candidate publications.

The user-supplied clean run at `../datasheets_txt/satcom/OpenAMIP-Standard-Version-1-17-Revision-F` reproduced codecs A/E/F/K/M/a/c and eight directional contracts at each boundary with zero provider requests. Each generated package matched the original package bytes. The manifest owners, scope decisions and counts matched. Coverage Markdown and invocation-specific completion fields differed. Saved-master and saved-IR generation matched each other byte for byte. The original source SHA-256 is `03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81`. The independent historical source oracle passed on the 11-codec archived publication. It continues to flag a missing `muteTime` unit in the exact seven-codec checkpoint. That field is already missing in the baseline, and the cleanup preserves the outcome.

The 49-call continuation matched every ordered request. It had 23 receipts reporting token usage, totaling 20,902 prompt tokens, 455 completion tokens, 242 cached tokens and 3,742.224 ms of reported model time. A controlled disconnect after request 28 and a changed request at turn 1 both produced the expected failure reports. A separate replay delegated only turn 49 to a Rust loopback fixture. The three older reliable histories matched 118, 185 and 133 archived requests. Their interruption kept nine verified scopes, and resumption matched the uninterrupted IR and all 46 active package files. The extraction matrix matched 40 archived requests across 29 trials, and its summary matched the archived JSON. The restored pilot matched another 37 archived requests, and its 64-row loss report exactly matched the archived report. The two paired dossier controls and the validator admission report matched archived JSON. No live model ran during the cleanup.

The exact Rev F boundary commands, the historical consumer and both Cargo acceptance profiles ran with Python absent from `PATH`. The restricted path contained Rust tools, compiler and linker utilities, Git, tar, xz and the checksum utility. Early restricted-path attempts omitted Git and tar, and failed at their existing dependent tests. The final restricted path includes those tools.

Formatting, strict Clippy and the release build passed. Verification took about 93 minutes from the initial inventory, including 88 minutes through the last code commit and about five minutes of final verification and handoff. All acceptance logs, including `final-head-debug.log`, `final-release-tests.log` and `final-inventory.json`, are under `target/rust-qualification`.

## Reproduce the migrated checks

Build the qualification command with `cargo build --locked --offline --bin aifix_qualify`. Use a new output directory for each command. Immutable input lists are under `target/rev-f-receive-20261223`. Reports from this cleanup are under `target/rust-qualification`.

```sh
tool=target/debug/aifix_qualify
old=target/rev-f-receive-20261223
model=Qwen3-4B-Instruct-2507-Q4_K_M-aiagents14
"$tool" guard .
"$tool" boundaries target/release "$old/recovery-harness" "$old/minimal.json" BOUNDARIES --cache-model Devstral-Small-2-24B-Instruct-2512-UD-Q4_K_XL-v1
"$tool" replay target/release/aifix "$old"/wire-fixture/document/*.md "$old/wire-fixture/continuation/receipts" REPLAY 1 49 --cache-model "$model" --audit-cache-from "$old/wire-fixture"
"$tool" matrix checkpoint BASELINE_AIFIX CANDIDATE_AIFIX "$old/recovery-checkpoint-inputs.json" CHECKPOINT_MATRIX --cache-model "$model" --jobs 3
"$tool" matrix master BASELINE_CONTEXT CANDIDATE_CONTEXT "$old/recovery-master-inputs.json" MASTER_MATRIX --jobs 4
ref=../aiagents12-evaluation/continuation-saved-qualification
"$tool" historical-consumer "$ref" "$ref/bmip" "$old/recovery-historical/amip" "$old/recovery-historical/bmip" CONSUMER
"$tool" reliable-histories ../reliable-qualification/reviewed-bin/aifix RELIABLE_HISTORY
```

The `reviewed-bin` executable is pinned by digest in the historical continuation archive. The later `final-bin` diverges at turn 101, as reported by the strict replay command. Likewise, cross-revision checkpoint comparisons require the original matching pair. The old 13→11 contract and 101→98 requirement incident remains unresolved because its input checkpoint and paired publications are unavailable. Direct publication of the three available raw IR inputs retained 9 OpenAMIP scopes, 40 OpenBMIP scopes and 7 controlled Rev F scopes. The missing original raw IR for `matched-archived` remains listed in the backlog.

**CLEAN REQUIRED: NO.** The cleanup leaves the current schema-36 checkpoints compatible. Use copies for replay and preserve the original source and provider/cache settings.

## Local commits

| Commit | Qualification scope |
| --- | --- |
| `8bb2e42` | Build driver |
| `48a7426` | Saved boundaries, call cost and publisher evidence |
| `cf846f0` | Source ledgers, archived history and consumer runners |
| `b6c5fb6` | Cargo packages, publication and hybrid proposals |
| `f7378f7` | Extraction matrix, ablation and test migration |
| `dd07c66` | Projection and hypothesis admission |
| `ec5ff9a` | Extraction pilot, loss analysis and exported checkpoint recovery |
| `967d3ef` | Controlled histories and field qualification |
| `e164efd` | Obligation records and typed API |
| `f05e7e2` | Remaining historical tools and CI guard |
| `2cf465d` | Saved IR publication and current reproduction commands |
| `6055d59` | Explicit rejection of group reports without scoped owners |
