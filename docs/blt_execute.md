# BLT Execute Workflow

## Purpose

The Build/Lint/Test (BLT) workflow separates LLM-driven repair decisions from
deterministic validation. The runtime reads the exact source locations named in
the diagnostic. The LLM diagnoses the failure, designs and critiques repair
plans, selects one plan, and applies it. Build,
lint, and test commands remain ordinary non-LLM processes and decide whether
the resulting project state is valid.

A central rule is:

> The LLM proposes and applies a repair; deterministic BLT execution validates
> the result.

## Execute flow

The diagram uses both color and explicit `LLM` / `NON-LLM` labels. Color is
only an additional visual cue.

```mermaid
flowchart TD
    B["NON-LLM: BUILD"] -->|success| L["NON-LLM: LINT"]
    B -->|failure| S["NON-LLM: Read bounded diagnostic excerpts"]
    L -->|success| T["NON-LLM: TEST"]
    L -->|failure| S
    T -->|success| OK["NON-LLM: BLT success"]
    T -->|failure| S

    S --> D["LLM: Diagnose failure"]
    D --> P["LLM: Design fix"]
    P --> C["LLM: Critique fix"]
    C -->|accepted or attempts exhausted| Y["LLM: Synthesize / select fix plan"]
    C -->|rejected| P
    Y --> A["LLM: Apply selected fix plan"]
    A --> B

    classDef llm fill:#D97706,stroke:#713F12,color:#111827,stroke-width:3px;
    classDef nonllm fill:#1756A9,stroke:#0B2545,color:#FFFFFF;
    class D,P,C,Y,A llm;
    class B,L,T,S,OK nonllm;
```

## External deterministic engine

The deterministic build-system detection, command profiles, process execution,
and BUILD/LINT/TEST stage sequencing have moved to the independent
[build-wrapper](https://github.com/witold-k/build-wrapper) Rust crate.

`aiagents` retains only the LLM repair policy and compatibility adapters for
existing workflow diagnostics. `BLTWorkflow::build()` now calls
`BltRunner::run_with_observer()` and maps a failing `StageResult` back to the
existing `Buildresult` used by the repair loop. The workflow does not use the
external crate for LLM calls; the crate has no LLM dependency.

The `setup_build` task remains separate from the BLT pass in `aiagents`,
which invokes the runner with setup disabled. When using the standalone
`build-wrapper` CLI, setup is enabled by default.

The external crate also supplies the built-in Cargo, CMake, Just, Make,
Maven and Meson command definitions; any future profile corrections should
be made there, not copied back into `aiagents`.

The `build-wrapper` dependency is pinned to merged master in `Cargo.toml`.
The direct `symbol_to_source_resolver` dependency uses the same revision as
the wrapper's transitive dependency, with project discovery enabled for
AIAGENTS' independent symbol lookup tool.
The adapter retains its existing supported profiles; Autotools, BitBake and
Conan require additional integration before AIAGENTS can drive them, so an
existing supported native profile takes precedence over those unsupported
profiles. Workspace and documentation validation also use the wrapper runner
to respect conditional lint and test commands (documentation omits tests).
Because the destination repository is private, a local Cargo build requires
GitHub SSH access to that repository.

## Deterministic BLT execution

`BLTWorkflow::build()` runs the configured commands in order:

1. BUILD
2. LINT, only if BUILD succeeds
3. TEST, only if LINT succeeds

The first failing stage returns its `Buildresult`. A completely successful
BUILD/LINT/TEST sequence finishes the workflow without invoking the repair LLM.

These stages are deliberately outside LLM control: compiler, linter, and test
results are the external validation of an applied repair.

## LLM repair cycle

When BLT reports an error, `BLTWorkflow::execute()` performs a constrained
repair cycle:

1. **Read source excerpts** for up to two exact file locations from the current
   build diagnostic.
2. **Diagnose** the failure, including factual context from the preceding
   repair round when available. When a declaration is needed and its path is
   unknown, the model can request one symbol lookup before diagnosis resumes.
3. **Design and critique** up to three candidate repair mechanisms. An accepted
   design stops the design loop early.
4. **Synthesize** by selecting one of the existing designs rather than creating
   a new combined design.
5. **Apply** only the selected plan.
6. Return control to BLT so BUILD/LINT/TEST can validate the modified project.

APPLY receives the selected plan and current diagnostic until the first
successful edit. It can read a known path or line range, resolve a named
declaration, or list a specific directory when looking for non-symbol inputs.
The next BLT execution supplies fresh validation.

## Iteration and previous repair facts

A repair does not need to make the entire project valid in one LLM call. A
successful edit can expose another compiler or test failure. The next BLT
iteration works from the new project state.

For that next iteration the workflow may retain factual information from the
immediately preceding successful APPLY phase:

- the selected fix plan;
- the edits that were actually saved;
- the new current BLT result.

This context is evidence for the next diagnosis, not an instruction to continue
or preserve the previous repair.

## APPLY save recovery

A `save_file_part` can fail when its `original` block no longer matches the
current file. On an original mismatch, APPLY clears the failed tool dialogue.
It refreshes an explicitly attached file and otherwise asks the model to
reload the target with a file tool. Relative paths resolve against the project
directory.

This avoids repeatedly feeding an obsolete save action back to the LLM while
preserving the selected plan and other persistent APPLY context.

## Debug output

The short deterministic progress markers remain visible:

```text
## [BLT] BUILD
## [BLT] LINT
## [BLT] TEST
```

Detailed BLT/LLM execution output is controlled by the existing
`--debug` command-line switch. With `--debug`, diagnoses, candidate designs,
critiques, synthesis selection, final plans, and
APPLY results are printed. Without `--debug`, these verbose intermediate
results stay quiet while BUILD/LINT/TEST progress and errors remain visible.
