# P0 — Repair the source-context CI regression before merging

## Active assignment

**Resume state — local repair and qualification complete. Hosted CI pending.**
The repaired code is in `8944fa2` and the test isolation is in `c912968`.
The original forced-color failure reproduced locally on `84b685f` in
normal and coverage runs. The fixed revision passed 1,048 tests in each
local debug, release and LCOV run, along with formatting, strict Clippy
and the interpreter guard. Native replay matched all 693 receipts, all
38 master and 52 Cargo package files, 19 checkpoints and 40 saved-master
cases including two expected rejections. The historical consumer passed
107 tests. [Root cause, commands and measured results](docs/reviews/source_context_ci_repair.md)

To resume, publish the current feature tip with explicit push authorization
and verify **Build & Test** and **Test Coverage** on that exact SHA. When
both are green, review the run with the user for a manual merge. If either
fails, capture its logs and continue this assignment. The next queued
timestamp assignment remains suspended until the user has merged.

Continue on `feature/source-first-atomic-extraction`, at or after `84b685f84311b491311d885bd7e559eda8f95c92`. Read AGENTS.md first. This assignment takes precedence over further semantic extraction experiments. The previous conditional timestamp assignment is preserved in BACKLOG_AGENT_TASK.md and at `git show 84b685f84311b491311d885bd7e559eda8f95c92:NEXT_AGENT_TASK.md`; do not lose its criteria or begin it before the user has merged the qualified branch.

The immediate objective is to reproduce, explain and fix the failing GitHub CI test without weakening the on-demand source-context behavior or semantic assurance. Keep the change narrowly scoped; no new extraction strategies, protocol-specific fixes, checkpoint migrations or unrelated refactors.

## Observed failure (not yet a diagnosed cause)

[GitHub Actions Rust CI run 52283340555](https://github.com/witold-k/aiagents/actions/runs/52283340555) for commit `84b685f84311b491311d885bd7e559eda8f95c92` failed in both Build & Test (job 161688704166) and Test Coverage (job 161688703970). Both logs report the same test failure:

```text
source_context_test::repair_requests_use_actual_diagnostics_and_bounded_symbol_results
tests/workflows/build_lint_test/source_context_test.rs:268:9
assertion failed: candidate.contents(0).contains("SOURCE EXCERPT: src/lib.rs")
```

The previous local report recorded 1,046 passing Rust tests per profile. That does not override the CI failure. Determine whether the divergence is a production path-resolution or diagnostics defect, a fixture/environment defect, or both. Do not assume the failing assertion itself is wrong.

## 1. Reproduce and isolate before modifying production code

- Inspect the failing job logs, CI workflow, Rust toolchain, build/lint wrappers, structured diagnostics, on-demand source selection, resolver integration and the test's fixture setup. Compare CI with local environment (including Cargo configuration, RUSTFLAGS, coverage instrumentation, working directory, path normalization, tool availability and inherited Git/Cargo state).
- Reproduce at the failing commit first. Capture the actual first repair request and the raw normalized compiler diagnostics before and after the source lookup. Use the existing `AIFIX_CONTEXT_CAPTURE_DIR` capture mechanism or targeted Rust test diagnostics; if extending instrumentation, make it safe and independent of real providers. Redact secrets.
- Locate the first point where the expected source path or excerpt is lost, suppressed or replaced. Determine whether the failure is deterministic or execution-order/environment dependent. Compare small, dependent-symbol and 1,000-irrelevant-file cases; inspect each separately. Verify whether the build actually produced the expected type error. Do not infer the cause merely from the missing marker.
- Identify the introduction point through the on-demand context changes and subsequent commits. Use a matched baseline where possible. Record the exact reproduction command and failure witness. If the hosted environment cannot be reproduced, retain that limitation and test competing hypotheses locally.

## 2. Implement a minimal evidence-based fix

- Preserve exact diagnostic-driven source selection and on-demand `symbol_to_source_resolver` lookup. The correct diagnostic-owned file and relevant dependency must be accessible without restoring repository-wide file lists.
- Correct the actual production defect if present. If the test fixture is at fault, prove the production behavior independently and repair the fixture rather than weakening the assertion. Isolate fixture state and inherited toolchain/environment settings only where justified by the reproduced failure.
- Preserve finite context budgets, bounded/deduplicated tool responses, exact relative/absolute path handling and failed/ambiguous symbol lookup behavior. Do not use a guessed source fallback, hard-coded fixture filenames in production, global inventory, or unconditional source loading. Do not skip the test under CI or coverage, silently suppress errors, or change the workflow to make a failing test disappear.
- Preserve repair output and real build/test execution; no extra LLM calls or redundant production builds to compensate for a path bug.

## 3. Mandatory regression tests

Use mirrored Rust tests and the existing scripted loopback provider, not live inference. Demonstrate the relevant new test fails against the unfixed baseline and passes with the fix wherever reproducible.
- Preserve the original test, including the first diagnostic-owned source excerpt, dependency symbol resolution, bounded repeated responses, actual repair, lint/test completion and byte-identical small vs large project requests.
- Cover the confirmed failing environmental/path condition directly, plus a contrasting working case. Where relevant, exercise a clean checkout, nested project roots, paths with spaces/Unicode, relative vs absolute diagnostic paths, alternate target/coverage environments and missing or ambiguous diagnostics. Select cases based on the actual root cause rather than adding unrelated infrastructure.
- Verify that 1,000 unrelated files add no inventory, file content, provider calls or request bytes. Ensure no incorrect file attribution or traversal outside the authorized source root. Preserve explicit document review/extraction and module documentation inputs and their scoped tool history.
- Repeat the failing test alone and under the complete test suite; test the coverage execution mode that failed on GitHub Actions. Check for fixture/order races rather than relying on one passing run. Do not adjust expected request counts unless a justified observable change is qualified and documented.

## 4. Qualification and acceptance

Run the exact CI workflow commands from the checked-in workflow where locally possible, including formatting, strict Clippy, interpreter guard, complete debug/release tests, release build and the Rust coverage/LCOV job. Preserve and compare the prior semantic qualification using the available archived inputs: native 693-request replay (zero live provider requests), 38 JSON-master files, 52 crate files, 13 verified scopes, 19 checkpoint comparisons, 40 saved-master cases including two expected rejections and 107 historical consumer checks. For unaffected inputs require byte parity and no loss of supported facts, generated APIs or verification scopes. Keep the known separate M unit witness and historical incidents visible; they are not new acceptance shortcuts. If an archive or tool is unavailable, state what was not measured.

The previous field history baseline is 262 semantic records, 46 parameters, 12 complete contracts and 13 verified scopes; do not compare this as though it were the distinct native 255-record history. Do not launch an expensive fresh production extraction for this CI-only fix.

**CLEAN REQUIRED: NO** for compatible checkpoints and existing document workspaces. An isolated clean checkout/build may be necessary to reproduce CI; it does not mean clean semantic extraction.

## 5. Reporting and handoff

Commit task changes and tests in logical increments on the existing feature branch, following AGENTS.md. Produce a concise qualification review with reproducible commands, original failure, first divergence, root cause, fix and remaining risks. Include a baseline/candidate results table:
- failing test and repeat outcomes (normal, release, coverage and hosted CI separately);
- small/large/dependent fixture request counts, bytes and time; provider calls and tokens (scripted vs live; unavailable tokens explicitly marked);
- test totals, failures, coverage and build/lint status;
- archived semantic records, complete contracts, verified scopes and identities, lost/changed records or APIs, replay and consumer outcomes;
- actual elapsed, development and consolidation time and commit IDs.

Hosted GitHub CI for the **fixed revision** must pass both previously failing jobs before recommending a merge. Local CI-equivalent success is not a substitute. Push only when explicitly authorized; if not, commit locally, give the user the push command and record hosted CI as pending. Do not create a PR, merge, or commit to master.

Follow AGENTS.md on time budgets and incremental commits, but do not expand into new semantic research or pad runtime once this scoped repair and its independent checks are exhausted. Update NEXT_AGENT_TASK.md with the exact resume state and verification evidence. When the fix is qualified, leave a clear waiting-for-manual-merge handoff; the queued timestamp/field assignment resumes on the next designated branch after merge authorization. If a necessary CI check is blocked, report the concrete unblock condition and retain the failing regression as active.
