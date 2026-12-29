# AGENTS.md

## Scope and purpose

These instructions apply throughout the repository. AIAGENTS is a general-purpose agent system. Technical specification analysis is an application, not an assumption that may leak into the generic core. Keep the repository roadmap and documentation limited to this project's own responsibilities; do not introduce downstream application projects or their integration plans.

## Git workflow

- Use the existing repository working directory for normal development. Create a temporary worktree only when isolated baseline regression tests genuinely require one. Remove it after testing if it contains no uncommitted changes or unique commits.
- Work on the designated feature or experiment branch. Never commit directly to master or main. The user's standing instruction authorizes and **requires local commits of task-related changes on the designated branch**. No separate confirmation is required for these local commits. Push only with explicit user permission.
- **Mandatory incremental commits:** save task-owned implementation, tests, fixtures, scripts, documentation and task handoffs in logical commits as work progresses. Commit after each meaningful milestone and at regular short intervals (aim for no more than 15 minutes of unsaved active development when practical). Do not defer all commits until qualification succeeds or the session ends.
- Before a long build/test/inference run, branch switch, context handoff, interruption, or task completion, checkpoint current task-owned changes in a local commit. If work is incomplete, use a clearly labelled WIP/checkpoint commit, record what is unverified or failing and the next reproducible step, and continue testing from it. A checkpoint commit does not imply correctness or merge readiness. Never leave completed or safely committable task work only in the working tree at handoff.
- Inspect `git status` and staged changes before committing. Stage only task-owned files. Do not sweep up unrelated user modifications, secrets, private configuration, ignored files or generated caches. Where a task-related artifact cannot safely be committed, preserve it in an appropriate local artifact/backup location and explicitly record the location and reason.
- Do not use blanket discard or destructive cleanup commands (including `git checkout .`, `git restore .`, `git reset --hard`, or `git clean`) on a working tree with unsaved changes. Preserve task work through local commits and protect unrelated user work first; obtain explicit authorization before discarding user changes. Verify the branch and working tree before any such operation.
- **Never create a pull request (PR) unless the user explicitly authorizes it.**
- **Never merge branches or pull requests unless the user explicitly authorizes the merge.**
- Permission to implement, commit, push or test changes does not imply permission to create a PR or merge. A successful build or passing tests does not imply authorization either.
- Preserve existing user changes. Do not force-push or rewrite history without authorization.
- Keep changes focused and report commit IDs, outstanding work and verification results.

## Active task and backlog

- For autonomous engineering, read `NEXT_AGENT_TASK.md` at the repository root before implementation. It holds the single active assignment, including its scope, acceptance checks and resume point. Follow explicit user instructions first. Do not start queued engineering work during unrelated requests.
- `BACKLOG_AGENT_TASK.md` is the ordered queue of future work and blocked remainders. Review it for dependencies. Work on the active assignment while useful progress remains. An interruption or the end of a session alone is not a blocker. In that case keep the assignment active and update its progress, remaining checks and next reproducible step.
- Advance the queue automatically when the active assignment meets its acceptance criteria or when no further progress is possible after bounded investigation and all independent in-scope work is exhausted. Record completed work and verification evidence in the relevant review or project log before replacing the assignment. Never report an unverified outcome as passed.
- If blocked, first preserve the unfinished work in the backlog with its original priority, completed steps, evidence, attempted remedies, exact blocker, condition for resuming and next action. Recheck that condition when selecting work. Skip blocked items and their dependents until prerequisites are met.
- Move the highest-priority actionable item from the backlog into `NEXT_AGENT_TASK.md`. Carry over its constraints, dependencies and acceptance checks. Update both files together, leaving no duplicate active entry. Continue autonomously within the user's authorized scope and time budget. Queue advancement does not grant Git permissions or expand the authorized scope.
- If nothing is actionable, leave an explicit idle or waiting state in `NEXT_AGENT_TASK.md`, identify any unblock conditions and report them. Do not cycle through unchanged blockers or invent work.

## Autonomous execution and time budgets

- For autonomous engineering tasks, follow the user-specified minimum active execution duration. Unless the user specifies otherwise, plan for at least 120 minutes, reserving the final 20 minutes for consolidation, verification, documentation and merge preparation.
- Measure elapsed execution time from task start. A passing test suite, completed initial plan or merge-ready checkpoint is an intermediate milestone, not a reason to terminate before the minimum duration.
- When a milestone is reached early, preserve the verified state in a commit on the designated feature branch, push it when authorized, reassess remaining gaps, apply the active task and backlog rules and continue on the same branch within the authorized scope. Do not merge or create a PR.
- If a blocker cannot be resolved through bounded investigation, record it, pursue remaining independent work and apply the backlog rules when the active task cannot progress. Do not invent semantics, broaden the domain or weaken verification gates to achieve a milestone.
- Use the available time productively; do not pad runtime with sleeping, idle waiting, redundant tests or unnecessary inference. Reserve the final consolidation window rather than entering it prematurely.
- Routine repository inspection, edits, builds, tests, local inference, feature-branch commits and pushes may proceed without repeated confirmation when authorized by the task and existing permissions. Prefer already permitted alternatives if platform approval is required. Never bypass security controls, broaden permissions or treat this policy as authorization for destructive operations, master commits, PRs or merges.
- If a platform limit or interruption prevents the minimum duration, preserve all safely committable task work in a local checkpoint commit when execution permits. Report the actual elapsed time, commit, verification status and blocker, and resume from the latest saved checkpoint when execution continues. Do not claim the requested duration was reached if it was not.
- Final reports must include actual elapsed time, active development and consolidation time, intermediate commit IDs, revised plans, verification results, remaining blockers and a manual merge recommendation. Explicit user instructions override these default timing rules.

## Production workflow defaults

- All implemented production features and workflow stages must be enabled by default through the regular invocation. New production capabilities must be integrated into that path immediately; never require an enable flag, environment variable, special profile, or wrapper script to activate them.
- Feature switches are opt-out only: they may disable a normally active production feature or select an explicit diagnostic/debug mode (such as offline replay, graph-only inspection, or benchmarking). Do not introduce positive opt-in switches for production features. Retain legacy switches only as documented compatibility controls with production-equivalent defaults.
- Configuration may select operating policies, providers, destinations, and limits without gating the existence of a production capability. Experimental diagnostic modes may be explicitly selected; do not classify a production feature as experimental merely to keep it opt-in.
- Audit defaults at the real production entry point (including wrappers and environment overrides). Add regression tests using the ordinary invocation without feature-enabling switches, and test intentional opt-outs and diagnostic modes separately.
- Never weaken evidence, validation or readiness gates, or invent missing implementation policies, to enable default execution. Preserve explicit offline replay and extraction-only diagnostic modes and document their differences from normal execution.

## Semantic completeness qualification

- Assess field evidence even while its enclosing payload is incomplete. Keep an unresolved qualification and its witnesses visible through publication. Recheck the whole directional contract before enabling a codec.
- Compare saved master, saved Semantic IR and compatible checkpoint boundaries independently. Preserve raw model replies for matched qualification when available. Record exact input identities, changed facts, provider usage, untried work and the termination reason.
- Keep supported numeric enumeration values, human-readable meanings and illustrative source spellings distinct. Verify evidence and application-facing behavior independently.

## Domain independence

- Use OpenAMIP and OpenBMIP as regression inputs. Derive the architecture from evidence and behavior that carry across document domains. Do not hard-code its names, commands, identifiers, table layouts, section headings or document-specific semantics in production code or generic prompts.
- Do not disguise document-specific rules as generic heuristics. In particular, do not assume single-letter message identifiers, filename-derived identities, fixed English table headers, fixed column positions or reserved-marker syntax.
- Identifiers are opaque, case-sensitive strings unless the source explicitly establishes other semantics. Names alone do not establish identity.
- Protocol-specific semantics must be derived from source evidence or an explicitly selected domain adapter, not silently inferred from the regression corpus.
- Keep Simplelexer independent of application semantics. Lexical and structural observations are not semantic classifications.
- Use synthetic fixtures and multiple unrelated document formats and protocols to validate generality. Do not tune exclusively against OpenAMIP.

## Rust-only implementation and qualification

- All repository-owned executable implementation, tests, regression harnesses, evaluation tools, replay servers, analysis utilities and experimental tooling must be written in Rust. Do not introduce Python scripts, Python test suites, interpreter dependencies or subprocess calls to Python. Use Cargo tests and reusable Rust libraries or Cargo binaries for qualification. Existing shell build wrappers, CI configuration, documentation and non-executable data fixtures are not alternative implementation languages.
- **Rust only, including temporary work.** Do not write, generate or run Python for this project, even in one-off commands, inline snippets, heredocs, notebooks, throwaway scripts, local analysis or data conversion. This applies throughout development, including ignored and untracked files, build directories, private qualification workspaces and temporary directories outside the repository. Deleting a helper before commit does not satisfy this rule.
- Use existing Rust tools or add a Rust test, example or Cargo binary for custom automation. Keep reusable qualification and analysis code in the repository. Use ordinary shell commands for inspection and existing shell build or CI orchestration. Do not substitute another scripting language for project logic. Historical documentation, inert test data and references to supported input languages may mention Python but must not execute it.
- Inspect task-owned private and temporary qualification directories as well as tracked files when checking compliance. Report remaining executable Python helpers or interpreter dependencies explicitly, migrate required functionality and validate equivalent behavior before removing obsolete copies. Keep third-party dependencies and original evidence intact. A repository-only interpreter-guard pass does not establish that private experiments complied.
- Preserve independent verification and test coverage when replacing existing tools. Never remove a test merely to eliminate a language dependency. Report before/after test coverage and measured results in every engineering handoff, including matched semantic counts, verification outcomes, provider calls/tokens and elapsed time where measured.

## Architecture and evidence

- Separate source structure, semantic hypotheses, entity/reference resolution, and verification.
- The standard production chain is source document → semantic extraction and completion → validated Semantic IR → published JSON master specification → deterministic code generation → executable verification. Publish the JSON master before generation, including when generation is disabled or fails.
- The published JSON collection must be self-contained for code generation. Its manifest, IR, message and source-evidence components must suffice without the external original document, an extraction checkpoint or an LLM connection. Preserve and validate exact original source bytes within the collection so generation continues to enforce all evidence and assurance gates.
- Validate outgoing field presence and cardinality against applicable normative evidence before generation. Represent receiver tolerance separately and retain material source disagreements in the JSON master. Track source-semantic assurance and executable wire verification independently.
- Prefer deterministic Rust for parsing, source mapping, validation, indexing and reproducible transformations. Use LLMs for semantic interpretation where deterministic evidence is insufficient.
- Preserve original source spans, quotes, provenance and occurrence multiplicity. Never silently discard source-backed facts merely because identity or ownership is unresolved.
- Keep applicability, ownership and output paths separate. A heading identifies structural context. Section applicability requires review of the cited assertion. Preserve historical, illustrative and unresolved evidence during projection.
- Treat ambiguous or missing identities explicitly. A unique candidate is not a verified identity. Never merge entities or assertions on name similarity alone.
- Equivalence grouping must preserve conditions, scope, modality, negation, conflicts and all evidence. Do not promote diagnostic hypotheses into verified facts.
- Keep diagnostic reports separate from authoritative outputs. An LLM judgment is not a formal proof.

- Qualify autonomous recovery on byte-identical copies of a degraded checkpoint, including persisted negative decisions. Distinguish controlled response histories from original production inputs.
- Scope persisted negative reviews to the proposal, evidence, validation strategy and inference profile. Report waiting prerequisites and no-change scans separately from interpreted or independently reviewed semantic facts.

## Generated Rust protocol libraries

- Publish a complete standalone Cargo library by default from the validated JSON master. Full and selective generation must work offline with the exact dependency closure and preserve case-sensitive source identities.
- Generate message-specific typed constructors, fields and closed-domain variants. Preserve outgoing requirements independently of incoming tolerance. Share numeric types, errors and codec primitives across the crate.
- Persist independently derived executable integration tests for every verified scope under `tests/`. Exercise the published typed API with exact wire expectations. Keep historical external oracles and source assurance separate from generated contract tests.
- Qualify the actual crate with Cargo formatting, all-targets checking, strict Clippy, debug and release tests and an independent path-dependency consumer. Include runtime and test contents in package identity. Keep build products outside published artifacts and withhold packages that fail qualification.

## Implementation and regression policy

- Inspect existing code, README, TODO and relevant tests before changing architecture.
- Reuse existing string helpers in `crate::utils::stringutils` (including `strip_code_fences`) rather than duplicating string processing in workflows. Inspect the existing utility API first; add reusable missing helpers there with mirrored tests under `tests/`, not in application-specific modules.
- Remove obsolete assumptions at their source rather than adding compensating special cases. Distinguish active production paths from diagnostic and legacy compatibility paths.
- Do not remove a working feature or evidence path without accounting for its replacement and regression impact.
- **Never migrate checkpoints.** Do not implement automatic or manual checkpoint migration, schema upgrades, or conversion of old checkpoint contents. Resume only checkpoints compatible with the current workflow and schema. Version incompatible changes explicitly, reject incompatible checkpoints immediately with a clear error, and require a fresh run. Preserve existing checkpoint files; never silently overwrite or delete them.
- Keep cache and replay compatibility where feasible, without migrating checkpoints.
- Avoid unnecessary LLM calls, context growth and memory consumption. Measure changes against comparable replay inputs.
- Mirror the production source tree under `tests/`: map `src/<relative path>` to the corresponding test location under `tests/<relative path>`. For example, tests for `src/workflows/protocol_model.rs` belong in `tests/workflows/protocol_model_test.rs`, following existing naming conventions.
- Keep test implementations outside `src/`. Preserve existing test discovery and coverage when relocating tests; follow the established module wiring until it can be removed safely.
- Add positive, negative and ambiguity cases. Test evidence preservation and deterministic output, not just aggregate counts.
- Run `just rbuild` and `cargo test --all-targets` when the environment permits. Run relevant replay comparisons for semantic pipeline changes. Never claim unexecuted checks passed.
- Do not treat a successful build or one successful document replay as proof of semantic correctness or generality.

## Documentation and reporting

- Every autonomous engineering handoff and final report, including interrupted or blocked runs, must include a concise measured results-statistics table (baseline vs candidate where comparable). Identify exact input and revision; include applicable semantic coverage and completeness, verified scopes/identities and failures, preserved/lost behavior, provider calls by stage and token/time usage, tests and elapsed development/consolidation time. Separate live, replay, fixture and historical results. Mark unavailable/not measured values explicitly. Include remaining blockers, commit IDs, merge recommendation and next local run mode (CLEAN REQUIRED: YES/NO where applicable).
- Update README and TODO when behavior, architecture or roadmap changes.
- Report actual changes, tests run, limitations, regressions and decisions made without explicit guidance.
- Clearly distinguish implemented behavior from proposals and historical measurements.
- If execution or repository access is unavailable, state the blocker and provide reproducible verification commands.

## Current cleanup direction

The G8 cleanup must audit and remove remaining OpenAMIP-derived assumptions in message identity, parameter and table classification, output naming, diagnostic inventories and prompts. Preserve source evidence throughout. This is outstanding work, not a claim that domain independence has already been achieved.

## Document integrity

- Audit source integrity before semantic interpretation. Distinguish pre-existing source anomalies from transformation-induced damage using mapped source evidence. Never silently repair ambiguous syntax or treat advisory findings as proven corruption.
- Infrastructure failures must not masquerade as semantic uncertainty or successful completion. Preserve checkpoints and allow genuinely offline replay; propagate fatal required LLM failures to the caller.

## Model-backed document regression tests

In the Codex development environment, add the CIDE native wrapper directory
to the inherited shell PATH before launching any model-backed regression.
Run these commands in that shell.

```sh
export PATH="/opt/cide/native/wrapper/bin:$PATH"
command -v llama-server
```

Use this environment for direct `aifix` invocations and for both regression
targets so the inference server subprocess inherits it.

Build the current revision first with `just build-release` (no pull or install).
Run from the repository root, passing the document workspace and its Markdown
filename (or an absolute source path):

```sh
just rcleantest /path/to/build-directory OpenAMIP-Standard-Version-1-17-Revision-F.md
just rreplay /path/to/build-directory OpenAMIP-Standard-Version-1-17-Revision-F.md
```

The targets use the current repository's release binary, not an installed binary.
They create a dedicated `<document-stem>.aifix-test` workspace inside BUILD_DIR.
Clean runs archive any previous workspace and copy the source into a fresh one;
replay prefers an existing checkpoint beside the supplied source, otherwise uses
that workspace and requires an identical source file and completed checkpoint.
Both modes validate checkpoint compatibility. Schema 36 requires fresh extraction from a separate workspace when the existing checkpoint uses schema 35 or earlier.
Replay loads the completed extraction checkpoint, enables the five model-backed
diagnostic stages and publishes the JSON master and qualified generated output.
Both targets invoke `aifix -r default -t extract_message_tables`. The binary owns
the inference server, waits for HTTP /health readiness (300 seconds), executes
the task and stops its child server on exit. The server and workflow share the
test log. Do not run concurrent tests against the same endpoint. Codex should
use these targets for model-backed regression checks when the model and document
are available, record exit status and compare audit reports; never claim a test
passed if the server or input is unavailable. For offline checks invoke the CLI
with `AIFIX_IDENTITY_REPLAY=1 AIFIX_OFFLINE_REPLAY=1`. Add `--graph-only`
after the document name for diagnostic graph output alone. Do not migrate checkpoints or delete archives.

Optional configuration: place `replayenv.json` in BUILD_DIR (not the isolated
workspace). Both targets load its AIFIX_* environment overrides after defaults;
values may be strings, numbers or booleans. The target always controls
AIFIX_IDENTITY_REPLAY. Relative paths are resolved in the actual workflow
workspace. An explicit AIFIX_COVERAGE_AUDIT_JSON overrides the per-run audit
path, enabling reuse of stable audit-associated caches; it may overwrite earlier
reports. The test log remains unique. Invalid JSON or keys fail before workspace
preparation or server startup. Requires jq. Example: see
`scripts/replayenv.example.json`; copy and adapt it to the document directory.

### Codex regression configuration workflow

- Before running a document regression, inspect BUILD_DIR/replayenv.json and any existing replay.sh for document-specific AIFIX_* settings.
- If replayenv.json is missing, create it from the existing document settings or scripts/replayenv.example.json, adapting the model/cache identifier to the actual configured provider. Do not assume the example model is installed.
- When a test requires different AIFIX_* settings, update replayenv.json directly in BUILD_DIR. Preserve unrelated keys and record the changed values and reason. Do not execute replay.sh merely to import its environment.
- Keep model weights, output caps and settings identical across baseline and candidate comparisons unless the setting itself is under test. Pin the release binaries and verify source and checkpoint hashes before and after read-only replay. Record intentional differences. Do not modify Justfile or the wrapper for document-specific settings.
- Use just rreplay for compatible completed checkpoints and just rcleantest for fresh extraction. The target controls AIFIX_IDENTITY_REPLAY; never migrate checkpoints. Preserve baseline reports before reusing an explicit audit path.
