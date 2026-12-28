# Source-first response recovery

## Original response audit

The follow-up starts at `4b047cd` on `feature/source-first-atomic-extraction`.
The preceding qualification remains in its [original review](source_first_atomic_extraction.md).
The 119 indexed artifacts and all ten per-arm request/reply manifests for the
130 original live diagnostic calls verified against their recorded SHA-256
digests. The three original Markdown sources and frozen references were reused.
The original executable `aifix_qualify` has SHA-256
`ac25bef13bf6965039105be86868521f97fbd8629b0b7dc12506c366e9689067`.
The pinned Qwen weights are
`3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597`.
The local CIDE wrapper still reports llama.cpp build `11632`, revision `62df1815b`.

| Original live input | Calls, lines / blocks | Length stops | Unparsed envelopes | Entries in parsed arrays | Entries with a string primary `segment_id` |
| --- | ---: | ---: | ---: | ---: | ---: |
| Synthetic | 6 / 7 | 0 / 0 | 0 / 0 | 6 / 7 | 0 / 0 |
| Revision F | 43 / 44 | 27 / 23 | 28 / 23 | 63 / 105 | 0 / 0 |
| OpenBMIP held-out | 15 / 15 | 5 / 5 | 5 / 5 | 44 / 44 | 0 / 0 |

The ordinary assertion parser requires `statement` and `segment_id` on the same
assertion object. The old diagnostic prompt described its own nested envelope
and then appended the full ordinary `facts`-array instructions. Replies commonly
put property metadata inside `assertion` and supplied only numbered evidence.
Some used a string in place of `assertion`. A nested declaration or an evidence
fragment number does not supply the required primary locator. The captured
outcomes include malformed entries and output truncation before envelope parse.

| Independently inspected prose sample | Correct values, lines / blocks | Exact staged, lines / blocks |
| --- | ---: | ---: |
| Synthetic, all 9 positive properties | 8 / 8 | 0 / 0 |
| Revision F, 5 of 75 positives | 1 / 3 | 0 / 0 |
| OpenBMIP, 15 confirmed of 23 positives in the inspected regions | 15 / 15 | 0 / 0 |

The OpenBMIP count is a lower bound from twelve inspected replies. It includes
two visibly complete command-code statements from a truncated application reply.
Eight positive OpenBMIP properties were left unconfirmed. The Revision F audit
inspected two replies per arm and left 70 positive properties unexamined. The
synthetic block answer over-specified the extension as a file extension. In
Revision F, both arms express P's lower bound, but the block answer changes an
adjacent recommendation from *should* to *must*. The line answer labels an
illustrative polarization example as operative. For the shared omission clause,
the line reply stopped at the length cap and the block reply expressed the two
omission rules without a valid assertion envelope entry. The independent audit
does not convert prose, evidence-only text or a partial response into a staged
claim. Receipt positions, disposition and frozen property keys are in the
[raw loss ledger](source_first_response_recovery_raw_ledger.json).

The [extended loss ledger](source_first_response_recovery_followup_ledger.json)
examines the archived replies at all 75 Revision F positive anchors and all
23 held-out OpenBMIP positives. It records exact receipt locations and keeps
support copied into evidence separate from values asserted by the model.

| Revision F raw disposition | Original lines | Original blocks |
| --- | ---: | ---: |
| Correct value and interpretation | 28 | 35 |
| Correct property with an additional material model error or source conflict | 5 | 4 |
| Partial | 17 | 23 |
| Evidence only | 0 | 2 |
| Wrong value or attribution | 3 | 2 |
| Absent from a complete inspected reply | 8 | 3 |
| Unscorable after length stop | 14 | 6 |

Both original replies stated H's roll-off default and omission condition.
The line-side envelope reached the cap after the claim appeared and the
block-side envelope had no valid primary locator. Some raw values were
wrong independently of the schema. Both arms rendered the disputed printed
selector as a capital O. One reply moved L's interval relationship into the
format of message a. The V source itself gives competing final marker
senders in its row and example, and the block reply reflects that conflict.
The independent raw scan treats an incomplete reply with no visible claim
as unscorable. The archived scoped staging score remains zero.

The ten audited receipt directories, their exact requests, outputs and
diagnostic dispositions remain under `target/atomic-qualification`. Current
follow-up artifacts are under `target/atomic-response-recovery`. The archived
audit finished before any new provider calls or changes to the diagnostic
response contract.

## First live response-shape trial

The original requests were replayed exactly for all 13 synthetic and two
isolated compatibility calls, with zero inference calls during replay. Fresh
matched calls then used the same enclosing regions, Qwen weights, seed 1,
temperature 0, 28,160 context and 2,048 output cap. Each arm started with a
fresh server. The repaired request used the backend's JSON Schema response
format with flat entries. Direct request comparisons verified identical
source messages and settings across the 15 matched archived, flat and
explicit-owner triplets. The two P bridge pairs also preserved their source
messages and settings. The four owner-guidance pairs changed only system
prompt wording.

| Matched slice | Requests per contract | Exact witnesses in ordinary staging, original → flat | Exact witness and owner on frozen properties, original → flat |
| --- | ---: | ---: | ---: |
| Synthetic lines | 6 | 0 → 16 | 0 → 0 |
| Synthetic blocks | 7 | 0 → 12 | 0 → 0 |
| Revision F compatibility lines | 1 | 0 → 11 | 0 → 0 |
| Revision F compatibility blocks | 1 | 0 → 9 | 0 → 0 |

The new responses all parsed. Six candidate assertions failed exact quote
binding. The other 48 had exact witnesses and no entity locator, and some
shared assertions were marked entity or unspecified. For instance, the flat
reply quoted the sender's two-second default in the synthetic source and named
the command in its prose, but omitted the owner locator. The ordinary parser
retained the evidence without resolving an owner. The next trial makes the
owner field explicit and nullable so an unknown subject stays unresolved.

Across those same 15 fresh archived requests, all envelopes completed and
the 31 entries included two malformed entries and 29 ordinary staging
rejections. Across the 15 explicit-owner requests, all envelopes completed,
55 entries retained exact witnesses and seven failed quote binding. The
qualifier retains a null for omitted condition, direction or modality
metadata. Those nulls provide no support for a required qualification.

## Explicit owner and held-out replies

A separate live capability probe asked the model to emit `amber` in text
and restricted the JSON Schema value to `blue`. The real backend returned
the single allowed value. This probe used one request and a 32-token cap.
The extraction prompts used source text and contract instructions.

| Input and fixed reference | Exact value, quote and scope under original contract | Under explicit owner | Delta | Qualification result |
| --- | ---: | ---: | ---: | --- |
| Synthetic lines, all 9 | 0/9 | 2/9 | +2 | 0/9 had all explicit qualifiers |
| Synthetic blocks, all 9 | 0/9 | 1/9 | +1 | 0/9 had all explicit qualifiers |
| Revision F compatibility, single region per arm of the 75-property reference | 0/75 | 0/75 | 0 | Both arms stated the mandatory omission rule with exact evidence in document scope |
| OpenBMIP, held-out block regions of the 23-property reference | 0/23 | 1/23 | +1 | Frozen controls have no separate qualifier denominator |

The two distinct synthetic properties were the shared LF terminator and
maintenance extension omission. The block response used `omitted` where the
frozen reference uses `omit`, so its extension proposition remained outside the
strict score. It still described the correct subject, unlike the original
block response that narrowed the extension to a file extension. All seven
synthetic command-specific properties remained without exact entity locators
in the repaired trial. The named historical, reserved and case-mismatched
example entities yielded no operative declarations. The sample maximum
remained unknown. Values found in illustrative or historical text could still
appear as witnessed diagnostic assertions.

The matched Revision F compatibility regions were `[64007,67390)` for lines
and `[64007,67659)` for blocks around the target `[65070,65641)`. The original
full-run line reply reached its limit. The isolated original-contract repeat
completed, still omitted the ordinary primary locators and missed the mandatory
omission prohibition. Its block counterpart expressed both omission rules
without locators. The repaired line and block replies both stated the
prohibition and tied it to exact operative bytes. Their values were
`cannot be omitted` and `must not be omitted`. The frozen value is
`forbidden`. Their replies did not state the full complementary permission
for optional unnamed **and** named key-value parameters. Selective exclusion
of named parameters leaves the optional unnamed case open.

The held-out exact result was `@shared/transport.db_escape`, from region 45,
entry 4. The same candidate expressed how empty frames are handled under the
right condition, with exact witnesses in region 42, entry 8 and region 45,
entry 10. Its values `ignored` and `silent ignore` differ from the frozen
`ignore`. The matching application and response-pair slices produced no
exact owned property. Correct command values appeared in prose, including
GPAPOWER, GHEARTBEAT and the BUC reset request/response data. The model
classified those claims as document scope. It also offered a product
identification claim with an encoded-figure substring as evidence. Technical
authority requires evidence review after exact binding.

The expanded held-out raw audit confirmed 15/23 archived properties in
each original arm and 17/23 in the matched explicit-owner block arm.
The bounded application response in region 365 added two raw interpretations
for the empty GPAPOWER and GHEARTBEAT request fields in a different
byte-budget trial. The candidate kept the GHEARTBEAT temperature example
out of universal numeric claims.

The explicit-owner block repeat reproduced the seven synthetic choices and
one compatibility choice with identical request bodies and
fresh server state for each arm. The held-out capture used matched requests
on the original 15 block regions. Length stops fell from 5 to 4, with one
application region still incomplete. Reducing the source budget to 2,048
bytes sent three overlapping-range calls at the original 2,048 output cap.
Two replied completely, leaving `[740465,742506)` pending inside the original
`[738514,742587)` application region. One bounded follow-up at a 1,024-byte
source budget sent three calls that completed, covering the remaining 2,041
requested bytes. The two steps covered the original 4,073 requested bytes
through complete replies and touched 617 distinct bytes outside that interval.
The frozen exact owned application count stayed zero. The continuation
regression records pending spans after length or transport interruption,
replays exact receipts without inference and resumes only a selected interval.
The held-out transport interval `[172166,180147)` and the response-pair
interval `[831267,835363)` still lack complete replies in the repaired
baseline. They account for the remaining 12,077 bytes inside the held-out
sent regions.

One focused ablation changed the ownership wording and preserved the exact
schema, source, model and token cap. Four fresh probes per arm covered the
temperature row, delay command, worked example and a held-out application
slice. The guided reply cited the exact `Sensor.Readout` declaration for
the kelvin property. Its direction was still missing. Three
`Reset.Remote` properties named the correct owner but cited fragments that
did not contain its declaration. The ordinary parser rejected those bindings.
The worked example remained without a declaration. The guided application
reply hit the output cap where the control completed. These measurements
support retaining the additional evidence as a small diagnostic ablation.

## Adjacent-fragment citation

The adjacent citation adapter keeps the ordinary fragment identifiers and
requires an explicit last fragment for a quote that crosses one boundary.
The join stays within one physical line, and table joins are clipped to
one original cell's content. The existing citation binder requires a unique
verbatim match.
The regression covers UTF-8 byte mapping, repeated quotations, wrong locators
and crossings into unrelated table cells or paragraphs.

| Revision F no-inference citability | Ordinary fragments | With adjacent fragments | Delta |
| --- | ---: | ---: | ---: |
| Lines | 70/75 | 74/75 | +4 |
| Blocks | 69/75 | 75/75 | +6 |

The original block layout gained `0/printed_selector`, `C/first_unit`,
`K/unit` and `X/consumer_command` relative to lines. Its losses were
`F/time_epoch`, `L/period_command`, `P/min_count`, `S/first_unit` and
`T/first_unit`. Blocks recovered all five and both layouts recovered
`@shared/newer_parameter.binding`. Lines also recovered `C/first_unit`,
`K/unit` and `X/consumer_command`. The only remaining line miss was the
disputed printed selector, whose witness the block layout makes available.
Both layouts preserved every previously citable valid reference anchor.
The OpenBMIP inventory remained at 23/23 under both layouts.
The remaining line-side split at byte 79422 falls inside the HTML opening
tag. The original selector cell content spans only `[79423,79424)`, so
the adapter correctly withholds a bridge for the full marked-up anchor.

The P minimum witness `[80554,80599)` spans the original split at byte
80560 in block region 20. Both block replies stated the lower count, including
two required primary polarizations. The bridge reply still sent `S8` alone,
although its quote begins in `S7`. Exact staging rejected the entry. Static
citability and a passing controlled cross-fragment assertion establish the
mapping fix. The matched live P result remains unresolved.

One separate controlled replay changed only the two locator fields of that
captured entry. `S7` and `S8` then bound the unchanged live quotation to
`[80533,80639)`, which contains the full frozen witness. The entry retained
its proposed document scope and had no named owner. The controlled replay
sent zero inference requests.

## Independently reviewed live omission

The handoff used region 34, entry 5 of the narrower 2,300-byte structural
slice covering the original row `[72341,74353)`. The live extraction wrote
“Default roll-off factor is 1.2” and supplied the exact omission sentence at
`[73020,73107)`. It explicitly gave document scope and a null owner.
The 4,096-byte probe had not produced this default. The selection used the
recorded live proposal and the saved reviewed source catalogue.

One separate live review supported H's outgoing named default under the
omission condition. It obtained the owner from the original declaration
`[72341,72544)` and the printed binding `[73327,73331)`. It also retained
the adjacent clause about the default receiver index in multi-device setups
and its explicit override. The diagnostic report preserves the extracted
document scope and the reviewed entity scope. The existing resolver consumed
the reviewed attachment. The standard graph validator accepted the exact
`NamedOmissionDefault` record with its two original evidence cells.
When a live proposal supplies qualifier fields, the review also receives
their original text. The captured H request has no explicit qualifier
fields and its independent review receipt replays exactly.

The stored input IR grew from 250 to 251 records. Its graph and previous
records matched exactly. The regular JSON publisher retained
`message_semantic:entity:72362:source_named_default:rof` in H's file.
Both offline publication arms produced the same 38 files because ordinary
republication can derive this source-backed default from the original cells.
The measured publication gain was zero. H's payload and text-frame codec
remained blocked with zero generated scopes for the selected entity.

Eight controlled alternatives were rejected by source binding or independent
review. They covered a wrong value, wrong witness, wrong owner, wrong direction,
wrong condition, illustrative evidence, rejected applicability and rejected
semantic support. Exact replay of the extraction and the independent review
reproduced the admitted record and publication with zero inference calls.
Replaying the proposal against the admitted IR rejected a duplicate record.
The review used 835 prompt tokens and 402 completion tokens in 1.83 seconds
of provider wall time. It repeated one supporting source span across
qualifications, and those references represent one occurrence.

The [portable replay fixture](../../tests/qualification/fixtures/atomic-captured/omission-review-receipts.tar.xz)
packages the exact pre-review master and both live receipts. It reproduces
the admitted IR and published JSON with the released tools and no model
process. Run from the repository root with a fresh target subdirectory.

```sh
cargo build --locked --offline --release --bins
replay_dir=$(mktemp -d "$PWD/target/atomic-omission-replay.XXXXXXXX")
tar -xJf tests/qualification/fixtures/atomic-captured/omission-review-receipts.tar.xz -C "$replay_dir"
target/release/aifix_qualify atomic-review-omission \
  "$replay_dir/master" "$replay_dir/extraction" 34 5 \
  "$PWD/target/release/aifix_message_context" "$replay_dir/output" \
  --replay "$replay_dir/review"
```

## Measured scope and production parity

The [machine-readable results](source_first_response_recovery_results.json)
include request and source bytes, exact intervals, stage counts, usage, cache
state and wall time for all 33 live extraction arms. Those arms made 88
requests with 99,413 prompt tokens, 57,983 completion tokens and 17,283 cached
prompt tokens. The provider wall time was 288.89 seconds. There were 82
parseable envelopes and six length stops. The arms retained 306 witnessed
assertions, including repeats. Two had exact entity locators, and one of those
had a non-null frozen property value. One separate live request tested the
backend constraint and one performed the independent H review. The live
total was 90 requests, 100,265 prompt tokens and 58,398 completion tokens.
Provider wall time covers the request/response exchanges. The arm logs retain
server startup and completion events, and region reports retain their
local wall times.

| Same 15 synthetic and compatibility regions | Requests | Prompt tokens | Completion tokens | Provider seconds |
| --- | ---: | ---: | ---: | ---: |
| Archived contract, fresh control | 15 | 14,098 | 5,193 | 25.07 |
| Flat contract | 15 | 8,743 | 4,489 | 21.96 |
| Explicit owner | 15 | 9,058 | 5,284 | 25.78 |

| Follow-up extraction source | Distinct bytes sent | Bytes with a complete reply | Bytes outside sent regions |
| --- | ---: | ---: | ---: |
| Synthetic | 1,041 | 1,041 | 0 |
| Revision F | 12,699 | 12,699 | 152,402 |
| OpenBMIP | 50,448 | 38,371 | 1,314,729 |

These are coverage measurements for the source regions. The machine report
lists the read-only context and each requested interval, including requests
whose enclosing region was larger than the requested slice.

The current qualifier replayed all 130 original and 88 follow-up diagnostic
receipts with identical requests, response digests and staging dispositions.
The original-contract fresh repeats reproduced 15 archived isolated choices.
The live explicit-owner repeat reproduced eight choices. Offline replay
reuses the recorded tokens as provenance and spends zero inference calls.

Across the initial explicit-owner arms, the exact scoped score was 2/2 of
reference-aligned non-null synthetic line proposals, 1/1 for synthetic blocks,
and 1/1 for OpenBMIP transport. These proportions cover the small aligned
subsets. The respective raw non-null proposal counts were 17, 15 and 28.
Unmatched or unreviewed claims are excluded from those precision estimates.
The corresponding recall denominators are 9, 9 and 23. The later guidance
probe added one exact scoped named property in its separate synthetic arm.
The most successful full arm still fell short of the wider five-property
promotion threshold, and the synthetic controls recorded zero fully qualified
properties.

| Ordinary Revision F measure | Archived matched baseline | Current exact replay | Delta |
| --- | ---: | ---: | ---: |
| Matched request bodies and captured replies | 693 | 693 | 0 |
| Typed records and parameters | 255 / 50 | 255 / 50 | 0 / 0 |
| Complete directional and conditional contracts | 13 / 0 | 13 / 0 | 0 / 0 |
| Indexed families | 4 | 4 | 0 |
| Resolved, unresolved and missing operative requirements | 103 / 20 / 1 | 103 / 20 / 1 | 0 / 0 / 0 |
| Independently verified identities and scopes | 12 / 13 | 12 / 13 | 0 / 0 |
| JSON-master and standalone Cargo package files | 38 / 52 | 38 / 52 | 0 / 0 |

All 38 current master files and 52 Cargo package files matched byte for byte.
The ordered replay compared the full JSON requests. A separate local capture
matched all 693 request and reply bodies byte for byte in the original order,
and reproduced both publications. Both comparisons used the archived replies
with zero model calls. The capture ran in 31.27 seconds including setup.
The original receipts record 774,141 prompt tokens, 142,041 completion tokens,
213,444 cached prompt tokens and 770.77 seconds of provider-reported prompt
evaluation and generation. The original and replayed publications agree on
169 formalization interpretations and 224 evidence reviews. These workflow
counters overlap the archived instruction families.
The matched products retained one confirmed relationship, one derived
configuration relationship, one immediate response and three periodic-report
relationships. They recorded 12 verified text-frame codecs and one verified
wire scope. The native catalogue still accounts for 27 of 30 unambiguous
declarations, with the q authority gap, missing v and y declarations, two
extra appendix parameter projections, and the disputed 0/O witness tracked
separately.

The managed `just rreplay` path also reproduced those 38 and 52 files in an
isolated compatible copy with zero inference calls. Its source, checkpoint,
grounding and regions files and 69 diagnostic receipts matched their original
hashes. The modes and matrices covered 19 checkpoint pairs with zero provider
calls, 40 saved-master cases including two expected rejections, and 22
publication and replay cases including incompatible checkpoint rejection.
Standalone saved-IR republication covered three inputs. The OpenBMIP input
retained 21 directional contracts and 40 verified scopes.

The generated ordinary library passed formatting, all-targets checking,
strict Clippy and 37 Cargo integration tests in each profile. The historical
consumer passed 107 cases against both currently published saved-IR packages.
The native Revision F package passed 11 independent source and wire cases.
The separate historical seven-scope publication reproduced its pre-existing
`muteTime` unit failure in the source oracle. A different saved controlled
seven-scope input passed seven cases. The native 13-scope comparison retains
its admitted `muteTime` unit. These inputs have separate provenance.

The final qualifier and the two production executables built byte for byte
in two independent Cargo target directories. The rebuilt release replayed
all 693 ordinary receipts and separately checked 218 diagnostic receipts
with zero inference calls. Exact archive hashes and the portable review
fixture are recorded in the results file. The exact executable hash of
the initial live H review was unavailable. The portable fixture preserves
its sealed request and reply, and the final qualifier reproduced that review
and its publication offline.

| Software check on Rust 1.100.1 | Prior diagnostic baseline | Final release qualification | Delta |
| --- | ---: | ---: | ---: |
| All-target debug tests | 1,025 | 1,029 | +4 |
| All-target release tests | 1,025 | 1,029 | +4 |
| Coverage tests | 1,025 | 1,029 | +4 |
| Covered lines | 52,259 / 72,859 (71.73%) | 52,948 / 73,603 (71.94%) | +0.21 percentage points |

Formatting, strict Clippy, release build and the Rust-only guard passed.
The rebuilt tools passed the portable review and duplicate-replay controls.
The working suite used `RUST_TEST_THREADS=1` and recorded the final logs
under `target/atomic-response-recovery/stable-*`.

## Reproducing the comparisons

The local release build used `cargo build --locked --offline --release --bins`.
This checkout's Justfile provides `rreplay`. Cargo provided the release build
because the Justfile lacks the `rbuild` and `build-release` recipes mentioned
in the repository instructions. The managed offline run used the actual
built release and the native wrapper on the inherited path.

Run the ordinary 693-receipt comparison from the repository root with the
original archived native run and a default release build. The replay serves
the archived replies locally and requires no model process.

```sh
cargo build --locked --offline --release --bins
baseline=target/atomic-qualification/native-ordinary-baseline
work=$(mktemp -d "$PWD/target/ordinary-parity.XXXXXXXX")
replay="$work/current"
cache_model=Atomic-Qwen3-4B-Instruct-2507-Q4_K_M-b11632-seed1
target/release/aifix_qualify replay target/release/aifix \
  "$baseline"/document/*.md "$baseline/receipts" "$replay" 1 693 \
  --fresh --provider-name atomic-native --cache-model "$cache_model"
jq -e '.replayed == 693 and .inference_calls == 0 and (.mismatches == [])' "$replay/result.json"
diff -qr "$baseline"/document/*_messages-json-ir "$replay"/document/*_messages-json-ir
diff -qr "$baseline"/document/generated/crate_* "$replay"/document/generated/crate_*
```

To capture raw request and reply bytes, repeat the replay command with
`"$work/captured"` as the output and append `--local-comparison-port 65434`
when that port is unused. The closed fallback permits the original receipt
comparison without a model process. Check request order via
`$work/captured/call-origins.jsonl`, and compare each file inside its
`receipts` directory to the corresponding original file by name.

The citability inventory needs no receipt or provider. The frozen Revision F
reference stays in the original qualification directory.

```sh
qualifier=target/release/aifix_qualify
archive=target/atomic-qualification
source="$archive/native-ordinary-baseline/document/OpenAMIP-Standard-Version-1-17-Revision-F.md"
work=$(mktemp -d "$PWD/target/citation-parity.XXXXXXXX")
for layout in lines blocks; do
  "$qualifier" atomic-extract "$source" "$work/$layout-base" "$layout" 4096
  "$qualifier" atomic-extract "$source" "$work/$layout-bridge" "$layout" 4096 --bridge
  "$qualifier" atomic-compare "$archive/revf-frozen/reference.json" \
    "$work/$layout-base" "$work/$layout-bridge" "$work/$layout-compared"
  jq '[.baseline.witnesses_colocated, .candidate.witnesses_colocated]' \
    "$work/$layout-compared/comparison.json"
done
```

For a live diagnostic on a new isolated output directory, launch the pinned
Qwen weights through the local CIDE wrapper with context 28,160, one slot,
seed 1, temperature 0 and GPU offload. Use the same source, model alias and
byte budget to compare contract variants.

```sh
export PATH="/opt/cide/native/wrapper/bin:$PATH"
model=Qwen3-4B-Instruct-2507-Q4_K_M.gguf
llama-server --model "target/atomic-qualification/model/$model" \
  --alias "$model" --host 127.0.0.1 --port 17845 \
  --ctx-size 28160 --parallel 1 --n-gpu-layers 99 --seed 1 --temp 0
```

In this workspace, the available wrapper was under
`../cide/tmp/cide-release/v0.13/x86_64-unknown-linux-gnu/wrapper/bin`.
With the server running, run the compatibility block probe from the
repository root.

```sh
qualifier=target/atomic-response-recovery/build/release/aifix_qualify
source=../source-driven-qualification/current-branch-TU5yTxhe/history/inputs/document/OpenAMIP-Standard-Version-1-17-Revision-F.md
new_root=$(mktemp -d "$PWD/target/atomic-compatibility.XXXXXXXX")
"$qualifier" atomic-extract "$source" "$new_root/recorded" blocks 4096 \
  --port 17845 Qwen3-4B-Instruct-2507-Q4_K_M.gguf 1 2048 \
  --explicit-owner --range 65070 65641
"$qualifier" atomic-extract "$source" "$new_root/replayed" blocks 4096 \
  --replay "$new_root/recorded" Qwen3-4B-Instruct-2507-Q4_K_M.gguf 1 2048 \
  --explicit-owner --range 65070 65641
```

The synthetic budget was 200 bytes. The paired P probe used 4,096 bytes
and `--range 80554 80599`, with `--bridge` selecting the contiguous
citation contract. OpenBMIP retained its archived held-out regions for
the matched comparisons. The bounded application follow-up used 2,048 and
1,024 source bytes with the same 2,048 output cap.

**CLEAN REQUIRED: NO** for raw audits, exact replay, compatible continuation
and saved-master or saved-IR publication. A changed live request uses an
isolated output directory. Reserve a fresh full production run for a future
promotion comparison that changes initial interpretation.

## Qualification disposition

The narrow assignment qualified live grounding, bounded citation and one
typed admission. For a broader trial, start with the captured
`Reset.Remote` lines region `[543,741)`. Check its declaration locator
and explicit omission and permission qualifications before extending to
named held-out application claims. Keep the two P locator fields explicit
when repeating the P probe. Use one matched candidate to measure the
five-property multiple-owner promotion gate.

The next active assignment is W's conditional reporting interval. The final
Rust qualifier read the archived `guard-flow` publication and verified all
1,611 request/reply pairs in the packaged field history, including 677
reused candidate pairs and 226 reused continuation pairs. The archived
source, checkpoint and manifest matched their historical digests and
the publication still records 12 directional contracts and 13 verified
scopes. The source ledger links turn 436 to W's interval clause at
`[86707,86824)` and records the separate named W and positional w epoch
witnesses. The handoff records the command and frozen input. [Next assignment](../../NEXT_AGENT_TASK.md)

The experimental extractor stays on the feature branch for further
qualification before manual merge.

## Execution record

The original response audit is recorded at `0601ca0`. The flat response
contract isolated quote binding at `b725fec`, which shifted the next probes
to explicit owner attachment. The citation boundary change is at `c42ded8`.
The live typed handoff began at `a4645b5` and was qualified through the
final source revision `3dc7349`. Final verification added byte-level request
and reply capture at `c955060` using the saved production history. The
results file lists the intermediate commits preceding this timing record.

| Execution phase | UTC interval | Elapsed |
| --- | --- | ---: |
| Audit, implementation and qualification | `2026-12-27T18:16:08Z` to `2026-12-27T19:55:44Z` | 1 h 39 min 36 s |
| Final verification and consolidation | `2026-12-27T19:55:44Z` to `2026-12-27T20:16:23Z` | 0 h 20 min 39 s |
| Total | `2026-12-27T18:16:08Z` to `2026-12-27T20:16:23Z` | 2 h 0 min 15 s |
