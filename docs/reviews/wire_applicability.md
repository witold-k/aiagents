# Revision F wire applicability investigation

The user directed us to treat the empty run directory as lost. The 44-entry incident is closed as unreproducible. None of the 6,367 retained manifest files examined matched both the 44 entries and ten complete contracts. Its source digest, binary, provider and original review decisions are unknown. The independent recovery below establishes one failure mechanism on preserved inputs. The older 13 → 11 contract / 101 → 98 requirement continuation remains a separate merge hold.

The reported manifest had 32 entries with unknown text applicability and 12 inapplicable entries. It contained 225 semantic records, 56 typed parameters, ten ready directional payloads and zero generated artifacts. F had a resolved selector and ready outgoing payload, with framing, payload wire syntax, applicability and dependency closure still missing from its codec requirements. No artifact reached verification. The [reported counts and F entry](wire_applicability_results.json) retain the distinction between those observations and the independent controlled histories.

## Independent input controls

Production checkout at start: `b8847b3e0aaecd6ab5fb36fa2a7843221ca9265c` on `feature/source-driven-semantic-completeness`. The unmodified existing local binaries were pinned in `target/wire-applicability-p0/baseline/bin`. Their SHA-256 digests are `c151bedf16087edd3dea9b0ec64c90d6552b46e246d5d08b0299785c4d76f6a7` (workflow) and `563cdc0447fff701b625472b1875a0a522dc57069a7cecfe9ed6b5628a4b16ac` (publisher). Their build revision is unconfirmed.

| Input | Boundary | Complete contracts | Verified scopes | Supported or unresolved typed records | Counted HTTP requests |
| --- | --- | ---: | ---: | ---: | ---: |
| Qwen 679-request control | Saved master, raw IR, compatible checkpoint independently | 12 | 13 on each | 255 on each | 0 on each |
| Historical adverse response fixture | Saved master | 2 | 0 | 76 | 0 |
| Same adverse fixture | Raw IR and compatible checkpoint independently | 2 | 0 on each | 81 on each | 0 on each |
| User-reported clean extraction | Report only | 10 | 0 | 225 | Unmeasured here |

Both controls have a supported document framing record with no separately retained framing property records. Completion reports these independently. The 13-scope control cited the original frame prose at [64164,65920) and grammar at [65920,67318). In the adverse history, shared syntax was also admitted. Both complete outgoing owners A and S lacked a local text binding after incomplete selector and applicability replies. The shared framing flag and empty property list alone cannot identify the cause of the user run. In the text scope, `canonical_identity` assesses local projected identity. The top-level canonical wire identity separately requires a selector in an established namespace.

The boundary runner records every input hash, owner, declaration role, discriminator, scope requirement and provider count in the isolated output. Raw checkpoint bytes and adjacent inputs were unchanged in both comparisons.

```sh
out=target/wire-applicability-p0
pos=target/semantic-loss-20261222/resume/gpu-final
adv=../reliable-qualification/adverse-baseline
model=Qwen3-4B-Instruct-2507-Q4_K_M-aiagents14
python3 -B tests/qualification/wire_applicability_boundaries.py "$out/baseline/bin" "$pos" "$pos/config/config.json" "$out/positive-repeat" --cache-model "$model"
python3 -B tests/qualification/wire_applicability_boundaries.py "$out/baseline/bin" "$adv" "$adv/config.json" "$out/adverse-repeat" --cache-model "$model"
```

## Controlled shared-review loss

Starting from source only, a fixture substitutes JSON `null` for the affirmative shared syntax audit in archived request 301. It uses exact archived request matches for other calls and declines unmatched proposals. The unmodified production workflow retained 12 complete payloads, four indexed families and 45 parameters, but went from 13 verified scopes to zero. The document frame remained supported. The first loss occurred at `wire:document`, where the four audit attempts returned no boolean verdict. The persisted exhaustion key was `c7c0af8b2d343409`. Completion reached its focused fixed point. No production checkpoint or semantic fact was edited. This demonstrates one causal mechanism independently of the reported user history.

The existing bounded schema repair handled malformed JSON and empty replies but skipped the literal JSON null on this boolean-only audit. The candidate runs the same independent constrained audit in that case, with the original proposal, criteria and exact cited passages. An explicit rejection retains its existing handling. Continuation reopens only a matching legacy shared attempt whose recorded issues contain a missed null verdict. Unchanged evidence and strategy continue to reuse an exhausted decision.

The new unit regression failed on the parent with zero structured retries and passed after the change. All 23 tests in the wire interpretation module passed. The checkpoint and ordinary extraction qualifications below exercise the same branch through the CLI.

The controlled candidate regenerated all 13 verified scopes on both a source-only controlled history and continuation of the preserved zero-scope checkpoint. The latter used the archived affirmative decision only for a constrained review with the same complete source passages, proposal and original criteria. Candidate offline regeneration of the damaged master, IR and checkpoint stayed at zero scopes with zero HTTP calls. Declining the new review kept all 12 payload contracts and yielded zero artifacts. An unmodified positive history matched all 679 request bodies in order.

## Extraction locator boundary

The duplicate-field report gives no evidence that the two segment IDs agreed. On a synthetic input, a repeated identical ID caused the strict parser to reject the interpretation and the recovery path to lose the original segment. Conflicting IDs must continue to have no recovery locator. The correction retains the rejection and uses an unambiguous repeated ID only to select original source text for the existing bounded verbatim review. An unknown ID cannot select a source segment. A second failing-before regression found that a malformed quote in the recovery response discarded valid siblings. Each of the first 24 selections is now decoded strictly and checked against its own source segment. The existing limit and deduplication are unchanged. Both tests passed with the correction. No duplicate locator appeared in the retained complete JSON replies examined from the positive and adverse controls. The effect on the reported 13 rejections remains unmeasured.

## Reproducible checkpoint and loss ledger

[Measured results](wire_applicability_results.json) include exact source, checkpoint, saved IR, master, generated manifest and binary SHA-256 values. The [compressed owner-level traces](wire_applicability_traces.json.xz) include admitted facts, original declaration and selector evidence, local and shared review attempts, missing requirements, excluded owners and verified scopes. The trace tool checks cited evidence against the original UTF-8 bytes.

The independent control used the archived Revision F Markdown and had 34 entries. The user file digest remains unavailable. Withholding the shared audit left **32 applicability-unknown and two inapplicable**. Twelve of the 32 had complete outgoing payloads. The other 20 had an independent payload obstacle. Continuation independently verified text codecs for A, B, E, F, G, K, M, P, S, a, c and r. Lowercase a also regained its wire scope. The native continuation took the total typed semantic records from 220 to 255 while all 12 payload contracts remained complete. All supported facts and all 52 Cargo package files then matched the healthy positive control exactly. For F, declaration `declaration:70212` retained its selector cell and header; its operative and payload records cited `evidence:70204:70764` throughout. The unsupported shared syntax prevented the local binding from being considered. No provider-independent run could supply the missing review.

| Controlled comparison | Preserved loss | Successful continuation | Delta |
| --- | ---: | ---: | ---: |
| Projected entries / complete directional payloads | 34 / 12 | 34 / 12 | 0 / 0 |
| Verified message identities / scopes | 0 / 0 | 12 / 13 | +12 / +13 |
| Verified Rust artifacts / verification failures | 0 / 0 | 13 / 0 | +13 / 0 |
| Typed parameters / indexed families | 45 / 4 | 45 / 4 | 0 / 0 |

The [portable fixture](../../tests/qualification/fixtures/wire-applicability-continuation.tar.xz) includes the untouched completed loss checkpoint, adjacent sidecars, source and both controlled response histories. Its SHA-256 is `88f3cddf9de2a25061e9f3468c5ff717b9d0e9b44398b68521954b5d4a4c7ab1`. Rebuilding checkout `b8847b3` with the locked dependencies and replaying the source-only 663 requests reproduced zero scopes. The candidate matched the continuation's 49 requests in order and regenerated 13 scopes. The original fixture run had 24 exact archived requests and 25 local fixture replies, including the structured verdict for the identical archived proposal. Replaying a receipt still makes a local HTTP request. The separate offline tests used the counting provider and recorded zero HTTP requests.

```sh
out=$(mktemp -d "$PWD/target/wire-review-XXXXXXXX")
tar -xJf tests/qualification/fixtures/wire-applicability-continuation.tar.xz -C "$out"
model=Qwen3-4B-Instruct-2507-Q4_K_M-aiagents14
python3 -B tests/qualification/replay_completion_responses.py target/release/aifix "$out"/document/*.md "$out/continuation/receipts" "$out/recovered" 1 49 --cache-model "$model" --audit-cache-from "$out"
python3 -B tests/qualification/wire_applicability_trace.py "$out/recovered" "$out/owners.json"
```

Interrupting before request 29 persisted a provider interruption. Resuming the isolated copy recovered 13 scopes. A declined verdict and its unchanged repeat stayed at zero. The declined and successful repeats both retained their respective shared decision and performed 24 unrelated diagnostic requests. The positive ordinary invocation matched all 679 original requests without a changed request.

The three accessible older raw IR inputs retained exactly the same published master files and Cargo packages. The matched historical 107-case consumer passed. Applying that consumer directly to the later 13-scope history exposed the pre-existing B/P accessor differences between the historical IR and the later extraction. The later recovered package exactly matches its own positive control. All 19 checkpoint pairs made zero HTTP requests. All 40 saved master cases matched (38 admitted and two expected rejections). The generated 13-module Cargo crate passed independent relocation, formatting, checking, Clippy, debug/release tests and doctests. `CLEAN REQUIRED: NO` for these boundaries.

## Case-sensitive fixture

Two operative empty requests use the same grammar and distinct selectors, `ReadV2` and `readV2`. Both have complete outgoing contracts before review. Source-only replay on the rebuilt baseline consumed 24 fixture responses and produced zero modules. On the candidate both outcomes consumed 28 responses. A supported shared audit yielded two verified codecs. An explicit negative yielded zero. An external Cargo consumer checks canonical LF bytes for each selector, successful decoding, rejection of the other selector, unexpected fields and missing termination.

```sh
python3 -B tests/qualification/wire_applicability_gauge.py target/release/aifix target/gauge-comparison --baseline target/wire-applicability-p0/baseline/source-bin/aifix
```

The owner ledger also joins exact extraction source rows to their original catalogue entries, scoped assertions, staging and review dispositions, and source-plan table/header/role witnesses. For F the complete 560-byte declaration occurs in the controlled extraction at turns 161, 184 and 322–330. Both original shared framing excerpts occur in turn 301, SHA-256 `432c74ceb36e267606067931521e775069e763fa3d4c18e38723530a5f1d351d`. The substituted null reply has SHA-256 `52f0f269442c3c50f74c2c4fd5acc897ccdc7bead0755aafc16d9cb8a14ba45b`. Receipt links count full literal passages inside the decoded request. Partial excerpts and semantic paraphrases fall outside that count. Their presence and the subsequent review verdict are recorded independently.

A bounded search of four archived qualification roots found 76 distinct completed checkpoints with both a batch manifest and a shared-wire attempt or review. Every one admitted the selector-first layout and the comment rule. None supported the separate hypothesis that rejection of a partial layout caused the reported clean failure.

The same fixture also isolates locator recovery with a healthy shared review on both revisions. The primary reply contains three duplicate-field assertions (identical original locator, conflicting locators and identical unknown locator), alongside two valid declarations. The original marks all three malformed and selects no recovery passage. The candidate also retains all three rejections. Its one recovery request contains only original segment S16. A malformed response sibling and a fabricated quote are discarded; the exact 94-byte sentence at offset 534 reaches the IR as an unscoped staged assertion. Both revisions generate two verified scopes and both consumers pass. The receipts distinguish the baseline's 27 calls from the candidate's 30, which include subsequent independent assessment.

## Local-model qualification

Two independent source-only invocations used the same archived Markdown, Qwen3-4B-Instruct-2507-Q4_K_M.gguf (SHA-256 `3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597`), CIDE llama-server, RTX 5080, context 28,160 and seed 42. The ordinary CLI owned the backend. A loopback recorder captured the requests and replies on port 19875. The baseline used the pinned pre-change executable. The rebuilt starting revision and candidate also independently replayed every one of the baseline's 673 exact requests. Devstral and the reported user's configuration were unavailable.

| Input and mode | Actual local model calls | Full prompt / output tokens | Model formalization calls (interpret / review) | Contracts / scopes | Receipt window |
| --- | ---: | ---: | ---: | ---: | ---: |
| Baseline source only | 673 | 767,663 / 146,313 | 170 / 212 | 12 / 13 | 908.5 s |
| Candidate source only | 673 | 767,663 / 146,313 | 170 / 212 | 12 / 13 | 858.6 s |
| Candidate ordinary continuation from preserved controlled loss | 48 | 49,111 / 8,896 | 12 / 12 | 12 / 13 (+0 / +13) | 52.2 s |
| Candidate ordinary repeat from live recovery | 24 | 28,861 / 7,534 | 0 / 0 | 12 / 13 (= / =) | 37.3 s |

Both fresh runs produced identical request bodies and identical model answer texts, 255 typed records, 45 parameters, four indexed families, 34 projected identities and 31 operative entries. Their 52 Cargo package files and all supported semantic records agree exactly. Recorded timing and response-envelope identifiers vary. The two fresh runs each had 44 formalization cache hits. On the preserved controlled failure, the genuine model supplied an affirmative shared verdict at request 28 of 48 under the original provider/cache identity. All supported facts and Cargo package files matched the healthy archived reference. The unchanged native repeat performed only diagnostics and preserved every supported fact and package file.

The [native measurements](wire_applicability_native_results.json.xz) include exact checkpoint/IR/master hashes, per-instruction calls and token totals, elapsed receipt intervals, evaluated versus full prompt tokens, per-stage attempts and signed deltas. The [native source traces](wire_applicability_native_traces.json.xz) link each owner to its source and review. All four native runs, their receipts, original binaries, configuration, strict replay results and the measurement script are preserved at `../source-driven-qualification/wire-applicability-20261222`. Its 4,169-file hash inventory has SHA-256 `b09f65fae5a422d372892f56a3a2a1171d3e5edc914fb17084a04f7350982950`.
