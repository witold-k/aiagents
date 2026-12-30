# Establish which source occurrences can support each message

## Assignment

Read AGENTS.md first. Continue on `feature/catalogue-and-property-completeness`.
The code under investigation is `ee7dc3ee538e7f02b9e23e564bcd47922217e009`.
Record the actual starting HEAD. Keep the catalogue and field changes together
on this branch. Local incremental commits are authorized and required under
AGENTS.md. Do not push, split the branch, merge, open a PR or commit on master.
Use Rust for implementation, tests, recording, analysis and temporary tools.
Follow the 120-minute plan, including the final 20 minutes for verification
and handoff. Preserve evidence outside Cargo target directories.

Fix the two demonstrated evidence errors in the ordinary workflow and in
the saved readers. Make the same publication pass both the declaration
census and the evidence checks. Retain the five matched property gains and
legitimate cross-table details. The combined branch stays on hold until
this is demonstrated.

Read [the qualification review](docs/reviews/catalogue_and_properties.md),
[attachment results](docs/reviews/catalogue_and_properties/attachment-blocker.json),
[cabinet evidence](docs/reviews/catalogue_and_properties/cabinet-applicability.json),
[role probes](docs/reviews/catalogue_and_properties/catalogue-probes.json)
and [the backlog](BACKLOG_AGENT_TASK.md). The previous full assignment
is at `git show b343d67:NEXT_AGENT_TASK.md`. Its handoff is preserved at
`git show ee7dc3e:NEXT_AGENT_TASK.md`.

## 1. Reproduce both failures and establish a positive control

**CLEAN REQUIRED: NO** for diagnosis. Pin the source, original checkpoint
and sidecars, recordings, saved IR, published master and release hashes.
Use isolated copies. From the repository root, run the two commands
independently. Both should write a report and exit 1 on the preserved bad
publication. Distinguish an actual finding from missing input or tool failure.

```sh
out=$(realpath ../catalogue-qualification-20261230)
run=$(mktemp -d ../owner-proof-check.XXXXXXXX)
CARGO_TARGET_DIR="$run/cargo-target" cargo build --locked --offline --bin aifix_qualify
q="$run/cargo-target/debug/aifix_qualify"
"$q" owner-evidence-at "$out/field-directory-fields/document" entity:526 957 1058 \
  "$run/workshop.json" --expect-no-attachment
"$q" owner-evidence-at "$out/continued-register-fields/document" entity:459 871 904 \
  "$run/cabinet.json" --expect-no-attachment
```

Keep these baseline outputs immutable. Repeat the checks against newly
published candidate outputs. The historical control predating the catalogue
change passes these two checks while admitting two extra messages on each
fixture. The rejected [same-table patch](docs/reviews/catalogue_and_properties/unpromoted-attachment.patch)
also fails the full acceptance criteria. Preserve both as comparisons.

| Input | What must survive | What must be excluded from support |
| --- | --- | --- |
| Workshop | READ, STATE, REPORT. STATE command [526,531), one argument, original state=awake\|asleep witness [592,610). SPARE reserved. | The directory row [957,1058) including STATE [965,970) cannot support the command, its count or contract. Retain both field entries as data. |
| Cabinet | UNLATCH and the continued SEAL request [459,463) with zero arguments. NOTICE in the opposite direction. SLIP remains unresolved. | The value row [871,904) and cell [873,877) must supply no SEAL request facts or verified applicability. Preserve the value and its source under NOTICE if justified, otherwise unresolved. |
| OpenBMIP | Load `snapshot_master_v2_19af4ddc842d0274`. Preserve entity:331350, GPAPOWER allocation [331311,331361), matching detail code 2 [739799,739816), name [739831,739839) and empty command data [739854,739876). Preserve request cardinality 0..0. | No inference of ownership from spelling alone. The failed same-table experiment broke the 40-scope and default 18-scope raw cases as well as this saved master. |

These identifiers and byte spans are test evidence only. Add small
reproducible Rust regressions under tests/ before changing production.
CI must exercise the actual publication path without private directories
or a running provider. Keep the old control test at
`tests/qualification_tools.rs:398–479` with its two known false positives.
Add separate candidate assertions for both neutral documents. Check exactly
three true, zero false and zero unexpected ungraded operative owners in each,
and the actual identities, roles, directions, supported facts, prerequisites
and original evidence. Distinguish desired source behavior from facts the
baseline actually published. Preserve the genuine fact even when extra
citations must be removed, provided its remaining proof suffices.

## 2. Isolate both routes into the same erroneous proof

Use line numbers at ee7dc3e relative to `src/workflows/chunked_transform/`
as starting points. Trace the first incorrect decision and every consumer
to the final per-message JSON, with record and occurrence IDs.

1. **Repeated spelling.** In `semantic_ir/message_formalization.rs`,
   `Offer::with_direction` builds competing names from other projected
   declarations (1414–1447) and gathers both applicability proofs and
   repeated cells as anchors (1490–1579). Test the hypothesis that
   withdrawing a false declaration removes a competing name and exposes
   the same cell as a secondary anchor. Compare the same physical cell
   with the other projection admitted and withheld. A disappearing
   competitor supplies no affirmative evidence for the remaining owner.
2. **Incorrect applicability.** In the cabinet, turn 55 links a true
   statement about a value inside NOTICE to declaration 459. The quote
   [871,903) contains the spelling, but omits the enclosing owner sentence
   [772,830). The mention has no registered identifier cell. Inspect
   `document_applicability.rs::supported_entities` (124–173), the saved
   and active uses of `review.entities` in `mod.rs:4615–4705`, and the
   creation of `Applicability { verified }` in `semantic_ir/mod.rs:1088–1096`.
   Three recorded prompt variants returned the same bad assignment.
   Reproduce it with an affirmative scripted reviewer and test the
   production safeguard even when that reviewer stays wrong.
3. **Propagation.** Trace `interpret_with_profile` (4757–4868, 4930),
   `finish_with_parameters` (2496–2518, 2684–2707) and `Offer::bind`.
   Accepted secondary anchors join the operative proof, which feeds
   cardinality and the complete contract. Check how a field can retain
   its own valid citation while acquiring a bad prerequisite. Test the
   name route alone, the applicability route alone, both and neither.
   Demonstrate which records or graph edges each route changes.

## 3. Correct admission and validation in production

- Keep useful retrieval context. Before accepting a citation for a fact,
  establish the relation between the original occurrence, source role,
  subject, direction and relevant property. Examples of positive evidence
  include an independently bound declaration, a supported continuation,
  an explicit reference or corroborating allocation and detail information.
  Let the original source determine which relationship is justified.
  A matching name, proximity, enclosing span or affirmative model answer
  alone is insufficient. Neither a shared table nor a numeric code is a
  universal requirement. Use generic logic independent of identifiers,
  language-specific keywords, headings, layouts, fixture IDs and offsets.
- Separate a statement's truth from its applicability to a particular
  entity. Retain the original assertion, its occurrence and original review
  for audit. Withhold an unsupported relationship from active consumers.
  Do not auto-assign a replacement owner. Check dependent relationships,
  readiness and format exclusions for scope leakage. If only a foreign
  citation is removed, revalidate the remaining proof and dependencies.
  Withhold unsupported claims and expose their precise reason in the IR
  and JSON master. Protect unrelated facts, alternative owners and evidence.
- Reuse the same source checks at production admission and validation of
  both saved Semantic IR and self-contained JSON. Inspect
  `semantic_ir/mod.rs:3314–3367`, `supports_evidence` and
  `supports_reviewed_evidence` in `message_formalization.rs`. Membership in
  an offered excerpt or containment within a reviewed span alone cannot
  prove attachment. Test both model-supported and independently reviewed
  records. Keep source validation independent of output fingerprints.
- Separate reading an authentic cached decision from authorizing it for
  current use. Test replay of the exact old bad decision, interruption,
  resume, repeated publication and a previously denied decision. Preserve
  compatible saved inputs and negative review provenance. Never migrate
  checkpoints. Reject incompatible inputs explicitly. Strict offline replay, publication and generation require zero live
  inference. Distinguish those modes from online diagnostic replay. Keep production default-on.

## 4. Regression tests that distinguish a repair from lost coverage

1. Strengthen the independent checks around `src/bin/aifix_qualify/owner_state.rs`.
   The existing strict check catches direct citations and verified direct
   edges, while reporting enclosing spans separately. Check transitive
   `requires` paths and source subspans, widened or partially overlapping
   evidence. Tell context from actual support. A legitimate context window
   may contain unrelated cells. Removing a valid fact, expanding a quote
   or hiding evidence in a prerequisite must not produce a passing result.
   Assert report contents as well as command exit codes.
2. Keep the correct declaration intact and mutate a copy of an otherwise
   valid publication. Append a foreign citation alongside a valid one,
   transplant a verified applicability edge, alter a prerequisite or move
   a citation to another occurrence of the same spelling, one change at a
   time. Exercise both readers. Keep unrelated structure and integrity
   checks consistent so the expected failure is semantic. Verify an
   untouched positive and a harmless context-only citation alongside each
   class of negative control. An invalid supported claim must never reach
   readiness or verified output through either path.
3. Add a held-out neutral cross-table example with a valid link, plus
   cases with a changed detail code, reversed direction, incompatible role,
   same-spelling data in the same table and ambiguous ownership. Include
   a valid continued definition without a numeric code. Keep the historical
   GPAPOWER check in the fast development loop before long model runs.
4. Scan the surviving matched histories for other occurrences where
   dictionary cells or values share an operative name. Report confirmed
   wrong associations separately from merely repeated names. Inspect
   publication and consumer impact for every changed attachment. Do not
   edit the frozen reference or suppress failures to restore a count.

## 5. Production comparisons and results

Use the [recording instructions](docs/reviews/catalogue_and_properties.md#reproduction-and-handoff)
and existing Rust qualification tools. Compare the candidate with ee7dc3e
on byte-identical inputs, keeping the older merged control separate.
Run the two adverse documents through ordinary extraction on the pinned
local Qwen profile and verify the resulting publications. **CLEAN REQUIRED: YES** for fresh model-backed acquisitions in isolated directories. If
acquisition, review or request selection changes, also run fresh paired
cold and continuation-assisted Revision F trials. Start independent
servers, reproduce the matched 24-request prelude from 73 pinned members,
record each request/choice and first divergence, and replay each arm with
zero inference. Never replay a different prompt against an old answer.
For unchanged requests use exact replay first. The older merged runs
used 693 cold and 697 matched requests. Identify recordings by input and
hash, since two different arms each used 693 requests. No user production clean
run is needed to begin. Record missing providers and original receipts
honestly. Use the surviving completed checkpoint for the 682 history.

| Input | Prior branch result to preserve or explain |
| --- | --- |
| Revision F cold (661 candidate requests) | 199/756 primary, 149/371 field, 27 true, 0 false, 3 missed, 26 canonical wire identities |
| Revision F after the matched prelude (693 candidate requests) | 204/756 primary, 151/371 field, 35 projected, 30 true, 0 false, 29 canonical wire identities |
| Both Revision F arms | 12 complete directional contracts, 13 verified scopes on 12 identities, zero failed scopes |
| Label printer | 13/21 properties, 6/6 field facets. Track pre-existing SIZE, LOAD and PROOF issues separately. |
| Frozen 682 checkpoint | 201/756 on republication. Original raw receipts unavailable. |
| Offline production histories | D8 eight, D9 nine verified codecs, recovered raw IR ten scopes |
| OpenBMIP | 40 scopes across 16 identities, three wire pairs, both transports, separate 18-scope default case |
| Regression matrix | 19 compatible checkpoints, 38 accepted and 2 expected rejected saved masters, 107 independent historical consumer cases |
| Repository | 1,145 tests per debug, release and forced-color coverage profile, 69.15% line coverage at ee7dc3e |

Keep the five matched gains (H 78/80, w 535/542, y 547), y's conflicting
lists, the cold 0/O dispute and q/v/y gaps unless independently resolved.
Compare all 756 primary IDs, 371 field facets, 138 reference bindings,
52 supplementary IDs and separately graded conditional claims. Detect
losses hidden by unchanged totals. Preserve unaffected Rust APIs, source
and persistent test bytes, including E, B/P and r. Check the generated
Cargo libraries and independent consumers. Run formatting, strict Clippy,
release build, debug and release tests, forced-color coverage and the Rust
interpreter guard including task-owned temporary scopes.

Commit regression tests, implementation and qualification in reviewable
increments. Include a review and machine-readable results under docs/reviews.
In the handoff give a before/after table per history with true/false/missed
owners, incorrect direct and indirect citations and verified edges, valid
facts retained or lost, changed source spans and record IDs, property
counts, contracts, verified scopes/identities and failures. Give actual
calls by stage, live vs replay counts, tokens, cache behavior, time, tests,
coverage, exact commands, commit IDs, hosted CI status by revision, next
clean mode with parameters and manual merge recommendation. Distinguish
coverage gaps from regressions.

Keep this repair active until both negative cases and the positive
cross-table checks pass together or further progress is genuinely blocked.
If a provider or archive is missing, continue independent tests and
available qualification. Follow AGENTS.md to commit the outcome, record
blocked remainders with precise resume conditions and advance the queue
when warranted. The next actionable field work is I/i identification
versus empty query (105–108, 320–323), then conditional w coordinates.
Preserve separate before/after evidence for any additional task. Keep
the combined merge on hold for an unresolved attachment regression,
a broken historical control or a failed required check.
