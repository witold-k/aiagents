# JSON master code generation qualification

The baseline is `c65594c26b2afd2387fce1c9101c2341c2cb1162`.
On that revision, the document-wide workflow wrote Rust before its message
JSON. A Rust output-destination error prevented JSON publication. A matched
fixture with an unusable Rust destination returned an error on both revisions,
but only the candidate published the master. An HTTP probe observed zero LLM
requests with all six inherited inference flags enabled. The archived
IR-to-Rust command and JSON publisher were separate consumers of the IR.

The production workflow now publishes the self-contained JSON master and
reloads it for generation. The importer validates the source, IR, persisted
policy, manifest and every message file before writing Rust. The source is
stored as an exact UTF-8 string in `source.json`, so a copied collection
works without the original document file, a checkpoint or an LLM connection.
The original [publication regression report](message_publication_regression_recovery.md)
identifies the archived inputs, their digests, and the executable oracle driver.

## Matched inputs

The baseline columns use direct IR generation and the baseline JSON publisher
on the same saved source/IR pairs. The candidate uses `--batch-json` followed
by `--generate-from-json`. The current-schema synthetic fixture uses the
standard checkpoint replay workflow on both revisions.

| Metric | Saved OpenAMIP before → after | Saved OpenBMIP before → after | Schema-36 fixture before → after |
| --- | ---: | ---: | ---: |
| Projected message identities | 34 → 34 | 39 → 39 | 1 → 1 |
| Published per-message JSON files | 34 → 34 | 39 → 39 | 1 → 1 |
| Typed semantic records | 180 → 180 | 285 → 285 | 8 → 8 |
| Complete directional payload contracts | 8 → 8 | 21 → 21 | 1 → 1 |
| Generation-ready message scopes | 9 → 9 | 38 → 38 | 1 → 1 |
| Generated active artifacts, including transport | 9 → 9 | 40 → 40 | 1 → 1 |
| Automatically verified scopes | 0 → 0 | 0 → 0 | 1 → 1 |
| Failed verification scopes | 0 → 0 | 0 → 0 | 0 → 0 |
| LLM calls during generation or replay | 0 → 0 | 0 → 0 | 0 → 0 |

All active Rust files and collection roots matched byte-for-byte, and both
archived collections compiled with warnings denied. The combined SHA-256
fingerprints of the sorted filename-to-SHA-256 JSON maps were
`d5313f8524193903b68c0040fae9f8e8f794c15fff2b85739b2923da122bdc71`
for OpenAMIP and
`4cb16d71415f0c2d799d78d745fc11fb6fec9511c97a85aa3f3d230c7c15cca1`
for OpenBMIP. All 107 archived executable checks in 19 suites passed. Selecting
`B` or `P` individually reproduced its corresponding full-batch module.
The OpenBMIP result retained 11 request encoders, 11 request codecs, eight
success-response encoders, eight success-response codecs, three successful
wire pairs and two transport scopes. Its explicit request-status policy was
stored in the master and consumed by the independent generator.

The zero automatic verification counts on the historical IRs reflect those
text codec and binary profiles. The separate archived oracles verified their
behavior. The four reported production OpenAMIP encoders `F`, `G`, `a` and
`c` still require their matching production checkpoint or IR. The archived
OpenAMIP and OpenBMIP checkpoints tested here were schema 34. They were rejected
by schema 36 and their hashes remained unchanged. The later schema-35 OpenAMIP
archive was also rejected without changing its checkpoint. No fresh production
extraction was run.

## Reproduce

Build the baseline and candidate binaries. Run the baseline command and saved
JSON publisher with the original source and IR, then run the candidate against
the same input. Point `BASELINE` and `CANDIDATE` to the corresponding
`aifix_message_context` binaries.

```bash
policy=()
# For the saved OpenBMIP input, use:
# policy=(--request-status-policy 0 'The worked command uses zero for the reply-status bits.')
"$BASELINE" --batch-rust "$source" "$ir" before --allow-model-supported "${policy[@]}"
"$BASELINE" --batch-json "$source" "$ir" before-json
"$CANDIDATE" --batch-json "$source" "$ir" master "${policy[@]}"
"$CANDIDATE" --generate-from-json master/manifest.json --output after
diff <(cd before && sha256sum ./*.rs) <(cd after && sha256sum ./*.rs)
```

The current workflow tests exercise default generation, offline replay,
analysis-only, graph-only and no-codegen. They also cover invalid collection
components, exact-case selection, duplicate names, deterministic retries, and
a Rust destination error after JSON publication. The end-to-end fixture copies
only the active master manifest and its JSON files to a separate directory
before running independent generation. It compares Rust and executable
verification against the same source-validated direct IR input.
