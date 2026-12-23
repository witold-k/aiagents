#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Compare initial extraction on matched original bytes and replay exact response receipts."""

import argparse
from collections import Counter, defaultdict
from http.client import HTTPConnection
import json
from pathlib import Path
import re
import time

from extraction_pilot import GOLD, MODEL, digest, write


INSTRUCTION = """Answer only the listed semantic questions for the case-sensitive owners.
Use the supplied original excerpts. Preserve conditions and applicability. An
example does not establish a general requirement. Give JSON with one claims
array. Each claim has owner, property, value (a short string, or null if absent
or conflicting), and evidence (an array). For null use empty evidence.
{citations} Do not borrow facts from adjacent owners. Return only the JSON."""
CITATIONS = {
    "ids": "Cite only the original fragment identifiers, for example [\"S000010\"].",
    "quotes": "Cite exact verbatim original substrings that entail the answer.",
}
INTERPRET = """Read the original excerpts and interpret each requested property in prose.
Use a short paragraph beginning with the exact owner and property for each question.
Cite the original fragment identifiers. Explain if the property is missing or
conflicting. Preserve conditions and distinguish examples from requirements."""
MODES = ("property-common", "message-common", "section-common", "message-dossier",
         "message-quote", "message-row", "message-section", "message-retrieved",
         "message-two-stage", "whole-document")


def load_reference(path):
    config = json.loads(path.read_bytes())
    if config.get("extends_pilot"):
        pilot = json.loads(GOLD.read_bytes())
        assert pilot["source_sha256"] == config["source_sha256"]
        config["cases"] = {**pilot["cases"], **config["cases"]}
        config["shared"] = pilot["shared"]
        config["sections"] = {**pilot["sections"], **config.get("sections", {})}
        for owner, case in config.get("amend_cases", {}).items():
            fields = config["cases"][owner]
            fields.update({key: value for key, value in case.items() if key != "targets"})
            fields["targets"].update(case.get("targets", {}))
    return config


def matches(source, snippet, bounds):
    needle = snippet.encode()
    if needle:
        for start, end in bounds:
            pos = source.find(needle, start, end)
            while pos != -1:
                yield pos, pos + len(needle)
                pos = source.find(needle, pos + len(needle), end)


def union(ranges):
    result = []
    for start, end in sorted(tuple(span) for span in ranges):
        if result and start <= result[-1][1]:
            result[-1] = (result[-1][0], max(end, result[-1][1]))
        else:
            result.append((start, end))
    return result


def retrieval(config, source, plan_path):
    if plan_path is None:
        return {}, {}
    plan = json.loads(plan_path.read_bytes())
    if plan["coordinate_space"] != "original_source_utf8_bytes" or plan["document"]["source_bytes"] != len(source):
        raise ValueError("Source plan must cover the original document bytes")
    candidates = defaultdict(list)
    for item in plan["source_occurrences"]:
        row = item["source"]
        if row["role"] != "declaration_candidate":
            continue
        span = row["span"]
        if source[span["start"]:span["end"]].decode() != row["token"]:
            raise ValueError("Source plan selector differs from its original bytes")
        candidates[row["token"]].append(row)
    regions = {}
    for owner in config["cases"]:
        rows = candidates[owner]
        if len(rows) == 1:
            row = rows[0]
            bounds = [row["region"], *row["continuation"], *row.get("caption_origin", [])]
            for key in ("heading", "direction_context", "corroboration"):
                if row.get(key):
                    bounds.append(row[key])
            regions[owner] = [(span["start"], span["end"]) for span in bounds]
    return regions, {owner: len(rows) for owner, rows in sorted(candidates.items())}


def plans(config, source, retrieved):
    cases = config["cases"]
    shared = config.get("shared", [])
    all_targets = []
    for section in sorted({c["section"] for c in cases.values()}):
        owners = [owner for owner, c in cases.items() if c["section"] == section]
        common = union([*shared, *(span for owner in owners for span in cases[owner]["regions"])])
        full_section = union([*shared, *config["sections"][section]])
        section_targets = []
        for owner in owners:
            case = cases[owner]
            targets = [(owner, name) for name in case["targets"]]
            dossier = union([*shared, *case["regions"]])
            for target in targets:
                yield "property-common", [target], common
            yield "message-common", targets, common
            yield "message-dossier", targets, dossier
            yield "message-quote", targets, dossier
            yield "message-row", targets, union([case["row"]])
            yield "message-section", targets, full_section
            if owner in retrieved:
                yield "message-retrieved", targets, union([*shared, *retrieved[owner]])
            yield "message-two-stage", targets, dossier
            section_targets.extend(targets)
        yield "section-common", section_targets, common
        all_targets.extend(section_targets)
    yield "whole-document", all_targets, [(0, len(source))]


def fragment_index(source, comparisons):
    # Keep original rows separate even if an HTML conversion removed line breaks.
    cuts = {0, len(source)}
    cuts.update(m.end() for m in re.finditer(rb"\n|</tr\s*>", source, re.I))
    cuts.update(m.start() for m in re.finditer(rb"<tr(?:\s|>)", source, re.I))
    for _, _, spans in comparisons:
        for start, end in spans:
            if not 0 <= start < end <= len(source):
                raise ValueError(f"Invalid source byte range {start, end}")
            cuts.update((start, end))
    ordered = sorted(cuts)
    return {f"S{start:06}": (start, end) for start, end in zip(ordered, ordered[1:])
            if source[start:end].strip()}


def supplied_fragments(index, ranges):
    return {key: (a, b) for key, (a, b) in index.items()
            if any(start <= a and b <= end for start, end in ranges)}


def parse_claims(content, layout):
    def unique_object(pairs):
        value = {}
        for key, item in pairs:
            if key in value:
                raise ValueError(f"Duplicate JSON field {key!r}")
            value[key] = item
        return value

    try:
        body = json.loads(content, object_pairs_hook=unique_object)
        claims = body if isinstance(body, list) else body["claims"]
        if not isinstance(claims, list):
            return None, False
        if not all(isinstance(item, dict) and isinstance(item.get("owner"), str)
                   and isinstance(item.get("property"), str) for item in claims):
            return None, False
        return claims, isinstance(body, list) == (layout == "array")
    except (ValueError, KeyError, TypeError):
        return None, False


def grade(config, source, targets, ranges, fragments, citations, claims, conforming=True):
    by_target = defaultdict(list)
    for item in claims or []:
        by_target[item["owner"], item["property"]].append(item)
    rows = []
    for owner, key in targets:
        case = config["cases"][owner]
        _, expected, anchors = case["targets"][key]
        anchors = [anchors] if isinstance(anchors, str) else (anchors or [])
        owned = union(case["regions"])
        original = [list(matches(source, text, owned)) for text in anchors]
        if expected is not None and (not original or not all(original)):
            raise ValueError(f"Missing original reference witness for {owner}/{key}")
        visible = all(any(start <= lo and hi <= end for lo, hi in spans for start, end in ranges)
                      for spans in original) if anchors else None
        candidates = by_target.pop((owner, key), [])
        claim = candidates[0] if len(candidates) == 1 else {}
        value, references = claim.get("value"), claim.get("evidence")
        value_valid = "value" in claim and (value is None or isinstance(value, str))
        schema = (value_valid and isinstance(references, list)
                  and all(isinstance(ref, str) and ref for ref in references))
        ground = []
        reference_valid = bool(schema)
        other_owners = union(span for name, row in config["cases"].items() if name != owner for span in row["regions"])
        foreign = False
        if schema:
            for ref in references:
                spans = ([fragments[ref]] if ref in fragments else []) if citations == "ids" else list(matches(source, ref, ranges))
                if not spans:
                    reference_valid = False
                elif all(any(start <= a and b <= end for start, end in other_owners) and
                         not any(start <= a and b <= end for start, end in owned)
                         for a, b in spans):
                    foreign = True
                ground.extend(spans)
        witnesses = [(a, b) for a, b in ground if any(start <= a and b <= end for start, end in owned)]
        correct = value_valid and value == expected
        entails = bool(original) and all(any(a <= lo and hi <= b for lo, hi in group for a, b in witnesses)
                                          for group in original)
        if claims is None:
            status = "malformed_response"
        elif not schema:
            status = "duplicate_claim" if len(candidates) > 1 else "missing_or_malformed_claim"
        elif value is None:
            status = "correct_unknown" if expected is None and not references else "abstained_or_invalid_unknown"
        elif not correct:
            status = "unsupported_value" if expected is None else "incorrect_value"
        elif not reference_valid or not references:
            status = "missing_or_invalid_reference"
        elif foreign:
            status = "reference_belongs_to_adjacent_owner"
        elif not entails:
            status = "source_witness_unavailable" if not visible else "reference_does_not_establish_property"
        else:
            status = "correct_witnessed"
        rows.append(dict(owner=owner, property=key, expected=expected, original_witnesses=original,
                         source_witness_in_prompt=visible, proposed=value, raw_value_correct=bool(correct),
                         status=status if conforming else "malformed_response", parsed_claim_status=status,
                         references=references, resolved_spans=sorted(set(ground)),
                         owned_spans=sorted(set(witnesses))))
    return rows, [item for extra in by_target.values() for item in extra]


class Receipts:
    def __init__(self, output, port, replay):
        self.output = output
        self.port = port
        self.replay = replay

    def request(self, label, endpoint, data):
        encoded = json.dumps(data, ensure_ascii=False, sort_keys=True).encode()
        record = self.output / label
        write(record.with_suffix(".request.json"), {"endpoint": endpoint, "body": data})
        start = time.monotonic()
        if self.replay:
            expected = self.replay / label
            assert json.loads(expected.with_suffix(".request.json").read_bytes()) == {"endpoint": endpoint, "body": data}
            raw = expected.with_suffix(".response.json").read_bytes()
            metadata = json.loads(expected.with_suffix(".receipt.json").read_bytes())
            assert digest(raw) == metadata["response_sha256"]
        else:
            con = HTTPConnection("127.0.0.1", self.port, timeout=600)
            try:
                con.request("POST", endpoint, encoded, {"Content-Type": "application/json"})
                response = con.getresponse()
                raw = response.read()
                metadata = dict(http_status=response.status, elapsed_seconds=time.monotonic() - start,
                                response_sha256=digest(raw))
            finally:
                con.close()
        record.with_suffix(".response.json").write_bytes(raw)
        write(record.with_suffix(".receipt.json"), metadata)
        if metadata["http_status"] != 200:
            raise ValueError(f"{label}: HTTP {metadata['http_status']}")
        return json.loads(raw), metadata


def run_case(config, source, label, mode, targets, ranges, index, receipts, args):
    fragments = supplied_fragments(index, ranges)
    citations = "quotes" if mode == "message-quote" else "ids"
    evidence = [{**({"id": key} if citations == "ids" else {}), "text": source[a:b].decode()}
                for key, (a, b) in fragments.items()]
    questions = [dict(owner=o, property=k, question=config["cases"][o]["targets"][k][0]) for o, k in targets]
    prompt = json.dumps(dict(evidence=evidence, questions=questions), ensure_ascii=False)
    instruction = INSTRUCTION.format(citations=CITATIONS[citations])
    if args.layout == "array":
        instruction = instruction.replace("Give JSON with one claims\narray.", "Give a top-level JSON array of claims.")
    if args.citation_limit:
        instruction += f" Cite at most {args.citation_limit} distinct sources per claim."
    budget = min(4096, 105 * len(targets) + 60)
    calls = []

    def ask(phase, system, user):
        messages = [dict(role="system", content=system), dict(role="user", content=user)]
        request = dict(model=args.model, seed=args.seed, temperature=0.0, cache_prompt=False,
                       max_tokens=budget, messages=messages)
        if args.constrain_citations and phase == "structured":
            items = {"type": "object", "additionalProperties": False,
                     "required": ["owner", "property", "value", "evidence"],
                     "properties": {"owner": {"type": "string"}, "property": {"type": "string"},
                                    "value": {"type": ["string", "null"]},
                                    "evidence": {"type": "array", "maxItems": args.citation_limit,
                                                 "items": {"type": "string"}}}}
            request["response_format"] = {"type": "json_schema", "json_schema": {
                "name": "claims", "schema": {"type": "array", "maxItems": len(targets), "items": items}}}
        # A long context gets an explicit preflight. There is no source truncation.
        if len(user.encode()) + budget > args.context // 2:
            template, _ = receipts.request(f"{label}-{phase}-template", "/apply-template", dict(messages=messages))
            tokenized, _ = receipts.request(f"{label}-{phase}-tokens", "/tokenize",
                                             dict(content=template["prompt"], add_special=True))
            count = len(tokenized["tokens"])
            if count + budget > args.context:
                return None, dict(prompt_tokens=count, output_allowance=budget, context_limit=args.context)
        response, receipt = receipts.request(f"{label}-{phase}", "/v1/chat/completions", request)
        choice, = response["choices"]
        calls.append(dict(phase=phase, finish=choice["finish_reason"], usage=response.get("usage", {}),
                          timings=response.get("timings", {}), **receipt))
        return choice["message"]["content"], None

    interpretation = None
    if mode == "message-two-stage":
        interpretation, skipped = ask("interpret", INTERPRET, prompt)
        if skipped:
            return dict(label=label, mode=mode, skipped=skipped, calls=calls)
        prompt += "\nEarlier interpretation to verify against those original excerpts:\n" + interpretation
    content, skipped = ask("structured", instruction, prompt)
    if skipped:
        return dict(label=label, mode=mode, skipped=skipped, calls=calls)
    parsed, conforming = parse_claims(content, args.layout)
    claims, extra = grade(config, source, targets, ranges, fragments, citations, parsed, conforming)
    return dict(label=label, mode=mode, citations=citations, ranges=ranges, supplied_fragments=fragments,
                calls=calls, schema_conforming=conforming, claims=claims, extra_claims=extra,
                non_null_claims=sum(isinstance(claim.get("value"), str) for claim in parsed or []))


def summarize(results):
    counters = defaultdict(Counter)
    for result in results:
        counts = counters[result["mode"]]
        counts["skipped"] += "skipped" in result
        counts["schema_failures"] += result.get("schema_conforming") is False
        for call in result["calls"]:
            counts["completion_calls"] += 1
            counts["length_stops"] += call["finish"] == "length"
            for key in ("prompt_tokens", "completion_tokens"):
                counts[key] += call["usage"].get(key, 0)
            counts["provider_seconds"] += call["elapsed_seconds"]
        counts["extra_claims"] += len(result.get("extra_claims", []))
        counts["parsed_non_null_assertions"] += result.get("non_null_claims", 0)
        for row in result.get("claims", []):
            counts[row["status"]] += 1
            counts["positive_targets"] += row["expected"] is not None
            counts["positive_source_visible"] += row["source_witness_in_prompt"] is True
            counts["correct_positive_values"] += row["expected"] is not None and row["raw_value_correct"]
            counts["correct_witnessed_inside_or_outside_schema"] += row["parsed_claim_status"] == "correct_witnessed"
    return {mode: dict(counts) for mode, counts in sorted(counters.items())}


def payload_reference_results(results, config):
    reference = config.get("complete_payload_references", [])
    by_mode = defaultdict(list)
    for row in results:
        by_mode[row["mode"]].append(row)
    outcome = {}
    for mode, runs in sorted(by_mode.items()):
        outcomes = {}
        for owner in reference:
            expected = config["cases"][owner]["targets"]
            rows = defaultdict(list)
            extra = []
            for run in runs:
                for claim in run.get("claims", []):
                    if claim["owner"] == owner:
                        rows[claim["property"]].append(claim)
                extra.extend(claim for claim in run.get("extra_claims", []) if claim["owner"] == owner)
            status_by_property = {key: items[0]["status"] if len(items) == 1 else "missing_or_duplicate"
                                  for key in expected for items in [rows[key]]}
            qualified = all(status_by_property[key] == ("correct_unknown" if expected[key][1] is None else "correct_witnessed")
                            for key in expected)
            outcomes[owner] = {"direction": "outgoing", "reference_satisfied": qualified and not extra,
                               "status_by_property": status_by_property, "extra_claims": extra}
        outcome[mode] = outcomes
    return outcome


def main(args):
    source = args.source.read_bytes()
    config = load_reference(args.reference)
    if digest(source) != config["source_sha256"]:
        raise ValueError("Source bytes differ from the frozen reference")
    retrieved, candidates = retrieval(config, source, args.source_plan)
    comparisons = list(plans(config, source, retrieved))
    index = fragment_index(source, comparisons)
    # Check every manually annotated witness before any inference or receipt replay.
    for case in config["cases"].values():
        for _, expected, anchors in case["targets"].values():
            anchors = [anchors] if isinstance(anchors, str) else anchors
            if expected is not None and (not anchors or any(not list(matches(source, text, case["regions"])) for text in anchors)):
                raise ValueError(f"Missing reference witness for {expected!r}: {anchors!r}")
    args.output.mkdir()
    write(args.output / "inputs.json", dict(source_sha256=digest(source), reference_sha256=digest(args.reference.read_bytes()),
          inherited_pilot_sha256=digest(GOLD.read_bytes()) if config.get("extends_pilot") else None,
          source_plan_sha256=digest(args.source_plan.read_bytes()) if args.source_plan else None,
          initial_source_plan_candidates=candidates, retrieved_owners=sorted(retrieved),
          identity_assisted=True, model=args.model, context=args.context, seed=args.seed, modes=args.modes,
          backend=args.backend, weights_sha256=args.weights_sha256, response_layout=args.layout,
          citation_limit=args.citation_limit, constrained_citations=args.constrain_citations,
          recorded_replay=bool(args.replay)))
    receipts = Receipts(args.output, args.port, args.replay)
    results = []
    with (args.output / "calls.jsonl").open("w") as stream:
        for i, (mode, targets, ranges) in enumerate(comparisons, 1):
            if mode not in args.modes:
                continue
            label = f"{i:03}-{mode}"
            result = run_case(config, source, label, mode, targets, ranges, index, receipts, args)
            results.append(result)
            print(json.dumps(result, ensure_ascii=False), file=stream, flush=True)
            print(label, targets[0][0], [r["status"] for r in result.get("claims", [])], result.get("skipped", ""), flush=True)
    write(args.output / "summary.json", summarize(results))
    if config.get("complete_payload_references"):
        write(args.output / "payload-references.json", payload_reference_results(results, config))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("source", "reference", "output"):
        parser.add_argument(name, type=Path)
    service = parser.add_mutually_exclusive_group(required=True)
    service.add_argument("--port", type=int)
    service.add_argument("--replay", type=Path)
    parser.add_argument("--source-plan", type=Path)
    parser.add_argument("--modes", choices=MODES, nargs="+", default=MODES)
    parser.add_argument("--model", default=MODEL)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--layout", choices=("envelope", "array"), default="envelope")
    parser.add_argument("--citation-limit", type=int, choices=range(1, 10),
                        help="Ask for a bounded number of citations per claim in a diagnostic experiment")
    parser.add_argument("--constrain-citations", action="store_true",
                        help="Enforce the previously specified citation limit with a response schema")
    parser.add_argument("--context", type=int, default=28160)
    parser.add_argument("--backend", required=True)
    parser.add_argument("--weights-sha256", required=True)
    args = parser.parse_args()
    if args.constrain_citations and (args.layout != "array" or args.citation_limit is None):
        parser.error("--constrain-citations requires --layout array and --citation-limit")
    main(args)
