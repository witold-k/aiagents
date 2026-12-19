#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Measure a document-wide generation manifest. Optionally compare open obligations by identity."""
import argparse
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path


def read(path):
    return json.loads(path.read_bytes())


def gaps(manifest):
    # Published rows exist on both master-only replay and older online releases,
    # where the completion summary did not enumerate each open source property.
    return {identity: {(kind, str(value)) for kind, values in row["source_payload_gaps"].items()
                       for value in values} for identity, row in manifest["messages"].items()}


def compare(current, previous):
    assert current["source_fingerprint"] == previous["source_fingerprint"], "Source bytes differ"
    old, new = gaps(previous), gaps(current)
    shared = new.keys() & old.keys()
    return {
        "retained_projection_identities": len(shared),
        "previously_open_on_retained_identities": sum(len(old[i]) for i in shared),
        "currently_open_on_retained_identities": sum(len(new[i]) for i in shared),
        "new_identities": sorted(new.keys() - old.keys()),
        "withdrawn_identities": sorted(old.keys() - new.keys()),
        # A discharged diagnostic may be a correction to the original classification.
        "no_longer_open_on_retained_identities": {i: sorted(old[i] - new[i]) for i in sorted(shared) if old[i] - new[i]},
        "newly_open_on_retained_identities": {i: sorted(new[i] - old[i]) for i in sorted(shared) if new[i] - old[i]},
    }


def supported_record_changes(master, previous):
    def records(directory):
        root = directory.resolve()
        manifest = read(root / "manifest.json")

        def member(key):
            path = (root / manifest[key]).resolve()
            if not path.is_relative_to(root):
                raise ValueError(f"{key} is outside the master collection")
            return read(path)

        source = member("source")
        if not isinstance(source, str):
            raise ValueError("Invalid source in master collection")
        supported = {k: v for k, v in member("semantic_ir")["message_semantics"].items()
                     if v["finding"]["status"] in ("reviewed", "model_supported", "structural")}
        return hashlib.sha256(source.encode()).hexdigest(), supported

    before_hash, old = records(previous)
    after_hash, new = records(master)
    if before_hash != after_hash:
        raise ValueError("Cannot compare semantic records from different source bytes")
    changes = defaultdict(lambda: defaultdict(list))
    for key in sorted(old.keys() | new.keys()):
        current, previous_record = new.get(key), old.get(key)
        if current == previous_record:
            continue
        if key not in old:
            state = "newly_supported"
        elif key not in new:
            state = "support_withdrawn"
        elif current["finding"] != previous_record["finding"]:
            state = "finding_revised"
        else:
            state = "witness_or_prerequisite_revised"
        record = current or previous_record
        changes[state][record["finding"]["fact"]["kind"]].append(key)
    return {state: dict(sorted(kinds.items())) for state, kinds in sorted(changes.items())}


def measure(manifest, checkpoint=None):
    counts, catalogue = manifest["counts"], manifest["catalogue"]
    c = manifest["completion"] or {}
    attempts = defaultdict(Counter)
    for task, attempt in c.get("attempts", {}).items():
        strategy = task.split(":entity:")[0] if ":entity:" in task else task.split(":")[0]
        attempts[strategy][attempt["outcome"]["status"]] += 1
        attempts[strategy]["cumulative_provider_calls"] += attempt.get("provider_calls", 0)
    results = {
        "source_fingerprint": manifest["source_fingerprint"],
        "catalogue": {k: catalogue[k] for k in ("projected_entries", "operative_entries", "canonical_wire_identities",
                                                  "entries_blocked_by_declaration_authority", "illustrative_occurrences")},
        "counts": counts,
        "open_source_properties_by_kind": dict(sorted(Counter(
            kind for properties in gaps(manifest).values() for kind, _ in properties).items())),
        "verified_text_codecs": sorted(name for m in manifest["messages"].values()
                                       if m["scopes"]["text_frame_codec"]["artifact"]
                                       and m["scopes"]["text_frame_codec"].get("independent_verification") == "verified"
                                       for name in m["names"]),
        "completion": {k: c.get(k) for k in ("formalization", "catalogue_admission", "semantic_coverage",
                        "source_grounded_repairs", "checkpointed_attempts_by_status", "termination", "model")},
        "strategies": dict(sorted(attempts.items())),
    }
    if checkpoint:
        cp = read(checkpoint)
        results["checkpoint"] = {"sha256": hashlib.sha256(checkpoint.read_bytes()).hexdigest(),
                                 "schema": cp["version"], "candidates": len(cp["candidates"]),
                                 "staging_rejections": len(cp.get("staging_rejections", [])),
                                 "extraction_cursor": cp["next_chunk"], "coverage_cursor": cp["coverage_next_chunk"]}
    return results


def compare_candidates(current, previous):
    if current["source_fingerprint"] != previous["source_fingerprint"]:
        raise ValueError("Checkpoints concern different input bytes")

    def signatures(cp):
        facts = [fact for candidate in cp["candidates"] for fact in candidate.get("facts", [])]
        grounded = [(f["source_byte_offset"], f["evidence_quote"], f["statement"]) for f in facts
                    if f.get("source_byte_offset") is not None and f.get("evidence_quote") is not None]
        return {"source_spans": {(offset, quote) for offset, quote, _ in grounded},
                "statements_at_spans": set(grounded)}

    new, old = signatures(current), signatures(previous)
    return {k: {"previous": len(old[k]), "current": len(v), "shared": len(old[k] & v),
                "previous_only": len(old[k] - v), "current_only": len(v - old[k])} for k, v in new.items()}


def recorded_usage(directory, first, last):
    total = Counter()
    for number in range(first, last + 1):
        usage = read(directory / f"{number:05}.reply.json").get("usage", {})
        total["requests"] += 1
        total["receipts_with_usage"] += bool(usage)
        for key in ("prompt_tokens", "completion_tokens"):
            total[key] += usage.get(key, 0)
    return dict(total)


def request_overlap(directory, current_range, previous_range):
    """Count identical JSON request bodies, including model, grammar and inference settings."""
    def bodies(bounds):
        first, last = bounds
        for number in range(first, last + 1):
            body = read(directory / f"{number:05}.request.json")
            encoded = json.dumps(body, sort_keys=True, separators=(",", ":")).encode()
            messages = body.get("messages", [])
            instruction = messages[0].get("content", "") if messages else ""
            yield hashlib.sha256(encoded).digest(), " ".join(instruction.split()[:14])

    previous = {digest for digest, _ in bodies(previous_range)}
    current = list(bodies(current_range))
    repeated = Counter(instruction for digest, instruction in current if digest in previous)
    return {
        "requests_in_current_run": len(current),
        "requests_identical_to_a_previous_body": sum(repeated.values()),
        "duplicates_within_current_run": len(current) - len({digest for digest, _ in current}),
        "identical_by_instruction_prefix": dict(sorted(repeated.items())),
    }


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("manifest", type=Path)
    p.add_argument("--checkpoint", type=Path)
    p.add_argument("--against-checkpoint", type=Path, help="Compare candidate statements with their original byte witnesses")
    p.add_argument("--against", type=Path)
    p.add_argument("--masters", type=Path, nargs=2, metavar=("CURRENT", "PREVIOUS"),
                   help="Compare supported facts and evidence in two published master directories")
    p.add_argument("--recording", type=Path)
    p.add_argument("--request-range", nargs=2, type=int, metavar=("FIRST", "LAST"))
    p.add_argument("--previous-request-range", nargs=2, type=int, metavar=("FIRST", "LAST"),
                   help="Measure exact request reuse against a previous run in the same recording")
    args = p.parse_args()
    m = read(args.manifest)
    results = measure(m, args.checkpoint)
    if args.against:
        results["obligation_changes"] = compare(m, read(args.against))
    if args.against_checkpoint:
        if not args.checkpoint:
            p.error("--against-checkpoint requires --checkpoint")
        results["candidate_inventory_comparison"] = compare_candidates(read(args.checkpoint), read(args.against_checkpoint))
    if args.masters:
        results["supported_record_changes"] = supported_record_changes(*args.masters)
    if args.recording or args.request_range:
        if not (args.recording and args.request_range):
            p.error("--recording and --request-range must be supplied together")
        results["recorded_usage"] = recorded_usage(args.recording, *args.request_range)
    if args.previous_request_range:
        if not (args.recording and args.request_range):
            p.error("--previous-request-range requires --recording and --request-range")
        results["request_overlap"] = request_overlap(args.recording, args.request_range, args.previous_request_range)
    print(json.dumps(results, indent=2))
