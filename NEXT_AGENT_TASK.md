# Active assignment — Rust-only qualification and repository cleanup

Branch: cleanup/rust-only-qualification
Base: e73138a6a91ab18097900190c02794272fe54c21

Read AGENTS.md and BACKLOG_AGENT_TASK.md first. This is a behavior-preserving cleanup, not a semantic extraction redesign. The user explicitly requires Rust only. Do not advance to semantic feature work until this cleanup is qualified; leave remaining semantic tasks in the backlog.

## 1. Inventory and baseline

Inventory all tracked Python files, interpreter invocations, dependencies, CI steps, build recipes, documentation commands and generated executable scripts. The merged change includes 34 Python files under tests/qualification alone; inspect the entire repository rather than assuming this is the total. Map each tool, CLI option, test case, fixture, negative control, output format and reproduction command to its purpose and callers. Identify duplicate or obsolete functionality with evidence. Capture the existing test inventory and run available baseline qualification on matched inputs before removing anything. Preserve historical reports and original fixtures, including compressed archives and provider transcripts.

## 2. Consolidate and port

Implement shared Rust qualification modules for fixture loading, exact request/reply replay, loopback provider, request counting, checkpoint isolation, manifest/IR/master comparison, per-property loss ledgers, metrics and experiment orchestration. Reuse existing production types and serialization where appropriate, while keeping independent expected outcomes independent of the code being tested. Use Cargo integration tests for assertions and a small number of Cargo binaries or an xtask for explicit experiments and repeatable qualification commands. Avoid one binary or module per old script where common functionality suffices. Preserve CLI capabilities and machine-readable result semantics, or document explicit equivalent replacements. Do not introduce a second semantic model, new production feature switches, protocol-specific production logic or unnecessary dependencies. Port Python test assertions and failure paths before deleting their originals. Remove obsolete tools only with a documented equivalent or evidence that no unique coverage or capability is lost.

## 3. Remove Python dependencies

Remove repository-owned Python executable code, Python test infrastructure and interpreter invocations, including hidden subprocess dependencies and obsolete build/CI recipes. Update current README, task backlog and reproduction instructions to use Rust commands. Historical reports may retain original commands as historical evidence; annotate replacements where necessary. Preserve JSON, Markdown, archives and Rust consumer fixtures. Existing shell build wrappers and declarative CI/configuration are permitted; do not move Python logic into shell. Add a Rust or CI repository guard against reintroducing Python implementation or test dependencies, with negative controls. Check the actual tracked tree and active commands.

## 4. Regression qualification

Use identical inputs and compare baseline versus candidate at saved JSON master, saved Semantic IR and compatible checkpoint boundaries. Preserve the latest seven verified full codecs A/E/F/K/M/a/c and eight complete directional contracts on the exact available Rev F checkpoint; preserve the archived 13-scope positive control and OpenBMIP 40-scope saved IR. Preserve 107 historical consumer cases, 19 checkpoint comparisons and 40 saved-master cases including two expected rejections where inputs remain available. Preserve the 983-test baseline and all unique Python assertions (previous report 21 Python tests, inventory actual current count). Compare generated Rust, persistent consumer tests, JSON master, evidence and manifests byte-for-byte wherever deterministic; explain any intentional tooling-only output changes. Test negative review, malformed responses, interrupted continuation, repeated completion, offline zero HTTP, exact request matching, and failure reporting. Never substitute missing historical inputs or migrate incompatible checkpoints. Run cargo fmt --all -- --check, cargo test --all-targets, cargo test --release --all-targets, strict Clippy and the release build. Demonstrate qualification without Python installed or accessible to the project. No fresh production extraction is required for a behavior-preserving cleanup unless a concrete regression requires it; preserve original checkpoints.

## 5. Acceptance and reporting

Report before/after tracked Python files, interpreter dependencies, Rust and migrated test cases, matched semantic counts, verified identities/scopes, failed checks, publication differences, provider calls/tokens, elapsed time and remaining limitations. Include a mapping of old tools/tests to Rust replacements, reproducible commands and commit IDs. Record unavailable inputs explicitly. Keep the older 13→11 contract / 101→98 requirement incident in the backlog as unresolved; do not claim it repaired. State CLEAN REQUIRED and justify it. Follow incremental local commit policy in AGENTS.md, ignore unrelated Cargo.lock and config changes, no PR, no merge, no master commits, no push without permission. Do not spend the default time budget on redundant work; if cleanup completes early, consolidate and report rather than expanding into unrelated semantic development.

## Local qualification checkpoint

The cleanup implementation is at `6055d59`. All 50 tracked Python files and all 56 interpreter dependency and invocation entries were removed. The CI guard reports zero of each. All 23 original Python tests have Rust equivalents. The original source documents, response archives and consumer oracles remain available.

The isolated check of the user-supplied Rev F run reproduced A/E/F/K/M/a/c, eight complete directional contracts, 57 typed parameters and 251 semantic records across the saved master, saved IR and compatible checkpoint. The three boundaries made zero provider requests. The independent Rev F source oracle continues to flag the existing missing `muteTime` unit in that seven-codec input. The historical 11-codec input passes the same source oracle.

The Rust runner matched all 19 checkpoint pairs, all 40 saved-master cases including two expected rejections, the 13-scope recorded continuation and the 40-scope saved OpenBMIP IR. The dynamic adapter ran all 107 original consumer cases. The details, commit history, planned command replacements and remaining input limitations are in the [Rust qualification review](docs/reviews/rust_qualification.md). Logs and isolated fixtures are local under `target/rust-qualification`.

The local acceptance checks passed with Python absent from `PATH`. Formatting, strict Clippy and the release build passed. Debug and release each passed 1,011 tests. Recommend manual merge review of the tooling cleanup. The remaining limitations are direct PDF extraction without Poppler and the unavailable original `matched-archived` raw IR. Historical matches and the supplied-text BNF path are recorded in the review.

**CLEAN REQUIRED: NO.** The cleanup leaves the original schema-36 inputs replayable. Use the existing checkpoints on isolated copies. Keep the older 13→11 contract and 101→98 requirement incident in the backlog until its exact inputs and paired publications are available.
