# Paired Revision F production codec recovery

## Frozen inputs

The two clean histories are preserved in `/data/codex-workspace/production-codec-recovery.U5TqtcR4/` outside the repository build tree. D9's 193 files were verified against the existing inventory in both the original snapshot and the new copy. D8's 194-file inventory matched the live directory after copying. Both copies contain regular files independent of the live directory. The inventory and source files stay local.

| SHA-256 | D9, December 28 | D8, December 29 |
|---|---|---|
| Inventory | `0636a1825f3b10431602c423689ef054628e5a5deff68a5dad12270ef745e818` | `01d66a87942d2a498c1ab5463ea17a489fd447050e21c1939601553ec8635af7` |
| Markdown | `03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81` | `03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81` |
| Extraction checkpoint, schema 36 | `438c3213d1e60e1c488d7dd5607c93cdaac480b631399524f8e2573f208a96f8` | `db6f489324fe6833f99366c95333dfc21ec4f14e57db71716364cb1966029ff1` |
| Audit Semantic IR | `bba87fdf97f8f087cb26de46ffa8c06a863aebe9a38d9f491de6da2a3d869e1d` | `56172387049cd7fe7c0775d71fbd2b26d96b4ed583cb3e480255b6596e992c2c` |
| Saved master manifest | `b6b21618a5ce5998b946f32f72f8ff333ac524bfbf74bdfb202e91be8e0a6e3f` | `bfe49f7642ec0c5b103ed1b8ad09b0c9792b3446efd52abbb143f516860463d9` |
| Original generation manifest | `408ae8dd2b56b1298d711b014c73483643d826ad6ef950a566d010a0e6f518c2` | `fcb51db3c74d7235d603666b66ac978cba1207152ed35e9f1a5886b8728eed9b` |

The requested baseline is `25d958d`. Baseline runtime and reader SHA-256 values begin `ac888f039270` and `91ca20345578`. The repaired runtime and reader begin `45e1886a6d04` and `0797b59e5986`. The production changes are in `0d88858` and `9fcfec6`. The rest of the checkpoint through `a649dda` adds tests, qualification tooling and documentation. The resumed edits extend qualification without changing the extraction or code generation path. The frozen inventories were rechecked after the crash. **CLEAN REQUIRED: NO.**

## Matched outcomes

| History and mode | Baseline verified codecs | Candidate verified codecs | Records / parameters / complete directional contracts | Indexed families |
|---|---|---|---|---:|
| D9 original clean and all three offline boundaries | A E F G K P S a c | A E F G K P S a c | 247 / 52 / 11 in the original and saved master. Both saved-IR and checkpoint republications add one structural unit witness. | 2 |
| D8 original clean and all three offline boundaries | A E F K M S a c | A E F K M S a c | 250 / 55 / 9 on both runtimes | 0 |
| D9 matched scripted continuation | A E F G K M P S a c r | A B E F G K M P S a c r | 256 / 54 / 13 → 251 / 50 / 14 | 2 → 4 |
| D8 matched scripted continuation | A E F K M S a c r | A B E F G K M P S a c r | 257 / 57 / 10 → 262 / 58 / 13 | 0 → 4 |

Each listed codec is one verified full text-frame scope. There were zero failed scopes in every measured arm. The offline checks compared saved master → package, saved IR → master → package, and checkpoint → IR → master → package independently. Across four history/runtime pairs, offline repeat preserved exact output and made zero provider requests. Both runtimes produced the same D9 metadata delta. The saved IR and checkpoint publication add `message_semantic:entity:77189:source_named_unit:muteTime`; the package changes are limited to `README.md` and `generation.json`. The offline runner compares exact source bytes, shared wire records, stable owner IDs, verified contract fingerprints and crate code. A D8 manifest with M's verified scope reassigned to G at the same total count failed all three comparisons.

The scripted arms used separate copies of the original source and schema-36 checkpoint. The Devstral string on their manifests is the cache label. Their provider was a local Rust fixture with explicit affirmative, malformed and negative replies. D9 used 133 → 145 scripted replies and 608,688 → 663,117 compact request bytes. D8 used 128 → 145 replies and 588,644 → 662,604 bytes. D9 formalization used 63 → 75 calls (40 → 52 review, 23 interpretation) in 18,177 → 17,596 ms. D8 used 59 → 76 calls (38 → 55 review, 21 interpretation) in 18,057 → 18,498 ms. Both candidates recorded five cache hits and reached the eight-pass limit. Live calls were zero and scripted token usage was unavailable.

The wrong-owner and denial fixture kept the original nine D9 and eight D8 verified codecs, with 142 and 135 replies respectively. Serving affirmative replies from those completed checkpoints retained the same codec sets and matched 77 D9 and 69 D8 exhausted decisions, including the scoped M unit verdict in both histories and D8's G and P verdicts. Each separate disconnect at request 20 delivered 19 replies, exited 1 during table-role inference, then resumed with 126 replies, exited 0 and produced the exact uninterrupted IR and master. Shared receive policies were complete. The original D9 verified modules and persistent scope tests were byte-identical through scripted continuation. D8 retained each contract fingerprint and persistent scope test. M's module adds two documentation attributes giving the recovered unit on its transmit and receive accessors, with byte-identical executable code.

## First failing stages and source checks

| Owner | Frozen failure and interpretation | Matched result |
|---|---|---|
| G, `entity:70784` | D8 already admitted the declaration and discriminator. `named_parameter_refinement:entity:70784:cacheStartBeam` exhausted with a source constant candidate and a rejected broad review. Source `[71995,72341)` specifies the sole supplied value `1` and an action when the key is included. It gives no numeric omission default. | The scoped audit adds `message_semantic:entity:70784:cacheStartBeam` as optional with the single allowed supplied value. The negative verdict retains the blocker. D9's existing scope is preserved. |
| P, `entity:80403` | D8 has a typed selector proposal but exhausted `authority_refinement` without an operative definition. The owner cell at `[80403,80404)` covers a continued outgoing definition. `[80383,81014)` states two primary positions and an open extent. The two `invalid_indexed_member_json_after_retry` outcomes in D8 belong to B's `rx` and `tx`. | The continued-declaration audit admits the operative fact before indexed layout. The scripted layout restores P's `rx` and `tx` families and its configuration relationship to B. The relationship is `message_semantic:entity:80403:relationship:uses_configuration_of:entity:67679`. The existing D9 P API and tests are byte-identical. |
| M, `entity:77189` | `[77181,77861)` gives required transmit state, numeric values 0 and 1, optional time and GPS seconds. D9's early state fact is optional and its values are text. The broad presence audit is exhausted. D8 already has a verified wire scope and numeric state. Its unit proposal failed admission at `message_semantic:entity:77189:rule:muteTime`, which still compared an operand without the reviewed scale. | The older focused presence/numeric path recovers the D9 wire layout under scripted replies in both runtimes. The candidate binds the unit to `message_semantic:entity:77189:muteTime` and to its D8 `LessThan` comparison. The rule retains the omission branch. The rejected repair keeps the original value empty. The receiver's shared short-frame tolerance is independent of the sender minimum. |
| B, `entity:67679` | Both originals retain two required MHz positions and six concrete optional examples. The broad draft is rejected in both histories. D8's source-domain receipt for each family stopped on malformed member citations. The binding is anchored in `[67659,68727)`, with a starting index of 2 and no maximum. | The focused binding and citation checks replace the six examples with `indexed_layout:key:rx` and `indexed_layout:key:tx`, keep the two primary operands and independently assemble the open contract. Candidate B advances in both histories. D9's original two families are owned by P. |
| r, `entity:114705` and D9 `entity:114913` | The operative identifier is at `[114705,114706)`. D9's second projection comes from the example `[114894,114921)`. In both histories the first failure is authority, with a `reserved` interpretation attached to the count/type span `[114755,114774)`. The continuation `[114777,114934)` qualifies the same owner. | The pre-existing scoped contradiction path restores one operative declaration on both scripted runtimes. The D9 example remains represented outside the verified scope. The three independent lowercase-r tests cover exact case, malformed fields, the required sender prefix, short receive and supplied zero. |

The shared syntax attempt fingerprint `d6da6d5535309f32` identifies the same offered source and strategy. Its reported binding `db5b340ffb9e2d48` does not identify the complete interpreted grammar. The persisted wire records differ at `comment`. The formal production at `[66240,66522)` requires one or more printable characters and the prose at `[64400,64851)` describes a string after `#`. D8 uses `nonempty_printable_ascii` and D9 uses `printable_ascii`; the difference is observable on a bare `#`. Neutral tests exercise empty, nonempty and invalid comment bodies and the resulting syntax fingerprints. The offline and scripted candidate runs retain each original shared policy. There is no evidence that one run obtained the other's result from a cache.

Original stage inventories separate payload from operative authority. The D9 payload cohort has 16 owners (`g i w y B C H I L M N R T V W Y`). Its authority cohort has five projections (`q r r s v`) including the illustrative r above. The D8 payload cohort has 15 (`g i w y B C G H L N R T V W Y`). Its authority cohort has six (`q r s v P X`). D8's separate source-cardinality conflict is `I` (`entity:74373`, evidence `[67438,67457)` and `[74423,74433)`), whose source minimum of two disagrees with an all-optional admitted layout. That discrepancy remains visible. Only the source and stage repairs listed above were in scope for intervention.

## Pinned source-property comparison

The 20 frozen cases have SHA-256 `3c980ac961858a0f0c742607fd9ae756941d2637d2e73457566170ad26bc7021`. The two histories use identical Markdown bytes. The runner sends the same original excerpts, schema and answer forms to each model and grades discovery against exact witnesses kept outside the prompts. Workflow admission requires a separate ordinary run.

| History and extraction model | Correct answers | Grounded positive | Correct abstention | Unsupported positive | Invalid / truncated | Mechanical correct |
|---|---:|---:|---:|---:|---:|---:|
| D9 Qwen3-4B | 11/20 | 6/20 | 1 | 11 | 1 / 0 | 7/20 |
| D8 Qwen3-4B | 11/20 | 6/20 | 1 | 11 | 1 / 0 | 7/20 |
| D9 and D8 Devstral 24B | Unmeasured | Unmeasured | Unmeasured | Unmeasured | Unmeasured | 7/20 each |

Qwen used `Qwen3-4B-Instruct-2507-Q4_K_M.gguf` (SHA-256 `3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597`) through local llama.cpp CPU inference, one slot at context 8192, seed 1, temperature 0, output cap 256 and `cache_prompt=false`. The exact server build and template fingerprint were unrecorded. Each arm used 6,938 prompt and 734 completion tokens, 38,843 serialized request bytes, and 89.925 or 89.626 seconds. The invalid response was G omission in each arm. Exact receipt replay reproduced every request and grade with zero new calls. The six grounded positives match in intersection and union across Qwen histories. Four exceed the literal control (`p-index-extensibility`, `m-state-values`, `b-index-base`, `w-presence-condition`). Model-to-model disagreements, independent review acceptance, ordinary JSON changes and recovery attributable to Devstral remain unmeasured. The five-property decoder gate remains unmet. The original Devstral executable, pinned weights and usable local endpoint could not be established in the resumed workspace.

## Reproduce the comparisons

Use the frozen inputs above. Results and requests are local under `qualification/`, with checks after the crash in `qualification/resume.DihKSRrS/`. The private fixture source is `qualification/controlled-provider/src/main.rs`; it contains source-specific expected responses and stays outside the production code. Run its `paired` and `paired-denied` modes on separate checkpoint copies. A third argument `20` closes the connection at that turn. Copy the original source and all three checkpoint files before each arm, retain the native and field replay archives separately, and keep the original model and cache settings for any live continuation.

```bash
archive=$(realpath ../production-codec-recovery.U5TqtcR4)
work=$(mktemp -d "$archive/qualification/recheck.XXXXXXXX")
bin="$PWD/target/release"
source=OpenAMIP-Standard-Version-1-17-Revision-F.md
cases="$PWD/tests/qualification/fixtures/paired-production-properties.json"
cargo build --locked --offline --release --bins
for history in D8 D9; do
  for arm in base candidate; do
    "$bin/aifix_qualify" production-history "$archive/$history" "$work/$arm-$history" \
      --bin-dir "$archive/qualification/$arm-bin"
  done
  "$bin/aifix_qualify" paired-properties "$archive/$history/$source" "$cases" "$work/qwen-$history" \
    --replay "$archive/qualification/qwen-$history" Qwen3-4B-Instruct-2507-Q4_K_M.gguf 1 256
done
```

With the authorized local Devstral server restored, verify its binary, model hash and template and capture its non-secret settings. Start isolated local server instances for each history with the same context and sampling limits where supported, then replace the `--replay` pair in the property comparison with `--port "$DEVSTRAL_PORT"` and the Devstral model label. For the production arm, run the ordinary `aifix -t extract_message_tables -a "$source"` from fresh isolated copies using the original profile against the two pinned runtimes. Keep reply data and candidate artifacts separate by history and arm. **CLEAN REQUIRED: NO.**

## Regression qualification

| Check | Baseline | Candidate |
|---|---:|---:|
| Debug, release and forced-color LCOV test profiles | 1,068 each | 1,073 each |
| Line coverage | 55,363 / 78,002 (70.98%) | 55,542 / 78,483 (70.77%) |
| Saved-master cases | 38 accepted, 2 expected rejections | 38 accepted, 2 expected rejections |
| Compatible saved checkpoints | 19 | 19 |
| Archived field/native requests replayed | 682 / 693 | 682 / 693, zero live calls |
| Archived field/native scopes and identities per history | 13 / 12 | 13 / 12 |
| Raw IR verified scopes | 9 OpenAMIP, 40 OpenBMIP with policy, 18 without | 9 / 40 / 18 |
| Independent historical Cargo consumers | 107 | 107 |

The archived field and native masters and generated crates match their respective prior qualified releases byte for byte with their pinned replay settings. Each has four positional receipts, four indexed families, 12 full text-frame codecs and the additional `a` wire scope. Field retains 263 records, 46 parameters and 12 directional contracts; native retains 256, 50 and 13. The field receipt oracle passed all seven altered-copy controls plus the missing-component rejection on the public readers. The initial post-crash field artifact used a different cache namespace and produced different receipt fingerprints despite exact request replay. Replaying under `Qwen3-4B-Instruct-2507-Q4_K_M-aiagents14` restored the original fingerprints and exact collection bytes. The field and native packages passed 11 independent source checks each. The older M unit witness still fails on its original seven-scope package. The independently corrected seven-owner control passes seven cases. The raw OpenBMIP publication with archived policy also retains three verified request/response pairs.

Both neutral epoch tests failed against the unfixed implementation and pass with the recovery code. Their independent Rust checks exercise omitted time, explicit zero, malformed time, missing required transmit state and short reception. Offline repeats retain the published records and checkpoint bytes. The complete scripted D8 and D9 generated packages pass formatting, all-targets checking, strict Clippy and 34 persistent tests per Cargo profile. For each, the independent path-dependency controls pass 11 source cases and three lowercase-r cases. The relocated master and case-sensitive selected generation pass for each history, including the selected package's Cargo checks. The archived generated mode runner passed 22 checks per history with zero provider requests, including graph-only, no-codegen JSON publication, inherited inference flags during offline replay, repeat, selection and schema incompatibility. Separate analysis-only runs used the scripted endpoint and completed at validated IR with a saved checkpoint and no JSON master or generated crate.

Rustfmt, strict all-target/all-feature Clippy, locked offline release build and the Rust-only guard passed. The two source-context checks passed in both plain and forced-color profiles, with eight identical small/large requests and the repository inventory excluded. A first post-crash test invocation used a temporary directory path containing `..`, which led to three path-sensitive fixture failures. The canonical temporary directory resolved those failures in all three final test profiles. The Justfile provides neither `rbuild` nor `build-release`; qualification used locked offline Cargo commands.

The resumed session took about 18 minutes, including about 11 minutes of development and qualification and seven minutes of consolidation. Pre-crash active time is unavailable. The 120-minute target was not reached. The baseline and seven existing branch checkpoints are locally available. The resumed edits are in the working tree pending commit authorization. Hosted CI verification on the candidate and the paired live Devstral continuation remain open. Hold merge until those gates are measured. [Measured results](paired_production_codec_recovery_results.json)
