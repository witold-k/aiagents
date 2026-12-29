# Rust-only private qualification tooling cleanup

The cleanup started from `787f1cba23c9b384941d281b8bd53564bfac1123` on
`feature/production-codec-recovery`.
The changes are confined to qualification tooling, its tests and reproduction
guides. All archived acquisitions were read from disk. No provider requests,
tokens, fresh extraction or checkpoint changes were needed.
**CLEAN REQUIRED: NO.**

## Scope and disposition

The working-tree guard checks tracked files and unignored untracked files.
Each explicit `--scope` adds a task-owned directory, including ignored files.
The scanner preserves historical paths, identifies interpreter-related
extensions and scans launchers, shell and CI recipes, and executable Markdown
fences. It detects simple Rust string aliases passed to subprocess commands.
Coverage is static and limited to regular files beneath the named roots.
Archive findings include historical executable
material, references inside older tools and local compiler debugger helpers.

The [cleanup ledger](rust_only_cleanup.json) records root groups, dispositions
and report counts. During the final run the checkout's existing `target/`
directory disappeared, including the initial per-path inventories and
local verification logs. The recorded pre-loss observations are listed
below. Recovery builds and reruns use
`../rust-only-cleanup-recovery.6H4zeVnC`. Historical source trees,
original snapshots and receipts are kept as evidence. Earlier build,
replay and consumer tools have reusable Rust equivalents documented in the
[earlier qualification review](rust_qualification.md). Historical invocations
in review documents are shown as archived text with current Rust commands
linked nearby.

| Private helper or finding | Role and disposition |
| --- | --- |
| `document-loss.XKb5aVKe/denial-queue.py` | `pack-verified-replays.sh` now calls `field-denial-ledger`. All 23 histories reproduced byte for byte. The executable helper was retired after its original bytes and the original wrapper were verified in the local archive. Loading a trace with a changed reference hash failed without writing a report. |
| `document-loss.XKb5aVKe/figure-crosscheck.py` | `verify-loss-images` verifies the frozen visual review against image bytes, receipt visibility, original owner joins and available master records. All three images, 23 histories and 7,631 request files across 11 distinct archives matched. A corrupted image digest was rejected. The helper was retired after its original bytes were verified in the local archive. |
| `document-loss.XKb5aVKe/validate-material.py` | `verify-loss-material` reproduced the independent source partition and property, owner and atom crosschecks for all 23 histories. The old helper also assembled historical validation facts and named Cargo run markers. The old copy is retained as provenance for those fields. |
| `document-loss.XKb5aVKe/{final-validation-summary,validation-summary}.py` | `verify-cargo-results` independently reproduces the stored debug, release and instrumented counts and line coverage. The legacy wrappers also assemble pinned versions, binary hashes and adverse-check results. Those archive-specific wrappers are retained. |
| `document-loss.XKb5aVKe/qualify-result.py` | Frozen qualification report assembler for historic profiles, comparison directories, replay ranges, consumer results and OpenBMIP. `loss-runtime`, `matrix`, `range-checkpoints`, `replay` and `historical-consumer` supply the current component evidence. Reassembly of every legacy report field remains open. |
| `property-review.89tDBZob/summarize-recordings.py` | `compare-recordings` and `loss-runtime-summary` reproduced all eight raw pair comparisons, 25 run diagnostics and all integral runtime counters. Only the accumulated elapsed time differs by about 1 ps from float summation. The one-off profile and report assembly is preserved. |
| `property-review.89tDBZob/catalogue-introduction-contrast.py` | `verify-catalogue-receipts` reproduced the frozen JSON structurally and verified request bytes, allowed prompt differences, recorded response roles and token usage across 10 calls. A corrupted request digest was rejected. The live sender and its original profile remain archived. |
| `aiagents13-offline.tGHn4R5H/verify-fingerprints.py` | `verify-batch-fingerprints` matched both saved source fingerprints, publication counts, all 49 artifact descriptors and all 51 Rust files across AMIP and BMIP. A one-byte addition to a Rust artifact was rejected. The archived caller now invokes Rust. |
| `aiagents13-offline.tGHn4R5H/verify-current-artifacts.py` | `legacy-consumers` builds and runs the unmodified standalone Rust test vectors against the archived outputs, with the original include bindings resolved from the active manifests. It reproduced 107 passing cases across 19 suites. The archived caller now invokes Rust. |
| `typed-rust-codegen-qualification-20261220/final/timing/bin/{cargo,rustc,rustfmt}` | The three extensionless timing launchers now delegate to `time-tool`. Each real `--version` call returned the original command's output and emitted a timing row. The regression test also checks argument forwarding, nonzero exit propagation and malformed aliases. |
| `tests/qualification/__pycache__` | Four ignored bytecode caches belonged to the previously migrated replay, semantic metrics, typed code generation and wire trace tools. A strict scan of the cache and ignored `generated_src` passed after retirement. The verified bytecode archive was inside the missing `target/` directory and is unavailable. |
| Older copied source trees and task helpers | Retained with their original histories. Current tracked build, recorder, replay, validation and consumer workflows use Rust. Bespoke older launchers and reports still present in their private directories are included in the inventory. Individual equivalence remains open for some archived helpers. |

The two retired helpers and original denial wrapper are preserved in
`qualification/document-loss.XKb5aVKe/rust-migration-original-tools.tar`
under the private production recovery root. Its SHA-256 is
`b388ceadd0a1b247b0e8665507c3a099c34bfe19217fc6c10dde0b0ed75c694d`.
The original oracle wrapper and both standalone oracle helpers are preserved
under `../aiagents12-evaluation/aiagents13-offline.tGHn4R5H` in
`rust-migration-original-fingerprints.tar` and
`rust-migration-original-consumer.tar`.
The original extensionless timing launchers are preserved in
`../typed-rust-codegen-qualification-20261220/final/timing/rust-migration-original-timing.tar`.

## Reproduce the offline checks

Run from the checkout root. `verify-loss-images` takes a JSON object keyed by
the published history names. Each value carries the path to its `master`
directory and a `receipts` directory or null. The original plan and some of
its input archives were inside the missing `target/` directory.

```sh
out=$(mktemp -d ../rust-qualification-check.XXXXXXXX)
out=$(realpath "$out")
CARGO_TARGET_DIR="$out/cargo-target" cargo build --locked --offline --bin aifix_qualify
q="$out/cargo-target/debug/aifix_qualify"
root=../production-codec-recovery.U5TqtcR4
prior="$root/qualification/document-loss.XKb5aVKe"
session="$root/qualification/property-review.89tDBZob"
source="$root/D9/OpenAMIP-Standard-Version-1-17-Revision-F.md"
published=docs/reviews/document_loss

"$q" guard .
"$q" inventory . --scope "$root/qualification" \
  --scope ../obligation-qualification --scope ../reliable-qualification \
  --scope ../source-driven-qualification --scope ../typed-rust-codegen-qualification-20261220
args=()
while IFS= read -r name; do
  args+=("$name=$prior/final-$name.json")
done < <(jq -r '.history_order[]' "$published/summary.json")
"$q" field-denial-ledger "$prior/ref-v2.json" "$out/denials.json" "${args[@]}"
cmp "$out/denials.json" "$published/denied-field-facets.json"
"$q" verify-loss-material "$source" "$prior/ref-v2.json" "$prior/source-coverage.json" \
  "$published" "$prior" "$out/material.json"
"$q" verify-catalogue-receipts "$session/catalogue-introduction-contrast" "$out/catalogue.json"
"$q" loss-runtime-summary "$session/recording-measurement-final/runtime.json" \
  "$session" "$out/runtime.json"
"$q" compare-recordings "$session/revision-control" "$session/revision-transfer" "$out/pair"
"$q" verify-cargo-results "$prior/closure-debug-confirmed.log" "$prior/closure-release.log" \
  "$prior/closure-coverage-confirmed.log" "$prior/closure-confirmed.lcov" "$out/archived-cargo.json"
oracle=../aiagents12-evaluation/continuation-saved-qualification
legacy=../aiagents12-evaluation/aiagents13-offline.tGHn4R5H
"$q" verify-batch-fingerprints "$oracle/amip" "$legacy/amip" "$out/amip-fingerprints.json"
"$q" verify-batch-fingerprints "$oracle/bmip" "$legacy/bmip-matched" "$out/bmip-fingerprints.json"
"$q" legacy-consumers "$oracle" "$legacy/amip" "$legacy/bmip-matched" "$out/legacy-consumer" 107
```

The current workflow invokes Rust from shell only for orchestration. The
image verifier uses the system `base64` decoder and shared digest helpers.
The historical tests and stored QA evidence retain their original runtime
measurements. The new validation commands record fresh checks against copies
or read-only archives.

The recovery image check used the original report with the four field and
native history entries omitted. It reverified three images and 6,256 request
receipts across the 19 surviving histories. The full pre-loss check used
all 23 histories. Add the original `target` root to the scoped inventory if
the exact archive is restored.

| Inventory measure | Initial and pre-loss observations | Recovery |
| --- | ---: | ---: |
| Tracked or unignored untracked interpreter sources | 0 | 0 |
| Interpreter references in the working-tree guard | 0 after historical guide migration | 0 |
| Ignored worktree bytecode outside archived `target` | 4 | 0 |
| Named interpreter files in explicit scopes | 508 at the last wide scan before directory loss | 123 in surviving scopes |
| Archive interpreter reference lines | 1,050 at the last wide scan before directory loss | 148 in surviving scopes |
| Interpreter dependency manifests | 0 in the wide scan | 0 in surviving scopes |

The two wide inventory columns cover different accessible roots. The missing
original `target` accounted for 385 of the 508 named files, including six
third-party debugger helpers. The recovery scan counted 122 `.py` files and
one `.pyc` file across 650,894 files. One named source had its Unix execute
bit set, the archived `tracked-source/build.py`. Interpreter-invoked helpers
can also be runnable without that bit. The per-path inventory is in
`../rust-only-cleanup-recovery.6H4zeVnC/surviving-scopes.json`. Four private
helpers, three extensionless launchers and four ignored bytecode caches were
migrated or retired. Remaining named findings are retained archive material.

## Production regression evidence

The matched Revision F saved master reproduced the entire grade byte for
byte, including 199 uncontested properties out of 756, one competing
property, and 13 verified scopes across 12 identities. The frozen field
census has 138 bindings. The competing `g.statusCode` interval remains on
property 308. The 19-checkpoint reconciliation report also
reproduced byte for byte. All 40 saved-master output hash maps matched the
pinned release, including the two expected invalid cases. The OpenBMIP case
kept 40 verified scopes, three wire pairs and both verified transports.
The current historical Cargo consumer passed all 107 cases.

The D8 and D9 source copies each passed original, saved-master, saved-IR and
offline publication checks with eight and nine verified scopes respectively.
The offline runs repeated publication byte for byte with zero provider
requests. Both results agreed with the pinned property-review
`production-history` reports for the incompatible-checkpoint probe flag.

## Local validation and merge preparation

| Measure | Latest recorded baseline | Candidate |
| --- | ---: | ---: |
| Debug, release and instrumented passing tests per profile | 1,119 | 1,131 |
| Covered lines | 59,003 | 59,460 |
| Instrumented lines | 84,854 | 86,206 |
| Line coverage | 69.53% | 68.97% |
| Live provider requests during cleanup | 0 expected | 0 |

The code revision under test was
`22214d93913b08ecb1b385b542c72d6b5bac1de3`. Formatting, strict Clippy and
the working-tree interpreter guard passed. Coverage used forced color and
the three profile logs had identical pass, fail and ignore totals.
The early fingerprint implementation checkpoint `a18ce6f` requires the
subsequent build fix `a87c6c7`.

Local and GitHub `master` both pointed to
`0f6fdbd680a834511fa61d0f86b0ee453cb995b1`. The simulated merge
produced the candidate tree exactly. The fast-forward covers the full feature
branch, including previously committed production work. The exact candidate
and tree are pinned in the local recovery handoff. Hosted CI for this local
candidate remains pending. Keep the actual merge manual.
