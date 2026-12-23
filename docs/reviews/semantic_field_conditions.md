# Field conditions in the Revision F extraction

The matched individual extraction added four source-backed records and preserved all 13 verified scopes. The same four additions survived a separate source-only local Qwen run. The user directed us to treat the empty 44-entry run directory as lost. Its original cause remains unknown. The older continuation regression remains a separate merge hold. [Wire applicability investigation](wire_applicability.md)

| Revision F input and mode | Actual local inference | Recorded replies consumed | Typed parameters / semantic records | Complete contracts | Verified identities / scopes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Historical positive control | 2 on its original 677-hit comparison | 679 in exact replay | 45 / 255 | 12 | 12 / 13 |
| Changed individual history | 5 on its 677-hit comparison | 682 in exact replay | 46 / 259 | 12 | 12 / 13 |
| Ordinary local-model clean control | 673 | 0 | 45 / 255 | 12 | 12 / 13 |
| Ordinary local-model clean candidate | 676 | 0 | 46 / 259 | 12 | 12 / 13 |
| Candidate replay of the native receipts | 0 | 676 | 46 / 259 | 12 | 12 / 13 |
| Preserved zero-scope checkpoint, corrected continuation | 0 | 49 | 45 / 258 | 12 | 12 / 13 |

The 49-request run resumed the existing payload decisions in that checkpoint. The independently reviewed new w positional field belongs to the changed source history. The primary P0 investigation also recovered the shared wire on this same checkpoint using 48 actual local-model requests. Recorded HTTP exchanges and actual inference are counted separately.

## Per-property outcomes

| Owner and condition | Earliest observed problem | Published result and remaining requirement |
| --- | --- | --- |
| w position 0, location validity | Initial turn 494 proposed ten fields. The eight-field limit bypassed all individual reviews. | The candidate reviewed four printed minimum positions. Turn 495 accepted the required integer domain {0, 1}. The row and operand column are both cited. |
| w positional time | Initial turn 494 proposed an unconditional decimal in seconds. The source distinguishes unknown time, Doppler requirements, omitted suffixes and capability. | The independent audit at 498 declined the proposed field. The short and expanded measurement descriptions in the original column agree on seconds since the GPS epoch. The master retains that unit with separate count and definition witnesses. |
| R's named reporting interval | Turn 393 proposed a positional value in milliseconds. The initial proposal omitted the owned key and its continuation. | The exact key placeholder, caption and immediately following measurement agree on seconds. Its numeric domain remains unresolved. |
| R's response when the interval is absent | The initial rule used equality with one and disabled periodic sending. Those semantics differ from omission and one response. | A separate structural record binds R, the absent case-sensitive key, and q to one response. Both operative definitions, the established period relationship, printed key and original continuation are checked. |
| W high-rate interval and optional named time | Turn 436 returned an integer interval. Its original column already conditions fractional values on the requested rate. The adjacent capability note adds prior knowledge and agreement. | The integer branch is present. The named epoch unit and the rules for the fourth operand of w describe separate quantities. A complete conditional numeric domain remains unrepresented. |
| Shared send and receive | M's two initial proposals disagreed on whether its mute key was optional and initially treated it as positional. The selected shared prose is outside the source-plan occurrence inventory. | The actual package requires the mute key for outgoing M, accepts absent fields in short received M and A, and allows outgoing F to omit its time. No universal sender-omission rule follows from those tests. |
| c's fifth operand and C's reporting target | The rate is printed in Hertz. Both the uppercase report's first row and lowercase command continuation refer to a lowercase message when discussing reporting. | Four original positional timestamps remain required in c's constructor. Its fifth field remains optional with an effective zero. The external test checks case-sensitive parsing. C's codec and a new c/C control relation remain withheld. |
| y standard reply count | The ordinary payload proposal identified one positional selector. A later model audit affirmed its completeness. The finite upper bound was derived from the accepted field list. | Eighteen of 19 archived checkpoint outputs have this finite count alongside an open key namespace, all for y. The original standard branch explicitly describes subsequent key-value pairs. The workflow reports the source gap and withholds its codec. |

The full original 29-property reference includes 40 exact witnesses and 12 of the 34 projected owners. The two R properties improved on that fixed denominator. The two new w records lie outside it. There are 31 operative outgoing owners. Twenty-two projected owners are outside the 29-property examination. The total number of unexamined semantic clauses is unknown.

Of those 29 properties, seven were retained, six recovered, nine unresolved, four unknown, two divergent and one correctly rejected. The earliest observable loss was in the raw proposal for ten properties, the supplied proposal context for five, the source inventory for four, proposal parsing for one and admission for one. Later recovery can change the final disposition while leaving that first observed loss intact. The per-property traces preserve both measurements.

## Reproduce the qualification

The [portable history](../../tests/qualification/fixtures/semantic-field-conditions.tar.xz) contains original Markdown, exact historical and candidate requests and replies, a 24-request completed repeat, and a 226-request continuation after an interruption during the wide positional review. It includes a SHA-256 inventory and the candidate request-origin map. The history verifier checks every receipt hash and all 677 original candidate associations and 226 continuation associations. The fixture SHA-256 is `60bd74358d2f910d40a2103b32a54bd341d1e656a66bc773e3914277c45571c0`.

```bash
(
set -eu
mkdir -p target
work=$(mktemp -d "$PWD/target/field-reproduction-XXXXXXXX")
git archive 9bdbdd8 | tar -xf - -C "$work"
cd "$work"
out="$work/replay"
mkdir "$out"
tar -xJf tests/qualification/fixtures/semantic-field-conditions.tar.xz -C "$out"
cp "$out/build/Cargo.lock" Cargo.lock
export CARGO_TARGET_DIR="$work/target"
cargo build --offline --locked --release --bin aifix --bin aifix_message_context
model=Qwen3-4B-Instruct-2507-Q4_K_M-aiagents14
python3 -B tests/qualification/replay_completion_responses.py target/release/aifix "$out"/document/*.md "$out/candidate" "$out/fresh" 1 682 --cache-model "$model" --fresh
python3 -B tests/qualification/semantic_loss_ledger.py tests/qualification/fixtures/semantic-loss-revision-f.json "$out/fresh" "$out/candidate" "$out/ledger.json" --reference-receipts "$out/control"
python3 -B tests/qualification/replay_completion_responses.py target/release/aifix "$out"/fresh/document/*.md "$out/repeat" "$out/repeated" 1 24 --cache-model "$model" --audit-cache-from "$out/fresh"
python3 -B tests/qualification/replay_completion_responses.py target/release/aifix "$out"/document/*.md "$out/candidate" "$out/interrupted" 1 495 --fresh --interrupt-at-end --cache-model "$model"
python3 -B tests/qualification/replay_completion_responses.py target/release/aifix "$out"/interrupted/document/*.md "$out/resumed" "$out/recovered" 1 226 --cache-model "$model" --audit-cache-from "$out/interrupted"
python3 -B tests/qualification/semantic_field_history.py "$out/fresh" "$out/candidate" "$out/history.json" --verify-fixture --compare-publication "$out/repeated" --compare-publication "$out/recovered"
)
```

Run the block from this repository with the pinned Rust dependencies available in the local Cargo cache. Revision `9bdbdd8` contains the final qualification tools, the portable fixture and the same production sources as `c3625ea`. The archive excludes the repository's untracked Cargo lock. The recipe restores the packaged lock inside its own checkout and leaves the results under `target/field-reproduction-*/replay`. The fixture's `build/profile.json` identifies the compiler and dependencies.

To reconstruct the control independently, use the pre-field release from commit `5e53724` with the same fresh command and `"$out/control"`, ending at 679. Pass both run directories to the [per-property and Cargo comparator](../../tests/qualification/semantic_field_conditions.py). Earlier master collections keep their historical publication. Rebuilding an older raw IR can add facts derived from its original evidence.

## Independent reproduction

A release built offline from the Git archive at `e5ae343` used the packaged lock and a fresh Cargo target directory. Its two binary hashes differed from the primary build. Using the same source and receipts, its source-only run, completed repeat and interrupted recovery each reproduced all 38 master files, all 67 other generated files (including all 52 Cargo package files), and all 34 owner entries. All generated manifest fields matched after excluding invocation-specific completion data. The field checks independently recovered the same four records, rejected all five invalid IR edits and passed all three external consumer tests. The complete published shell block was also executed verbatim at `9bdbdd8`. It built both release binaries in 90 seconds, reproduced the 29-property ledger and matched the primary output, the completed repeat and the interrupted recovery across all 38 master and 67 generated files outside the invocation manifest.

A second clean checkout at `160854a` passed 981 debug, 981 release and all 19 Python tests present at that revision. The final qualification harness adds a twentieth Python test that alters a source file, a crate file and a manifest owner without changing aggregate counts. The comparator detected each alteration. The twenty-first test checks for changes to the package instructions, API metadata and snapshot reference.

Both the previous and current readers accepted unchanged archived IR at schema versions 12 (OpenBMIP), 14 (AMIP), 15 (the seven-identity history) and 17 (the prior control). The previous reader rejected the new schema-18 conditional response. The current reader accepted it. All input hashes remained unchanged across these checks.

## Inference and assurance

The native source-only run used `just rcleantest` with Qwen3-4B-Instruct-2507-Q4_K_M.gguf, GPU execution, a 28,160-token context, seed 42 and the same cache-model identity as the native baseline. Both started with the Markdown alone, SHA-256 `03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81`. The native clean candidate was built from `f4b9349`. The final production revision `c3625eadce8b6615c6a038c0cf6805af00279b3a` replayed all 676 of its requests in exact order after tightening the illustrative-caption and later-unit checks. It independently ran both ordinary continuation and `just rreplay` on separate byte-identical copies of the native checkpoint. Each made 24 actual diagnostic calls, zero formalization calls, and preserved the complete master and all package files. Devstral and the user's actual cache identity were unavailable.

| Resource | Native baseline | Native field candidate | Delta |
| --- | ---: | ---: | ---: |
| Model requests | 673 | 676 | +3 |
| Full prompt / completion tokens | 767,663 / 146,313 | 772,665 / 146,279 | +5,002 / −34 |
| Evaluated input tokens | 563,359 | 565,179 | +1,820 |
| Formalization interpretations / evidence reviews | 170 / 212 | 169 / 216 | −1 / +4 |
| Formalization cache hits | 44 | 44 | 0 |
| Sum of provider prompt and generation timing | 803.9 s | 795.2 s | −8.7 s |
| First-to-last receipt interval | 908.5 s | 878.9 s | −29.6 s |

Of the 673 native control request/answer pairs, 671 recurred exactly. Two disappeared and five were new. The historical comparison matched 677 of 679 archived pairs, with the same two removed and five new. Its four new bounded field reviews recovered one typed field. One additional refinement request produced no other admitted fact. The three structural records used the original source without new inference. Both native runs reached a strategy fixed point with no focused entity pending and no reported resource exhaustion. Each recorded six semantic-change passes, seven focused passes, four local dependency rescans and three strategy-only passes. Exhausted positional attempts without a source witness fell from five to four. Both full histories contain 17 duplicate request bodies. These counts do not establish which reviews can safely be skipped.

| Historical prompt class | Control requests | Candidate requests | Candidate full prompt / completion tokens |
| --- | ---: | ---: | ---: |
| Window extraction | 34 | 34 | 120,760 / 69,483 |
| Individual payload proposals including repeats | 41 | 41 | 47,694 / 11,201 |
| Identified field or payload reviews | 113 | 117 | 83,373 / 503 |
| Identified focused recovery proposals | 17 | 16 | 22,417 / 1,828 |
| Other instruction classes including diagnostics | 474 | 474 | 499,696 / 63,476 |
| Total | 679 | 682 | 773,940 / 146,491 |

The receipt classes partition requests. The production formalization counters overlap those classes. Supported records grew from 201 to 205, structural from 56 to 59 and model-supported from 145 to 146. No previous supported record changed. The explanatory unresolved payload finding for w now records its retained positional field. All four indexed families, three confirmed relationships, four derived periodic relationships, one derived configuration relationship and one derived immediate response remain. Open operative requirement counts stay at one missing and 19 unresolved, with 104 resolved. There are 53 unresolved and one conflicting semantic finding on each run. These denominators measure different things.

## Remaining source and model problems

The supplemental trace covers 14 original clauses at 15 occurrences. In particular, both copies of the capability note appear in the source. All four new counted-position audits actually received the flag, timestamp unit, Doppler condition, omitted suffix and capability witnesses. The three negative verdicts contain no explanation. They establish that those drafts were withheld. The independent source comparison also establishes why unconditional timestamp presence would be incorrect.

Five assisted comparisons left the original review wording in place and added original source. Both W interval checks still affirmed the integer claim. All three y exhaustive-coverage checks still affirmed one field, including the case with both the normative branch continuation and the printed multi-key frame. A second diagnostic asked a narrower question about whether a claim held across its specified branches. It classified the W conditional numeric branch, w timestamp and y upper-bound controls correctly and preserved the synthetic one-field extensible-key positive. It misclassified both insufficient-evidence probes as explicit contradictions. Five of seven three-way dispositions agreed with the independent reference, with zero facts admitted from these diagnostics. Use the actual source and binding evidence before changing any global review policy.

For y the printed `1(minimum)` alone supplies no maximum. A vendor namespace alone supplies no minimum count above one. The documented `getConfigB` branch adds subsequent keys, and its minimum formatted frame includes multiple assignments. All 18 historical instances with that finite-count conflict also store an outgoing positional `replyTo` at index zero while the source-gap report requests the named `replyTo` binding. The one remaining checkpoint has no matching pair of findings. Global role correction by spelling would require a negative control for a protocol legitimately using the same label as both a positional and a named operand.

## Preserved evidence

The local field-condition archive contains the locked release, receipt histories, the independent build and both reviews. Its `offline-history-publications.zip` preserves the 19 checkpoint pairs and 40 master cases with original inputs, outputs and per-case comparison logs. All 7,056 member hashes were independently read back. The archive is 47,396,124 bytes with SHA-256 `42d4decc0362b2fd9e10f2e5713684c49f3287618dbb67859a4c8de419bb6e9e`. The separate wire-applicability archive also passed a full read-back of its 4,169 files. The portable fixtures in Git reproduce the source and checkpoint cases without either local archive.

The field archive as saved at `d1581b1` passed the read-back of all 5,935 files. Its inventory SHA-256 is `2ac9994b198dd63247b13baf961db92c39b0f5f22eb5f73ea81401c499df2f11`. After restoring the nested ZIP to a temporary directory, all 40 snapshot comparisons and the 19 checkpoint-publication comparisons agreed with their original results. Using the archived independent binary alone, the zero-scope and 40-scope master samples reproduced all three and 178 output files respectively. Both rejected masters reproduced their exact diagnostics and created zero output files.

Across the two source-only comparisons, three historical raw IR pairs, two native recovery comparisons and 19 checkpoint pairs, 22 packages changed only their reference to the new master snapshot. The recovered package matched its healthy archived reference byte for byte. The historical OpenBMIP pair was also byte-identical, and two checkpoint pairs published no crate. For every published package the comparison resolved the recorded snapshot from its own master, checked the exact README fingerprint and compared every other README byte and generation metadata field. This covers the wire evidence, verified scopes and runtime API declared inside the two metadata files as well as the unchanged Rust sources.

## Regression boundaries

| Boundary | Measured result |
| --- | --- |
| Offline checkpoint | 19 matched pairs, zero provider requests, no prior record revised or withdrawn and identical verified scopes. R's two structural records were added in 19 pairs and w's documented unit in seven. All 617 per-owner decisions matched after resolving each artifact's own crate path. All 567 Rust source and test files and 157 standalone Rust publications were byte-identical across those pairs. |
| Standalone saved JSON | All 40 snapshot comparisons matched. Thirty-eight generated, two reproduced their expected historical rejections. |
| Saved raw IR | Historical AMIP retained nine scopes across eight identities and gained two R records. The seven-identity history retained seven scopes and gained both R records and w's unit. Only the README and generation metadata changed in those two packages. OpenBMIP retained all 43 master files and all 135 package files byte for byte, including 40 scopes across 16 identities and three successful wire pairs. One older raw IR remains unavailable. |
| Selective and offline CLI | All 22 checks made zero provider requests. Scope sets agreed for case-sensitive name and exact-ID selection of R/r, W/w, C/c, q and y. Graph-only, no-codegen and standalone generation passed. Schema 35 was rejected before mutation. |
| Preserved zero-wire evidence | Saved master, raw IR and compatible checkpoint each remained at zero scopes offline. The same checkpoint recovered 13 scopes through the recorded 49-request ordinary continuation. An explicit decline on the same initial input yielded zero scopes in 38 recorded exchanges. Its repeat made zero formalization calls, preserved all 38 master files, both generated files and all 34 owner entries, and again yielded zero scopes. |
| Interruption | Disconnect at request 496, after the first wide field verdict, published the partial master with four scopes and reported provider interruption. The compatible checkpoint retained 48 pending responses, including the exact affirmative at turn 495. The unfinished field was absent from the partial IR. Continuation matched all 187 remaining requests, 24 separately recorded diagnostics and 15 earlier receipt pairs. It reproduced every master and package file without repeating turn 495. |
| Synthetic shared wire | Two eligible case-sensitive messages. Starting revision generated zero, affirmative candidate generated two, declined candidate generated zero. Both locator-control runs kept their two scopes. |
| Generated Cargo | Matched standalone outputs, all-targets checks, formatting, strict Clippy, debug/release tests and doctests passed. All 107 historical consumer cases passed, plus three independent sender/receiver and case checks on the new AMIP history. Five invalid IR edits were rejected. A valid schema-18 IR relabelled as schema 17 or 19 was also rejected. |
| Repository | Formatting, strict development and release Clippy, `just build-release`, 981 debug tests, 981 release tests and 21 Python qualification tests passed. |

The [machine-readable results](semantic_field_conditions_results.json) include exact binaries, source and checkpoint hashes, complete per-run counts, comparable differences, validation results and remaining holds. The [compressed stage traces](semantic_field_conditions_traces.json.xz) include the 29-property ledgers, all participating request and answer digests, source passages, per-owner records and per-instruction costs. No document-wide total for the remaining semantic clauses is known.
