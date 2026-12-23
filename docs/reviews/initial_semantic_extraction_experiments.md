# Initial semantic extraction experiments

**Revision `135b640`, Qwen3-4B-Instruct-2507 Q4_K_M.** In Revision F, a bounded
section request with numbered source fragments and a top-level JSON array
returned 59 correct witnessed properties out of 71 in five calls. Separate
message dossiers returned 60 in 31 calls. Each result used the same 31 printed
catalogue labels and 76 annotated questions, including five abstention cases.
The comparison exercised literal source properties, selected field meanings
and constraints, and a few counterexamples. Complete semantics for all 31
messages would require additional questions and independent verification.

The nine-label pilot covered A, B, H, I, P, W, c, r and s. Its 25 positive
questions and four abstention cases were frozen before the model run. The
22-label expansion added 46 positive questions and one abstention case. The
ephemeris row has a literal `0` in its selector cell and `O` in its own
description at [79423,79424) and [79562,79563). The fixture scores the printed
glyph and tests abstention on a single canonical selector. The source remains
disputed. Uppercase A and lowercase a, V and v, and I and i retain independent
source ownership. The supplemental tests cover structured OpenBMIP responses,
three historically verified request/response pairs and a synthetic protocol
with `Sample.X` and `sample.X` as distinct identifiers.

All scored prompts supplied the target identities and interests. The primary
granularity comparison gave every property, message and section request in a
group the same original fragments and equivalent questions. The dossier,
row and full containing section conditions changed only the supplied evidence
for the message task. The alternate citation trial used the same dossier
fragments and requested exact quotes. The local source plan independently
located a unique declaration candidate for each of the 31 reference labels.
That structural result is separate from LLM discovery. A source-selected
region may be incomplete or include another owner's continuation.

## Paired pilot on Revision F

| Request design | Calls | Correct values / 25 | Correct witnessed in requested layout / 25 | Wrong layout or unreadable responses | Prompt / completion tokens |
|---|---:|---:|---:|---:|---:|
| One property, shared evidence, object | 29 | 22 | 11 | 13 | 92,918 / 1,482 |
| One message, shared evidence, object | 9 | 24 | 3 | 7 | 30,230 / 1,251 |
| Grouped section, shared evidence, object | 2 | 24 | 0 | 2 | 6,862 / 1,175 |
| One message, dossier, object | 9 | 23 | 16 | 3 | 11,545 / 1,256 |
| One message, isolated row, object | 9 | 12 | 10 | 0 | 3,394 / 1,086 |
| One message, containing section, object | 9 | 23 | 4 | 7 | 61,523 / 1,215 |
| One message, retrieved dossier, object | 9 | 20 | 7 | 5 | 20,416 / 1,199 |
| One message, numbered dossier, array | 9 | 23 | 20 | 0 | 11,554 / 1,231 |
| One message, quoted dossier, array | 9 | 20 | 12 | 1 | 9,880 / 1,817 |
| Grouped section, shared evidence, array | 2 | 24 | 19 | 0 | 6,864 / 1,175 |
| Prose interpretation and numbered formalization, array | 18 | 21 | 17 | 0 | 25,945 / 4,500 |

The value column counts inspectable claim objects, including correct values
inside an incorrectly formatted top-level array. Both object-format section
responses used an array. Nineteen claims already contained the expected value
and source witness. The array-format rerun retained all 19 in a usable
response. Separate array dossier requests produced 20 correct witnesses among
26 non-null claims, and array section requests produced 19 among 26. The
frozen exact-anchor score is conservative. For example, r's independently
witnessed `Frequency is in MHz.` at [114779,114799) supports its frequency
unit and differs from the original gold phrase `frequency MHz`. The strict
score keeps the original gold anchor and the manual audit records the
alternative. Both array conditions reproduced their choices in the decisive
GPU repeat. At the same context on the native CPU build, the dossier and
section scores were 22 and 18, respectively. Across the 22-label expansion
the corresponding CPU scores were 39 and 40 out of 46.

Numbered row fragments improved dossier grounding. Isolated rows supplied
anchors for only 14 positive properties. The complete containing sections
supplied all 25 anchors and included neighboring rows. With loose root layout
recovery the row, dossier and section conditions had 10, 22 and 21 witnessed
values. Exact offsets preserve ownership checks after parsing. In the 22-label
expansion the section request gave a's operand count and unit with citations
from an adjacent g row. Both answers failed the owner check. The proposal for
the ephemeris string length gave 164 even though the row prints 139, and
neither sifting by fragment ID nor the short dossier prevented this error.

The whole Revision F input exceeded the ordinary 28,160-token slot with
81,550 prompt tokens in preflight. It was submitted separately with a
98,304-token GPU slot and q8_0 key/value cache. Both the unrestricted and
three-citation instructions exhausted the 3,105-token output allowance by
repeating fragment identifiers. The server recorded zero prompt truncations.
Dossier and section controls on the same larger slot returned 22 and 20
correct witnessed properties. The long slot and quantized cache are explicit
experimental settings. Enforcing the three-citation bound with a response
schema finished in 1,252 completion tokens. It returned 11 correct values
and zero correct witnessed properties out of 25. The constrained decoder
resolved the syntax and output-length failures. The same full-document input
still produced unsupported associations.

## Scope expansion and source checks

| Corpus and design | Calls | Correct witnessed / positive targets | Prompt / completion tokens |
|---|---:|---:|---:|
| Revision F expansion, message dossiers | 22 | 40 / 46 | 18,187 / 1,975 |
| Revision F expansion, grouped sections | 3 | 40 / 46 | 8,625 / 1,939 |
| Revision F expansion, source-plan dossiers | 22 | 36 / 46 | 18,555 / 1,994 |
| OpenBMIP heartbeat and PA power, numbered dossiers | 2 | 5 / 6 | 1,149 / 304 |
| OpenBMIP heartbeat and PA power, quoted dossiers | 2 | 0 / 6 | 849 / 346 |
| OpenBMIP heartbeat and PA power, prose then formalization | 4 | 6 / 6 | 2,752 / 841 |
| OpenBMIP verified pairs, numbered dossiers | 3 | 9 / 9 | 1,710 / 392 |
| OpenBMIP verified pairs, grouped section | 1 | 8 / 9 | 1,450 / 388 |
| Synthetic reports, grouped section | 1 | 5 / 5 | 542 / 272 |

The OpenBMIP direct dossier bundled the `GPAPOWER` encoding description
into the requested braced response form. The prose pass distinguished the
braced form and its encoding, and formalization preserved both separately.
For `r`, the direct dossier proposed only B for the source's R, T and B
codes. The split component questions still lost R and sometimes cited the
worked example for the domain. The prose pass also described the example as
two integers plus an identifier, although the original field column specifies
an integer and a string. Formalization introduced additional unsupported
values for the count, type and omitted default. W's description and brace
list print the distinct `notinSync` and `notInSync` spellings. Multiple trial
conditions selected one as canonical despite the original disagreement.

A separate full-property reference for A and r included direction, ordered
field shape, required positions, source-domain witnesses, example and an
unsupported fixed-value question. None of the three granularities satisfied
either complete reference. The message dossiers missed the evidence tying
A's direction and presence to its source declaration. For r the dossier
failed the full enum and treated a printed example frequency as fixed.
Production independently verified both outgoing codecs. These checks keep
complete property sets separate from aggregate correct-property scores.

The source planner produced 18 consistent printed minimum candidates out of
26 count questions at zero model cost. The eight unmatched cases comprise
seven ordinary exact count cells and P's continuation-bound minimum. This
measures structural discovery of printed bounds. Validating their application
to the outgoing contract still requires source authority, binding and shared
rules. The source-plan context retrieval needed neither projected payload
readiness nor an experimental model answer.

For H the four witnessed array proposals all identified the same `rof`
omission spelling `1.2`. The adapter used the cited original row and matched
the exact key in the adjacent cell. The historical validator rejected that
source proposal. The candidate validator accepted it, revalidated the graph,
and published the original evidence in H's JSON. The wrong value, wrong
binding and adjacent-row witness were rejected. This reproduces the earlier
structural admission loss using a second set of model receipts. H's complete
typed mixed payload remains blocked. Other traced properties are joins to
already published declarations at the same original occurrence. Their
counterfactual production admission remains unevaluated.
Of the correctly witnessed pilot proposals, the dossier condition matched 13
properties in the completed production collection and 11 at the turn-625
boundary. The grouped section condition matched 12 and 10. The comparison
matches the original declaration occurrence and the mapped binding.

The synthetic control reached both case-sensitive projections in a separate
ordinary source-only run. It staged the original unit sentence [128,203)
and the closed enum sentence [299,377). The formalization prompts for
`Sample.X` and `sample.X` each contained only their initial declaration
sentence. The first owner published a required integer with no unit. The
second owner published an unresolved payload finding. The source also lacked
the framing needed for executable verification, and both codecs were withheld.

Four paired calls reissued those exact production questions and added one
source fragment to each augmented question. The added `Sample.X` sentence
recovered the `millikelvin` value, while the reply still cited the declaration
fragment alone. The `sample.X` sentence recovered the closed `low`/`high`
enum with the correct supplemental fragment citation. The experiment observed
both values at the proposal boundary. The original source ownership and
grounding reviews remain necessary for publication.

## Production comparison before and after the late recovery pass

The pinned release replayed the same 678-reply source-only history. To observe
intermediate state, separate copies received an exact HTTP disconnect after
turns 291, 304 and 625. Each copy began with only the original Markdown.
These are observed publication boundaries in a controlled history. The first
boundary completed source extraction and projected the catalogue before
shared framing and typed payload completion. This history includes four live
focused replies captured during the earlier mixed source-only qualification.

| Recorded turn | Projected identities | Typed semantic records | Typed parameters | Ready directional contracts | Verified scopes |
|---:|---:|---:|---:|---:|---:|
| 291 | 34 | 0 | 0 | 0 | 0 |
| 304 | 34 | 2 | 0 | 0 | 0 |
| 625 | 34 | 250 | 42 | 11 | 12 |
| 678 | 34 | 252 | 44 | 12 | 13 |

The last 53 recorded provider requests used 57,636 prompt and 3,091
completion tokens, including 30,426 cached prompt tokens and 57.1 s of recorded
model processing. They added the independently audited outgoing r enumeration
and changed r's cardinality and payload contract to include both operands.
They also admitted H's independently witnessed `specInv` parameter and
retained the printed omission spelling. The phase gained two typed fields and
one verified directional payload. r's original integer MHz operand and
R/Rx, T/Tx and B/both meanings are linked to [114755,114774), [114802,114833),
[114838,114891), [114894,114921) and [114926,114934). The external Cargo
consumer checked the exact frame and all three variants. The controlled
request cost measures the full late pass, including unresolved reviews on
other messages.

## Next engineering check

Keep the existing production review and recovery path. In the next isolated
ordinary extraction comparison, submit small numbered sections with an
explicit array response layout at the initial proposal boundary. Reuse the
existing ownership and semantic validators. In particular, test that the
scope-checked supplementary unit and enum sentences reach both the payload
proposal and its independent review. Compare call volume and correctly
admitted properties with the frozen default, including examples, contradictory
enumerations and duplicate case-sensitive owners. Retry individual affected
dossiers when grouped evidence crosses owners. The observed one-property
advantage of message dossiers and lower cost of grouped sections justify this
paired qualification. Executable verification of both valid and intentionally
unsupported directions remains the acceptance gate. The P0 continuation
merge hold still applies. [Continuation investigation](source_driven_semantic_completeness.md#current-branch-regression-investigation)

## Reproduce the measurements

Run from the repository root. The artifacts under
`../source-driven-qualification/current-branch-TU5yTxhe` retain the generated
source fragments, exact requests and replies, result JSON, baseline and
candidate binaries and logs. The weights SHA-256, server build, context and
decode settings are recorded in each run. Revision F and OpenBMIP use the
exact original UTF-8 bytes. The local Qwen3 weights were available. The
reported Devstral provider and the original user run remain unavailable.
All inference was local. Local GPU and CPU timing rows reflect different
backends and workloads.

```bash
run=$(realpath ../source-driven-qualification/current-branch-TU5yTxhe)
fixtures=tests/qualification/fixtures
name=OpenAMIP-Standard-Version-1-17-Revision-F.md
source="$run/history/inputs/document/$name"
plan="$run/history/continuation/audit.json.source-plan.json"
weights=$(cat "$run/matrix-weights.sha256")
backend=llama.cpp-b11632-62df1815b-RTX5080
out=$(mktemp -d ../source-driven-qualification/extraction-replay-XXXXXXXX)
python3 -B tests/qualification/extraction_matrix_test.py
python3 -B tests/qualification/extraction_matrix.py "$source" \
  "$fixtures/extraction-matrix-revision-f.json" "$out/array" \
  --source-plan "$plan" --replay "$run/pilot-array" \
  --backend "$backend" --weights-sha256 "$weights" --layout array \
  --modes message-dossier message-quote section-common message-two-stage
python3 -B tests/qualification/extraction_matrix_trace.py \
  "$fixtures/extraction-matrix-revision-f.json" "$out/array" "$out/stages.json" \
  --source-plan "$plan" \
  --publication pre-framing "$run/production-turn-291/document" \
  --publication before-first-payload "$run/production-turn-304/document" \
  --publication before-last-recovery "$run/production-turn-625/document" \
  --publication completed ../source-driven-qualification/post-crash-cX8szBu4/head-source-ordered/document
python3 -B tests/qualification/source_driven_call_cost.py \
  ../source-driven-qualification/post-crash-cX8szBu4/source-only-matched/receipts --turns 626 678
```

The standalone experiment matrix uses a loopback llama-server. Replace
`--replay` with `--port` for a new receipt set, preserving model weights,
backend, context, seed and output layout. The production boundary measurements
replay each prefix on a new copy of the original source. The admission trial
uses the original and candidate validators on copies of the historical master.

```bash
archive=../source-driven-qualification/resume-weaGa3iZ
receipts=../source-driven-qualification/post-crash-cX8szBu4/source-only-matched/receipts
for turn in 291 304 625; do
  python3 -B tests/qualification/replay_completion_responses.py \
    "$run/bin/aifix" "$source" "$receipts" "$out/turn-$turn" 1 "$turn" \
    --fresh --interrupt-at-end --provider-name qwen3-4b-cide \
    --cache-model Qwen3-4B-Instruct-2507-Q4_K_M-aiagents14
done
python3 -B tests/qualification/extraction_pilot_validation.py \
  "$out/array" "$archive/frozen-matched/document" "$archive/context-control" \
  "$run/bin/aifix_message_context" "$out/admission" --matrix
python3 -B tests/qualification/extraction_dossier_ablation.py \
  "$fixtures/extraction-matrix-synthetic.md" "$run/synthetic-production/receipts" \
  "$out/synthetic-dossiers" --replay "$run/synthetic-dossiers" \
  --case 16 Sample.X 128 203 --case 23 sample.X 299 377
```
