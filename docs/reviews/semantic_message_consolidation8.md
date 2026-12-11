# AIAGENTS8 semantic consolidation and implementation readiness

The starting master was `9ad097dcb4b149b434ae8425f46d74f61af40213`. The branch is
`feature/semantic-message-consolidation`. This cycle kept the existing
message index, assurance vocabulary, payload types and dependency checks.

The OpenBMIP fresh comparison corrected two dangerous false-empty contracts.
The selected request now has one required field and its successful response
has one optional field. An independent source review also supplied the
required Get Polarization response value. OpenAMIP gained independent
ownership evidence for two existing model-supported bindings and an
explicit relationship between the interval message and the report it governs.

## Source decisions

| Case | Original evidence | Resolution |
| --- | --- | --- |
| OpenAMIP `F` | §2.3 Table 2-1, original bytes 70204–70764, defines the Modem-to-Antenna command. Revision E records an editorial change and the §2.8 example uses the command. | The operative row is absent from the raw checkpoint and supplied by the existing saved catalogue review. Its `time=` field is optional and accepts a decimal value in seconds since the GPS epoch. The rule executes immediately when the field is absent or earlier than the current clock. |
| OpenAMIP `X`, `Y`, `x`, `y` | §2.3 gives separate Modem-to-Antenna `X` and `Y` rows. The second row beneath `Y` is part of the same original rowspan. §2.8 contains use examples. The Antenna-to-Modem catalogue defines `y` for replies or asynchronous sending and marks `x` reserved. The `X` row also has a conditional lowercase `x` reference for ARINC 791. | The reviewed catalogue contains the uppercase declarations. The alleged duplicate uppercase occurrences did not reproduce. Upper- and lowercase spellings retain their separate scopes. The reserved/conditional wording for lowercase `x` needs further authority review before generation. The `X` message carries one fixed vendor string when sent. Neither that payload nor the open-ended and standard key families in `Y` yielded a complete automatic contract. |
| OpenBMIP `SBANDSEL` | §2.5 gives worked command and reply frames with code 7. Table 2-9 uses code 7 to refer to the current definition in §2.7.5, where Table 2-15 confirms its name and code. | The saved review distinguishes the worked occurrence (entity 325403) from the current catalogue occurrence (entity 331675). No canonical equivalence was asserted. The repeated spelling remains visible. |
| OpenBMIP `GPRODUCTID` | Table 2-9 names code 3 and §2.7.1 Table 2-10 repeats it and specifies the command and response data. | The raw checkpoint's two classifier categories refer to the same physical cell. The saved catalogue review supplies message authority at that cell while retaining both original labels. The raw conflict persists. |
| Other OpenBMIP ambiguity | The source attached to entity 970553 requires sending an existing `SLOSCILLATOR` command when certain XML tags are present. The catalogue's `GFAULTSTATUS` entry for code 1 also carries a section reference inconsistent with its code and detailed section. | The source for 970553 is a conditional reference, and its conflicting classifier labels remain visible. No new group was created for these occurrences. |

A literal original-row census found all 27 nonreserved names from the
OpenAMIP sender tables and all 25 function names from OpenBMIP Table 2-9
in the saved-evidence indexes. The counts measure spelling coverage of
those tables. The indexes also contain extracted references, reserved
material or additional declarations. For example, the OpenAMIP index
retains a reserved `D` entry. Two fresh advisory Qwen reviews on exact
excerpts were kept outside the authority path. They overstated the role
of the worked OpenBMIP occurrence and did not reliably separate the
OpenAMIP lowercase and historical evidence.

## Ownership and payloads

The 57 OpenAMIP inventory definitions are original table rows. In the
saved replay they have 71 linked parameter assertions, 17 unresolved
assertions and 44 literal properties. Those counts describe the parameter
inventory. The annex includes dynamic values, configuration properties
and status response descriptions. Table A-4's integer GPS `time` has its
own range. The operative `F` row specifies a decimal `time=` field with a
different scope, so transferring the annex's type or range would be
incorrect. A reply can reference an annex parameter family and still
require an explicit interpretation of the reply selector and field
applicability. The review did not assign annex rows by spelling or
proximity.

OpenBMIP's saved replay contains 21 source-backed parameter assertions
that the inventory cannot link to standalone definition rows. The
representative §2.7 declarations describe outgoing and successful
response data in separate slots of each command table. The legacy
standalone inventory still reports zero definitions under the matched
configuration. The typed path uses the original detailed message tables
directly. The resumed checkpoint did not lose the source rows, and its
older formalization reviews were withheld by the existing fingerprint
check. Fresh bounded review established current typed records without
rerunning document extraction or changing the table classifier.

| Task | Independent source finding and bounded contract |
| --- | --- |
| OpenAMIP `a` outgoing | §2.4 Table 2-2 requires one integer at position zero, in seconds. Zero suppresses repeats. The antenna requests periodic modem `L` reports. The reviewed `controls_period_of` relation has both canonical endpoints and cites the original request clause. |
| OpenAMIP `F` outgoing | §2.3 permits zero or one parameter, with the exact key and decimal form described above. The implementation uses a caller-supplied clock in compatible units to evaluate the immediate-execution rule. |
| OpenBMIP `SPOLARIZATION` outgoing | §2.7.23 Table 2-34 and the uppercase note establish one of `H`, `L`, `R` or `V`. An internal polarization switch is required for the request to apply. The selected behavior requests the decoded setting and does not model physical completion. |
| OpenBMIP `SPOLARIZATION` successful response | The operative prose explicitly enumerates the same values and permits omitting the value. The prose resolves the punctuation error in the response cell. The request's required field and the response's optional field are independently bound. |
| OpenBMIP `GPOLARIZATION` successful response | §2.7.22 Table 2-33 gives one of four uppercase values. The empty slot in the same table belongs to the outgoing request. The fresh automatic arm withheld the response, and the independent review supplied the required enumeration. |

The initial live OpenBMIP control admitted zero fields for both
`SPOLARIZATION` directions by accepting braces inside a response
alternative. The final candidate requires an exact original empty-value
cell, a qualifying slot label and directional review. It rejects a
contradictory sibling response label as grounds for using the wrong slot.
The focused response context retains qualifying original prose. The new
candidate preserves the genuinely empty Get Polarization request and
withholds its unclear automatic response. The IFL request retains a
model-supported `status` field. Its `cause` free string and the exact
binding of both fields still block a complete contract.

## Matched evaluation

Raw replay and replay with saved catalogue/discriminator/formalization
evidence were run on both revisions. Each source and checkpoint was held
constant within its comparison. Both final raw and saved replays were
repeated, and all four before/after IR files and all repeats were
byte-identical. Independent reviews were run in separate read-only
replays. Master rejects the exact same canonical review input at the
review schema check. Adding this evidence measures what the new admission
path can use. The automatic change is measured in the separate live
comparison.

Raw inputs index 11 OpenAMIP and 5 OpenBMIP physical message declarations
on both revisions. They have 11 and 4 resolved canonical identities.
The raw OpenBMIP arm retains one category conflict and one same-spelling
pair. Zero typed payload facts and zero inference calls were recorded in
either raw arm.

### Saved replay and independent review

The baseline columns are the saved-evidence replay on master, which the
feature reproduces. The final columns add independently source-checked
review records to that exact saved checkpoint. Operative counts below
require an admitted original catalogue role, reviewed wire authority or
an operative semantic record. Index counts include other candidates.
Completed contracts count outgoing and response profiles. Ready messages
count unique identities with at least one passing bounded payload profile
under the applicable assurance policy. Typed message facts exclude
structural subjects, unknown records and document framing.

| Metric | OpenAMIP baseline | OpenAMIP final | OpenBMIP baseline | OpenBMIP final |
| --- | ---: | ---: | ---: | ---: |
| Indexed declarations | 33 | 33 | 39 | 39 |
| Operative declarations with admitted evidence | 25 | 25 | 35 | 35 |
| Resolved canonical identities | 33 | 33 | 38 | 38 |
| Confirmed message equivalences | 0 | 0 | 0 | 0 |
| Unresolved identity ambiguities | 0 | 0 | 1 | 1 |
| Identity conflicts | 0 | 0 | 1 | 1 |
| Parameter definitions | 57 | 57 | 0 | 0 |
| Model-supported parameter bindings | 6 | 4 | 0 | 0 |
| Independently reviewed parameter bindings | 0 | 2 | 0 | 3 |
| Complete payload contracts | 3 | 3 | 0 | 3 |
| Typed message facts | 20 | 21 | 0 | 13 |
| Confirmed message relationships | 1 | 2 | 0 | 0 |
| Payload-generation-ready messages | 3 | 3 | 0 | 2 |
| Full-wire-generation-ready messages | 0 | 0 | 0 | 0 |
| Independently verified Rust implementations in this cycle (message identities) | 0 | 2 | 0 | 2 |
| Replay inference calls | 0 | 0 | 0 | 0 |
| Fresh semantic review calls in this mode | 0 | 0 | 0 | 0 |
| IR construction time in ms (single run) | 67 | 69 | 222 | 243 |

The AMIP model-supported count falls because the explicitly supplied
review supersedes automatic records for the two outgoing subjects.
The saved checkpoint still holds the model evidence. The final
review-only gate prepares two outgoing OpenAMIP tasks and one outgoing
plus two response OpenBMIP tasks. Timings are IR construction from the
diagnostic log, including validation. They are single-run observations.

### Bounded fresh semantic review

Both revisions resumed the same completed checkpoint per protocol and
reviewed the same five targets. OpenAMIP used the discriminator-sweep
checkpoint to allow fresh reviews for `A`, `F`, `X`, `Y` and `a`.
OpenBMIP used the saved checkpoint for both polarization directions and
the outgoing IFL permission request. The matched OpenAMIP IRs were
byte-identical. For OpenBMIP the equal contract counts conceal a material
correctness difference.

| Metric | OpenAMIP master | OpenAMIP feature | OpenBMIP master | OpenBMIP feature |
| --- | ---: | ---: | ---: | ---: |
| Model-supported bindings | 4 | 4 | 1 | 3 |
| Reported complete payload contracts | 3 | 3 | 3 | 3 |
| Source-correct contracts among those reported | 3 | 3 | 1 | 3 |
| Typed message facts | 19 | 19 | 12 | 14 |
| Bounded-ready message identities | 3 | 3 | 2 | 2 |
| Full-wire-ready message identities | 0 | 0 | 0 | 0 |
| Fresh semantic review calls | 22 | 22 | 33 | 35 |
| IR construction time in ms (single run) | 48 | 44 | 220 | 225 |

Fresh extraction calls totaled zero. The two advisory identity-review
calls and three downstream generation calls are additional to the
formalization counts.

## Downstream Rust verification

Five reviewed contexts produced deterministic payload codecs, with bounded
behavior lowering for the three rule-bearing tasks. Original-specification
expectations stayed in separate Rust test files and never entered the
generation prompts. The existing external verifier compiled and ran the suites
with `bwrap --unshare-all`. The framework repository contains none of the
generated modules, sources, checkpoints, review files or test artifacts.

| Context | Independent checks |
| --- | ---: |
| OpenAMIP interval and repeat-suppression rule | 3/3 |
| OpenAMIP execution-time binding and immediate rule | 3/3 |
| OpenBMIP Set Polarization request and capability rule | 3/3 |
| OpenBMIP Set Polarization optional successful response | 3/3 |
| OpenBMIP Get Polarization required successful response | 2/2 |

Qwen3 4B was also asked to emit only the Set Polarization capability
function from the prepared behavior context. The first attempt called a
nonexistent `Value::as_text` API and used a parameter ID as the state
name. Two repair attempts using compiler feedback and the typed API
still failed compilation. The deterministic lowering passed without
repair or manual edits to the generated Rust. The evaluator authored the review inputs, independent expectations and
repair prompts. User interventions totaled zero. The tests cover the prepared caller-token API,
including presence, value domains, canonical round-trips and bounded
rules. The API chooses finite decimal values and rejects malformed or
unexpected tokens at this boundary.

Full-wire generation stays blocked. OpenAMIP needs verified endpoint
and framing scope, extension handling for unknown trailing parameters,
message and frame error behavior, and the state dependencies of a full
`F` implementation. OpenBMIP needs the binary header and direction
fields, selected transport framing and integrity, exact terminator and
length rules, success/error response handling and transaction timing.
The source describes these concerns in §2.2, §2.4, §2.6 and §2.7. The wire gate also treats wire-level value domains, units, presence, cardinality
and defaults as unresolved even when a bounded logical payload supplies
corresponding facts.

## Reproduction and branch checks

The documented wrapper path `/opt/cide/native/wrapper/bin/` was absent
and the configured endpoint was initially closed. The existing CIDE
v0.13 release wrapper in the workspace started llama-server build 11632
(commit `62df1815b`) on the RTX 5080. The run used 16 CPU threads, one
inference slot, seed 2738 and a 28,000-token context. The Qwen3 4B
Instruct 2507 Q4_K_M weights matched SHA-256
`3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597`.
The model was already present. The bounded endpoint listened on loopback.

Under the supplied workspace, `../aiagents8-evaluation` holds the
commands, input and output hashes, logs, inspect output, review inputs
and independent suites. Its `replay.sh`, `live.sh`, `review.py`,
`metrics.py` and `prepare_generation.sh` record the exact modes.
The originals remain in `../aiagents7-evaluation`. Fresh semantic
review wrote only isolated checkpoint copies. Original source and
main checkpoint SHA-256 values were checked before and after read-only
replay.

| Input | OpenAMIP SHA-256 | OpenBMIP SHA-256 |
| --- | --- | --- |
| Original source | `03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81` | `39ce8c614b134e61ca25621f64ef517ff9773f7aafbf247a52133ffb04479fc8` |
| Raw main checkpoint | `3b213db3475e159547acf7bbb843b0294656b067a5d4dc548d24f74e376c129e` | `a37a50e564ef3ac4d8cf707570531eb6a2ec9cf80a49ce0e9c4b7552448159c5` |
| Saved main checkpoint | `9760027a77ca835a99c1a1b7db420b8937b66a3637effd14717efceab97bb7a1` | `9e928f50f43c413ca071e6514fb5fb076df9320d57365b1004688714fd86ecd0` |

The repository checks used `cargo fmt --all -- --check`,
`cargo test --all-targets`, `cargo clippy --all-targets -- -D warnings`
and `just build-release`. Formatting, strict Clippy and the release build
passed. The debug and release suites each passed all 614 tests. The `rbuild` recipe also pulls and installs, so this
feature used the documented no-pull/no-install release recipe.

The next development task is to recover and verify both IFL permission
fields, then model the result and send prerequisites that govern
calibration status. This gives one transaction with an actual cross-message
condition for independent tests before attempting its full binary wire path.
