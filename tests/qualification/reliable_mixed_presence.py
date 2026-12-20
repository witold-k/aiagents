#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Verify the withdrawn false-positive codec against the original mixed declaration."""

import argparse
import hashlib
from pathlib import Path
import subprocess

from reliable_semantic_histories import FIXTURES, SOURCE, extract, read


def qualify(tool, output):
    output.mkdir()
    inputs = output / "input"
    extract(FIXTURES / "fresh-mixed-presence.tar.xz", inputs)
    document, = inputs.glob("*.md")
    source = document.read_bytes()
    assert hashlib.sha256(source).hexdigest() == SOURCE
    published, generated = output / "master", output / "generated"
    subprocess.run([tool, "--batch-json", document, inputs / "semantic-ir.json", published], check=True)
    subprocess.run([tool, "--generate-from-json", published / "manifest.json", "--output", generated], check=True)
    report = read(generated / "manifest.json")
    entity, = [id for id, row in report["messages"].items() if row["names"] == ["L"]]
    row = report["messages"][entity]
    scope = row["scopes"]["text_frame_codec"]
    assert scope["artifact"] is None and scope["status"] == "blocked"
    assert row["source_payload_gaps"]["named_presence"] == ["faultStatus", "networkStatus"]
    ir = read(published / read(published / "manifest.json")["semantic_ir"])
    prefix = "message_semantic:" + entity + ":"
    issue = ir["message_semantics"][prefix + "source_named_presence_issue"]
    citations = []
    for span in issue["evidence"]:
        kind, start, end = span.split(":")
        assert kind == "evidence" and 0 <= int(start) < int(end) <= len(source)
        citations.append(source[int(start):int(end)].decode())
    assert any("RX Lock State: binary" in q and "binary TX Enable:" in q
               and "(optional)networkStatus=" in q and "faultStatus=" in q for q in citations)
    assert any("(Optional key-value format parameters)" in q
               and "(networkStatus)" in q and "(faultStatus)" in q for q in citations)
    for name in ("faultStatus", "networkStatus"):
        assert ir["message_semantics"][prefix + name]["finding"]["fact"]["presence"]["kind"] == "required"
    assert {name for row in report["messages"].values()
            if row["scopes"]["text_frame_codec"].get("independent_verification") == "verified"
            for name in row["names"]} == {"A", "B", "E", "F", "G", "K", "M", "P", "S", "a", "c"}
    assert report["counts"]["failed_verification_scopes"] == 0
    print("Both misplaced required keys retain their original evidence. The two positional flags are missing. Eleven other codecs verified.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tool", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    qualify(args.tool.resolve(), args.output.resolve())
