# Semantic relationship resolution merge review

The feature branch starts at master
`a28fae211f9f56fc10004ad42ea799ff19beaedc`. Both versions use the same
primary numbered extraction and coverage prompts.

## Why archived applicability requests were empty

The archived schema 31 runs retained 299 OpenAMIP and 533 OpenBMIP
unresolved applicability occurrences. Rust checked existing metadata
before retrieving candidate names. A failed owner or declaration lookup
returned an invalid association and never entered retrieval. Shared scope
proposals had their own publication path.

| Archived unresolved occurrence | OpenAMIP | OpenBMIP |
| --- | ---: | ---: |
| Invalid or unregistered declaration association | 284 | 470 |
| No supported scope proposal | 15 | 56 |
| Unbound explicit entity scope | 0 | 1 |
| Competing applicability proposals | 0 | 6 |
| Any invalid entity metadata flag | 222 | 336 |
| Any invalid reference metadata flag | 134 | 303 |
| No surviving owner or declaration locator | 206 | 388 |
| Positioned owner names include one absent from the whole registry | 47 | 64 |
| Staged declaration's name absent from the whole registry | 30 | 53 |

The first four rows partition the failure reasons. The remaining rows are
overlapping properties of those occurrences. Archived malformed fields were
reduced to flags. The snapshots cannot distinguish every malformed identifier
from an ambiguous locator after its original proposal was dropped.

- **Missing owner proposal.** An entity-scoped citation can supply a single
  positioned owner name. Inferred names must agree with the staged claim.
  Repair of invalid metadata requires a complete original table cell or
  verbatim original prose when no explicit owner mention survives.
- **Invalid metadata or unbound declaration locators.** The recovery path
  handles a subset with no positioned owner or declaration proposal. It
  retains the original metadata and still requires independent assertion
  review. Explicit conflicting or unregistered declaration proposals
  continue to withhold applicability.
- **Competing entities.** The archived registries had two and fourteen
  case-sensitive spellings associated with multiple declaration IDs,
  respectively. A shared spelling can also reflect separately reviewed
  equivalents. Where it leads to distinct entities, an inline qualifier
  must match a distinguishing original heading and be included in the proof.
  The competing declaration IDs remain available.
- **Missing declaration occurrences and distant references.** The archived
  reference diagnostics show eight OpenAMIP and twelve OpenBMIP hypotheses.
  Several mentions had no grounded occurrence or no registry target. A
  grounded ordinary reference can now retain an unbound target segment and
  retrieve a distant declaration by exact name or alias. Optional distinct
  mention and target names are supported by the staged exchange.
- **Ownerless or semantically uncertain evidence.** Revision entries,
  examples and general operating rules can be meaningful without one
  declared entity owner. The two-second timeout proposal in OpenBMIP was
  document-scoped with invalid metadata. Assigning it to a nearby defined
  item would invent ownership. A current, complete, independently backed
  document-level decision remains outstanding.

## Review and evidence

Rust rebuilds the registry from original declaration occurrences and
classified table declarations. It retrieves names independently of semantic
selection. The bounded review validates explicit equivalence before
reviewing applicability. The ordinary relationship stage reconciles repeated
references at one original mention and supplies source and target candidates,
staged predicates and disconnected evidence. It can retrieve a source
candidate from a declaration within the cited occurrence when an owner
association fails. The review must cite that source mention. A unique
co-mention can supply diagnostic candidates. Eligibility requires a source
declaration anchored at the occurrence or a staged or independently
reviewed owner.

The model can support a directional predicate, withhold it or flag conflicting
interpretations. Review output is diagnostic. Rust validates endpoint IDs,
eligibility, exact quotations and original UTF-8 byte ranges and preserves
evidence roles. Original declarations and operative fragments remain separate.
Review requires the entire original operative table row to preserve context
from other cells. Explicit logical rowspan groups can supply additional
exact cells for conditions, exceptions and qualifications. Equivalence
review governs identity merging. Assertion review governs publication.

Schema 33 stores the mandatory worklist and its responses. Replay reconstructs
eligibility and original evidence and detects a tampered relationship proof.
Schema 32 and earlier checkpoints need a separate fresh run. The entity-registry
diagnostic export uses schema 3. Publication, logical-row and protocol
compatibility formats keep their previous versions.

## Pilot correction

The OpenAMIP pilot reproduced all 451 staged assertions. Of 18 applicability
model calls, 14 returned accepted decisions. Six of those accepted an
incorrect neighboring Markdown row, such as a staged `antPN` definition
citing the row for `antSN`. The later assertion reviewer also accepted the
six mismatches. Other accepted proposals incorrectly treated an incidental
mention or example as the owner. The final candidate requires agreement
between the inferred exact mention and the staged statement, and strengthens
the original-source eligibility check for invalid metadata. Pilot workspaces
and reports are isolated from the final comparison.

The schema 32 OpenBMIP pilot produced six supported relationship responses
from seven eligible requests. Three accepted a co-mention as a source
endpoint without an independently grounded owner. In two of those, the
table's power-code labels `IF` and `NF` matched unrelated glossary entries
for intermediate frequency and noise figure. The other cast the IFL
calibration's progress percentage as a relationship to the glossary
acronym. The pilot also supported a `bucInputPower` unit relationship with
a clipped operative citation that omitted “if supported.” The independently
grounded conditional link from the file transfer to BUC reset kept the
operative requirement. The schema 33 correction retains co-mentions as
diagnostic candidates, requires stronger source grounding for review,
and withholds table relationships whose operative proof lacks the complete
original row.

## Recorded and structural checks

Both revisions replayed the same 30 archived table-role responses. The
projections matched record for record, with 31 enum declarations, 57
parameter definitions and 57 literal properties. The ten classified tables
retain 88 body rows and 261 original header and body cells. Each cell's byte
range matches its exact quotation. Logical row outputs matched byte for byte.
Both source and compatible checkpoints retained their original hashes.

The independent fixtures cover explicit and unqualified homonyms, forward
and backward references, case-sensitive aliases, conditional dependencies,
hierarchy, declarations in tables, a disconnected rowspan qualifier,
competing hypotheses, independently reviewed distant equivalence, and
malformed and fabricated evidence. The end-to-end recorded test verifies a
differently spelled target and detects a tampered relationship quotation on
replay.

The configured Devstral model was present only in incomplete parts. The
native runs used Qwen3-4B-Instruct-2507-Q4_K_M
(`3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597`),
matching the archived baseline's model, 28,000-token context, seed and
settings. Optional diagnostic inference was disabled for the clean and
replay pairs. The recorded table-role fixture ran against a separate local
endpoint with no inference.

## Native OpenAMIP comparison

The clean run retained 452 staged occurrences, 93 supported assertions and
296 unresolved applicability occurrences. Archived master had 451, 92 and
299, respectively. All archived supported records retain their target, role
and original proof range. The status-code 18 review trimmed the trailing
table delimiter while retaining the full key-value qualifier. The one
additional staged occurrence repeats the polarization-configuration
exchange and retains unresolved reference locator metadata.

Three applicability reviews cost 1,344 newly evaluated prompt tokens and
216 generated tokens. Two selected the correct separate D and E rows, whose
original declaration IDs are 69859 and 69913. The existing assertion review
supported the E power claim against its original row and withheld the D
assertion under D. The remaining applicability response was withheld. None
of the pilot's shifted dense-table associations reached applicability
review. The `bucInputPower` proof still quotes “if supported.” The archived
`w` revision-history false positive remains classified as a current rule.
The existing reviewer already receives the heading and instructions to
withhold historical changes. An exact quotation alone cannot correct
that semantic judgment.

The 37 retained reference hypotheses include 22 grounded ordinary mentions.
After deduplication there were 18 ordinary requests, all without a registered
target, and no relationship calls. For example, the source explicitly names
the request and response for `getExtAntStatus`, but the staged registry has
no declaration or alias for that request. Its original mention remains in
the report. The complete clean run added five
inference calls, 2,611 newly evaluated prompt tokens and 313 generated tokens
against archived master. These totals include the existing fact audit.
Schema 33 clean extraction reproduced these results. Read-only replay
preserved the source and checkpoint hashes and reproduced the registry
and logical-row export.

## Native OpenBMIP comparison

The clean run retained 784 staged occurrences, 131 supported assertions and
539 unresolved applicability occurrences. Archived master had 769, 131 and
533, respectively. Retaining a grounded reference with an unbound target
changes which overlapping proposals deduplicate during staging. The same
source, configured model and primary extraction and coverage prompts were
used. The live comparison is between observed runs with matched settings.

Of the four eligible applicability occurrences, two equivalent proposals
selected the same PA declaration. Context reuse kept the model call count
at three. The independent assertion reviewer supported the rule that PA
stays disabled until all inputs re-enable it. The two-second inter-character
timeout remained staged as document-scoped with invalid applicability
metadata. The section reviewer newly withheld the original `0x04` invalid-FCS
definition as an undetermined fragment. Two already supported properties,
`txState` and `bucLatchedFault`, changed role from current rule to definition
with the same statement, target and proof. This accounts for the matching
supported total alongside an added and a lost record.

The run retained 124 reference hypotheses. The 112 deduplicated ordinary
requests included 16 target declaration candidate slots. Four went to
review and all four returned supported evidence. Of the 108 ineligible
requests, 102 lacked a registered target, three had unqualified target
alternatives, and three had only an unanchored source co-mention. Both
power-code glossary associations and the IFL progress-percentage
association stayed ineligible.

The relationship from BUC reset to successful file transfer kept the exact
conditional rule at bytes 864702–864800 and the distant transfer declaration
at bytes 835797–835886. The other three supported reports link
`bucFwdPower` and `bucInputPower` to dBm, and `lnbLOSetting` to MHz. Their
proofs include the complete original rows and separate glossary
declarations. The `bucInputPower` proof includes “if supported.” The model's
short predicate still omits those words. Consumers need the original
evidence to interpret the declaration's applicability.

The applicability calls evaluated 627 new prompt tokens and generated 136
tokens. The four relationship calls evaluated 1,724 new prompt tokens and
generated 508 tokens. The complete clean run added eight inference calls,
2,883 newly evaluated prompt tokens and 678 generated tokens against
archived master. Read-only replay preserved the source and checkpoint
hashes and reproduced the registry and logical-row export.

## Validation and merge recommendation

- All 533 tests passed, including the seven focused relationship tests and
  the recorded end-to-end checkpoint and replay fixture. A schema 32
  checkpoint copy returned exit status 1 under schema 33 with its source and
  checkpoint bytes intact.
- Debug and release Clippy for all targets, `just build-release`, changed-file
  Rustfmt and `git diff --check master` passed. Full Rustfmt reports the same
  inherited differences in `src/bin/aifix.rs` and `src/cli/commandline.rs`
  on both revisions. `just rbuild` was dry-run because it pulls and rebases
  from a missing `github` remote and installs into the user's bin directory.
- Both native `just rcleantest` and `just rreplay` pairs completed with
  managed server cleanup. The logical-row audit independently checked 891
  OpenAMIP and 2,182 OpenBMIP original cell quotations and their grid
  coordinates. Clean and replay registry and logical-row exports matched
  byte for byte.
- Isolated native reports and hashes are under
  `target/semantic-cycle/verified/`. The equivalent recorded table-role
  responses ran against a separate fixture endpoint.

**CONDITIONAL** for manual merge. Review the OpenBMIP invalid-FCS verdict
difference before relying on the new draft publication results. Keep
relationship consumers on the role-labeled original evidence until
qualifier completeness can be verified against the model's predicates.

The next milestone is multi-span assertion verification for complete
conditions, exceptions and current source authority. It should cover
document-level claims such as the inter-character timeout and distinguish
current operative rules from revision history while retaining original
scope and quotations.

Suggested merge commit message

```text
Resolve staged entity relationships with original source evidence
```
