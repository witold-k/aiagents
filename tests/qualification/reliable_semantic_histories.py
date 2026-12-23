#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Verify extractor-produced starting states and replay the recorded candidate continuations."""
import argparse
import hashlib
import json
import shutil
from pathlib import Path
import tarfile

from obligation_typed_api import qualify as check_consumer
from replay_completion_responses import replay

FIXTURES = Path(__file__).parent / "fixtures"
SOURCE = "03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81"
EVENT_IDS = ["azimuth_negative", "elevation_positive", "azimuth_positive", "elevation_negative"]
SCOPES = {"A", "E", "F", "G", "K", "M", "S", "a", "B", "P", "c"}


def read(path):
    return json.loads(path.read_bytes())


def extract(archive, directory):
    directory.mkdir()
    with tarfile.open(archive, "r:xz") as tar:
        assert all(m.isfile() and not Path(m.name).is_absolute() and ".." not in Path(m.name).parts
                   for m in tar.getmembers())
        tar.extractall(directory, filter="data")
    sums = {}
    for line in (directory / "SHA256SUMS").read_text().splitlines():
        digest, member = line.split("  ", 1)
        sums[member] = digest
    assert sums == {str(p.relative_to(directory)): hashlib.sha256(p.read_bytes()).hexdigest()
                    for p in directory.rglob("*") if p.is_file() and p.name != "SHA256SUMS"}


def facts(records, kind):
    return {k: v["finding"]["fact"] for k, v in records.items()
            if v["finding"].get("fact", {}).get("kind") == kind}


def degraded(directory, legacy=False):
    source, = directory.glob("*.md")
    checkpoint, = directory.glob("*v10.checkpoint.json")
    assert hashlib.sha256(source.read_bytes()).hexdigest() == SOURCE
    data = read(checkpoint)
    assert (data["version"], data["next_chunk"], data["coverage_next_chunk"],
            data["source_fingerprint"]) == (36, 23, 23, "caff48f3efbfad3b")
    reviews = data["message_formalization_reviews"]
    decisions = data["message_completion_attempts"]
    assert decisions["indexed_binding:entity:67679:rx"]["outcome"]["status"] == "admitted"
    for entity, prefix in [("entity:67679", "tx"), ("entity:80403", "rx"), ("entity:80403", "tx")]:
        assert decisions[f"indexed_binding:{entity}:{prefix}"]["outcome"] == {
            "status": "exhausted", "reason": "independent_payload_review_rejected"}
    reason = "concrete_indexed_key_needs_reconciliation" if legacy else "invalid_response_schema"
    assert decisions["indexed_value:entity:67679:rx"]["outcome"]["reason"] == reason
    b = facts(reviews["entity:67679"]["records"], "parameter").values()
    assert {f["binding"]["index"] for f in b if f["binding"]["kind"] == "position"} == {0, 1}
    assert {f["binding"]["name"] for f in b if f["binding"]["kind"] == "key"} == {
        "rx2", "rx3", "rx4", "tx2", "tx3", "tx4"}
    p = list(facts(reviews["entity:80403"]["records"], "parameter").values())
    assert len(p) == 1 and p[0]["binding"] == {"kind": "key", "name": "tx2", "separator": "="}
    c = reviews["entity:91782"]["records"]
    assert not facts(c, "payload_contract")
    fields = facts(c, "parameter")
    by_position = sorted(fields.items(), key=lambda item: item[1]["binding"]["index"])
    assert [k.rsplit(":", 1)[1] for k, _ in by_position] == EVENT_IDS
    for _, field in by_position:
        assert field["presence"]["kind"] == "optional" and field["unit"] == "degrees"
        assert field["value"] == {"kind": "logical_decimal"}
    return source


def review_history(document, original, legacy):
    old = read(next(original.glob("*v10.checkpoint.json")))
    current = read(next(document.glob("*v10.checkpoint.json")))
    for key in ("version", "source_fingerprint", "next_chunk", "coverage_next_chunk", "candidates"):
        assert old[key] == current[key], f"Continuation changed extraction property {key}"
    for owner in ("entity:67679", "entity:80403"):
        previous = old["message_formalization_reviews"][owner]["records"]
        preserved = [r["records"] for k, r in current["message_formalization_reviews"].items()
                     if k.startswith(f"superseded_automatic_review:{owner}:")]
        for key, fact in facts(previous, "parameter").items():
            if fact["binding"]["kind"] == "key":
                assert any(r.get(key) == previous[key] for r in preserved), key
    for task in ("indexed_binding:entity:67679:tx", "indexed_binding:entity:80403:rx",
                 "indexed_binding:entity:80403:tx", "indexed_value:entity:67679:rx"):
        previous = old["message_completion_attempts"][task]
        attempt = current["message_completion_attempts"][task]
        decisions = [attempt, *attempt.get("previous_decisions", {}).values()]
        assert any(d["outcome"] == previous["outcome"] and d["fingerprint"] == previous["fingerprint"]
                   for d in decisions), task
    if legacy:
        assert old["message_completion_attempts"]["indexed_value:entity:67679:rx"]["outcome"]["reason"] == (
            "concrete_indexed_key_needs_reconciliation")


def recovery_fields(document, event_ids):
    master, = document.glob("*-json-ir")
    index = read(master / "manifest.json")
    source = read(master / index["source"]).encode()
    assert hashlib.sha256(source).hexdigest() == SOURCE
    records = read(master / index["semantic_ir"])["message_semantics"]
    report = read(document / "generated/manifest.json")
    subjects = {name: "message_semantic:" + id for id, row in report["messages"].items()
                for name in row.get("names") or []}
    verified = {name for row in report["messages"].values()
                if row["scopes"]["text_frame_codec"].get("independent_verification") == "verified"
                for name in row["names"]}
    assert SCOPES <= verified and report["counts"]["failed_verification_scopes"] == 0

    def owned(name, kind):
        return {k: f for k, f in facts(records, kind).items() if k.startswith(subjects[name] + ":")}

    def witnesses(id):
        excerpts = []
        for ref in records[id]["evidence"]:
            tag, start, end = ref.split(":")
            assert tag == "evidence" and 0 <= int(start) < int(end) <= len(source)
            excerpts.append(source[int(start):int(end)].decode())
        return " ".join(excerpts)

    (syntax_id, syntax), = facts(records, "text_wire_syntax").items()
    assert syntax["short"] == "continue_without_value" and syntax["tail"] == "ignore"
    receive_evidence = witnesses(syntax_id)
    assert "too few parameters" in receive_evidence and "required to ignore extra parameters" in receive_evidence

    for name in ["B", "P"]:
        fields = owned(name, "parameter")
        positions, prefixes = set(), set()
        for id, field in fields.items():
            binding = field["binding"]
            if binding["kind"] == "position":
                positions.add(binding["index"])
                assert field["presence"]["kind"] == "required"
            else:
                assert binding["kind"] == "indexed_key" and binding["separator"] == "="
                assert binding["domain"] == {"minimum": 2, "maximum": None}
                assert field["presence"]["kind"] == "optional"
                prefixes.add(binding["prefix"])
                quote = witnesses(id)
                assert ("no maximum number" in quote.lower() if name == "B" else "No upper limit" in quote)
            if name == "B":
                assert field["value"] == {"kind": "logical_decimal"} and field["unit"] == "MHz"
            else:
                assert field["value"] == {"kind": "canonical_enumeration", "values": ["H", "L", "R", "V"]}
        assert (positions, prefixes, len(fields)) == ({0, 1}, {"rx", "tx"}, 4)
        cardinality, = owned(name, "open_cardinality").values()
        assert cardinality["minimum"] == 2

    assert any(r.get("relation") == "uses_configuration_of" and r["to"] == subjects["B"]
               for r in owned("P", "relationship").values())
    fields = owned("c", "parameter")
    assert len(fields) == 5
    times = owned("c", "time_quantity")
    assert len(times) == 4
    for index, suffix in enumerate(event_ids):
        key = subjects["c"] + ":" + suffix
        field = fields[key]
        assert field["binding"] == {"kind": "position", "index": index}
        assert field["presence"]["kind"] == "required" and field["unit"] is None
        assert field["value"] == {"kind": "logical_decimal"}
        id, = [id for id, q in times.items() if q["parameter"] == key and q["epoch_based"]
               and q["source_reference"] == "UTC or GPS epochal"]
        text = witnesses(id)
        assert "UTC or GPS epochal" in text
        assert ["float1 -AZ", "float2 +EL", "float3 +AZ", "float4 -EL"][index] in text
    rate, = [f for f in fields.values() if f["binding"].get("index") == 4]
    assert (rate["value"], rate["unit"], rate["presence"], rate["default"]) == (
        {"kind": "logical_integer"}, "Hertz", {"kind": "optional"}, {"kind": "integer", "value": 0})
    rate_id, = [id for id, f in fields.items() if f["binding"].get("index") == 4]
    rate_source = witnesses(rate_id)
    assert "int reporting rate in Hertz" in rate_source and 'Default "c" message rate is zero' in rate_source
    count, = owned("c", "cardinality").values()
    assert (count["minimum"], count["maximum"]) == (4, 5)
    operand, = owned("a", "parameter").items()
    id, interval = operand
    assert (interval["binding"], interval["value"], interval["presence"], interval["unit"]) == (
        {"kind": "position", "index": 0}, {"kind": "logical_integer"}, {"kind": "required"}, "seconds")
    assert "int repeat interval, seconds" in witnesses(id)
    meanings, = owned("M", "enumeration_meanings").items()
    id, meaning = meanings
    assert meaning["labels"] == {"0": "unmuted", "1": "muted"}
    assert "unmuted" in witnesses(id).lower() and "muted" in witnesses(id).lower()
    return sorted(verified)


def recovered(document):
    verified = recovery_fields(document, EVENT_IDS)
    check_consumer(document / "generated")
    return verified


def interrupted_continuation(tool, output, seven):
    source = degraded(output / "initial/seven/input")
    receipts = output / "continuations"
    instructions = read(receipts / "interruption.json")
    interrupted, resumed = output / "interrupted", output / "resumed"
    assert replay(tool, source, receipts / "seven", interrupted, 1, instructions["cut_after"],
                  seven["cache_model"], provider_name=seven["provider"], interrupt_at_end=True)
    partial = interrupted / "document"
    early = read(partial / "generated/manifest.json")
    assert early["counts"]["independently_verified_scopes"] == instructions["interrupted_scopes"]
    assert early["counts"]["failed_verification_scopes"] == 0
    before = read(next(source.parent.glob("*v10.checkpoint.json")))
    saved = read(next(partial.glob("*v10.checkpoint.json")))
    assert before["candidates"] == saved["candidates"] and saved["next_chunk"] == saved["coverage_next_chunk"] == 23
    sequence = output / "resumption-receipts"
    sequence.mkdir()
    for i, reference in enumerate(instructions["resume_order"], 1):
        for suffix in ("request.json", "reply.json"):
            path = (receipts / f"{reference}.{suffix}").resolve()
            assert path.is_relative_to(receipts) and path.is_file()
            shutil.copyfile(path, sequence / f"{i:05}.{suffix}")
    assert replay(tool, partial / source.name, sequence, resumed, 1, len(instructions["resume_order"]),
                  seven["cache_model"], provider_name=seven["provider"], audit_cache_from=interrupted)
    reference = output / "seven/document"
    for doc in (reference, resumed / "document"):
        master, = doc.glob("*-json-ir")
        idx = read(master / "manifest.json")
        graph = (master / idx["semantic_ir"]).read_bytes()
        batch = read(doc / "generated/manifest.json")
        lib = doc / "generated" / batch["cargo_crate"]["path"]
        inventory = {p.relative_to(lib): p.read_bytes() for p in lib.rglob("*") if p.is_file()}
        if doc == reference:
            expected_graph, expected_inventory = graph, inventory
        else:
            assert (graph, inventory) == (expected_graph, expected_inventory)
            assert batch["counts"]["independently_verified_scopes"] == seven["scope_count"]
    print("Provider interruption preserved nine verified scopes. Resumption reproduced the uninterrupted IR and crate.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir()
    extract(FIXTURES / "reliable-semantic-histories.tar.xz", output / "initial")
    extract(FIXTURES / "legacy-indexed-member-history.tar.xz", output / "legacy-input")
    extract(FIXTURES / "reliable-semantic-continuations.tar.xz", output / "continuations")
    histories = read(output / "continuations/runs.json")
    for label, recorded in histories.items():
        initial = (output / "legacy-input") if label == "legacy" else (output / "initial" / label)
        source = degraded(initial / "input", label == "legacy")
        dest = output / label
        cp, = source.parent.glob("*v10.checkpoint.json")
        assert hashlib.sha256(cp.read_bytes()).hexdigest() == recorded["input_checkpoint_sha256"]
        assert recorded["source_sha256"] == SOURCE
        assert replay(args.binary.resolve(), source, output / "continuations" / label, dest, 1,
                      recorded["count"], recorded["cache_model"], provider_name=recorded["provider"]), label
        review_history(dest / "document", source.parent, label == "legacy")
        report = read(dest / "document/generated/manifest.json")
        assert report["counts"]["independently_verified_scopes"] == recorded["scope_count"]
        print(label, recovered(dest / "document"))
    interrupted_continuation(args.binary.resolve(), output, histories["seven"])
