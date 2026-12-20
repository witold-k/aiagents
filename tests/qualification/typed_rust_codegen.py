#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Qualify deterministic Cargo generation from an already published JSON master."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess


def inventory(directory):
    return {
        str(path.relative_to(directory)): hashlib.sha256(path.read_bytes()).hexdigest()
        for path in directory.rglob("*")
        if path.is_file()
    }


def manifest(directory):
    return json.loads((directory / "manifest.json").read_bytes())


def semantic_summary(report):
    def scope_contract(value):
        return (
            value["artifact"]["contract_fingerprint"] if value["artifact"] else None,
            value["status"],
            value["source_requirements_ready"],
            value["contract_ready"],
            value["requirements"],
            value["blockers"],
            value.get("source_example_spans", []),
        )

    messages = {
        identity: (
            entry["wire_selector"],
            entry["names"],
            entry["source_payload_gaps"],
            entry["source_cardinality_conflict"],
            {scope: scope_contract(value) for scope, value in entry["scopes"].items()},
        )
        for identity, entry in report["messages"].items()
    }
    transport = {
        scope: scope_contract(value)
        for scope, value in report["shared_transport_scopes"].items()
    }
    counts = {
        key: value
        for key, value in report["counts"].items()
        if "verification" not in key and not key.startswith("independently_verified")
    }
    return (
        report["source_fingerprint"],
        report["catalogue"],
        counts,
        report["blockers_by_requirement_and_status"],
        messages,
        transport,
    )


def run(tool, master, output):
    subprocess.run(
        [tool, "--generate-from-json", master, "--output", output],
        check=True,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tool", type=Path)
    parser.add_argument("master", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--baseline", type=Path, help="Pre-change generation directory")
    args = parser.parse_args()
    tool, master, output = (path.resolve() for path in (args.tool, args.master, args.output))
    output.mkdir()
    first, second = output / "first", output / "second"
    before = inventory(master.parent)
    for result in (first, second):
        run(tool, master, result)
    assert before == inventory(master.parent), "Master input changed"
    assert inventory(first) == inventory(second), "Regeneration changed output bytes"
    report = manifest(first)
    if args.baseline:
        original = manifest(args.baseline)
        assert semantic_summary(original) == semantic_summary(report), "Semantic or scope regression"
        assert (
            original["counts"]["independently_verified_scopes"]
            <= report["counts"]["independently_verified_scopes"]
        ), "Verification coverage regressed"
    assert report["counts"]["failed_verification_scopes"] == 0
    crate = report["cargo_crate"]
    if crate["status"] == "no_verified_scopes":
        assert report["counts"]["independently_verified_scopes"] == 0
        print(json.dumps(crate, indent=2))
        return
    assert crate["status"] == "integration_tests_passed", crate
    assert crate["verified_modules"] == report["counts"]["independently_verified_scopes"]
    work = first / crate["path"]
    target = output / "cargo-target"
    for command in [
        ("fmt", "--all", "--", "--check"),
        ("check", "--all-targets"),
        ("clippy", "--all-targets", "--", "-D", "warnings"),
        ("test", "--all-targets"),
        ("test", "--release", "--all-targets"),
    ]:
        if command[0] != "fmt":
            command = (command[0], "--offline", "--target-dir", target, *command[1:])
        subprocess.run(["cargo", *command], cwd=work, check=True)
    print(json.dumps(crate, indent=2))


if __name__ == "__main__":
    main()
