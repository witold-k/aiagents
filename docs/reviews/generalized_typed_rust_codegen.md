# Generalized typed Rust code generation

## Scope and input

The offline production entry point is `aifix_message_context --generate-from-json`.
It validates the self-contained master, including the original source bytes,
message projections, Semantic IR, and persisted implementation policy. Existing
readiness, source authority, cardinality, ambiguity, and conflict checks govern
admission. Generation makes zero inference calls. The JSON schema and extraction
workflow are unchanged. This also preserves compatible checkpoint and master
inputs.

Before this change, the text emitter used three representations. Integer and
decimal fields could appear in homogeneous vectors, mixed positional fields in a
`Vec<Value>`, and named and indexed fields in a shared string map. Structured
codecs evaluated `Slot`, `Wire`, `Domain`, and `Presence` tables at runtime.
Payload alternatives reused the map representation in each arm. Packet modules
used distinct structs for decoded direction and string-backed closed domains.
Each standalone file included its own numeric, framing, and error helpers. The
batch published a Rust module registry and verified selected modules in
temporary Rust programs. It did not publish a Cargo package.

## Lowering

The text lowering view projects an admitted contract into an ordered layout of
fields. Each field carries its evidence record identifier, logical domain, wire
binding, presence rule, source unit, and omission default. A layout can be a
branch in a disjoint alternative. Branch selection has typed count, positional
value, and named value rules. The surrounding frame supplies selectors, lexical
rules, delimiters, and independent receiver policies. The emitter turns field
bindings into explicit parser branches, conditional checks, and serializers.
There is no runtime field-schema table.

- Unbounded text integers retain exact canonical decimal magnitude with no
  machine-width limit. `Integer` provides numeric ordering and exact text
  conversion. Wire sign restrictions are checked at the message boundary.
- `Decimal` preserves arbitrary decimal precision. Its logical spelling uses
  a decimal point. The wire codec applies the supported fraction separator.
- Closed text and integer domains become enums. Canonical encoding is separated
  from parsing. A binary response may apply the previously qualified
  case-insensitive receiver policy.
- Positional field names come from meaningful validated parameter identifiers
  when available. Anonymous positional fields get an ordinal. Literal and
  indexed bindings use their keys or prefixes. Rust keywords and collisions are
  resolved deterministically. Each accessor identifies its semantic record.
- Construction requires every required scalar. A getter exposes omission when
  the receiver may accept a short message. Omission defaults have separate
  effective-value accessors. Canonical encoding checks outgoing constraints
  even for decoded input accepted under receiver tolerance.
- An indexed family is a typed map from exact nonnegative integer indices to
  one value type. Index-domain validation and normalized duplicate detection
  apply independently to each family. Serialization orders named fields by the
  full wire key to preserve the qualified canonical output.
- Named single-trigger conditions are lowered to direct validation of
  requiredness and exclusion. Alternative messages have typed branch structs
  and a discriminated Rust enum. Source-disjoint branch selection governs
  decoding and the outgoing arm must match the encoded discriminator.
- The existing binary admission contract builds a fixed header from ordered
  bit segments. It exposes directional request and response types, payload
  enums, sequence validation, and exact length and integrity handling. Existing
  free encode/decode entry points remain available.

For a literal-key decimal that the source marks optional, application code
previously populated a generic payload or supplied lexical tokens. The typed
construction for the historical `F` scope uses the validated `time` binding.

```rust
use protocol_messages::messages::entity_70212_text_frame_codec::{Decimal, Message, ParseError};

fn timed_request() -> Result<Message, ParseError> {
    let request = Message::new(Some(Decimal::parse("12.5")?))?;
    assert_eq!(request.time().unwrap().as_str(), "12.5");
    assert_eq!(request.canonical_wire().as_deref(), Some("F time=12.5\n"));
    Ok(request)
}
```

The mixed and indexed layouts previously used these shapes.

```rust,ignore
pub struct Payload {
    positional: Vec<Value>,
    named: std::collections::BTreeMap<String, Value>,
}
```

Their generated messages now store individual scalar fields and independently
typed indexed collections. For example, the historical `B` scope requires two
decimal values for outgoing construction and exposes separate typed receive and
transmit indexed collections. Receiver tolerance can omit the required scalar
fields on decode.

## Cargo project and verification

`message_wire_rust.rs` resolves wire framing and admission capabilities.
`message_structured_rust.rs` projects field layouts and disjoint alternatives.
`message_typed_text.rs` emits typed fields and field-specific operations.
`message_packet_rust.rs` retains segmented packet lowering with typed directional
APIs. `message_batch.rs` connects these stages to existing scope decisions.
`message_codec_verification.rs` and `message_packet_verification.rs` build the
independent test harnesses. `message_rust_crate.rs` assembles and qualifies the
shared package.

The batch records the project under `cargo_crate.path` in its manifest. The
content-addressed directory contains `Cargo.toml`, `Cargo.lock`, `README.md`,
`src/lib.rs`, `src/messages/`, shared `src/runtime.rs` where needed, and the
automatically discovered `tests/contracts.rs`. There are no dependencies on
aiagents or an inference service. The standalone scoped files and their
manifest entries remain available for existing tooling.

The package shares exact integer and decimal implementations, text frame
tokenization, text and indexed-value checks, packet errors, bit packing and
unpacking, and reflected packet checksums. The standalone compatibility
emitters use those same templates. Per-scope message and enum types retain
their distinct semantics. The generator retains separate modules for distinct
published scopes, including paired encoding and decoding scopes, and for the
two independently qualified escaped transport interfaces.

The contract verifier selects samples and derives expected bytes from the
admitted Semantic IR in a separate path from the emitters. It exercises typed
construction, exact bytes, decoding, invalid values and framing, receiver
tolerance, default omission, conditional exclusion, duplicate normalized
indices, and packet sequence correlation where the scope supports those
cases. Source text examples use separately tracked evidence spans. Executable
verification is distinct from source review and model-supported assurance.

Each Cargo package stages only scopes with passing executable checks. The
package retains their assertions as Cargo integration tests and runs them
offline against the combined crate before publication. A failing package has
no active path in the batch manifest. The earlier batch policy for standalone
diagnostic artifacts is preserved. The package README and module constants
carry source and per-scope contract fingerprints. Package and message artifact
paths are content-addressed. Qualification compares master contents, complete
output inventories, semantic counts, scope availability, and contract
fingerprints.

## Baseline and final qualification

The baseline used the existing release executable and the `5066a0c` test tree.
The historical source fingerprints are `66fa1c8d7d8d09a3` for OpenAMIP and
`4aa87a03d5f42a91` for OpenBMIP. The matched OpenBMIP runs retain the same saved
request-status policy and rationale. The adaptive corpus uses previously
published masters from the production recovery experiments. Source evidence
and extraction metrics were compared on the same saved bytes.

| Input | Baseline semantic records / complete payloads / generated identities | Baseline artifacts / verified | Final semantic records / complete payloads / generated identities | Final artifacts / verified |
| --- | ---: | ---: | ---: | ---: |
| Historical OpenAMIP | 207 / 8 / 8 | 9 / 8 | 207 / 8 / 8 | 9 / 9 |
| Historical OpenBMIP, matched policy | 285 / 21 / 16 | 40 / 40 | 285 / 21 / 16 | 40 / 40 |
| Adaptive control portable master | 169 / 7 / 0 | 0 / 0 | 169 / 7 / 0 | 0 / 0 |
| Adaptive intermediate portable master | 201 / 7 / 7 | 7 / 7 | 201 / 7 / 7 | 7 / 7 |
| Adaptive fixed-checkpoint online result | 223 / 10 / 10 | 10 / 10 | 223 / 10 / 10 | 10 / 10 |
| Adaptive exhausted-checkpoint offline result | 221 / 10 / 10 | 10 / 10 | 221 / 10 / 10 | 10 / 10 |
| Adaptive withdrawn-checkpoint offline result | 211 / 7 / 7 | 7 / 7 | 211 / 7 / 7 | 7 / 7 |

Historical OpenAMIP retained 24 typed parameter records, four indexed families,
and 49 unresolved findings. Historical OpenBMIP retained seven typed parameter
records and 79 unresolved findings. Generation scope contract fingerprints,
catalogue results, and blockers matched the baseline. The candidate runs
reported zero failed executable verifications.

Historical OpenAMIP kept eight text codecs and the standalone periodic-report
wire scope. The additional verified scope comes from adding executable
assertions for the existing periodic-report wire scope. The historical matched
OpenBMIP result kept 11 request encoders, 11 request codecs, eight successful
response encoders, eight successful response codecs, and two shared transport
scopes. The source oracle checked historical OpenAMIP A, a, B, E, F, K, P, and c.
The historical OpenBMIP oracles select artifacts by the stable wire selector and
scope after resolving the saved fingerprints against the baseline. Their
original byte expectations are unchanged. The OpenAMIP source oracle passed
29 wire assertions across eight selectors and checked the corresponding
parameter evidence. The separate interval oracle passed 12 tests. Eight
historical OpenAMIP oracles also passed after adapting their API calls and
retaining their wire vectors. The OpenBMIP corpus passed 67 tests. Its inline request harness used the new typed
constructor with the original expected bytes.

Repository formatting, all-targets checking and Clippy passed. The baseline
debug suite passed 899 tests. The final debug and release suites each passed
903 tests. The Cargo and Rust compiler version for qualification was 1.100.1.

All six published representative Cargo projects passed formatting, all-targets
checking, Clippy, and debug and release integration tests. They ran 83
integration tests in each profile. The adaptive control had zero eligible
scopes. The compatible schema-36 checkpoint reproduced the 223-record, ten-codec
adaptive result with identical repeated publication and unchanged input hashes.
A separately archived schema-35 checkpoint was rejected by the existing
version check. Qualification replayed accepted evidence with zero inference
calls. Fresh extraction was outside this verification run.

Qualification checks are reproducible with
[typed_rust_codegen.py](../../tests/qualification/typed_rust_codegen.py).

```sh
python3 tests/qualification/typed_rust_codegen.py \
  target/release/aifix_message_context "$MASTER/manifest.json" "$RESULTS" \
  --baseline "$BASELINE"
```

Use a new results directory. The script runs both JSON-only generations,
compares their bytes, and runs formatting, all-targets checking, Clippy with
warnings denied, and debug and release integration tests for each published
Cargo package. To run the source-based OpenAMIP oracle with those same outputs,
use `python3 tests/qualification/openamip_revision_f.py "$MASTER" "$RESULTS/first"`.

The workflow's synthetic provider and direct generator fixtures cover
encoder-only publication, case-sensitive text selectors, mixed positional and
named values, disjoint variants, conditional fields, evidence preservation,
and failed executable verification. A separate binary fixture uses fixed byte
vectors for both two-octet significance orders and a field sharing a byte with
unrelated bits. A crate staging test confirms that failed Cargo integration
tests withhold the package.

## Remaining scope and Modbus TCP readiness

This implementation generalizes typing and Cargo publication for the contracts
already admitted. Binary application generation still expects the existing
fixed header role set and empty or terminator-delimited ASCII enumeration
payload. The packet segment tools support both significance orders. Field
nesting, fixed and variable binary arrays, arbitrary byte-sequence fields,
field-dependent lengths outside the existing packet framing, general range
types, bitfield payloads, and new discriminator formats need additional
source-backed Semantic IR and executable verification. Multi-trigger presence
and unresolved variant selection remain explicitly unsupported. Source
relationships stay in the master and scope reports. Only the already supported
relationships have generated behavior.

The fixture for multi-byte segments qualifies the shared binary primitive.
Recursive binary payloads and additional application framing contracts remain
open. Subsequent Modbus TCP qualification requires that generalized binary
lowering, source-backed transaction and length semantics, and independent
fixtures for normal and exception responses.
