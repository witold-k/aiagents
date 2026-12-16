# AIAGENTS12 reliable automatic semantic completion

## First cycle

**NOT MERGE-READY.** The single fresh acquisition located 29 of 31 reference
families. It failed to establish shared text framing and emitted zero
application Rust modules. The follow-up recovery is covered by a synthetic
source-to-Rust test. The final implementation has not received a second
fresh model-backed evaluation.

## Starting revision and evidence

Master was independently checked at `84a61758ab706809037e4ffde7d4880e6a35d8c1`.
The feature branch was already checked out and published at `d6d9030` when
this session began. It contained milestones `44e6d0e`, `a4f792e`,
`39a13be`, `edb3cb1` and `d6d9030`. Development continued on that branch.

The reported December Devstral failure had a same-schema checkpoint entry
for document framing with fingerprint `501b916e64d3506a` and empty records.
The saved AIAGENTS11 OpenAMIP lane has a successful framing review with the
same fingerprint and exact original evidence at bytes 64164–67318. These
two checkpoints establish that the original offer can retrieve relevant
prose and grammar. The failed Devstral model replies were unavailable.
Its exact initial parse or validation failure remains unknown.

The original source states the ASCII encoding, line endings and comment
syntax in prose. Its converted grammar has malformed message and whitespace
productions. A closed literal parser must reject the damaged rule. The
original workflow needed a joint proposal, field separation interpretation
and affirmative semantic review, and saved an empty review on failure.
Completion reused that empty review and withheld the dependent wire stages.
The document-level cache entry was a consequence of an unsuccessful
interpretation and then prevented fresh interpretation.

The single fresh candidate run produced a more specific trace. The first
joint framing proposal failed evidence-reference validation. Its retry
failed JSON parsing. The candidate then exhausted the stage without
calling the focused prompts. Its independent binary acquisition returned
an unsupported interpretation. The checkpoint held an explicit exhausted
attempt with no admitted framing. Shared wire interpretation reported
`prerequisite_missing:document_framing`. Completion had no eligible
discriminator work after local semantics converged. The test
`document_wide_framing_can_complete_with_an_empty_message_index` exercises
those same two failure classes, focused recovery, source-evidence binding,
the dependent wire stage, an inference call limit and checkpoint replay.

## Changes and qualification

- Shared framing uses bounded original prose, table and grammar excerpts.
  Focused acquisition can recover encoding, frame endings and comments
  after joint replies fail. Citation validation and the shared source
  review still gate publication. Explicit comment prohibition, unresolved
  applicability and conflicting interpretations have distinct handling.
- The literal grammar parser reads finite BNF and quoted EBNF alternatives
  and ASCII numeric ABNF values. Text receive rules get separate review
  when a joint review rejects the combined interpretation.
- Completed and exhausted attempts are distinct from semantic records.
  An exhausted proposal is eligible for reconsideration after the model
  profile, relevant source or semantic dependencies change. Successful
  reviews retain their evidence. Matching checkpoint and in-process cache
  outcomes stay scoped to the evidence and dependencies.
- Catalogue selector review can retry an invalid column response with a
  separate prompt. Plain text declarations can enter discriminator review
  once shared text syntax is admitted. Row authority review uses exact
  source coordinates for unambiguous HTML rowspan groups.
- The manifest distinguishes source requirements, preparation and
  lowering. It counts only artifacts in the current manifest. Unknown
  applicability remains visible and the verification gates still apply.

The synthetic CLI fixture acquires a declaration, framing, payload and
wire syntax from a new document using a local deterministic provider.
It compiles an emitted codec with warnings denied and checks its output
bytes, exact selector case, trailing whitespace, invalid selectors,
missing terminators, excess fields, and non-ASCII input. An offline
checkpoint replay reproduces the Rust bytes with the fixture provider
closed.

## Single fresh run

The managed CIDE run used the release binary for `d6d9030` and Qwen3 4B
Instruct 2507 Q4_K_M. The configured Devstral weights were unavailable.
The local wrapper used one slot, 16 inference threads, seed 2738,
28,160 effective context tokens and a configured 4,096-token server
prediction cap. The run started on 2026-12-16 at 12:40:58 UTC and exited
successfully at 12:50:21 UTC. The earlier success in process status
includes the recorded semantic failure. The run used normal workflow
defaults with optional diagnostic modes disabled.

| Metric | User's reported December Devstral fresh run | AIAGENTS12 Qwen fresh run |
| --- | ---: | ---: |
| Projected message entries | 42 | 32 |
| Correctly anchored reference families | unreported | 29 / 31 |
| Operative identities | unreported | 24 |
| Canonical selector families | unreported | 0 |
| Typed records | 190 | 133 |
| Model-supported facts | 99 | 61 |
| Structural facts | 42 | 30 |
| Typed wire discriminators | 0 | 0 |
| Complete directional payload contracts | 12 | 5 |
| Generation-ready message scopes | unreported | 0 |
| Generated Rust modules | 0 | 0 |
| Independently verified application scopes | 0 | 0 |
| Independently verified application identities | 0 | 0 |
| Catalogue provider calls | 24 | 42 |
| Formalization provider calls | 219 | 180 |
| Formalization cache hits | 27 | 24 |

Catalogue reported 58,052 prompt tokens and 602 completion tokens in
11.448 seconds. Formalization reported 116,117 prompt tokens and 8,297
completion tokens in 59.993 seconds. The managed server logged 399
provider launches across the whole run. Its aggregate timing reported
337,086 evaluated prompt tokens after prompt caching and 93,109
completion tokens. The full wall-clock runtime was 9 minutes 23 seconds.
The single fresh sample and different model weights preclude a reliability
or matched-cost conclusion.

## Saved-evidence checks

The AIAGENTS11 OpenAMIP and OpenBMIP saved-input evaluations are separate
from fresh acquisition. Offline lowering and independent acceptance
verified 9 OpenAMIP application scopes for 8 identities and 38 OpenBMIP
application scopes for 16 identities plus both transport scopes. The
OpenBMIP oracle covers three matched current-version request and success
codec pairs and retains its explicit outgoing status policy. These checks
used source-derived acceptance expectations, left emitted Rust intact,
and supplied no semantic facts to acquisition.

## Remaining work

Fresh source-to-Rust verification remains open. General mixed-format
applicability, wider transport policy, continued and damaged declarations,
branch-owned payloads, and resumable partial substeps still require work.
The typed generator subset and independent verification requirements
remain in force. The next local evaluation should use a new isolated
workspace and the user's configured model.

```sh
export PATH="/opt/cide/native/wrapper/bin:$PATH"
command -v llama-server
just build-release
just rcleantest "$FRESH_BUILD_DIR" "$SOURCE_DIR/OpenAMIP-Standard-Version-1-17-Revision-F.md"
```

The managed Qwen run and verification material are under
`/data/codex-workspace/aiagents12-evaluation`. The `fresh-amip` directory
contains the pinned executable, full log, source, checkpoint, Semantic IR,
coverage audit, manifest, empty Rust collection, independent reference
matrix, inference telemetry and hashes. The zero-artifact collection
compiles with warnings denied and supplies no fresh application acceptance.

## Proposed merge request

### Recover document framing and track dependency-driven semantic completion

Fresh extraction repeatedly stopped before wire generation because a failed
document framing attempt was cached as an empty review. The branch separates
attempt outcomes from admitted records, retains evidence-backed successful
work, and reconsiders affected requirements after their inputs change.

Framing acquires and validates independent properties from original source
excerpts. The completion scheduler accounts for shared prerequisites and
bounded retries. Readiness reports applicability and lowering separately,
and the manifest counts current-run artifacts. The synthetic CLI regression
exercises fresh acquisition, Rust compilation with warnings denied,
independent behavior checks and byte-identical offline replay.

The sole live OpenAMIP run tested `d6d9030`. It anchored 29 of 31 reference
families, established zero typed wire discriminators and generated zero
application artifacts. Subsequent recovery changes were evaluated through
fixtures. The original Devstral response is unavailable, so its exact failure
category remains unknown. Mixed-format applicability and difficult declaration
and payload ownership remain open.

**Merge recommendation: hold.** The branch needs fresh qualification of
automatic framing, discriminators and independently verified generated scopes.
The saved-input OpenAMIP and OpenBMIP results remain a separate evaluation.

Proposed squash subject: `Recover source-backed framing and bound semantic completion retries`

## Consolidation checks

The resumed checkout was clean apart from a pre-existing untracked
`Cargo.lock`, which was kept local. The CLI replay fixture now checks
that schema 33 is rejected with a clear error and remains byte-for-byte
intact. Formatting, strict Clippy and all 705 tests passed. The pinned
fresh executable and the archived run artifacts matched their recorded
SHA-256 hashes. The release build uses `just build-release` so it neither
pulls code nor installs files outside the workspace.

The inherited artifacts establish the live run's wall-clock time and
the Git history records engineering milestones. They do not establish
continuous active development or a timed 20-minute consolidation window.
No second live run was started during this verification.

The optimized release build completed. The rebuilt release lowering tool
passed the saved-input OpenAMIP and OpenBMIP acceptance suites with no
unverified artifacts in either ledger. The suites recompiled emitted Rust
with warnings denied. Output and logs are under
`aiagents12-evaluation/offline-final` and `offline-final.log`.

## Continuation and single fresh validation

**NOT MERGE-READY.** The continuation recovered the unpublished commits
`d2db0fe` and `a7418a4c73fee6dfcf0179da8b6798c15e7bbb37` on the existing
feature branch. The origin tip was independently confirmed at `1767efa`.
GitHub accepted its published pinned host key and rejected public-key
authentication. The continuation commits remain local.

The one fresh run in this cycle used the release production code at
`a7418a4c73fee6dfcf0179da8b6798c15e7bbb37` and the CIDE v0.13 native wrapper
from the workspace archive. The configured system wrapper path was absent.
The run invoked normal extraction with debug logging. It retained the
default table, structure, semantic, assertion and relation stages. The
first cycle had disabled those stages for its run, so the two Qwen results
also differ in workflow configuration.

| Input | SHA-256 |
| --- | --- |
| Pinned release binary | `842778bb14ce1a83416b1a91a48491208fc787ac4d022c0c109943e274edf0e7` |
| Original Markdown | `03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81` |
| Qwen3-4B-Instruct-2507-Q4_K_M.gguf | `3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597` |

The server was llama.cpp build 11632, commit `62df1815b`. Configuration
requested context 28,000, one slot, seed 2738, 16 threads, 999 GPU layers
and a server prediction default of 4,096. The effective slot context was
28,160. Individual workflow requests applied their own output caps, including
512 tokens for framing.

| Fresh OpenAMIP metric | First cycle at `d6d9030` | Continuation at `a7418a4c` |
| --- | ---: | ---: |
| Projected message entries | 32 | 29 |
| Correctly anchored reference families | 29 / 31 | 26 / 31 |
| Operative identities | 24 | 21 |
| Canonical selector families | 0 | 0 |
| Typed wire discriminators | 0 | 0 |
| Complete directional payload contracts | 5 | 5 |
| Generation-ready message scopes | 0 | 0 |
| Generated application Rust modules | 0 | 0 |
| Independently verified application scopes | 0 | 0 |
| Independently verified application identities | 0 | 0 |

The continuation retained 434 source-attributed assertion candidates with
288 distinct statement and evidence pairs. The reference comparison left
`G`, `I`, `N`, `R` and `r` unanchored. The fresh process exited successfully
after 12 minutes 58 seconds. It reported `no_progress` after two completion
passes with call and time budgets available.

| Run phase | Provider calls | Cache hits | Prompt tokens | Completion tokens | Elapsed |
| --- | ---: | ---: | ---: | ---: | ---: |
| Catalogue | 42 | 0 | 63,177 | 622 | 12.929 s |
| Formalization | 164 | 21 | 111,176 | 7,256 | 53.034 s |
| Whole run | 453 | — | 543,518 | 132,188 | 12m 58s |

The full request and response trace reconciled all 453 server launches.
The provider evaluated 384,704 prompt tokens after prompt caching. The
fresh Rust collection compiled with warnings denied and contained zero
application scopes to acceptance-test.

### First implementation blocker in the continuation

The initial joint framing response returned quotation strings as citations.
Some did not resolve exactly. The constrained joint retry instead returned
numbered citations, correctly proposed ASCII and LF / CRLF, and incorrectly
proposed that the comment introducer was absent. The cited prose explicitly
describes `#`. The initial separator answer made another evidence-reference
error. Its constrained fallback supplied valid citation numbers but proposed
space, LF and `#` as field separators. The final review returned
`{"entailed":false}`. The shared text syntax prerequisite, discriminator
review, text wire preparation and lowering therefore remained unavailable.
The separate packet attempt reported unsupported interpretation. The trace
locates the text failure in citation validation, role interpretation and
review admission. The malformed grammar was present in the retrieved
source excerpts.

The catalogue trace exposed a separate loss of declaration anchors. The
model assigned neighboring descriptions to the exact cells for `G` and
`I`, then supplied a paraphrase or a placeholder during row recovery.
For `N` and `R` the row recovery returned descriptive names. Exact cell
binding correctly rejected these replies. The `r` recovery returned the
identifier together with the description as the leading name. The post-run
catalogue correction
offers numbered spellings when a single-row review returns an unbindable
name or copies the complete multiword cell as its leading identifier.
Each option comes from the original identifier cell. The constrained review
can decline, and Rust checks the returned option against that cell.
The synthetic fixtures cover out-of-range choices, case-sensitive
declarations, rowspans and a legitimate identifier consisting of two words.

The post-run change asks a focused comment question when joint recovery
claims absence. It distinguishes complete frame endings and comment
introducers from separators and retries a conflicting separator proposal
once. A prefix of a longer ending can still be a separator when supported.
The initial separator request now constrains citation numbers and preserves
the choice between a finite literal rule and explicit tokens. A malformed
final framing verdict can receive one grammar-constrained retry. A valid
negative verdict still prevents admission.

### Evidence for the post-run revisions

- The recorded-prefix test sent the original two model replies to the
  corrected release using a copy of the exact source and checkpoint.
  The next provider request was the grammar-constrained comment question.
  The fixture deliberately stopped there, and the checkpoint classified
  the resulting error as an interrupted inference infrastructure failure.
  The previously admitted reviews and catalogue declarations were unchanged.
- The synthetic provider test exercised invalid citations, apparent joint
  recovery, a conflicting separator proposal, and a malformed review.
  The workflow then admitted shared wire syntax and a case-sensitive
  discriminator, emitted a Rust codec, compiled it with warnings denied,
  passed independent behavior assertions, and replayed the same Rust bytes.
- Deterministic identity replay of the actual fresh checkpoint preserved
  the input and checkpoint hashes and reproduced the empty Rust collection.
- Saved-input tests separately verified nine application scopes for eight
  OpenAMIP identities and 38 application scopes for 16 OpenBMIP identities.
  OpenBMIP also verified both transport scopes and three paired request and
  success-response codecs. The emitted Rust passed warnings-denied
  compilation and matched the established source, contract and Rust bytes.
- Formatting, all 710 Rust tests, strict Clippy and the release build passed.
  The release build uses the repository-local `just build-release` target.

The trace, exact input hashes, executable, logs, model configuration,
checkpoint, coverage audit, semantic IR, manifest and acceptance results
are in `/data/codex-workspace/aiagents12-evaluation/continuation.ZPxcWzc5`.
The historical first-cycle report above and saved-input results remain
separate. No later revision in this continuation was tested with another
fresh model-backed run.

The final production revision used for the recorded-prefix and saved-input
release checks was `613c95c8949940bb987ec1a3552891beca37ac58`. The branch
review checked the bounded request paths, exact source coordinates,
existing readiness gates and unchanged generator code. Checkpoint schema
34 and the established extraction and replay options remain compatible.

The continuation spent approximately 27 minutes on active engineering and
4 minutes on consolidation. The requested 120 plus 20 minute schedule
remains incomplete. The fresh run budget for this cycle was used by the
pinned validation. The final recovery changes were qualified using recorded
responses, synthetic provider tests and saved-input acceptance.

### Continuation merge request

**Recover reliable source-backed framing before automatic wire generation**

The continuation addresses cases where a structurally valid framing response
misclassifies source-defined comment or separator roles. It adds focused
role recovery, constrained review and selector response shapes, and
checkpointed review progress. The production corpus remains protocol
independent. Catalogue recovery asks for an exact, case-sensitive choice
from the original cell after an unbindable row reply. The only fresh
continuation run still produced zero application
artifacts and fewer reference anchors than the first cycle. The recorded
and synthetic regressions establish request routing and correctness under
their specific responses. Independent saved-input checks establish that
existing OpenAMIP and OpenBMIP lowering remains intact.

**Recommendation.** Hold the branch until the final recovery revision
establishes fresh source-backed discriminators and at least one independently
verified application codec. Continue investigating missing catalogue anchors,
parameter ownership, conditional payloads and mixed-format applicability
after the shared framing gate is verified.

Proposed squash subject `Recover source-backed framing and bound semantic completion retries`.

Run the next isolated evaluation from the repository root with the intended
provider in the local configuration. Set `FRESH_BUILD_DIR` to a new directory
and `SOURCE_DIR` to the directory containing the original source.

```sh
export PATH="/opt/cide/native/wrapper/bin:$PATH"
command -v llama-server
just build-release
just rcleantest "$FRESH_BUILD_DIR" "$SOURCE_DIR/OpenAMIP-Standard-Version-1-17-Revision-F.md"
```
