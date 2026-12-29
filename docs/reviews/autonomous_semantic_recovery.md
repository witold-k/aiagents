# Autonomous semantic recovery and codec qualification

The production pipeline publishes validated Semantic IR as a self-contained
JSON master. The Rust batch importer reads that collection, generates code
deterministically, and executes independent wire checks. Verification measures
conformance to the master’s bounded wire contract. The source review determines
the assurance of that contract.

## Findings and changes

| Finding | Recovery |
| --- | --- |
| The batch invoked its executable verifier only for text encoder profiles. Complete text codecs had no automatic verification result. | Check canonical output, decoding of independently constructed wire values, separators and terminators, receive tolerance, malformed frames, omission defaults, open indexed boundaries and supported conditional or disjoint layouts. |
| Broad payload refinement discarded individually supported fields whenever it failed to establish an exhaustive compatible layout. Exact keys were also actionable only while the payload carried an incomplete marker. | Retain compatible partial fields and reopen the affected layout when they change its input. After a broad failure, focus one request and an independent audit on a source-witnessed key. Reopen an apparently complete layout when it omits an exact named binding. Archive the superseded interpretation and revalidate dependencies. |
| A discriminator review could mark an occurrence non-operative and suppress formalization even when an independently reviewed catalogue identified that exact occurrence as current. | Adjudicate opposing authority findings using original occurrence evidence. Preserve the previous discriminator finding. Uncorroborated negative findings and unresolved disputes still withhold operative authority. |
| A wrong-case or unresolved model selector could exhaust the codec task despite an exact operative witness. | Offer the exact case-sensitive declared spelling for a separate applicability audit when a unique operative witness exists. The original discriminator assessment remains available. Prioritize eligible messages that already have a complete payload and lack their frame binding. |
| An integer default witness could match the integer prefix of a fraction. The first stricter check also rejected a qualified archived default whose parameter label included a quoted identifier. | Parse the full literal and recognize qualified default clauses with quoted labels. Existing saved OpenAMIP defaults validate and their generated Rust bytes are unchanged. Complete-payload review receives each field’s binding, units, presence, defaults and citations. |
| The relationship review’s fragment budget could make a retrievable relationship ineligible when the original evidence arrived in many overlapping or adjacent excerpts. | Offer compact original-byte ranges containing every supplied fragment. Keep the same endpoint, quote and qualification checks. Saved ineligible receipts still replay with their original requests. |
| Fixed-header packet and escaped-transport scopes had external oracle coverage but lacked automatic executable status from the batch. | Verify independent packet octets, declared bit geometry, canonical enumeration values, sequence bounds, response correlation and integrity trailer handling. Verify escape and inverse escape over all octets plus terminal, empty-delimiter and size behavior. |

The completion report retains the scheduler’s stop reason and identifies
whether it reached a fixed point of the scheduled strategies, hit a budget,
or encountered an interrupted provider. It includes remaining primary
blockers. A fixed point can contain unresolved requirements.

## Matched saved inputs

The baseline is `5c14fcd78b1185d9b61743aff6f1ee1ad03d5893`. Both sides used the
same archived source and IR. The matched OpenBMIP master includes the same
explicit request-status policy as the baseline.

| Metric | Saved OpenAMIP baseline → candidate | Saved OpenBMIP baseline → candidate |
| --- | ---: | ---: |
| Projected identities and published message files | 34 → 34 | 39 → 39 |
| Operative identities | 27 → 27 | 27 → 27 |
| Canonical wire identities | 9 → 9 | 27 → 27 |
| Typed wire discriminators | 9 → 9 | 35 → 35 |
| Semantic records | 180 → 180 | 285 → 285 |
| Typed parameters | 24 → 24 | 7 → 7 |
| Complete directional payload contracts | 8 → 8 | 21 → 21 |
| Indexed parameter families | 4 → 4 | 0 → 0 |
| Conditional payload contracts | 0 → 0 | 0 → 0 |
| Confirmed graph relationships | 2 → 2 | 0 → 0 |
| Derived periodic report relationships | 1 → 1 | 0 → 0 |
| Unresolved findings | 45 → 45 | 79 → 79 |
| Conflicting findings | 0 → 0 | 0 → 0 |
| Generation-ready message scopes | 9 → 9 | 38 → 38 |
| Generated Rust artifacts, including transport | 9 → 9 | 40 → 40 |
| Generated message identities | 8 → 8 | 16 → 16 |
| Successful request/response pairs | 0 → 0 | 3 → 3 |
| Automatically verified scopes | 0 → 8 | 0 → 40 |
| Automatically verified message identities | 0 → 8 | 0 → 16 |
| Failed verification scopes | 0 → 0 | 0 → 0 |
| Generation or verification provider calls | 0 → 0 | 0 → 0 |

All active Rust artifacts and the collection module match the baseline bytes.
The OpenAMIP verification covers `A`, `a`, `B`, `c`, `E`, `F`, `K` and
`P`. The legacy periodic behavior `wire` scope has no automatic executable
profile. The archived oracle covers it. OpenBMIP verification includes
11 request encoders, 11 request codecs, eight success response encoders,
eight success response codecs, and both escaped transport scopes. The
archived harness passed all 107 checks across 19 suites against the candidate
artifacts.

A copied compatible schema-36 fixture reproduced the prior IR and Rust.
Two offline runs also matched byte-for-byte, with an intentionally
unreachable provider and inference flags enabled. The source and checkpoint
SHA-256 digests remained unchanged.

Graph-only replay produced diagnostic IR without publication. Offline
`--no-codegen` published the master without creating a Rust batch. A copied
schema-34 archive was refused and its source and checkpoint hashes remained
unchanged.

## Matched fresh extraction with a fixture provider

Each baseline and candidate pair used the same original document and mock
provider responses for matching prompts. The additional responses were
exercised only when a new strategy had enough source evidence to run.
Each fixture published exactly one JSON message. Provider usage metadata
was unavailable from the fixture server.

| Fixture | Baseline → candidate | Provider calls | Admitted / exhausted completion attempts |
| --- | --- | ---: | ---: |
| Apparently complete positional interpretation | Positional binding → exact `when` key, with one complete layout on each side | 9 → 14 | 1 / 0 → 2 / 0 |
| Broad review lacking a complete compatible layout | 0 → 1 complete layout, with an independently reviewed key | 6 → 13 | 1 / 1 → 3 / 0 |
| Wrong-case selector proposal | 0 → 1 supported discriminator, generated codec and verified identity | 15 → 16 | 3 / 1 → 4 / 0 |

Elapsed wall time for the fixture processes was under 0.1 seconds per run.
The artifact-producing case includes the Rust compiler and executable
verification in that measurement. Production model latency and inference
cost require separate measurement.


## Production coverage still open

The user-reported clean OpenAMIP extraction at the baseline had 40 projected
identities, 24 operative identities, four canonical wire identities,
14 discriminators, 184 semantic records, nine complete directional payload
contracts, 40 published JSON messages, two generation-ready scopes, two Rust
artifacts (`F` and `c`), zero automatically verified scopes and zero confirmed
relationships. The preceding extraction generated verified encoders for
`F`, `G`, `a` and `c`.

The exact production input for those results was unavailable. The available
OpenAMIP and OpenBMIP production checkpoints use schema 34 or 35. The
current workflow requires schema 36. The configured local inference wrapper
was also unavailable. Fresh production coverage, changes in provider and
token use, and recovery of the four-message production set and the six-to-eight
message production target remain unmeasured.

The controlled fixtures demonstrate the disputed authority, selector,
named-layout, wrong-unit, default, conditional and indexed failure modes.
The current production findings for `c`, `G`, `B`, and `P` still need a
matched source-backed production review. The available archive already
contains the source-supported `c` omission default and the open indexed
layouts. The relationship changes address requests already retrieved from
source evidence. Retrieving absent reference candidates and expressing
cross-message indexed agreement remain open. Wider conditional combinations
and higher-level state behavior also need independent executable witnesses.

## Reproduce

From the repository root, use `cargo fmt --all -- --check`,
`cargo clippy --locked --all-targets -- -D warnings`,
`cargo test --locked --all-targets`, and
`cargo test --locked --release --all-targets`. Use `just build-release`
for the release build and its normal checks. `just rbuild` also pulls and
installs.

Run the fixture tests `an_unresolved_selector_proposal_can_recover`,
`partial_field_progress_reopens`, `source_key_evidence_reopens`, and
`exhausted_broad_payload_review_decomposes` through `cargo test --test mod`.
The corresponding source and mock provider are in
[the production entry-point tests](../../tests/workflows/chunked_transform_assertion_exchange_test.rs).

For persistent input comparisons use the archived original source and IR
identified in [the saved input report](message_publication_regression_recovery.md).
For the OpenBMIP JSON publication add
`--request-status-policy 0 'The worked command uses zero for the reply-status bits.'`.

```sh
aifix_message_context --batch-json "$source" "$ir" "$master"
aifix_message_context --generate-from-json "$master/manifest.json" --output "$output"
```

The original comparison used the archived oracle below. The [Rust qualification guide](rust_qualification.md) gives the current saved-master matrix and consumer checks.

```text
python3 ../aiagents12-evaluation/aiagents13-offline.tGHn4R5H/verify-current-artifacts.py \
  "$results" ../aiagents12-evaluation/continuation-saved-qualification
```

Name the two Rust output directories `amip` and `bmip-matched` under
`$results`. Compare active artifact filenames and contents from the batch
manifests, including shared transport artifacts and the collection module.

The debug and release all-target suites passed 794 tests each. Strict
Clippy and the release build passed. The run reused the pre-existing
untracked dependency lockfile, SHA-256
`b5de23e813d0850b4003d21f9457e91b464aaa9912a97aeab747e4ff042be0f7`.

Code checkpoints on the feature branch were `aba8aad`, `7234f9b`,
`d82a9c2`, `ba2275c`, `965c962`, `1918874`, `7642988`, `054c9ce`,
`33e6dca` and `2c33fb4`.


## Merge assessment

The changes qualify for continued integration testing on the feature branch.
A production merge should wait for one matched clean model-backed run with
the production inputs. Review the admitted declaration and payload evidence
before interpreting any change in artifact counts.
