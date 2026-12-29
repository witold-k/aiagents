# Rust-only cleanup and migration

## Today's assignment — cleanup only

Read AGENTS.md first, including its strengthened Rust-only rule. Continue on
`feature/production-codec-recovery`. Begin from the latest pushed commit
and record the exact revision. Local incremental commits are authorized and
required. Do not push without explicit permission. Do not create a PR,
merge or commit to master.

The user has observed Python helpers during earlier agent execution.
Today's sole engineering assignment is to locate all project-owned Python
implementation and tooling, including temporary and private helpers,
replace required functionality with Rust and prevent recurrence.
The latest pushed repository had no tracked .py files. This is not evidence
that the user's private qualification workspace is clean.

The catalogue-admission correction is deferred in BACKLOG_AGENT_TASK.md.
Its complete assignment is pinned at `git show 7862a7b:NEXT_AGENT_TASK.md`.
Do not undertake semantic extraction changes, code-generation redesign,
model comparisons or unrelated backlog work today. Continue autonomously
through the remaining independent cleanup items if one is blocked.

**CLEAN REQUIRED: NO** for document extraction. Do not delete checkpoints,
re-extract production inputs or run fresh model inference just for this
cleanup. Use preserved receipts and existing test inputs.

## 1. Inventory all project-owned executable tooling

- Read repository instructions and the existing Rust interpreter guard,
  CI and build recipes. Inspect tracked, untracked and ignored task-owned
  files, Rust subprocess launches, executable examples in documentation,
  shell heredocs and launcher/configuration references. Find Python
  launchers even when the file has no .py suffix. Inspect notebooks and
  inline interpreter invocations. Use ordinary shell inspection and Rust
  tools. Do not use Python even to search, convert, test or report.
- Inspect the actual local aiagents development workspace, relevant private
  qualification directories, agent-created fixture servers, recorders,
  comparison scripts, generated temporary helpers and previous task-specific
  temporary paths where accessible. Use the reproduction guides to locate
  saved experiments. Do not indiscriminately inspect or modify unrelated
  user projects, third-party packages, virtual environments or OS tools.
- Distinguish active project-owned code, obsolete helpers, executable
  references, third-party tools, inert negative test data, archived logs
  and documents mentioning Python. AIAGENTS may analyze source files that
  use Python. Do not remove its ability to handle such input.
- Record each finding by location, role, caller, required behavior,
  ownership, whether reachable and proposed migration. Record inaccessible
  directories and uncertainties. Preserve the user's uncommitted changes,
  original raw responses, input hashes and existing result artifacts.
  Do not hide violations through ignore patterns, file extensions or
  deleting evidence.

## 2. Migrate required functionality to Rust

Use existing Rust modules, tests, examples and aifix_qualify subcommands
where they implement the same behavior. Extend them for the functionality
that is still missing. Prefer shared typed parsing, source hashing,
receipt/replay and metric-reporting code over duplicate one-off programs.

For each project-owned Python helper:

1. Inspect its actual inputs, outputs, error and exit-code behavior,
   determinism, data format and call sites. Pin existing output artifacts
   as the comparison baseline. Use independently specified fixtures where
   prior outputs are absent. Do not execute legacy Python to create a
   baseline.
2. Implement the supported behavior in Rust with positive, negative,
   boundary and malformed-input tests. Reproduce relevant saved outputs
   and review invariants. Preserve CLI compatibility where used or update
   every relevant caller and document the new command.
3. Switch callers, documentation and reproduction instructions to Rust.
   Preserve test coverage, review evidence and existing qualification
   denominators. Do not replace Python with JavaScript, Perl, a shell
   implementation of project logic or another scripting language.
4. Remove obsolete executable copies and Python-only project dependencies
   after the replacement is verified. For private user-owned artifacts,
   preserve unique work and provenance. Do not discard unrelated files,
   raw data or original experimental evidence. If removing a file would
   destroy unique evidence or requires permission, report it and finish
   independent migrations.
5. Keep fixtures and historical mentions inert. Never remove a test just
   because it exposes interpreter usage. Commit task-owned Rust replacements
   and regression tests in logical increments. Do not commit credentials,
   private source archives, large unapproved data or transient outputs.

## 3. Prevent recurrence and verify

- Reuse the repository's existing interpreter guard. Assess whether it
  correctly detects executable scripts, nonstandard filenames, inline
  interpreter commands, indirect subprocess calls and active dependency or
  CI references. Extend it in Rust where an actual gap is found. Provide
  an explicit scoped scan for task-owned external qualification roots if
  needed. Do not make ordinary CI depend on a user's private paths.
- Regression-test detection with inert fixture strings or deliberately
  non-executed files, including untracked/ignored helpers, shebangs and
  inline invocation forms. Include false-positive controls for historical
  reports, Python text analyzed as input, negative test data and existing
  third-party dependencies. Never run the Python samples.
- Check every migrated command through Rust unit/integration tests and
  representative saved qualification artifacts. Compare actual content,
  hashes, structural outputs and failure status as appropriate.
- Verify formatting, strict Clippy, release build, existing interpreter
  guard, complete debug and release test suites, and forced-color LCOV.
  Preserve existing independent tests. Use the available offline
  checkpoint/master/IR and historical consumer matrices to establish
  semantic neutrality where changed tools affect their boundaries.
- Keep the latest semantic baseline: 138 field bindings, 199 uncontested
  primary properties out of 756 in the matched 697-call Revision F
  publication, 13 verified scopes across 12 identities, original competing
  interval retained, D8 eight and D9 nine verified codecs. Preserve
  38 successful and two expected rejected saved masters, 19 checkpoints,
  107 historical consumer cases, OpenBMIP's 40 policy-qualified scopes,
  three wire pairs and both transports. No extra inference for publication,
  generation or replay. Record unavailable archives honestly.
- Run a final inventory of the same scoped roots. Confirm that required
  project-owned tooling is Rust. State what was actually checked and which
  external paths were inaccessible. The absence of tracked scripts alone
  does not prove compliance.

## 4. Deliverables and statistics

Commit implementations, tests, guard corrections if needed and updated
reproduction documentation. Write a review and machine-readable cleanup
ledger under docs/reviews. Include a compact before/after table in the
final report covering:

- Checked roots, tracked/untracked/ignored task-owned executable findings,
  active interpreter references and dependencies.
- For each finding, migration, removal, already-existing Rust equivalent,
  inert historical reference or unresolved blocker. List Rust command and
  tests. Give totals by disposition and remaining executable Python files.
- Baseline versus candidate regression outcomes, verified scope and semantic
  counts where affected, byte/content comparisons, real provider requests
  (expected zero), tests per build profile and line coverage (latest
  baseline 1,119 tests per profile and 69.53% line coverage).
- Exact revisions, local commits, commands, actual elapsed work and
  consolidation time, remaining gaps, CLEAN REQUIRED YES/NO and CI status.
  Separate local validation from hosted CI. Do not claim inaccessible
  locations were checked.

Follow AGENTS.md's autonomous execution and incremental commit rules. Use
the available time productively for inventory, migration and verification.
If one helper is blocked, continue cleaning the other accessible helpers.
When all independent cleanup is complete, consolidate and stop. If cleanup
finishes before the ordinary 120-minute plan, report why. Do not pad the
session and do not advance to semantic tasks today. Keep the next semantic
assignment in the backlog until the user resumes it. Manual merge remains
on hold pending the outstanding production qualification and hosted CI.

## Local cleanup progress

Started from `787f1cb`. Local Rust commits extend interpreter detection to
scoped private tooling and migrate offline verification of saved denial,
material, image and catalogue evidence, recorder aggregates and Cargo logs.
The private denial wrapper now uses Rust. The retired denial and image
helpers are preserved byte for byte as provenance in the private session.
No model inference was performed.

Continue from the [review](docs/reviews/rust_only_cleanup.md) and
[machine-readable ledger](docs/reviews/rust_only_cleanup.json). Remaining
work is limited to private archive disposition and final acceptance evidence.
Keep saved artifacts intact and leave the deferred semantic assignment in
the backlog. **CLEAN REQUIRED: NO.**

During final verification the checkout's existing ignored `target/`
directory became unavailable. Continue the inventory of surviving scopes
and clean Rust build checks under `../rust-only-cleanup-recovery.6H4zeVnC`.
The recovery checks passed for the accessible scope. The original
target-only archives and final full-scope comparison require restoring
those exact files. The locally simulated fast-forward into `master` is
recorded in `../rust-only-cleanup-recovery.6H4zeVnC/merge-preparation.md`.
Hosted CI and the manual merge remain pending.
