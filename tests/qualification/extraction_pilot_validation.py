#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Send a witnessed pilot omission proposal through both real IR validators on isolated files."""
import argparse
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import re
import subprocess

from extraction_matrix import parse_claims
from extraction_pilot import GOLD


def read(path):
    return json.loads(path.read_bytes())


def proposal(source, bounds, claim, owner):
    quote = claim["quote"].encode()
    prepared = []
    for a, b in bounds:
        for row in re.finditer(rb"<tr\b[^>]*>(.*?)</tr>", source[a:b], re.S):
            start = a + row.start(1)
            cells = [(m[1], start + m.start(1), start + m.end(1))
                     for m in re.finditer(rb"<td\b[^>]*>(.*?)</td>", row[1], re.S)]
            for description, begin, end in cells:
                label = re.match(rb"[^()<>]+ \(([\w.-]+)\)", description)
                if not label or not quote or quote not in description:
                    continue
                key = label[1]
                for cell, x, y in cells:
                    if cell == key + b"=":
                        subject = "message_semantic:" + owner
                        record_id = subject + ":source_named_default:" + key.decode()
                        prepared.append((record_id, dict(
                            evidence=sorted([f"evidence:{begin}:{end}", f"evidence:{x}:{y}"]),
                            requires=[subject, subject + ":operative"],
                            finding=dict(status="structural", fact=dict(kind="named_omission_default",
                                         message=subject, key=key.decode(), spelling=claim["value"])))))
    record, = prepared
    return record


def pilot_claims(pilot, matrix, source):
    for line in (pilot / "calls.jsonl").read_text().splitlines():
        call = json.loads(line)
        if matrix:
            reviewed = next((row for row in call.get("claims", []) if (row["owner"], row["property"]) ==
                             ("H", "rolloff_default") and row["status"] == "correct_witnessed"), None)
            if reviewed is None:
                continue
            path = pilot / (call["label"] + "-structured.response.json")
            expected_digest = next(row["response_sha256"] for row in call["calls"] if row["phase"] == "structured")
            raw, = read(path)["choices"]
            claims, conforming = parse_claims(raw["message"]["content"], read(pilot / "inputs.json")["response_layout"])
            assert conforming
            claim, = [c for c in claims if (c["owner"], c["property"]) == ("H", "rolloff_default")]
            assert claim["value"] == reviewed["proposed"] and claim["evidence"] == reviewed["references"]
            anchor = "assumed to be " + claim["value"]
            assert any(anchor.encode() in source[a:b] for a, b in reviewed["owned_spans"])
            claim = {**claim, "quote": anchor}
            label = call["label"]
        else:
            if not any(t["owner"] == "H" and t["property"] == "rolloff_default" for t in call["requested"]):
                continue
            path = pilot / (call["call"] + ".response.json")
            raw, = read(path)["choices"]
            claim, = [x for x in json.loads(raw["message"]["content"])["claims"]
                      if (x["owner"], x["property"]) == ("H", "rolloff_default")]
            label, expected_digest = call["call"], call["raw_response_sha256"]
        assert hashlib.sha256(path.read_bytes()).hexdigest() == expected_digest
        yield label, expected_digest, claim


def run(pilot, document, control, candidate, out, matrix=False):
    out.mkdir()
    original, = document.glob("*.md")
    source = original.read_bytes()
    gold = read(GOLD)
    assert hashlib.sha256(source).hexdigest() == gold["source_sha256"]
    master, = document.glob("*-json-ir")
    manifest = read(master / "manifest.json")
    ir = read(master / manifest["semantic_ir"])
    name = "H"
    owner, = [k for k, v in read(document / "generated/manifest.json")["messages"].items()
              if v["names"] == [name] and v["operative"]["outgoing"]]
    proposals, receipts = {}, []
    if matrix:
        assert read(pilot / "inputs.json")["source_sha256"] == gold["source_sha256"]
    for label, raw_response, claim in pilot_claims(pilot, matrix, source):
        record_id, record = proposal(source, gold["cases"][name]["regions"], claim, owner)
        digest = hashlib.sha256(json.dumps(record, sort_keys=True).encode()).hexdigest()
        proposals[digest] = record
        receipts.append(dict(call=label, raw_response=raw_response, proposal=digest))
    assert receipts and len(proposals) == 1
    if not matrix:
        assert len(receipts) == 3
    record, = proposals.values()
    assert record_id not in ir["message_semantics"]
    outcomes = {}

    def validate(label, tool, identifier, data, expected):
        isolated = deepcopy(ir)
        isolated["message_semantics"][identifier] = data
        path = out / (label + ".json")
        path.write_text(json.dumps(isolated))
        with (out / (label + ".log")).open("wb") as stream:
            result = subprocess.run([tool, "--inspect-ir", original, path, "--json"],
                                    stdout=stream, stderr=subprocess.STDOUT)
        outcomes[label] = dict(exit=result.returncode, record=identifier)
        assert (result.returncode == 0) == expected, label
        if not expected:
            assert "Invalid" in (out / (label + ".log")).read_text(), label
        return path

    validate("original-validator", control, record_id, record, False)
    accepted = validate("candidate-validator", candidate, record_id, record, True)
    for label in ("different-value", "neighbor-witness", "wrong-binding"):
        forged = deepcopy(record)
        identifier = record_id
        if label == "different-value":
            forged["finding"]["fact"]["spelling"] = "0.61"
        elif label == "neighbor-witness":
            forged["evidence"][0] = "evidence:72341:72544"
        else:
            forged["finding"]["fact"]["key"] = "rxDevice"
            identifier = record_id.rsplit(":", 1)[0] + ":rxDevice"
        validate(label, candidate, identifier, forged, False)
    target = out / "published"
    with (out / "publish.log").open("wb") as stream:
        subprocess.run([candidate, "--batch-json", original, accepted, target], stdout=stream, stderr=subprocess.STDOUT, check=True)
    index = read(target / "manifest.json")
    assert read(target / index["messages"][owner])["message_semantics"][record_id] == record
    (out / "results.json").write_text(json.dumps(dict(receipts=receipts, outcomes=outcomes,
        candidate_publication=record, unique_correctly_admitted=1, incremental_provider_calls=0,
        source_sha256=gold["source_sha256"]), indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ["pilot", "document", "control", "candidate", "output"]:
        parser.add_argument(key, type=Path)
    parser.add_argument("--matrix", action="store_true", help="Use the paired extraction matrix receipt format")
    args = parser.parse_args()
    run(*(p.resolve() for p in (args.pilot, args.document, args.control, args.candidate, args.output)), matrix=args.matrix)
