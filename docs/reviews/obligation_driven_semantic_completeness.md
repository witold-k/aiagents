# Obligation-driven semantic completeness

## Regression investigation

The comparison starts at merged master `3fd740fa`. A saved master exercises lowering and verification, a saved graph additionally exercises publication, and a checkpoint with recorded HTTP requests and replies exercises autonomous completion. A clean extraction changes the input at all three boundaries and cannot by itself locate a regression.

| Boundary | Matched inputs | Result before changes |
| --- | --- | --- |
| Master to verified Rust | 40 archived snapshot closures, qualified typed release versus merged master | 38 valid masters, including 29 with a verified crate and 9 with no publishable scope. Both releases rejected the same 2 inconsistent witnesses. All 40 agreed. |
| Semantic IR and original source to master | Historical OpenAMIP, historical OpenBMIP and portable matched OpenAMIP, across the archived adaptive release, typed development baseline and merged master | Every published master file was byte-identical across versions. Verified scopes respectively 8/9/9, 40/40/40 and 10/10/10. |
| Compatible checkpoint through completion and publication | Independent copies of the portable base checkpoint, original source, and 182 archived request/reply pairs | Adaptive and merged releases made exactly the recorded requests in order. Both produced the same 223-record IR, including four time quantities, four indexed families and ten verified message codecs. |

The matched checks found no deterministic loss of the lowercase interval, time tuple or indexed families at the typed-generator transition. This result is limited to the available inputs and recorded decisions. The user's seven-identity run (A, E, F, G, K, M, S) remains a separate observation. None of the 1,077 batch reports located during the search had that verified identity set.

The partial-contract failure localizes to source validation. The complete-envelope prerequisite on decimal field discovery first appears in `6e10320`, before typed generation. The same milestone introduced focused scheduling limited to named fields. The concrete indexed member consistency guard dates to `5066a0c`. The extra historical OpenAMIP scope at the typed boundary is the periodic wire behavior for lowercase a. All eight earlier scopes remained verified. A bisect of generator output would therefore have no failing endpoint on these inputs. Holding inconsistent members is necessary for correctness. Reviewed reconciliation and independent property recovery belong in completion, before publication.

### Reproducing ordered replay

Use the source next to the original portable base checkpoint. The tool copies the source, checkpoint and sidecars into a fresh output directory. It compares each full HTTP request with its recorded request before serving the recorded response. An unexpected, skipped or unused request fails qualification. The original files stay untouched.

```sh
cargo run --locked --bin aifix_qualify -- replay \
  /path/to/qualified/aifix /path/to/base/OpenAMIP-Standard-Version-1-17-Revision-F.md \
  /path/to/archived/responses /new/output/directory 3974 4155 \
  --cache-model Qwen3-4B-Instruct-2507-Q4_K_M-aiagents14
```

The source SHA-256 was `03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81`, the checkpoint SHA-256 was `c66d9f2c5638023d8af34e32a2b1957b2a4060e7762dca4356a96b0493842851`, and the merged executable SHA-256 was `901d6a07a038a8eeb57cc92a440658c699757458cd05050bd27e801f4b182069`. Each replay emits the executable, source and sidecar hashes and request counts in result.json. The baseline outputs, including every individual snapshot result and closure fingerprint, are retained in the workspace under obligation-qualification/baseline.

## Matched model-backed methodology

The search also found 239 different primary checkpoint digests. Sixteen compatible, completed extractions of the exact source had sufficiently detailed saved reviews for the targeted field inventory. All sixteen already contained both frequency and both polarization families. The exact seven-identity checkpoint and its published master were unavailable. Its reported 213 records, 43 parameters, zero indexed families, zero time quantities and 327 formalization calls describe the user's run only.

A fresh production extraction on merged master produced nine verified codecs. Its primary checkpoint SHA-256 was `372af07586e5fa20c210cf41afcb4cc67999b6012e96918732010247f1f40a52`. The control and candidate continuations started from separate byte-identical copies of that checkpoint, original source, grounding and region sidecars. The label used for cached model decisions was `Qwen3-4B-Instruct-2507-Q4_K_M-aiagents14`. Local inference used Qwen3-4B-Instruct-2507-Q4_K_M, SHA-256 `3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597`. The provider configuration SHA-256 was `5008fc3049b4c61afdada3ef66992156db3594e624056d5eaf43a362d8844970`. The source and inference budgets were held constant. No checkpoint was migrated.

Two intermediate experiments replayed unchanged diagnostics to isolate disputed row interpretations. One reviewer classified the row as operative but returned its descriptive title. A second chose that title when asked to select the wire field. Both proposals were withheld. After independent row-role review, a comparison with an original fenced transcript distinguished the transmitted token. The production comparison uses live provider replies. A separate clean extraction on the implementation at `6b14aff` also verified all eleven message identities in 899.9 seconds. Subsequent refinements retained additional partial fields and source witnesses. The clean and matched results are recorded separately.

## Changes to validation and scheduling

- **Field validation before assembly.** Source checks enumerate uniquely owned positional or keyed parameter records even if the payload envelope is missing. Ambiguous positions and parameters belonging to alternative layouts are withheld from tuple-wide inference. Time quantities carry pointers to the parameter and the exact quantity clause. Unit and omission repairs retain existing evidence, modify only supported fields and rebuild the envelope evidence when an envelope exists.
- **Partial proposals.** A counted positional declaration can yield a single bound field. A separately printed ordinal, numeric type, omission clause and unit can establish a final optional operand. A numbered proposal with an unknown locator, an ungrounded unit or an out-of-scope claim fails before independent review. Earlier admitted fields survive a rejected whole-layout review. A complete contract still requires its own compatible cardinality, field set, reviewed composition and wire policy.
- **Work selection.** Source gaps and existing formalization offers produce per-entity, per-property work. Strategies cover declaration authority, discriminator and text-wire binding, positions, units, defaults, named domains and presence, alternatives, indexed families and assembly. Shared framing and wire work retains priority. A focused identity yields after an inference-bearing strategy. Within comparable priorities the scheduler selects less-served identities. A scan that finds no admissible operation is remembered without consuming a provider call.
- **Dependencies and termination.** Work identities include the case-sensitive entity, strategy and binding. Change detection includes the relevant source cells, applicable formalization material, prerequisite closure and established relationship endpoints. The checkpoint stores attempts and outcomes. `completion.message_outcomes[entity].focused_property_work` reports individual obligations, source IDs, attempts and dependency fingerprints. `termination.classification` distinguishes resolution, exhausted strategies, unavailable evidence, unsupported representation, conflicting source evidence, provider interruption and an explicit budget. A mixture of exhausted strategies and blockers is reported as a strategy fixed point with separate blocker counts. This describes the implemented recovery strategies and visible evidence.
- **Indexed families.** An explicit open-domain clause and exact prefix/separator are required. The smallest displayed example alone cannot admit an open family or a maximum bound. Existing concrete members with different qualifications require review against the original member and family evidence. The review must identify existing, in-scope citations on both sides. A special case, disputed citation, or dependent record that still requires the concrete member keeps it visible. A consolidated family retains the member's original witnesses. Independent review precedes complete-payload assembly.
- **Value qualifications.** A closed numeric key can carry independently corroborated literal-to-label meanings. For supported syntax a keyed braced domain and a separately printed definition of every value can establish a structural domain without supplying an entire parameter. Conflicting spellings remain visible. Fenced text can separately record an alphabetic illustrative spelling on a labelled numeric field. Attribution requires an unambiguous supported text selector and the first keyed operand. The original byte location and the normative evidence remain independently checkable. These observations cannot extend the accepted wire domain.
- **Inference failures and resume.** Semantic stages retain strict JSON and citation validation, bounded focused repairs, per-stage call counts and interruption receipts. Unknown evidence references trigger a narrower original-cell task where available. A malformed response never certifies an exhaustive payload. Diagnostic sample receipts preserve adverse or unusable replies as well as positive ones. Reuse compares the exact instruction, context, provider/model profile, budget and temperature, then runs the original parser and citation checks. Independent sample slots remain separate. Existing positive assertion and relationship caches still work. Further eligible diagnostic tasks may receive their first review on a subsequent invocation.
- **Compatibility.** Extraction checkpoint schema 36 stays unchanged. Published Semantic IR uses version 15 when the new source-backed field qualifications are present. Older IR and master versions keep their original interpretation and validation rules. The only Rust emitter change selects witnessed labels for closed enumeration variants. The master remains authoritative for deterministic Rust and Cargo verification.

## Independent disposition against revision F

| Identity | Source evidence and result |
| --- | --- |
| `a` | Independent row, selector and payload reviews distinguish the lowercase command from uppercase `A`. One required integer gives the repeat interval in seconds. Zero stops transmission. The published relationship points to uppercase `L`. An external consumer encodes `a 60` and rejects an uppercase frame in this module. |
| `c` | Four required positional decimals are event times referenced to “UTC or GPS epochal”. Their units remain unspecified. The steering excursions in the definition carry angular units. Position five is an optional integer reporting rate in Hertz with an omission default of zero. Outgoing cardinality is four through five. External typed tests distinguish an omitted rate from explicit zero and verify that short incoming reports cannot be converted to outgoing messages. These facts were already present in the matched checkpoint. The partial-contract regression, run against master, found zero of four contradictions. The candidate detects all four without constructing a payload and independently exercises the fifth-field repair. |
| `B` | Two required primary frequencies and separate optional `rx` and `tx` frequency families use exact decimal MHz values. Indices start at 2 with an open upper domain. External tests cover sparse, arbitrarily long indices, serialization and duplicate normalized entries. Both families existed on the matched input. |
| `P` | Two primary polarization values and both independent open families retain the exact H, L, R and V domain. The relation to B's configured frequencies survives. The independent consumer exercises distinct enum types and rejects invalid family values and duplicate entries. Recovery from incompatible concrete member facts is qualified with original declaration fragments and controlled reviewer replies. |
| `M` | Separate reviews establish mandatory outgoing `txMuteState` and optional `muteTime`. The receiver accepts a missing outgoing state and conversion to an outgoing message rejects it. The original cells at byte ranges 77199–77740 and 77768–77851 bind 0 to unmuted and 1 to muted. The example beginning at byte 144512 prints `M txMuteState=enable`. Its spelling has separate provenance. A typed external consumer tests both enum variants, the tolerant received type, rejection of the example value, and three compile-time failures. |

The independent fresh model-backed extraction had no checkpoint at startup. Its indexed payload reviewers admitted B after two provider calls and P after four. The fresh c field review and refinement were admitted after eight calls and one call respectively. M retained the rejections of the earlier presence interpretations and the subsequent successful sender-role review and audit. The machine-readable report includes the attempt keys, outcomes and input fingerprints.

The higher codec count on the matched continuation comes from `a` and `M`. The availability of B, P and c on that input allows preservation and executable qualification. Recovery from their reported degraded starting state on the unavailable user's checkpoint remains unmeasured.

## Remaining source and representation blockers

The published batch retains every entity and its individual requirements. H lacks complete rof and rxDevice qualifications. I now has a source-backed modemSerialNo string, while modemSwRev and the vendor-defined namespace remain open. Lowercase i has missing antennaSwRev and rfTermType qualifications and an open namespace. T retains the documented txDevice omission spelling 1 independently of its unconfirmed domain. L lacks an admitted complete layout. The mixed g layout still needs blockTime and three optional positions. C lacks a complete admitted applicable contract.

The definition of uppercase W uses both `notInSync` and `notinSync` for leap notification. Its conflict carries the original definition and literal table spans. Lowercase w consistently prints the domain, which is independently publishable even though the full field review was rejected. Y and y have vendor-specific keys, applicability and alternative-layout requirements. A dynamic namespace with open value semantics, arbitrary English conditional clauses and indexed special-case overrides are outside the current general lowering. The pipeline can retain them as blockers. It cannot safely promote their surrounding layouts merely by admitting a known representative field.

## Matched results

| Measure | Merged-master clean | Merged-master continuation | Candidate clean at `6b14aff` | Final candidate continuation | Completed candidate repeat |
| --- | ---: | ---: | ---: | ---: | ---: |
| Independently verified identities | 9 | 9 | 11 | **11** | 11 |
| Independently verified scopes | 9 | 9 | 12 | **12** | 12 |
| Complete directional payload contracts | 9 | 9 | 11 | 11 | 11 |
| Typed semantic records | 211 | 211 | 232 | **235** | 235 |
| Typed parameters | 39 | 39 | 40 | **41** | 41 |
| Typed wire discriminators | 28 | 28 | 29 | 29 | 29 |
| Open indexed families / epoch quantities | 4 / 4 | 4 / 4 | 4 / 4 | 4 / 4 | 4 / 4 |
| Open operative requirements / affected messages | 21 / 21 | 21 / 21 | 20 / 20 | 20 / 20 | 20 / 20 |
| Unresolved findings / conflicting findings | 44 / 0 | 44 / 0 | 52 / 1 | 52 / 1 | 52 / 1 |
| Formalization / catalogue requests | 329 / 64 | 0 / 0 | 374 / 64 | 51 / 2 | 0 / 0 |
| All live provider requests | 630 | 69 | 675 | 122 | 24 |
| Wall seconds | 867.5 | 222.2 | 899.9 | 262.6 | 51.9 |
| Failed verification scopes | 0 | 0 | 0 | 0 | 0 |

The matched comparison retained every one of the 303 candidate statements at the same 261 original source spans. Canonical wire identities increased from 27 to 28 and projected identities from 32 to 33. The eleven verified codecs are A, B, E, F, G, K, M, P, S, a and c. The additional verified scope implements the periodic behavior of lowercase a. All twelve source-ready scopes were prepared, generated and independently verified. Both matched inputs contain zero complete conditional contracts. Existing conditional and alternative regressions are covered separately.

The final master added 10 model-supported and 5 structural records. It changed one supported field, the outgoing presence of M's state. Ten additional unknown records expose previously implicit partial-payload gaps. The remaining two changes are a withdrawn unknown M payload issue after successful assembly and a W issue reclassified from unknown to conflicting. Supported facts were retained. Periodic relationships increased from two to three. One cross-configuration and one immediate-response relationship were preserved. The full record IDs, case-sensitive inventory, evidence fingerprints and blockers for every withheld identity are in the [qualification data](obligation_driven_semantic_completeness_qualification.json).

At termination, six focused continuation passes had examined the available property strategies. The final pending focused-entity list was empty. The report retains 19 missing named bindings, two named defaults, two named domains, four open-key namespaces and seven optional positions. Some requirements refer to the same field. On the completed repeat, the checkpoint bytes were unchanged and every one of the 24 diagnostic requests reviewed a different request body from the previous invocation. No extraction window, semantic formalization or catalogue decision was repeated. Offline and JSON-only runs made zero provider calls.

A second matched experiment used the portable withdrawn-prerequisite checkpoint `48c4ab73cc5929928cd48a6d78d4005173430ea9bd7f7195b161905a440f1396`. The control verified ten codecs with 225 records, 45 parameters and ten complete contracts. The candidate verified eleven with 240 records, 46 parameters and eleven complete contracts. M accounted for the additional codec. Both retained four epoch quantities and four indexed families. Each workflow replayed 57 identical diagnostic replies. The control made 58 new live calls and the candidate made 97. All eleven original-source codec checks, five external typed API cases, three compile-fail cases and five qualification-mutation checks passed on the candidate.

The final executable was also run from the source alone with individually recorded live decisions. It consumed 675 replies from the fresh candidate run and two matching additional replies from the final matched run. No recorded sample was reused twice in that reconstruction. The resulting 677-request chronological recording was replayed from the packaged fixture using an exact ordered mock and zero model calls. All 235 semantic records and the entire message index agree with the live matched continuation. Five extraction graph nodes differ in the diagnostic retrieval classification of an ungrounded or missing owner mention. The generated Rust, Cargo configuration and persistent tests are byte-identical across those two inputs. The crate README and provenance manifest reference the respective master snapshots. On the **same** checkpoint with the same ordered decisions, every one of the 37 master files and the entire crate were byte-identical. The outer batch manifest differed only in the two measured elapsed times for catalogue admission and formalization.

A separate negative test reinstated angular units on all four time fields in copies of the final IR. Ordinary JSON publication succeeded and retained the contradiction for review. Offline generation blocked c with a source-unit finding identifying the four exact field records and published no c artifact. This also passed on the withdrawn checkpoint result and the source-only replay.

## Historical and operational qualification

| Gate | Final result |
| --- | --- |
| Repository | Original 917 tests retained. All 935 tests passed in debug and release. Formatting, all-targets checking, strict Clippy and the repository release build passed. |
| Saved JSON master boundary | All 40 saved closures qualified, covering 205 verified scope occurrences. Twenty-nine produced verified crates, nine had no admitted scope, and two were rejected with their original witness errors. All original source artifacts, tests, Cargo files, source vectors and previously verified scopes matched exactly. |
| Diagnostic differences on identical masters | Twenty-two batch reports added some of four independently source-checked obligations concerning I/i and W/w. The comparator checks the original bytes of the other files, recomputes the permitted diagnostic additions and then compares the entire remaining batch JSON. The original strict comparator still detects these differences. |
| Historical IR publication | Historical OpenAMIP retained 9 verified scopes across 8 identities. Historical OpenBMIP retained 40 across 16, including 3 successful request/response pairs and both verified transport scopes. Portable matched OpenAMIP retained 10. The entire BMIP master stayed byte-identical. OpenAMIP republishes newly visible partial-payload diagnostics and available field qualifications. The graph and message index stayed identical, and no existing supported record was lost. |
| Compatible checkpoint boundary | All 16 distinct compatible saved checkpoints with matching original revision F source were replayed on both releases with the inference endpoint unavailable. Every verified scope and identity was preserved, including two checkpoints without a publishable scope. Original input hashes, graph, message index and previous supported fields were preserved. The sole revised pre-existing finding per checkpoint was W's source conflict. The comparator checks the exact owner, original finding, prerequisites, retained evidence and both contradictory source spellings. |
| Original wire assertions | All 107 historical independent Cargo consumer cases passed, including original packet integrity, request/response pairs and transport framing. Separate source-based consumer suites passed on the portable matched 10 and fresh 9 masters, the fresh production run and both eleven-codec candidate continuations. |
| Standalone Cargo | Separate all-targets check, strict Clippy, formatting and debug/release tests passed for historical OpenAMIP (26 tests), historical OpenBMIP (74), portable matched (29), portable fresh (27) and final matched (35). Build directories were external to the generated source. |
| Publication and replay | Compatible offline replay preserved the source and checkpoint hashes, reconstructed all 46 Rust files from JSON and reproduced the complete publication. An archived schema-35 checkpoint was rejected unchanged. JSON-only publication reproduced the same master. Graph-only published the diagnostic IR. Concurrent selective generation of M retained unrelated user files and quarantined an edited package with zero active scopes. |

A pre-release integration check exposed a serialization error when illustrative UTF-8 positions used numeric JSON object keys inside a tagged Rust enum. CLI generation from the just-published master rejected it. The published representation now uses an array of typed byte offsets and spellings. Both a tagged-record serialization regression and a complete generate-from-JSON check cover this boundary.

### Live inference cost

| Run | Actual model requests | Prompt tokens | Completion tokens |
| --- | ---: | ---: | ---: |
| Clean merged master | 630 | 708,500 | 144,392 |
| Matched control | 69 | 93,973 | 39,695 |
| Fresh candidate at `6b14aff` | 675 | 756,582 | 146,608 |
| Final matched candidate | 122 | 149,785 | 41,428 |
| Completed candidate repeat | 24 | 26,995 | 8,434 |
| Withdrawn control, with diagnostic replay | 58 | 39,966 | 3,106 |
| Withdrawn candidate, with diagnostic replay | 97 | 84,482 | 5,239 |

Across all live baseline, development and qualification runs the local provider handled **2,428 requests, 2,777,629 prompt tokens and 654,644 completion tokens**. This includes an unsuccessful pre-release publication. Every live receipt reported token usage. The qualification used locally hosted inference and incurred no metered API charge. Electricity cost was not measured. Strictly replayed replies are excluded from these token totals. The machine-readable report records every experiment separately.

## Reproducing the production and qualification runs

### Next local production run

Use an **online continuation of a copy of the seven-identity checkpoint** with its original source, sidecars and configured provider. This measures the outstanding deployment-specific case and preserves the original for a matched control. A fresh extraction changes the starting facts. Offline replay can validate the existing facts but cannot obtain the outstanding independent reviews.

Run the following from the feature checkout using Bash. Set `SRC` to the exact Markdown file beside the checkpoint. The example uses the qualified local model. Use the original run's cache-model identity if it differs.

```bash
set -eu
repo=$(git rev-parse --show-toplevel)
(cd "$repo" && TERM=dumb just build-release)
SRC=/absolute/path/to/the/original/OpenAMIP-Standard-Version-1-17-Revision-F.md
parent=$(dirname "$SRC")
doc=$(basename "$SRC")
prefix=${doc%.md}_messages.v10.checkpoint
test -f "$parent/$prefix.json"
run=$(mktemp -d "$repo/target/obligation-continuation.XXXXXX")
cp "$SRC" "$parent/$prefix"*.json "$run/"
if test -d "$parent/$prefix.diagnostic-receipts"; then
    cp -R "$parent/$prefix.diagnostic-receipts" "$run/"
fi
(cd "$run" && sha256sum "$doc" "$prefix"*.json > input.sha256)
(
    cd "$run"
    export AIFIX_COVERAGE_AUDIT_JSON="$PWD/coverage-audit.json"
    export AIFIX_ASSERTION_CACHE_MODEL=Qwen3-4B-Instruct-2507-Q4_K_M-aiagents14
    export AIFIX_OFFLINE_REPLAY=0 AIFIX_IDENTITY_REPLAY=0 AIFIX_ANALYSIS_ONLY=0
    "$repo/target/release/aifix" -r default -t extract_message_tables \
        -a "$doc" --document-wide generated
)
cargo run --manifest-path "$repo/Cargo.toml" --locked --bin aifix_qualify -- metrics \
    "$run/generated/manifest.json" --checkpoint "$run/$prefix.json" \
    --against-checkpoint "$parent/$prefix.json"
```

If the original run has additional audit-side assertion or relationship cache files, give both runs identical copies under their respective audit prefixes. Keep the primary checkpoint and all semantic sidecars untouched. Record the input hashes, model and provider configuration, the published source and IR hashes, per-field original witnesses, scope results and provider counts. Compare both revisions using independent copies of the untouched input. The outstanding questions concern four possible time-unit conflicts in c, two independent families each in B and P, the interval in a and the already admitted directional contract in M. A precise blocker with preserved witnesses is a valid result when a reviewer cannot establish a repair. Incompatible checkpoints require either a compatible executable or a separate clean run.

### Reproduce the exact published qualification without a model

Run from the feature checkout after building the release. Both archives include per-file SHA-256 manifests. The first carries the exact baseline checkpoint and both sets of continuation decisions. The second carries all decisions for a source-only run and the historical adaptive-boundary replay.

```bash
set -eu
repo=$(git rev-parse --show-toplevel)
qa=$(mktemp -d "$repo/target/obligation-receipts.XXXXXX")
mkdir "$qa/pair" "$qa/additional"
fixture="$repo/tests/qualification/fixtures"
tar xf "$fixture/obligation-continuation-revision-f.tar.xz" -C "$qa/pair"
tar xf "$fixture/obligation-additional-responses.tar.xz" -C "$qa/additional"
(cd "$qa/pair" && sha256sum --quiet -c SHA256SUMS)
(cd "$qa/additional" && sha256sum --quiet -c SHA256SUMS)
model=Qwen3-4B-Instruct-2507-Q4_K_M-aiagents14
qualify="$repo/target/debug/aifix_qualify"
cargo build --manifest-path "$repo/Cargo.toml" --locked --bin aifix_qualify
"$qualify" replay "$repo/target/release/aifix" "$qa/pair/input/"*.md \
    "$qa/pair/candidate" "$qa/continued" 1670 1791 --cache-model "$model"
"$qualify" replay "$repo/target/release/aifix" "$qa/pair/input/"*.md \
    "$qa/additional/clean" "$qa/fresh" 1 677 --fresh --cache-model "$model"
batch="$qa/continued/document/generated"
cargo run --manifest-path "$repo/Cargo.toml" --locked --bin aifix_qualify -- obligation-records \
    "$qa/continued/document/"*messages-json-ir "$batch" \
    "$repo/target/release/aifix_message_context" "$qa/obligation-records"
cargo run --manifest-path "$repo/Cargo.toml" --locked --bin aifix_qualify -- obligation-api "$batch" "$qa/obligation-api"
```

Use the release executable from `3fd740fa` with `pair/input`, `pair/control` and range 631–699 to reproduce the matched control. For the P0 adaptive boundary, use the historical portable archive's `base/` source and checkpoint, the second archive's `adaptive-replay/` folder and range 3974–4155. The full request comparison includes the model, system and user content, context and sampling parameters. It fails on unmatched requests or unused replies.

On the final matched master, selective generation was independently repeated for A, a, B, P, c, W and w. Uppercase A published one scope and lowercase a published two. B, P and c each published one. Every published crate passed relocation, deterministic regeneration, formatting, all-targets checking, strict Clippy and debug/release tests. Both W and w reported zero verified scopes and published no active crate.

### Reproduce the three boundary comparisons

The saved-IR boundary can be exercised separately from the saved master and the checkpoint. With `tool` set to the absolute path of either release's `aifix_message_context`, publish the same archived IR and original source to a new directory. Then run offline generation from that publication.

```bash
"$tool" --batch-json "$source" "$saved_ir" "$out/master"
"$tool" --generate-from-json "$out/master/manifest.json" --output "$out/generated"
```

For the historical OpenBMIP IR use its original policy and rationale with the first command, `--request-status-policy 0 'The worked command uses zero for the reply-status bits.'`. Saved master generation already reads the persisted policy. The machine-readable report records the source and IR digests, verified scope IDs and executable digests at each release.

The archived qualification workspace contains `masters.json`, mapping snapshot IDs to immutable manifests, and `all-checkpoint-sources.json`, listing original files beside compatible checkpoints. With `baseline` and `candidate` set to the respective release binary directories and `inputs` to that qualification workspace, run the following against new output paths.

```bash
cargo run --locked --bin aifix_qualify -- matrix master "$baseline/aifix_message_context" "$candidate/aifix_message_context" \
    "$inputs/masters.json" "$out/master-matrix" --historical-policy obligation --jobs 3
cargo run --locked --bin aifix_qualify -- matrix checkpoint "$baseline/aifix" "$candidate/aifix" \
    "$inputs/all-checkpoint-sources.json" "$out/checkpoint-matrix" --cache-model "$model" --historical-policy obligation --jobs 3
```

The unchanged historical consumer runs all 107 cases against the two generated path dependencies. Its original independent oracle and pinned BMIP artifacts are required.

```bash
cargo run --locked --bin aifix_qualify -- historical-consumer \
    ../aiagents12-evaluation/continuation-saved-qualification \
    ../aiagents12-evaluation/continuation-saved-qualification/bmip \
    "$inputs/publish-ir/amip/generated" "$inputs/publish-ir/bmip/generated" "$out/historical-consumer"
```

The snapshot comparator hashes the current materialization of both publications against the inventory captured after generation. Changing a published test on a copied qualified tree caused the matrix check to fail. The paired-checkpoint comparator independently verifies the two differently capitalized normative spellings responsible for the revised W finding. Removing a witness, changing its owner or status, or withdrawing its dependency failed the comparison.

## Review and disposition

The continuation inventory includes six invalid response-schema attempts and 24 independent-review rejections. Some are inherited attempts from the input checkpoint. Their status describes a failed review of a property. New source-checked facts need their own witnesses, and a field-level decision never certifies the whole contract. The partial-property checks cover source syntax understood by the existing interpreters. Unrecognized syntax, inconsistent domains, unmatched binding locators and unsupported alternatives remain reportable obligations.

| Commit | Verified increment |
| --- | --- |
| `820169d` | Matched pipeline boundaries and exact recorded-response comparator |
| `91853f0` | Time and omission corrections on incomplete positional contracts |
| `6fbb48c` | Independent source-cell adjudication for disputed rows |
| `fb6c8e3` | Property scheduling and concrete indexed-member reconciliation |
| `17880bb` | Source-derived counted fields, sender roles and value meanings |
| `575b425` | Reuse completed diagnostic samples on compatible continuation |
| `6b14aff` | Invalidate changed selector dependencies and qualify partial domains |
| `8cedc4f` | Preserve partial domain support and independently qualify positional omissions |
| `1c0dc69` | Trace illustrative spellings, reuse exact decisions and check negative evidence mutations |
| `d3a8742` | Package matched decisions and qualify full archived crate closures |
| `9e04d3a` | Qualify both conflicting source cells across checkpoints, the typed c API and complete source-only response replay |
| `cd00fde` | Reject post-verification edits to generated Cargo sources or tests when rechecking archived results |
| `c544ddb` | Publish the matched measurements, blocker inventory, workflow instructions and reproduction commands |
| `c226793` | Demonstrate that four contradictory angular units block the production c codec on three separately published results |

**Manual merge recommendation.** The branch is ready for semantic and code review. If the deployment decision requires recovery from the specific seven-identity state, run the matched continuation above before merging. The portable and live evidence establishes eleven verified identities on two available starting checkpoints. It does not establish how the original missing checkpoint will respond to its next independent reviews.

Work began at 13:50:27 UTC on 2026-12-20. Final qualification was recorded at 15:50:33 UTC after 120 minutes and 6 seconds. The first 100 minutes covered differential investigation, implementation and live experiments. Consolidation began at 15:30:27 UTC and covered archive reproduction, independent consumers, negative publication tests and the release report.
