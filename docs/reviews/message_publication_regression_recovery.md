# Message publication regression recovery

The comparison starts at `42e3f45`. The fetched `origin/master` was
`935d732` and was already an ancestor. Changes are in `5aafe96` and
`8c312a3`.

## Confirmed causes

- `44b4f42` introduced an early return from document-wide completion and
  replaced the supplied discovery-table limit with the document options.
  `21101b6` made that path the default. The recovered precedence is explicit
  CLI, environment, then the mode default.
- In `42e3f45`, the restored publisher enumerated checkpoint assertion groups.
  A catalogue identity without such a group could exist in the IR and have
  zero JSON files. The new exporter enumerates the validated message index.
  The legacy destination guard also ran before the document-wide path knew
  whether it would use that directory.
- `d38b909` introduced an offline switch that supplied defaults to the
  inference flags. Explicit environment values still won. A counting HTTP
  endpoint observed one request and a failed exit on the baseline, then
  zero requests and a successful exit on the same checkpoint with all six
  inference flags enabled. Checkpoint hashes matched before and after.
- The coverage renderer treated every non-ready scope as blocked.
  It now renders the scope's assessed status. The encoder verifier used
  to run after the artifact entered the active Rust collection. A compilation
  or behavioral failure now keeps the Rust source as a diagnostic artifact,
  outside the collection and the successful-artifact count.

The explicit analysis-only Rust guard from `42e3f45` was retained and
exercised through the default CLI. Both JSON paths use existing source
validation. Per-message data is serialized from the IR with its original
evidence and assurance labels. Legacy normalized source-window coordinates,
review-response transcripts and old packaging metadata remain in the
checkpoint or diagnostics. They are distinct from the original source
coordinates and reviewed findings present in the IR.

## Same-input baselines

The [AIAGENTS9 results](end_to_end_message_generation9.md),
[AIAGENTS10 results](document_wide_message_generation10.md), and
[AIAGENTS11 results](semantic_completeness11.md) describe separate source
snapshots, targeted completion and external executable qualification.
The matched saved IRs below isolate lowering and readiness from extraction
and new projection. The synthetic checkpoint controls the projection path.

| Metric | Saved OpenAMIP IR, before → after | Saved OpenBMIP IR, before → after | Schema-36 fixture replay, before → after |
| --- | ---: | ---: | ---: |
| Projected identities | 34 → 34 | 39 → 39 | 1 → 1 |
| Canonical wire identities | 9 → 9 | 27 → 27 | 1 → 1 |
| Typed semantic records after materialization | 180 → 180 | 285 → 285 | 8 → 8 |
| Complete directional payload contracts | 8 → 8 | 21 → 21 | 1 → 1 |
| Supported graph relationships | 2 → 2 | 0 → 0 | 0 → 0 |
| Derived periodic report relationships | 1 → 1 | 0 → 0 | 0 → 0 |
| Per-message JSON files | unavailable → 34 | unavailable → 39 | 1 legacy → 1 IR |
| Generation-ready message scopes | 9 → 9 | 38 → 38 | 1 → 1 |
| Active Rust artifacts, including transport | 9 → 9 | 40 → 40 | 1 → 1 |
| Successful wire pairs | 0 → 0 | 3 → 3 | 0 → 0 |
| Automatically verified scopes | 0 → 0 | 0 → 0 | 1 → 1 |
| LLM requests on the matched run | 0 → 0 | 0 → 0 | 0 → 0 |

All active Rust files and collection roots matched byte-for-byte, and both
archived collections compiled with warnings denied. The saved OpenAMIP IR
still lowers `a`, `A`, `B`, `c`, `E`, `F`, `K`, and `P`. The archived
oracles exercise the indexed and enumeration domains for `B` and `P`.
The saved OpenBMIP IR still lowers 11 request encoders, 11 request codecs,
eight success-response encoders, eight success-response codecs, and two
transport scopes. The independent archival harness passed 107 assertions
across 19 suites before and after. The zero automatic count on those
saved IRs reflects their bidirectional and binary generation profiles.

Both matching archival checkpoints use schema 34. The later OpenAMIP
archive examined uses schema 35. Schema 36 rejected each archival input,
and the copies retained their exact bytes. There was no compatible saved
input for the reported production set `F`, `G`, `a`, `c` in the available
archives. That exact set still needs qualification with its own checkpoint.
The eight historical codecs prove that the matched saved contracts are still
accepted. Counts from different extraction runs cannot establish whether a
production difference arose in extraction, projection, or readiness.

## Reproduction

Build the CLI from the baseline and candidate and run against the same
source and IR bytes. The two archived inputs are under
`aiagents11-evaluation/final/amip-m9-replay/first` and
`aiagents11-evaluation/final/bmip-replay/first`. The IR in each is
`offline.json.semantic-ir.json`. Their SHA-256 digests are
`13d4a4c08a86118346c0b6ca636ab49b3f880f3120a7483406a0ca96f579ac2e`
and `a74ad3124da358ffac44d975693985d3b2ead3d206f459cdcdcfb1f41bab049c`.

```sh
aifix_message_context --batch-rust "$source" "$ir" "$rust_dir" --allow-model-supported
aifix_message_context --batch-json "$source" "$ir" "$json_dir"
collection=$(jq -r '.rust_collection' "$rust_dir/manifest.json")
rustc --edition 2024 -D warnings --crate-type lib "$rust_dir/$collection"
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```

For the saved binary input, append
`--request-status-policy 0 'The worked command uses zero for the reply-status bits.'`
to the Rust command. Use `aifix_qualify historical-consumer` for the
archived executable checks with the oracle sources from
`aiagents12-evaluation/continuation-saved-qualification` and the AMIP and
BMIP batches. The earlier run used the archived `verify-current-artifacts.py`
driver. [Current command and input paths](rust_qualification.md#reproduce-the-migrated-checks)

The schema-36 path uses the
`fresh_partial_receive_contract_generates_and_replays_a_text_encoder`
integration fixture. It checks the active Rust bytes, JSON snapshot, verification
outcome and untouched checkpoint with production replay options. The full
suite passed 760 tests. The baseline and candidate comparisons did not use
fresh production extraction.
