# AIAGENTS4 semantic stabilization

The cycle starts at `2f151ba` on `feature/consolidated-semantic-ir`.
The lossless-staging milestone is `9735c8571d9be00b8c0158ac3aa1ec8e45feabd0`.
The local master comparison is `f21d1432c09b370190dd2f7161ee645fe9ceb502`.
The stabilization implementation commits are `6c4b3e3`, `97626dc`,
`1b6e4fc`, `20b1d8c`, `637e846` and `9bfca8e`. Commit `6d04a41`
extends the independent conflict fixture. Both prerequisite milestones are included
in the cumulative feature branch.

## Post-merge note

The maintainer subsequently merged this cumulative milestone at `37f8e94d`.
The recommendation below remains the historical cycle assessment. For the
current status see the [post-merge review](aiagents4_post_merge.md).
The comparison commands below require a checkout of the historical baseline
`f21d1432`, not the current master; use the merged revision as the candidate.

## Evidence-matched baseline

Both corpora have identical source hashes across the archived master,
lossless milestone, and starting revision. Grouped records were matched
using original half-open evidence spans, literal or extracted occurrence,
case-sensitive declaration or section target, and statement. A unique
exact source quotation was used as a fallback join key when the previous
review had no bound original span. Ambiguous source positions and
different interpretations of a shared excerpt were kept as separate
cases. Statement equality at nonmatching offsets supplied no match.

The start and lossless milestone had equal multisets of staged claims
and positioned normalized citations in both corpora. Master shared all
of its staged claim occurrences with the start, which retained 21 more
OpenAMIP and 49 more OpenBMIP occurrences. That comparison supplies
no evidence that the highlighted post-staging losses were caused by
extraction randomness. Grouped target coverage and review outcomes
changed after staging. Fresh comparison additionally checks saved
occurrence identities before attributing changes to verification.

| Archived supported records | Master | Lossless | Start |
| --- | ---: | ---: | ---: |
| OpenAMIP assertions | 93 | 91 | 96 |
| OpenBMIP assertions | 131 | 128 | 109 |
| OpenAMIP unresolved applicability | 296 | 290 | 290 |
| OpenBMIP unresolved applicability | 539 | 517 | 517 |
| OpenBMIP ordinary relationships | 4 | 4 | 4 |

Relative to the lossless milestone, 11 OpenAMIP and 43 OpenBMIP
records changed whether they were held or supported when both directions
are counted as exact statement and target changes only after inspecting
the occurrence. The underlying reports preserve alternatives where only
the source evidence matches. In OpenBMIP, 31 exact previous supported
records changed to unresolved. Of the 109 supported starting records,
97 were retained from the preceding milestone. Some retained records
changed authority classification or gained typed qualifications. In the
31-record loss cohort, 23 glossary entries were classified as
illustrative. This group includes clear definitions and low-information
entries such as the tautological “Manufacturer ID is defined as
Manufacturer ID”. The true sample-interaction caption accounted for
one further illustrative classification.

### Starting cases and responsible stages

| Original evidence | Change and stage |
| --- | --- |
| OpenBMIP 177021–177062, “0x06: Invalid third-party command” | **Incorrect rejection.** An exact section occurrence reached assertion review with correct section scope and definition role. The reply described the correct meaning then downgraded because it expected operational detail about why a command is invalid. The same numeric literal in the unrelated command table has a different declaration and predicate. |
| OpenBMIP 1334264–1334351, attenuation in “dB (float, nn.nn) 00.00 to 99.99” | **Incorrect rejection of one interpretation.** The reply affirmed the correct range and declaration. Its extra evidence was attached to the outer JSON object. The parser rejected the reply before binding it. A second wording of the range remained supported at the same occurrence and declaration. The row itself survived. |
| OpenBMIP 164140–164263 and 177731–177830 | **Verification-format losses.** The original serial or UDP transport description reached the extra-evidence shape failure. The original backward-compatibility rule received the unsupported role token “operative”. Both reached assertion review with their source occurrences. |
| OpenAMIP 157439–157573, elevation in “degrees (float, +/-nnn.nn) -90.00 to +90.00” | **Incorrect rejection.** The reviewer concatenated the description and value cells. Exact proof rejected the manufactured contiguous substring. The original row was already available as a bounded fragment. |
| OpenBMIP 1364318–1364341, “PA Power Amplifier”, and 1363265–1363298, “FEC Forward Error Correction” | **Incorrect rejection.** Glossary expansions are technical definitions. The review incorrectly treated the entries as examples and demanded operative behavior. This concerns the source role and semantic verdict. The registry retained both entities. |
| OpenAMIP 50450–50760, revision note changing the time parameter, and OpenBMIP 181666–181913, sample interaction caption | **Correct rejection from technical publication.** The records describe a revision and a worked example respectively. Exact historical or illustrative text can still be factually supported. Both decisions belong to source authority review. |
| OpenAMIP 62888–63001, intended engineering audience | **Correct rejection from technical publication.** The excerpt describes document audience. This is administration. |
| OpenAMIP 62003–62174, software “copyrighted by iDirect but … licensed at no cost for use for any purpose” | **Incorrect technical acceptance.** The source supports the license. The archived reviewers used definition and current-rule roles. Neither identity, proof validation, nor the graph can independently reclassify the source’s intended authority. |
| OpenAMIP 162594–162699, input power “(if supported)”; OpenBMIP 811703–811791, “If the PA is disabled by any inputs, it remains disabled until all inputs re-enable it.” | **Changed qualification representation.** Original conditional text survives both reviews, and an empty array was interpreted as verified absence. The separate OpenBMIP input-power relationship retained the availability condition at 1334176–1334220. |
| OpenBMIP 171747 section, 176924–176975, “0x04: Invalid FCS detected in modem command” | **Recovered technical definition at the lossless milestone.** The section review accepted the exact response-code definition. An adjacent code is a different occurrence. |
| OpenAMIP 69851–69905 and 69905–70204 | **Distinct applicability.** The D reservation and the E expected input-power row are adjacent but separate declaration occurrences. E adds implementation-dependent signal-domain wording and a power unit. |
| OpenBMIP 170181–171043 | **Unresolved compound rule.** The original paragraph says “more than 2 seconds elapsed between characters” and describes separate response and transfer timeouts. Review the completeness of the whole interpretation and its scope. |
| OpenAMIP 68995–69851, C counter | **Changed applicability and then verification.** The lossless milestone recovered declaration 69003 from a positioned original mention. The start kept that ownership and accepted the counter interpretation after the milestone had withheld it. |
| OpenBMIP 850151–850397, successful calibration reports calculated IFL cable loss in dB and in-progress or failed calibration yields zero | **Equivalent content with different wording.** The same declaration and original evidence support the source wording and an equivalent paraphrase. Counting both as independent gains would overstate recovery. |
| OpenBMIP 838159–838241, “hex value from A to D converter” | **Incorrect acceptance in master and at the start.** The argument treats the converter designation as a numeric range. Exact text matching supplies no verification of that interpretation. |

The focused corpus set contains the exact original passages, archived
review replies, staged occurrence details where available, targets and
acceptance expectations. It supplements the independent fixture and is
never consulted by production code. [Focused cases](../../tests/workflows/fixtures/semantic-stabilization-cases.json)

## Implementation

- One assertion reply contract handles shared and entity targets. The
  response keeps the source authority role and applicability outside
  the factual assessment. Exact extra evidence can bind from either
  one of the recorded placements. Duplicate placement, fabricated
  quotations and unknown roles fail validation.
- The verifier uses the already bound primary original occurrence. It no
  longer asks the model to transcribe that proof again. It can cite
  additional exact fragments when necessary. The prompt includes the
  original heading and numbered source fragments alongside the
  extraction locator. The publication and IR validators share the
  same primary witness check.
- Factual verdict, scoped applicability, and operative authority stay
  individually inspectable. The graph and compatibility projection
  require all applicable acceptance criteria for technical support.
- Assertion and relationship reviews share qualification handling.
  Checked absence, typed entries, source-only restrictions, omissions,
  and unresolved decisions are distinct. A partially verified relationship
  can retain its predicate and exact restriction evidence while keeping
  its endpoints at candidate status. Numerical types, units, and ranges
  use existing typed evidence.
- The lossless staging, registry decisions, independent equivalence,
  applicability retrieval and logical-row path are unchanged. Optional
  protocol-oriented diagnostics remain separate. Their additional
  model reviews were disabled in the matched corpus runs. Independent
  applicability and relationship reviews retain their different review
  subjects.
- Checkpoint schema 34, Semantic IR schema 1 and the compatibility output
  versions are retained. The fact-review fingerprint changed for fresh
  and resumed inference. Previously recorded compatible checkpoints
  are eligible for read-only identity replay with their original
  fingerprints. No checkpoint conversion is required.

## Review experiments

The final contract retained the earliest measured review exchange after
four OpenAMIP pilots.
The first pilot used a qualification absence marker and removed the
second primary quotation. The exact elevation declaration reached
support, but the model still declared no qualifications for the
input-power row and granted technical authority to the software
license. Its isolated experiment also exposed an inconsistent proposed
meaning for the IR's verified applicability edge. The final code
retains that edge's established meaning and exposes reviewed scope
independently.

The flat reply pilot supported 41 assertions. Fifty-six withheld
reviews failed wire parsing, chiefly from prose evidence and confusion
between source and citation role values. The pilot did recover the
input-power availability qualification. The longer nested pilot
supported 21 assertions. It correctly labeled the license, while many
valid technical definitions were assigned the informative role or
unrecognized qualification kinds. A shorter nested variant supported
25 assertions and triggered 67 unknown-field failures. Typical replies
added a separate `restrictions` array alongside qualifications. This
prompt-induced schema mismatch is distinct from a reviewer returning the
wrong semantic decision in a valid reply. The failed reply variants were
removed from the active contract. Their outputs remain in the local
regression archive. Two OpenBMIP prefixes were stopped before semantic
review when the corresponding OpenAMIP checks showed material losses.

| Exploratory clean run | Calls | Evaluated input tokens | Generated tokens | Runtime |
| --- | ---: | ---: | ---: | ---: |
| OpenAMIP qualification marker pilot | 165 | 181,443 | 78,428 | 7m20s |
| OpenAMIP flat reply pilot | 178 | 176,934 | 86,223 | 7m54s |
| OpenAMIP extended nested pilot | 163 | 173,246 | 106,893 | 9m31s |
| OpenAMIP shorter nested pilot | 165 | 173,542 | 82,571 | 7m35s |
| OpenBMIP abandoned flat extraction prefix | 9 | 20,113 | 9,767 | 1m40s |
| OpenBMIP abandoned shorter nested prefix | 6 | 15,475 | 5,144 | 1m09s |
| OpenBMIP shared relationship prompt | 278 | 291,078 | 148,602 | 14m07s |
| OpenBMIP established relationship prompt | 278 | 291,208 | 148,946 | 14m10s |

The completed-call counts come from server evaluation logs. The 107
focused requests changed the review contract while keeping each original
excerpt and claim constant. They consumed 73,136 prompt tokens including
cached tokens and generated 18,815 completion tokens. These HTTP
counts are separate from newly evaluated corpus input tokens.

## Final OpenAMIP comparison

The OpenAMIP run used `20b1d8c`. The subsequent fix changes only
instructions for eligible ordinary relationship reviews. OpenAMIP
had no eligible ordinary relationship review, so another fresh
extraction would exercise the same inference path.

The Qwen run staged the same 473 occurrences and resolved the
same 118 grouped facts as the starting revision. Of the 96 supported
assertions, 89 had been supported at the same occurrence and target
at the start. Seven gained support and seven lost it. Twenty
retained records changed source role. Seventeen others changed typed
qualifications. The master comparison removed support from 13
previously supported records and added 16 supported records. The
absolute count concealed several changes in semantic accuracy.

| Original evidence | Final interpretation and publication |
| --- | --- |
| 69851–69905 and 69905–70204 | D became a supported reservation under declaration 69859. E remained the expected input-power assertion under declaration 69913. The original implementation-dependent signal-domain wording remains in E. Its two starting typed qualifications were replaced by an incorrect verified-absence decision. |
| 157439–157573 and 159029–159178 | The antenna elevation definition and tracking-mode table definition regained support. The exact original elevation range stays in the source and statement. The live elevation review declared an empty qualification result, despite the source range. |
| 114585–114684, 157711–157862, 158097–158228, 160220–160352, 161171–161244, 161244–161353 | Six formerly supported table interpretations were withheld at assertion reply parsing. Their replies added an unrecognized `semantics.meaning` field. The source supports concrete values such as “Terminal Speed” in “metres/sec (float, nnn.nn) 000.00 to 999.99”. Several of those replies also declared no material qualifications. |
| 61683–62003 | The introductory reference-implementation suitability disclaimer moved out of the technical projection. Its factual review and scope remain visible. |
| 62003–62174 and 62888–63001 | The license is still accepted as a definition. The intended engineering audience was also incorrectly accepted as a definition, after the starting revision withheld it as administrative. These are source-authority errors on exact, positioned excerpts. |
| 162594–162699 | The assertion still contains “BUC / Transmitter input power (if supported)” and the complete dBm range. The final raw reply explicitly returned `qualifications:"none"`, which is an inaccurate qualification assessment rather than an omitted JSON field. |
| 50450–50760 and 135524–135815 | The version 1.8 revision entry remains outside technical publication. The introductory guidance paragraph was newly admitted as a technical definition despite explaining the purpose and limits of examples. |

The full recorded pairing is in
`target/semantic-stabilization/amip-comparison.log`. There were no
changes in the staged multiset between the starting and final revision.
The final IR had 90 entities, 91 declaration occurrences, 60 typed
qualifications, and 1,449 evidence fragments. It took 12 ms to
construct and validate and exported 1,231,929 bytes. Clean and replay
produced identical IR. The independently audited 96 compatibility
draft records matched the same supported assertion set.

## Relationship correction

The first completed OpenBMIP candidate supported 149 assertions but
only one ordinary relationship. Source spans and declaration targets
matched the starting requests. The file-transfer reset reply introduced
an unrecognized qualification kind. The input-power relationship
quoted only the units and range cell, omitting the complete required
original row and the availability clause. The local-oscillator reply
also failed the bound row proof. The previous run supported all four
requests with their original evidence. The code restores the
relationship review's established instructions and updates only the
syntax for verified qualification absence. This restored the
file-transfer reset and local-oscillator relationships. The input-power
reply now cited the complete operative row and exact availability
condition. It also used the target declaration ID as a fragment index
for an exact quote defining the unit, with kind `unit_definition`.
Previously the qualifier binder searched only the numbered operative
fragments, although both endpoint declarations were included in the
review context.

New relationship qualification binding can use the two selected
endpoints' exact declaration spans. It normalizes `unit_definition`
to the existing measurement-unit kind and repairs an incorrect fragment
index only through a unique exact source match. The operative-row proof
requirements are unchanged. The deterministic test binds an exact
disconnected declaration quote and rejects a fabricated alternative.
An archived input-power reply independently passes the shared binder and
retains its typed availability qualification.

## Final OpenBMIP comparison

The final run staged the same 833 occurrences and resolved the same
181 grouped facts as the starting revision. It retained support for 96
of the 109 previously supported assertions at the same occurrence and
target. Fifty-two gained support, 12 lost support with a matched
occurrence, and one previously supported interpretation lacked an exact
evidence match. Thirty retained records changed role and eight others
changed qualifications. The comparison with master found 116 exact
supported matches. The full pairing is in
`target/semantic-stabilization/final-comparison.log`.

| Original evidence | Final interpretation and publication |
| --- | --- |
| 176924–176975 and 177021–177062 | The invalid-FCS response meaning remained supported. “0x06: Invalid third-party command” regained support as a section definition. Its meaning is complete as a code label. |
| 1334264–1334351 | The attenuation setting again states 00.00 to 99.99 dB at the original table occurrence. The final reviewer declared no typed qualifications even though the row contains the range and precision. The archived extra-evidence reply also verifies at the same row under the current parser. |
| 1363265–1363298 and 1364318–1364341 | “FEC Forward Error Correction” and “PA Power Amplifier” regained support as technical glossary definitions. |
| 331530–331608 and 327295–327313 | Separate command-table and response-header records lost support because their replies included an unrecognized `semantics.meaning` field. The command-table 0x06 record describes GBANDSEL and is a distinct occurrence from the recovered invalid-command response. |
| 811703–811791 | “If the PA is disabled by any inputs, it remains disabled until all inputs re-enable it.” remains supported as source text under declaration 1364320. The fallback reviewer labeled it a definition and claimed verified absence of qualifications. Both the trigger and restoration need typed representation. |
| 1334158–1334264 and 1362752–1362778 | The input-power relationship retained “(if supported)”, its original range, and the separately located unit definition “dBm deciBel milli-Watt”. The numeric-only assertion at this occurrence was withheld after the model introduced an unrecognized field. |
| 181666–181913 | The sample interaction caption was incorrectly promoted to a document-wide definition after previously being withheld as illustrative. The quote is exact and the role decision is wrong. |
| 170181–171043 | The two-second inter-character timeout remains unresolved. The review referred to the raw compound rule, but omitted original Markdown escapes in cited proof for the response-code clauses. The full source text and timed conditions remain available as evidence and diagnostics. |
| 838159–838241 | The conversion description still supports an incorrect “A to D” range interpretation in the fallback review. This remains a verification error shared with master and the starting revision. |

All four previously supported ordinary relationships are supported
again. They retain their separate directional endpoints. The final
input-power relationship carries the exact typed availability clause at
1334176–1334220, the range at 1334223–1334261, and disconnected
measurement-unit proof at 1362752–1362778. The IF, NF, and IFL glossary
declarations acquired no supported table-code relationships.

The IR has 151 entities, 155 declarations, 25 qualification records
and 3,410 original evidence fragments. It took 75 ms to construct and
validate and exported 2,333,257 bytes. The independently audited
148 compatibility draft records match the supported assertion set.
The raw approval count includes the caption and converter errors.

## Matched inference and construction costs

The matched runs use identical source SHA-256 values, Qwen weights,
replay settings, and relevant provider flags. The master and predecessor
costs are from their preserved native logs. Evaluated input counts
exclude cached prompt tokens.

| Corpus and revision | Supported assertions | Unresolved applicability | Calls | Evaluated input | Generated | Clean runtime | Checkpoint bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| OpenAMIP master | 93 | 296 | 140 | 155,409 | 69,664 | 6m35s | 650,165 |
| OpenAMIP lossless | 91 | 290 | 161 | 180,895 | 89,324 | 8m12s | 1,100,399 |
| OpenAMIP start | 96 | 290 | 160 | 180,332 | 83,922 | 7m43s | 1,198,125 |
| OpenAMIP final assertion review | 96 | 290 | 165 | 181,475 | 78,480 | 7m18s | 1,159,077 |
| OpenBMIP master | 131 | 539 | 241 | 264,984 | 138,848 | 13m20s | 1,037,684 |
| OpenBMIP lossless | 128 | 517 | 276 | 290,685 | 159,921 | 15m00s | 1,871,344 |
| OpenBMIP start | 109 | 517 | 278 | 291,041 | 157,389 | 14m46s | 1,981,903 |
| OpenBMIP final | 148 | 517 | 278 | 291,277 | 149,017 | 14m09s | 1,941,656 |

| Final graph | Nodes | Edges | Original evidence fragments | IR bytes | Construction and validation |
| --- | ---: | ---: | ---: | ---: | ---: |
| OpenAMIP | 4,008 | 4,364 | 1,449 | 1,231,929 | 12 ms |
| OpenBMIP | 9,105 | 9,834 | 3,410 | 2,333,257 | 75 ms |

Clean and replay IR exports matched byte for byte. Both replays
preserved source and checkpoint hashes, made zero inference requests,
and took 2.0 s and 12.1 s respectively with the managed wrapper.
Independent checks found zero dangling edges, incorrect evidence quotes,
or declaration membership mismatches. Both publications remained
unverified drafts with only the exact IR-selected records. The
managed inference processes finished and the endpoint closed. Raw runs,
comparisons, and independent audits are retained under
`target/semantic-stabilization/`.

## Deterministic validation

The recorded Devstral table-role votes were replayed on master, the
lossless milestone, the starting revision and the stabilization build.
Each received the same 30 replies. All four outputs were identical
record for record, including 31 enum declarations, 57 parameter
definitions, 57 literal properties, 88 body rows and 261 original
header and body cells. Logical-row output matched byte for byte.
This isolates the table-role projections from inference variation.

The candidate replayed both archived corpora from the lossless milestone
and the starting revision twice. It kept the source and checkpoint hashes,
and the IR and logical-row bytes matched on repeated replay. The archived
IR snapshots also matched the starting build's existing exports exactly.
An independent checker verified evidence strings by byte range, edge
endpoints, declaration membership and supported relationship endpoints.
The recorded replays did no model inference. A schema 33 checkpoint,
modified document, and fabricated semantic quotation were each rejected
with exit 1 and preserved input hashes. Two additional copies of a
current checkpoint claimed publication support for a legal role or
verified explicit qualifications with an empty list. Both were rejected
with the inputs preserved.

The independent cooling fixture covers a shared alias, two distinct
`Valve` declarations, 12 L tank capacity, a contradicted 30 L claim,
an 8 mm table cell, a conditional prohibition, an untyped availability
restriction, conflicting 2 bar and 4 bar source statements, and
illustrative, legal, and historical content. Both conflicting
interpretations retain their exact shared source proof and ambiguity. Factual
support for the non-operative claims stays inspectable even though the
projection withholds them. The untyped restriction has a factual verdict
and unresolved completeness, with no fully supported assertion.
The relationship fixture retains candidate endpoints when ambiguous,
uses disconnected declaration and condition proof, and explicitly
distinguishes partial proof from a verified directional relationship.
The exported cooling fixture contains 3 entities, 3 declarations,
13 assertion interpretations, 37 original evidence fragments,
101 nodes and 120 edges. Its JSON is 25,957 bytes.

The release build used the preceding comparison's preserved dependency
lock. All 559 tests passed in debug and release. Debug and release
Clippy passed for all targets with warnings denied. Rustfmt passed for
all Rust files changed since master. Repository-wide Rustfmt still
reports inherited differences in `src/bin/aifix.rs` and
`src/cli/commandline.rs`. Both files match master. The cycle and
cumulative diffs pass `git diff --check`. The `just rbuild` dry run
includes a remote pull with rebase and an install to the user's bin
directory. The local validation used `just build-release` and the
explicit test and lint targets.

## Models and local Devstral validation

The native wrapper resolved `llama-server` at
`/opt/cide/native/wrapper/bin/llama-server`. The workspace had a complete
Qwen3-4B-Instruct-2507-Q4_K_M GGUF, SHA-256
`3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597`.
The configured Devstral Small 2 24B GGUF was absent. Only a prefix and
partial download files were present. The archived Devstral table-role
responses provide deterministic comparisons. The archived semantic cases
and live comparisons use Qwen3. Complete Devstral inference remains
pending.

Use the existing master and feature checkouts at the requested revisions
and the same complete, checksum-verified Devstral GGUF. Use the same
dependency lock and Rust toolchain for both builds where available.
Run the following from the workspace. Set the five absolute input paths
to the existing checkouts, verified model, local managed configuration
template and original source directory. Use a new regression output
directory for each comparison.

```bash
set -euo pipefail
export PATH="/opt/cide/native/wrapper/bin:$PATH"
command -v llama-server

MASTER=/path/to/aiagents
FEATURE=/path/to/aiagents-ir
DEVSTRAL=/path/to/Devstral-Small-2-24B-Instruct-2512-UD-Q4_K_XL.gguf
MANAGED_CONFIG=/path/to/managed-config/aifix/config.json
SOURCE=/path/to/original/satcom
OUT="$FEATURE/target/devstral-comparison"
PROVIDER=fixture
mkdir -p "$OUT/config/aifix"
export XDG_CONFIG_HOME="$OUT/config"

test -s "$DEVSTRAL"
sha256sum "$DEVSTRAL"
jq --arg provider "$PROVIDER" --arg model "$(basename "$DEVSTRAL")" \
   --arg directory "$(dirname "$DEVSTRAL")" '
  if any(.providerlist[]; .name == $provider) then
    .providerlist |= map(
      if .name == $provider then .model = $model | .llmmodeldir = $directory
      else . end)
  else error("managed provider not found") end
' "$MANAGED_CONFIG" > "$XDG_CONFIG_HOME/aifix/config.json"
WEIGHT_HASH=$(sha256sum "$DEVSTRAL" | cut -d ' ' -f 1)
CONFIG_HASH=$(sha256sum "$XDG_CONFIG_HOME/aifix/config.json" | cut -d ' ' -f 1)
CACHE_MODEL="Devstral-$WEIGHT_HASH-$CONFIG_HASH"

test "$(git -C "$MASTER" rev-parse HEAD)" = f21d1432c09b370190dd2f7161ee645fe9ceb502
git -C "$FEATURE" rev-parse HEAD
for repo in "$MASTER" "$FEATURE"; do
  (
    cd "$repo"
    revision=$(git rev-parse --short HEAD)
    just build-release
    sha256sum target/release/aifix
    for doc in OpenAMIP-Standard-Version-1-17-Revision-F.md \
               OpenBMIP-Standard-version-11-T0000683-RevF-102723.md; do
      dir="$OUT/$revision/${doc%.md}"
      mkdir -p "$dir"
      jq -n --arg model "$CACHE_MODEL" '{
        AIFIX_ANALYSIS_ONLY:0, AIFIX_LLM_TABLE_ROLES:0, AIFIX_LLM_STRUCTURE:0,
        AIFIX_SEMANTIC_VERIFY:0, AIFIX_ASSERTION_VERIFY:0, AIFIX_RELATION_EXTRACT:0,
        AIFIX_DOCUMENT_PLAN:0, AIFIX_LLM_MEMORY_DIAG:0, AIFIX_SCOPED_PREFIX:0,
        AIFIX_ASSERTION_CACHE_MODEL:$model
      }' > "$dir/replayenv.json"
      { time just rcleantest "$dir" "$SOURCE/$doc"; } > "$dir/clean.log" 2>&1
      work="$dir/${doc%.md}.aifix-test"
      cmp "$SOURCE/$doc" "$work/$doc"
      sha256sum "$work/$doc" "$work/"*_messages.v10.checkpoint.json > "$dir/replay.sha256"
      { time just rreplay "$dir" "$work/$doc"; } > "$dir/replay.log" 2>&1
      sha256sum -c "$dir/replay.sha256"
      if [[ "$repo" == "$FEATURE" ]]; then
        cmp "$work"/clean-log.*/coverage-audit.json.semantic-ir.json \
            "$work"/replay-log.*/coverage-audit.json.semantic-ir.json
      fi
    done
  )
done
```

The configuration template must map `-r default` to the chosen local
managed provider. Use the same endpoint, context size, seed, GPU
placement and output settings for both revisions. The matched Qwen
template used localhost port 18089, context 28000, parallelism 1,
q8_0 key and value caches, seed 2738, and server default
`--predict 4096`. Change context or placement before both runs if the Devstral
hardware requires it. Confirm the startup log loaded the complete
Devstral file and inspect the provider's health check before attributing
any run to the model. Run sequentially. The wrapper manages the server
and each run gets a separate log directory.

Inspect the per-run checkpoint, logical-row and entity-registry exports,
compatibility draft or verified output, and candidate semantic IR.
Review the focused passages by original byte spans and declaration or
section targets. Check the original literal range and units, typed
qualifier wording, and publication decision. Use the same excerpt when
comparing differences in representation. Distinguish extraction or
staging differences from decisions on the same input. Confirm that
temporary managed processes have closed after both clean and replay runs.


## Manual merge recommendation

**NOT READY.** The generic prototype is usable for source-grounded
analysis, deterministic replay, identity and relationship inspection,
and compatibility draft projection. The live comparison recovers
material technical definitions and restores all four relationships.
Its proof system, registry and graph pass the integrity checks.

Two small reproductions define the highest remaining semantic risks.
The reviewer accepts the exact OpenAMIP license passage at bytes
62003–62174 as a technical definition. The source supports the license
as fact, with legal authority. For the input-power row at 162594–162699,
the text explicitly says “(if supported)” and the raw reply attests
`qualifications:"none"`. The same qualification failure appears for E's
signal-domain restriction and the PA re-enable rule. The OpenBMIP
caption at 181666–181913 also regressed from illustrative to a supported
definition. These decisions originate in assertion review and propagate
through otherwise valid graph and publication gates.

A matched run with complete Devstral weights will determine which of
these failures persist with the intended model. Its results are
currently unknown. The merge gate should focus on authority errors,
silently misrepresented conditions, and source-backed losses. Ordinary
unresolved applicability, incomplete extraction coverage, and damaged
tables can remain documented prototype limitations.

Suggested cumulative merge commit message

```text
Consolidate and stabilize source-grounded semantics in a validated IR
```
