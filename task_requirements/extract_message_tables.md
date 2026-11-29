# Task Requirements for extract_message_tables

The task extracts source-supported technical assertions from a single UTF-8
Markdown or text file inside the project. It leaves the input intact and emits
an intermediate specification for later use.

- Mask opaque payloads and use overlapping 8,000-character windows with
  1,000-character overlap. Number the evidence segments in each request.
- Extract and check coverage with the same runtime exchange in
  `src/workflows/chunked_transform.rs`. The model supplies assertions and
  segment IDs. Optional metadata proposes declarations, exact applicability
  and reference targets, source mentions for unavailable declarations, or
  shared scope. Rust assigns filenames after
  original evidence and applicability review.
- Retain valid siblings when individual entries have malformed fields or
  invalid locators. Split truncated windows with exact source positions.
- Check coverage against a bounded inventory of primary assertions from the
  same numbered window. Exclude unnumbered preceding prose. A single
  segment can support multiple assertions.
- Preserve source occurrences and defer ownership. An exact citation
  establishes a location. Interpretation and scope still require review.
- Retain unresolved assertions in the checkpoint and diagnostic model.
  Review assertions with a resolved destination against a positioned
  occurrence. An entity review must support each proposed entity and quote
  its cited segment and mapped original source. Explicit equivalences between
  declaration occurrences receive separate source-backed review.
- Place JSON specifications in `<stem>_messages-json/` beside the source.
  Use the sibling `-unverified` directory when findings remain. Preserve
  existing output and checkpoints on incompatibility.

Schema 31 checkpoints retain the historical `_messages.v10.checkpoint.json`
discovery suffix. They require matching source and workflow fingerprints.
Run fresh extraction in a separate workspace for incompatible checkpoints.
