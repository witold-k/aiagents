# Document-wide resolution and G9 merge review

Branch `feature/document-wide-resolution` is based on master
`3fd7520187086080b844b3b3a980c0b06e3586fe`. Review the branch with
`git diff master...feature/document-wide-resolution`.

## Behavior

- The registry indexes case-sensitive names and aliases across the complete
  document. It keeps original declaration IDs, reviewed equivalence groups
  and separate candidates for homonyms. An unbound entity proposal with a
  unique positioned name or an explicit owner mention can be reconsidered
  after both extraction passes and classification. The review receives an
  original excerpt and a bounded set of declarations for one eligible
  identity per mention. Competing identities stay unresolved. References without accessible
  declaration locators retain their candidate IDs pending relationship review.
- Logical table evidence uses the original Simplelexer grid. An unambiguous
  explicit HTML rowspan can group physical rows. Each physical cell retains
  its own source quote, byte range, column and span. The report keeps sparse
  or conflicting rows separate and marks unresolved structure. This removes
  the legacy header-name and empty-key continuation heuristic.
- Checkpoint schema 31 stores applicability requests and results. Fresh
  extraction is required for earlier checkpoints. The entity-registry,
  logical-row and protocol diagnostics are schema 2. The publication manifest
  retains schema 2.

## Deterministic verification

The two revisions replayed all 30 historical Devstral table-role responses
with matching sampled original tables. Source and completed checkpoint
SHA-256 values stayed fixed. Both projected identical original evidence for
31 enum declarations, 57 parameter definitions, and 57 literal properties.
The ten literal tables had 88 body rows and 261 original header and body
cells. Comparison covered full projected records and cell quotes.

A separate structure audit verified every grouped physical row and cell
quotation against the raw source bytes. It also checked grid positions and
span extents.

| Source | Original tables | Physical rows | Exact cell quotations | Explicit groups | Unresolved rows |
| --- | ---: | ---: | ---: | ---: | ---: |
| OpenAMIP | 18 | 318 | 891 | 13 | 93 |
| OpenBMIP | 66 | 616 | 2,182 | 20 | 6 |

Recorded workflow tests resolve a forward Unicode alias and a later rule for
an earlier classified table row. They retain competing homonyms and an
unmatched case variant. Competing declaration IDs remain visible in the checkpoint. The G9
tests preserve independent value columns, multiline cell text and a
qualifier split across fragments. Blank-cell continuations and staggered
span groups stay unresolved. Incompatible checkpoints fail with exit status 1 and retain their original bytes.

## Live checks

The configured Devstral weights were incomplete in this workspace. The fresh
pairs used the prior cycle's complete Qwen3-4B-Instruct-2507-Q4_K_M weights
with SHA-256 `3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597`.
Both revisions used the native wrapper, the same 28,000-token context,
sampling configuration and isolated analysis-only runs. Optional diagnostics
were disabled for the fresh pairs. The archived role replay also used copies
of the completed live OpenAMIP checkpoints.

The initial schema 30 OpenAMIP branch review supported 79 records compared with 92 on master.
It supported the `E` power claim against the original `E` row and withheld
the version 1.8 revision-history assertion about `w` that master marked
current. Both revisions preserved “if supported” for `bucInputPower`.
Neither associated reserved `D` with `E`. The branch staged status code 17
but invalid applicability metadata held it unresolved. The 100 ms loss-of-lock
rule was staged under a supporting-component proposal and withheld. Master
supported both claims. Initial OpenBMIP support fell from 131 to 51.
Unresolved applicability primarily came from invalid or unbound declaration
metadata. The two-second timeout was staged on both revisions and remained
unresolved on both.

An initial focused semantic check also exposed Qwen choosing one of two
unqualified homonyms. Schema 31 restores the master extraction exchange
byte for byte, discovers exact mentions after registry construction, and
withholds mentions that retain distinct possible identities. The supported
source rule in the focused check retains the alarm exception.

### Final schema 31 comparison

| Corpus | Staged occurrences | Supported records | Registered declaration IDs | Unresolved applicability proposals |
| --- | ---: | ---: | ---: | ---: |
| OpenAMIP, master and branch | 451 | 92 | 90 | 299 |
| OpenBMIP, master and branch | 769 | 131 | 155 | 533 |

The staged proposals, reviewed groups, original proof ranges and verdicts
matched on both final pairs. All 223 supported quotations were exact
substrings of their positioned original excerpts. Both revisions staged
the OpenBMIP inter-character timeout and withheld it because applicability
metadata was invalid. Both preserved the sampled `bucInputPower`
condition and neither associated reserved `D` with `E`. The prior
revision-history false positive about `w` remains.

The final corpora supplied no eligible document-wide review requests.
The focused live semantic check used recorded staging and Qwen review.
It resolved the northern dye-bath alias with the alarm exception and
retained both declaration IDs for the unqualified `Silk` rule. Those
results demonstrate the review path on independent source data.

Both final `just rcleantest` and `just rreplay` pairs succeeded. Replay
preserved the source and checkpoint SHA-256 values. The native inference
processes terminated. Raw outputs and isolated snapshots are under
`target/document-wide-regression/`.

### Build and merge readiness

The 525 tests, `just build-release`, debug and release Clippy for all
targets, changed-file Rustfmt, and `git diff --check` passed. Full
Rustfmt reported the same pre-existing differences on both revisions in
`src/bin/aifix.rs` and `src/cli/commandline.rs`. The `just rbuild`
recipe was checked with `--dry-run`. The local validation used its build
and lint commands without its pull, rebase, or installation steps.

**READY** for manual merge review. Use fresh schema 31 checkpoints and update
consumers of the versioned diagnostic reports.

## Remaining work

Implicit or unstaged owner mentions, distant relationship and equivalence
review, damaged or split table regions, and semantic verification with
disconnected quotations remain open. Logical groups supply structural
evidence and do not enter assertion ownership or literal projections.

Suggested merge message

```text
Resolve entity applicability across windows and preserve logical table evidence
```
