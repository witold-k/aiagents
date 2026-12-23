#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Join declaration, review, shared syntax and published scope witnesses by original owner."""
import argparse
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path

from replay_completion_responses import sha
from semantic_loss_ledger import Archive
from semantic_recovery_metrics import read, recorded_usage

FRAME = "message_semantic:document_framing"
SYNTAX = "message_semantic:document_text_wire"
PROFILES = ("payload", "response_payload", "text_frame_codec", "text_frame_encoder", "wire")


def trace(run, receipt_dir=None):
    document = run / "document"
    source, = document.glob("*.md")
    data = source.read_bytes()
    checkpoint, = document.glob("*.checkpoint.json")
    cp = read(checkpoint)
    report = read(document / "generated/manifest.json")
    master = document / (source.stem + "_messages-json-ir")
    index = read(master / "manifest.json")
    ir = read(master / index["semantic_ir"])
    assert data == read(master / index["source"]).encode()
    assert ir["document"]["source_fingerprint"] == report["source_fingerprint"]
    nodes = {n["id"]: n for n in ir["graph"]["nodes"]}
    records = ir["message_semantics"]
    attempts = cp.get("message_completion_attempts", {})
    complete = report.get("completion") or {}
    witnesses = {}
    plan_file = run / "audit.json.source-plan.json"
    occurrences = defaultdict(list)
    if plan_file.is_file():
        for row in read(plan_file)["source_occurrences"]:
            for entity in row["matched_entities"]:
                occurrences[entity].append({
                    k: row[k] for k in ("source", "matched_entities", "reason", "outcome")
                })
    declarations = defaultdict(list)
    for declaration in cp.get("original_message_declarations", []):
        declarations[declaration["name"]["offset"]].append(declaration)
    if receipt_dir is None:
        receipt_dir = next((run / d for d in ("receipts", "responses") if (run / d).is_dir()), None)
    archive = Archive(receipt_dir) if receipt_dir else None
    references = {}
    receipt_index = {}

    def turns_citing(evidence):
        if not archive:
            return None
        if evidence not in references:
            quote = nodes[evidence]["quote"]
            references[evidence] = []
            for number in archive.numbers:
                turn = archive.turn(number)
                if any(quote in passage for passage in turn["passages"]):
                    references[evidence].append(number)
                    receipt_index[number] = {k: turn[k] for k in (
                        "instruction", "request_sha256", "reply_sha256", "reply_id"
                    )}
        return references[evidence]

    def witness(evidence):
        node = nodes[evidence]
        if node["kind"] == "evidence":
            start, end = node["span"]["start"], node["span"]["end"]
            raw = data[start:end]
            assert raw.decode() == node["quote"], evidence
            witnesses[evidence] = hashlib.sha256(raw).hexdigest()

    def record(key):
        value = records.get(key)
        if value:
            for evidence in value["evidence"]:
                witness(evidence)
        return value

    def supports(record, kind):
        finding = (record or {}).get("finding", {})
        return (finding.get("status") in ("reviewed", "model_supported", "structural")
                and finding.get("fact", {}).get("kind") == kind)

    shared = {key: record(key) for key in (FRAME, SYNTAX)}
    earliest = Counter()
    statuses = {name: Counter() for name in PROFILES}
    owners = {}
    for owner, row in report["messages"].items():
        projection = ir["message_index"][owner]
        scopes = row["scopes"]
        for name in PROFILES:
            statuses[name][scopes[name]["status"]] += 1
        subject = "message_semantic:" + owner
        key = subject + ":text_wire_use"
        target = "wire:codec:" + owner
        roots = {id_: rec for id_ in (subject + ":operative", subject + ":payload_contract", key)
                 if (rec := record(id_)) is not None}
        state = scopes["text_frame_codec"]["status"]
        source_turns = {}
        original_declarations = []
        for decl in row["declarations"]:
            for alt in nodes[decl]["alternatives"]:
                witness(alt["name_evidence"])
                evidence = alt["declaration_evidence"]
                witness(evidence)
                source_turns[evidence] = turns_citing(evidence)
                offset = nodes[alt["name_evidence"]]["span"]["start"]
                original_declarations.extend(declarations.get(offset, []))
        selector = row.get("discriminator_assessment") or {}
        for evidence in (selector.get("header_evidence"), selector.get("proposal", {}).get("evidence")):
            if evidence:
                witness(evidence)
        if state == "not_applicable":
            cause = "excluded_text_scope"
        elif not scopes["payload"]["ready"]:
            cause = "incomplete_outgoing_payload"
        elif scopes["text_frame_codec"].get("independent_verification") == "verified":
            cause = "verified_text_codec"
        elif scopes["text_frame_encoder"].get("independent_verification") == "verified":
            cause = "verified_outgoing_encoder"
        elif not supports(shared[SYNTAX], "text_wire_syntax") and key not in roots:
            cause = ("no_admitted_shared_syntax" if supports(shared[FRAME], "framing")
                     else "no_admitted_full_shared_framing")
        elif not supports(roots.get(key), "text_wire_use"):
            cause = "no_admitted_local_binding"
        else:
            cause = "see_scope_requirements"
        earliest[cause] += 1
        owners[owner] = {
            "names": row["names"], "operative": row["operative"], "observed_boundary": cause,
            "declarations": {k: nodes[k] for k in row["declarations"]},
            "declaration_roles": row["declaration_roles"], "staged": projection.get("candidates", []),
            "assertions": projection.get("assertions", []), "selector": row["discriminator_assessment"],
            "canonical_wire_identity": row["canonical_wire_identity"], "namespace": row["wire_selector_namespace"],
            "shared_selector_peers": row["shared_selector_peers"], "same_spelling_peers": row["same_spelling_peers"],
            "original_catalogue": original_declarations,
            "inventory_occurrences": occurrences[owner] if plan_file.is_file() else None,
            "full_declaration_in_recorded_context": source_turns,
            "staging_and_review": {k: nodes[k] for k in projection.get("candidates", []) + projection.get("assertions", [])},
            "source_records": roots, "binding_attempt": attempts.get(target),
            "scopes": {name: {k: scopes[name].get(k) for k in
                              ("status", "primary_blocker", "requirements", "independent_verification")}
                       for name in PROFILES},
        }
    usage = None
    if receipt_dir:
        numbers = sorted(int(p.name.split(".")[0]) for p in receipt_dir.glob("*.reply.json"))
        if numbers:
            assert numbers == list(range(1, numbers[-1] + 1))
            usage = recorded_usage(receipt_dir, 1, numbers[-1])
    raw_ir = run / "audit.json.semantic-ir.json"
    files = {"source": sha(source), "checkpoint": sha(checkpoint), "master_manifest": sha(master / "manifest.json"),
             "published_ir": sha(master / index["semantic_ir"]), "generated_manifest": sha(document / "generated/manifest.json"),
             "raw_ir": sha(raw_ir) if raw_ir.is_file() else None}
    frame = shared[FRAME]
    frame_turns = {e: turns_citing(e) for e in frame["evidence"]} if frame else {}
    return dict(receipt_index=receipt_index, full_framing_evidence_in_recorded_context=frame_turns,
                files=files, checkpoint_schema=cp["version"], ir_schema=ir["schema_version"],
                original_declarations=len(cp.get("original_message_declarations", [])),
                rejections=cp.get("staging_rejections", []), scopes_by_status=statuses,
                counts=report["counts"], coverage={k:v for k,v in report["catalogue"].items() if isinstance(v,int)},
                shared_records=shared, shared_attempts={k:attempts.get(k) for k in ("document","wire:document")},
                termination=complete.get("termination"), formalization=complete.get("formalization"),
                measured_stage_calls=complete.get("calls_by_stage"), model=complete.get("model"),
                receipt_usage=usage, boundaries=earliest, owners=owners, witness_sha256=witnesses)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--receipts", type=Path, help="Exact response archive used by a strict replay")
    args = parser.parse_args()
    args.output.write_text(json.dumps(trace(args.run, args.receipts), indent=2, sort_keys=True) + "\n")
