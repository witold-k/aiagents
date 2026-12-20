#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Check original revision F witnesses and rejection of altered partial qualifications."""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile


def read(path):
    return json.loads(path.read_bytes())


def qualify(master, batch, validator):
    index = read(master / "manifest.json")
    original = read(master / index["semantic_ir"])
    source = read(master / index["source"]).encode()
    records = original["message_semantics"]
    report = read(batch / "manifest.json")
    subjects = {name: "message_semantic:" + identity
                for identity, entry in report["messages"].items() for name in entry["names"]}
    def owned(name, kind):
        return {key: record for key, record in records.items()
                if key.startswith(subjects[name] + ":") and record["finding"].get("fact", {}).get("kind") == kind}

    def witnesses(record):
        rows = []
        for witness in record["evidence"]:
            prefix, start, end = witness.split(":")
            assert prefix == "evidence"
            rows.append(source[int(start):int(end)].decode())
        return " ".join(rows)

    times = owned("c", "time_quantity")
    assert len(times) == 4
    indices = set()
    for record in times.values():
        fact = record["finding"]["fact"]
        parameter = records[fact["parameter"]]["finding"]["fact"]
        indices.add(parameter["binding"]["index"])
        assert parameter["unit"] is None and fact["epoch_based"] and fact["source_reference"] == "UTC or GPS epochal"
        assert "UTC or GPS epochal" in witnesses(record)
    assert indices == {0, 1, 2, 3}
    fields = [r["finding"]["fact"] for r in owned("c", "parameter").values()]
    rate, = [f for f in fields if f["binding"].get("index") == 4]
    assert (rate["value"]["kind"], rate["unit"], rate["default"], rate["presence"]["kind"]) == (
        "logical_integer", "Hertz", {"kind": "integer", "value": 0}, "optional")
    recovered_labels, = owned("M", "enumeration_meanings").items()
    meaning_id, meaning = recovered_labels
    labels = meaning["finding"]["fact"]["labels"]
    assert labels == {"0": "unmuted", "1": "muted"}
    assert all(f"{k} ({v})" in witnesses(meaning) for k, v in labels.items())
    example = b"M txMuteState=enable"
    example_start = source.index(example)
    observation_id, observation = next(iter(owned("M", "illustrative_field_spellings").items()))
    field_value = example_start + example.index(b"enable")
    assert {"start_byte": field_value, "spelling": "enable"} in observation["finding"]["fact"]["observations"]
    assert meaning_id in observation["requires"]
    assert all(not (int(span.split(":")[1]) <= example_start < int(span.split(":")[2])) for span in meaning["evidence"])
    domain_id, domain = next((k, r) for k, r in owned("w", "named_value_domain").items()
                             if r["finding"]["fact"]["key"] == "leapNotify")
    assert "notInSync" in domain["finding"]["fact"]["values"]
    assert "notInSync = Not in sync" in witnesses(domain)
    assert not owned("W", "named_value_domain")
    conflict = [r for key, r in records.items() if key.startswith(subjects["W"] + ":")
                and r["finding"]["status"] == "conflicting" and "notinSync" in witnesses(r)]
    assert conflict and "notInSync" in witnesses(conflict[0])

    # The unmodified IR and exact source must pass the same importer first.
    with tempfile.TemporaryDirectory() as working:
        folder = Path(working)
        document = folder / Path(index["document"]["name"]).name
        document.write_bytes(source)
        snapshot = folder / "ir.json"
        def inspect(ir):
            snapshot.write_text(json.dumps(ir))
            return subprocess.run([validator, "--inspect-ir", document, snapshot],
                                  capture_output=True, text=True)
        clean = inspect(original)
        assert clean.returncode == 0, clean.stderr
        overrides = [(meaning_id, "labels", {"0": "muted", "1": "unmuted"}),
                     (domain_id, "key", "LeapNotify"),
                     (domain_id, "values", ["notinSync", "unlisted"]),
                     (observation_id, "observations", [{"start_byte": field_value + 1, "spelling": "enable"}])]
        rejected = []
        for key, prop, wrong in overrides:
            ir = copy.deepcopy(original)
            ir["message_semantics"][key]["finding"]["fact"][prop] = wrong
            result = inspect(ir)
            assert result.returncode and key in result.stdout + result.stderr, (key, result)
            rejected.append([key, prop])
        ir = copy.deepcopy(original)
        ir["message_semantics"][domain_id]["evidence"] = meaning["evidence"]
        result = inspect(ir)
        assert result.returncode and domain_id in result.stdout + result.stderr
        rejected.append([domain_id, "evidence"])
        # A materialized wrong unit can be retained for review. Exercise the
        # actual publication and Cargo admission boundary on a separate copy.
        conflict_ir = copy.deepcopy(original)
        disputed = sorted(record["finding"]["fact"]["parameter"] for record in times.values())
        for field in disputed:
            conflict_ir["message_semantics"][field]["finding"]["fact"]["unit"] = "degrees"
        snapshot.write_text(json.dumps(conflict_ir))
        copied_master, generated = folder / "master", folder / "generated"
        subprocess.run([validator, "--batch-json", document, snapshot, copied_master], check=True)
        subprocess.run([validator, "--generate-from-json", copied_master / "manifest.json",
                        "--output", generated], check=True)
        withheld = next(row for row in read(generated / "manifest.json")["messages"].values()
                        if row["names"] == ["c"])["scopes"]["text_frame_codec"]
        assert withheld["status"] == "blocked" and withheld["artifact"] is None
        reasons = [item["detail"] for item in withheld["blockers"] if item["requirement"] == "source_payload_units"]
        assert len(reasons) == 1 and set(reasons[0].split(", ")) == set(disputed)
    return {"source_sha256": hashlib.sha256(source).hexdigest(),
            "mute_example_byte_span": [example_start, example_start + len(example)],
            "mute_normative_witnesses": meaning["evidence"], "time_positions": sorted(indices),
            "lowercase_domain_witnesses": domain["evidence"], "uppercase_conflict_witnesses": conflict[0]["evidence"],
            "rejected_mutations": rejected, "blocked_angular_time_parameters": disputed}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("master", type=Path)
    parser.add_argument("batch", type=Path)
    parser.add_argument("validator", type=Path)
    args = parser.parse_args()
    print(json.dumps(qualify(args.master, args.batch, args.validator.resolve()), indent=2))
