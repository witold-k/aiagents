# Source-context repair under colored Cargo diagnostics

The Build & Test and Test Coverage jobs for `84b685f` both failed before
completing their test step. The reported failure was the missing first
`SOURCE EXCERPT: src/lib.rs` in the repair fixture. The public job metadata
confirms both failing steps. The raw hosted logs endpoint returned HTTP 403
without authentication. The failure text comes from the task handoff and
was reproduced independently at the exact revision in a clean local archive.
[Build & Test](https://github.com/witold-k/aiagents/actions/runs/52283340555/job/161688704166) · [Test Coverage](https://github.com/witold-k/aiagents/actions/runs/52283340555/job/161688703970)

## First divergence

The checked-in workflow forces `CARGO_TERM_COLOR=always`. The setup action
sets warnings-as-errors Rust flags by default. Local Linux tooling used
Rust and Cargo 1.100.1 and cargo-llvm-cov 0.9.2. The same test passed with
color disabled and failed with color forced. In both cases the nested
Cargo build produced the expected type error E0308. The original captured
compiler location lines are below. The visible `\e` spells a single ESC
byte in the colored output.

```text
 --> src/lib.rs:2:27
 \e[1m\e[94m--> \e[0msrc/lib.rs:2:27
```

The build wrapper captures stdout and stderr. The resulting build report
preserved the escapes and the source lookup split on the first location
colon. On the colored path, it tried to resolve the styled arrow and file
prefix together. That produced no exact file match. The first scripted
request still contained E0308 and the compiler's displayed source line,
but it lacked the independent diagnostic-owned excerpt. The later
dependency lookup could find `settings::default_limit` and complete the
repair, so successful editing and test execution alone missed this failure.
The regression begins at `167ece9`, which replaced model-selected paths
with direct use of compiler locations. The source probe at `453ec0b`
failed against the unchanged `84b685f` production code in both the
original and new colored tests. [Toolchain action defaults](https://github.com/actions-rust-lang/setup-rust-toolchain/blob/v1/action.yml)

The fix at `8944fa2` removes ANSI SGR styling from the bounded diagnostic
once, before both exact path selection and prompt assembly. Location text,
UTF-8 paths, line numbers and raw build results are preserved. Scope,
budgets and saved tool history follow the existing policy. A separate
fixture problem appeared only when concurrent Cargo jobs contended for the
shared cache. Their changing lock messages invalidated byte equality.
Commit `c912968` gives each dependency-free fixture a private Cargo home.
The original test remains, with request capture moved before the assertions
so a future failure retains all three traces.

## Reproduction

From the repository root, use the local Cargo cache and an isolated result
directory. The baseline uses the checked-in dependency lock fixture.
The targeted build uses the same CI color setting in both coverage and
normal test configurations.

```bash
mkdir -p target
work=$(mktemp -d "$PWD/target/repro-context-color.XXXXXXXX")
mkdir "$work/old"
git archive 84b685f | tar -xf - -C "$work/old"
cp tests/qualification/fixtures/atomic-captured/structural-binding-cargo.lock "$work/old/Cargo.lock"
(
  cd "$work/old"
  export CARGO_TARGET_DIR="$work/baseline-build"
  CARGO_TERM_COLOR=never cargo test --locked --offline --test source_context repair_requests_use_actual_diagnostics_and_bounded_symbol_results
  status=0
  CARGO_TERM_COLOR=always RUSTFLAGS='-D warnings' cargo test --locked --offline --test source_context repair_requests_use_actual_diagnostics_and_bounded_symbol_results || status=$?
  test "$status" -eq 101
)
CARGO_TERM_COLOR=always AIFIX_CONTEXT_CAPTURE_DIR="$work/candidate" \
  cargo test --locked --offline --test source_context -- --nocapture
```

The forced-color baseline command exits 101. Copy the test file from
`453ec0b` over the archived test file to capture the pre-fix requests
with `AIFIX_CONTEXT_CAPTURE_DIR`. The whole original and candidate build
traces are stored locally under `target/source-context-ci`.

## Local CI and request results

| Check | Baseline `84b685f` | Fixed code |
|---|---:|---:|
| Original debug fixture, no forced color | Pass | 3/3 repeated passes |
| Original debug fixture, forced color | Fails on missing excerpt | 3/3 repeated passes |
| Archived release fixture, plain / colored | Pass / fail | Forced-color suite passes |
| Local Cargo build, guard and strict Clippy | Hosted build and guard passed, Clippy skipped | Pass |
| Full local debug tests | 1,046 on the preceding qualification profile | 1,048 passed |
| Full local release tests | 1,046 on the preceding qualification profile | 1,048 passed |
| CI-equivalent LCOV job, forced color | Fails on original fixture | 1,048 passed, LCOV generated |
| Line coverage from completed reports | 54,258 / 75,693 (71.68%), preceding profile | 54,275 / 75,714 (71.68%) |
| Hosted Build & Test / Test Coverage | Fail / fail | Pending publication to the feature branch |

The local coverage replay of the exact old code had one failing test and
stopped before emitting LCOV. The completed baseline percentage is from
the preceding archived coverage run. Fixed local CI ran the checked-in
build, guard, test, Clippy and LCOV commands with Cargo offline against
cached dependencies. Formatting, strict all-target Clippy and the locked
release build also passed. Three concurrent runs of all five source-context
tests passed, as did a clean archive of `c148810`. The original focused
test passed both release repeats and both coverage-instrumented repeats.
The archived release test binary used identical Rust sources
from `2f13f95`; the clean debug and coverage reproductions used `84b685f`.

| Fixture during the forced-color test run | Old captured calls / bytes / ms | Fixed CI-equivalent calls / bytes / ms |
|---|---:|---:|
| Small | 8 / 26,129 / 403 | 8 / 22,052 / 652 |
| 1,000 irrelevant files | 8 / 24,995 / 342 | 8 / 22,052 / 594 |
| Dependent-symbol diagnosis | 9 / 27,902 / 384 | 9 / 24,662 / 609 |

The timings are individual observed wall times under concurrent builds.
The old and new captures used different absolute fixture roots. Old
small and large requests also differ because Cargo put two cache-lock
lines in the small run. In the fixed tests, eight small and large request
bodies matched byte-for-byte, and all nine dependent-symbol request bodies
matched between color modes. The old plain-output requests and fixed
forced-color requests also matched after substituting only their
absolute fixture root. Each provider was a scripted loopback stub.
Token usage was unavailable and live inference calls were zero.

## Archived publication qualification

The matched baseline is the qualified `84b685f` release behavior.
The native input starts from the original Markdown bytes
`03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81`
and its 693-receipt capture. The field run republishes the original source
and saved schema-18 IR, then compares it to the qualified schema-19 master.
The field baseline manifest has SHA-256
`dc1ad3c0a1257b5abee612c169bd5a3b65a07b2eac8f4cfa54b249bfc4dd447b`.

| Matched history | Records / parameters | Complete contracts | Verified identities / scopes | Exact master / crate files |
|---|---:|---:|---:|---:|
| Native source replay, baseline → fixed | 255 / 50 → 255 / 50 | 13 → 13 | 12 / 13 → 12 / 13 | 38 / 52 |
| Archived field republication, baseline → fixed | 262 / 46 → 262 / 46 | 12 → 12 | 12 / 13 → 12 / 13 | 38 / 52 |

Every native request replayed with zero mismatches and zero live calls.
The outer generation report differed only in elapsed counters. The 19
compatible checkpoint comparisons and 40 saved-master comparisons all
matched, including the two existing invalid y payload-witness rejections.
The original 19 checkpoints and 962 saved-master input files retained
their hashes. The native and field external source consumers each passed
11 tests. Saved OpenAMIP and OpenBMIP IR matched their prior file contents
and retained nine and 40 verified scopes respectively under the archived
operator policy. The historical external consumer passed all 107 checks.
No supported fact, typed API or verified scope changed. The earlier
seven-scope M muteTime unit failure and the missing historical originals
remain tracked separately. [Prior semantic evidence](research_guided_structural_binding.md)

For a fresh local comparison use the pinned native and field inputs in the
linked review. Invoke `aifix_qualify matrix checkpoint` with the old and
new `aifix` binaries and `matrix master` with the old and new
`aifix_message_context` binaries using the 19- and 40-case input lists in
`target/rev-f-receive-20261223`. The repaired run used strict byte
comparison at both boundaries. The reports, binary hashes, test logs, LCOV
file and per-fixture request data are under `target/source-context-ci`.

## Handoff

The repaired branch is ready for hosted qualification. Both previously
failing GitHub jobs must pass for the exact submitted revision before a
manual merge. The user can publish the feature branch with
`git push origin feature/source-first-atomic-extraction`. The timestamp
assignment stays queued until the user completes the merge.
**CLEAN REQUIRED: NO** for existing document workspaces.

Local execution took 10m 30s, including 8m 26s of investigation and implementation and 2m 04s of consolidation. The scoped local checks are exhausted. The remaining acceptance condition requires a hosted run on a published revision. Continued semantic work is gated on the manual merge.
