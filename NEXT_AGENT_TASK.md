# Source-backed catalogue and property completeness

## Assignment and baseline

Read AGENTS.md first, then this file and BACKLOG_AGENT_TASK.md. Work on
`feature/catalogue-and-property-completeness`, created from merged master
`6eda1920ab6a732d613e29cbc226ecd6df36b244`. The user has merged the previous branch.
Record the actual starting revision. Local incremental commits on this
branch are authorized and required; do not push, merge, create a PR or
commit to master. Use Rust for all implementation, analysis, test helpers,
recorders and temporary experiments, including private and ignored paths.
Use ordinary shell only for inspection and orchestration. Follow the
120-minute active-work plan in AGENTS.md (approximately 100 minutes for
investigation/development and 20 minutes for consolidation), not a
120-minute sleep or an artificial call budget.

**Primary objective:** improve the correctness and completeness of the
ordinary published JSON master, not merely the number of generated Rust
modules, model proposals or successful tests. The previous branch already
established property-by-property proof admission; extend that capability
on actual remaining semantic losses. Fix the demonstrable catalogue
authority error first, then recover independently witnessed field facets
within the session. Do not start another broad extraction architecture
redesign.

Read the [field property review](docs/reviews/field_property_verification.md),
its [frozen queues](docs/reviews/field_property_verification/frozen-queues.json),
the [full property inventory](docs/reviews/field_property_verification/properties.jsonl),
the [binding matrix](docs/reviews/field_property_verification/bindings.jsonl)
and the [Rust-only closure](docs/reviews/rust_only_cleanup.md).
Reuse the existing aifix_qualify Rust commands.
The previous catalogue assignment was deferred for the cleanup and is
pinned at `git show 7862a7b:NEXT_AGENT_TASK.md`; its requirements are
carried forward below. Do not repeat the completed interpreter migration.
The old target-only evidence loss is documented; first locate surviving
original receipts and snapshots using the reviews and check hashes. Store
new evidence outside Cargo target directories. Do not overwrite or delete
the frozen source, private recordings, checkpoints or masters.

### Frozen reference points (different histories, not interchangeable)

| Measure | Merged reference |
| --- | ---: |
| Revision F primary properties, matched 697-call ordinary run | 199 uncontested / 756; 1 competing |
| Same reference: graded field facets | 146 / 371; 138 reference bindings covered by inventory |
| Revision F paired cold 693-call run | 195 / 756 |
| Revision F field 682-receipt replay | 196 / 756 |
| Ordinary Revision F verified scopes / identities | 13 / 12 |
| Complete directional contracts, matched 697-call run | 12 |
| D8 / D9 verified codecs (offline) | 8 / 9 |
| Recovered historical raw IR scopes | 10 |
| Historical OpenBMIP verified scopes / identities | 40 / 16; 3 wire pairs, 2 transport scopes |
| Saved masters / compatible checkpoints | 38 accepted + 2 expected rejections / 19 |
| Independent historical consumer checks | 107 |
| Tests per debug, release and forced-color coverage profile | 1,131 |
| Line coverage | 68.97% |

The 199/756 is a conservative property-grade count, not a fraction of
all message codecs. The 305 primary properties still needing independent
interpretation must remain ungraded until a source-grounded reference is
established. Do not change the frozen denominator or count unresolved,
competing, inferred-only or duplicate properties as uncontested gains.
Preserve separate supplementary and branch-scoped grades. The Rust-only
cleanup preserved these results and the merged master passed hosted Rust
CI. New branch CI is not yet a measured result.

## Phase 1 — catalogue authority (first actionable backlog item)

Start with the exact cold Revision F capture. The appendix fields
`trkMD` at [159031,159036) and `antStatus` at [159180,159189) are
ordinary data elements. Turn 123 classified their table as a message
catalogue. Turn 124 confirmed the classification and turn 125 admitted
both field rows as message declarations.
The request already carried the original Parameter, Description and
Units (Type/Format) headers and the appendix context. The erroneous
owners reached both discriminator and payload stages and lacked executable
scopes. The matched 697-request history has neither operative addition.
Distinguish cold acquisition from the continuation-assisted comparison.

The [independent workshop counter fixture](tests/qualification/fixtures/catalogue-authority/field-directory.md)
has three valid messages, a reservation and two field-directory entries.
`STATE` is printed twice in different tables. One occurrence defines an
operative message and the other names data inside a payload. Both original
occurrences must remain visible. Exact expected roles, source spans and
property witnesses are frozen beside the fixture. The 87-request ordinary
Qwen control acquired all three messages and incorrectly marked both
dictionary rows operative. Turns 37 and 38 classified the dictionary as a
catalogue. Turns 39 and 40 admitted the two rows. The requests included the
preceding real message catalogue inside the dictionary's introduction.
Use the [measured control](docs/reviews/field_property_verification/catalogue-control.json)
and distinguish its earlier table-role error from its later row decisions.
The [context contrast](docs/reviews/field_property_verification/catalogue-introduction-contrast.json)
corrected the neutral proposal when it used only the local introduction.
Both catalogue confirmations still accepted the dictionary. Qualify the
table and row checks together before activating an acquisition change.

## Diagnose the boundary

**CLEAN REQUIRED: NO** for recorded diagnosis. Use original source bytes,
isolated outputs and the existing checkpoint and receipt readers. Extract
the original table header, caption, context, row cells and source
coordinates. Compare what reached the table and group reviewers with the
expected evidence. Identify the first excessive admission and the later
admission, publisher and readiness checks that consumed it.

Start with `table_context` in
`src/workflows/chunked_transform/message_discovery.rs`. It selects up
to 1,000 bytes before the table within the current section. Both table
checks reuse that excerpt. Test using the preceding physical table boundary
to select the local introduction. Preserve explicitly linked continuation
context when comparing the results.

Reproduce the earliest wrong classification and all affected property
records before changing behavior. Check for legitimate continued tables
with misleading adjacent headings, lookup tables whose values are called
codes, messages using a generic identifier header, and field tables that
share a spelling with a message. Preserve catalogue authority that has an
independent source witness and preserve every original dictionary fact in
the evidence graph.

## Implement and qualify a generic correction

1. Bind whole-message authority to the specific original table and row.
   A field name, value dictionary or status code needs a separate operative
   declaration before becoming a message. When the evidence does not
   resolve that role, retain the original occurrence and its uncertainty.
2. Keep the existing identity model and original source citations. Reject
   stale and moved proofs through both standalone readers. Do not
   specialize behavior to Revision F, table names, expected owners or
   byte offsets. Preserve a documented distinction between a field
   directory and an operative catalogue even when the visible values match.
3. Exercise positive, negative and ambiguous neutral inputs. The frozen
   workshop case provides opposite roles for the same spelling. Add a
   held-out continued or damaged catalogue. Check the exact source
   occurrence and the resulting JSON, review receipts, unresolved gates and
   any executable artifacts.
4. **CLEAN REQUIRED: YES** for paired new ordinary Qwen acquisition.
   Reuse the pinned local profile and original bytes. Compare actual
   request bodies, choices, cache behavior, semantic records and generated
   output for cold and continuation-assisted histories separately. Replay
   matching receipts with zero inference. Record the first divergence
   and every unrelated source, API or verification change.
5. The cold native output must stop promoting the two appendix fields
   while retaining the genuine cold scopes and typed field support.
   Preserve the 0/O dispute, q authority gap and the cold absence of v and
   y unless a new independent source-bound decision explicitly establishes
   one of them. The 697-request path must preserve its owner inventory,
   13 verified scopes and independently retained field properties.
   Keep the D8 and D9 scope sets, the recovered ten-scope raw IR,
   the 19 checkpoint evaluations, 40 saved-master outcomes and the
   107 independent historical checks reproducible.
6. Run formatting, strict Clippy, release builds, the interpreter guard,
   full debug and release testing, and forced-color LCOV. Exercise the
   qualification through both publication paths. Record counts, elapsed
   time, any unsupported admissions, and coverage against the field
   property qualification.

## Phase 2 — independently recover lost field properties

After a qualified catalogue fix (or bounded diagnosis and a documented
blocker), prioritize the remaining **27 matching whole-field denials**
and **44 matching proposals without typed publication**. These refer to
the existing frozen queue; do not assume disjoint sets or treat the
numbers as gains. The 305 ungraded primary facets are the subsequent
reference-review queue, not evidence that they are already recoverable.

1. Reproduce the baseline field census and source-to-publication grades
   on available matched native and field histories. Preserve the full
   138-binding inventory, all 756 primary and 52 supplementary reference
   IDs, all applicable branches, and existing assurance. For every
   selected item identify its first failed boundary: retrieval/context,
   interpretation, owner binding, review, projection, serialization,
   readiness, or unsupported IR. Record exact owner occurrence, direction,
   field, property, condition, evidence spans, prior proposal/review and
   actual publication evidence. Rank actionable items by source evidence
   and dependency impact; do not spend the whole session auditing again.
2. Start with the two facets of `y.replyTo` at turn 611. An affirmed
   named binding shares its persisted ID with a positional field. Trace
   identity/merge/admission and both competing printed selector lists.
   Recover only separately supported semantic properties. Preserve the
   minimum-frame selector, the conflicting clauses, original evidence and
   incomplete full contract. Do not arbitrarily select one list, collapse
   positional and named identities, or grant full codec readiness.
3. Generalize the existing property-witness mechanism where the original
   declaration supplies a uniquely scoped binding and property. Retain
   independently supported type, domain, range, units, enum meanings,
   presence, defaults, omission, direction and guarded applicability
   separately, even after a broader field denial. Do not overrule an
   explicit rejection with the same unsupported claim; record individual
   reviews and conflicts and recheck modified bindings and evidence at
   both standalone readers. Do not infer a required field, unconditional
   rule or domain from a type marker or example. Check M's illustrative
   `enable` versus normative `0`/`1` disagreement in the worked-frame
   inventory, with an independent source assertion.
4. Choose the most promising remaining source-backed class across
   several owners, including a neutral held-out input. Prefer deterministic
   reuse/verification of exact witnesses over broad retries. If necessary
   compare small scoped property proposals and independently reviewed
   clauses on a real pinned local Qwen endpoint. Include negative and
   ambiguous controls (opposite direction, adjacent occurrence, wrong
   units/bounds, omitted condition, required vs recommended, case
   differences, conflicting enumerations). Verify binding and property
   separately; test tampered value, owner, guard and citations. Don't
   change the reference grade according to the candidate's output.
5. Aim for at least five *net new uncontested ordinary published* primary
   properties across at least three owners, with no lost supported
   properties, as a time-boxed development target, not a reason to weaken
   acceptance, cherry-pick or fabricate results. A generic correction
   that exposes a genuine previous conflict is useful, but report it
   separately. Document the concrete cause if the target is missed.
   Keep the full remaining queue in the handoff; do not stop after y or
   extrapolate one fixture to all fields. A wholly diagnostic gain does
   not meet the publication target.

## Phase 3 — experimental and regression discipline

- No extra LLM calls for JSON publication, standalone readers, code
  generation or offline replay. Default production extraction and
  publication stay enabled; no new feature-enabling switches.
- Use the existing pinned Qwen3 4B Instruct 2507 Q4_K_M setup and native
  launcher/recording tooling described in the reviews. Verify endpoint,
  exact weights, engine build, template, seed, context, temperature,
  inference budgets and app/cache profile. Compare merged control and
  candidate using identical inputs/settings within each history. Keep
  cold and continuation-assisted histories separate, and record actual
  provider calls and tokens. A scripted or replayed success is not a
  real model-backed production gain. If the original Devstral provider
  becomes accessible, run the backlog's paired comparisons on D8/D9
  copies; otherwise record the blocker once and continue real Qwen and
  available offline work. Never substitute Qwen receipts for Devstral.
- **CLEAN REQUIRED: NO** for baseline analysis, compatible checkpoint
  continuation and saved IR/JSON or exact receipt replay. **CLEAN
  REQUIRED: YES** (isolated new workspaces only) for paired fresh ordinary
  qualification of a changed catalogue acquisition path. Use the standard
  default invocation and existing documented `just rcleantest` /
  `just rreplay` recipes from AGENTS.md where applicable. Keep snapshots
  untouched, preserve sidecars, and do not migrate checkpoints. Record the
  exact commands and non-secret settings. Reject incompatible inputs.
- For each promoted fix, demonstrate the regression against the merged
  baseline when feasible, add mirrored Rust unit/integration tests, and
  qualify ordinary publication, saved IR and self-contained JSON
  generation. Demonstrate that blocked/partial fields are still published
  without enabling unsupported codecs. Check unchanged source-backed
  facts at property-ID/occurrence level, not just totals. Check exact
  generated module, persistent test and public API parity for unaffected
  scopes (including E's accessor, B/P indexing and r). An intentionally
  removed incorrect owner or blocked unsound contract is a documented
  semantic correction, not a silent regression.
- Recheck the D8/D9 original scope sets, both native historical recordings
  and their original field grades, the 19 checkpoint and 40 saved-master
  matrices, recovered raw IR if available, 107 independent wire checks,
  OpenBMIP wire-pair and transport support and the independent Cargo
  consumer. Preserve previous M transmit cardinality and unit, L
  conditional-presence, c epoch-time, shared receive policy and empty
  comment guards. Exercise interruption/resume, repeated publication and
  zero-call offline replay. Run repository formatting, strict Clippy,
  release build, debug/release suites, forced-color coverage, and Rust
  interpreter guard including task-owned temporary scopes. Run generated
  library checks if output changes. Report lost/inaccessible original
  archives without silently replacing them.
- Use a measured initial time box of roughly 30–40 minutes for catalogue
  diagnosis/implementation, then reassess real runs and the property queue.
  Reserve final 20 minutes for verification and handoff. If blocked after
  bounded investigation, commit the reproducible state, move the blocked
  remainder to BACKLOG_AGENT_TASK.md with its resume condition, and pursue
  the next actionable part (property review, then source coverage or
  independent worked-frame checks). Continue autonomously under AGENTS.md;
  do not sit idle waiting for an unavailable model or archive. If all
  appropriately scoped work is exhausted, report why. Keep a single active
  assignment and move backlog entries consistently. Do not widen to Rust
  ergonomics or broad multi-owner extraction experiments prematurely.

## Deliverables and mandatory results statistics

Write a review and machine-readable result ledger under docs/reviews,
using Rust for custom measurement. Report results against a pinned
control, with separate rows for cold Qwen, continuation-assisted Qwen,
ordinary acquisition, diagnostic probes, exact replay, D8/D9, independent
fixture and other archive inputs. Mark unavailable/not measured explicitly.

- Catalogue: exact true/false/missed operative declarations, ambiguous
  and illustrative occurrences, preserved field-directory entries,
  projected identities, canonical wire identities, and changed owner
  evidence. Include the adverse workshop and held-out control.
- Property quality: per-owner and per-property before/after, binding
  count, total supported primary properties / 756 and field facets / 371,
  supplementary / 52 separately, new/lost/conflicting/unknown properties,
  untouched original reference IDs, adjudicated subset of the 305
  ungraded items, remaining queue and first-loss boundary. Include source
  witnesses and JSON record IDs for every claimed gain; distinguish
  regained field information from complete contracts and verified facts.
- Production: complete directional contracts, typed records and fields,
  indexed/conditional families, relationships, open operative obligations,
  termination reason, verified scopes and identities by kind, failures,
  blocked scopes and public API/output byte deltas. Keep source-semantic
  assurance and independent executable verification distinct.
- Efficiency: actual calls by stage, cache hits, prompt/completion tokens,
  wall time, requests per newly admitted property (or not applicable),
  live vs replay counts, input hashes and pinned binaries/provider profile.
- Regression: actual test counts by profile, coverage, guard results,
  archive comparison outcomes, independent wire results, generated crate
  and hosted CI status. List all intentional changes and regressions.
- Report actual elapsed development and consolidation time, incremental
  commit IDs, remaining blockers, updated task/backlog handoff, explicit
  CLEAN REQUIRED YES/NO with next local command and manual merge
  recommendation. Preserve the acknowledged Devstral/archive limitations
  as separate qualification remainders, not blanket vetoes of unrelated
  proven improvements. A real semantic regression or failed CI is a
  merge blocker. No merge or PR.

