#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Check four Revision F field properties at the source, IR, publication and Cargo boundaries."""
import argparse
from copy import deepcopy
import json
from pathlib import Path
import shutil
import subprocess

from semantic_recovery_metrics import load_master, read
from source_driven_contracts import linked_record
from typed_rust_codegen import inventory, snapshot_independent_metadata, verified_scopes


def qualify(tool, previous, current, out):
    out.mkdir()
    packages, supported, boundaries = [], [], []
    for run in (previous, current):
        document = run / "document"
        master, = document.glob("*-json-ir")
        manifest = read(master / "manifest.json")
        source, ir = load_master(master)
        audit = read(run / "audit.json.semantic-ir.json")
        assert ir["message_semantics"] == audit["message_semantics"]
        assert source == next(document.glob("*.md")).read_bytes()
        header = read(document / "generated/manifest.json")
        package = document / "generated" / header["cargo_crate"]["path"]
        packages.append(inventory(package))
        supported.append({k: r for k, r in ir["message_semantics"].items()
                          if r["finding"]["status"] in {"structural", "model_supported", "reviewed"}})
        boundaries.append((master, manifest, source, ir, header, package))
    master, manifest, source, ir, header, package = boundaries[-1]
    assert boundaries[0][2] == source and verified_scopes(header) == verified_scopes(boundaries[0][4])
    previous_master, previous_package = boundaries[0][0], boundaries[0][-1]
    assert (snapshot_independent_metadata(previous_package, previous_master / "manifest.json")
            == snapshot_independent_metadata(package, master / "manifest.json"))
    old, new = supported
    assert old.keys() <= new.keys() and all(v == new[k] for k, v in old.items())
    additions = {k: new[k] for k in sorted(new.keys() - old.keys())}

    w, r, q = ("message_semantic:entity:" + n for n in ("120709", "81733", "111839"))
    unit = lambda subject, label, name: dict(kind="documented_field_unit", message=subject, label=label, unit=name)
    time = w + ":source_field_unit:time"
    interval = r + ":source_named_unit:reportingInterval"
    once = r + ":single_response_on_omission:reportingInterval:entity:111839"
    fields = {
        w + ":location_valid": ("entity:120709", dict(kind="parameter", message=w, binding=dict(kind="position", index=0),
            value=dict(kind="integer_enumeration", values=[0, 1]), presence=dict(kind="required"), unit=None),
            ["binary Location Valid:1 - valid0 - invalid"]),
        time: ("entity:120709", unit(w, "time", "seconds since the GPS epoch"),
               ["4 (minimum)", "float time (GPS seconds) time in seconds since the GPS epoch."]),
        interval: ("entity:81733", unit(r, "reportingInterval", "seconds"),
                   ["Max ESD Reporting Interval (reportingInterval)", "reportingInterval=", "Interval (in seconds)"]),
        once: ("entity:81733", dict(kind="single_response_on_omission", request=r, key="reportingInterval", response=q),
               ["If no reporting interval (reportingInterval) is specified, the antenna will report back only once.",
                "If this parameter is omitted, the antenna will respond only once.", "reportingInterval=",
                "The reporting interval of this message from the Antenna is configured with the"]),
    }
    assert fields.keys() == additions.keys(), (fields.keys(), additions.keys())
    for key, (entity, expected, witnesses) in fields.items():
        component = read(master / manifest["messages"][entity])
        record = linked_record(ir, component, key, source, [])
        assert record["finding"]["fact"] == expected
        evidence = []
        for ref in record["evidence"]:
            _, a, b = ref.split(":")
            evidence.append(source[int(a):int(b)].decode())
        for clause in witnesses:
            assert any(clause in span for span in evidence), (key, clause)
    changed = sorted(k for k in packages[0].keys() | packages[1].keys() if packages[0].get(k) != packages[1].get(k))
    assert set(changed) <= {"README.md", "generation.json"}, changed
    markdown, = (current / "document").glob("*.md")
    raw = current / "audit.json.semantic-ir.json"
    def inspect(path):
        return subprocess.run([tool, "--inspect-ir", markdown, path], stdout=subprocess.DEVNULL,
                              stderr=subprocess.PIPE, text=True)
    assert inspect(raw).returncode == 0
    mutations = [
        (time, "unit", "seconds", "short_epoch"),
        (interval, "label", "ReportingInterval", "case_changed_key"),
        (once, "response", w, "different_operative_response"),
        (once, None, "evidence:82862:83092", "missing_omission_witness"),
        (time, None, "evidence:121243:121789", "missing_timestamp_column"),
    ]
    negative_results = {}
    for key, prop, value, name in mutations:
        mutated = deepcopy(ir)
        record = mutated["message_semantics"][key]
        if prop is None:
            record["evidence"].remove(value)
        else:
            record["finding"]["fact"][prop] = value
        path = out / (name + ".json")
        path.write_text(json.dumps(mutated))
        result = inspect(path)
        assert result.returncode != 0 and key in result.stderr, (name, result.stderr)
        negative_results[name] = result.stderr.strip()
    consumer = out / "consumer"
    (consumer / "tests").mkdir(parents=True)
    shutil.copyfile(Path(__file__).parent / "fixtures/semantic-field-controls.rs", consumer / "tests/source.rs")
    (consumer / "Cargo.toml").write_text(
        '[workspace]\n[package]\nname="source-field-consumer"\nversion="0.0.0"\nedition="2024"\n'
        '[dependencies]\nopen_amip_standard_version_1_17_revision_f_messages={path='
        + json.dumps(str(package.resolve())) + '}\n')
    with (out / "cargo.log").open("w") as log:
        subprocess.run(["cargo", "test", "--offline", "--target-dir", out / "target",
                        "--manifest-path", consumer / "Cargo.toml"], stdout=log, stderr=subprocess.STDOUT, check=True)
    return dict(additions=additions, verified_scopes=sorted(verified_scopes(header)),
                crate_files=len(packages[1]), changed_crate_files=changed, mutations=negative_results,
                external_consumer="3 passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("tool", "previous", "current", "output"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    measured = qualify(args.tool.resolve(), args.previous, args.current, args.output)
    (args.output / "results.json").write_text(json.dumps(measured, indent=2) + "\n")
