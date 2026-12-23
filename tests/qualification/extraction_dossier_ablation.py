#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Reissue a production payload question with independently identified original evidence."""

import argparse
from copy import deepcopy
import json
from pathlib import Path

from extraction_matrix import Receipts
from extraction_pilot import digest, write
from semantic_recovery_metrics import read


CONTEXT_MARKER = "\n=== CONTEXT ===\n"


def augment(request, source, owner, start, end):
    if not 0 <= start < end <= len(source):
        raise ValueError(f"Invalid original source range {start, end}")
    revised = deepcopy(request)
    message = revised["messages"][-1]
    prefix, context_text = message["content"].rsplit(CONTEXT_MARKER, 1)
    context = json.loads(context_text)
    if not any(f"`{owner}`" in declaration for declaration in context["selected_declaration"]):
        raise ValueError("The archived payload question has a different case-sensitive owner")
    text = source[start:end].decode()
    excerpts = context["numbered_excerpts"]
    if not text.strip() or any(text in excerpt["text"] for excerpt in excerpts):
        raise ValueError("Expected a nonempty original witness absent from the archived question")
    number = max(entry["n"] for entry in excerpts) + 1
    excerpts.append({"n": number, "text": text})
    trailing = context_text[len(context_text.rstrip()):]
    message["content"] = prefix + CONTEXT_MARKER + json.dumps(context, ensure_ascii=False, separators=(",", ":")) + trailing
    return revised, number


def compare(args):
    args.output.mkdir()
    provider = Receipts(args.output, args.port, args.replay)
    source = args.source.read_bytes()
    results = []
    for turn, owner, first, last in args.case:
        start, end = int(first), int(last)
        path = args.production_receipts / f"{int(turn):05}.request.json"
        original = read(path)
        augmented, fragment = augment(original, source, owner, start, end)
        item = {"owner": owner, "original_turn": int(turn), "original_request_sha256": digest(path.read_bytes()),
                "new_fragment": fragment, "witness": {"start": start, "end": end, "text": source[start:end].decode()}}
        for variant, body in (("unchanged", original), ("additional-original-evidence", augmented)):
            response, receipt = provider.request(f"{int(turn):05}-{variant}", "/v1/chat/completions", body)
            choice, = response["choices"]
            content = choice["message"]["content"]
            try:
                fields = json.loads(content).get("fields", [])
            except (ValueError, AttributeError):
                fields = None
            item[variant] = {"fields": fields, "finish_reason": choice["finish_reason"],
                             "usage": response.get("usage", {}), **receipt}
        results.append(item)
    write(args.output / "summary.json", {"source_sha256": digest(source), "comparisons": results,
                                         "admission": "proposal_only"})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("production_receipts", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--case", nargs=4, action="append", required=True, metavar=("TURN", "OWNER", "START", "END"))
    endpoint = parser.add_mutually_exclusive_group(required=True)
    endpoint.add_argument("--port", type=int)
    endpoint.add_argument("--replay", type=Path)
    compare(parser.parse_args())
