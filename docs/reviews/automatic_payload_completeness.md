# Autonomous payload completeness qualification

The branch starts at remote `master` commit `06860e18`. Its Git tree is identical to `68cc58d`, the last commit of the merged structure-grounded work. The production path remains source document → validated Semantic IR → published JSON master → deterministic Rust → executable verification.

## What changed

| Confirmed cause | Recovery |
| --- | --- |
| A previously accepted payload contract could make a newly reviewed field invalid as an orphan. Exhaustiveness also depended on a broad extractor returning the same previously accepted fields. | Preserve individually admitted fields, reopen the earlier contract when new evidence contradicts its membership, and assemble a candidate from the admitted fields. Recompute cardinality and the union of evidence. A separate coverage review checks the source passages before the contract can be complete. |
| Focused key inference sometimes omitted the owned continuation or tried to reconstruct a key joined to a preceding positional field during document conversion. The emitter also required proof within a single quotation. | Retrieve the exact declaration cells and owned qualifiers while keeping binding evidence separate. Where a separate label resolves a packed token, require the original annotation and assignment witnesses through IR review and deterministic lowering. |
| Fixed-value and default recovery depended on reconstructing the payload. | Draft the constant from the owned literal and its explicit qualification. Review one property of an existing named or positional field while preserving its type, binding and other qualifications. An explicit closed named enumeration can reopen a narrower interpretation. |
| A positional count could be internally consistent with an incomplete payload. The earlier timing repair only ran while the omission default was missing. | Reconcile the printed field types against the explicitly identified count and type columns. Reaudit units independently when a counted group represents event times. An epoch reference without an explicit scale leaves the field unit unspecified. |
| Drafting open numeric families required a broad response or multiple already-admitted concrete keys. | Draft indexed families from an owned typed list and explicit unbounded-domain clauses. Exact witnessed indices can come from separate cells. Independent review checks the entire layout and domains, including their first indices and mandatory base fields. Case and numeric index spelling remain significant. |
| A focused conditional field could exhaust before its trigger was admitted. The default broad-pass limit left later supported fields untried. | Reconsider a focused task when a source-mentioned trigger becomes available. Validate the trigger and literal and preserve the dependency in the IR. The default scheduler can continue with up to eight focused sweeps following the broad passes. Global call and time limits still apply. An explicit `--message-passes` value remains a cap. |
| A weak selector assessment could suppress an exact normative selector. Converted subsection headings put example occurrences outside the earlier Markdown section span. | Reuse an exact reviewed catalogue row and shared selector rule after a weaker literal interpretation fails. Keep documented ambiguity and conflicting authority visible. Follow explicit numbered example subsections and exclude their illustrative occurrences from canonical competition. Preserve genuine variants and explicitly reserved rows. |
| Explicit response and configuration references could remain only in prose. | Link uniquely resolved operative endpoints using exact quoted identities and original clauses. Configuration references are recorded independently of wire readiness. |

Original reviews remain in the checkpoint when a repair supersedes them. The master carries the corrected facts and supporting spans, or the outstanding obligation or conflict if repair is rejected. Separate model audits count as model-supported assurance. Executable verification establishes wire behavior for the selected contract and source examples. The scheduler reports passes with semantic changes separately from passes that only ran additional strategies.

## Matched fresh extraction with controlled responses

The baseline executable was built from `06860e18`. Both sides used the same source per experiment and a deterministic loopback HTTP provider for matching requests. The B, P, G and c experiments embedded original declaration rows from the archived OpenAMIP document in isolated catalogue fixtures. A clean model-backed OpenAMIP run remains a separate qualification path.

| Fixture | Observed baseline → candidate | Provider calls |
| --- | --- | ---: |
| OpenAMIP B rows | 0 → 4 typed fields, 0 → 2 open indexed families, 0 → 1 complete payload | 12 → 9 |
| OpenAMIP P rows | Both recovered 4 typed fields, 2 open indexed families and 1 complete payload | 9 → 9 |
| OpenAMIP G rows | 1 → 2 typed fields, 0 → 1 complete payload. The candidate kept `time` and recovered optional `cacheStartBeam` with the single allowed value `1`. | 13 → 14 |
| OpenAMIP c rows | Both had five typed fields and one payload. The candidate removed angular metadata from all four epoch-based times and kept the rate's optional default of zero. | 18 → 19 |
| Timing tuple with a correct omission default | Both had 3 fields and one payload. The candidate removed angular units from both timing fields and preserved the reporting default of zero. | 15 → 16 |
| Named positional omission in an HTML continuation | Both had 2 fields and one payload. The second field changed from required to optional with effective default zero. | 14 → 15 |
| Optional constant in an HTML continuation | 0 → 1 field and 0 → 1 complete payload. The focused path used one independent review and no proposal call. | 11 → 12 |
| Mixed wire payload with a packed key | 2 → 3 typed fields, 0 → 1 complete payload, and 0 → 1 independently verified text codec. | 22 → 24 |
| Explicit closed enumeration | Two accepted values expanded to the three source-declared values after independent review. | 13 → 14 |

The focused conditional fixture recovers a trigger and its dependent field even after a malformed response. The five-field fixture completes over two targeted sweeps after the broad pass budget. An explicit pass limit leaves three admitted fields and an incomplete master in the same fixture. The packed mixed-field fixture generates a full text codec and independently verifies it against the original `M -1 4 gateTime=5` wire example. The malformed and rejected review fixtures preserve unresolved or conflicting obligations in the master.

The loopback endpoint supplies no token-usage metadata. Call counts include extraction, catalogue, formalization and source review. Publication and generation made zero provider calls. The mixed codec comparison took about 0.016 → 0.137 seconds locally, including executable verification on the candidate. Two additional source-written executable checks passed against that codec. They covered canonical output, optional omission, required positions, duplicate keys, case and termination. The timings are single local observations.

## Matched archival replay

The comparison uses identical saved sources, Semantic IRs and JSON masters. The separate schema-36 checkpoint fixture exercises checkpoint replay with the inference-stage flags enabled and the provider unreachable.

| Republished archive metric | OpenAMIP baseline → candidate | OpenBMIP baseline → candidate |
| --- | ---: | ---: |
| Projected identities and individual JSON files | 34 → 34 | 39 → 39 |
| Operative identities | 27 → 27 | 27 → 27 |
| Canonical wire identities | 20 → 20 | 27 → 27 |
| Typed discriminators | 20 → 20 | 35 → 35 |
| Typed parameter records | 24 → 24 | 7 → 7 |
| Complete directional payload contracts | 8 → 8 | 21 → 21 |
| Indexed families | 4 → 4 | 0 → 0 |
| Typed semantic records | 194 → 195 | 285 → 285 |
| Unresolved findings | 48 → 48 | 79 → 79 |
| Rust artifacts | 9 → 9 | 40 → 40 |
| Independently verified scopes | 8 → 8 | 40 → 40 |
| Independently verified identities | 8 → 8 | 16 → 16 |
| Failed verification scopes | 0 → 0 | 0 → 0 |
| Unavailable verification scopes | 1 → 1 | 0 → 0 |
| Verified request/response pairs | 0 → 0 | 3 → 3 |

The additional saved OpenAMIP record links P to the configuration in B. Both the republished-IR and saved-master paths retain byte-identical Rust artifacts and collection modules. The 107 archived executable checks in 19 suites include A, a, B, c, E, F, K and P, the binary request and response scopes, and both OpenBMIP transports. The combined publication and generation paths took about 2.91 → 3.07 seconds for OpenAMIP and 10.61 → 10.66 seconds for OpenBMIP in the release comparison.

The compatible checkpoint retained source, checkpoint, Semantic IR and JSON-master bytes. A repeated publication into the same directory retained its output bytes. Graph-only and `--no-codegen` checks passed. The copied schema-35 archive was rejected with its original source and checkpoint hashes intact.

## Reproduction

Run the checked-in entry-point tests and qualification commands from the repository root.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo test --locked --release --all-targets
TERM=dumb just build-release
```

Individual test filters include `a_recovered_packed_key`, `a_focused_condition`, `focused_recovery`, `an_owned_numeric_family`, `a_positional_omission_default`, `an_epoch_without` and `explicit_closed_domain`. The test source and controlled responses for these runs are in [the production entry-point tests](../../tests/workflows/chunked_transform_assertion_exchange_test.rs).

Use the historical source and snapshot paths in [the saved input report](message_publication_regression_recovery.md) to reproduce archive metrics. Build the baseline at `06860e18` with the same dependency lock through a separate checkout or Git archive.

```sh
aifix_message_context --batch-json "$source" "$snapshot" "$master"
aifix_message_context --generate-from-json "$master/manifest.json" --output "$output"
```

OpenBMIP republication uses `--request-status-policy 0 'The worked command uses zero for the reply-status bits.'`. To exercise the saved-master path, point generation at the original saved manifest. For current offline checks use the saved-master matrix and consumer commands in the [Rust qualification guide](rust_qualification.md). The original run used `amip` and `bmip-matched` as the Rust output directory names and recorded this historical oracle invocation.

```text
python3 "$archive/aiagents13-offline.tGHn4R5H/verify-current-artifacts.py" \
  "$results" "$archive/continuation-saved-qualification"
```

Copy a compatible checkpoint and its identical source into a dedicated scratch directory and keep the provider configuration in a separate `config` directory. The configuration loader reads sibling JSON files as configuration overlays.

```sh
AIFIX_IDENTITY_REPLAY=1 AIFIX_OFFLINE_REPLAY=1 \
AIFIX_LLM_TABLE_ROLES=1 AIFIX_LLM_STRUCTURE=1 AIFIX_SEMANTIC_VERIFY=1 \
AIFIX_ASSERTION_VERIFY=1 AIFIX_RELATION_EXTRACT=1 \
  aifix -c config/config.json -f . -t extract_message_tables -a source.md \
  --document-wide output
```

The existing dependency lock was reused. Its SHA-256 is `b5de23e813d0850b4003d21f9457e91b464aaa9912a97aeab747e4ff042be0f7`.
Formatting, strict Clippy and the release binary build passed. The debug
and release all-target suites passed 846 tests each.

The local qualification transcripts and machine-readable metrics are under
`target/payload-qualification/`, including `qualified-fixtures`,
`qualified-excerpts-plus-c`, `qualified-archives` and
`qualified-oracle.log`.

Key revisions are `af02322` for completeness and the independent units audit,
`7c81c83` for named qualifications, `3183658` and `c48d0eb` for indexed families,
`9141862` for positional omissions and conditional fields, `af52864` for
convergence and configuration relationships, `f095923` for focused continuation
and verified lowering of split keys, and `7f1dc03` for closed enumerations.
Run `git log --oneline 06860e18..HEAD` for the complete series.

## Production limits and merge assessment

The user-reported clean run at `68cc58d` had 40 projected identities, 29 operative identities, 19 canonical wire identities, 42 typed parameters, nine complete payloads and three verified identities. The exact matching checkpoint and a usable inference provider were unavailable in this workspace. The three historical production identities, the new clean-run count, live inference costs, and the production dispositions of A, E, K, G, B and P remain unmeasured by a new production run.

Known recovery work includes disambiguating negatively classified normative occurrences in damaged continuations, qualifying shared framing where its declaration is incomplete, and expressing larger numeric restrictions and runtime configuration constraints when they affect the wire. The case-sensitive selector fixture proves recovery from a weak negative interpretation. It does not establish that the current production authority or payload gaps for A, E and K have all been resolved.

The available evidence supports a review and a matched clean qualification run on this branch. Production merge should follow that run and confirmation that newly generated contracts match their authoritative source clauses.
