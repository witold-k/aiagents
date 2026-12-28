# Captured synthetic assertions

These are the complete assistant-content bytes from the same 200-byte-budget
synthetic lines region `[893,1041)` in [the source fixture](../atomic-synthetic.md).
The original response used the archived nested contract. The follow-up response
used the explicit-owner contract.

| Fixture | Original HTTP receipt relative to the repository | HTTP response SHA-256 |
| --- | --- | --- |
| [Archived response](synthetic-legacy-line-5.json) | `target/atomic-qualification/synthetic-live-lines/00005.response.json` | `36447f7a77e7aa7921bfdad0daf3074b9c533b58e8122e9972958f1308d6e61e` |
| [Explicit owner response](synthetic-explicit-owner-line-5.json) | `target/atomic-response-recovery/owner-synthetic-lines/00005.response.json` | `699960827e9a5bc864b4d45d01e084832c8c6770ac7f44bc973f2957cba26121` |

## Live omission review

The [portable archive](omission-review-receipts.tar.xz) contains the original
saved Revision F master, the exact extraction request and complete response
for region 34, and the exact independent review request and response.
The archive SHA-256 is
`dc061325b4766de2691adec7ba5309cb0b5856ed8f2eea784801bbeb61a3a373`.
The original input IR's SHA-256 is
`973c16391fb89b6082713522bb0abab0b3b185020b7bd1450a3c9711363c325c`.
See the [response recovery review](../../../../docs/reviews/source_first_response_recovery.md)
for the offline replay command.

## Live interpretation and binding

`two-stage-receipts.tar.xz` contains 53 original loopback requests and
responses, their receipt metadata, and the scoped review reports. The scope
ablation reuses the blind control and interpretation requests and includes
only the new review receipts. The archive SHA-256 is
`6e751fb2bf02718fe10c97d6fe1a68d602ff7b337bd5b7c0296748b629d96442`.
The pinned sources and replay commands are in the
[two-stage review](../../../../docs/reviews/source_first_two_stage_extraction.md#reproduction).

## Structural binding

`structural-binding-receipts.tar.xz` contains 42 paired requests across 21
windows and 11 single-choice follow-ups, with all original responses and
receipt metadata. Its SHA-256 is
`c583da0ebf9fb639717cdafebfa9c44cf8d5a285c7fb0a8b31ca1be5977e73e0`.
The original-source inputs and grading criteria are in the
[structural binding review](../../../../docs/reviews/research_guided_structural_binding.md).

`structural-owner-receipts.tar.xz` contains the eight additional requests,
responses and metadata for the owner-only ablation. Its SHA-256 is
`86ba47c94968375a58710a705e79e5fbe997871799b4ce95adcb21b40ad36d21`.
Four exact full-menu controls are reused from the structural binding archive.

`structural-binding-cargo.lock` pins the Rust dependency graph used for the
current and control publishers. The separate historical field producer uses
the lock inside `semantic-field-conditions.tar.xz`. The [standalone reproduction](../../../../docs/reviews/research_guided_structural_binding.md#standalone-field-reproduction)
rebuilds the archived producer and control from their Git revisions.
