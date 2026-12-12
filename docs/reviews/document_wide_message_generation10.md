# AIAGENTS10 document-wide message generation

## Workflow

```sh
cargo build --locked --offline --release -j 16
AIFIX_COVERAGE_AUDIT_JSON=coverage.json target/release/aifix \
  -t extract_message_tables -a specification.md --document-wide generated \
  --allow-model-supported
```

Supply the configured inference provider as for ordinary extraction. The workflow retains the extraction checkpoint, exports the evidence graph as `coverage.json.semantic-ir.json`, and writes a per-direction, per-scope coverage report and Rust module collection under `generated`. The manifest identifies the collection entry point and the exact source, contracts and Rust contents. For a qualified binary request profile, supply `--request-status-policy VALUE 'source or operator justification'` explicitly. The value applies to outgoing encoders and their restricted decoder profiles.

```sh
AIFIX_IDENTITY_REPLAY=1 AIFIX_COVERAGE_AUDIT_JSON=replay.json target/release/aifix \
  -t extract_message_tables -a specification.md --document-wide replayed \
  --allow-model-supported
target/release/aifix_message_context --batch-rust specification.md \
  coverage.json.semantic-ir.json regenerated --allow-model-supported
```

Replay and standalone batch generation use saved evidence. Apply the same explicit assurance and request policy to reproduce a model-supported binary batch. Entire checkpoint and document bytes must match for controlled replay.

## Integration and assurance

Ordinary extraction exported the projected message inventory and source assertions. Wire discriminator review defaulted to zero selections, table catalogue discovery was opt-in, and semantic formalization required explicit scope and entity selectors. Export ran after the optional stages. The legacy readiness sidecar counted assertion and table candidates and could not establish typed implementation readiness. Generation used a separate CLI with a selected entity and assurance policy.

The document-wide workflow schedules shared protocol definitions followed by each eligible identity and direction. It retrieves local declarations, assertion evidence, qualifications and table cells. Each iteration records admitted facts and dependency closures. The runtime stops on lack of progress or the configured pass, call or inference-time budget. Focused authority recovery verifies table purpose, the exact identifier column and the current row. A bounded payload refinement can recover an explicitly ordered numeric tuple and check its omissions and defaults in a separate evidence review. Each admitted result passes the evidence and graph validators. Cached results and unknown or conflicting fields remain available for replay.

Structural and model-supported records use the existing Semantic IR. Frame syntax, decimal syntax, packet structure, header roles, payload conventions, integrity and the stream envelope are shared via dependency references. Case-sensitive source occurrences, locally resolved entities and typed wire families have separate metrics. Competing selector assignments block emission until their relationship and variant selection are established. Batch-specific structural relationships link a qualified periodic report rule to its exact report identity. They carry no behavioral implementation guarantee.

Generation independently gates each scope. Closed positional numeric tuples, exact enums and a single named decimal are supported text layouts. Wire compatibility with short or excess inputs follows the admitted receive rules. Binary closed slots require their exact directional source witnesses. The batch manifest records generation assurance, policy and blockers. Independent acceptance reports can bind a tested scope to the emitted artifact digest and contract fingerprint. The framework generation manifest itself claims at most L3. External checks establish L4 and stream-envelope L5 for the exercised scopes. Behavior and transactions remain unverified.

## Corpora and controlled runs

The AIAGENTS9 reference commit `0aaf5e3ba2e7f3423e1640d011a392f38014188b` and starting master `008b00b6cc0a3443280916f221882a83980f04f5` have identical tree `d0748505ac2fa389cecce6b988b42d92f8507d43`. Evaluation preserved exact source and starting checkpoint hashes in isolated workspaces. The reference denominators are 31 OpenAMIP families and 36 OpenBMIP numeric command-code families. These exclude reserved and vendor ranges. An unresolved special-form OpenAMIP selector discussed in both digit and letter spellings counts as one reference family. Discovery recall uses exact declaration anchors or qualified command codes. Local registry resolution alone cannot establish reference recall or operative authority.

| Mode and snapshot | Projected entries | Anchored reference families | Typed records | Graph nodes / edges | Verified application identities |
| --- | ---: | ---: | ---: | ---: | ---: |
| OpenAMIP independent fresh extraction-only control | 11 | 8 / 31 | 0 | 3,995 / 4,433 | 0 |
| OpenAMIP targeted completion of saved extraction | 34 | 28 / 31 | 174 | 3,980 / 4,449 | 6 |
| OpenAMIP first live integrated snapshot, guarded regeneration | 64 | 29 / 31 | 306 | 4,148 / 4,592 | 4 |
| OpenAMIP later fresh run before focused authority recovery | 71 | 28 / 31 | 162 | 4,182 / 4,550 | 1 |
| OpenAMIP focused continuation of the later fresh run | 71 | 28 / 31 | 284 | 4,183 / 4,550 | 5 |
| OpenAMIP final source-started run | 109 | 27 / 31 | 363 | 4,094 / 4,426 | 6 |
| OpenBMIP matched starting checkpoint, replayed | 39 | 35 / 36 | 26 | 9,292 / 9,839 | separately selected AIAGENTS9 scopes |
| OpenBMIP targeted completion of saved extraction | 39 | 35 / 36 | 218 | 9,307 / 9,839 | 11 |
| OpenBMIP live integrated snapshot, guarded regeneration | 60 | 25 / 36 | 397 | 9,031 / 9,635 | 12 |

Fresh extraction controls reuse the same source and have different inference outputs. Matched replay holds source and checkpoint bytes constant for attribution. A full live run also includes legacy extraction calls outside the bounded catalogue and completion counters. The earlier user-supplied extraction summary belongs to another execution.

The saved OpenAMIP batch establishes seven canonical wire families, seven complete directional payload contracts, and seven verified application-wire scopes over six distinct identities. It retains two supported graph relationships and adds one evidence-bound periodic-report relationship. The saved OpenBMIP batch establishes 24 canonical families and 20 complete directional payload contracts, with 23 verified application-wire scopes over 11 identities and two verified stream scopes. Its 35 typed discriminator findings include entries with incomplete operative payloads. The fresh binary batch establishes 25 independently anchored families, 24 unambiguous canonical family projections, two ambiguous shared-selector family projections, and 25 verified application-wire scopes over 12 identities. Reference anchors and projected families measure different properties. The saved batches retain 92 and 114 model-supported facts, respectively. Independent acceptance leaves those assurance labels intact.

Matched offline replay regenerated four historical IR snapshots byte-for-byte, reproduced the ten selected AIAGENTS9 artifacts and executed 74 independent checks. Two isolated document-wide replays produced identical IR, manifest and Rust bytes for each saved corpus. Incremental re-emission preserved existing Rust file bytes and modification times. An eight-run concurrent publication check preserved the collection and refused an unrelated existing manifest. Zero-call, zero-iteration and zero-inference-time probes retained the original source and checkpoint hashes without calling the provider.

| Corpus and scope | Independently verified identities |
| --- | --- |
| OpenAMIP original application wire | `a`, `E`, `K`, byte-identical to AIAGENTS9 |
| OpenAMIP additional text frames | `A`, `F`, `c`, plus a second independently qualified application frame profile for `a` |
| OpenBMIP original application request encoder and restricted decoder | `SPOLARIZATION`, `GPOLARIZATION`, byte-identical under the matching explicit policy |
| OpenBMIP original application success-response encoder | `SPOLARIZATION`, byte-identical to AIAGENTS9 |
| OpenBMIP additional saved-checkpoint request encoders and restricted decoders | `GFAULTSTATUS`, `GPAPOWER`, `GHEARTBEAT`, `GLOSCILLATOR`, `RSTATUSLATCH`, `GSOFTWAREVER`, `GCALIBFILE`, `BUC_RST`, `GPOWERAMP` |
| OpenBMIP additional fresh-snapshot-only request encoders and restricted decoders | `GPRODUCTID`, `GBANDSEL` |
| OpenBMIP transport | Escaped stream encoder and bounded stream frame codec, two shared scopes |

The text acceptance checks use source-derived frames, exact selector case, malformed input, missing and excess positions, defaults and framing. The binary acceptance checks derive empty request payloads from each detailed command declaration and use an integrity oracle with a different recurrence from the generator. The guarded fresh runs confirmed that misleading status selectors, a repeated column label, omitted named fields, and a collapsed compound packet cannot pass the applicable readiness gates.

The final source-started OpenAMIP run recovered `a`, `E`, `K`, `A`, `F`, and `c` without a target list. All six text frame artifacts passed 21 independent checks. Two offline runs from the completed checkpoint reproduced its live IR and all six Rust modules byte-for-byte. The saved checkpoint run also reproduced the original specialized `a` wire profile and passed 33 independent text checks over seven application scopes. The final source-started run used 125 catalogue calls and 440 completion calls, with 95 exact cache hits. Completion included 145 interpretation calls and 295 evidence reviews. The local server logged 789 launches across the initial and resumed process intervals, including extraction and legacy review. The final snapshot has 11 complete directional payload contracts, 11 typed discriminator findings and one supported graph relationship. Its four unanchored reference families remain open. The acquisition resumed from a preserved intermediate extraction checkpoint after a history-scope fix, with source bytes verified before and after the resume.

The live interpretation provider was Qwen3 4B Instruct 2507 Q4_K_M on the existing local wrapper with 16 worker threads, one request slot and a 28,160-token context. The Devstral label in the earlier supplied metrics identified the assertion cache for that run. A matched setup control classified the same shared framing and syntax from identical source and checkpoint bytes. Three isolated setups used 24 calls and 1,615 completion tokens. One pooled setup used eight calls and 516 completion tokens. All four setups produced identical shared records, including their evidence bindings. The isolated setup repeated 16 exact requests. This measures shared setup cost. The final targeted text artifacts reuse framing and text syntax across six identities and decimal syntax across four. The guarded fresh binary batch reuses five shared packet records across 12 identities.

The saved text case required 148 completion calls followed by 97 and 3 refinement calls. The saved binary case used 220 completion calls and 89 exact cache hits. The earlier live runs used 64 catalogue calls each, plus 296 OpenAMIP or 394 OpenBMIP completion calls. Fresh binary completion recorded 116 cache hits. The focused text authority continuation used 285 completion calls, of which 183 were evidence reviews, plus 38 cache hits. These are bounded-stage counts. Offline replay, code emission and independent Rust acceptance used zero inference calls. Generated Rust required zero manual repairs.

## Framework qualification

Formatting completed cleanly. The locked offline debug and release suites each passed all 664 framework tests. Strict Clippy and the locked offline release build passed. The two release executables match the pinned corpus evaluation executables byte-for-byte. The existing local lockfile hash is recorded with the binaries. The matched acceptance suite also rejected exact-source mutations to payload order, lexical rules, packet roles, integrity, envelope substitutions and timing clauses. Checked generation with reviewed-only assurance withheld automatic facts. Missing and out-of-range request-status policies withheld the dependent request scopes while retaining the qualified response and stream scopes.

A delayed-provider check made one request and returned a coverage report when the one-second inference budget expired. The process took 1.736 seconds including setup and output publication. It preserved the original source and checkpoint while the provider request was still blocked. A changed source digest blocked generation before output creation.

```sh
cargo fmt --all --check
cargo test --locked --offline --all-targets -j 16
cargo test --locked --offline --release --all-targets -j 16
cargo clippy --locked --offline --all-targets -j 16 -- -D warnings
cargo build --locked --offline --release -j 16
```

## Remaining gaps

- Catalogue recall and authority vary across fresh runs. Exact source authority is required for history, reserves, references, status-only tables and duplicate spelling. Reference families with absent locators remain separate from locally unresolved identity.
- The saved text case misses three reference entries, including a damaged narrow continuation with a combined selector and prose. The saved binary case misses the extended status entry outside the central numerical blocks. The earlier fresh binary case also missed the transceiver command block. Acquisition budgets and evidence retrieval need further qualification.
- Indexed keys, conditional multi-field layouts and alternative closed payloads with branch-specific replies need a proven variant model. Existing keyed and positional codecs reject unsupported structures. The source reference review traces the repeated declarations and query/reply variants outside this repository.
- Binary general response decoding, application receive behavior, version negotiation, network transport and transaction timing remain blocked or outside deterministic lowering. A successful response encoder and verified stream escaping are individually complete scopes.
- The outgoing binary request status choice remains explicit. The acceptance suites use zero for the applicable request profiles. Reviewed assurance is the default, with a separate opt-in for model-supported generation.

External evaluation material includes source and checkpoint digests, catalogue references, model traces, coverage joins, generated collections and independent acceptance reports. These inputs and outputs stay outside the framework tree.
