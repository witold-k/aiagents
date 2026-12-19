# Blocker-driven semantic completion qualification

The reference build is `a8d17280dbfde22936a5e40de408c4c02611df5e`. The branch
first pins discovery resumption in `38d6f6f` and then integrates authority
recovery and local scheduling in `3f11651`. Commit `4687421` makes conflicting
supplemental declarations visible in the master and blocks affected generation
scopes. The source and JSON generation
boundary described in [the JSON master qualification](json_master_codegen.md)
is unchanged.

## Confirmed bottlenecks

- Discovery mapped the inference budget error to a negative catalogue vote.
  It saved the resulting list as complete and skipped all later discovery
  once assertion ownership had been reviewed. The new checkpoint stores
  source-positioned decisions and pending requests separately. The acquisition
  pass can resume even after ownership is frozen. Compatible exact original
  additions project into the IR without rebinding prior ownership. Incompatible
  supplemental claims remain in the checkpoint and appear in the JSON master
  as conflicting source candidates.
- The implicit eight-table cap could cut discovery short with inference still
  available. By default the bounded catalogue pass can now reach all structural
  tables. Explicit CLI and environment table limits retain precedence.
- Catalogue coverage and exact source rows for unresolved identities or
  ambiguous leading-row authority guide further review. A grounded, unbound
  reference can prioritize a table with an exact case-sensitive identifier.
  The mention confers no declaration authority. A provider request
  failure during catalogue or semantic completion still publishes the
  source-validated partial master and retains the failed process status. The
  completion report is available alongside the audit when Rust generation is
  disabled.
- A malformed catalogue reply leaves the request unresolved and permits one
  focused JSON-format retry under the same budget. First and retry receipts
  are stored separately, with the original table and candidate locations.
  Reports distinguish malformed and exhausted replies from negative evidence.
- The scheduler attempted all discriminators in index order before any local
  payload work. Local review then followed source order and could interrupt a
  late identity repeatedly. Shared dependencies still run first. Within local
  work, persisted turn counts and actionable priorities give later entries a
  chance under a bounded budget. Defined format exclusions skip the respective
  acquisition stages. Coverage reports count admitted, exhausted, interrupted
  and invalidated attempts and separate semantic blockers from artifact readiness.
- A repeated leading row could be blocked by the structural authority gate
  even if a generic catalogue review accepted the table. The focused review
  compares the original row's heading, adjacent rows and other exact
  occurrences. Only an affirmative review of the selected spelling and
  occurrence qualifies the row. The original header, conflict and historical
  gates still apply.
- An invalid deterministic indexed draft can fall back to one source proposal.
  An exhausted indexed attempt previously kept blocking consideration of
  applicable variant evidence. Changes to stage outcomes now participate in
  convergence. The original independent evidence checks still gate admission.
- A local, explicit response payload label can schedule the existing response
  reviewer before a packet envelope or numeric discriminator is known.
  Response assurance and packet generation requirements remain independent.

Schema-36 checkpoints can omit the new state. They remain readable without
migration. Old checkpoints cannot supply negative review receipts the
previous workflow never stored. A subsequent live run may review those
requests once. Completion retains at most 48 exact interrupted-response
receipts and 2 MiB of request and response text. Receipts are diagnostics and
resume state, and their hypotheses still pass the ordinary source checks.

## Matched-input regression results

The same saved schema-v2 masters were passed to the reference and candidate
independent generators. The archived OpenBMIP master retains its original
explicit request-status policy.

| Metric | Saved OpenAMIP before → after | Saved OpenBMIP before → after |
| --- | ---: | ---: |
| Source tables with admitted message anchors | 5 → 5 | 3 → 3 |
| Projected message entries | 34 → 34 | 39 → 39 |
| Published message JSON files in the input master | 34 → 34 | 39 → 39 |
| Canonical wire identities | 9 → 9 | 27 → 27 |
| Entries with operative declaration evidence | 27 → 27 | 27 → 27 |
| Typed wire discriminators | 9 → 9 | 35 → 35 |
| Typed semantic records | 180 → 180 | 285 → 285 |
| Typed contracts with indexed bindings | 2 → 2 | 0 → 0 |
| Typed contracts with named or indexed bindings | 3 → 3 | 0 → 0 |
| Complete directional payload contracts | 8 → 8 | 21 → 21 |
| Generation-ready message scopes | 9 → 9 | 38 → 38 |
| Generated active artifacts, including transport | 9 → 9 | 40 → 40 |
| Successful request/response wire pairs | 0 → 0 | 3 → 3 |
| Automatic verification successes / failures | 0 / 0 → 0 / 0 | 0 / 0 → 0 / 0 |
| LLM calls during generation | 0 → 0 | 0 → 0 |

All active Rust modules and collection roots matched byte-for-byte. The
archived harness passed all 107 executable checks across 19 suites,
including the indexed OpenAMIP `B` and `P` domains and the binary OpenBMIP
request, response, and transport scopes. The zero automatic counts on these
archives reflect their codec profiles. Those profiles have separate external
behavioral tests. The saved OpenAMIP input emitted eight text frame codecs
and one scoped wire artifact. The saved OpenBMIP input emitted 11 request
encoders, 11 request codecs, eight success-response encoders, eight
success-response codecs and two transport scopes.
Republishing from the same validated IR and exact source also matched every
collection component, including the active and immutable manifests, 34
OpenAMIP message files and 39 OpenBMIP message files. The reviewed-only policy
roundtrip matched as well.

A two-catalogue fixture reproduced the original bug against the pinned
reference binary. With a three-call catalogue budget, each build initially
published one message. A second ordinary invocation on the same checkpoint
published one message with zero new calls on the reference. The candidate
published both messages with three new calls and reused the completed first
table review. Other fixtures cover negative vote reuse, occurrence-specific
authority, fair turns and pending substeps with a one-call budget, and
inference-free replay both before and after the catalogue completes. Default
workflow fixtures also verify independent continuation-row review and publish
a named, conditionally required integer field through the JSON master without
assuming an absent wire contract. The matched schema-36 replay fixture
reproduced its IR, Rust files and single verified encoder with zero provider
requests on both revisions.

A matched logical-response fixture measured 6 provider calls on the baseline
and 10 on the candidate. The four added calls acquired and reviewed an explicit
response enumeration. Its response payload reached readiness. The outgoing
payload remained blocked, and both runs emitted zero Rust artifacts without
an independently established wire contract. Other default-workflow fixtures
retain the original immutable snapshot when catalogue claims conflict and
replay additive case-sensitive payload variants byte-for-byte. The archived
baseline and candidate both published the case-sensitive variants after nine
provider requests. A nine-table fixture measured ten total requests and zero
projected messages on the baseline, and thirteen requests and one projected
message on the candidate. The three added requests reviewed the final table.
In a matched mixed-layout fixture, both versions exhausted the indexed review.
The baseline then stopped at seven requests. The candidate used one further
request to confirm the source-backed variant selector and retained its two
incomplete alternatives. Neither run generated Rust for the incomplete layout.

The reported current production baseline is 42 projected messages, 10
canonical wire identities, 19 discriminators, 213 semantic records, 12
directional payload contracts, and four verified encoders (`F`, `G`, `a`,
`c`). The corresponding compatible production checkpoint or master was
unavailable in this workspace. The archived OpenAMIP and OpenBMIP checkpoints
were schema 34, with a later OpenAMIP checkpoint at schema 35. None was
migrated. The configured local inference wrapper was also unavailable, so
the production improvement target of six to eight verified identities
remains unmeasured. Historical saved-IR comparisons measure preservation of
lowering and verification, while the controlled fixtures isolate changes to
semantic acquisition without extraction variability.

## Reproduce

Use the saved IR and source paths in the
[original publication regression report](message_publication_regression_recovery.md)
to construct the OpenAMIP and OpenBMIP masters. Run the same command at
`a8d1728` and the candidate for each unchanged master.

```bash
aifix_message_context --generate-from-json "$master/manifest.json" --output "$output"
(cd "$output" && sha256sum ./*.rs)
cargo test --test mod catalogue_resumes_after_budget
cargo test --test mod catalogue_resumes_a_malformed_review
cargo test --test mod repeated_leading_row_requires_occurrence_specific_operative_review
cargo test --test mod semantic_turns_reach_later_messages
cargo test --test mod default_workflow_publishes_valid_partial_json_when_completion_provider_disconnects
cargo test --test mod explicit_response_payload_completes_without_a_packet_envelope
cargo test --test mod default_discovery_reaches_a_late_catalogue
cargo test --test mod grounded_reference_prioritizes
cargo test --test mod conflicting_resumed_catalogue_reviews
cargo test --test mod additive_case_sensitive_variants
cargo test --test mod an_exhausted_indexed_layout
cargo test --test mod explicit_text_only_source_skips
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo test --release --all-targets
just build-release
```

For the independent executable suite use the archived
`verify-current-artifacts.py` driver and oracle source directory identified
in the [JSON master qualification](json_master_codegen.md).
