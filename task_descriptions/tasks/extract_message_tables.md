# Extract Message Tables — Formal Specification

Recover source-supported technical assertions from a document with unknown
structure. Include entity declarations, enumerated values and their meanings,
properties and constraints, conditions and exceptions, relationships and
references, behavior, and explicitly documented infrastructure contracts.
Capture relevant assertions in tables and prose. Extract each distinct
documented value and its meaning when a table defines an enumeration.
Preserve exact spellings of identifiers and values, including case. Preserve conditions, units, bounds, negation, modality, and
uncertainty. Keep conflicting claims with their evidence. Exclude incidental
metadata and opaque attachments. Treat examples as examples when they clarify
the specification. Do not invent missing semantics or generate implementation
code.

The workflow resolves ownership across windows, verifies assertions against
source evidence, and assembles specification artifacts. The extraction stage
works with individual assertions and their evidence.
