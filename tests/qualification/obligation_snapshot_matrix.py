#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Qualify saved closures, permitting only the four source-checked new blocker entries.

Pass both executables to generate and compare each closure, or inspect a previously
generated matrix. Every output other than the four permitted original-source
diagnostics must match exactly, including all executable test files.
"""
import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re

from matched_rust_corpus import archive, run, write

from typed_rust_codegen import audit_published_crate, inventory, verified_scopes


def read(path):
    return json.loads(path.read_bytes())


def check_case(folder, check_additional_findings=None):
    assert inventory(folder / "master") == read(folder / "input-hashes.json")
    before, after = [read(folder / f"{side}-output-hashes.json") for side in ("baseline", "candidate")]
    for side, saved in (("baseline", before), ("candidate", after)):
        assert inventory(folder / side) == saved, f"{folder.name}: {side} publication has changed"
    changed = {key for key in before.keys() | after.keys() if before.get(key) != after.get(key)}
    assert changed <= {"manifest.json"}, (folder, changed)
    if "manifest.json" not in before:
        assert "manifest.json" not in after
        old, new = [(folder / f"{side}.log").read_text().splitlines()[-1] for side in ("baseline", "candidate")]
        assert old == new and "Invalid original payload obligation witnesses" in old, (old, new)
        return {"rejected": old}

    old, new = [read(folder / side / "manifest.json") for side in ("baseline", "candidate")]
    assert verified_scopes(old) == verified_scopes(new)
    assert new["counts"]["failed_verification_scopes"] == new["counts"]["llm_code_generation_calls"] == 0
    base, candidate = old, new
    scopes = verified_scopes(new)
    if scopes:
        crate = folder / "candidate" / new["cargo_crate"]["path"]
        audit_published_crate(crate, folder / "master/manifest.json", new)
    source = read(folder / "master" / read(folder / "master/manifest.json")["source"]).encode()
    additions = Counter()
    entities = Counter()
    categories = {
        "I": ("open_key_extensions", "open_key_extension_namespace", "unsupported_representation"),
        "i": ("open_key_extensions", "open_key_extension_namespace", "unsupported_representation"),
        "w": ("named_enumerations", "source_named_enumerations", "unresolved"),
        "W": ("named_enumerations", "source_named_enumerations", "unresolved"),
    }
    for entity, current in candidate["messages"].items():
        previous = base["messages"][entity]
        if len(current["names"]) != 1 or current["names"][0] not in categories:
            continue
        name = current["names"][0]
        category, requirement, status = categories[name]
        prior_gaps = previous["source_payload_gaps"].get(category, [])
        gaps = current["source_payload_gaps"].get(category, [])
        if prior_gaps == gaps:
            continue
        assert set(prior_gaps) < set(gaps)
        extra = set(gaps) - set(prior_gaps)
        assert len(extra) == 1
        detail, = extra
        if category == "open_key_extensions":
            prefix, start, end = detail.split(":")
            assert prefix == "evidence"
            quote = source[int(start):int(end)].decode().lower()
            assert "vendor specific keys may be defined" in quote, quote
        else:
            assert detail == "leapNotify"
            assert b"lastMinOfDay61Sec,lastMinOfDay59Sec,notInSync}" in source
            assert b"notinSync = Not in sync" in source and b"notInSync = Not in sync" in source
        entities[category] += 1
        if category in previous["source_payload_gaps"]:
            current["source_payload_gaps"][category] = prior_gaps
        else:
            del current["source_payload_gaps"][category]
        blocker = {"requirement": requirement, "status": status, "detail": detail}
        for scope, item in current["scopes"].items():
            if blocker in item["blockers"] and blocker not in previous["scopes"][scope]["blockers"]:
                item["blockers"].remove(blocker)
                if item["status"] == "blocked":
                    additions[requirement + "/" + status] += 1

    for key, count in additions.items():
        total = candidate["blockers_by_requirement_and_status"]
        total[key] -= count
        if not total[key] and key not in base["blockers_by_requirement_and_status"]:
            del total[key]
    candidate["counts"]["unsupported_open_key_extension_contracts"] -= entities["open_key_extensions"]
    candidate["counts"]["unresolved_source_named_enumerations"] -= entities["named_enumerations"]
    if check_additional_findings:
        entities.update(check_additional_findings(folder, base, candidate, source))
    assert base == candidate, f"{folder.name}: unexplained semantic or readiness difference"
    return {"verified_scopes": len(scopes), "additional_scope_blockers": dict(additions),
            "additional_source_obligations": dict(entities), "changed_files": sorted(changed)}


def main(check_additional_findings=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cases", type=Path)
    parser.add_argument("masters", type=Path)
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--candidate", type=Path)
    parser.add_argument("--jobs", type=int, default=1)
    args = parser.parse_args()
    if bool(args.baseline) != bool(args.candidate):
        parser.error("--baseline and --candidate must be supplied together")
    masters = read(args.masters)
    if args.baseline:
        args.cases.mkdir()
    def qualify(label):
        if not re.fullmatch(r"[a-zA-Z0-9_-]+", label):
            raise ValueError(f"Invalid corpus label {label!r}")
        case = (args.cases / label).resolve()
        if args.baseline:
            saved = case / "master"
            write(case / "input-hashes.json", archive(Path(masters[label]), saved))
            previous, _ = run(args.baseline.resolve(), saved / "manifest.json", case / "baseline")
            candidate, _ = run(args.candidate.resolve(), saved / "manifest.json", case / "candidate")
            assert candidate["exit"] == previous["exit"], (label, previous, candidate)
        return label, check_case(case, check_additional_findings)
    with ThreadPoolExecutor(max_workers=args.jobs) as executor:
        cases = dict(executor.map(qualify, sorted(masters)))
    print(json.dumps(cases, indent=2))


if __name__ == "__main__":
    main()
