# Adaptive semantic recovery on OpenAMIP revision F

## Inputs and assurance

The branch starts at origin/master `6e103200db0236dd6ccebd3e7853d7fe2a4d2b92`. Its Git tree `11e9a5788d9844c2b09b6971cab8005ba4c8e4ec` is identical to the tree at `3ed44211578a8744e6f720c4f9abe243e7497657`. The two commit objects differ.

The original 165,101-byte OpenAMIP 1.17 revision F Markdown was available in the historical document archive. Its SHA-256 is `03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81`. The exact f9b34b3 continuation checkpoint and master behind the reported F/S/c result were unavailable. That result remains a separate baseline with 208 semantic records, 44 parameter records, eight complete directional payloads, zero indexed families and two count conflicts.

We ran the base release on the unchanged document using a local Qwen3-4B-Instruct-2507 Q4_K_M model. The resulting completed schema-36 checkpoint has SHA-256 `c66d9f2c5638023d8af34e32a2b1957b2a4060e7762dca4356a96b0493842851`. Every matched online run started with an independent byte-for-byte copy of this checkpoint, its sidecars and the Markdown. The base-on-base control made 69 diagnostic HTTP requests, zero formalization calls, left the checkpoint bytes unchanged and produced zero artifacts. Both extraction cursors were already at 23. Fresh extractions are identified separately.

The loopback recorder retained real requests, raw replies and token usage. The model SHA-256 is `3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597`. The supported-record comparisons include structural witnesses, model-supported facts and reviewed facts. Only the last category counts toward the independent canonical review metric. The release executable was built from `7fa6fbdd023c5afcd2565a6b04248348472d8002` and had SHA-256 `b22b74a995c346cc08844d8725b71bf1e644afd29c81c653e3349764a9936f4c`. Subsequent commits add regression inputs, measurement tools and documentation. The release used one CUDA0 llama.cpp server and one inference slot. Each live assessment used the same weights and provider settings. A separate evidence prompt can reject a hypothesis from the interpreter. This remains model-supported evidence under the default assurance policy. None of the live inputs contained externally reviewed canonical facts. Executable verification establishes properties of the generated Rust. Additional independent revision-F checks exercise source-specific wire behavior and inspect original byte witnesses.

## Measured outcomes

The counts below come from the published generation manifests. Each named result in the final four rows was tested independently against the original revision-F source. The per-run receipt counts, token and time totals, candidate-inventory comparisons, validated fact deltas and strategy counts are in the [machine-readable measurements](adaptive_semantic_recovery_measurements.json).

| Run and input | Records | Parameters | Wire discriminators | Complete directional contracts | Verified codec identities | HTTP / formalization calls | Wall seconds |
|---|---:|---:|---:|---:|---|---:|---:|
| Base clean (6e10320) | 169 | 33 | 25 | 7 | none | 547 / 279 | 807 |
| Base on its saved checkpoint (6e10320) | 169 | 33 | 25 | 7 | none | 69 / 0 | 236 |
| Entry and field recovery, matched (c997d8a) | 182 | 37 | 25 | 7 | none | 99 / 30 | 230 |
| Shared framing, matched (c7dc7fa) | 198 | 36 | 27 | 6 | A, B, F, K, P, c | 124 / 55 | 240 |
| Intermediate G/y, matched (2dfdcc4) | 201 | 39 | 27 | 8 | A, B, F, G, K, P, c, y (y failed subsequent source audit) | 165 / 96 | 256 |
| Named fields and safe domains, matched (4a0b21f) | 210 | 41 | 28 | 8 | A, B, F, G, K, P, a, c | 170 / 101 | 258 |
| Same release, clean (4a0b21f) | 174 | 30 | 24 | 6 | A, B, F, G, K, P | 568 / 284 | 825 |
| Mixed S, matched (0ed3c68) | 214 | 42 | 28 | 9 | A, B, F, G, K, P, S, a, c | 178 / 109 | 267 |
| Row adjudication, matched (4ece3bb) | 216 | 42 | 28 | 9 | A, B, F, G, K, P, S, a, c | 179 / 109 | 264 |
| E role comparison, matched (e1e634f) | 221 | 43 | 29 | 10 | A, B, E, F, G, K, P, S, a, c | 181 / 110 | 265 |
| Same release, clean (e1e634f) | 189 | 33 | 26 | 8 | A, B, E, F, G, K, P, S | 606 / 309 | 840 |
| w authority and illustrative correction, matched (c4437ef) | 223 | 43 | 29 | 10 | A, B, E, F, G, K, P, S, a, c | 182 / 110 | 264 |
| Final on prior exhausted clean checkpoint (7fa6fbd) | 213 | 39 | 28 | 9 | A, B, E, F, G, K, P, S, c | 96 / 23 | 245 |
| Final clean (7fa6fbd) | 211 | 39 | 28 | 9 | A, B, E, F, G, K, P, S, c | 630 / 329 | 856 |
| Final on fixed base checkpoint (7fa6fbd) | 223 | 43 | 29 | 10 | A, B, E, F, G, K, P, S, a, c | 182 / 110 | 261 |
| Final on its own matched output (7fa6fbd) | 223 | 43 | 29 | 10 | A, B, E, F, G, K, P, S, a, c | 69 / 0 | 215 |

The interrupted intermediate continuation at `22a5a7a` wrote its checkpoint and then failed local wire reconstruction. Its 78 requests and exit status are retained in the measurements. The `4ece3bb` online continuation of those exact failed bytes subsequently succeeded. An offline run on the final release reproduces the corrected result without changing the saved inputs.

| Matched property | Base continuation | Final continuation |
|---|---:|---:|
| Projected identities | 33 | 33 |
| Classified operative identities | 27 | 30 |
| Canonical wire identities | 0 | 28 |
| Classified illustrative occurrences | 0 | 1 |
| Source conflicts on admitted envelopes | 0 | 0 |
| Indexed families | 4 | 4 |
| Conditional contracts | 0 | 0 |
| Attributed time parameters | 4 | 4 |
| Contradicted or unresolved source-unit assignments | 0 | 0 |
| Externally reviewed canonical facts | 0 | 0 |
| Unresolved findings | 46 | 46 |
| Derived period relationships | 0 | 2 |
| Derived immediate responses | 1 | 1 |
| Derived configuration dependencies | 1 | 1 |
| Generation-ready scopes | 0 | 10 |
| Generated artifacts | 0 | 10 |
| Failed verifier scopes | 0 | 0 |

On retained identities, 33 source-property obligations were open in the base and 29 in the final release. Source review added 59 supported record IDs, revised 6 findings and withdrew 5 prior record IDs. These totals include framing, bindings and corrections to classifications. The independent revision-F oracle checked 25 actual parameter records and 40 wire assertions on the matched run. The four epoch-time references were checked separately against original bytes.

The matched audit records 3 composed payloads, 1 reconciled positional/named duplicate, 3 bound field values and 28 propagated text selectors. Its indexed-family-fragment and required-presence repair totals were 0 and 0. The four B/P families already existed in the matched control. The lexical omission default in T is published while the typed device field and its default remain open.

The matched workflow stopped at `focused_strategies_at_fixed_point`. The ledger contains 99 resolved requirements, 20 unresolved requirements and one missing requirement across the operative inventory. Twenty-one identities still have an open requirement. Explicit resource exhaustion was false. A successful field or codec recovers only the obligations its evidence supports.

Equal extraction counts concealed substantial inventory differences. The base clean run and the clean run at `e1e634f` each retained 479 candidates. They shared 234 distinct original offset/quote pairs out of 269 in the base and 261 in the candidate. Only 108 distinct statement/offset/quote triples matched, out of 323 and 303 respectively. Checkpoint-matched comparisons avoid that confounder.

The clean release admitted 9 executable-verified identities. Continuing the final matched checkpoint made 0 formalization calls and 69 total requests on the recorded endpoint. Its checkpoint bytes remained identical. The per-run offline replay checked unchanged input bytes and byte-identical repeat publication without contacting the provider.

Of 69 HTTP requests on repeat, 69 matched an entire request from the preceding matched run, including provider settings. Within the repeat, 17 bodies repeated. Instruction prefixes in the measurements identify the callers. The table-role and valid-pair diagnostics deliberately collect multiple votes. They run under the measured diagnostic environment and are distinct from semantic completion calls.

## Why the controlled results diverged

| Observation on the document | Consequence and change |
|---|---|
| The base identified 25 typed discriminators and four indexed families, yet published zero Rust artifacts. Its shared separator review selected a repetition wrapper around a damaged literal production. | Resolve the referenced atom, preserve every intact alternative, locate the exact possible quote insertion, review the separator alphabet and independently review the entire framing contract. On the same checkpoint this enabled six verified codecs. |
| A normalized response could contain valid assertions beside an entry with invalid fields and a valid segment locator. In the baseline clean run all 52 staged rejections were malformed entries. | After the failed schema step, ask for exact clauses from only the referenced original segments. Restage only literal matches. Preserve the rejected entry and all previously accepted siblings. An intermediate clean run staged 12 literal assertions in three affected windows and recorded 27 malformed entries. Independent fresh runs can produce different inventories. |
| The selector authority reviewer called E's original catalogue cell an example. Another review returned a description as part of the name. Previously accepted working-IR fields could survive this decision until checkpoint reconstruction. | Retain adverse receipts. Require a reviewed peer, exact same-column binding, source caption and applicable grammar. Where the proposed name includes description words, review the roles of the physical rows without asking for names again. Withdraw stale automatic fields and dependent wire bindings before counting progress. |
| A complete table-classification pass had no route back after a negative whole-table judgment. On one fresh run that single decision removed a, c, g and i from the projected inventory. A later converted continuation combined two header cells and returned the description of r as its name. | Use the actual repeated printed caption, a reviewed peer with an allocated row and a unique header correspondence. Independently review a physical row, anchor its case-sensitive token and confirm it against its neighbors. This also runs on compatible completed checkpoints and caches each distinct request. |
| M's proposed correction used a literal key in place of an internal record ID. A later reviewer described an alternative-key group where the source wire column prints a choice between values before an optional section. | Preserve the two field records and their domains. Independently test the aligned primary/optional sections. When the adverse finding is specifically an alternative group, check hypothetical outgoing field combinations against the two original columns. An unresolved choice continues to block generation. Explicit source-defined named choice groups retain their members and witnesses in the master. |
| On G the provider interpreted the same field as both a positional fragment and a named parameter. On S it interpreted the literal name as a singleton enumeration. On T it returned an empty separator and a string default without establishing the field domain. | Separate exact key binding, field type and independent domain review. Reconcile a duplicate only against its owned slot. Preserve G's optional constant and S's arbitrary text value. Publish T's lexical omission default independently of its uncertain value type. Counted positional repair uses both the count column and the original ordered type column. |
| Broad indexed drafts sometimes included invalid or incomplete primary fields, bindings or domains. Conversely, the matched base already had the four B/P families. | Independently review a family's binding and index range separately from its typed value. Compose only when primary fields, indexed domains, optionality and coverage agree. The historical and live B/P results check open indices and enumerations. The matched checkpoint provides no measured increase in its family count. |
| The intermediate executable verifier passed y. Its admitted enum included the unsourced spelling `getConfigA`, its field name included a converted type label, and the original definition explicitly permits vendor-defined keys. | Check the literal field against a separately owned definition, constrain repairs to cited enum members and report an unsupported open keyed namespace. Regenerating from that earlier saved master now withholds y. The earlier eight-artifact result included this error. |
| A saved wire review referenced an operative definition later withdrawn by independent authority review. The previous binary could finish inference, write the checkpoint and then fail before publication. | Replay propagates the withdrawn prerequisite through its dependents and preserves unrelated bindings. The previously failing checkpoint is input `48c4ab73cc5929928cd48a6d78d4005173430ea9bd7f7195b161905a440f1396`. The checks include both read-only offline replay and normal online continuation. |
| The live w declaration received an affirmative, caption-backed authority verdict. Its next payload proposal contained ten fields. The eight-field limit disabled the upstream operative decision as well as payload review. | Bound field review separately and retain the authority receipt. The payload issue records the proposed width and review limit. An oversized draft contributes no unverified fields. |
| A source example introduced “location report” in the comment on a worked W frame. An unnumbered scenario caption at the same Markdown level interrupted sections 2.8.1 and 2.8.2, and the checkpoint retained a positive interpretation. | A caption bracketed by consecutive numbered children of the same example section stays illustrative. When all occurrences are illustrative, replay keeps the subject, diagnoses the old automatic finding, and withdraws its dependents. The original checkpoint still contains the complete earlier receipt. |
| Fresh extraction admitted the names a and c during targeted retrieval, then the separate row confirmation returned “other” for each. The same confirmation accepted i. This happened before projection, where selector recovery could not reach those names. | Compare the disputed row with an independently accepted row and an explicitly reserved row, in physical order under the same caption and shared grammar. All three roles must match. A successful comparison admits an ordinary declaration for further authority and wire review. |
| A second M reviewer accepted the combination containing only the optional execution time. Its judgment about a choice of keys can be checked against the exact printed assignment and the separately enumerated values in the description. | Recognize the complete labelled right-hand alternatives only when they agree with the admitted enumeration. Review the remaining presence question separately with the general transmitting/omission clauses. A remaining disagreement blocks the sender. |

## Engineering and assurance decisions

The first cycle separated proposal repair, field-domain review, structural selector recovery and property-specific cache identity (`debe826`, `98f7951`, `556c70e`, `9fb9f74`, `c997d8a`). The first matched run still produced no codecs. Recovering a uniquely located damaged shared grammar literal at `c7dc7fa` changed that outcome. Several downstream payload repairs had no effect on generation until this dependency was established.

The next cycles reconciled G's duplicate field, addressed S's positional and named domains, blocked y's spurious closed contract, and preserved earlier evidence when an authority decision changed (`2dfdcc4`, `459c9df`, `5aadb67`, `fed9482`). T's omission spelling became publishable independently of its domain at `0b52c7a`. M's work included partial-layout presence repair, a checked alternative-key grouping and three independent ways of resolving a disputed presence rule (`4a0b21f`, `10d283e`, `9c85b09`, `25686d7`). The Qwen reviewer continued to accept a timing-only frame in the counterexample assessment. The scoped operand review rejected the correction. A controlled source-defined required-key case still generates the correct sender and tolerant receiver.

The release added continued-table recovery, E's independent row-role assessment, retention of w's authority, correction of the example-only receipt, and corroboration before catalogue projection (`4ece3bb`, `e1e634f`, `469f279`, `c4437ef`, `7fa6fbd`). The admitted w authority also made the W/w periodic relationship eligible. A/s, W/w, g/G and P/B follow from explicit clauses and admitted endpoints. On the previously exhausted clean checkpoint, actual replies 3317–3319 recovered c and g. The a comparison classified its peer as “other” and was correctly withheld.

## Corpus and reproducibility

Original source witnesses and selected provider bodies are under [the workflow fixtures](../../tests/workflows/fixtures). All offsets below are byte offsets in the original document. The staging witness comes from the numbered extraction window. Checkpoint record fixtures serialize actual entries from the saved checkpoint. The [portable corpus](../../tests/qualification/fixtures/openamip-revision-f.tar.xz) contains all 86 original files needed for the three representative checkpoints and the two saved master collections. The archive SHA-256 is `9ea3e76454184015777b0a7daf5b3e8a8bdb7f6e8395d141a778445e5bab3c36`. It includes the unchanged complete source with its original legal notices. Each case can be copied into an independent directory for continuation.

| Area | Witness |
|---|---|
| Shared framing | Two original excerpts starting at 64164 and 65920, plus the failed partial property receipt |
| Selectors and catalogues | E row at 69905, original positive wire and adverse role replies 826/827, comparison reply 2113, continued tables at 111691 and whole-table, row-name and prefix replies 116/2068/2349, and the adverse a-row confirmation 2614. The complete sender table at 91377–111670 and replies 3317–3319 reproduce the post-rejection comparison |
| Payloads | G rows at 70764, M row at 77181 and replies 341/1962/2423, S rows at 83544 and reply 957, T rows at 84137 and reply 386 |
| Earlier indexed and authority reviews | B at 67659, P at 80383, q excerpt starting at 111672, preserved bodies from the earlier full-document Qwen log |
| Authority and examples | w row at 120689 and separate replies 2094/2095, the example section at 142400, and the actual positive location-report receipt |
| Negative control | y row at 123944 and reply 987 containing the invented enum member |

To reproduce the matched input from a clean checkout, unpack the corpus in a new directory and verify its contents. Set `QA` to an absolute path for local qualification outputs. The `base` directory holds the matched control, `exhausted` the prior clean run with eight codecs, and `withdrawn` the intermediate checkpoint that previously failed reconstruction. The original base master is under `base/master`. The adverse master that previously generated y is under `intermediate-y/master`.

```sh
mkdir -p "$QA/corpus"
tar -xJf tests/qualification/fixtures/openamip-revision-f.tar.xz -C "$QA/corpus"
(cd "$QA/corpus" && sha256sum --quiet -c SHA256SUMS)
```

The full local experiment is under `target/adaptive-qualification/`. The `live` directory contains the base clean workspace, model configuration and the recorder's numbered request/reply bodies. Each online experiment has a `run.json`, `workflow.log`, document workspace, complete checkpoint, audit IR, self-contained JSON master and generation manifest. Publication and offline replays use distinct output directories. No production input was edited to obtain a result.

Run the portable report on a generation manifest. Include the recording range from the run metadata to measure the whole workflow, including diagnostics. Add `--previous-request-range FIRST LAST` with an earlier range in the same recording to count identical complete HTTP request bodies. The full report groups receipt outcomes by strategy and compares open properties for identities present in both runs. A withdrawn or newly discovered identity is listed separately.

```sh
cargo run --locked --bin aifix_qualify -- metrics "$RUN/document/generated/manifest.json" \
  --checkpoint "$RUN/document/"*.v10.checkpoint.json \
  --against "$CONTROL/document/generated/manifest.json" \
  --against-checkpoint "$CONTROL/document/"*.v10.checkpoint.json \
  --masters "$RUN/document/"*messages-json-ir "$CONTROL/document/"*messages-json-ir \
  --recording "$QA/live/responses" --request-range "$FIRST" "$LAST"
cargo run --locked --bin aifix_qualify -- revf-oracle "$RUN/document/"*messages-json-ir \
  "$RUN/document/generated" "$QA/revf-oracle" --require A a B F G K P S c
```

## Replay and executable qualification

This command exercises three paths on the supplied compatible checkpoint with a local, unreachable inference endpoint. It checks every nested master file after publication from saved Semantic IR, compares generated Rust with generation directly from the saved master, repeats the checkpoint run into the existing directories, and hashes input and output collections. The output directory must be new.

```sh
cargo run --locked --bin aifix_qualify -- checkpoint "$DOC_WORK/OpenAMIP-Standard-Version-1-17-Revision-F.md" \
  "$RESULTS/replay" --bin-dir "$REPO/target/release" \
  --cache-model Qwen3-4B-Instruct-2507-Q4_K_M-aiagents14
```

With a schema-35 archive, pass `--expect-incompatible` and a different new output directory to check refusal and input immutability. For the two saved-input paths independently, the normal commands are:

```sh
"$REPO/target/release/aifix_message_context" --batch-json "$SOURCE" "$SAVED_IR" "$RESULTS/republished"
"$REPO/target/release/aifix_message_context" --generate-from-json "$SAVED_MASTER/manifest.json" --output "$RESULTS/generated"
```

The OpenBMIP historical IR publication additionally uses `--request-status-policy 0 "The worked command uses zero for the reply-status bits."`, as in the original qualification. Both saved OpenAMIP routes produced nine artifacts and eight verified identities. Both OpenBMIP routes produced 40 artifacts, 40 verified scopes, 16 verified identities, three request/response pairs and both verified transport scopes. Generated Rust, including the module index, was byte-identical to the base release on both inputs. Nineteen archived executable suites exercise 107 checks. The archive runner and input directories are given in the [historical reproduction procedure](message_publication_regression_recovery.md#reproduction). The revision-F source oracle separately checks current codec behavior, typed fields, units, defaults, binding and the actual evidence bytes. Its assertions are external to normal production generation.

Formatting, strict Clippy, the release build and all 899 tests in both debug and release passed. The test count increased by 31 from the reported repository baseline of 868. The checked commands were `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked --all-targets`, `cargo test --locked --release --all-targets` and `TERM=dumb just build-release`.

The repository tests additionally exercise alternate named presence, independent composition rejection, mixed named/positional S, conditional required/forbidden values, encoder-only generation, verifier failure, analysis-only mode and replay with unavailable inference. Selected reproducible cases include `actual_catalogue_comparisons_recover_two_rows_and_withhold_the_disputed_control`, `rejected_internal_ids_on_partial_fields_do_not_bypass_the_whole_layout_review`, `an_explicit_choice_group_is_published_and_a_flat_all_optional_codec_is_withheld` and `an_epoch_without_an_explicit_scale_does_not_inherit_the_excursion_units`. Run each using `cargo test --locked <case>`.

## Remaining requirements and merge recommendation

M still needs agreement on outgoing presence. The original wire column, an independently supported two-value state domain and a separately documented execution time are available. The retained proposed fields permit zero values, whereas the source specifies a minimum of one. A global tolerance for omitted keys is insufficient to establish the sender's obligation. The master preserves the field facts and audit diagnostics. T still needs an independently supported domain for the optional device. Its primary frequency and bandwidth and the omission spelling `1` have their own evidence. The open vendor namespace on y also exceeds the current closed-key codec representation.

The source describes c's four event times as “UTC or GPS epochal”. Their parameter records preserve this wording and source evidence, with no explicit unit, chosen epoch origin or scale conversion. The reporting rate retains its Hertz unit and default zero. The unit-conflict counter can be zero while all four epoch parameters still lack an explicit wire unit. These observations can be checked with the independent revision-F oracle.

The q, s, v, w and y rows can obtain outgoing authority on the matched input even though their payloads remain incomplete. The r continuation still elicits an adverse prefix review. No conditional contract or externally reviewed canonical fact was measured on the matched input. These remain open targets. Recovery of a field, authority or relationship can be measured even while its message has no codec.

Recommend merging after the exact previously reported production checkpoint has been continued locally with F/S/c, the M construction gate, epoch witnesses and offline parity verified. The matched source experiments and historical executables support the changes. The unavailable exact checkpoint and fresh-run variability limit the inference about the specific deployed inventory. Review the sender/receiver interpretation of M separately before considering it generated.

## Next local run

Use an **online continuation** of the original reported production checkpoint first. Copy the completed compatible schema-36 primary checkpoint, its grounding and region sidecars, and the byte-identical source into a separate document directory. Keep their original names. Preserve the previous master, manifest and checkpoint for comparison. A schema-35 checkpoint requires clean extraction in a separate workspace. Offline operation can reproduce accepted evidence and deterministic publication, but cannot adjudicate a previously rejected interpretation.

The command below uses the normal production task. Set `REPO` to the checked-out branch and `DOC_WORK` to the isolated directory containing the copied inputs. Use the same configured provider, original cache model identifier and model token limit as the checkpoint-generating run. For reproduction of this report the cache identifier is shown below. The lab used `$REPO/target/adaptive-qualification/live/config` as `XDG_CONFIG_HOME` and the CIDE 0.13 native wrapper. An installed CIDE wrapper may be used at `/opt/cide/native/wrapper/bin`.

```sh
cd "$REPO"
TERM=dumb just build-release
cd "$DOC_WORK"
export PATH="/opt/cide/native/wrapper/bin:$PATH"
export AIFIX_IDENTITY_REPLAY=0 AIFIX_OFFLINE_REPLAY=0 AIFIX_ANALYSIS_ONLY=0
export AIFIX_LLM_TABLE_ROLES=1 AIFIX_LLM_STRUCTURE=1
export AIFIX_SEMANTIC_VERIFY=1 AIFIX_ASSERTION_VERIFY=1 AIFIX_RELATION_EXTRACT=1
export AIFIX_EXPORT_PARAMETER_INVENTORY=0 AIFIX_STRUCTURE_LLM_REPLAY=0
export AIFIX_ASSERTION_CACHE_MODEL=Qwen3-4B-Instruct-2507-Q4_K_M-aiagents14
export AIFIX_COVERAGE_AUDIT_JSON="$PWD/adaptive.audit.json"
"$REPO/target/release/aifix" -r default -t extract_message_tables \
  -a OpenAMIP-Standard-Version-1-17-Revision-F.md --document-wide generated
```

The qualification workspace uses `XDG_CONFIG_HOME=$REPO/target/adaptive-qualification/live/config` and `PATH=$REPO/../cide/tmp/cide-release/v0.13/x86_64-unknown-linux-gnu/wrapper/bin:$PATH`. Its recording endpoint forwards loopback port 18415 to the server on 18414. For a local continuation use the original configured provider endpoint directly. The recorder is optional. The model-backed diagnostic target `just rreplay` sets identity replay and does not run online completion. The direct production command above continues a completed extraction.

The measured server settings were `--device CUDA0 --n-gpu-layers 99 --ctx-size 28160 --threads 12 --threads-batch 12 --parallel 1 --batch-size 1024 --ubatch-size 256 --timeout 600`. No workflow budget was raised. Defaults permit 1024 formalization calls, 64 catalogue calls, a 900-second inference budget, three initial passes and up to 32 additional dependency-driven local passes. The diagnostic flags above reproduce the measured setup. An unused endpoint for offline qualification verifies that no inference occurs. To test offline continuation, copy the saved inputs again and run the same command with `AIFIX_IDENTITY_REPLAY=1 AIFIX_OFFLINE_REPLAY=1`. To test clean extraction, use a fresh directory containing only the original document.

For the previously reported checkpoint, look for zero repeated extraction windows, preservation of F/S/c, four attributed epoch-time facts, zero invented angular units, the reporting-rate default zero and its Hertz unit, and the G/g and B/P relationships. Require source-backed outgoing state and a separately verified receive policy before counting M. Compare open obligations, candidate inventories, rejected repairs and verification failures alongside generated identities. The exact artifact count on that unavailable checkpoint is unmeasured. As a calibration on the portable corpus, expect the matched release to clear A/a/E/K, G and S, preserve B/P and their four indexed families, and produce no failed verification scopes. Separate fresh runs on this source have withheld a.
