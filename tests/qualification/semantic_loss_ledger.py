#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Join an independently reviewed source reference to recorded production boundaries."""

import argparse
from collections import Counter, defaultdict
from functools import cached_property, lru_cache
import hashlib
import json
from pathlib import Path

from semantic_recovery_metrics import load_master, read, recorded_usage, request_overlap
from source_driven_contracts import linked_record

STAGES = (
    "inventory", "proposal_context", "raw_proposal", "parsed_proposal", "review_context",
    "independent_review", "admission", "semantic_ir", "json_master", "executable",
)
LOSSES = {"lost", "divergent"}
OBSERVED = {"retained", "alternate", "correct_rejection", "unresolved", *LOSSES}
PASS = {"retained", "alternate"}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def values(body):
    if isinstance(body, str):
        yield body
    elif isinstance(body, dict):
        for value in body.values():
            yield from values(value)
    elif isinstance(body, list):
        for value in body:
            yield from values(value)


def source_passages(content):
    _, boundary, body = content.partition("\n=== CONTEXT ===\n")
    context = body if boundary else content
    try:
        # Some focused prompts append a second JSON object and a proposed
        # field. Only the original numbered passages establish source coverage.
        parsed, end = json.JSONDecoder().raw_decode(context.lstrip())
        if isinstance(parsed, dict):
            for key in ("numbered_excerpts", "original_excerpts"):
                if key in parsed:
                    return list(values(parsed[key]))
        if not context.lstrip()[end:].strip():
            return list(values(parsed))
    except ValueError:
        pass
    return [context.partition("\nProposed field:")[0].partition("\nClaim\n")[0]]


class Archive:
    def __init__(self, path):
        self.path = path

    @lru_cache(maxsize=None)
    def turn(self, number):
        request = (self.path / f"{number:05}.request.json").read_bytes()
        reply = (self.path / f"{number:05}.reply.json").read_bytes()
        envelope = json.loads(request)
        content = "\n".join(message["content"] for message in envelope["messages"])
        passages = source_passages(content)
        response = json.loads(reply)
        return {
            "turn": number, "request_sha256": digest(request), "reply_sha256": digest(reply),
            "reply_id": response.get("id"), "reply": response["choices"][0]["message"]["content"],
            "usage": response.get("usage"), "passages": passages, "model": envelope["model"],
            "instruction": content.splitlines()[0],
        }

    @cached_property
    def numbers(self):
        return [int(path.name.split(".")[0]) for path in sorted(self.path.glob("*.request.json"))]


def align_reference_turns(reference, measured, cited):
    """Match the original request body *and* reply text across reordered workflows."""
    def grouped(archive):
        groups = defaultdict(list)
        for number in archive.numbers:
            turn = archive.turn(number)
            groups[turn["request_sha256"], digest(turn["reply"].encode())].append(number)
        return groups

    before, after = grouped(reference), grouped(measured)
    mapping = {}
    for key, old in before.items():
        relevant = cited.intersection(old)
        if not relevant:
            continue
        new = after.get(key, [])
        if len(new) != len(old):
            raise ValueError(f"Cannot align cited turns {sorted(relevant)}: "
                             f"the identical request and answer occurred {len(old)} and {len(new)} times")
        mapping.update((a, b) for a, b in zip(old, new) if a in relevant)
    if mapping.keys() != cited:
        raise ValueError(f"Missing original turns {sorted(cited - mapping.keys())}")
    return mapping


def observation(spec, archive, witnesses, calls):
    result = dict(spec)
    assert result["state"] in OBSERVED | {"unknown", "not_applicable"}, result
    numbers = result.pop("turns", [])
    result["turns"] = numbers
    for number in numbers:
        turn = archive.turn(number)
        calls[number] = {k: v for k, v in turn.items() if k != "passages"}
    if "witnesses" in result:
        checks = result.pop("witnesses")
        result["context_coverage"] = {
            str(n): [i for i in checks if any(witnesses[i]["quote"] in p for p in archive.turn(n)["passages"])]
            for n in numbers
        }
        complete_context = any(set(hits) == set(checks) for hits in result["context_coverage"].values())
        assert complete_context == (result["state"] in PASS), result
        result["required_witnesses"] = checks
    if "reply_contains" in result:
        assert numbers and any(result["reply_contains"] in archive.turn(n)["reply"] for n in numbers), result
    return result


def disposition(stages):
    first = next((stage for stage in STAGES if stages[stage]["state"] in LOSSES), None)
    later = stages["json_master"]["state"]
    return {
        "first_loss": first,
        "first_loss_reason": stages[first].get("reason") if first else None,
        "final": "recovered" if first and later in PASS else later,
    }


def checkpoint_review(stage, archive, attempts):
    target = stage.pop("completion_target")
    attempt = attempts.get(target)
    if attempt is None:
        return
    replies = []
    for turn in stage["turns"]:
        try:
            reply = json.loads(archive.turn(turn)["reply"])
        except ValueError:
            reply = None
        replies.append(reply)
    outcome = attempt["outcome"]
    stage["actual"] = {"target": target, "replies": replies, "outcome": outcome}
    if not replies:
        return
    if outcome["status"] == "admitted" and replies[-1] == {"entailed": True}:
        stage["state"] = "retained"
        stage.pop("reason", None)
    elif outcome.get("reason") == "independent_payload_review_rejected" and replies[-1] == {"entailed": False}:
        stage["state"] = "lost"


def summarize(rows):
    keys = [tuple(row["key"]) for row in rows]
    if len(set(keys)) != len(keys):
        raise ValueError("Duplicate semantic property key")
    return {
        "properties": len(rows),
        "states_by_stage": {stage: dict(Counter(row["stages"][stage]["state"] for row in rows)) for stage in STAGES},
        "first_losses": dict(Counter(row["first_loss"] for row in rows if row["first_loss"])),
        "first_loss_reasons": dict(Counter(row["first_loss_reason"] for row in rows if row["first_loss_reason"])),
        "final": dict(Counter(row["final"] for row in rows)),
    }


def archive_cost(archive):
    groups = defaultdict(Counter)
    for turn in archive.numbers:
        row = archive.turn(turn)
        prompt = row["instruction"]
        if prompt.startswith("# Extract Message Tables"):
            stage = "window_extraction"
        elif prompt.startswith("Extract only outgoing logical payload values"):
            stage = "individual_payload_proposal"
        elif prompt.startswith(("Does the cited specification support", "Audit this individual logical",
                                "Independently verify", "Independently audit")):
            stage = "independent_field_or_payload_review"
        elif prompt.startswith(("Read the marked count and ordered field column", "Interpret only the exact",
                                "Extract only the requested", "Reconcile the current outgoing payload")):
            stage = "focused_recovery_proposal"
        else:
            stage = "other"
        usage = row["usage"] or {}
        group = groups[stage]
        group["requests"] += 1
        group["prompt_tokens"] += usage.get("prompt_tokens", 0)
        group["completion_tokens"] += usage.get("completion_tokens", 0)
    return {stage: dict(group) for stage, group in sorted(groups.items())}


def compare_ledgers(previous, current):
    if previous["source_sha256"] != current["source_sha256"]:
        raise ValueError("Loss ledgers use different source bytes")
    before, after = [{tuple(row["key"]): row for row in ledger["properties"]}
                     for ledger in (previous, current)]
    if before.keys() != after.keys() or any(before[k]["expected"] != after[k]["expected"] for k in before):
        raise ValueError("Loss ledgers use different property references")
    changes = []
    for key, old in before.items():
        new = after[key]
        if old.get("witnesses") != new.get("witnesses"):
            raise ValueError(f"Loss ledgers use different source witnesses for {key}")
        states, records = {}, {}
        for stage in STAGES:
            left, right = old["stages"][stage], new["stages"][stage]
            if left["state"] != right["state"]:
                states[stage] = [left["state"], right["state"]]
            properties = {}
            for name in ("actual", "finding", "evidence", "requires", "scope_status", "scope_ready"):
                old_value, new_value = left.get(name), right.get(name)
                if name in ("evidence", "requires"):
                    old_value, new_value = (sorted(set(value)) if value is not None else None
                                            for value in (old_value, new_value))
                if old_value != new_value:
                    properties[name] = [old_value, new_value]
            if properties:
                records[stage] = properties
        if states or records:
            changes.append({"key": key, "stage_changes": states, "record_changes": records,
                            "previous_final": old["final"], "final": new["final"]})
    return changes


def ledger(ref, run, archive, reference_archive=None):
    document = run / "document"
    master, = document.glob("*-json-ir/manifest.json")
    index = read(master)
    source, ir = load_master(master.parent)
    markdown, = document.glob("*.md")
    assert markdown.read_bytes() == source and digest(source) == ref["source_sha256"]
    audit = read(run / "audit.json.semantic-ir.json")
    plan = read(run / "audit.json.source-plan.json")
    report = read(document / "generated/manifest.json")
    assert report["source_fingerprint"] == plan["document"]["source_fingerprint"] == ir["document"]["source_fingerprint"]
    records = ir["message_semantics"]
    checkpoint = read(next(document.glob("*v10.checkpoint.json")))
    reviewed = checkpoint["message_formalization_reviews"]
    plan_regions = [
        (row, span) for row in plan["source_occurrences"]
        for span in (row["source"]["region"], *row["source"]["continuation"])
    ]
    graph_evidence = [node for node in audit["graph"]["nodes"] if node["kind"] == "evidence"]
    cited = {n for prop in ref["properties"] for stage in prop.get("stages", {}).values()
             for n in stage.get("turns", [])}
    mapping = align_reference_turns(reference_archive, archive, cited) if reference_archive else {}
    rows, calls = [], {}
    for prop in ref["properties"]:
        name, direction, occurrence, _, _ = prop["key"]
        witnesses = prop["witnesses"]
        for witness in witnesses:
            start, end = witness["span"]
            assert end > start and source[start:end].decode() == witness["quote"], prop["key"]
        stages = {}
        for stage in STAGES:
            spec = prop.get("stages", {}).get(stage, {"state": "unknown"})
            if mapping and spec.get("turns"):
                spec = dict(spec, reference_turns=spec["turns"], turns=[mapping[n] for n in spec["turns"]])
            stages[stage] = observation(spec, archive, witnesses, calls)
        if "completion_target" in stages["independent_review"]:
            checkpoint_review(stages["independent_review"], archive, checkpoint["message_completion_attempts"])
        entity = prop.get("entity")
        occurrence_matches = [row for row in plan["source_occurrences"] if
                              row["source"]["token"] == name and row["source"]["span"]["start"] == occurrence]
        if entity:
            assert name in report["messages"][entity]["names"], prop["key"]
        stages["inventory"]["source_plan_occurrences"] = [x["source"] for x in occurrence_matches]
        coverage = []
        for witness in witnesses:
            start, end = witness["span"]
            enclosing = [
                row["source"]["span"]["start"] for row, span in plan_regions
                if span["start"] <= start < end <= span["end"]
            ]
            evidence = {
                node["id"] for node in graph_evidence if node["span"]["start"] <= start < end <= node["span"]["end"]
            }
            coverage.append({
                "source_plan_covering_occurrences": sorted(set(enclosing)),
                "enclosing_graph_evidence": sorted(evidence),
                "ir_record_citations": sum(bool(evidence.intersection(r["evidence"])) for r in records.values()),
            })
        stages["inventory"]["witness_coverage"] = coverage
        for candidate in prop.get("candidates", []):
            saved, = [c for c in checkpoint["candidates"] if c["id"] == candidate]
            stages["parsed_proposal"].setdefault("staged_facts", {})[candidate] = saved["facts"]
        if record_id := prop.get("record"):
            record = records.get(record_id)
            if record and record["finding"].get("fact") == prop.get("published_fact", prop["expected"]):
                component = read(master.parent / index["messages"][entity])
                linked_record(ir, component, record_id, source, [])
                spans = [tuple(map(int, key.split(":")[1:])) for key in record["evidence"]]
                for i in prop.get("published_witnesses", []):
                    start, end = witnesses[i]["span"]
                    assert any(a <= start < end <= b for a, b in spans), (record_id, witnesses[i])
                assert record == audit["message_semantics"][record_id]
                matches = [key for key, review in reviewed.items() if review["records"].get(record_id) == record]
                admission = "retained" if matches else "alternate" if record["finding"]["status"] == "structural" else "unknown"
                stages["admission"] = {"state": admission, "checkpoint_reviews": matches}
                for stage in ("semantic_ir", "json_master"):
                    stages[stage] = {"state": "alternate" if "published_fact" in prop else "retained",
                                     "record": record_id,
                                     "finding": record["finding"], "evidence": record["evidence"],
                                     "requires": record["requires"]}
            elif record:
                for stage in ("semantic_ir", "json_master"):
                    stages[stage] = {"state": "divergent", "record": record_id,
                                     "finding": record["finding"], "evidence": record["evidence"],
                                     "requires": record["requires"]}
            else:
                for stage in ("semantic_ir", "json_master"):
                    stages[stage]["record_absent"] = record_id
        if entity:
            if recorded_id := stages["json_master"].get("record"):
                component = read(master.parent / index["messages"][entity])
                record = linked_record(ir, component, recorded_id, source, [])
                stages["json_master"].update(finding=record["finding"], evidence=record["evidence"])
            scope = report["messages"][entity]["scopes"]["payload" if direction == "outgoing" else "response_payload"]
            stages["executable"].update(scope_status=scope["status"], scope_ready=scope["ready"], scope_blockers=scope["blockers"])
        row = {k: v for k, v in prop.items() if k not in {"stages", "candidates"}}
        rows.append(dict(row, stages=stages, **disposition(stages)))
    bounds = (archive.numbers[0], archive.numbers[-1])
    assert archive.numbers == list(range(bounds[0], bounds[1] + 1))
    usage = recorded_usage(archive.path, *bounds)
    duplicates = request_overlap(archive.path, bounds, bounds)["duplicates_within_current_run"]
    return {
        "source_sha256": ref["source_sha256"], "reference_scope": ref["reference_scope"],
        "source_plan_occurrences": len(plan["source_occurrences"]),
        "inspected_projected_owners": len({row.get("entity") for row in rows if row.get("entity")}),
        "projected_owners": len(report["messages"]),
        "operative_owners_by_direction": {
            direction: sum(row["operative"][direction] for row in report["messages"].values())
            for direction in ("outgoing", "response")
        },
        "distinct_inspected_witnesses": len({tuple(w["span"]) for row in rows for w in row["witnesses"]}),
        "counts": report["counts"], "summary": summarize(rows),
        "recorded_usage": usage, "recorded_usage_by_prompt_class": archive_cost(archive),
        "model": sorted({archive.turn(n)["model"] for n in archive.numbers}),
        "exact_duplicate_request_bodies": duplicates,
        "cited_turns": calls, "properties": rows,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for argument in ("reference", "run", "receipts", "output"):
        parser.add_argument(argument, type=Path)
    parser.add_argument("--previous", type=Path, help="Compare stage changes on an identical reference set")
    parser.add_argument("--reference-receipts", type=Path,
                        help="Resolve cited original turns by exact request body and answer text")
    args = parser.parse_args()
    original = Archive(args.reference_receipts) if args.reference_receipts else None
    result = ledger(read(args.reference), args.run, Archive(args.receipts), original)
    if args.previous:
        result["changes_from_previous"] = compare_ledgers(read(args.previous), result)
    args.output.write_text(json.dumps(result, indent=2, ensure_ascii=False) + "\n")
