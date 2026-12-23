#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Check the archived Revision F nested-row counterexample at master publication."""

import argparse
import hashlib
from pathlib import Path

from semantic_recovery_metrics import load_master, read


FIXTURE = Path(__file__).with_name("fixtures") / "revision-f-nested-offsets.json"


def check(master, expected_legacy_failure):
    case = read(FIXTURE)
    source, ir = load_master(master)
    assert hashlib.sha256(source).hexdigest() == case["source_sha256"]
    rows = b"".join(source[start:end] for start, end in case["spans"])
    assert all(f"{key}=".encode() in rows for key in case["printed_keys"])
    owner = case["owner"]
    message = read(master / read(master / "manifest.json")["messages"][owner])
    subject = f"message_semantic:{owner}"
    rejected = []
    for label in case["claims"]:
        key = f"{subject}:{label}"
        record = ir["message_semantics"].get(key)
        assert message["message_semantics"].get(key) == record
        if record is None:
            continue
        finding = record["finding"]
        if finding.get("status") not in {"structural", "reviewed", "model_supported"}:
            continue
        if finding.get("fact", {}).get("binding") == {
            "kind": "position", "index": case["unsupported_position"],
        }:
            assert set(record["evidence"]) == {f"evidence:{start}:{end}" for start, end in case["spans"]}
            rejected.append(label)
    assert rejected == (list(case["claims"]) if expected_legacy_failure else []), rejected


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("master", type=Path)
    parser.add_argument("--expected-legacy-failure", action="store_true")
    args = parser.parse_args()
    check(args.master, args.expected_legacy_failure)
