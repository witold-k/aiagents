# On-demand source context

The repair workflow reads up to two bounded source excerpts from exact compiler locations. The diagnosis step can request one symbol lookup when a declaration's location is still unknown. The follow-up shares the two-excerpt budget. APPLY can request a named file, a line range, a symbol or a scoped directory listing. The same file tools are available to review and documentation tasks.

The runtime sends explicitly selected files and available project or workspace `AGENTS.md` files after applying the path filter. Only explicit directory selection discovers configuration files under that directory. The inventory and Rust dependency map have been removed from message construction, and the repair workflow skips the separate model call that selected already-known paths. A read or edit using an existing exact path checks that path before accessing its contents.

Symbol lookups use the pinned `symbol_to_source_resolver` revision `24781cb7f1b5c0b26101ce50c8921311efd8e385`. At most eight readable canonical candidate paths are returned, with excerpts when the candidate count fits the excerpt budget. A line containing the symbol name anchors the excerpt. The backend supplies candidate files and may associate a declaration with multiple implementation files. A qualified query or a direct range read can refine a result. The application resolves each request against current files and keeps the latest copy of identical results in conversation history. Stale-original recovery refreshes an attached input or requests an explicit reload.

Directory listing is nonrecursive. Its response is capped at 100 entries and 12,000 bytes of paths. A filename prefix narrows a truncated response. Repair and symbol excerpts can each contain at most 48 lines per file, with long lines clipped at a UTF-8 boundary. Explicit full-file reads and attachments remain available.

## Request measurements

The baseline is `e44af8637e67d8c7574f1bd4fd9d9395562688b7` with the workspace Cargo lock SHA-256 `b6f05f4090176ed11d89d0d1c904033c5f0b5939ec6cf1a7fafe17aeb469a831`. The request captures use candidate `4be78f4`. Both use Rust 1.100.1, the same fixture inputs, and the `scripted-fixture` loopback provider. The repair fixture starts with a compiler error in `src/lib.rs` and fixes the dependency in `src/settings.rs`. Both versions complete build, lint and tests.

| Completed workflow | Baseline calls | Candidate calls | Baseline HTTP body bytes | Candidate HTTP body bytes | Byte delta | Elapsed baseline / candidate |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Small repair, 4 paths inventoried at baseline | 9 | 8 | 22,054 | 22,031 | −23 | 513 / 393 ms |
| Large repair, 1,004 paths inventoried at baseline | 9 | 8 | 392,054 | 22,031 | −370,023 | 445 / 391 ms |
| Large document review | 2 | 2 | 99,204 | 28,637 | −70,567 | 152 / 107 ms |
| Large module documentation | 2 | 2 | 98,198 | 27,082 | −71,116 | 139 / 154 ms |
| Large document extraction | 2 | 2 | 7,287 | 7,287 | 0 | 45 / 14 ms |

The large-project control adds 1,000 irrelevant Rust files outside the declared module tree. Candidate repair requests are byte-identical between project sizes. Both versions use two source files, comprising the 167-byte diagnostic file and the 48-byte dependency before editing. The candidate sends the seven lines of the diagnostic file in its first request. APPLY retrieves the dependency by symbol and retains one copy of the excerpt across the deliberate duplicate tool turns. The small candidate's lookup-before-design control delivers the dependency to diagnosis and design in nine calls and 24,638 request bytes.

The review has a 38-byte document and a 33-byte project instruction. The candidate includes each once in its initial request. The baseline uses a file tool to retrieve the document on the next turn. The module documentation fixture uses a 41-byte Rust file and both versions preserve the original code under the new overview. The extraction fixtures include the same 38-byte original source and the requests are byte-identical.

On a separate filesystem trace of the review fixture, baseline `aifix` opened the irrelevant directory while assembling context. Candidate `aifix` opened the selected document and the explicitly requested `notes` directory and never opened the irrelevant directory. The trace is scoped to the real CLI process. Cargo and the fixture's cleanup run as separate processes.

These are serialized HTTP request body measurements. The scripted provider reports no input or completion token usage and has no model context window. The first baseline request caps its selection output at 512 tokens. The first candidate request caps its diagnosis output at 1,024 tokens. No compatible local model server was available on the configured wrapper path, so live-model cost and unaided repair quality were not measured.

## Publication parity

The context-only candidate at `5bab9b6` retained the same source, counts, generated files and fingerprints as the baseline for the three saved IR inputs.

| Offline input | Source SHA-256 | Complete contracts | Verified scopes | Delta |
| --- | --- | ---: | ---: | ---: |
| Revision F saved IR | `03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81` | 8 | 9 | 0 |
| OpenBMIP saved IR | `39ce8c614b134e61ca25621f64ef517ff9773f7aafbf247a52133ffb04479fc8` | 21 | 40 | 0 |
| Controlled Revision F saved IR | `03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81` | 7 | 7 | 0 |
| Exact Revision F checkpoint, saved master and saved IR boundaries | `03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81` | 8 | 7 | 0 |
| Archived Revision F, rerun with the final candidate | `03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81` | 12 | 13 | 0 |

The boundary tool measured zero provider requests across all four stages, including saved IR publication, and verified the input hashes. All 19 checkpoint pairs matched publication and input hashes with zero provider requests. The 40 saved-master comparisons matched, including two paired expected rejections. The independent historical Cargo consumers passed all 107 assertions against their matched corpus. The all-target suites also exercise the original 49-turn extraction continuation through a recorded provider.

The final candidate regenerated the three saved IR inputs. Both Revision F outputs matched the context-only comparison byte for byte. OpenBMIP retained its source, IR, master, 21 contracts and 40 verified scopes. The independent Clippy fix adds `FromStr` to the two generated SPOLARIZATION request and success-response payload enums. The existing `TryFrom` API and wire mappings use the same match arms. The crate identity and content-addressed references reflect the updated Rust.

The offline rerun of the 13-scope archive matches the original generated Rust, message records and scope counts. The manifest's completion telemetry and rendered coverage report reflect the offline invocation. The 107 historical consumer checks use their original AMIP corpus and also passed against the final OpenBMIP crate. The separate 13-scope AMIP archive uses different indexed accessors for B and could not serve as the historical AMIP input.

## CI baseline and compatibility

The original packet-contract test passed locally under Rust 1.100.1. On Rust 1.101.0, the detached baseline reproduced the generated-crate Clippy failure seen in both CI jobs. The diagnostic was `clippy::try_from_instead_of_from_str` on the generated packet `Payload`. The independent fix adds `FromStr` and delegates the existing `TryFrom<&str>` API to the same parser. The actual generated crate now qualifies on Rust 1.101.0 and tests both APIs against valid and invalid payloads. Strict Clippy also flagged two copyable closure borrows in existing code. A separate commit passes the closure by value. [Build & Test job](https://github.com/witold-k/aiagents/actions/runs/51918505896/job/160519960235) · [Test Coverage job](https://github.com/witold-k/aiagents/actions/runs/51918505896/job/160519960010)

The resolver's Rust qualification covers case, aliases, separate implementation files, ambiguity, edited and new files, and large results. Java qualification covers package-qualified types. C and C++ qualification covers both root and build-directory compilation databases, duplicate translation units and the root database's header discovery. For a database passed by filename under `build/`, the upstream header search starts in that directory. The upstream API provides no hook for filtering the files it inspects internally. The application filters returned candidates before disclosing paths or reading excerpts. Compiler-accurate locations, macro expansion by default, and filtering before upstream inspection would require resolver changes.

## Local test coverage

| Rust 1.100.1 check | Baseline | Candidate | Delta |
| --- | ---: | ---: | ---: |
| All-target debug tests passed | 1,011 | 1,022 | +11 |
| All-target release tests passed | Unmeasured | 1,022 | Unmeasured |
| All-target coverage tests passed | 1,011 | 1,022 | +11 |
| Project line coverage | 50,784 / 72,031 (70.50%) | 51,451 / 71,948 (71.51%) | +1.01 percentage points |
| LLM runtime lines covered | 374 / 974 | 616 / 853 | +242 covered lines |
| Symbol tool lines covered | 52 / 95 | 118 / 140 | +66 covered lines |

The final debug suite took 335 seconds. The release build and test commands took 92 and 486 seconds. The candidate and baseline coverage runs took 376 and 372 seconds, respectively. Formatting, strict Clippy on Rust 1.101.0 and the Rust-only guard passed. The first high-concurrency test attempt hit a Rust compiler panic inside fixture generation. The qualified runs use two build jobs, two test threads, and a short workspace temporary path.

On Rust 1.101.0, the all-features coverage run passed all 1,022 tests in 359 seconds. The 1.101.0 and 1.100.1 candidate coverage totals match. The [machine-readable results](on_demand_source_context_results.json) include per-request byte counts and publication measurements.

## Reproduction

The artifact directory is `target/source-context-qualification`. It contains exact synthetic request bodies, measurements, the baseline and context-only binaries, CI reproduction logs, the review filesystem trace and offline publication reports. Use the same lock file and Rust version to build the baseline in a detached worktree. Point the capture command at the preserved baseline binary. Use a fresh output directory for each matrix or replay. The build commands use Cargo directly because the local Justfile has no `rbuild` or `build-release` recipe.

```sh
q="$PWD/target/source-context-qualification"
export TMPDIR="$PWD/target/qtmp" CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2
mkdir -p "$TMPDIR"
AIFIX_CONTEXT_BASELINE="$q/baseline-aifix" AIFIX_CONTEXT_CAPTURE_DIR="$q/requests-qualified" \
  cargo test --locked --offline --test source_context -- --nocapture
cargo fmt --all -- --check
cargo clippy --locked --offline --all-targets -- -D warnings
cargo build --release --locked --offline
cargo test --locked --offline --all-targets
cargo test --release --locked --offline --all-targets
cargo llvm-cov --locked --offline --all-targets --json --summary-only --output-path COVERAGE_JSON

old=target/rev-f-receive-20261223
tool="$q/context-only-bin/aifix_qualify"
"$tool" guard .
"$tool" boundaries "$q/context-only-bin" "$old/recovery-harness" "$old/minimal.json" BOUNDARIES \
  --cache-model Devstral-Small-2-24B-Instruct-2512-UD-Q4_K_XL-v1
"$tool" matrix checkpoint "$q/baseline-aifix" "$q/context-only-bin/aifix" \
  "$old/recovery-checkpoint-inputs.json" CHECKPOINT_MATRIX \
  --cache-model Qwen3-4B-Instruct-2507-Q4_K_M-aiagents14 --jobs 3
"$tool" matrix master "$q/baseline-message-context" "$q/context-only-bin/aifix_message_context" \
  "$old/recovery-master-inputs.json" MASTER_MATRIX --jobs 4
"$tool" saved-ir "$q/context-only-bin/aifix_message_context" \
  target/rust-qualification/saved-ir-inputs.json SAVED_IR
ref=../aiagents12-evaluation/continuation-saved-qualification
"$tool" historical-consumer "$ref" "$ref/bmip" "$old/recovery-historical/amip" \
  "$old/recovery-historical/bmip" CONSUMER
```

**CLEAN REQUIRED: NO** for local source-context work and compatible checkpoint or saved-master replay. The scripts use isolated copies of the archived inputs. A live-model comparison requires fresh matched repair fixtures and the same model and provider settings at both revisions.

## Local commits

| Commit | Scope |
| --- | --- |
| `f76293d` | Remove eager inventories and add bounded diagnostic and symbol context |
| `0f2c013`, `5bab9b6` | Exercise the production CLI and pinned backends, and update serialization controls |
| `b5c72b6` | Qualify generated packet payload parsing with Rust 1.101 Clippy |
| `e2aa629`, `b2a5c43`, `4be78f4` | Guard exact paths and verify documentation, stale recovery and byte limits |
| `1e0d0cd` | Correct the two existing Clippy findings on copyable closure borrows |
| `0f51e8f` | Record the source-context behavior and matched qualifications |

Implementation and checkpointing took about 22 minutes from the baseline launch. Final verification and consolidation took about 16 minutes. Recommend manual merge after the normal branch CI confirms the local suite results.
