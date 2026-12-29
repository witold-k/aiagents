# Native Devstral recovery qualification, December 29

**Matched native qualification is blocked.** The original endpoint at `127.0.0.1:18089` refused the connection. No active llama-server or matching GGUF was found in the authorized workspace. The prescribed wrapper path was absent. The workspace CIDE release does contain a working llama-server, build 11632, commit `62df1815b`. Neither its build nor a model label in a checkpoint identifies the server and weights used by the clean runs. Both live property trials, their receipt replays and all four ordinary Devstral continuations remain unmeasured. There was no new extraction or model inference.

The inputs, pinned runtime hashes, per-case answers, changed record IDs and source byte spans are in the [qualification ledger](native_production_codec_recovery_results.json). The previous [paired review](paired_production_codec_recovery.md) documents the original source occurrences, review decisions and clean-run costs. Production binaries were pinned to control `25d958d` and candidate `b3d31f4`. Commits `0948763`, `fc3de11` and `a78a43f` change qualification and its tests. The default extraction, provider, publication and generated API are unchanged.

## Production outcomes

All measured scopes in this table are full text-frame codecs. Failed, incomplete and unavailable verification scopes were zero in the measured original, frozen and scripted arms. Open requirements still block other owners. Each comparison starts from a separate history.

| History | Original and offline identities | Scripted control → candidate | Matched native control / candidate |
|---|---|---|---|
| D9 | A E F G K P S a c (9) | 11 → 12, gaining B | unmeasured / unmeasured |
| D8 | A E F K M S a c (8) | 9 → 12, gaining B, G and P | unmeasured / unmeasured |

The original intersection is A E F K S a c (7) and the union adds G, M and P (10). The scripted candidates each verify A B E F G K M P S a c r. Their intersection and union both contain those 12 identities. Neither history lost an original identity. The strict offline runner reproduced the original identity sets from the saved master, saved IR and schema-36 checkpoint on both runtimes, including repeat publication. All four runs used zero provider requests. In D9, the original and saved-master counts are 247 semantic records. Both saved-IR and checkpoint republication yield 248 through a structural M time-unit witness. Only README and generation metadata change in the crate. D8 has 250 records across the four boundaries.

| History | Scripted records / parameters / complete directional contracts | Open indexed families | Source-accounted net change |
|---|---|---|---|
| D9 | 256 / 54 / 13 → 251 / 50 / 14 | 2 → 4 | B −5 records, −4 parameters |
| D8 | 257 / 57 / 10 → 262 / 58 / 13 | 0 → 4 | B −5/−4, G +1/+1, M 0/0, P +9/+4 |

* **B** keeps both mandatory MHz positions. The operative row and continuation at bytes 67659–68727 support two optional open families starting at 2. Six illustrative keys are replaced by two family records. The unresolved payload issue disappears, and the cardinality and directional contract change in place. D8's two malformed member citations belong to B. The independent consumer exercises a gap, index 307, invalid values and primary positions on send and receive.
* **G** already had its D8 declaration and selector. The broad field review failed before the scoped constant check. The supplied-value witness at 71995–72341 supports optional `cacheStartBeam=1`. Its omission supplies no numeric default. D8 adds the field, cardinality and contract and drops two issue records. **M** keeps the two D8 record IDs for its time operand and comparison while binding both to GPS seconds. The omission branch remains. D9's optional text state required a separate sender-presence and numeric-domain correction in the scripted control. Short receive has separate evidence.
* **P** first lacked D8 operative authority at the continued declaration, bytes 80383–81014. Its ten additions include the declaration, two primary positions, two indexed families, a relationship to B and an unresolved behavior finding. The authority issue is removed. The resulting nine-record increase includes unresolved work. D9 P retains its existing interface. The independent checks reject switched numeric/polarization values.
* **r** has one operative lowercase occurrence, with a separate illustrative D9 occurrence. The scripted control already restores the sender's two-field prefix. Three independent tests per resumed package check case, short receive and supplied zero. Uppercase **I** retains its D8 minimum-two versus all-optional conflict. No new ordinary evidence resolved it.
* **Comments** differ on the earliest available retained shared-syntax decision. The two histories share the attempt fingerprint and binding but have different review diagnostics and different retained body policies. The grammar at lines 165–167 of the frozen Markdown has a one-character base case. Both original generated parsers and all four frozen runtime/history packages accepted printable text and a printable space, and rejected a control byte, DEL and a non-ASCII byte. Only D9 accepted a bare `#`. The D9 parser reproduces its saved policy. Its mismatch with the formal grammar is observable. The original acquisition exchange necessary to attribute the mismatch to a model response, review or cache lookup is unavailable.

## Fixed property comparison

The two sets repeat the same 20 questions. All 20 serialized requests match between histories. Each offline replay reproduced all prior boolean grades. Changing the requested model on the first case rejected the archived request in both histories. The table shows both Qwen histories. Devstral has no observation for any row. A literal-control miss includes cases for which it returned no answer.

| Case | Qwen reply | Qwen grading | Literal correct |
|---|---|---|---|
| g-fixed-value | 1 | Correct value, illustrative occurrence | yes |
| g-omission | string `"null"` | Answer and null citation inconsistent | no |
| g-time-unit | sec | Missing GPS time scale | yes |
| p-authority | example | Wrong role for the operative outgoing declaration | no |
| p-primary-count | 2 | Grounded | yes |
| p-index-extensibility | open | Grounded | no |
| p-wrong-owner | null | Correct abstention | no |
| p-domain | H, L, R, V | Right set, wrong frozen answer form, quote fails uniqueness/exactness | no |
| m-sender-state | optional | Applies optionality to the wrong field | no |
| m-receiver-short | tolerate | Correct answer, no exact unique witness | no |
| m-time-unit | GPS seconds | Correct answer, no exact unique witness | yes |
| m-state-values | 0,1 | Grounded | no |
| b-index-base | 2 | Grounded | no |
| b-index-unit | MHz | Grounded | yes |
| r-definition | 2 | Selects the illustrative occurrence | no |
| r-sender-prefix | null | Missed required prefix | yes |
| w-presence-condition | conditional | Grounded | no |
| w-zero-versus-omitted | 0 | Correct answer, wrong passage | yes |
| w-omission-consequence-only | string `"null"` | Unsupported positive on a consequence-only question | no |
| comment-grammar | 0 | Exact decisive grammar cited, minimum misread | no |

Each Qwen replay has 11/20 correct, including six grounded positives, four correct answers lacking a decisive witness and one correct abstention. Seven wrong answers plus the four unwitnessed correct positives give 11 unsupported positives. One missed answer and one inconsistent reply complete the denominator. The G omission reply is valid JSON. Invalid JSON, schema errors, incomplete completions and truncations each occurred zero times. The scorer tests cover these distinct failure classes, including overlaps in a repeated quote.

The literal control scores 7/20. Grounded positives and literal successes share two cases, with four grounded-only and five literal-only, for 11 in the union. The four grounded-only cases span P, M, B and w. There is no ordinary publication attributable to this diagnostic. The decoder gate requires at least five additional distinct grounded properties and independently attributable ordinary publication with preserved interfaces and zero unsupported promotions. Retain the current provider and individual production proposals.

Each original Qwen arm used 6,938 prompt tokens, 734 completion tokens, zero cached prompt tokens and 38,843 serialized request bytes. All 40 raw responses report server fingerprint `b13178-42db93ea2`. The original CPU server log shows five threads, one slot and context 8192. The pinned Q4_K_M weights contain a 4,051-byte chat template with SHA-256 `c979e0e71a3e21b8f208e6ab120d5cb29327885f29d2a8b18fda67a723798e18`. An effective template override and original executable digest remain unknown. Prompt cache was disabled, temperature was zero, seed was 1 and the output limit was 256. No provider cost was recorded.

## Interruption after acceptance

The local scripted provider disconnected on request 138 in both candidate arms after delivering 137 replies. B's rx repair had been admitted in each checkpoint, while tx had no decision. D8 also retained P's continued authority. Both first invocations exited 1. Each resumed invocation used 32 scripted replies and exited 0. Final IR, the active JSON master manifest and every file in its referenced snapshot and generated crate match the uninterrupted candidate byte for byte. The interrupted directories retain an additional intermediate snapshot and crate. Top-level generation metadata records the extra attempt and invocation-specific counters.

The resumed candidates each stopped at the eight-pass budget. D9 retained 20 pending focused entities, 22 open operative requirements across 17 owners. D8 retained 24 pending focused entities, 24 open requirements across 18 owners. The ledger records stage calls and stop diagnostics. The earlier completed-denial and wrong-owner controls remain in the paired review. Native traffic, new supported properties, false admissions and attributable live codec gains are unmeasured.

## Reproduction and restart

Private evidence for this run is in `../production-codec-recovery.U5TqtcR4/qualification/native.r98KZdaJ`. The exact offline commands below run from the repository root in independent output directories.

```bash
set -euo pipefail
a=$(realpath ../production-codec-recovery.U5TqtcR4)
q="$a/qualification"
w=$(mktemp -d "$q/recheck.XXXXXXXX")
src=OpenAMIP-Standard-Version-1-17-Revision-F.md
cases="$PWD/tests/qualification/fixtures/paired-production-properties.json"
cargo build --locked --offline --release --bins
tool="$PWD/target/release/aifix_qualify"
for h in D9 D8; do
  (cd "$a/$h" && sha256sum --quiet -c "$a/$h.sha256")
  for arm in base candidate; do
    "$tool" production-history "$a/$h" "$w/$arm-$h" --bin-dir "$q/$arm-bin"
    QUALIFICATION_HISTORY="$h" "$tool" consumer \
      tests/qualification/fixtures/paired-production-consumer "$w/comments-$arm-$h" 1 \
      "protocol=$w/$arm-$h/offline/document/generated"
  done
  "$tool" paired-properties "$a/$h/$src" "$cases" "$w/qwen-$h" \
    --replay "$q/qwen-$h" Qwen3-4B-Instruct-2507-Q4_K_M.gguf 1 256
done
```

**CLEAN REQUIRED: NO.** To resume, supply the original loopback endpoint or local launcher and pinned model location. Record the model digest, original executable, template, inference settings and cache profile before classifying a run as matched. The diagnostic uses the exact fixture and separate per-history server state. With the verified server for the selected history ready, run the following for that history. Keep replies and the server configuration local.

```bash
"$tool" paired-properties "$a/$h/$src" "$cases" "$w/devstral-$h" \
  --port "${DEVSTRAL_PORT:?}" "${DEVSTRAL_MODEL:?}" 1 256
"$tool" paired-properties "$a/$h/$src" "$cases" "$w/devstral-replay-$h" \
  --replay "$w/devstral-$h" "$DEVSTRAL_MODEL" 1 256
for file in "$w/devstral-$h"/*.request.json; do
  cmp <(jq -S 'del(.body.model)' "$file") \
      <(jq -S 'del(.body.model)' "$w/qwen-$h/$(basename "$file")")
done
```

Four independently staged, byte-checked input copies for ordinary continuation are under `native.r98KZdaJ/staged-{base,candidate}-{D8,D9}`. Each contains the source, checkpoint, all checkpoint sidecars and archived audit sidecars. Restore the original production provider and per-arm writable state before invoking the next command. Use the actual original resource settings and adaptive message passes. Confirm the selected configuration points to the verified loopback server and that writable outputs and caches resolve inside the selected arm. Start each arm from its untouched input copy.

```bash
(
  cd "$q/native.r98KZdaJ/staged-$arm-$h"
  AIFIX_OFFLINE_REPLAY=0 AIFIX_IDENTITY_REPLAY=0 AIFIX_ANALYSIS_ONLY=0 \
    "$q/$arm-bin/aifix" -c "${DEVSTRAL_PRODUCTION_CONFIG:?}" \
    -t extract_message_tables -a "$src"
)
```

The staging, offline regeneration, replay and consumer commands ran locally. Live commands await the provider. Keep the four continuation receipts independent and record the first changed request, new source windows, actual provider traffic and publication changes. Conditional w production work and the older lost-contract incident retain their separate prerequisites.

## Historical regression and local validation

| Independent check | Result in this run |
|---|---|
| Ordered field / native history replay | 682 / 693 exact requests, zero mismatches, zero live calls |
| Field / native semantic records, parameters, contracts | 263 / 46 / 12 and 256 / 50 / 13 |
| Both historical packages | 13 verified scopes on 12 identities, four indexed families and four traceable positional reviews each |
| Raw IR and old consumers | OpenAMIP 9 verified scopes, OpenBMIP 40 under archived policy with three successful wire pairs, 18 under default policy. All 107 consumer tests passed |
| Saved masters / checkpoints | 38 accepted, two expected rejections and 19 compatible checkpoints. Zero provider calls on each checkpoint |
| Standalone readers | All seven altered field-review inputs rejected by both publication and generation. Omitting the component also failed. The earlier changed-evidence limitation remains open |
| Original and corrected seven-owner fixtures | The old M operand fails the GPS unit check. The separate corrected fixture passes seven independent tests |
| Resumed D9 and D8 packages | Each passed Cargo fmt, check, strict Clippy, debug and release, including 34 persistent tests per profile. Each also passed 11 independent source tests and three lowercase-r tests |
| Workflow modes | 22 checks per resumed history, zero provider requests. Includes no-codegen JSON publication, graph-only, offline repeat under inherited positive flags, relocation, selection and schema-35 rejection |
| Source context | Five tests passed in both plain and forced-color runs. Small and large repair cases used eight identical requests, 22,031 bytes per series and no repository inventory |
| Repository | Rustfmt, strict all-target/all-feature Clippy, interpreter guard and locked offline release build passed. Debug, release and forced-color LCOV each passed 1,075 tests |

Pinned field and native JSON master trees and active crates match the reference bytes, including executable code, API and persistent tests. The top-level generated reports match after excluding elapsed milliseconds. The field comparison uses the correctly pinned cache namespace in the archived `resume.DihKSRrS/field-pinned` reference. This comparison therefore retains y's selector and conflicts, the W epoch, B/P and r wire behavior, M/L/c readiness, and receipt identities. The earlier analysis-only and completed-denial measurements remain associated with their original runs.

| Local software measurement | Earlier control | Pushed candidate | Qualification changes |
|---|---:|---:|---:|
| Tests per profile | 1,068 | 1,073 | 1,075 |
| Covered / instrumented lines | 55,363 / 78,002 | 55,542 / 78,483 | 55,601 / 78,514 |
| Line coverage | 70.98% | 70.77% | 70.82% |

The two additional Cargo tests exercise the diagnostic scorer. The archive comment consumer runs separately against generated Cargo libraries. Relative to the pushed revision, the instrumented build covers 59 more lines with 31 additional instrumented lines. Hosted Build & Test and Test Coverage are unmeasured on these local commits. Hold manual merge pending the matched native experiment, attribution of remaining losses and both hosted jobs.

To reproduce the two independent historical replays using the pinned candidate executable, reuse the variables from the reproduction section.

```bash
field="$PWD/target/production-codec-recovery.3VOurZki/field-archive"
native="$PWD/target/atomic-qualification/native-ordinary-baseline"
"$tool" replay "$q/candidate-bin/aifix" "$field/document/$src" "$field/candidate" \
  "$w/field" 1 682 --fresh --cache-model Qwen3-4B-Instruct-2507-Q4_K_M-aiagents14
"$tool" replay "$q/candidate-bin/aifix" "$native/document/$src" "$native/receipts" \
  "$w/native" 1 693 --fresh --provider-name atomic-native \
  --cache-model Atomic-Qwen3-4B-Instruct-2507-Q4_K_M-b11632-seed1
```

For the partial-acceptance experiment, the archived local fixture executable is `$q/resume.DihKSRrS/controlled-provider-build/release/authority-control`. Start it with an empty receipt directory and arguments `RECEIPTS paired 138`. Use the endpoint written in that directory for one normal candidate invocation on a copy of the frozen checkpoint. Preserve that checkpoint on exit 1. Start a new instance with `NEW_RECEIPTS paired`, change only the endpoint in the arm's local fixture configuration, and invoke the same candidate again. The exact starting and resumed receipts, run logs, intermediate checkpoint and both exit codes remain in `partial-D9` and `partial-D8`. Compare the snapshot and crate referenced by each final manifest with the uninterrupted arm.

The resumed session ran approximately 18 minutes, from 11:21 to 11:39 local time, including approximately 12 minutes of investigation and 6 minutes of consolidation. The original 120-minute plan depended on access to the production provider. The independent checks finished while that dependency was outstanding. Final inventory verification passed for all 193 D9 and 194 D8 files.
