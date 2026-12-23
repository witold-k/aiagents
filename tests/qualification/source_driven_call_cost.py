#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Account for every recorded HTTP request, including missing usage and failed replies."""
import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path


def summarize(receipts, first=None, last=None):
    families = defaultdict(Counter)
    totals = Counter()
    for path in sorted(receipts.glob("*.request.json")):
        if first is not None and not first <= int(path.name.split(".", 1)[0]) <= last:
            continue
        request = json.loads(path.read_bytes())
        instruction = request["messages"][0]["content"].strip().splitlines()[0][:96]
        values = Counter(requests=1)
        reply = path.with_name(path.name.removesuffix(".request.json") + ".reply.json")
        try:
            response = json.loads(reply.read_bytes())
        except (FileNotFoundError, ValueError):
            response = {}
        usage = response.get("usage")
        if isinstance(usage, dict):
            values.update(usage_receipts=1, prompt_tokens=usage["prompt_tokens"],
                          completion_tokens=usage["completion_tokens"],
                          cached_tokens=usage.get("prompt_tokens_details", {}).get("cached_tokens", 0))
        if not response.get("choices"):
            values["no_completion"] = 1
        timings = response.get("timings", {})
        if "prompt_ms" in timings and "predicted_ms" in timings:
            values.update(timed_receipts=1,
                          model_ms=timings["prompt_ms"] + timings["predicted_ms"])
        families[instruction].update(values)
        totals.update(values)
    assert totals["requests"], receipts
    if first is not None and totals["requests"] != last - first + 1:
        raise ValueError(f"Incomplete receipts for the requested interval {first}–{last}")
    return dict(totals=totals, prompt_families=dict(sorted(families.items())))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("receipts", type=Path)
    parser.add_argument("--turns", nargs=2, type=int, metavar=("FIRST", "LAST"),
                        help="Account only for this inclusive interval of recorded provider requests")
    args = parser.parse_args()
    if args.turns and not 1 <= args.turns[0] <= args.turns[1]:
        parser.error("--turns requires 1 <= FIRST <= LAST")
    print(json.dumps(summarize(args.receipts, *(args.turns or ())), indent=2))
