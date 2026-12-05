# AIAGENTS5 message implementation readiness

The protocol-specific experiment files are retained in the [archived milestone](https://github.com/witold-k/aiagents/tree/12ec7c9dfd6f750233e1ddcddf3792ae76250951/experiments/message_model) at commit `12ec7c9`. They are intentionally excluded from the current generic framework tree. Reproduce the historical experiments from that revision; the links below refer to that snapshot.

AIAGENTS5 starts at merged master 37f8e94. The source snapshots are OpenAMIP
Standard 1.17 Revision F and OpenBMIP Standard 11 Revision F. The review uses
original Markdown coordinates. The OpenAMIP conversion has damaged BNF
delimiters and some merged table cells. The OpenBMIP conversion splits the
signed input-power range across rows and gives conflicting command aliases.
The reviews pin the snapshots and preserve the original fragments, including
conflicting witnesses. [OpenAMIP review](https://github.com/witold-k/aiagents/tree/12ec7c9dfd6f750233e1ddcddf3792ae76250951/experiments/message_model/improved/amip.review.json), [OpenBMIP review](https://github.com/witold-k/aiagents/tree/12ec7c9dfd6f750233e1ddcddf3792ae76250951/experiments/message_model/improved/bmip.review.json)

## Starting architecture

The protocol model inventories candidate messages, lexical parameter hints,
source table cells and candidate relationships. Its statuses withhold
wire-schema authority. The Semantic Graph keeps original source structure,
declarations, staged occurrences, evidence, and separate assertion and
relationship review decisions. The Semantic IR validates the graph and selects
technical assertions for compatibility publication. Qualifications have kinds
and plain-language interpretations. Graph verification establishes proof
binding, accepted applicability and review status. Consumers still have to
derive predicates, wire positions, and other implementation details. [Semantic IR](../semantic_ir.md), [AIAGENTS4 stabilization](semantic_stabilization.md)

### Requirement-by-requirement analysis

**Formal** means the existing representation captures the relevant part as
structured data. **Prose** means evidence or a claim survives with
interpretation still needed. **Missing** means the inspected artifact lacks the
operative extraction. **Misresolved** means a recorded treatment attaches the
wrong identity, role or condition. **Underspecified** covers conflicting or
incomplete source wording, including conversion damage. **Convention** covers
choices at the Rust API boundary.

| Category | OpenAMIP | OpenBMIP |
| --- | --- | --- |
| Message types and identifiers | **Formal** for case-sensitive a in the archived diagnostic inventory, with an unverified declaration. **Missing** for F in that inventory despite the sender-M row in §2.3. Syntax and extension rules make identifier width a protocol fact. | **Prose** for codes 24 and 25 in index claims. The baseline uses no authoritative numeric wire identifier. §2.8.10 gives 73 (0x49). The alias discrepancy with the index is **underspecified**. Resolve the shared code and keep the aliases uncertain. |
| Types and enumerations | **Prose** for a integer seconds in the declaration, with no assembled parameter in the candidate. Table 2-3 supplies literal status values, but using them for s requires checked ownership. Existing graph evidence supports reviewing that reference. | **Missing** in the archived task context for the REQIFLCAL response members allowed and notallowed. §2.2.9 makes DATA case insensitive. Success in RSP_CODE and allowed in DATA are different facts. |
| Parsing and serialization | **Prose** for message framing §2.1, and **underspecified** in converted §2.2 where the generic key delimiter is lost. The §2.3 F row recovers the literal time= for this field. Canonical LF is a **convention** within two accepted endings. | **Prose** for SLIP, FCS and ASCII DATA in §§2.2.8–2.2.11. The archived slice has no usable frame grammar or DATA delimiter. The experiment starts above framing and uses a bare logical DATA API, a **convention**. |
| Ordering and cardinality | **Prose** for ordered unnamed parameters and selective key omission in §2.1. The row gives one field for a and only an optional named field for F. The selected candidate lacks the connection between type, position and cardinality. | **Prose** in the IFLCALSTATUS status, error, IFL and percent table. §2.2.8 permits one NUL or zero bytes for empty DATA. The query’s command-DATA row and the framing exception need a joint interpretation. |
| Mandatory and optional parameters | **Prose** for trailing optional positional fields of s and defaults for missing Search Count and Tx Disabled. The F.time omission case is explicit. | **Prose** for two fields in §2.7.24 command DATA, and a response DATA choice. Sample cause strings have spaces while §2.2.9 omits spaces from its character set. Full request serialization is **underspecified** in this source snapshot. |
| Conditional presence | **Missing** as a structured rule for s.blockTime. §2.4 says it should accompany status 18. Rejecting status 18 without the key would strengthen the modality. | **Prose** for the exception to mandatory DATA termination when length is zero, §§2.2.8–2.2.9. The transport boundary must distinguish a terminator from a DATA value. |
| Ranges and units | **Prose** for GPS-epoch seconds in F and seconds in a. The existing qualification schema can label types, units and ranges. Choice of i64 and finite f64 is a **convention**. §2.4 bounds the active RF chain index by the number of connected antennas. | **Prose** for dBm and signed −99.99 to +99.99 in §2.8.10. The Markdown row break occurs within the negative bound. The response example appends dBm. Whether to require that literal suffix is **underspecified**. |
| Cross-parameter constraints | **Prose** for s.active_RF_chain_index bounded by n with special handling of 0, and a recommendation for single antenna. A generic numeric range without the reference loses the comparison. | **Prose** for DATA_LEN including the terminator when present and FCS calculated over the unescaped frame. §2.2 places byte substitution after length/FCS calculation. §§2.7.24–25 use distinct response status and permission semantics. |
| Roles and direction | **Prose** in §2.1 peer roles and §§2.3–2.4 sender headings. Applying the table heading to each mentioned identity would mistake L in a’s definition for an antenna message. | **Prose** in §§2.2 and 2.6.1 for modem client, BUC server and proxy case. Command codes occur in two frame directions with the TYPE bit distinguishing them. |
| Version applicability | **Prose** for key-value extensions introduced in 1.17, §2.2. The revision list alone cannot justify disabling an old message in another release. Negotiation details stay outside the bounded F codec. | **Prose** for §2.2.6 wire version 2, its three-bit field, interoperability with versions 0–2 and the distinction from document/calibration version 11. Treating the revision history as wire applicability is **misresolved**. |
| Capability behavior | **Misresolved** in the archived input-power example at bytes 162594–162699, where the source condition “if supported” coexists with an absence decision. A capability check needs a predicate and a state for unavailable capability input. | **Prose** in §2.8.10. The query shape is specified regardless of a particular power amplifier’s capability. Which specific reply an unsupported device sends in this subsection is **underspecified**. |
| Request and response | **Prose** for F provoking immediate s and a setting the cadence of L. Direction and trigger are separate from transport connection handling. | **Formal** graph links exist for independently supported relations in archived AIAGENTS4 alongside unresolved candidates. **Missing** from the baseline task for REQIFLCAL authorization preceding IFLCALSTATUS. §2.2.7 supplies sequence echo and wrap, beyond payload enum decoding. |
| State-dependent behavior | **Prose** for the s search counter reset on F, increment on full sweep, and different behavior when N is newer. A clock, state history and ownership of the counter are **conventions**. | **Prose** in §2.7.25 for authorization and a successful prior response in proxy-driven calibration. Unknown proxy applicability is a distinct implementation input. The public Result maps known false and unknown separately by **convention**. |
| Timing and sequencing | **Prose** for F executing immediately when time is absent or past, §2.3. Executing at equality is a **convention**. The typical TCP disconnect multiplier in §2.6.1 is separate from the requested interval. | **Prose** in §2.2.1 for an inter-character gap greater than two seconds, timeout reply 0x02, and modem waiting for each response. These are separate rules, with file transfer timing in a separate scope. |
| Error and malformed input | **Underspecified** for granular Rust errors and whether to continue after an out-of-scope field in the bounded codec. §2.1 permits unsupported results. The experiment uses explicit local errors. | **Formal** for the source-bound 0x04 definition in archived evidence review. **Misresolved** for the rejected 0x06 definition in the starting-stage audit despite its matching section witness. §2.2.5 reserves other codes and lets commands define further codes. Rust errors and mapping back to a reply require separate design. |

The archive also contains a legal paragraph misclassified as technical and
glossary definitions misclassified as examples. The source-reviewed pilot
can correct a bounded local interpretation while preserving each original
judgment and evidence. These examples remain regression targets for automatic
review. [Prior matched evidence audit](semantic_stabilization.md)

## Experiment design

The fixed units are OpenAMIP a and F and the immediate-execution decision,
plus the OpenBMIP input-power query shape, calibration permission response,
and calibration-status authorization guard. Verification was written from
the cited sections and small Rust API conventions. The test sources were
excluded from initial generation and remain fixed across arms. Repair used
compiler and failing-test diagnostics. The tests exercise case-sensitive
identifiers, enum spellings, cardinality, an optional time field, malformed
input, canonical round trips, time boundaries, both empty-DATA forms, and
proxy/authorization state. [Verification suite](https://github.com/witold-k/aiagents/tree/12ec7c9dfd6f750233e1ddcddf3792ae76250951/experiments/message_model/verification)

The first generation ran before the model extension. It used the archived
OpenAMIP protocol diagnostic from the source directory and the OpenBMIP
lossless-cycle archived protocol diagnostic. Their selected records are
checked in. The archived checkpoints predate schema 34. This comparison
measures the archived diagnostic slices, with current graph experiments
reported separately. [Baseline inputs and outputs](https://github.com/witold-k/aiagents/tree/12ec7c9dfd6f750233e1ddcddf3792ae76250951/experiments/message_model/baseline)

The second comparison held model settings, Rust tasks and verification
fixed across input arms. The source-excerpt arm used original witnesses
selected by the same human review, including the unresolved examples. It
measures direct excerpts under good retrieval. The full documents exceed
the generation context window. The hybrid arm changes task allocation
and applies reviewed semantics mechanically for codec shapes and Rust
boundary handling. It tests a different agent configuration on the same
public API and independent suite. [Experiment procedure](https://github.com/witold-k/aiagents/tree/12ec7c9dfd6f750233e1ddcddf3792ae76250951/experiments/message_model/README.md)

## Root causes and corrections

| Observation | Root cause | Correction or remaining question |
| --- | --- | --- |
| Qwen 2.5 OpenAMIP emitted a Rust Error/trait name collision through repair | Rust model limitation | A common type is defined by the scoped scaffold. Function-only replies are trimmed at the selected function boundary. |
| Archived OpenAMIP emitted invented Rust-like wire forms and missed the F key | Missing extracted F declaration in slice, framing and parameter context, plus unsupported model assumptions | The reviewed records name the wire identifiers, separators, comment marker, field binding, decimal syntax and optionality. |
| Archived OpenBMIP accepted any power query and invented single-byte permission values | Incomplete task context and incorrect entity/field resolution by the generator | Resolve code 73 from its command table and bind the enum to the distinct calibration response. The code-only task can proceed with conflicting aliases unresolved. |
| Source-excerpt and full typed OpenBMIP generations accepted duplicate NUL or mishandled case/context | Model limitations and assumptions about the API boundary | Mechanical byte matching uses one optional NUL and case-insensitive comparison. The scaffold maps partial runtime information to an error when the Boolean result could vary. |
| Full typed OpenAMIP mixed positional payload and keyword syntax or emitted invalid Rust | Model limitation in integrating formal facts and lexical conventions | The agent binds reviewed constants into a small codec template. The model generates the isolated time comparison. |
| First scaffolded BMIP guard treated missing proxy as false and missing permission as allowed by fallthrough | Model limitation in propagating uncertainty | The agent evaluates the isolated Boolean rule over possible completions. A disagreement yields UnknownContext. |
| Qualification absence beside an operative condition in prior review | Incorrect qualification review | Explicit reviewed applicability is required in the formal model. Unresolved local aspects have a separate status and block required tasks. Existing inference and audit history remain intact. |
| General AMIP BNF and BMIP command aliases do not uniquely resolve | Source conversion and competing evidence | The bounded F.time decision binds the clean command row. The wider BNF and the conflicting alias remain explicit findings. |

The generators asked no clarifying questions. The archived OpenBMIP reply
instead assumed the query and authorization always succeed and every permission payload grants permission. The
archived OpenAMIP replies emitted wire syntax with insufficient framing and
parameter information. These are unsupported decisions visible in the raw
replies. Full-module repairs sometimes introduced new compile errors. The
experiment records every attempt and keeps human source review outside
the model's repair loop. The scored initial replies expose at least three
unsupported decisions for OpenAMIP (constructor-shaped wire syntax,
sample-only acceptance and a reversed time comparison) and four for
OpenBMIP (accept any power query, decode any payload as allowed, encode a
single byte and always authorize status). The fixed suite and the
supplemental checks found no such decisions in the final hybrid outputs
within the tested cases.

## Evaluation and interpretation

A build failure means the suite could not run. Scores count independent test
groups. Local inference cost is recorded as prompt/completion tokens and
elapsed completion time, with no external API charge. [Run summary](https://github.com/witold-k/aiagents/tree/12ec7c9dfd6f750233e1ddcddf3792ae76250951/experiments/message_model/results/summary.tsv)

| Input and generator | First attempts (AMIP / BMIP) | After up to one repair (AMIP / BMIP) |
| --- | --- | --- |
| Archived diagnostics, Qwen 2.5 3B | build failure / 0 of 4 | build failure / build failure |
| First typed context, Qwen 2.5 3B | build failure / build failure | build failure / build failure |
| Archived diagnostics, Qwen3 4B | build failure / build failure | 0 of 4 / 0 of 4 |
| Original source excerpts, Qwen3 4B | build failure / 2 of 4 | build failure / 2 of 4 |
| Current Semantic IR slice, Qwen3 4B | 0 of 4 / 1 of 4 | 0 of 4 / 1 of 4 |
| Final typed context, Qwen3 4B | build failure / build failure | build failure / 2 of 4 |
| Precise codecs and isolated rules, Qwen3 4B | 4 of 4 / 4 of 4 | no repair needed |

The final hybrid ran with 290 prompt and 46 completion tokens (0.691 s)
for OpenAMIP and 436 prompt and 46 completion tokens (0.319 s) for
OpenBMIP. Earlier wall times varied when extraction was running on the
same GPU. The matched Qwen3 archived input used 9,069 prompt and 2,840
completion tokens over four calls. The final typed full-module arm used
9,189 prompt and 3,418 completion tokens over four calls. The hybrid
reduces the model’s task and the measured token budget together. There
were no manually edited outputs in the scored runs.

For the bounded tasks, OpenAMIP has nine reviewed groups covering both
identifiers, direction, line framing, separators and comments, the a
position/type, the F key/type/presence, its timing, and a-to-L cadence.
OpenBMIP has seven covering code 73, empty command DATA, its NUL
exception, the permission enumeration, case insensitivity, the response
relation, and the authorization gate. Every group has typed facts and exact
evidence in the prepared contexts. The archived OpenAMIP a identifier
was a structured hypothesis, and some other groups had prose or
evidence. Neither archived slice resolved a whole unit’s wire and
behavioral requirements.

The review replaces interpretation with exact field binding for both
protocols. A reviewer still supplies the typed source judgments and chooses
the implementation roots. The matched full-module arm shows how much the
small model can use the typed facts by itself. The hybrid arm also benefits
from mechanical lowering, scoped task shape, and a deterministic Rust
uncertainty policy. Success in the latter provides evidence for the
combined approach.

Both final modules also passed supplemental checks separate from the
matched comparison. OpenAMIP round-tripped extreme representable numbers
and parsed all 65,536 two-byte prefixes followed by LF without panicking.
OpenBMIP exercised all single-byte DATA inputs and the mixed known-false
and unknown authorization cases. [Supplemental verification](https://github.com/witold-k/aiagents/tree/12ec7c9dfd6f750233e1ddcddf3792ae76250951/experiments/message_model/verification/supplemental)

Remaining coverage includes the full OpenAMIP s optional suffix and
state-dependent ranges, OpenBMIP REQIFLCAL request syntax and IFLCALSTATUS
payload conditions, frame/stream handling, version negotiation, capability
probing, request correlation and timers. The experiment establishes a
bounded payload and behavior result. Whole-protocol interoperability
remains unverified.

## Corpus replay and evidence checks

Fresh full-document extraction and identity replay both completed for
OpenAMIP and OpenBMIP. Diagnostic table-role, structure, semantic review,
assertion review and relationship-extraction passes were disabled. Fresh
extraction still ran extraction, coverage and fact audit. The managed
replay wrapper started its server and made zero inference requests. Source
and schema 34 checkpoint hashes were invariant and each schema 2 IR
matched the clean export byte for byte. Offline replay with the final
release binary produced those same schema 2 bytes.

| Corpus | Original graph nodes retained | Edges retained | New evidence nodes | Typed findings | Schema 2 IR SHA-256 |
| --- | ---: | ---: | ---: | --- | --- |
| OpenAMIP | 3,927 | 4,372 | 13 | 10 reviewed, 1 unknown | b29d29ef5582ccf4161b6dc2aac50c0fe9496c3e9271d3ea2292878421049363 |
| OpenBMIP | 8,741 | 9,201 | 15 | 8 reviewed, 1 unknown, 1 conflicting | ff88cf2c81b9e5a22f9a009b90899a279ffa4abc290ad2dc1025f548b37a4708 |

An independent byte-range check covered 1,409 OpenAMIP and 3,280 OpenBMIP
graph evidence nodes. An offline export with the review unset wrote schema 1
and retained the exact original graph nodes and edges. In the typed export,
only new source evidence nodes and the message records were added. Selecting
the general F key syntax or the name of BMIP command 73 produced a blocking
diagnostic. The selected codec tasks requested the bounded reviewed aspects.

The current graph input arm uses the schema 1 exports from the same
checkpoints. The source-span slice contained seven OpenAMIP and four
OpenBMIP staged claims. The OpenAMIP slice also retrieved G mentions near
the F time evidence. The graph preserved those staging and applicability
statuses. That context still requires the generator to decide ownership
and wire meaning. These measurements apply to the bounded graph slices
with the recorded extraction profile. [Graph slices](https://github.com/witold-k/aiagents/tree/12ec7c9dfd6f750233e1ddcddf3792ae76250951/experiments/message_model/results/context)

The repository release build, Clippy and all 565 Cargo tests passed.
Verification used a workspace-local release build because the rbuild
recipe also pulls and installs. The final Rust samples
also passed all eight matched checks and the two supplemental checks.

## Regular clean-run baseline (2026-12-05)

A user-provided fresh OpenAMIP extraction log and exported artifacts from
the regular `aifix -t extract_message_tables -a` workflow establish a
separate baseline after the experimental directory cleanup. This run did
not export reviewed message records: the actual IR has schema version 1
and contains only document metadata and the graph.

| Metric | Observed |
| --- | ---: |
| Source-attributed staged facts | 600 |
| Distinct statement/evidence pairs | 433 |
| Enum members | 31 |
| Graph nodes | 4,334 |
| Graph edges | 4,790 |
| IR construction and validation | 16 ms |
| IR bytes | 1,331,466 |
| Assertions: supported / partially supported / unresolved | 144 / 3 / 44 |
| Qualifications: supported / unresolved | 98 / 6 |
| Relationship nodes | 4 |

The workflow validated the graph and published an unverified draft,
retaining the checkpoint because verification findings remain. The
supported assertion count is 50% higher than the previously documented
AIAGENTS4 OpenAMIP count of 96. This is not a matched inference comparison:
the increase cannot be attributed to the implementation changes alone.
Review support is not independent semantic accuracy or completeness.

The regular workflow operates without the protocol-specific experimental
directory. However, the schema 2 typed message representation is not
automatically populated. Existing assertions and qualifications provide
a starting point for formalization, not proof of implementation readiness.
Dependency closure also cannot detect requirements that were never
identified. Prioritize canonical identities, typed projection of existing
facts, missing-requirement detection, and task preparation directly from
the consolidated IR. Extend extraction when concrete information gaps
are identified.

This baseline covers OpenAMIP only. It does not establish a fresh OpenBMIP
result, replay equivalence, or a new Cargo/Clippy/release test result.
The exact executable revision was not recorded in the supplied log.
Historical matched generation and replay results above remain separate.

## Next cycle

Use the reviewed cases as independent acceptance fixtures for automated
extraction into the same representation. Start with one cross-parameter
comparison in OpenAMIP s and one conditional field in OpenBMIP IFLCALSTATUS.
Measure per-requirement evidence, identity, applicability and modality accuracy
before adding whole-frame state. Use exact source snapshots and replay to
separate extraction changes from changes in model generation.
