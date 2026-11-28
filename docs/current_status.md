# Current project status — 2026-11-28

[Overview](../README.md) · [Architecture](architecture_diagrams.md) · [Extraction](chunked_transform.md) · [History](project_status_history.md) · [TODO](../TODO.md)

## Semantic model and generic document understanding — foundation

Stabilization candidate on `feature/semantic-reference-resolution`. The pre-documentation GitHub comparison against master (base `3fd463f`) showed 129 commits ahead, zero behind and 29 changed files. These are historical comparison counts, not the current branch size. No merge or PR is authorized by this status document.

## Implemented foundations

| Area | Implemented | Remaining boundary |
| --- | --- | --- |
| Runtime | Terminal workflow errors and request failures stop retry loop; failure exit status | Audit remaining CLI and LLM failure paths |
| Configuration | Eight strict extraction boolean switches | Other switches not audited |
| Checkpoints | Schema 17; incompatible checkpoints rejected, no migration | Practical rejection and resume tests |
| Identity | Case-sensitive strings; shared readable UTF-8 hex paths; explicit identifiers validated independently of paths | Legacy declaration, example and table heuristics remain |
| Source model | Original and normalized spans, parameter/enum inventories, document-scoped registry | Ownership and semantic truth not established |
| References | Candidate bindings, gap reasons, conservative equivalence grouping | Verified references, conflict resolution and promotion |
| Tables | Bounded table-role hypotheses and exact cell validation; agreed declaration-column candidate | Row-level declarations and ownership not inferred |
| Integrity | Mixed/unmatched delimiter diagnostics and adjacent-cell continuation candidates | No automatic repair or verified logical reconstruction |

All semantic and structural proposals remain diagnostic. A unique candidate, matching quotation or agreeing LLM attempts do not prove ownership or semantic correctness.

## Latest checkpoint replay — 2026-11-28

Completed schema-17 checkpoint, resumed at chunk 24/23. Existing unverified output preserved. Coverage audit schema 2 completed without the inconsistent-count warning.

| Metric | Observed |
| --- | ---: |
| Candidates / explicitly typed / unresolved | 17 / 2 / 15 |
| Candidate facts / distinct statement-evidence pairs | 291 / 289 |
| Exact / missing statement locators | 93 / 198 |
| Exact evidence for unresolved candidate facts | 251 / 251 |
| Original mapping: exact / structural / missing | 202 / 68 / 21 |
| Parameter entities | 57 |
| Independent parameter assertions | 201 |
| Linked / unresolved parameter assertions | 78 / 123 |
| Enum members / linked contexts | 31 / 0 |
| Valid LLM structure attempts | 3 / 3 |

The parameter inventory is independent of message identity. Unresolved-message parameter coverage is a separate occurrence partition: 102 = 78 matched + 6 unmatched + 18 other. Neither exact evidence nor linking proves semantic truth. Enum definitions remain available, but missing assertion coverage/linking is a known regression deferred to the next development cycle rather than expanding the current feature freeze. The replay is not a matched fresh comparison against master.

## Historical extraction observations

The following observations were reported before the final schema-17 changes. They are not a controlled A/B experiment or fresh validation of the current head.

| Metric | Earlier replay (Nov 27) | Later extraction (Nov 27) |
| --- | ---: | ---: |
| Source-attributed facts | 226 | 249 |
| Exact statement locators | 96 | 73 |
| Missing exact statement locators | 130 | 176 |
| Parameter entities | 57 | 57 |
| Linked parameter assertions | 78 | 0 |
| Linked enum members | 14 | 0 |
| Unresolved candidate ownership occurrences after projection | 109 | 33 |

The later run also reported 106 rejected extraction entries and 219 rejected coverage entries; these counts may overlap and do not directly measure lost facts. Publication failed because existing output differed from the checkpoint. Reduced unresolved counts do not demonstrate improvement: parameter or enum evidence may have been misassigned. The earlier master-era Nov 25 replay reported 689 occurrences, 301 exact and 365 structural original-source mappings and 103 linked parameter assertions; different run configurations prevent direct comparison.

The earlier 25-candidate/238-fact snapshot (124 exact locators, 114 missing) is retained here for historical context. Denominators and coordinate spaces differ across reports.

## Merge gates

- [x] Align reserved-marker classifier labels between identity and structural analysis.
- [ ] Finish reviewing the full code diff, legacy paths, report behavior and error propagation.
- [x] Relocate the configuration and terminal-error tests into mirrored modules.
- [ ] Verify test discovery and coverage after relocation.
- [ ] Record final `just rbuild`, `cargo test --all-targets` and clippy results. Earlier incremental builds/tests were reported successful by the user; the final candidate has not been validated here.
- [ ] Run matched fresh extractions on master and candidate using the same input bytes, model/version, settings and comparable cache policy. Use separate work directories and output paths. Do not reuse or migrate old checkpoints.
- [ ] Compare source-backed facts, rejected entries, exact/structural/missing mappings, parameter and enum links, unresolved identities, conflicts, call counts and publication outcome. Inspect actual evidence and representative records, not only counts.
- [x] Restore parameter linking and confirm corrected coverage audit in replay.
- [ ] Accept or reject the documented enum-link regression explicitly; check terminal errors, nonzero exit and preservation of incompatible checkpoints and existing outputs.
- [ ] Record remaining limitations and explicit merge authorization.

## Next work after stabilization

G8: finish generic declaration/ownership discovery and retire active protocol-shaped heuristics; validate unrelated documents. G9: reconstruct logical rows with original provenance. P6.12: semantic reference verification. P6.13: independently validated semantic IR.

## Documentation conventions

Keep historical results distinct from current measurements. Label Rust validation, LLM proposals and future stages explicitly. Never infer semantic correctness from build success or a single replay.


### 2026-11-28: active classified inventories

With `AIFIX_LLM_TABLE_ROLES=1`, the resumed OpenAMIP replay reports 2 classified enum tables / 31 members and 57 classified parameter definitions, both without legacy fallback. The preceding shadow comparisons matched complete legacy inventories. After activation, 291 candidate facts, 201 parameter assertions, 78 linked assertions and 44 literal properties remain unchanged. This is checkpoint regression evidence, not a fresh extraction or independent-document validation. Enum assertion overlap remains zero; message ownership, fragmented rows and residual parameter assertion/property heuristics remain open. No additional LLM calls are required for inventory projection.

## Local verification on `feature/table-role-failure-regression`

Baseline `5ecf3a6` from `origin/master`, Rust and Clippy 1.100.0.
The Cargo commands used the same locally generated lockfile for both revisions.

| Check | Master baseline | Feature branch |
| --- | --- | --- |
| Debug and release builds | Pass | Pass |
| `cargo test --all-targets` | 520 passed | 521 passed |
| `cargo clippy --all-targets` | Failed with eight lint errors in tests | Pass |
| `cargo fmt --check` | Existing formatting differences | Existing formatting differences |
| Release tests and release Clippy | — | Pass, 521 tests |
| `just rbuild` | — | Dry run only. The recipe rebases from remote `github` and installs to `~/bin`. Build, tests and Clippy ran directly through Cargo. |

A loopback HTTP fixture fails the second table-role request with HTTP 500.
The CLI exits with status 1, writes a diagnostic partial report with the returned error,
records the later table as skipped and keeps the completed extraction checkpoint
byte-identical. The workflow returns before activating the classified inventories.

A matched offline replay used isolated copies of the supplied schema-17 OpenAMIP
checkpoint (23 extraction and 23 coverage chunks), the same Markdown bytes and
the model stages disabled. Both revisions exited successfully and produced 12
byte-identical audit reports. The original files and checkpoint copies retained
their hashes. This comparison covers the deterministic replay path. A matched
fresh model-backed extraction remains open. The supplied table-role cache
contains 25 validated entries for 30 attempts in the historical report.

## Follow-up on `feature/table-role-failure-regression`

Identity replay now defaults to zero model calls. Explicit stage flags can
still enable model-backed diagnostics. Transport failures and invalid text
response envelopes stop required text steps. The CLI fixture covers HTTP 500,
a malformed HTTP 200 response, and replay after the endpoint is unavailable.
Both failure cases preserve a diagnostic partial report and the completed
checkpoint. Matching locator aliases and valid sibling entries now survive
deferred candidate staging.

The supplied OpenAMIP checkpoint contains 253 candidate facts. Its 168
missing statement locators include 159 statements absent verbatim, eight
repeated statements and one unique statement without a recorded locator.
All 168 have an exact quote at the recorded offset. None of those statements
equals its full quote after whitespace normalization.

With table classification explicitly enabled, the comparison against
`5ecf3a6` replayed 25 validated cache hits and five previously recorded
responses served over loopback on both revisions. Each revision retained
31 enum members, 78 parameter assertion links and 44 literal properties.
The classified parameter inventory changes from 57 definitions to 60
literal identifier-cell candidates. The three added cells come from original
rows and can include declaration syntax. Their column role remains a
hypothesis. All 31 enum members have a rendered row counterpart, and none
overlaps a recorded normalized quote or mapped original assertion. This
checkpoint provides no positive enum linking evidence. The next fresh
comparison should capture accepted and rejected extraction responses so
missing assertions can be traced to the stage that loses them.

With model stages disabled by default, the supplied OpenAMIP replay also
succeeded and confirmed one delimiter-continuation candidate with exact
original cell spans. OpenBMIP produced syntax diagnostics and stopped at
the completed-checkpoint requirement. Source files and original checkpoints
retained their hashes. The standard local inference endpoint on port 8080
was unavailable and no fresh model-backed extraction ran.

The follow-up passed 535 tests in both debug and release with
`cargo test --all-targets`, Clippy for all targets in both profiles,
`cargo fmt --check` and `just build-release`. The combined `just rbuild`
recipe remains a dry run because its pull and installation steps change
state outside the verification run.

## Enum declaration evidence

The supplied schema-17 checkpoint completes 23 primary extraction windows and
23 coverage windows. All 31 enum rows have normalized counterparts and fit in
primary window 18. Fourteen also fit in window 19. Those two windows have no
saved candidates or publication fact occurrences. No saved candidate quote
overlaps any enum row, and no original mapping overlaps one. This establishes
that the saved enum evidence gap predates the linker. The primary extraction
prompt can emit shared facts through `general.md`, and a synthetic test
demonstrates that an enum fact there can reach positional linking. The coverage
prompt only requests missing messages. The supplied artifacts retain classifier
responses and staged facts. Raw extraction and coverage responses and per-window
rejection logs for this checkpoint were unavailable, so the original loss
cannot be attributed specifically to omission, invalid evidence or rejection.

The classified inventory now validates the agreed columns against the original
body row and projects the literal row and cells into `declaration_evidence`.
Physical-table offsets distinguish scopes and row offsets retain repeated
occurrences and conflicting literals within a table. The evidence is diagnostic
and makes no ownership or semantic verification decision. Existing positional
assertion context rules and extraction prompts were kept to preserve checkpoint
compatibility and isolate the structural change.

The matched OpenAMIP replay used release binaries built from `67029f6` and
the feature branch, separate direct workspace copies with identical Markdown
and completed checkpoint bytes, and identical copies of the supplied table-role
cache. A loopback fixture returned five recorded rejected classifier responses
for the cache misses. Other model stages were disabled for this comparison.
Source SHA-256 was
`03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81`.
Checkpoint SHA-256 was
`ed12839215d3996f7f54f04bdcf64d63d046e1bc301a4c2b0256422658a76742`.
Hashes matched after both runs. Local reports and the replay driver are under
`target/enum-coverage/`.

| Recorded replay measure | Master | Feature |
| --- | ---: | ---: |
| Source tables / classified enum tables | 18 / 2 | 18 / 2 |
| Enum members, same table and row identities | 31 | 31 |
| Explicit declaration records with exact row and cell bytes | 0 | 31 |
| Linked enum assertion contexts / members without a context | 0 / 31 | 0 / 31 |
| Overlapping normalized quotes / overlapping original assertion spans | 0 / 0 | 0 / 0 |
| Duplicate or conflicting enum rows | 0 | 0 |
| Classified parameter definitions / linked assertions / literal properties | 60 / 78 / 44 | 60 / 78 / 44 |
| Unresolved parameter assertions | 25 | 25 |
| Candidate fact occurrences / distinct statement-evidence pairs | 253 / 246 | 253 / 246 |
| Exact statement locators | 85 | 85 |
| Exact / structural / missing assertion mappings | 194 / 54 / 5 | 194 / 54 / 5 |
| Classifier cache hits / recorded HTTP responses / live inference calls | 25 / 5 / 0 | 25 / 5 / 0 |
| Rejected classifier responses / rejected extraction entries | 5 / unavailable | 5 / unavailable |
| Wall time, including loopback setup and shutdown | 1.124 s | 1.108 s |
| Publication / verification | read-only / unverified | read-only / unverified |

The first physical table contains values `0` through `22`, and the second
contains `23` through `30`. For example, member `enum_member:129665:129702`
has original row bytes `129702..129753`, value `0` at `129704..129705` and
description “Modem May Transmit - No problems detected.” at `129708..129750`.
Member `18` preserves the complete blockage-warning text, including the
key-value qualification, at description bytes `131475..131686`. The source
contains references to this enumeration from more than one message context.
Message-to-enum ownership remains unresolved. Only the enum inventory and
protocol-model reports differed. Removing the two additive fields restored
exact equality of the parsed protocol models, including parameter and message
records.

The corpus was available in the supplied workspace mirror under
`datasheets_txt/satcom/`. Its replay script was inspected and a copy of the
matching example `replayenv.json` was used in isolated managed workspaces.
The initial managed attempts exited 1 at server startup because the wrapper
directory was missing from PATH.

### Live managed replay

After adding `/opt/cide/native/wrapper/bin` to PATH, the feature passed
`just rreplay` and master passed the same regression recipe using its saved
release binary. The sequential runs used the same Devstral Small 2 24B
Q4_K_XL model and settings, started with empty table-role caches, and used the
same completed checkpoint and Markdown bytes. Both managed servers exited
after their respective runs. Source and checkpoint hashes matched the
recorded replay.

| Live replay measure | Master | Feature |
| --- | ---: | ---: |
| Classified enum tables / members with the same identities | 2 / 31 | 2 / 31 |
| Exact declaration records / linked enum assertion contexts | 0 / 0 | 31 / 0 |
| Parameter definitions / linked assertions / literal properties | 60 / 78 / 44 | 57 / 78 / 44 |
| Unresolved parameter assertions | 25 | 25 |
| Table-role calls / rejected role responses | 30 / 5 | 30 / 6 |
| Structure calls / valid responses | 3 / 3 | 3 / 1 |
| Other model calls / extraction calls | 0 / 0 | 0 / 0 |
| Wall time, including managed server startup | 3m 51s | about 4m 19s |

The live table-role responses varied at the unchanged temperature of 0.2.
At normalized table byte `114005`, the cache keys match across both builds.
Both master votes selected identifier column 1. One feature-run vote omitted
it, so the feature run withheld the three original identifier cells at bytes
`118007`, `118443` and `118701`. The controlled recorded-response replay
retained all three. The live message records were identical, and both runs
left message-to-enum ownership unresolved. Both runs were read-only and left
the declaration semantics unverified.

### Fresh extraction trace

A clean run of the declaration-evidence commit used the same source and
Devstral model, with raw requests and responses captured by the managed CLI
debug flag. The run disabled shadow structure inference and seeded a separate
copy of the validated table-role cache. All 17 primary extraction requests
returned valid empty `files` arrays. The requests for windows 18 and 19
included 31 and 14 complete enum rows respectively. Both coverage
responses for those windows were also empty. This directly shows model-side
omission for the enum rows in this fresh run. The raw responses for the
earlier supplied checkpoint remain unavailable.

The request trace exposed conflicting exchange instructions. The shared
task description requested verbatim `source_anchor` strings and
`messages/<lowercase-slug>.md`, while the active stage requested numbered
segment IDs and explicit case-sensitive message identifiers. Elsewhere in the
fresh baseline, 20 coverage requests produced 73 staged facts in total and
125 rejected entries. The run had 63 exact statement locators, original
assertion mappings of 21 exact, 51 structural and one missing, 57 parameter
definitions, zero linked and 11 unresolved parameter assertions, and 44
literal parameter properties. All 31 enum members retained exact declaration
evidence and zero assertion contexts. The run made 44 model calls in 5m 13s
and published diagnostic `-unverified` output.

An isolated prompt experiment removed the obsolete exchange instructions and
asked for enumeration semantics with `general.md` as the destination when
ownership was unknown. Window 18 returned 31 row-citing facts under an
invented message destination. Publication validation rejected all 31 for
missing source-declared identity, while deferred staging retained the
proposals and their locators. The statement for member `18` also omitted
the key-value qualifier present in the row. Window 19 returned 14 row-citing
facts under `general.md`, including the complete qualification for member
`18`. The experiment recorded 156 rejected extraction entries overall
through window 19. It was interrupted at window 20 after 5m 38s to stay
within the investigation budget. The managed server terminated and the
experimental checkpoint was preserved separately. Coverage and publication
did not run for the experiment.

The prompt experiment was reverted. An increase in positional enum matches
could count facts that the existing publication path rejected, and the
partial run cannot establish a controlled end-to-end improvement. The next
experiment should retain ownerless enum semantics in the active numbered
exchange, trace staged versus rejected evidence, and complete matched fresh
runs before changing the production prompt.

The focused enum test suite, `cargo test --all-targets`,
`cargo clippy --all-targets` and `just build-release` passed.
`cargo fmt --check` reported inherited formatting in `src/bin/aifix.rs` and
`src/cli/commandline.rs`. Changed Rust files pass rustfmt.
`just rbuild` was checked with a dry run because it pulls and rebases from a
missing `github` remote and installs into the user's bin directory.
