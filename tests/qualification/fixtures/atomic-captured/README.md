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

## Conditional field qualification

The [reproduction commands](../../../../docs/reviews/conditional_regression_qualification.md#reproduction) use these archives without a model process.

| Archive | Contents |
|---|---|
| `conditional-presence-receipts.tar.xz` | Original 15 claim reviews and nine full proposals. |
| `conditional-role-receipts.tar.xz` | Eight additional full proposals, 17 decision-only proposals and 20 highlighted clause roles. |
| `conditional-evidence-removal.tar.xz` | Three evidence selections for each of six claims. |
| `conditional-workflow-receipts.tar.xz` | The controlled 236-request native resume and the 26-request held-out register extraction, with origin ledgers. |
| `measure-declaration-receipts.tar.xz` | Original source bytes, exact replies, usage and replay summaries for all three selector controls (5, 7 and 7 requests). |

The [selector inputs](../measure-selector) also preserve the early zero-record IR and the genuine two-parameter saved IR on identical original text. The latter is from `snapshot_master_v2_9f94b0c8794ec7f9`, produced with controlled replies. The token and request totals from replay describe the archived answers. Exact offline replay performs zero new inference.

The `position-review-premises.tar.xz` archive contains six matched control requests and 24 owner-and-clause locator requests on the original field and register evidence. Each request is paired with the original response and timing receipt.

## Partial field claim and review binding

The [reader, recovery and semantic replay commands](../../../../docs/reviews/partial_field_regression_qualification.md#reproduction) use the ordinary field capture and the following portable archives. The [individual measurements](../../../../docs/reviews/partial_field_review_binding.md) identify frozen reference offsets, the original decisions and downstream provider costs.

| Archive | Contents |
|---|---|
| `position-review-occurrences.tar.xz` | 56 numbered-excerpt and competing-mention questions with exact answers and timings. |
| `parcel-column-review.tar.xz` | Complete 43- and 27-request register histories with a controlled catalogue answer and explicit request origins. |
| `parcel-field-dispositions.tar.xz` | Complete 49- and 47-request continuations after changing the open-field review or the coverage decision. |
| `field-minimal-role-pairs.tar.xz` | Twelve clause/proposition pairs covering the timestamp, lowercase r and the register. |
| `field-linked-role-pairs.tar.xz` | The eight requests changed by an actual registered table-row relationship. The other cases reuse exact original requests. |
| `field-sender-premise.tar.xz` | Fourteen original answers with an explicit sender passage, a competing declaration or a reversed/withdrawn premise. |

The full-register archives include reused responses and constructed intervention answers. Count only new responses from their origin ledgers when estimating model usage. The in-memory Garden recorder cases in the Rust suite use scripted replies.
