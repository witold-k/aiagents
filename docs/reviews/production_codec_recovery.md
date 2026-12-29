# Revision F production codec recovery

## Frozen inputs and first failing stages

The December 28 production artifacts match the reported 247 records and nine verified text codecs. The source is 165,101 bytes with SHA-256 `03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81`. The local snapshot and its 193-file SHA-256 inventory are in `target/production-codec-recovery.3VOurZki/`. The source, schema-36 checkpoint, grounding and region sidecars, diagnostic receipts, audit JSON, JSON master and generated package were copied and both trees were verified against the inventory. The older `replay-log.dK7Sxmr0/test.log` predates the December 28 run. A complete raw provider transcript and original executable are unconfirmed. The checkpoint records the inference profile `v2/04e362852360b276/c0d7f96e8fa09f61`. The generation report names `Devstral-Small-2-24B-Instruct-2512-UD-Q4_K_XL.gguf`.

The baseline release was rebuilt locked and offline at `82175a0`. Its Rust source matches merged revision `0f6fdbd680a834511fa61d0f86b0ee453cb995b1`. The executable hashes and input hashes are in the [results ledger](production_codec_recovery_results.json). The original package, saved-master regeneration, saved-audit-IR regeneration, and compatible offline checkpoint replay all contain the same generated crate bytes. The separately generated coverage documents and manifest metadata differ by entry point. The offline checkpoint rebuilt the original audit IR and master-manifest bytes and repeated publication identically with no provider requests.

| Input and mode | Verified scopes / identities | Records / parameters / complete directional contracts / indexed families | Replies replayed / new requests |
|---|---:|---:|---:|
| December 28 saved master, saved audit IR and offline checkpoint | 9 / 9 each | 247 / 52 / 11 / 2 each | 0 / 0 each |
| Archived field, exact reply replay | 13 / 12 | 263 / 46 / 12 / 4 | 682 / 0 |
| Archived native, exact reply replay | 13 / 12 | 256 / 50 / 13 / 4 | 693 / 0 |

All three histories have zero failed verification scopes. Only the December 28 history has the nine exact identities `A`, `E`, `F`, `G`, `K`, `P`, `S`, `a`, `c`. The historical field and native controls use the same source hash and their own original model replies. The original clean run reported 341 formalization calls, including 198 reviews and 143 interpretations, and 70 cache hits. It accounted for 501,721 prompt tokens, 27,514 output tokens and 598,716 ms at that stage. Focused completion stopped at `focused_strategies_at_fixed_point` with 98 resolved and 30 unresolved operative requirements. There were no pending focused entities or explicit resource exhaustion.

### M (`entity:77189`)

The operative row `[77181,77861)` identifies `txMuteState` as the mute command's state and places `muteTime` under the optional heading. The count cell specifies one minimum. The state literals are numeric `0` (unmuted) and `1` (muted). The time is a decimal in seconds since the GPS epoch. When the time is absent or past, execution is immediate. The separate example at byte 144526 uses `enable`, which the operative row does not list as a wire literal. The archived contracts require `txMuteState` and allow omission of `muteTime`. Receive tolerance allows an absent state on receipt, with outgoing construction still requiring the state.

The current state record `message_semantic:entity:77189:txMuteState` is optional and its domain is stored as textual literals. `message_semantic:entity:77189:muteTime` is optional and has a null unit. The original numeric meanings survive in the structural record `:txMuteState:source_enumeration_meanings` at `[77199,77740)` and `[77768,77851)`. The first observed semantic mismatch is sender presence in the partial proposal. The retained `:payload_issue` says the proposal fails to establish an exhaustive outgoing payload. `source_cardinality_audit:entity:77189` rejected a later repair. The spurious outward indication of a conflicting contract comes from the lowering check for required source names when no typed layout is available. The ownership report calls the contract unresolved and no source-cardinality conflict record exists. The historical null or wrong `muteTime` unit witness remains an independent failure.

### B (`entity:67679`) and P control (`entity:80403`)

The B row group `[67659,68727)` establishes two mandatory decimal positions in MHz ordered Rx then Tx. Additional `rx` and `tx` keys use `=` and numeric indices starting at 2. The original continuation cells `[68016,68614)` and `[68623,68717)` distinguish an open upper bound from the displayed examples. The earlier codec accepts a frame with `tx307` and rejects `rx1`, an enum in the decimal field, and a missing primary sender operand. A short receive is separately tolerated. The current contract enumerates `rx2`, `rx3`, `rx4`, `tx2`, `tx3`, `tx4` alongside the primary fields and stores cardinality 2–8. The first loss visible in saved records is the model's finite concrete contract. The later exact-family binding checks were admitted for both prefixes, but the joint draft was rejected or malformed and both single-family value paths ended in `invalid_json`. The saved completion markers do not identify which reply was malformed. Both admitted indexed families belong to P and carry its different `H`, `L`, `R`, `V` value domain. P's typed API and source evidence are the control for structure.

### Lowercase r (`entity:114705` and `entity:114913`)

The original primary row `[114703,114777)` begins at the exact lowercase selector `[114705,114706)`. It specifies an integer frequency in MHz and a second positional selector `R`, `T`, or `B` with receiver, transmitter and both meanings. The follow-on physical rows `[114777,114934)` extend the same description and field list. The second projection at byte 114913 comes from the quoted example in `[114894,114921)`. Its archival counterpart is absent as a declaration. The first identity has a scoped discriminator denial labelled `reserved` attached to the count/type evidence `[114755,114774)`. The selector review therefore has no positive authority to propagate. The example has no discriminator proposal. The historical independently qualified declaration uses both outgoing positions without conflating a supplied zero with absence, and accepts a short receive under the shared grammar. These observations identify the declarations for investigation independently from the case-sensitive spelling.

## Blocker inventory from the clean run

The completion report classifies 16 entries under payload contract and five under operative authority. The individual rows below track projected occurrences. The illustrative `r` example is one of the original five authority rows. The open `W` finding contains the reported source-domain conflict. M's unsettled outgoing presence and B's open index domain are different failures.

| Original blocker | Owner and original evidence or remaining requirement |
|---|---|
| Payload | `g` `106731` has an uncovered `statusCode` and positions 5–7. |
| Payload | `i` `110123` has two uncovered device-identification keys and an open-key extension. |
| Payload | `w` `120709` has an uncovered `leapNotify` domain and incomplete payload. |
| Payload | `y` `123964` has an incomplete payload and an open-key extension. |
| Payload | `B` `67679` has two unresolved indexed families and the finite example-derived count. |
| Payload | `C` `69003` has no exhaustive outgoing layout. |
| Payload | `H` `72362` has an uncovered `rof` slot and incomplete payload. |
| Payload | `I` `74373` has uncovered `modemSerialNo` and `modemSwRev` and an open-key extension. |
| Payload | `L` `76106` has partial fields without an exhaustive outgoing layout. |
| Payload | `M` `77189` has a reviewed partial payload with unresolved sender presence and missing unit. |
| Payload | `N` `77881` has uncovered `antennaTestMode` and an optional unnamed integer. |
| Payload | `R` `81733` has uncovered `offset1`, `regulatoryRegime` and `reportingInterval`. |
| Payload | `T` `84157` has an uncovered `txDevice` and omission default. |
| Payload | `V` `84904` has partial fields without an exhaustive outgoing layout. |
| Payload | `W` `86518` has four uncovered keys and conflicting original `leapNotify` domains. |
| Payload | `Y` `89212` has uncovered `restartReason` and an open-key extension. |
| Authority | `q` `111839` and `s` `115089` lack established operative authority. The `s` projection also has positions 4–6 open. |
| Authority | `r` `114705` has a reserved assessment citing the adjacent parameter cell. `r` `114913` is the quoted example. |
| Authority | `v` `119221` lacks operative authority and has an uncovered `end` key. |

## Recovery and public outputs

The continuation adds four bounded reviews. The exact primary and optional key lists can be adjudicated against two original columns after a broad presence review is exhausted. An explicitly stated epoch unit needs agreement between the named description and the operand's type placeholder. Malformed indexed-member citation replies get one bounded correction, with the original negative decision retained. A previously extracted name in a continued table can receive an independent authority review when its adverse receipt cites another cell of the original row and the source provides a bounded continuation and original caption. This retains the stable identifier at the original name location. A quoted example stays available as an illustrative occurrence.

| Production input and entry point | Verified codecs / identities | Typed records / parameters / contracts / indexed families | Real model requests |
|---|---:|---:|---:|
| Original reported production artifacts | 9 / 9 | 247 / 52 / 11 / 2 | Historical formalization 341 |
| Original saved JSON master to Rust | 9 / 9 | 247 / 52 / 11 / 2 | 0 |
| Original saved IR to new master and Rust | 9 / 9 | 248 / 52 / 11 / 2 | 0 |
| Original checkpoint to new IR, master and Rust | 9 / 9 | 248 / 52 / 11 / 2 | 0 |

The candidate publishes `message_semantic:entity:77189:source_named_unit:muteTime` as a structural `documented_field_unit` with original evidence `evidence:77199:77740` and `evidence:77768:77851`. The definition gives seconds since the GPS epoch and the separate field placeholder gives `float GPS seconds`. The typed parameter remains partial in the offline production replay. The lowercase example's scopes become inapplicable while its original projection remains inspectable. All 41 original projections and all nine verified identities are retained. The nine contract hashes, generated Rust sources and persistent tests agree with the baseline. The new JSON master changes the package identity and provenance references. The originally saved master still publishes its own original record set.

### Controlled continuations on copies of the production input

A local Rust fixture returned scripted decisions for the selected stages and abstained elsewhere. These controls replay neither the unavailable original Devstral transcript nor its inference behavior. Both arms of each paired control start from byte-identical copies of the frozen December 28 checkpoint. A later control can continue a recorded intermediate checkpoint. The preserved local requests, replies and results are in `target/production-codec-recovery.3VOurZki/authority-control/`.

| Controlled stage | Base behavior | Candidate behavior |
|---|---|---|
| M after a broad sender-presence denial | 116 scripted replies. The two typed keys stay optional and the unit stays unqualified. | 120 scripted replies. The two-column review recovers required `txMuteState`. An independent unit verdict adds `seconds since the GPS epoch` to the optional `muteTime` record. |
| B indexed member citations | 121 scripted replies. The whole layout remains finite, with concrete members and no open indexed family. | 136 scripted replies. Separate member and family citations recover `rx` and `tx` at indices 2 and above, both decimal in MHz. The whole layout remains open for review. |
| r authority after the adverse finding on the count cell | 69 scripted replies. The original authority question is skipped for an extracted occurrence. | 70 scripted replies. The added review covers the exact original row `114703..114777`, including its continuation and the earlier adverse cell. Lowercase approval adds the original operative-row receipt at `114705`. Uppercase and adverse answers admit no row. |

A continuation with scripted affirmative B assembly and cardinality reconciliation publishes a tenth verified codec. The review replaces the example-derived maximum of eight with an open upper bound and preserves the two mandatory decimal positions. Ten independent source consumer tests passed. They include B's large legitimate index, wrong index and wrong value type, optional gaps and sender omission checks.

A separate continuation of the approved `r` row publishes a tenth verified codec. It admits the integer MHz operand and positional `B`/`R`/`T` domain through the normal provider boundary and validated master. The case-sensitive module uses the stable identity-specific path because the quoted occurrence remains represented. The existing independent consumer was adapted only at the module path. Its three tests checked the complete frame, the three closed values and short receive without shifting operands or collapsing a supplied zero into absence.

The tracked neutral presence control reproduces the base behavior after the broad denial. The base issues no new source-column review and publishes zero codecs. The candidate confirms the same two original columns and generates a codec. Its standalone Rust oracle checks both state values, an invalid enumeration, the required sender field and short receive. The abstaining control keeps the codec blocked and retains the original denial. The numeric-unit control rejects incompatible scales, case or owner, an example-only operand and a further unit qualification.

The M control also qualifies integer semantics using the original numeric labels and their exact meanings. The candidate prompts for a separate judgment before converting the exact canonical literals to an integer enumeration. The recovery leaves fields with aliases, noncanonical numeric spellings or a stored default outside that correction. The controlled M continuation then independently reviews the complete payload and generates its codec. Its 10 independent consumers pass, including the original GPS-epoch unit check.

The combined control starts from the original production checkpoint and uses the same scoped decisions for all three targets. Its 147 scripted replies cover 669,097 serialized request bytes and use zero live inference. It publishes **12 distinct verified full text codecs** `A`, `B`, `E`, `F`, `G`, `K`, `M`, `P`, `S`, `a`, `c`, `r`. The original nine codecs retain their exact supported semantic records, contract fingerprints, module files and generated tests. The output has 251 semantic records, 50 typed parameters, 14 complete directional contracts and four indexed families. B's six concrete sample records give way to two open families. The operative lowercase `r` has one full codec and the quoted occurrence has no applicable scope. The relocated master independently regenerated all 12 scopes. Eleven independent source consumer tests and three lowercase `r` tests passed against that crate. The live production count remains nine on the frozen history.

## Regression and reproduction

| Qualification | Measured result |
|---|---|
| Exact field and native replays | 682 and 693 archived replies respectively, with zero inference calls and zero request mismatches. Per-message JSON and generated code, APIs and persistent tests match the baseline. Both preserve 13 verified scopes and four indexed families. In the repeated generation manifests, only the catalogue and formalization elapsed times differ. |
| Saved masters and compatible checkpoints | 38 accepted masters, two with the expected source-witness rejection, and 19 matched checkpoints. |
| Raw IR and historical consumers | 9 OpenAMIP scopes and 40 or 18 OpenBMIP scopes with the archived or default request-status policy. All 107 independent historical consumers passed. |
| Standalone and managed replay | 22 mode cases matched their expected outcomes. The schema-35 copy is the expected rejection. The compatible managed field replay preserved source files, checkpoint inputs and the sentinel. |
| Interrupted and resumed reply histories | Field repeat used 24 replies. Field and native each stopped at the expected request-495 disconnect and resumed on 226 and 236 recorded replies. Their partial and resumed scopes, package equality and exact request counts are saved locally. Native analysis-only matched 693 requests. |
| Prior source and reader controls | Both sources retain their 11 independent field/native consumers. Lowercase `r` has three passing tests on field, native and selected-only packages. The historical M unit witness still fails on its original seven-codec input and the separate seven-owner control passes. The original positional denial and seven changed or missing component/review controls preserve their dispositions. The changed-evidence limitation remains observable and the separate Measure condition retains its keyed equality. |
| Damaged checkpoints | Four schema-36 copies retain the exact archived rejection for a partial receipt set, a missing set with a saved fingerprint, a changed superseded review or an unrelated owner. The archived schema-35 copy is rejected for incompatibility. Two additional copies with a malformed fingerprint confirm the diagnostic order for schemas 35 and 36. All seven checks made zero provider requests. |
| Software and packages | Rustfmt, strict all-target/all-feature Clippy, locked offline release build and the Rust-only guard passed. Each of the debug, release and forced-color LCOV profiles passed 1,068 tests. LCOV covered 55,363 of 78,002 lines (70.98%), compared with 55,036 of 77,645 (70.88%) on the merged control. Both source-context checks passed with identical request sizes under plain and forced-color diagnostics. The original production and combined control packages pass Cargo formatting, all-targets checking, strict Clippy, debug/release tests and independent path-dependency consumers. |

**CLEAN REQUIRED: NO.** The following commands preserve the frozen input. The first publishes from the original checkpoint without a provider. The next restores the original saved audit IR and its new source-backed unit through the ordinary JSON publisher. The flags select diagnostic replay and a recorded comparison cache identity.

```bash
repo=$(git rev-parse --show-toplevel)
qa="$repo/target/production-codec-recovery.3VOurZki"
bin="$qa/ranges-bin"
source_file=("$qa"/original/*.md)
"$bin/aifix_qualify" checkpoint "$source_file" "$qa/reproduced-checkpoint" \
  --bin-dir "$bin" --cache-model Devstral-Small-2-24B-Instruct-2512-UD-Q4_K_XL.gguf
"$bin/aifix_message_context" --batch-json "$source_file" \
  "$qa/original/coverage-audit.json.semantic-ir.json" "$qa/reproduced-ir-master"
"$bin/aifix_message_context" --generate-from-json "$qa/reproduced-ir-master/manifest.json" \
  --output "$qa/reproduced-ir-generated"
```

For the controlled sequence, the Rust fixture is `authority-control/src/main.rs`. The controlled mode `combined-full` binds a loopback endpoint and records each original request and scripted answer. Start it with an empty answer directory and point a copied local config at the endpoint it prints to the `endpoint` file. Use a fresh copy of the original checkpoint tree for the `aifix` task invocation. The controlled run used `--catalogue-calls 32 --message-calls 395 --message-passes 8` and the normal production task with identity and offline replay disabled. The fixture uses the exact original evidence anchors for this qualification input. The `ranges-combined` directory retains the final release's validated IR, JSON master, generated crate, request sequence, relocated output and independent consumers. All 147 serialized request and reply receipts match the earlier `complete-verified` control. Keep the fixture and raw request data local because the evaluation uses the preserved document and saved reviews. The production implementation and neutral regression tests are tracked on the feature branch.

```bash
control="$qa/authority-control/ranges-combined"
"$bin/aifix_qualify" revf-oracle "$control"/*_messages-json-ir \
  "$control/generated" "$qa/reproduced-combined-oracle" --require M B
cargo test --offline --manifest-path "$control/r-oracle/Cargo.toml"
```

For the remaining production comparison, use two independent copies of the original source, schema-36 checkpoint and sidecars. Invoke each release with the original authorized Devstral provider and the original settings. Run `aifix -t extract_message_tables -a OpenAMIP-Standard-Version-1-17-Revision-F.md` in each copy. Preserve the environment, output and raw replies for both arms. The historical original records 341 formalization requests and the current private fixture arms use zero real inference. The measured matched production continuation still requires the original local provider configuration. The workspace has a Qwen regression model for archived and managed checks.

The first-loss trace moved the work from lowering to the source claims for presence and units, the indexed-member citation response and the continued-table authority decision. A final mixed-occurrence control exposed a panic when an alternative cited prose before the located example cell. The range check now requires both ends of each alternative's own witness to be inside that cell. A mixed occurrence remains a candidate for review.

The matched Devstral continuation remains open and the fixed revision has local qualification only. The merge recommendation is pending both hosted CI jobs on the fixed revision.

The baseline freeze is `4fbeebd`. The stage repairs are `5c74145`, `ce79622` and `7c8669b`. The independent presence and unit controls are `1216490` and `3aa251b`. The numeric review is `4836ed2`, the first qualification handoff is `d84c040`, and the final range guard is `d1f97da`. The final data and handoff are in `ec0260e`. All were committed locally on `feature/production-codec-recovery`.

Measured elapsed time from the snapshot freeze was 69 min 08 s. Implementation and initial qualification through the final runtime commit took 60 min 48 s. Final requalification and consolidation took 8 min 20 s. The planned 120 minutes was not reached. The in-scope paired run needs the original local Devstral configuration, and the conditional timestamp assignment remains deferred.
