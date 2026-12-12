# AIAGENTS9 end-to-end message generation

The feature branch starts at GitHub master
`574032c17ae2c0bb81072c99e196ab9a8aa09283`, which contains AIAGENTS8.

OpenAMIP `a` produced a complete Rust application-message module from
automatically interpreted specification evidence. It passed the wire gate
with the explicit model-supported policy, compiled on the first attempt,
and passed 12 independent source-derived checks. Offline replay reproduced
the Semantic IR, prepared context and Rust source byte for byte. The module
handles one complete application message and exposes the requested report
effect to the caller. Network I/O, stream reassembly, timers, and report
dispatch are responsibilities of the surrounding library.

## Target selection and gap analysis

OpenAMIP §2.4 Table 2-2 gives `a` one positional interval in seconds and a
rule to suppress repeats when it is zero. It also names the report whose
interval is requested. The message exercises the common grammar, an actual
typed value and a cross-message effect. `F` also has a useful payload, but
its optional execution time, prior satellite-selection state and override
rules widen the scope substantially. OpenBMIP Set Polarization was selected
as the binary control because its outgoing value is a nonempty enumeration
and its application depends on a device capability.

| Gap category | OpenAMIP interval finding | Change |
| --- | --- | --- |
| Present in the IR but unprojected | The logical integer binding, one required field, cardinality, units and zero rule were already representable. | The wire gate checks the existing complete contract and behavior dependencies. |
| Present in extracted assertions but unformalized | The interval prose links the request to modem reports. | The new typed effect names the report, anchors its canonical identity and distinguishes a maximum interval from an exact interval. |
| Present in source but unextracted for this scope | The original grammar defines the first field and byte-level integer and comment syntax. | Bounded tasks consult the original row, heading, grammar and shared framing. |
| Unresolved authority or applicability | Earlier discriminator review could withhold the row's label. A label alone leaves its wire role open. | A separate first-field review must cite the declaration and shared grammar. A conflicting admitted discriminator prevents generation. |
| Unspecified | The source gives no scheduling action for a negative interval and no replacement interval for an incomplete receipt of this message. | A signed value can be decoded, and the returned effect remains unspecified in these cases. No default is fabricated. |
| Shared definition | §2.1–2.2 gives framing and §3.1 gives receiver compatibility for extra and missing parameters. | Each message references one shared definition. Missing short-message or trailing-field policy blocks lowering. |

The independent oracle was based on §2.1, §2.2, §2.4 Table 2-2, §2.7 and
§3.1. It checks case-sensitive selection, LF and CRLF, body separators,
comments, required outbound values, short receives, trailing extensions,
integer lexical errors and large magnitudes, malformed frames, direction,
canonical serialization, round trips and the requested repeat behavior.
The generated parser treats the one-or-more printable comment production
in §2.2 as the detailed syntax. Canonical serialization picks an allowed
space and LF. Malformed single-frame input produces a typed local error.
These API decisions carry no implication about peer error responses.

## Controlled evaluation

| Mode | Semantic input | Wire gate | Compilation | Independent tests | Inference at this step |
| --- | --- | --- | --- | --- | ---: |
| A | Reviewed reference using the original-source binding and new reviewed wire facts | Ready under reviewed policy | First valid harness invocation passed | 12 passed, 0 failed | 0 |
| B | Source-grounded automatic catalogue, payload, grammar and behavior | Ready under model-supported policy | First attempt passed | 12 passed, 0 failed | 15 targeted formalization calls |
| C | Checkpoint replay of B with no review sidecar | Ready under model-supported policy | First attempt passed | 12 passed, 0 failed | 0 |

Mode B started from the existing compatible OpenAMIP pre-resolution
checkpoint with staged source extraction. The existing discovery run made
172 model requests across catalogue discovery and remaining resolution
stages. It recovered the selected declaration at original bytes
91523–91708. The final targeted pass made four framing calls, four
payload/behavior calls, four shared grammar and compatibility calls, and
three message wire and applicability calls. It reused neither a target
formalization record nor a manually supplied semantic sidecar. Target
selection and test authorship were manual. The scoped evaluation did not
repeat the original document-wide extraction.

Lowering generated all Rust in each mode. LLM code generation calls, LLM
repair attempts and hand edits of emitted Rust were zero. Mode A used one
review sidecar, while Modes B and C used zero manual semantic interventions.
A typo in the first Mode A test-harness invocation prevented parsing the
test source. Only that test syntax was corrected before the successful
compile and test run.

Earlier bounded trials retained unsuccessful model proposals. Combined
grammar and compatibility interpretation chose an unrelated numeric
production. Narrower grammar questions recovered the integer and comment
shape. The original catalogue row joins two styled fragments in the
exported source, so bounded source checks now recognize a literal endpoint
at that boundary and retain the original bytes. Separating selector,
behavior and applicability also avoided substituting a descriptive label
for the exact report selector. The first offline replay exposed a
dependency-ordering bug. Restoring shared framing evidence before loading
dependent records corrected it. These were acquisition and replay fixes
before the final evaluation, with no Rust repair loop.

The five incomplete targeted attempts made 9, 10, 13, 14 and 14 calls.
The first successful 15-call prototype passed the acceptance suite before
the final pass made the maximum-interval semantics explicit in the IR.

## Matched metrics

AMIP baseline and final start with the same automatically discovered
source-backed identities and select the same message for payload review.
The BMIP comparison holds the prior automatic discriminator and logical
payload checkpoint constant. Wire counts use the same 13 requirements
in both columns, counting the two requirements added by this branch as
missing at baseline. Document readiness counts unique indexed messages.
Typed message counts exclude structural subjects, unresolved findings and
shared definitions. The historical reviewed corpus metrics from AIAGENTS8
are recorded in that cycle's report.

| Metric | AMIP baseline | AMIP final B | BMIP baseline | BMIP final |
| --- | ---: | ---: | ---: | ---: |
| Automatically formalized target facts | 5 | 6 | 8 | 9 |
| Automatically formalized document message facts | 5 | 6 | 14 | 15 |
| Independently reviewed target facts used | 0 | 0 | 0 | 0 |
| Shared wire facts | 1 | 2 | 0 | 1 |
| Resolved target wire requirements | 2 | 13 | 3 | 4 |
| Missing target wire requirements | 11 | 0 | 10 | 9 |
| Unresolved target wire requirements | 0 | 0 | 0 | 0 |
| Payload-generation-ready messages | 1 | 1 | 2 | 2 |
| Full-wire-generation-ready messages | 0 | 1 | 0 | 0 |
| Automatically generated complete implementations | 0 | 1 | 0 | 0 |
| Independently verified complete implementations | 0 | 1 | 0 | 0 |
| Independent implementation checks passed | 0 | 12 | 0 | 0 |
| Independent implementation checks failed | 0 | 0 | 0 | 0 |
| Targeted LLM interpretation calls | 8 | 15 | 0 | 3 |
| LLM code generation calls | 0 | 0 | 0 | 0 |
| LLM repair attempts | 0 | 0 | 0 | 0 |
| Manual semantic interventions | 0 | 0 | 0 | 0 |
| Manual generated-code modifications | 0 | 0 | 0 | 0 |
| Replay inference calls | 0 | 0 | 0 | 0 |

Mode A carried seven independently reviewed target facts and two reviewed
shared facts. Mode C retained the six automatic target facts and two shared
facts from Mode B. The reports for A, B and C each show one wire-ready
message under that mode's policy. The BMIP independent check verifies the
partial semantic result and is excluded from implementation-check counts.

## Secondary protocol

The same pattern of a shared fact, a validated message binding, dependency
closure and assurance-aware readiness resolved OpenBMIP Set Polarization's
nonempty request payload encoding. The §2.2, §2.2.8 and §2.2.9 clauses
establish ASCII, terminator byte `0x00` and that the encoded length includes
the terminator. The §2.7.23 outgoing enumeration is a separate supported
payload fact. Three targeted model requests established and applied the
shared encoding. An independent source check verified the byte value, length
rule, permitted outgoing values and exact citations.

The full-wire gate still blocks this command. Structural work remains for
header field roles, request/response fields and selection of a transport
framing and integrity profile. Semantic gaps remain for the empty-response
terminator convention, receive casing, status and error handling, sequence
and timing requirements, and the switch-capability and response conditions.
The outgoing nonempty result makes no decision about the empty successful
response. No full secondary Rust module was prepared.

### Fixed packet header follow-up

The optional `wire:packet:header` stage selected the operative OpenBMIP
§2.2 Table 2-1 and found the first payload at zero-based byte 6. Two
Qwen3 4B calls covered selection and review. Rust derived the eight
header segments from the original grid, preserving each field's
byte offset, low bit, width, exact label and source evidence. The
record also cites the bit-number axis and first payload byte.

The Set Polarization assessment now resolves `header_layout` under the
model-supported policy. Under the reviewed policy it requires assurance.
The count remains four of thirteen top-level wire requirements because
the complete framing requirement still depends on field roles and the
transport envelope.

`check-packet-header.py` independently verified the six-byte header,
all eight bit ranges and the exact source citations. Validation rejected
a changed bit offset in the exported IR. Offline replay reproduced the
IR and wire assessment byte for byte with zero inference calls. This
change preserved the previous OpenAMIP prepared context and emitted
Rust bytes, and all 12 source-derived checks passed again. The debug
and release framework suites each passed 619 tests. Formatting and
strict Clippy passed.

## Reproduction and verification

The external evaluation directory `../aiagents9-evaluation` contains the
original input hashes, controlled checkpoint copies, pinned baseline
binaries, evaluation logs, independent tests and generated modules.
`run-live.sh` and `run-replay.sh` record the exact workflow settings.
`verify-primary.sh` checks each Semantic IR against its original source,
prepares it, emits Rust and compiles the independent tests with
`rustc --edition 2024 --test -D warnings`. The resulting suites also ran
under `bwrap --unshare-all`. `check-packet-evidence.py` reproduces the
secondary source check. `metrics.py` measures target and document readiness.

The documented `/opt/cide/native/wrapper/bin/` path was absent. The
existing workspace CIDE v0.13 wrapper ran Qwen3 4B Instruct 2507 Q4_K_M
on loopback with 16 CPU threads, seed 2738 and one model slot. The weights
matched SHA-256
`3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597`.
The original source and input checkpoint hashes were checked after
evaluation. Model evidence and checkpoint changes remained in isolated
evaluation copies.

The framework verification commands were `cargo fmt --all -- --check`,
`cargo test --all-targets --offline`, strict Clippy and
`CARGO_NET_OFFLINE=true just build-release`. The no-pull/no-install
recipe preserves the pinned comparison and avoids the install and pull
steps bundled into `just rbuild`. The debug and release suites each
passed 617 tests. Release lowering reproduced the verified Rust bytes.
