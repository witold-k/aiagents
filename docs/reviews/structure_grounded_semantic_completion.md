# Structure-grounded semantic completion and qualification

The feature branch started at `0f78355`, the preceding qualification
checkpoint. The production path remains source document → validated
Semantic IR → published JSON master → deterministic Rust → executable
verification. Newly derived facts use the existing IR and carry original
source evidence. No inference runs during publication, generation or
explicit offline replay.

## Findings and changes

| Confirmed failure mode | Implemented recovery |
| --- | --- |
| The accepted table role and the local codec selector were reviewed independently. An absent local model proposal could block an exact current declaration even when the shared first field established its role. | Correlate the reviewed original row and literal cell with the admitted layout and a closed literal grammar or explicit first-field role. A shortened column label requires the full role in the enclosing source section. Preserve exact case, header, declaration and grammar witnesses. An ambiguous name, a count column or an opposing authority finding blocks the derivation. |
| A weak extracted seed could avoid occurrence review. A continued table could lose its reviewed column when its caption differed only by an explicit continuation marker. | Reconsider spanning seeds against their original geometry. Reuse an exact continued caption in the same section and grid width, with row-level review. Reserved rows and parameter continuations still need evidence of an operative message. |
| Illustrative duplicate identities could compete with normative declarations for a selector. A negative decision at one occurrence could suppress formalization at a stronger occurrence. | Retain illustrative entries and evidence, exclude those entries from wire collisions, and independently adjudicate a unique reviewed declaration against the earlier negative evidence. Propagate exact sender and receiver headings to the codec binding when both endpoints are explicit. Use opposite, evidenced endpoint directions to disambiguate a shared selector when every candidate is accounted for. |
| An orphan typed field could make an accepted contract look complete. Field drafts could splice a positional description onto a named token. Large embedded images could displace adjacent semantic evidence. | Reconcile source obligations against the contract's referenced fields. Scope focused review to exact declaration cells and continuations, with independent same-row labels grounding split tokens. Compact embedded image bytes only in model excerpts. Preserve original coordinates and source bytes. |
| An accepted contract could omit an explicit default or fixed value, or give an angular unit to a timing field. A syntactically valid but overly narrow indexed family could remain undetected. | Reopen contracts for explicitly optional positions, positional and named omission defaults, mandatory constants and open-domain witnesses. Draft narrowly bounded repairs from original facts, review the complete numeric qualifications against their clauses, record unresolved or conflicting obligations, and preserve the superseded review. Retry a rejected indexed draft with one materially distinct interpretation and independently review layout and domains. |
| A compiling codec could agree with its own inputs while rejecting a documented valid frame. A failed executable could remain labelled ready in the report. | Run exact, case-sensitive original example vectors where a source section explicitly establishes their validity and the codec owner is unique. Canonical example sections also check exact canonical encoding. Record original span offsets. An executable failure blocks release of that artifact and retains a diagnostic file. |
| Some direct response clauses could be absent from the model-supplied relationship hypotheses. | Recover explicit, unqualified immediate response clauses between unique operative endpoints. Store timing, case-sensitive endpoints and original evidence. Conditional response syntax and configuration dependencies still require a separately qualified interpretation. |

A provider's independent audit is still model-supported assurance. It does
not raise a fact to the repository's `Reviewed` assurance level. Executable
checks establish wire behavior for the selected contract and vectors. Source
correctness and contract completeness have their own acceptance gates.

## Matched fresh extraction

Both revisions used the same original synthetic source and the same fixture
answers for matching requests. The ordinary extraction command published
one message in each run. These experiments used a local deterministic HTTP
fixture. Provider token metadata was unavailable.

| Fixture | Baseline → candidate | Fixture provider calls | Local wall time |
| --- | --- | ---: | ---: |
| Review-approved catalogue with a source-backed type column and no local selector proposal | 0 → 1 typed selectors, generated identities, generated codecs and independently verified scopes | 23 → 21 | 0.015 s → 0.147 s |
| Apparently complete numeric tuple with a documented omission default | Two fields change from degrees to seconds. The final field becomes optional with effective default zero. Both sides report one complete layout. | 18 → 20 | 0.014 s → 0.064 s |

The tuple comparison preserves parameter identities and types. When the
independent reviewer rejects the correction, the default entry point
publishes the original facts and their source obligation, withholds payload
completeness, and emits no Rust. A separate fixture supplies a documented
wire vector that the internally consistent codec rejects.

Run the fixture tests with `cargo test --locked --test mod exact_catalogue_role`
and `cargo test --locked --test mod tuple_`. The source and mock answers live
in the checked-in production entry-point tests.

## Matched saved inputs

The saved OpenAMIP and OpenBMIP protocol sources and semantic snapshots are
the historical qualified inputs described in the prior replay report.
OpenBMIP uses the same explicit request-status policy throughout.
The schema-36 checkpoint path uses an unchanged synthetic checkpoint and
an unreachable provider. Production checkpoints from earlier schemas were
not migrated.

| Metric | Saved OpenAMIP baseline → candidate | Saved OpenBMIP baseline → candidate |
| --- | ---: | ---: |
| Projected identities and published message files | 34 → 34 | 39 → 39 |
| Operative identities | 27 → 27 | 27 → 27 |
| Canonical wire identities after IR republication | 9 → 20 | 27 → 27 |
| Typed discriminators after IR republication | 9 → 20 | 35 → 35 |
| Typed parameters | 24 → 24 | 7 → 7 |
| Complete directional payload contracts | 8 → 8 | 21 → 21 |
| Indexed families | 4 → 4 | 0 → 0 |
| Conditional payload contracts | 0 → 0 | 0 → 0 |
| IR records after republication | 180 → 194 | 285 → 285 |
| Unresolved findings after republication | 45 → 48 | 79 → 79 |
| Conflicting findings | 0 → 0 | 0 → 0 |
| Rust artifacts | 9 → 9 | 40 → 40 |
| Generated and independently verified message identities | 8 → 8 | 16 → 16 |
| Independently verified scopes | 8 → 8 | 40 → 40 |
| Failed scopes | 0 → 0 | 0 → 0 |
| Unavailable scopes | 1 → 1 | 0 → 0 |
| Request/response pairs | 0 → 0 | 3 → 3 |

Both the saved JSON master path and the archived IR republication path
generated the same Rust bytes. This includes both OpenBMIP transport
artifacts and both generated collection modules. The archived oracle
passed 107 checks across 19 suites. The synthetic checkpoint replay
reproduced the IR, JSON manifest and Rust byte for byte with model-stage
flags enabled and an unreachable provider. The graph-only and
`--no-codegen` diagnostics passed. A second offline publication over the
same output directory produced identical bytes. A copied schema-35 archive
was rejected with its original source and checkpoint hashes intact.

Republishing the OpenAMIP IR established eleven additional canonical wire
bindings for `G`, `H`, `I`, `L`, `M`, `N`, `R`, `T`, `X`, `Y` and `i` using
original evidence alone. The unknown text-codec applicability count dropped
from 25 to 14 and the payload-blocked count rose from one to twelve. The
eight complete text codecs kept their exact bytes. Loading the earlier
published JSON master directly retained its nine selectors and the same
Rust bytes.

Three further OpenAMIP records preserve uncovered source obligations in
contracts that previously appeared complete. They identify the named option
and optional unnamed integer position in `N`, four named fields in `W`,
and `restartReason` in `Y`. The archive already had a qualified `c` contract
and both open indexed layouts. The existing periodic relationship survived.
The new immediate-response path has a controlled fixture and added no
relationship to either archive. All saved-input generation and verification
ran with zero provider calls. In one local release comparison, the
combined publication and two generation paths took 2.31 → 2.88 seconds
for OpenAMIP and 9.20 → 10.50 seconds for OpenBMIP.

Use the saved source and Semantic IR file paths from the prior
qualification. To reproduce the saved JSON path, skip `--batch-json`
and point the generator at the previously published manifest.

```sh
aifix_message_context --batch-json "$source" "$snapshot" "$master"
aifix_message_context --generate-from-json "$master/manifest.json" --output "$output"
```

OpenBMIP republication uses
`--request-status-policy 0 'The worked command uses zero for the reply-status bits.'`.
Run the archive harness with the OpenAMIP output named `amip` and the
OpenBMIP output named `bmip-matched`. Use a separate comparison directory
when checking a different revision.

## Clean production coverage

The user-reported clean extraction at `0f78355` remains the production
comparison point. It reported 40 projected identities, 26 operative
identities, five canonical wire identities, 15 typed discriminators, 194
semantic records, 11 complete directional payload contracts, 39 typed
parameters, 40 JSON message files, two verified codec scopes (`F` and `c`),
zero indexed families, zero conditional contracts, zero confirmed
relationships and 48 unresolved findings. It stopped with `no_progress`
after three passes with 51 admitted and 53 exhausted attempts. Catalogue
and formalization used 377 provider calls.

The exact associated production checkpoint and a working production
inference provider were unavailable in this workspace. The configured
`/opt/cide/native/wrapper/bin` path did not provide `llama-server`. The archived source
confirms the structural excerpts that motivated the fixes, including
continuation captions, the first-field type rule, the numeric timing
tuple, the fixed optional value and open indexed families. Archived IR and
controlled fresh extraction provide separate evidence. A new clean
OpenAMIP extraction, the exact dispositions of `A`, `a`, `E`, `G`, `K`, `N`,
`B`, `P`, and the numerical production recovery, provider use and token
targets remain unmeasured.

Remaining source work includes context-dependent variants, optional
positional obligations without an explicit assignment, constraints that
span several named fields, qualified response clauses, and indexed domains
whose membership depends on another message. The current conservative
literal and clause recognizers leave unfamiliar or contradictory forms
available for targeted review.

## Reproduction and merge assessment

Use `cargo fmt --all -- --check`,
`cargo clippy --locked --all-targets -- -D warnings`,
`cargo test --locked --all-targets`,
`cargo test --locked --release --all-targets`, and `just build-release`.
The historical source and snapshot paths, archive oracle invocation and
optional request-status policy are listed in the preceding qualification.
For a compatible checkpoint, copy the source and checkpoint into a
dedicated output directory and set both `AIFIX_IDENTITY_REPLAY=1` and
`AIFIX_OFFLINE_REPLAY=1` before invoking the ordinary task. Keep the fixture
configuration in its own directory, such as `config/config.json`. The loader
reads sibling JSON files as configuration overlays. Leave the input archive
untouched.

```sh
AIFIX_IDENTITY_REPLAY=1 AIFIX_OFFLINE_REPLAY=1 \
  aifix -c config/config.json -f . -t extract_message_tables -a source.md \
  --document-wide output
```

The check reused the existing dependency lock, SHA-256
`b5de23e813d0850b4003d21f9457e91b464aaa9912a97aeab747e4ff042be0f7`.

Key commits are `be80354` for occurrence and payload reconciliation,
`3374b32` for independent contract reopening, `243dfff` for continued
catalogues, `bd16358` for explicit executable examples, `6ef906d` for
occurrence-scoped completion, `fa8e69c` for exact selector roles,
`c4b199f` for named qualifications and failed readiness, `a8a5335` for
immediate responses, `90abaf5` for explicit directions and saved-master
readiness, `e13baef` for omitted positional options, and `6b4ab0c` for
offline recovery of proven bindings. Run `git log --oneline 0f78355..HEAD`
for the complete local series.

Recommend the feature branch for further qualification. A production merge should wait for a matched clean,
model-backed OpenAMIP run and an evidence review of the affected contracts.
The available saved-input checks measure regression safety and the
deterministic behavior of the new paths.

[Previous qualification and archived input commands](autonomous_semantic_recovery.md)
