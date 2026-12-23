#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Matched, assisted extraction experiment against an already-running local llama-server."""
import argparse
import hashlib
from http.client import HTTPConnection
import json
from pathlib import Path
import time

GOLD = Path(__file__).with_name("fixtures") / "extraction-pilot.json"
INSTRUCTION = """For each requested property of the specified case-sensitive message, use only its
original evidence. Return JSON {"claims":[{"owner":"identifier","property":"requested key",
"value":"short answer as a string","quote":"verbatim supporting substring"}]}. Give null value
and empty quote for unknown or conflicting properties. Keep quotes short and sufficient.
Do not answer other questions or treat examples as normative declarations."""
MODEL = "Qwen3-4B-Instruct-2507-Q4_K_M.gguf"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def write(path, obj):
    path.write_text(json.dumps(obj, ensure_ascii=False, indent=2) + "\n")


def plans(cases):
    for owner, case in cases.items():
        targets = [(owner, key) for key in case["targets"]]
        for target in targets:
            yield "property", [target], case["regions"]
        yield "message", targets, case["regions"]
    for section in sorted({v["section"] for v in cases.values()}):
        targets = [(owner, key) for owner, c in cases.items() if c["section"] == section for key in c["targets"]]
        yield section, targets, None


def measure(source, gold, mode, targets, regions, output, port, repeat):
    cases = gold["cases"]
    ranges = sorted({tuple(r) for r in gold["shared"] + (regions or gold["sections"][mode])})
    excerpts = [dict(start=a, end=b, text=source[a:b].decode()) for a, b in ranges]
    questions = [dict(owner=o, property=k, question=cases[o]["targets"][k][0]) for o, k in targets]
    content = json.dumps(dict(evidence=excerpts, questions=questions), ensure_ascii=False)
    request = dict(model=MODEL, temperature=0.0, seed=1, cache_prompt=False,
                   max_tokens=min(2048, 120 * len(targets) + 60),
                   messages=[dict(role="system", content=INSTRUCTION), dict(role="user", content=content)])
    label = "-".join((str(repeat), mode, *targets[0]))
    write(output / (label + ".request.json"), request)
    connection = HTTPConnection("127.0.0.1", port, timeout=600)
    start = time.monotonic()
    try:
        connection.request("POST", "/v1/chat/completions", json.dumps(request), {"Content-Type": "application/json"})
        response = connection.getresponse()
        raw = response.read()
        (output / (label + ".response.json")).write_bytes(raw)
        if response.status != 200:
            raise RuntimeError(f"Local provider returned {response.status} for {label}")
    finally:
        connection.close()
    result = json.loads(raw)
    answer = result["choices"][0]
    try:
        parsed = json.loads(answer["message"]["content"])
        claims = parsed["claims"]
        if not isinstance(claims, list) or not all(isinstance(c, dict) for c in claims):
            raise ValueError("invalid claims")
    except (ValueError, KeyError, TypeError):
        claims = None
    rows = []
    for owner, key in targets:
        _, value, anchor = cases[owner]["targets"][key]
        local = cases[owner]["regions"]
        if anchor:
            assert any(anchor.encode() in source[a:b] for a, b in local), (owner, key, anchor)
        matching = [c for c in (claims or []) if (c.get("owner"), c.get("property")) == (owner, key)]
        claim = matching[0] if len(matching) == 1 else {}
        quote = claim.get("quote")
        witnesses = []
        if isinstance(quote, str) and quote:
            encoded = quote.encode()
            for a, b in local:
                pos = a
                while (start_at := source.find(encoded, pos, b)) >= 0:
                    if any(x <= start_at and start_at + len(encoded) <= y for x, y in ranges):
                        witnesses.append([start_at, start_at + len(encoded)])
                    pos = start_at + len(encoded)
        given = claim.get("value")
        if claims is None:
            status = "schema_failure"
        elif not claim or "value" not in claim or not isinstance(quote, str):
            status = "missing_or_malformed_claim"
        elif given is None:
            status = "correct_unknown" if value is None else "missed"
        elif str(given) != value:
            status = "incorrect_value"
        elif not witnesses or anchor.casefold() not in quote.casefold():
            status = "needs_evidence_review"
        else:
            status = "correct_witnessed"
        rows.append(dict(owner=owner, property=key, expected=value, proposed=given, quote=quote,
                         witnesses=witnesses, status=status))
    return dict(call=label, mode=mode, seed=1, evidence=ranges, requested=questions, elapsed=time.monotonic()-start,
                finish=answer["finish_reason"], usage=result.get("usage"), timings=result.get("timings"),
                claims=rows, extra_claims=[c for c in claims or [] if (c.get("owner"), c.get("property")) not in targets],
                raw_response_sha256=digest(raw), production_admission="unmeasured")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--port", type=int, required=True)
    parser.add_argument("--bounded-r", action="store_true", help="Repeat the r comparison with the preceding entry removed")
    args = parser.parse_args()
    gold = json.loads(GOLD.read_bytes())
    source = args.source.read_bytes()
    assert digest(source) == gold["source_sha256"]
    args.output.mkdir()
    write(args.output / "inputs.json", dict(source=digest(source), gold=digest(GOLD.read_bytes()),
                                            model=MODEL, assistant_supplied_message_and_spans=True))
    comparisons = plans(gold["cases"])
    if args.bounded_r:
        bounds = [[91377, 91523], [114085, 114270], [114703, 114939], [147894, 147948]]
        comparisons = ((mode, targets, bounds) for mode, targets, _ in plans({"r": gold["cases"]["r"]})
                       if mode in ("property", "message"))
    for mode, targets, regions in comparisons:
        for repeat in range(2 if mode == "message" and targets[0][0] == "r" else 1):
            result = measure(source, gold, mode, targets, regions, args.output, args.port, repeat)
            with (args.output / "calls.jsonl").open("a") as out:
                print(json.dumps(result, ensure_ascii=False), file=out)
            print(result["call"], [r["status"] for r in result["claims"]], flush=True)


if __name__ == "__main__":
    main()
