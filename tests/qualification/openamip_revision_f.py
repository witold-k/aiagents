#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Source-based checks for a published OpenAMIP revision F master and its Rust output."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

SOURCE_SHA256 = "03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81"
# From the declaration tables in the unmodified OpenAMIP 1.17 revision F source.
# The shared receive rules permit short messages and unexpected trailing fields.
FRAMES = {
    "A": ["A 0", "A 17"], "a": ["a 0", "a 13"], "E": ["E -12.5"],
    "K": ["K 12", "K 12 -3.5"], "F": ["F", "F time=12.5"],
    "B": ["B 18000.5 28000.5", "B 18000.5 28000.5 rx2=18200 tx307=28000.625"],
    "P": ["P L R", "P V H rx2=R tx307=L"],
    "G": ["G", "G cacheStartBeam=1", "G time=12.5", "G cacheStartBeam=1 time=12.5"],
    "M": ["M txMuteState=0", "M txMuteState=1", "M muteTime=12.5 txMuteState=1"],
    "S": ["S 12.5 1 -3", "S 12.5 1 -3 name=GEO7"],
    "T": ["T 1400.5 32", "T 1400.5 32 txDevice=1"],
    "c": ["c 1.5 2.5 3.5 4.5", "c 1.5 2.5 3.5 4.5 12"],
}
INVALID_OUTGOING = {
    "B": ["1", "1 2 rx1=3", "1 2 tx2=H"],
    "P": ["L", "L Z", "L R rx1=H", "L R tx2=Z"],
    "G": ["cacheStartBeam=0", "time=late"],
    "M": ["", "muteTime=12.5", "txMuteState=2", "txMuteState=1 muteTime=later"],
    "S": ["12 1", "12 1 name=GEO7"],
}


def read(path):
    return json.loads(path.read_bytes())


def check_time(entry, source):
    records = entry["message_semantics"]
    parameters = {}
    for key, record in records.items():
        fact = record["finding"].get("fact", {})
        if fact.get("kind") == "parameter" and fact.get("message") == "message_semantic:" + entry["id"]:
            parameters[fact["binding"]["index"]] = (key, fact)
    for position in range(4):
        key, field = parameters[position]
        assert field["value"]["kind"] == "logical_decimal" and field.get("unit") is None
        receipt = records[key + ":source_time_quantity"]
        fact = receipt["finding"]["fact"]
        assert fact["parameter"] == key and fact["epoch_based"] is True
        assert fact["source_reference"] == "UTC or GPS epochal"
        quotes = []
        for witness in receipt["evidence"]:
            _, start, end = witness.split(":")
            quotes.append(source[int(start):int(end)].decode())
        assert any("times (UTC or GPS epochal)" in quote for quote in quotes)
    rate = parameters[4][1]
    assert rate["default"] == {"kind": "integer", "value": 0} and rate["unit"] == "Hertz"


# Independently transcribed from the revision-F declarations. Each field is
# keyed by its actual wire binding, so implementation labels can change.
# Tuple entries are wire type, presence, source unit and a case-insensitive
# substring that must occur within that field's own cited source spans.
def expected_fields(name):
    integer, decimal, text = "logical_integer", "logical_decimal", "logical_text"
    required, optional = "required", "optional"
    if name in ("A", "a"):
        return {0: (integer, required, "seconds", "interval")}
    if name == "E":
        return {0: (decimal, required, "dBm", "max power")}
    if name == "K":
        return {i: (decimal, presence, "degrees", "skew") for i, presence in enumerate([required, optional])}
    if name == "S":
        return {0: (decimal, required, "degrees", "longitude"),
                1: (decimal, required, "degrees", "latitude"),
                2: (decimal, required, "degrees", "polarization"),
                "name": (text, optional, None, "name")}
    if name in ("F", "G", "M"):
        if name == "M":
            return {"txMuteState": ("integer_enumeration", required, None, "txMuteState"),
                    "muteTime": (decimal, optional, "GPS seconds", "muteTime")}
        fields = {"time": (decimal, optional, "GPS seconds", "time")}
        if name == "G":
            fields["cacheStartBeam"] = ("integer_enumeration", optional, None, "cacheStartBeam")
        return fields
    if name in ("B", "P"):
        unit, value, witness = ("MHz", decimal, "MHz") if name == "B" else (None, "enum", "polarization")
        return {0: (value, required, unit, witness), 1: (value, required, unit, witness),
                "rx[]": (value, optional, unit, "rx"), "tx[]": (value, optional, unit, "tx")}
    if name == "c":
        return {**{i: (decimal, required, None, "epochal") for i in range(4)},
                4: (integer, optional, "Hertz", "reporting rate")}
    return {}


def check_fields(name, entry, source):
    expected = expected_fields(name)
    if not expected:
        return 0
    checked = set()
    for record in entry["message_semantics"].values():
        fact = record["finding"].get("fact", {})
        if fact.get("kind") != "parameter" or fact["message"] != "message_semantic:" + entry["id"]:
            continue
        binding = fact["binding"]
        key = binding.get("index", binding.get("name"))
        if binding["kind"] == "indexed_key":
            key = binding["prefix"] + "[]"
            assert binding["domain"] == {"minimum": 2, "maximum": None}, (name, key, binding)
        if binding["kind"] != "position":
            assert binding["separator"] == "=", (name, key, binding)
        assert key in expected and key not in checked, (name, key)
        value, presence, unit, witness = expected[key]
        actual = fact["value"]
        if value == "enum":
            assert actual["kind"] in ("enumeration", "canonical_enumeration") and set(actual["values"]) == set("HLRV"), (name, key, actual)
        else:
            assert actual["kind"] == value, (name, key, actual)
        if value == "integer_enumeration":
            assert set(actual["values"]) == ({1} if name == "G" else {0, 1}), (name, key, actual)
        assert fact["presence"]["kind"] == presence, (name, key, fact["presence"])
        actual_unit = fact.get("unit")
        if unit == "GPS seconds":
            assert actual_unit and "second" in actual_unit.lower() and "gps" in actual_unit.lower(), (name, key, actual_unit)
        else:
            assert (actual_unit or "").lower() == (unit or "").lower(), (name, key, actual_unit)
        default = {"kind": "integer", "value": 0} if (name, key) in (("K", 1), ("c", 4)) else None
        assert fact.get("default") == default, (name, key, fact.get("default"))
        quotes = []
        for ref in record["evidence"]:
            prefix, start, end = ref.split(":")
            assert prefix == "evidence" and 0 <= int(start) < int(end) <= len(source)
            quotes.append(source[int(start):int(end)].decode().lower())
        assert any(witness.lower() in quote for quote in quotes), (name, key, witness)
        checked.add(key)
    assert checked == expected.keys(), (name, checked, expected.keys())
    return len(checked)


def rust_checks(name):
    checks = []
    for frame in FRAMES[name]:
        literal = json.dumps(frame + "\n")
        checks.append(f'assert_eq!(Message::parse(b{literal}).unwrap().canonical_wire().as_deref(), Some({literal}));')
    if name not in ("F", "G"):
        checks.append(f'assert!(Message::parse(b"{name}\\n").unwrap().canonical_wire().is_none());')
    for invalid in INVALID_OUTGOING.get(name, []):
        fields = ", ".join(json.dumps(s) for s in invalid.split())
        checks.append(f'assert!(Message::from_fields([{fields}]).is_err());')
    return checks


def assessment_of_open_fields(index, master, run, source):
    assessments = {}
    for key, message in run["messages"].items():
        if message["names"] not in (["M"], ["T"]):
            continue
        name = message["names"][0]
        entry = read(master / index["messages"][key])
        records = entry["message_semantics"]
        subject = "message_semantic:" + key
        facts = [r["finding"].get("fact", {}) for r in records.values()]
        fields = [f for f in facts if f.get("kind") == "parameter" and f["message"] == subject]
        keyed = {f["binding"]["name"]: f for f in fields if f["binding"]["kind"] == "key"}
        scoped = {"has_admitted_contract": subject + ":payload_contract" in records,
                  "keys_with_typed_domains": sorted(keyed)}
        if name == "M":
            scoped["source_minimum"] = 1
            if len(fields) == len(keyed) == 2 and set(keyed) == {"txMuteState", "muteTime"}:
                kinds = [f["presence"]["kind"] for f in fields]
                if all(k in ("optional", "required") for k in kinds):
                    minimum = kinds.count("required")
                    scoped["envelope_of_current_individual_fields"] = [minimum, 2]
                    scoped["state_presence"] = keyed["txMuteState"]["presence"]["kind"]
                    if minimum != 1 or scoped["state_presence"] != "required":
                        assert not message["scopes"]["text_frame_codec"]["artifact"], "An inconsistent sender generated a codec"
        else:
            receipt = records.get(subject + ":source_named_default:txDevice")
            if receipt:
                fact = receipt["finding"]["fact"]
                assert fact["spelling"] == "1" and fact["key"] == "txDevice" and fact["message"] == subject
                quotes = [source[int(ref.split(":")[1]):int(ref.split(":")[2])].decode() for ref in receipt["evidence"]]
                assert any("If the device is not specified, it is assumed to be ‘1’" in q for q in quotes)
                scoped["source_checked_omission_default"] = fact["spelling"]
        assessments[name] = scoped
    return assessments


def qualify(master, generated, required):
    index = read(master / "manifest.json")
    source = read(master / index["source"]).encode()
    assert hashlib.sha256(source).hexdigest() == SOURCE_SHA256, "Revision F source bytes differ"
    run = read(generated / "manifest.json")
    results = {}
    with tempfile.TemporaryDirectory(dir=Path.cwd()) as temp:
        tmp = Path(temp)
        crate_report = run.get("cargo_crate", {})
        cargo_cases = []
        if crate_report.get("status") == "integration_tests_passed":
            library = (generated / crate_report["path"]).resolve()
            crate_manifest = read(library / "generation.json") if (library / "generation.json").is_file() else None
        else:
            crate_manifest = None
        for name in FRAMES:
            matches = [(key, msg) for key, msg in run["messages"].items() if msg["names"] == [name]]
            available = [(key, msg["scopes"]["text_frame_codec"]["artifact"]) for key, msg in matches
                         if msg["scopes"]["text_frame_codec"]["artifact"]]
            if not available:
                results[name] = "unavailable"
                continue
            assert len(available) == 1, (name, available)
            key, artifact = available[0]
            module = (generated / artifact["file"]).resolve()
            checks = rust_checks(name)
            entry = read(master / index["messages"][key])
            field_count = check_fields(name, entry, source)
            if name == "c":
                check_time(entry, source)
            program = '#[allow(dead_code)]\n#[path = ' + json.dumps(str(module)) + ']\nmod codec;\n'
            (tmp / "oracle.rs").write_text(program + "use codec::Message;\nfn main() {\n" + "\n".join(checks) + "\n}\n")
            subprocess.run(["rustc", "--edition=2024", "-o", tmp / "oracle", tmp / "oracle.rs"], check=True)
            subprocess.run([tmp / "oracle"], check=True)
            if crate_manifest:
                matches = [module for module, scope in crate_manifest["scopes"].items()
                           if scope["entity"] == key and scope["scope"] == "text_frame_codec"]
                assert len(matches) == 1, (key, matches)
                cargo_cases.append(f'#[test]\nfn wire_{ord(name)}() {{\nuse protocol::{matches[0]}::Message;\n'
                                   + "\n".join(checks) + "\n}")
            results[name] = {"wire_assertions": len(checks), "source_checked_parameter_records": field_count, "epoch_fields_checked": 4 if name == "c" else 0}
        if cargo_cases:
            cargo = tmp / "consumer"
            (cargo / "tests").mkdir(parents=True)
            package = crate_manifest["package"]
            (cargo / "Cargo.toml").write_text(
                '[workspace]\n[package]\nname = "source_wire_checks"\nversion = "0.0.0"\nedition = "2024"\n'
                f'[dependencies]\nprotocol = {{ package = {json.dumps(package)}, path = {json.dumps(str(library))} }}\n'
            )
            (cargo / "tests" / "wire.rs").write_text("\n".join(cargo_cases))
            subprocess.run(["cargo", "test", "--offline", "--all-targets"], cwd=cargo, check=True)
    results["partial_contract_assessment"] = assessment_of_open_fields(index, master, run, source)
    print(json.dumps(results, indent=2))
    missing = [k for k in required if k not in results or results[k] == "unavailable"]
    if missing:
        raise SystemExit("Required codecs unavailable: " + ", ".join(missing))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("master", type=Path)
    parser.add_argument("generated", type=Path)
    parser.add_argument("--require", nargs="+", default=[])
    args = parser.parse_args()
    qualify(args.master, args.generated, args.require)
