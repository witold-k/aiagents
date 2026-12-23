#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Exercise the default production CLI against immutable Revision F inputs and exact model receipts."""
import argparse
import hashlib
import json
import lzma
import shutil
from pathlib import Path
import tarfile

from replay_completion_responses import replay
from source_driven_contracts import check


def combined_receipts(archive, inputs, output, last):
    """Insert two independently captured field reviews while preserving all original turns."""
    extension = json.loads(lzma.decompress(archive.with_name(
        "source-driven-prefix-reviews.json.xz").read_bytes()))
    assert hashlib.sha256(archive.read_bytes()).hexdigest() == extension["parent_archive_sha256"]
    additional = extension["additional_calls"]
    assert set(additional) == {"37", "39"} and last == 37
    merged = output / "ordered-receipts"
    merged.mkdir()
    original = 0
    for turn in range(1, last + len(additional) + 1):
        extra = additional.get(str(turn))
        if extra is None:
            original += 1
        for suffix in ("request", "reply"):
            target = merged / f"{turn:05}.{suffix}.json"
            if extra is None:
                shutil.copyfile(inputs / "receipts" / f"{original:05}.{suffix}.json", target)
            else:
                data = extra[suffix].encode()
                assert hashlib.sha256(data).hexdigest() == extra[suffix + "_sha256"]
                target.write_bytes(data)
    assert original == last
    return merged, last + len(additional)


def unpack(output):
    output.mkdir(parents=True)
    inputs = output / "inputs"
    fixture = Path(__file__).with_name("fixtures") / "source-driven-fragments.tar.xz"
    with tarfile.open(fixture) as archive:
        archive.extractall(inputs, filter="data")
    metadata = json.loads((inputs / "qualification.json").read_bytes())
    for name, digest in metadata["sha256"].items():
        assert hashlib.sha256((inputs / name).read_bytes()).hexdigest() == digest, name
    source, = (inputs / "document").glob("*.md")
    return fixture, inputs, metadata, source


def run(tool, output, original_history=False):
    fixture, inputs, metadata, source = unpack(output)
    outcome = output / "continuation"
    receipts, last = inputs / "receipts", metadata["last"]
    if not original_history:
        receipts, last = combined_receipts(fixture, inputs, output, last)
    assert replay(tool, source, receipts, outcome, 1, last,
                  metadata["cache_model"], provider_name=metadata["provider"], audit_cache_from=inputs)
    plan = json.loads((outcome / "audit.json.source-plan.json").read_bytes())
    disputed, = [v["source"] for v in plan["source_occurrences"]
                 if v["source"]["span"] == dict(start=79423, end=79424)]
    other, = disputed["other_spelling_in_owned_field_description"]
    raw = source.read_bytes()
    assert disputed["token"] == "0" and raw[79423:79424] == b"0"
    assert other["name"] == dict(start=79562, end=79563) and raw[79562:79563] == b"O"
    cell = other["field_description"]
    assert raw[cell["start"]:cell["end"]].startswith(b"The O command parameter is a string")
    check(outcome / "document", output / "consumer")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tool", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--original-history", action="store_true", help="Replay the original archive alone")
    args = parser.parse_args()
    run(args.tool.resolve(), args.output.resolve(), args.original_history)
