#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Replay the original case-sensitive prose example through the ordinary CLI."""

import argparse
import json
import lzma
from pathlib import Path
import tempfile

from replay_completion_responses import replay, sha
from semantic_recovery_metrics import load_master, read
from source_driven_contracts import linked_record


FIXTURES = Path(__file__).with_name("fixtures")
SOURCE = FIXTURES / "extraction-matrix-synthetic.md"
CONTEXT = "\n=== CONTEXT ===\n"


def assert_publication(output, receipts):
    master = output / "document" / (SOURCE.stem + "_messages-json-ir")
    original, ir = load_master(master)
    assert original == SOURCE.read_bytes()
    messages = read(master / "manifest.json")["messages"]
    counts = read(output / "document/generated/manifest.json")["counts"]
    assert counts["complete_directional_payload_contracts"] == 2
    cases = (
        ("entity:60", "reading", "evidence:43:128", 128, 203, 16, 17, "millikelvin", None),
        ("entity:248", "state", "evidence:231:299", 299, 377, 23, 24, None, ["high", "low"]),
    )
    for owner, field, declaration, start, end, proposal, review, unit, values in cases:
        passage = original[start:end].decode()
        evidence = f"evidence:{start}:{end}"
        for turn in (proposal, review):
            request = read(receipts / f"{turn:05}.request.json")["messages"][0]["content"]
            body = request.split(CONTEXT, 1)[1]
            if turn == review:
                assert passage.strip() in body.partition("\nClaim\n")[0]
                body = body.split("\nSelected declaration and scoped original passages for ownership and qualifications\n", 1)[1]
            context, _ = json.JSONDecoder().raw_decode(body)
            assert context["scoped_prose"] == {"owner": owner, "passages": [{
                "declaration": declaration, "fragment": evidence, "n": 3,
                "role": "possible_payload_continuation",
                "selection": "contiguous_staged_prose",
            }]}
            assert {"n": 3, "text": passage} in context["numbered_excerpts"]
        message = read(master / messages[owner])
        subject = f"message_semantic:{owner}"
        declaration_span = tuple(int(part) for part in declaration.split(":")[1:])
        record = linked_record(ir, message, f"{subject}:{field}", original,
                               [declaration_span, (start, end)])
        fact = record["finding"]["fact"]
        assert fact["unit"] == unit and fact["value"].get("values") == values
        assert fact["presence"] == {"kind": "required"}
        contract = message["message_semantics"][subject + ":payload_contract"]
        assert contract["finding"]["fact"]["parameters"] == [f"{subject}:{field}"]


def run(tool, output, baseline):
    history = json.loads(lzma.decompress((FIXTURES / "source-driven-prose.json.xz").read_bytes()))
    assert sha(SOURCE) == history["source_sha256"]
    with tempfile.TemporaryDirectory() as work:
        receipts = Path(work)
        for label, responses in history["runs"].items():
            directory = receipts / label
            directory.mkdir()
            for name, body in responses.items():
                (directory / name).write_text(json.dumps(body, ensure_ascii=False))
        cache_model = history["cache_model"]
        if baseline is not None:
            control = output.with_name(output.name + "-baseline")
            assert replay(baseline, SOURCE.resolve(), receipts / "pre_change", control, 1, 25,
                          cache_model, fresh=True)
            manifest = read(control / "document/generated/manifest.json")
            assert manifest["counts"]["complete_directional_payload_contracts"] == 1
        candidate = receipts / "scoped_context"
        assert replay(tool, SOURCE.resolve(), candidate, output, 1, 27,
                      cache_model, fresh=True)
        assert_publication(output, candidate)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tool", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--baseline", type=Path)
    args = parser.parse_args()
    run(args.tool.resolve(), args.output.resolve(), args.baseline.resolve() if args.baseline else None)
