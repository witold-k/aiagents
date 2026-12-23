#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Prepare bounded individual proposal retries from a completed grouped admission.

This qualification tool uses the grouped run's own decisions and source gaps.
It supplies ordinary provider replies to the regular CLI for independent review.
"""

import argparse
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path
from time import monotonic
from urllib.request import Request, urlopen


CONTEXT = "\n=== CONTEXT ===\n"


def read(path):
    return json.loads(path.read_bytes())


def write(path, value):
    atomic(path, (json.dumps(value, ensure_ascii=False, indent=2) + "\n").encode())


def atomic(path, data):
    pending = path.with_suffix(path.suffix + ".tmp")
    pending.write_bytes(data)
    pending.replace(path)


def receipt_reply(request):
    return request.with_name(request.name.replace(".request.", ".reply."))


def prompt(path):
    return read(path)["messages"][-1]["content"]


def settled_direction_rejections(requests, declarations):
    """Find failed wire interpretations actually made for a unique original occurrence."""
    failures = defaultdict(list)
    for path in sorted(requests.glob("*.request.json")):
        instruction, _, source = prompt(path).partition(CONTEXT)
        if not instruction.startswith("Which exact text token distinguishes the selected declared message"):
            continue
        try:
            context, _ = json.JSONDecoder().raw_decode(source)
            response = read(receipt_reply(path))["choices"][0]["message"]["content"]
            draft = json.loads(response)
        except (ValueError, KeyError, IndexError, TypeError):
            continue
        if not isinstance(draft, dict) or not isinstance(draft.get("sender"), str):
            continue
        if not draft["sender"] or draft.get("receiver") != draft["sender"]:
            continue
        owners = set().union(*(declarations.get(excerpt["text"], set())
                               for excerpt in context["excerpts"]))
        if len(owners) == 1:
            failures[next(iter(owners))].append(path.name)
    return failures


def reasons(projected, admission, direction, failed_wire):
    fields = projected.get("fields", [])
    gaps = admission["source_payload_gaps"]
    scopes = admission["scopes"]
    if not admission["operative"].get(direction):
        return ["waiting_for_operative_owner"]
    scope = "payload" if direction == "outgoing" else "response_payload"
    actions = []
    if not scopes[scope]["ready"]:
        named = set(gaps.get("named", []))
        if any(f["id"] in named and type(f.get("at")) is int for f in fields):
            actions.append("unresolved_named_binding")
        positions = [f["at"] for f in fields if type(f.get("at")) is int]
        if any(count > 1 for count in Counter(positions).values()):
            actions.append("competing_positional_bindings")
        unresolved = set(gaps.get("fragmented_properties", []))
        if any(f"position:{field.get('at')}:unit" in unresolved and not field.get("unit")
               for field in fields if type(field.get("at")) is int):
            actions.append("missing_continued_unit")
    if direction == "outgoing" and failed_wire and not scopes["wire"]["ready"]:
        actions.append("rejected_wire_direction")
    return actions


def plan(groups, archive, admitted):
    report = read(groups / "report.json")
    publication = read(admitted / "document/generated/manifest.json")["messages"]
    declarations = defaultdict(set)
    for call in report["calls"]:
        for item in call["owners"]:
            _, marker, payload = prompt(archive / item["original_request"]).partition(CONTEXT)
            if not marker:
                raise ValueError(f"No numbered source for {item['original_request']}")
            for declaration in json.loads(payload).get("selected_declaration", []):
                declarations[declaration].add(item["entity"])
    rejected = settled_direction_rejections(admitted / "receipts", declarations)
    outcomes = []
    for call in report["calls"]:
        for owner in call["owners"]:
            subject = owner["entity"]
            row = {**owner, "group_issues": call["issues"][subject],
                   "group_finish_reason": call["finish_reason"]}
            if subject not in call["projected"]:
                row.update(state="ordinary_transport_fallback", reasons=[])
            elif subject not in publication:
                row.update(state="waiting_for_operative_owner", reasons=[])
            else:
                needed = reasons(call["projected"][subject], publication[subject], owner["direction"],
                                 rejected.get(subject))
                scope = "payload" if owner["direction"] == "outgoing" else "response_payload"
                if needed == ["waiting_for_operative_owner"]:
                    state = "waiting_for_operative_owner"
                elif needed:
                    state = "individual_follow_up"
                elif publication[subject]["scopes"][scope]["ready"]:
                    state = "complete_supported"
                else:
                    state = "unresolved_no_distinct_follow_up"
                row.update(state=state, reasons=needed, rejected_wire_requests=rejected.get(subject, []))
            outcomes.append(row)
    return outcomes


def retry_key(row, request_digest):
    return row["entity"], row["direction"], tuple(row["reasons"]), request_digest


def previous_retries(previous):
    if previous is None:
        return {}
    plan_data = read(previous / "plan.json")
    requests = plan_data["selected_request_sha256"]
    results = {}
    for row in plan_data["outcomes"]:
        name = row["original_request"]
        if row["state"] == "individual_follow_up" and name in requests:
            request = previous / "supplied-receipts" / name
            if request.is_file() and receipt_reply(request).is_file():
                results[retry_key(row, requests[name])] = request
    return results


def execute(output, outcomes, originals, reuse=None, endpoint=None, previous=None):
    selected = {}
    affected = {}
    for row in outcomes:
        if row["state"] != "individual_follow_up":
            continue
        name = row["original_request"]
        if name in selected:
            raise ValueError(f"The same individual request was assigned to two owners: {name}")
        selected[name] = hashlib.sha256((originals / name).read_bytes()).hexdigest()
        affected[name] = row
    output.mkdir(exist_ok=True)
    indexed = output / "plan.json"
    plan_data = {"outcomes": outcomes, "selected_request_sha256": selected}
    if indexed.exists() and read(indexed) != plan_data:
        raise ValueError("The continuation input changed. Start a separate experiment.")
    if not indexed.exists():
        write(indexed, plan_data)
    fallback = output / "supplied-receipts"
    fallback.mkdir(exist_ok=True)
    prior = previous_retries(previous)
    calls = []
    for name in sorted(selected):
        source = originals / name
        request = fallback / name
        data = source.read_bytes()
        if not request.exists():
            atomic(request, data)
        if request.read_bytes() != data:
            raise ValueError(f"Saved request changed at {name}")
        response = receipt_reply(request)
        origin = "retained_individual_retry"
        start = monotonic()
        if not response.exists():
            saved = prior.get(retry_key(affected[name], selected[name]))
            if saved is not None:
                origin = "retained_dependency_retry"
            elif reuse is not None:
                saved = reuse / name
                origin = "recorded_individual_retry"
            if saved is not None:
                if read(saved) != read(request):
                    raise ValueError(f"Original single-message request differs at {name}")
                body = receipt_reply(saved).read_bytes()
            elif endpoint:
                with urlopen(Request(endpoint, data, {"Content-Type": "application/json"}), timeout=240) as stream:
                    body = stream.read()
                origin = "live_individual_retry"
            else:
                raise ValueError("A source of individual replies is required")
            reply = json.loads(body)
            if not isinstance(reply, dict) or not reply.get("choices"):
                raise ValueError(f"Provider returned no completion for {name}")
            atomic(response, body)
        reply = read(response)
        calls.append(dict(request=name, origin=origin, elapsed=monotonic() - start,
                          usage=reply.get("usage"), finish_reason=(reply.get("choices") or [{}])[0].get("finish_reason")))
    write(output / "report.json", dict(calls=calls, dispositions=Counter(row["state"] for row in outcomes)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("groups", "originals", "admitted", "output"):
        parser.add_argument(key, type=Path)
    parser.add_argument("--previous", type=Path, help="Reuse completed retries whose scoped input is identical")
    provider = parser.add_mutually_exclusive_group(required=True)
    provider.add_argument("--reuse", type=Path)
    provider.add_argument("--endpoint")
    args = parser.parse_args()
    execute(args.output, plan(args.groups, args.originals, args.admitted), args.originals,
            reuse=args.reuse, endpoint=args.endpoint, previous=args.previous)
