# Generalized typed Rust code generation

## Application library qualification from 238ed6c

The feature branch starts at `238ed6c`, which includes adaptive semantic recovery
and an earlier typed Rust generator. That baseline already emitted concrete
fields in many messages and a Cargo package. The older dynamic generator and
the first migration are described in the historical review below. Replaying a
saved master on the actual branch base makes changes in this iteration measurable.

### What changed for application code

The old emitter coupled receive tolerance to outgoing storage. A caller could
construct a valid outgoing period yet still had to handle a missing period in
its getter. Separate scopes for the same interval also defined incompatible
Rust types. On the historical lower-case `a` with the current API, a decoded
short frame retains its omission and conversion to an outgoing message checks
the required period.

```rust
use open_amip_standard_version_1_17_revision_f_messages::messages::a_lower;
use open_amip_standard_version_1_17_revision_f_messages::Integer;

let outgoing = a_lower::Message::new(Integer::from(5))?;
assert_eq!(outgoing.alive_interval(), &Integer::from(5));
assert_eq!(outgoing.encode(), "a 5\n");
let short = a_lower::Message::parse(b"a\n")?;
assert_eq!(short.alive_interval(), None);
assert!(a_lower::Message::try_from(short).is_err());
```

At the base revision the outgoing getter returned `Option<&Integer>` and the
separate periodic-behavior module required a different message type. Two
external consumer signatures deliberately exercise these differences. Both
failed on the base with Rust type error E0308 and compiled against the feature
library. Upper-case `A` and lower-case `a` retain independent identities.
Their public imports remain `a_upper` and `a_lower` across full and selective
generation. Names are allocated against all declarations before selection.

| Wire shape | Application-facing Rust |
| --- | --- |
| Required scalar | Concrete field and typed constructor parameter |
| Optional scalar or omission default | `Option<T>`, with separate supplied and effective-value accessors |
| Receive-tolerated omission | Separate `ReceivedMessage` where incoming and outgoing domains differ, with checked `TryFrom` |
| Closed numeric or text domain | Rust enum with exact wire literal mapping and source-backed variant documentation |
| Exclusive conditional fields | Typed selector variants carry required fields for each arm. Other admitted conditions run in the constructor and decoder |
| Disjoint payload alternatives | A message enum wraps branch structs. A branch constructor validates its discriminator before it can encode |
| Indexed arguments | One typed sparse map per family. The finite upper bound selects `u8`, `u16`, `u32` or `u64`. Open domains use `UnsignedInteger` |
| Binary application packet | Directional `Request` or `Response`, native sequence width, a typed payload where applicable and a correlated success-response decoder |
| Confirmed empty transmit frame | A zero-sized message with a constant encoder. Receive admission remains independent |

For example, historical `B` exposes separate primary receive/transmit decimal
values and two sparse families, `rx_by_index` and `tx_by_index`. The two
families have independent bounds and preserve normalized duplicate detection.
Wire keys with unbounded suffixes sort by their full spelling during
serialization. A layout with only statically named fields emits them directly
in canonical order. Finite source domains can still be sparse. The source
record distinguishes primary fields and indexed families. Exact accessor
names can differ between independently extracted masters.

The historical B message stores the following four fields. They are private
because its constructor validates both family bounds and the numerical wire
grammar. Each field has a typed public accessor.

```rust
pub struct Message {
    rx: Decimal,
    tx: Decimal,
    rx_by_index: std::collections::BTreeMap<UnsignedInteger, Decimal>,
    tx_by_index: std::collections::BTreeMap<UnsignedInteger, Decimal>,
}
```

The previous binary request encoder and decoder defined separate request
structures with a `u64` sequence. A consumer of the final OpenBMIP crate can
use the same request in both scopes and pass its validated `u16` sequence
directly to the success-response decoder. This fragment ran in a separate
release application against both archived libraries. Here `openbmip` is the
Cargo dependency alias.

```rust
use openbmip::messages::buc_rst::{Request, request, response};

let outgoing = Request::new(0x17b6u16)?;
let bytes = [17, 2, 23, 182, 0, 0, 111, 135];
assert_eq!(outgoing.encode()?, bytes);
let sent = request::decode(&bytes)?;
let reply = response::decode(&[145, 10, 23, 182, 0, 0, 48, 5], sent.sequence())?;
assert_eq!(reply.sequence(), outgoing.sequence());
```

### Master, lowering and runtime

Production publishes the v2 JSON master before generating Rust. Its canonical
manifest, source, full Semantic IR, message projections and generation policy
remain the data authority. All generator entry points use the validated master.
The lowerer borrows the admitted records. It never writes additional facts
back into extraction. Analysis-only, graph-only, JSON-only and compatible
offline replay retain their original admission and publication policies.


```mermaid
flowchart LR
    Document --> Extraction["Extraction and evidence validation"]
    Extraction --> Master["Published JSON master"]
    Master --> Text["Text layout and frame"]
    Master --> Packet["Packet layout and transport"]
    Master --> Cases["Independent contract cases"]
    Text --> Modules["Typed Rust modules and shared dependencies"]
    Packet --> Modules
    Modules --> Cargo["Staged Cargo package"]
    Cases --> Cargo
    Cargo --> Gates["Cargo gates and path consumer"]
    Gates --> Published["Qualified package and scope manifest"]
```

The lowering layer uses different Rust data types for different jobs. The
master loader validates consistency between the document, IR, projections and
policy through the existing canonical content checks. A text `Layout` contains ordered field records,
bindings, logical domains and presence. `Alternatives` composes those layouts
with proved disjoint selectors. `PacketLayout` carries packet field roles,
segments and framing contracts. `RustModule` declares emitted fragments,
their shared owners and runtime dependencies. The independent case builder
uses admitted contract properties and source vectors to construct wire
expectations. The batch manifest links the resulting executable evidence back
to the original scope.

- A text layout projects logical domains, source identities, bindings, omission
  defaults and presence constraints. A separate frame carries encoding,
  separators, selector, comment policy and independent receive tolerance.
  Alternative branches compose the same layout. A named conditional group
  becomes a Rust constructor enum when the selector establishes a finite,
  source-exclusive set of arms. Predicates outside the admitted subset remain
  unresolved.
- A packet layout records the selected header, ordered bit segments, native
  field widths, discriminator, direction, length contract, terminator and
  integrity configuration. The runtime validates a header and borrows the exact
  length-dependent byte slice before decoding a typed payload. Source geometry
  can describe either significance order and fields sharing individual bytes.
- A lowered Rust module declares its runtime dependencies explicitly. A shared
  configuration combines a validated semantic owner, common implementation and
  optional receive fragment. Identical directional APIs for the same entity
  share their definition. Independent fields with similar encodings retain
  distinct semantic types. Traceability records every source span available
  from the prepared closure. The parameter inventory identifies anonymous
  positions, presence, defaults, wire bindings and outgoing Rust types. A positional
  name requires corroborating spelling in the parameter’s cited evidence.
  An internal alias alone leaves the public accessor at its stable ordinal.
- `Integer`, `UnsignedInteger` and `Decimal` use private normalized decimal
  digits. Their public API provides numerical order, checked native conversions,
  formatting and parsing. `Decimal::from_scaled(-125, 1)?` constructs exactly
  minus 12.5. `into_scaled_parts` returns the coefficient and minimal scale.
  Binary floating point would lose admitted precision and a fixed decimal type
  would bound the input. The existing generator already owned the canonical
  exact representation. Reusing it keeps generated crates offline with zero
  external packages. A distinct wire formatter handles the source fraction
  mark. Sign restrictions from a wire grammar are validated at construction.
- The stable public imports group directions by message. Encoders and codecs
  for one request share the Rust type, and supported transaction pairs share
  the native sequence representation. The shared runtime holds the numeric,
  error, parsing, packet and transport algorithms once per package. Scope
  modules retain their wire-specific constants and accessors.

### Standalone package and publication

The batch manifest gives the active immutable package directory in
`cargo_crate.path`. Its Cargo project contains `Cargo.toml`, `Cargo.lock`,
a README with an executable example, `src/lib.rs`, `src/messages/`,
applicable `src/runtime/` and `src/transport/` modules, and `generation.json`.
Cargo discovers per-scope files through `tests/contracts.rs`. Consumer examples
and compile-fail checks live under `tests/api/`. The `tests/shared/` suites
exercise numerics, request/reply correlation and application-over-stream
interoperability when their prerequisites are available.

Qualification formats the staging tree, creates the offline lockfile, checks
formatting, checks all targets, runs strict Clippy, tests debug and release
targets, runs rustdoc, and tests the public API from a second Cargo project.
The package manifest fingerprints every formatted file, the lockfile, examples
and tests, and identifies the runtime API version. The immutable package name
covers that manifest. Reuse compares actual file contents. Local Cargo build
products stay outside the source inventory.

A failed collection build is bisected to isolate attributable errors.
Qualifying the surviving collection again also tests its relationships.
Compilation, behavioral failure, missing tools, missing independent cases and
collection conflicts have distinct outcomes. Only successful scopes receive
an active artifact with a qualified source and test path. Immutable diagnostic
files, old generations and unrelated destination files are preserved. The
legacy single-file exports include their local runtime closure for callers that
explicitly compile standalone modules. Cargo path dependencies use the shared
types.

Two concurrent processes published the same selective P crate into a
directory containing an independently owned Cargo project. The processes
converged on one immutable package and preserved the user’s Cargo manifest,
source and notes. Repeating the operation produced the same batch manifest
bytes. After a controlled edit of the qualified Cargo manifest, regeneration
preserved the edited file, withheld all active Rust artifacts and recorded the
conflicting path. Filesystem publication errors currently use the
`execution_unavailable` outcome with a detailed cause. A foreign batch
manifest was rejected before publication. The same ownership regression ran
for a single text scope, a two-scope text/behavior collection and a six-scope
packet/transport collection. [Publication reuse regression](rust_qualification.md#tool-and-test-inventory)

### Limits and subsequent qualification

The public generation model covers admitted text fields, alternatives,
conditional and indexed layouts, fixed segmented binary headers, length-bound
payload frames and the existing escaped transport contracts. Application packet
admission still requires the source-backed header roles and a supported empty
or ASCII enumeration payload. It cannot infer nested application records,
arbitrary binary array element types, arbitrary discriminator predicates,
numeric exponents or missing source labels from byte examples. Numeric boolean
spellings only acquire enum or Boolean semantics when their source domain
establishes that meaning. The admitted masters supply no general Boolean
logical parameter type.

Synthetic fixtures exercise multi-octet integers in both significance orders,
non-byte-aligned segments, nested header and length-dependent payload,
alternative text discriminators, variable-length frames and conditional
presence. Modbus TCP remains a subsequent qualification. Its source must
establish its framing, lengths, transaction correlation, function-specific
data and exception alternatives. These would need general binary application
layout support and independent source vectors. No Modbus message definitions
or production rules were introduced. Existing binary admission still describes
packet direction, command, status, version, sequence and length roles. Source
geometry determines their widths and bit ordering. The generator requires an
already supported integrity configuration and qualified coverage. A protocol
with different role semantics or integrity rules needs new general contracts
and executable examples before generation can proceed.

### Matched baseline and final results

The branch base was the tip of GitHub `master`, `238ed6c3f7db`. Both release
executables processed the same archived bytes with the same operator policy.
The archive inventory includes the master, complete Semantic IR, embedded
source and every referenced message projection. The comparison covers every
admission, blocker, assurance level, dependency, canonical identity and
contract fingerprint in the batch report. It also compares independently
verified scopes and checks that every previously executed source span survives.
The executable result and its source-semantic assurance remain separate.
[Per-snapshot hashes, scope lists, counts and execution results](generalized_typed_rust_codegen_qualification.json)

Of 40 distinct saved JSON snapshots, both releases accepted 38. Both published
29 libraries and reported zero eligible scopes for nine inputs. The other
two snapshots failed the same original-payload-obligation witness validation
for `entity:123964`. All 38 accepted semantic and readiness projections matched.
Repeating the complete 40-snapshot matrix reproduced every one of the 727
baseline output files and 1,310 final output files byte for byte. Both stored
per-file SHA-256 inventories. The baseline and final batches also matched when
starting with each of the
two original historical IR files and their Markdown sources.

| Saved input | Baseline verified scopes / identities | Final verified scopes / identities | Verified wire identities or relationships |
| --- | ---: | ---: | --- |
| Historical OpenAMIP | 9 / 8 | 9 / 8 | A, B, E, F, K, P, a, c. The extra scope is the periodic behavior of a |
| Historical OpenBMIP | 40 / 16 | 40 / 16 | 11 request encoders and 11 request codecs, 8 successful-response encoders and 8 codecs, 2 shared transports |
| Portable control | 0 / 0 | 0 / 0 | Unresolved obligations prevent generation |
| Portable intermediate | 7 / 7 | 7 / 7 | A, B, F, G, K, P, c |
| Matched production OpenAMIP | 10 / 10 | 10 / 10 | A, B, E, F, G, K, P, S, a, c |
| Fresh production OpenAMIP | 9 / 9 | 9 / 9 | A, B, E, F, G, K, P, S, c |

OpenBMIP kept all three correlated success transactions and both transport
scopes. Selecting command 23 produced a six-scope crate including its
applicable message directions and transport. Independently selecting
upper-case A, lower-case a, B and P produced four usable single-codec crates.
A blocked input retains its batch diagnostics without an active library.

| Semantic metric, equal at base and final | Historical AMIP | Historical BMIP | Portable control | Intermediate | Matched | Fresh |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Typed semantic records | 207 | 285 | 169 | 201 | 223 | 211 |
| Typed parameter records | 24 | 7 | 33 | 39 | 43 | 39 |
| Complete directional payload contracts | 8 | 21 | 7 | 7 | 10 | 9 |
| Indexed families | 4 | 0 | 4 | 4 | 4 | 4 |
| Conditional payload contracts | 0 | 0 | 0 | 0 | 0 | 0 |
| Unresolved findings | 49 | 79 | 46 | 44 | 46 | 44 |
| Generation-ready message scopes | 9 | 38 | 0 | 7 | 10 | 9 |

Conditional contracts, disjoint alternatives, short received messages and
encoder-only layouts have dedicated protocol-neutral executable fixtures.
The exact local eight-codec production master containing M was unavailable.
The search examined 454 saved batch reports and 40 distinct archived masters.
In the matched master the M payload admits a cardinality of zero although
its source minimum is one. M remains blocked. Tests construct an analogous
required enum and optional decimal, accept the documented inbound omission
and reject conversion of that short frame to an outgoing message. The
compile-fail consumer checks the mandatory constructor argument. No repaired M
codec is claimed for a master with conflicting facts.

### Generated size, duplication and timing

Source bytes are the sum of Rust files under the qualified crate's `src/`.
Test bytes include the persistent contract suites, positive application
examples and compile-fail examples under `tests/`. Times in this table cover
the complete release CLI invocation, including its qualification and
publication. Several independent cases ran concurrently.

| Saved input | Baseline source bytes | Final source bytes | Baseline test bytes | Final test bytes | Baseline seconds | Final seconds |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Historical OpenAMIP | 60,524 | 85,481 | 38,740 | 58,382 | 2.903 | 4.500 |
| Historical OpenBMIP | 119,541 | 83,989 | 48,081 | 95,058 | 7.454 | 6.333 |
| Portable intermediate | 55,489 | 78,755 | 37,733 | 54,233 | 2.390 | 3.838 |
| Matched production OpenAMIP | 71,363 | 101,882 | 49,507 | 71,753 | 2.887 | 5.109 |
| Fresh production OpenAMIP | 67,407 | 96,434 | 46,781 | 67,624 | 2.378 | 5.297 |

Historical OpenBMIP request definitions fell from 22 to 11 and response
definitions from 16 to 8. Packet header field insertion sites fell from 224 to
six in one shared header. The matched OpenAMIP crate has one framing
configuration where the base emitted ten. Integer and decimal type definitions
occur once in each applicable crate. The new text APIs add separate outgoing
and received structures, checked numeric conversions and parameter
documentation. These additions increased text source size.

A separate serial run timed the top-level tools invoked by each production
generator. For matched OpenAMIP, direct per-message `rustc` invocations fell
from ten to zero. Total time changed from 2.702 to 4.103 seconds and time in
tool processes from 1.607 to 3.054 seconds. For OpenBMIP, direct `rustc`
invocations fell from 40 to zero. Total time changed from 6.316 to 5.229 seconds
and tool-process time from 2.924 to 2.464 seconds. Cargo performs internal
compilation in these measurements. The balance includes lowering, independent
case construction, file I/O and publication. Build caches and local concurrency
affect the absolute timings.

Building the release generator offline from an export containing only tracked
source and the baseline dependency lock took 72 seconds in a separate target
directory. Its full matched OpenAMIP publication (56 files) and full historical
OpenBMIP publication (178 files) were byte-identical to those from the working
checkout. This comparison included the batch manifest, scope files, Cargo
configuration, runtime, integration suites and source evidence manifest.

### Executable and source qualification

- Repository debug and release passed 903 tests each at the base and 917 each
  on the final generator. Rust 1.100.1 passed formatting, all-targets checking,
  Clippy with warnings denied, release binary builds and rustdoc. The project’s
  `just build-release` recipe passed. The minimal-feature CLI built offline
  and all 608 library tests passed with default features disabled.
- Both releases passed all 107 historical test cases on the historical masters.
  The final harness runs the 19 suites as a separate Cargo consumer with the
  archived wire literals and negative expectations. The original, unchanged
  verifier also passed all 107 against its pinned older artifact files.
  [Historical Cargo oracle](rust_qualification.md#tool-and-test-inventory)
- Source-table checks exercised 29 wire assertions on historical OpenAMIP, 40
  on the matched master, 37 on the fresh master and 30 on the intermediate
  master. These externally transcribed cases check the underlying declaration
  and parameter evidence. The generated manifests separately indicate where
  literal worked frames were present and executed. On historical OpenBMIP
  both transport scopes exercised the two original worked byte vectors.
  The other 38 scopes have contract-derived cases. The worked command does
  not admit an application codec in this master.
  [Revision F external checks](rust_qualification.md#tool-and-test-inventory)
- Ten relocated representative libraries passed the five requested Cargo gates
  and rustdoc. Repeated generation produced identical complete output
  inventories. Historical OpenBMIP ran 74 persistent tests per profile,
  41 positive rustdoc examples and 86 compile-fail cases. The matched
  OpenAMIP crate ran 29 persistent tests per profile, 11 positive rustdoc
  examples and 33 compile-fail cases. The portable zero-scope control
  continued to withhold its library.
- The storage regression detected dynamic fields in five pinned older OpenAMIP
  modules. Two typed API checks rejected the actual branch base with E0308
  and passed against the final crate. A separate inventory audit covered
  every published package in the 40-snapshot matrix. Its 205 scope occurrences
  referenced 1,458 semantic records and 3,036 exact source spans. All 458
  parameter entries matched their source contracts, including indexed binding,
  default spelling, packet header widths or enumeration payload configuration
  where applicable.
- Ordinary compatible checkpoint replay with an unreachable provider reproduced
  every byte in the base's 37-file master and its Semantic IR. Master SHA-256
  was `3f84f73234ee19059eef0412d887537dc1aeccbc012bd0463a2d44f2d4f4ca7e`
  and IR SHA-256 was
  `7b92fb04ac59898abe94b08105d8b6b0d5883938026d4e2521b33e7c2230bce0`.
  Repeating publication preserved the source, checkpoint and generated files.
  An archived schema-35 checkpoint was explicitly rejected. With `--no-codegen`
  the same master was published. With the Cargo toolchain removed from PATH
  ordinary production still published that master, reported ten unavailable
  scopes and activated zero Rust artifacts. Graph-only replay reproduced all 14
  baseline diagnostic files byte for byte and published no protocol package. Analysis-only
  with `--extract-only` also passed with all 14 diagnostics identical. A separate
  negative control left ordinary document completion enabled while the provider
  was unreachable. Both revisions returned the same connection error and
  produced equivalent diagnostics after excluding the recorded elapsed time.
- Two standalone library archives were unpacked outside the repository. A
  third release application used only their Cargo path dependencies to send and
  decode a typed decimal text message, encode an exact binary request and check
  its successful reply sequence. It ran offline and passed strict Clippy.
  Both generated public API documentation sets built with warnings denied.
  The legacy explicit F generation CLI separately produced both its qualified
  package and a self-contained Rust module that compiled under denied warnings.

### Reproduce a local generation or comparison

Use direct JSON generation for the next local run. A saved validated master
contains the source bytes and implementation policy. No clean extraction,
inference service or online continuation is needed.

```sh
cargo build --release --bin aifix_message_context
target/release/aifix_message_context --generate-from-json "$MASTER/manifest.json" \
  --output "$OUTPUT"
crate=$(jq -er '.cargo_crate.path' "$OUTPUT/manifest.json")
cargo test --manifest-path "$OUTPUT/$crate/Cargo.toml" --locked --offline \
  --target-dir target/generated-protocol-check --all-targets
```

To qualify the local production master containing M, point the same command
at that exact master and retain its batch report. A saved master with a
conflicting M contract still requires evidence-backed semantic completion
before it can generate that codec.

Append `--message B` to the generator invocation to request a selective
crate. Its package README contains the Cargo dependency declaration, workspace
independent import paths and a tested example. To repeat the portable check
from a clean checkout, unpack the committed fixture into a new directory and
qualify its intermediate saved master.

```sh
mkdir "$CORPUS"
tar -xJf tests/qualification/fixtures/openamip-revision-f.tar.xz -C "$CORPUS"
cargo run --locked --bin aifix_qualify -- typed-codegen target/release/aifix_message_context \
  "$CORPUS/intermediate-y/master/manifest.json" "$RESULTS"
```

For the complete matched comparison use separately built baseline and feature
release binaries. The input file maps distinct case labels to saved manifest
paths. The harness copies each closure into the results directory, computes
SHA-256 inventories, runs both generators and compares admissions, evidence,
scope outcomes and executable source vectors.

```sh
cargo run --locked --bin aifix_qualify -- matrix master "$BASE_BIN" "$FEATURE_BIN" \
  "$SAVED_MASTERS_JSON" "$NEW_RESULTS" --typed-corpus --jobs 2
```

#### Inputs and implementation revisions

The raw historical sources and IR used for this run were in
`../aiagents11-evaluation/final/amip-m9-replay/first/` and
`../aiagents11-evaluation/final/bmip-replay/first/`. Their IR filenames were
`offline.json.semantic-ir.json`. The corresponding saved masters were under
`target/typed-codegen-qualification/amip-master/` and
`target/typed-codegen-qualification/bmip-matched-master/`. The binary request
status policy was the saved value zero with the rationale from the original
worked command. The archived operator policy is part of the JSON input.

Matched and fresh production masters came from the existing
`target/adaptive-qualification/release-matched/document/` and
`target/adaptive-qualification/release-clean/document/` results. The portable
control and intermediate closures were individually checked against every
member referenced by the manifests in `tests/qualification/fixtures/openamip-revision-f.tar.xz`.
The historical oracle source directory was
`../aiagents12-evaluation/continuation-saved-qualification/`.
The new qualification archive lives alongside this checkout in
`../typed-rust-codegen-qualification-20261220/final/`. There,
`matrix/<snapshot>/master/manifest.json` is a directly executable generator
input. `libraries/` contains the two standalone library archives and the
external consuming application. These workspace paths identify the saved
inputs used here. The checked-in portable fixture and the public generation
commands can be used independently of this archive.

The local source archives contain only the qualified Cargo inputs. The
verification evidence archive includes a SHA-256 inventory of its members.
Both code fragments in this review were also run in an external Cargo
application against the named packages.

| Local deliverable | Bytes | SHA-256 |
| --- | ---: | --- |
| `libraries/openamip-library.tar.xz` | 17,304 | `c89f08e5b651ede5699b10bc83769ac800665702d67d50ae0b6aa5d93784decc` |
| `libraries/openbmip-library.tar.xz` | 21,076 | `27ece65f8ef032ca36afdc3b201152f67b8fd67421742107203629ba85ac748f` |
| `matched-verification-evidence.tar.xz` (3,404 evidence files) | 5,452,492 | `0ffdfe9daa5fa3bcbe6da8d53bb758798f2b7a1bde511186eb88c78fd9c17814` |

| Change | Feature commits |
| --- | --- |
| Permanent production requirements and Cargo package gates | `7ef66a2`, `1d5e0a0`, `7ea4a6f` |
| Exact numbers, required outgoing, tolerant receive and compile-fail checks | `451ddb0`, `4aec988`, `21322b2`, `5b3c760` |
| Explicit shared runtime dependencies, packet types and framing | `31c7e40`, `5d2da80`, `ed0241c`, `5f14914` |
| Master provenance, validated alternatives and synthetic Cargo fixtures | `d7a8978`, `d66b600`, `1484cfa` |
| Runtime tests, cross-scope type identity, conditional constructors and stable imports | `00c8add`, `eadd169`, `36ca73f`, `c3c431b` |
| Field documentation, independent compound and packet vectors, shared wire grammar | `897838d`, `bf295ce`, `e4526e3` |
| Index bounds, typed transport composition and every generation entry point | `f1a9c39`, `8d321d9` |
| Matched corpus, evidence-backed labels and independent API/provenance checks | `9e1f943`, `52f2294`, `04ea9f5`, `57dd84f`, `6f1361a`, `4acf6d2`, `9a58908` |

#### Execution window and transfer

Work started on 2026-12-20 at 08:36:09 UTC. Final consolidation completed
at 10:36:09 UTC after 120 minutes and 0 seconds. The final window
covered the release and corpus checks, clean source build, standalone Cargo
consumers, archive replay and documentation. Direct regeneration from the
compressed evidence archive reproduced the historical binary and matched
text publications of both releases.

The feature branch is local. GitHub SSH host verification failed and
HTTPS authentication was unavailable in the noninteractive environment.
The complete branch history is available in the qualification directory as
`typed-rust-codegen.bundle`. Its sibling `git-bundle.json` records the tip
and SHA-256. A fresh bare clone and Git object validation check the transfer.

## Historical review against 5066a0c

### Scope and input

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

### Lowering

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

### Cargo project and verification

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

### Baseline and final qualification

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
[typed-codegen](rust_qualification.md#tool-and-test-inventory).

```sh
cargo run --locked --bin aifix_qualify -- typed-codegen \
  target/release/aifix_message_context "$MASTER/manifest.json" "$RESULTS" \
  --baseline "$BASELINE"
```

Use a new results directory. The script runs both JSON-only generations,
compares their bytes, and runs formatting, all-targets checking, Clippy with
warnings denied, and debug and release integration tests for each published
Cargo package. To run the source-based OpenAMIP oracle with those same outputs,
use `cargo run --locked --bin aifix_qualify -- revf-oracle "$MASTER" "$RESULTS/first" "$RESULTS/source-oracle"`.

The workflow's synthetic provider and direct generator fixtures cover
encoder-only publication, case-sensitive text selectors, mixed positional and
named values, disjoint variants, conditional fields, evidence preservation,
and failed executable verification. A separate binary fixture uses fixed byte
vectors for both two-octet significance orders and a field sharing a byte with
unrelated bits. A crate staging test confirms that failed Cargo integration
tests withhold the package.

### Remaining scope and Modbus TCP readiness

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
