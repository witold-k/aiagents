# AIAGENTS9 binary packet contract

This continuation started at feature commit `0df9a9d5e6d06f515029542467bd11f68e7916b8`
on master base `574032c17ae2c0bb81072c99e196ab9a8aa09283`. It reused the
existing OpenBMIP checkpoint and continued Set Polarization. The OpenAMIP
`a` source, checkpoint, Semantic IR, prepared context and generated Rust
are the immutable regression baseline. Formatting, strict Clippy and the
release build passed. Debug and release each passed 622 framework tests.

## Header audit

The header validator now requires full, non-overlapping coverage of every
declared octet and distinct field witnesses. It rejects conflicting
cell-evidence edges and duplicate physical row coordinates. It rebuilds
the operative table grid from the original specification and compares
the bit axis, byte ordinals, field labels, bit slices and first payload
octet against the admitted header. The selected boundary remains a reviewed
interpretation attached to that source row.

Synthetic tests cover ascending and descending bit-number axes, gaps,
overlaps, out-of-range fields, invalid or nonzero starting offsets and
reused evidence. The external test altered the OpenBMIP header length,
duplicated a field witness, changed a label, and changed both the exported
geometry and grid consistently while preserving their quotations. All
four altered IR files were rejected.

## Source witnesses

Exact quoted excerpts and original byte offsets are retained in the
evaluation IR. The snippets below identify the source for every new rule
admitted in the matched automatic run or reviewed control. The header
roles are unsigned binary slices. The segment array is most significant
first. Table 2-1 explicitly labels the high and low octets of the sequence
and length. This numeric ordering is separate from the physical bit
order of serial transmission in §2.6.3.

| Rule | Original section and representative exact witness | Admission |
| --- | --- | --- |
| Direction | §2.2.3 `0x0: command` and `0x1: response` | Automatic and reviewed |
| Command selector | §2.2.4 `Seven bits are used; there are up to 128 command codes.` Set Polarization uses `23` in Table 2-34 and the prior selector assessment. | Automatic and reviewed for the role |
| Response status | §2.2.5 `0x01: Success`. The definition covers a server response. | Automatic and reviewed |
| Version | §2.2.6 `The current protocol is version 2` | Automatic and reviewed |
| Sequence and correlation | §2.2.7 `starts with 0 for the initial command and is incremented by one` and `should echo` | Automatic and reviewed |
| Payload length | §2.2.8 `the length of the ASCII DATA field, including its NULL (0x00) terminator` | Automatic and reviewed |
| Payload limit | §2.2.9 `maximum length is 247` | Automatic and reviewed |
| Empty terminator | §2.2 `the terminating NULL character is omitted` and §2.2.8 `the NULL terminator may be included or omitted` | Both statements retained in both modes |
| Integrity | §2.2.10 `Sixteen bits are used for the Frame Check Sequence (FCS)`, `algorithm used by PPP`, and `all bytes which precede the FCS` | Automatic using the printed `RFC-1171` reference and reviewed using `PPP` |
| Datagram | §2.6.4 `Each UDP packet contains a single command or a response.` | Automatic and reviewed |
| Escapes | §2.3 `0xC0 becomes 0xDB 0xDC` and `0xDB becomes 0xDB 0xDD`, with `Optionally, send an initial END (0xC0) byte` | Reviewed |
| Ordinary response wait | §2.2.1 `If no response is received within 5 seconds` | Automatic and reviewed |
| Stop and wait | §2.2.1 `must wait for a response before sending another message` | Reviewed |
| Inter-character timeout | §2.2.1 `more than 2 seconds elapsed between characters` and `RSP\_CODE 0x02` | Reviewed |
| Device applicability | §2.7.23 `internal polarization switch`, `Unimplemented Command`, and `Unrecognized Command` with printed codes `0x1 E` and `0x1 F` | Reviewed |
| Successful response data | §2.7.23 `in 'Response DATA' is optional`. The prior separate response contract admits an absent value or one of four values. | Previously automatic response structure. Reviewed for new packet applicability. |

## Matched evaluation

A used independently reviewed new facts on the same source and header
checkpoint. B used the same compatible input with zero user-authored
semantic facts supplied to inference or assembly. The prior numeric
message selector is still model-supported in both modes, even though its
literal was independently checked against the source. C replayed the
accepted B checkpoint offline. The seed checkpoint was copied for each
fresh bounded attempt and retained intact.

| Metric | Baseline | Final B |
| --- | ---: | ---: |
| Resolved header geometry fields | 8 | 8 |
| Resolved header field roles | 0 | 6 |
| Resolved unsigned header value encodings | 0 | 6 |
| Supported packet boundary facts | 2 | 3 |
| Resolved transport applicability requirements | 0 | 0 |
| Supported transport facts | 0 | 1 |
| Supported transaction facts | 0 | 2 |
| Resolved top-level wire requirements | 4/13 | 4/13 |
| Missing top-level wire requirements | 9 | 9 |
| Binary subrequirements resolved | 5/14 | 8/14 |
| Binary subrequirements missing or unresolved | 9 | 5 |
| Binary subrequirements conflicting | 0 | 1 |
| Complete request packet contracts | 0 | 0 |
| Complete response packet contracts | 0 | 0 |
| Full-wire-generation-ready binary messages | 0 | 0 |
| Generated binary Rust modules | 0 | 0 |
| Independent binary implementation acceptance tests | 0 | 0 |
| Fresh LLM calls for matched continuation | 0 | 26 |
| Replay inference calls | 0 | 0 |

Boundary facts count nonempty termination and whether the count includes
that terminator, plus the newly admitted maximum DATA size. The
contradictory empty rules are excluded. Supported transport and
transaction facts are individually admitted rules. Their complete scope
requirements remain unresolved. The baseline uses the new assessor against
the saved pre-continuation IR, so the existing request and response
contracts and header geometry receive credit without inferring any new
facts.

The bounded attempts made 0, 16, 26, 26 and 26 calls in order. The first
attempt found no role clauses because the converted Markdown headings had
flat levels. Bounded numbered-heading retrieval recovered the original
sections. An early batch audit did not return valid JSON. A later
per-rule audit rejected supported rules and a few model proposals confused
command codes and direction. Focused fallbacks resolved the two remaining
roles, and the final batch review admitted seven shared packet rules.
The duplicate 26-call retry started on the previous release binary while
a rebuild was finishing. It produced no new evidence and is excluded from
the matched metric. SLIP and command-local applicability proposals did
not pass automatic admission. The reviewed control separately admitted
these facts and the two additional timing rules. Earlier reviewed-control
attempts exposed a JSON map-key problem in escape mappings, corrected
by representing substitutions as typed octet pairs.

## Why generation remains blocked

- **Outgoing status bits.** The current specification defines the
  response status codes for replies. The request examples use zero,
  but they do not establish the required outgoing status-field policy
  for Set Polarization.
- **Packet boundary policy.** The two empty-terminator clauses disagree
  as written. A successful response may omit its polarization value.
  The decoder and encoder need a directed interpretation of the empty
  length and terminator convention. A nonempty request alone cannot
  establish that behavior.
- **Integrity and transport binding.** The shared FCS reference, its
  coverage and the reviewed SLIP and UDP sources are established.
  A selected transport profile still needs explicit application of the
  checksum layout and transport wrapping, including whether the UDP
  payload applies stream escaping and END. The application packet and
  the transport envelope are separate readiness concerns.
- **Endpoint transaction dispatch.** The model retains the response
  timeout and sequence correlation. A complete contract still needs
  capability and response selection under the admitted assurance policy,
  receive casing, unsupported version and error handling, and treatment
  of malformed, truncated and oversized packets in the selected transport.

The smallest next step is a request-only application packet contract with
an authoritative outgoing status-bit policy and explicit FCS serialization.
Response and transport profiles can then be checked separately. No binary
Rust was emitted.

## Verification and reproduction

The isolated artifacts are under `../aiagents9-evaluation`.
`check-binary-contract.py` compares the admitted roles with original
Tables 2-2 through 2-7. It checks the two documented worked packet vectors
and their high-byte-first FCS words using the referenced PPP reflected
16-bit calculation. These tests are evidence checks, separate from a
future generated-code acceptance suite. The referenced algorithm is in
[RFC 1171](https://www.rfc-editor.org/rfc/rfc1171).
`check-contract-tampering.py` reproduces the four negative IR tests.
`review-binary-contract.py` prepares the independent control and uses
the prior header IR only to locate its exact original witnesses.

The OpenAMIP `a` replay reproduced the original IR, prepared context
and generated Rust bytes. All 12 independent checks passed in the
isolated verifier with zero replay inference calls. The final OpenBMIP
IR and wire assessment matched their offline replay byte for byte with
zero inference calls. The documented native wrapper path was absent, so the
existing workspace CIDE wrapper served the same Qwen3 4B model on loopback
with 16 CPU threads.

Suggested squash commit message: `Generate verified Rust from semantic
wire contracts and assess binary packet readiness`.
