#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Interrupt the real missing-occurrence review and compare its resumed active publication."""
import argparse
import hashlib
from pathlib import Path
import shutil

from replay_completion_responses import replay
from source_driven_adverse import run as adverse
from source_driven_contracts import check, read


def active_files(document):
    master, = document.glob("*-json-ir/manifest.json")
    index = read(master)
    active = [master, *(master.parent / name for name in
               [index["source"], index["semantic_ir"], *index["messages"].values()])]
    report = read(document / "generated/manifest.json")
    crate = document / "generated" / report["cargo_crate"]["path"]
    assert (crate / "Cargo.toml").is_file()
    active.extend(path for path in crate.rglob("*") if path.is_file())
    return {path.relative_to(document): hashlib.sha256(path.read_bytes()).digest() for path in active}


def qualified_publication(document):
    report = read(document / "generated/manifest.json")
    # A resumed invocation has its own catalogue calls, usage and wall time.
    # All readiness, evidence, completion decisions and published paths must agree.
    catalogue = report["completion"]["catalogue_admission"]
    for metric in ("calls", "elapsed_ms", "evidence_review_calls", "usage"):
        del catalogue[metric]
    del report["completion"]["formalization"]["elapsed_ms"]
    return report


def planned_declaration(run, name):
    plan = read(run / "audit.json.source-plan.json")
    row, = [item for item in plan["source_occurrences"]
            if item["source"]["token"] == name and item["source"]["role"] == "declaration_candidate"]
    return row


def run(tool, diagnostic_receipts, output):
    reference = output / "uninterrupted"
    adverse(tool, reference, "caption-origin")
    source, = (reference / "inputs/document").glob("*.md")
    inputs = reference / "inputs"
    archive = reference / "adverse-receipts"
    metadata = read(inputs / "qualification.json")
    partial = output / "interrupted"
    assert replay(tool, source, archive, partial, 1, 26, metadata["cache_model"],
                  provider_name=metadata["provider"], interrupt_at_end=True, audit_cache_from=inputs)
    result = read(partial / "result.json")
    assert result["simulated_disconnects"] == [27]
    cursor = read(next((partial / "document").glob("*.v10.checkpoint.json")))["catalogue_discovery"]
    assert cursor["stop"] == "interrupted"
    assert cursor["pending_review"]["row_span"] == dict(start=114703, end=114777)
    row = planned_declaration(partial, "r")
    assert row["reason"] == "catalogue_row_review_interrupted" and row["outcome"] == "expected_but_missing"
    assert row["pending_row_review"] == cursor["pending_review"]["fingerprint"] and not row["focused_reviews"]
    assert read(partial / "document/generated/manifest.json")["counts"]["independently_verified_scopes"] == 12

    # A new production invocation also runs its next diagnostic assertion/relation batch.
    # Pin the complete measured original prefix before reusing the pending authority request.
    ordered = output / "resume-receipts"
    ordered.mkdir()
    prefix = sorted(diagnostic_receipts.glob("*.request.json"))[:24]
    assert len(prefix) == 24
    digest = hashlib.sha256()
    for i, request in enumerate(prefix, 1):
        for suffix in ("request", "reply"):
            path = request.with_name(request.name.replace(".request.", "." + suffix + "."))
            digest.update(hashlib.sha256(path.read_bytes()).digest())
            shutil.copyfile(path, ordered / f"{i:05}.{suffix}.json")
    assert digest.hexdigest() == "8d8c03fa44ff58ab95dd0b286bd4dcb8e06080e4e5470c48fee606b4b803ff89"
    for i in range(27, 41):
        for suffix in ("request", "reply"):
            shutil.copyfile(archive / f"{i:05}.{suffix}.json", ordered / f"{i-2:05}.{suffix}.json")
    resumed = output / "resumed"
    source, = (partial / "document").glob("*.md")
    assert replay(tool, source, ordered, resumed, 1, 38, metadata["cache_model"],
                  provider_name=metadata["provider"], audit_cache_from=partial)
    cursor = read(next((resumed / "document").glob("*.v10.checkpoint.json")))["catalogue_discovery"]
    assert cursor["stop"] == "complete" and not cursor.get("pending_review")
    row = planned_declaration(resumed, "r")
    assert row["outcome"] == "represented" and "pending_row_review" not in row
    uninterrupted = reference / "continuation/document"
    assert qualified_publication(uninterrupted) == qualified_publication(resumed / "document")
    assert active_files(uninterrupted) == active_files(resumed / "document")
    check(resumed / "document", output / "resumed-consumer")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("tool", "diagnostic_receipts", "output"):
        parser.add_argument(key, type=Path)
    args = parser.parse_args()
    run(args.tool.resolve(), args.diagnostic_receipts.resolve(), args.output.resolve())
