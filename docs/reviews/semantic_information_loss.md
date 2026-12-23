# Semantic information loss in the Revision F individual workflow

This review records the initial 678-to-679-request comparison. The subsequent [field-condition investigation](semantic_field_conditions.md) compares that 679-request control with a 682-request candidate and records a separate native comparison. Both stages preserve 13 verified scopes.

The candidate recovered four source-backed records in the JSON master. R controls q’s reporting interval when `reportingInterval` is supplied. W’s named `time` field measures seconds since the GPS epoch. Lowercase w now publishes the independently qualified optional `leapNotify` field and the four literal descriptions. The candidate retains all 12 complete directional contracts and all 13 independently verified scopes across 12 identities. R, q, W and w still have open payload requirements. The P0 continuation regression remains a merge hold.

## Matched inputs and results

The starting branch revision was `da13a8244fd5284729dbc3b1cad8e95a7fbb031d`. The retained baseline release at production source revision `bc4d8e2` has SHA-256 `ca8676a1172124e83f4465dfcd647f00daa8d07e7d7e2e7104233e07d60a0173`. The candidate release has SHA-256 `615c7aa5b16c0c22f246b9a3a583da735021f9b36b6880d06942856730b80dd1`. Every run starts with the same 165,101 source bytes, SHA-256 `03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81`, and the ordinary individual workflow. The structural-only release `ad7948a7ebf570a2adeaec8a9f4e04f1b7c167778628e590afc07e74bba94ed9` replayed the same 678 ordered request bodies as the baseline. The candidate uses 677 of those recorded requests and two new GPU calls under the same Qwen model and CIDE backend. All 679 candidate request/response pairs replayed in order with zero live calls. The [machine-readable results](semantic_information_loss_results.json) record the input and replay hashes.

| Measure | Baseline | Final | Delta |
| --- | ---: | ---: | ---: |
| Projected / operative outgoing identities | 34 / 31 | 34 / 31 | = |
| Source inventory occurrences | 119 | 119 | = |
| Complete directional payload contracts | 12 | 12 | = |
| Independently verified identities / scopes | 12 / 13 | 12 / 13 | = |
| Typed semantic / parameter records | 252 / 44 | 255 / 45 | +3 / +1 |
| Derived period-control relationships | 3 | 4 | +1 |
| Derived configuration / immediate-response relationships | 1 / 1 | 1 / 1 | = |
| Unresolved / conflicting findings | 54 / 1 | 53 / 1 | −1 / = |
| Indexed families / verification failures | 4 / 0 | 4 / 0 | = |
| Original archived requests matched / live calls | 678 / 0 | 677 / 2 | −1 / +2 |
| All full prompt / completion tokens | 766,634 / 146,517 | 768,938 / 146,525 | +2,304 / +8 |
| Resolved / unresolved / missing operative requirements | 104 / 19 / 1 | 104 / 19 / 1 | = |
| Verified Rust artifacts / crate files byte-identical | 13 / 52 | 13 / 50 | = / −2 |

## Source-first trace

The [reference inventory](../../tests/qualification/fixtures/semantic-loss-revision-f.json) adds 29 properties and 40 distinct source witnesses across 12 of the 34 projected owners, plus shared prose. The other 22 projected owners were outside this reference. The earlier qualification’s 71 witnesses and 28 proposal targets have separate denominators. A document-wide denominator for normative fields and clauses remains unmeasured. The ledger stores each property’s case-sensitive identity, direction, occurrence and condition. It joins observed requests and replies, staged assertions, review decisions and the final record and original source witnesses. It records an unknown stage where a decision cannot be attributed from the retained data.

| Earliest observed loss in this sample | Baseline | Final | Delta |
| --- | ---: | ---: | ---: |
| Source inventory | 4 | 4 | = |
| Proposal context | 5 | 5 | = |
| Raw proposal | 10 | 10 | = |
| Parsed reference staging | 1 | 1 | = |
| Admission | 3 | 1 | −2 |

The published outcomes went from 7 to 11 retained or recovered properties, including T’s two already recovered operands. Both histories have two divergent properties, four unknown outcomes and one correctly excluded scenario interpretation. On the bounded reference, proposals contain the required source witnesses for 14 properties. Independent review context contains the required witnesses for five properties and omits them for two. Two raw proposals are counted as correct and eight as divergent. The remaining cases include unknown or inapplicable boundaries. W’s unit and the typed w field retain their original proposal-context losses because subsequent paths recover those facts. The snapshots agree on every baseline supported fact, including its value, witnesses and prerequisites.

| Owner | Observed boundary and remaining work |
| --- | --- |
| R / q | The q cell joins `information.The reporting interval` without a space. The old clause splitter skipped the interval rule even though exact operative identities and R’s `[82826,82844)` field placeholder were available. The final splitter recognizes the existing rule opener at that boundary, keeps the original q cell and both declaration witnesses, and revalidates the structural edge in the JSON reader. The omission in `[83027,83090)` calls for one q reply. The later field-condition investigation establishes this behavior and a separate documented unit. The fully typed interval remains open. Review 177 applies to the MEO scenario at byte 145385. |
| W | Proposal 436 and aggregate review 439 omit the GPS time row `[87375,87467)`. The accepted repeat-interval field survives. The scoped publication checks the `time=` cell and its measurement at `[87383,87434)` and `[87452,87457)`. The source qualifies the interval at `[86707,86751)` and repeats the non-integer note in both W and w. In W the note at `[86842,86892)` starts in the continuation of the positional interval, before the named GPS row. In w the note at `[121975,122025)` follows the explicitly floating-point positional GPS time at `[121387,121448)`. The bound proposal at 695 and audit at 696 admitted an integer-only W key without resolving which qualifications apply. Its typed value domain stays open. |
| C / c | Replies 5 and 24 reverse the controller and cite the source clause. Both staged reference lists are empty. No operative relationship request was constructed. Preserve c’s fifth field in Hertz and its zero-on-omission rule while resolving the C declaration’s exact target and qualifier. |
| Shared prose | Four selected claims in `[65070,65641)` lie outside the source-plan occurrence inventory. Individual passages reach some proposal and review contexts. Review 275 classifies the paragraph as a current rule. Turns 616–618 show the rule reaching the scoped M operand review, which requires `txMuteState`. The later receiver rule at `[150788,151230)` covers unknown message types, trailing extra operands, short received messages and defaults for missing newer parameters. This is separate evidence from the sender rules about mandatory beginning and middle slots. Applicability to other exact bindings remains open. |
| H | `rof`’s printed omission spelling `1.2` and `rxDevice`’s printed `1` survive. Proposal 336 declares a complete result without the seven-value roll-off domain or the receiver selection dependency. Qualify numeric values, printed spellings and selected receiver applicability separately. |
| I | Proposal 343 puts named `modemSwRev` at position 2 and treats the vendor namespace as a single named property. The admitted `modemSerialNo` survives. Exact software-revision binding and the open namespace remain incomplete. |
| w | The four printed `leapNotify` literals and descriptions survive with the optional key confirmed by the focused independent audit. A subsequent cardinality response proposed making it required. The workflow rejected that repair and retained the optional field. The positional payload remains incomplete. The W and w source spellings are case-sensitive and independently owned. |
| T | The initial proposal makes two required operands optional. The counted-prefix review at turn 419 independently confirms both MHz positions, which survive in JSON. The named device selection remains open. |
| F / s and Y / y | F’s immediate trigger disappears from the raw s statement. The named Y reply predicate is present in reply 13 but the normative declaration stages no reference. The corresponding configuration, event-triggered and asynchronous cases remain distinct. The y `1(minimum)` row is still recorded as an unsupported closed maximum of one. |
| P | Receipt 377 puts both primary polarization names at position 0. Both matched histories publish the same first-operand accessor `tx_polarization()`, even though the source prints Rx before Tx. The independently checked wire order and typed API are byte-identical. An evidence-backed naming correction needs its own API qualification. |

## Focused review experiment

The scheduling prototype let named binding witnesses from owned continuation cells reach targeted proposals and independent review. This fresh controlled run reused 678 exact request bodies, issued 35 new calls on the local Qwen GGUF, and produced five additional typed parameters. W’s time proposals at turns 682 and 695 and review at 696 all contained the GPS row, optional header and fractional-time qualification. The review accepted an integer-only field. It also accepted a closed R `regulatoryRegime` enumeration despite the explicitly nonexhaustive list, and a required w `leapNotify` despite its optional-key context. The experiment’s checkpoint and receipts are retained under `target/semantic-loss-20261222/candidate`. Its scheduling change is excluded from the final candidate. The published W fact now preserves the exact measurement and binding witnesses without making a typed-domain decision.

The local experiment used GGUF SHA-256 `3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597` and the workspace CIDE `llama-server` build `62df1815b`. The original Devstral model for the P0 run was unavailable in the qualification inputs. The earlier five assisted relationship probes remain diagnostic, with 7,486 prompt tokens, 1,017 completion tokens and zero additions to their publication.

## Continuation after interruption

The original P0 pair remains unavailable. The 51 newer generation manifests in the interrupted qualification directory include zero exact matches and zero runs with both nine verified scopes and 45 typed parameters. The earlier 3,281-manifest search and exact resume criteria are recorded in the [continuation review](source_driven_semantic_completeness.md#current-branch-regression-investigation).

The C declaration names lowercase `c` as its reporting-rate controller. The lowercase declaration describes a fifth integer field in Hertz, then identifies the requested estimates with the same lowercase `c` spelling. The zero and omission text also uses lowercase `c`. Both declarations are operative. Windows 5 and 24 quote the controlling clause, reverse the controlling role in their replies and stage no reference. The earlier relationship review mixed the two endpoint roles. Two assisted CPU checks used the original review and a second request with the exact continuation cell. The source addition did not resolve the direction. The second answer returned a supported verdict with a reversed predicate, an ambiguous report identity and incomplete citations. Its 1,585 prompt and 604 completion tokens yielded zero admissible additions. The first request used 1,440 prompt and 328 completion tokens. Uppercase C's payload and codec remain blocked.

Archived receipt 495 contains all six original witnesses for the optional `w.leapNotify` key, including its presence heading, wire alternatives and four descriptions. The existing independent audit rejected that supported proposal. The focused audit asks the reviewer to check the binding, sender presence and exact case for the new field while considering applicable conditions and conflicts. The original CIDE build `62df1815b` reproduced the archived rejection and accepted the focused audit. Both prompts rejected controls with required presence and a case mutation. The CPU build `42db93ea2` accepted the supported proposal under both prompts and rejected the same controls. These assisted comparisons used the same original context, temperature and response limit across the two prompts on each backend.

| Assisted verdict | Archived prompt on original GPU build | Focused prompt on original GPU build | Both prompts on CPU build |
| --- | --- | --- | --- |
| Original optional field | Rejected | Accepted | Accepted |
| Required-field control | Rejected | Rejected | Rejected |
| Wrong-case literal control | Rejected | Rejected | Rejected |
| Full prompt / completion tokens per request | 1,617 / 7 | 1,657 / 7 | 1,617 or 1,657 / 7 |

The exact archived replay with only the source-meaning change published the four `w.leapNotify` descriptions from their owned cells at `[123275,123407)`, `[123545,123637)`, `[123655,123751)` and `[123769,123880)`. The new structural record depends on the existing exact wire-domain record. The validator withholds the corresponding descriptions in uppercase W where the source spellings disagree. A named field's descriptions can survive while the field and the payload are still awaiting independent qualification.

The ledger checks the recorded named-enumeration audit against its raw response and checkpoint decision. A comparison reports material record changes even when both histories have the same disposition.

The two new requests in the candidate run used 3,921 prompt and 15 completion tokens. The first independently admitted the field. The second proposed required presence and yielded no admitted change. Interrupting just before the first review left a provider-interruption checkpoint. Resuming that copy replayed 200 requests and performed 24 live diagnostic reviews. It admitted the field and reproduced 89 of 89 active publication files. An ordinary repeat from the completed candidate performed 24 live diagnostic reviews and also reproduced 89 of 89 active publication files. Those two invocations encountered the same next diagnostic batch of 12 assertion verification and 12 semantic relation requests. Continuing from that completed repeat considered 24 different diagnostic requests while preserving all 89 active files. That sequence shows continued diagnostic coverage across later invocations.

The generated Cargo source and persistent tests are byte-identical across the matched runs. The two changed package files are `README.md` and `generation.json`, which record the updated generation context. The candidate removes one resolved source diagnostic for w while retaining the separate incomplete payload finding.

| Qualification | Measured result |
| --- | --- |
| Rust debug / release repository tests | 975 / 975 passed, zero failures |
| Rust formatting and strict Clippy | Passed in debug and release |
| Python qualification tests | 16 passed, zero failures |
| Saved compatible checkpoints | 19 matched, zero provider requests, seven gained the meanings record |
| Saved JSON master matrix | 38 admitted and two expected invalid, zero changed package files |
| Ordinary modes and standalone JSON generation | 12 checks, zero provider requests, schema 35 rejected without mutation |
| Published Cargo crate | 13 verified modules, 132 debug/release test or doctest executions |
| Historical path-dependency consumer | 107 passed, including the saved OpenBMIP crate with 40 verified scopes and three wire pairs |
| Source validation controls | Original IR accepted. Mutation of a meaning and removal of its exact witness rejected |

## Request costs

The original ledger uses mutually exclusive prompt classes. Exact duplicate bodies occur 17 times in both the original and candidate request histories. The receipts alone leave the avoidability of those requests unresolved. Three recovered records derive directly from source. The optional typed field used the focused audit above.

| Recorded prompt class | Requests | Full prompt tokens | Completion tokens |
| --- | ---: | ---: | ---: |
| Window extraction | 34 | 120,760 | 69,483 |
| Individual payload proposals including repeats | 41 | 47,694 | 11,201 |
| Identified field or payload reviews | 113 | 76,931 | 475 |
| Identified focused recovery proposals | 17 | 24,015 | 1,891 |
| Other workflow prompts | 473 | 497,234 | 63,467 |

## Reproduction

Run this historical comparison from an isolated checkout of the pre-field revision `5e53724` with the archived inputs available. Its release supports the 679-request history. Use the field-condition review for the current 682-request comparison. `CLEAN REQUIRED: YES` for a new initial-extraction or changed-request comparison. `CLEAN REQUIRED: NO` for compatible checkpoint continuation, saved IR and standalone JSON. The local GPU server uses the original model and CIDE backend. The completed candidate receipts can also be replayed directly without a server.

```bash
prior=../source-driven-qualification/hybrid-jNmWUyu
history=../source-driven-qualification/post-crash-cX8szBu4/source-only-matched/receipts
source=$(find "$prior/final-authority-individual/document" -maxdepth 1 -name '*.md')
reference=tests/qualification/fixtures/semantic-loss-revision-f.json
out=target/semantic-loss-reproduction
recorded=target/semantic-loss-20261222/resume/gpu-final/receipts
mkdir -p "$out"
just build-release
python3 -B tests/qualification/replay_completion_responses.py "$prior/final-authority-bin/aifix" "$source" "$history" "$out/baseline" 1 678 --cache-model Qwen3-4B-Instruct-2507-Q4_K_M-aiagents14 --fresh
python3 -B tests/qualification/replay_completion_responses.py target/release/aifix "$source" "$recorded" "$out/candidate" 1 679 --cache-model Qwen3-4B-Instruct-2507-Q4_K_M-aiagents14 --fresh
python3 -B tests/qualification/semantic_loss_ledger.py "$reference" "$out/baseline" "$history" "$out/baseline-ledger.json"
python3 -B tests/qualification/semantic_loss_ledger.py "$reference" "$out/candidate" "$recorded" "$out/candidate-ledger.json" --previous "$out/baseline-ledger.json"
```

For a new controlled GPU comparison, start the retained server on loopback. Run the replay driver against `"$history"` for turns 1 through 678 with `--local-comparison-port 19348`. The driver copies exact matches from the original history and preserves every changed request and live response in the new output directory.

```bash
export PATH="/opt/cide/native/wrapper/bin:$PWD/../cide/tmp/cide-release/v0.13/x86_64-unknown-linux-gnu/wrapper/bin:$PATH"
llama-server -m "$prior/model/Qwen3-4B-Instruct-2507-Q4_K_M.gguf" --host 127.0.0.1 --port 19348 -ngl 99 -c 28160 -t 5 -tb 5 -np 1 -b 1024 -ub 256 --timeout 600
```

## Owned field and condition follow-up

The [additional source trace](semantic_field_conditions_source.json.xz) covers nine properties in the 679-request individual history. The W interval cell explicitly qualifies its integer declaration with high-rate operation at [86707,86824). Request 436 proposed an unconditional integer in seconds. Its named `time=` row separately states a GPS epoch measurement at [87383,87434). The capability paragraph occurs twice, once within W and once within w. A repeat of the same words does not establish that W's named clock is its repeat interval.

For lowercase w, the full original type column includes `float time (GPS seconds) time in seconds since the GPS epoch.` at [121387,121448). This exact fragment reached 19 recorded contexts. Source-only proposal 494 returned ten fields, including position 3, decimal, seconds, required. The review loop accepts at most eight fields per proposal and reviewed none of the ten. The raw proposal's required presence also omits a qualification. The original says that the time is mandatory for Doppler compensation and that omitting it also omits later values. Separate positional requests 636, 651, 662 and 668 cited the count cell as their evidence; all four stopped before independent review with `positional_qualification_without_source_witness`. The latter three confused the selected field with the first field or the whole printed column. The optional leap notification was separately recovered at request 495. No full w parameter or contract is justified by those failed proposals.

The sender omission sentence is present in 23 decoded contexts, the distinct short-message receiver sentence in six. The R interval-unit and one-off omission clauses each occur in six. These are counts of literal source passages. The additional trace records their exact span, request/reply digests and review instructions.

A bounded native diagnostic submitted the first eight fields of reply 494 to independent field review with the complete w positional context. The Qwen reviewer accepted the location-valid flag and rejected the remaining seven, including the unconditional timestamp. This diagnostic authorized no production record. The candidate now passes individually grounded, unambiguous draft positions within the printed count and existing eight-field budget through the existing positional validator and a scoped independent review. It keeps the aggregate open. The unrelated ten-field regression first failed with zero independent reviews, then passed with the supported length retained and the unsupported conditional delay withheld. The matched source workflow and the later native comparison both qualified this change.

The source-only wide-draft comparison matched 677 original requests and issued five new local Qwen requests. Four checked counted positions. Request 495 accepted w's required position-zero validity flag with exact numeric values 0 and 1, citing the operative row and original typed column. Requests 496–498 rejected the three unconditional coordinate/time proposals. The fifth new request concerned refinement. No complete payload or executable scope was added: 45 → 46 typed parameters, 255 → 256 typed records, 12 contracts and 13 verified scopes. The unqualified timestamp remains withheld.

A separate structural property can represent the timestamp's printed unit without assigning a complete field type or universal presence. In a declaration-owned, counted operand column, an exact repeated label, reference and time unit must agree between its short parenthetical notation and expanded epoch definition. Conditional wording, different units or labels, examples, repeated labels and dangling qualifications fail closed. The JSON reader rechecks the original column and count witnesses. The generic catalogue regression failed on the parent with the field-unit record absent. The positive and ambiguity tests now pass. The 682-request replay below qualified this record at the source, IR and master boundaries.

The w timestamp's source unit now survives strict replay of all 682 wide-draft requests. The record cites the count cell [121211,121222) and the original operand definition [121243,121789); supported property count increases by one while the conditional typed timestamp and whole payload remain open.

R's named interval exposed another first loss. The original follow-up cell begins with the name of the measure, then says what happens if “this parameter” is omitted. Retrieval recognized that phrase only at the beginning of a cell. On immediately following rows the candidate matches the named caption's final noun in its own column and retrieves the qualifying cell. A conditional-response record requires the report's independently bound interval relationship, an exact key, the request's explicit report selector and omission clause, and a second matching actor/selector/single-response clause from the key's own context. The saved reader reconstructs the same proof. IR schema 18 identifies documents containing this fact. Earlier schemas and the extraction checkpoint format are unchanged. The new record does not imply a typed interval, default interval or unconditional reply.

The local assisted reviewer accepted the actual R/q omission observation and rejected the interval relationship alone. It also incorrectly affirmed an uppercase Q mutation. The production check requires exact original selector identity. The synthetic regression failed on the parent with four records instead of five. It now distinguishes the confirmed condition from wrong-case endpoints, changed multiplicity, wrong key spelling, a different actor, an unrelated continuation and an example. The field-condition investigation subsequently qualified this record against the historical and native Revision F runs.

The four Revision F additions now pass the ordinary source-only workflow and ordered replay of 682 exact requests. The final JSON contains 259 semantic records and 46 typed parameters, compared with 255 and 45 on the matched 679-request control. R's exact key also carries its documented measurement of seconds, corroborated by the caption, the printed wire placeholder, and the matching noun in the immediately following column cell. The new rules leave R, W, w and C without codecs. All 12 complete contracts and all 13 verified scopes remain.

The [field qualification](../../tests/qualification/semantic_field_conditions.py) compares the actual record sets, independently checks the four exact facts against both publications and the original source bytes, and exercises the public Rust API from an external Cargo project. The five altered IR cases are rejected, including a changed epoch, changed key case, swapped response, missing omission witness and missing timestamp column. The three external Cargo tests distinguish M's required outgoing key from short received M, A's required outgoing position from F's optional time, and c's defaulted fifth field from uppercase C. All 50 implementation, test and other stable package files match. Only the package README and generation provenance changed.

The original 29-property reference can now be reapplied after a workflow inserts or removes provider calls. The ledger aligns each cited turn by exact request bytes and answer text. Within a group of duplicates it requires equal multiplicity and uses occurrence order. Missing, changed or ambiguously repeated work requires new measurement. The updated original 29-property comparison finds two improved R properties and no regressions. On this reference the final dispositions are seven retained, six recovered, nine unresolved, four unknown, two divergent and one correct rejection. This denominator excludes the two newly studied positional w properties.
