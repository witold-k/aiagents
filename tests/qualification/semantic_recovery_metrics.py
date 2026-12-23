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


def load_master(directory):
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
    return source.encode(), member("semantic_ir")


def supported_record_changes(master, previous):
    def records(directory):
        source, ir = load_master(directory)
        supported = {k: v for k, v in ir.get("message_semantics", {}).items()
                     if v["finding"]["status"] in ("reviewed", "model_supported", "structural")}
        return hashlib.sha256(source).hexdigest(), supported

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


def continuation_delta(current_report, previous_report, current_master, previous_master):
    before_source, before_ir = load_master(previous_master)
    after_source, after_ir = load_master(current_master)
    if before_source != after_source:
        raise ValueError("Cannot compare different original source bytes")

    def collect(report, ir):
        if report["source_fingerprint"] != ir["document"]["source_fingerprint"]:
            raise ValueError("Generation manifest and master refer to different source bytes")
        contracts = {}
        for owner, row in report["messages"].items():
            for scope_name in ("payload", "response_payload"):
                scope = row["scopes"][scope_name]
                direction = scope["direction"]
                subject = "message_semantic:" + ("response:" if direction == "response" else "") + owner
                contracts[owner, direction] = {
                    "names": row["names"], "ready": scope["ready"], "status": scope["status"],
                    "operative": row["operative"][direction], "blockers": scope["blockers"],
                    "declaration_roles": row["declaration_roles"], "subject": subject,
                }
        counted = sum(c["ready"] for c in contracts.values())
        if counted != report["counts"]["complete_directional_payload_contracts"]:
            raise ValueError("Directional readiness does not reconcile with the manifest count")

        completion = report.get("completion")
        if completion is None:
            return contracts, None
        outcomes = completion["message_outcomes"]
        statuses = Counter(status for row in outcomes.values() for status in row["operative_requirements"].values())
        if statuses != completion["termination"]["operative_requirements_by_status"]:
            raise ValueError("Per-entity requirements do not reconcile with the completion report")
        return contracts, outcomes

    before_contracts, before_outcomes = collect(previous_report, before_ir)
    after_contracts, after_outcomes = collect(current_report, after_ir)
    before_records, after_records = (ir.get("message_semantics", {}) for ir in (before_ir, after_ir))

    def ids_with_prefix(records, subject):
        return {key for key in records if key == subject or key.startswith(subject + ":")}

    def dependencies(records, roots):
        seen = set()
        pending = list(roots)
        while pending:
            key = pending.pop()
            if key in records and key not in seen:
                seen.add(key)
                pending.extend(records[key].get("requires", []))
        return seen

    contract_changes, retained_contract_changes = [], []
    for owner, direction in sorted(before_contracts.keys() | after_contracts.keys()):
        key = owner, direction
        before, after = before_contracts.get(key), after_contracts.get(key)
        ready_before, ready_after = bool(before and before["ready"]), bool(after and after["ready"])
        if not (ready_before or ready_after):
            continue
        subject = (before or after)["subject"]
        if ready_before and ready_after:
            roots = [subject + ":payload_contract"]
            record_ids = dependencies(before_records, roots) | dependencies(after_records, roots)
            changed = sorted(key for key in record_ids if before_records.get(key) != after_records.get(key))
            if changed:
                retained_contract_changes.append({"owner": owner, "direction": direction, "before": before,
                                                  "after": after, "record_ids": changed})
            continue
        record_ids = ids_with_prefix(before_records, subject) | ids_with_prefix(after_records, subject)
        contract_changes.append({
            "owner": owner, "direction": direction, "before": before, "after": after,
            "record_ids": sorted(record_ids),
        })

    requirement_changes = None
    if before_outcomes is not None and after_outcomes is not None:
        requirement_changes = []
        for owner in sorted(before_outcomes.keys() | after_outcomes.keys()):
            before, after = before_outcomes.get(owner, {}), after_outcomes.get(owner, {})
            old_req, new_req = (row.get("operative_requirements", {}) for row in (before, after))
            changes = {key: {"before": old_req.get(key), "after": new_req.get(key)}
                       for key in sorted(old_req.keys() | new_req.keys()) if old_req.get(key) != new_req.get(key)}
            if changes or before.get("primary_blocker") != after.get("primary_blocker"):
                requirement_changes.append({
                    "owner": owner, "requirements": changes,
                    "before": {k: before.get(k) for k in ("declaration_authority_gap", "primary_blocker", "source_declarations")},
                    "after": {k: after.get(k) for k in ("declaration_authority_gap", "primary_blocker", "source_declarations")},
                })

    relevant = {key for change in (*contract_changes, *retained_contract_changes) for key in change["record_ids"]}
    for change in requirement_changes or []:
        for subject in ("message_semantic:" + change["owner"], "message_semantic:response:" + change["owner"]):
            relevant |= ids_with_prefix(before_records, subject) | ids_with_prefix(after_records, subject)
    all_records = before_records.keys() | after_records.keys()
    relevant |= {key for key in all_records if before_records.get(key) != after_records.get(key)}
    relevant |= dependencies(before_records, relevant) | dependencies(after_records, relevant)
    records = {key: {"before": before_records.get(key), "after": after_records.get(key)} for key in sorted(relevant)}
    declaration_ids = {declaration for change in (*contract_changes, *retained_contract_changes) for side in ("before", "after")
                       for declaration in ((change[side] or {}).get("declaration_roles") or {})}
    declaration_ids |= {declaration for change in requirement_changes or [] for side in ("before", "after")
                        for declaration in (change[side]["source_declarations"] or [])}
    declarations = defaultdict(dict)
    witnesses = {}
    for ir, side in ((before_ir, "before"), (after_ir, "after")):
        refs = {ref for pair in records.values() for ref in (pair[side] or {}).get("evidence", [])}
        nodes = {node["id"]: node for node in ir["graph"]["nodes"]}
        for key in sorted(declaration_ids & nodes.keys()):
            declaration = nodes[key]
            declarations[key][side] = declaration
            for alternative in declaration["alternatives"]:
                refs.update(alternative[k] for k in ("name_evidence", "declaration_evidence"))
        for ref in sorted(refs):
            node = nodes[ref]
            start, end = (node["span"][k] for k in ("start", "end"))
            quote = node["quote"]
            if not 0 <= start < end <= len(before_source) or quote.encode() != before_source[start:end]:
                raise ValueError(f"Witness {node['id']} does not match the original source bytes")
            witnesses[node["id"]] = {"start": start, "end": end, "quote": quote}

    return {"source_sha256": hashlib.sha256(before_source).hexdigest(),
            "directional_readiness_changes": contract_changes,
            "retained_ready_contract_record_changes": retained_contract_changes,
            "operative_requirement_changes": requirement_changes,
            "records": records, "source_declarations": dict(sorted(declarations.items())),
            "original_witnesses": witnesses}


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


def source_accounting(manifest, plan):
    """Measure the union of original byte spans, counting overlaps only once."""
    doc = plan["document"]
    if (doc["source_fingerprint"] != manifest["source_fingerprint"]
            or plan["coordinate_space"] != "original_source_utf8_bytes"):
        raise ValueError("Source plan and generation manifest must identify the same original document")
    size = doc["source_bytes"]

    def byte_count(spans):
        total = end = 0
        for start, stop in sorted((s["start"], s["end"]) for s in spans):
            if not 0 <= start < stop <= size:
                raise ValueError(f"Invalid source range [{start}, {stop}) for {size} bytes")
            total += max(0, stop - max(start, end))
            end = max(end, stop)
        return total

    rows = [item["source"] for item in plan["source_occurrences"]]
    return {
        "source_bytes": size,
        "original_occurrences": len(rows),
        "direct_occurrence_region_bytes": byte_count(row["region"] for row in rows),
        "regions_plus_owned_continuations_bytes": byte_count(
            span for row in rows for span in (row["region"], *row["continuation"])),
        "unclassified_table_count": len(plan["unclassified_tables"]),
        "unclassified_table_bytes": byte_count(plan["unclassified_tables"]),
    }


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--source-plan", type=Path, help="Measure the original byte ranges in a matching source-plan audit")
    p.add_argument("manifest", type=Path)
    p.add_argument("--checkpoint", type=Path)
    p.add_argument("--against-checkpoint", type=Path, help="Compare candidate statements with their original byte witnesses")
    p.add_argument("--against", type=Path)
    p.add_argument("--masters", type=Path, nargs=2, metavar=("CURRENT", "PREVIOUS"),
                   help="Compare supported facts and evidence in two published master directories")
    p.add_argument("--continuation-delta", action="store_true",
                   help="Include per-owner readiness, requirement, semantic record and original witness changes")
    p.add_argument("--recording", type=Path)
    p.add_argument("--request-range", nargs=2, type=int, metavar=("FIRST", "LAST"))
    p.add_argument("--previous-request-range", nargs=2, type=int, metavar=("FIRST", "LAST"),
                   help="Measure exact request reuse against a previous run in the same recording")
    args = p.parse_args()
    m = read(args.manifest)
    results = measure(m, args.checkpoint)
    if args.source_plan:
        results["source_accounting"] = source_accounting(m, read(args.source_plan))
    if args.against:
        results["obligation_changes"] = compare(m, read(args.against))
    if args.against_checkpoint:
        if not args.checkpoint:
            p.error("--against-checkpoint requires --checkpoint")
        results["candidate_inventory_comparison"] = compare_candidates(read(args.checkpoint), read(args.against_checkpoint))
    if args.masters:
        results["supported_record_changes"] = supported_record_changes(*args.masters)
    if args.continuation_delta:
        if not (args.against and args.masters):
            p.error("--continuation-delta requires --against and --masters")
        results["continuation_delta"] = continuation_delta(m, read(args.against), *args.masters)
    if args.recording or args.request_range:
        if not (args.recording and args.request_range):
            p.error("--recording and --request-range must be supplied together")
        results["recorded_usage"] = recorded_usage(args.recording, *args.request_range)
    if args.previous_request_range:
        if not (args.recording and args.request_range):
            p.error("--previous-request-range requires --recording and --request-range")
        results["request_overlap"] = request_overlap(args.recording, args.request_range, args.previous_request_range)
    print(json.dumps(results, indent=2))
