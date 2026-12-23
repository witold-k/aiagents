#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Compare independently published collections produced from the same saved Semantic IR."""

import argparse
import hashlib
import json
from pathlib import Path

from reliable_checkpoint_matrix import compare_records


def read(path):
    return json.loads(path.read_bytes())


def collection(directory):
    index = read(directory / "master/manifest.json")
    return (index, read(directory / "master" / index["semantic_ir"]),
            read(directory / "master" / index["source"]).encode(),
            read(directory / "generated/manifest.json"))


def library(directory, report):
    root = directory / "generated" / report["cargo_crate"]["path"]
    return {str(p.relative_to(root)): hashlib.sha256(p.read_bytes()).hexdigest()
            for p in root.rglob("*") if p.is_file()}


def compare(previous, current, check_records=compare_records):
    before, after = read(previous / "results.json"), read(current / "results.json")
    assert before.keys() == after.keys()
    results = {}
    for name in sorted(before):
        for key in ("source", "ir", "publication_exit"):
            assert before[name][key] == after[name][key], (name, key)
        assert before[name]["publication_exit"] == 0
        old, new = previous / name, current / name
        om, oi, osource, ob = collection(old)
        nm, ni, nsource, nb = collection(new)
        assert osource == nsource and hashlib.sha256(nsource).hexdigest() == after[name]["source"]
        for key in ("document", "generation_policy", "kind", "schema_version"):
            assert om[key] == nm[key]
        assert {k: Path(v).name for k, v in om["messages"].items()} == {
            k: Path(v).name for k, v in nm["messages"].items()}
        assert oi.keys() == ni.keys()
        for key in oi.keys() - {"schema_version", "message_semantics"}:
            assert oi[key] == ni[key], (name, key)
        original, revised = oi["message_semantics"], ni["message_semantics"]
        if original != revised:
            check_records(original, revised, nb, nsource)
        if oi["schema_version"] != ni["schema_version"]:
            assert (oi["schema_version"], ni["schema_version"]) == (14, 15)
            assert any(":source_named_domain:" in k for k in revised.keys() - original.keys())
        for entity, m in ob["messages"].items():
            candidate = nb["messages"][entity]
            assert m["names"] == candidate["names"] and m["canonical_wire_identity"] == candidate["canonical_wire_identity"]
            for scope, state in m["scopes"].items():
                assert state.get("independent_verification") == candidate["scopes"][scope].get("independent_verification")
        old_files, new_files = library(old, ob), library(new, nb)
        assert old_files.keys() == new_files.keys()
        changed = sorted(k for k in old_files if old_files[k] != new_files[k])
        assert set(changed) <= {"README.md", "generation.json"}, (name, changed)
        results[name] = dict(source_sha256=after[name]["source"], input_ir_sha256=after[name]["ir"],
                             independently_verified_scopes=nb["counts"]["independently_verified_scopes"],
                             verified_identities=nb["counts"]["independently_verified_message_identities"],
                             semantic_ir_schemas=[oi["schema_version"], ni["schema_version"]],
                             added_records=sorted(revised.keys()-original.keys()),
                             changed_crate_files=changed, crate_files=len(new_files))
    return results


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    print(json.dumps(compare(args.baseline, args.candidate), indent=2))
