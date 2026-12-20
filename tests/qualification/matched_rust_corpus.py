#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Archive saved master closures and compare offline baseline/candidate generation on identical bytes."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import time

from typed_rust_codegen import audit_published_crate, inventory, manifest, semantic_summary, source_vectors, verified_scopes


def digest(data):
    return hashlib.sha256(data).hexdigest()


def write(path, value):
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n")


def archive(master, root):
    root.mkdir(parents=True)
    reference = json.loads(master.read_bytes())
    # Snapshot files can also be selected by their immutable manifest filenames.
    shutil.copyfile(master, root / "manifest.json")
    for item in {reference["source"], reference["semantic_ir"], *reference["messages"].values()}:
        source = (master.parent / item).resolve()
        target = (root / item).resolve()
        if not source.is_relative_to(master.parent.resolve()) or not target.is_relative_to(root):
            raise ValueError(f"Member outside master collection: {item}")
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, target)
    return inventory(root)


def api_metrics(batch, report):
    entry = report["cargo_crate"]
    if "path" not in entry:
        return {"source_bytes": 0, "test_bytes": 0, "status": entry["status"]}
    library = batch / entry["path"]
    source = "\n".join(p.read_text() for p in (library / "src").rglob("*.rs"))
    definitions = {
        "integer": r"pub struct Integer\(",
        "decimal": r"pub struct Decimal\(",
        "unsigned_integer": r"pub struct UnsignedInteger\(",
        "text_ending": r"const ENDING:",
        "directional_request": r"pub struct Request\b",
        "directional_response": r"pub struct Response\b",
        "header_insertions": r"\binsert\(&mut ",
        "packet_header": r"struct Header\b",
    }
    return {
        "status": entry["status"],
        "source_bytes": sum(p.stat().st_size for p in (library / "src").rglob("*.rs")),
        "test_bytes": sum(p.stat().st_size for p in (library / "tests").rglob("*") if p.is_file()),
        "definition_counts": {name: len(re.findall(pattern, source)) for name, pattern in definitions.items()},
        "source_vector_uses": len(source_vectors(report)),
        "verified_scopes": len(verified_scopes(report)),
        "package": entry["path"],
    }


def run(tool, master, batch):
    log = batch.with_suffix(".log")
    start = time.monotonic()
    with log.open("w") as stream:
        result = subprocess.run([tool, "--generate-from-json", master, "--output", batch],
                                stdout=stream, stderr=subprocess.STDOUT)
    stats = {"exit": result.returncode, "seconds": round(time.monotonic() - start, 3)}
    # Include every published file, including compatibility modules and the
    # mutable batch manifest. Compilation products live outside the batch.
    hashes = inventory(batch)
    inventory_path = batch.with_name(batch.name + "-output-hashes.json")
    write(inventory_path, hashes)
    stats.update(output_inventory_sha256=digest(inventory_path.read_bytes()), output_files=len(hashes))
    if result.returncode:
        stats["diagnostic"] = log.read_text().strip().splitlines()[-1]
        return stats, None
    report = manifest(batch)
    assert report["counts"]["llm_code_generation_calls"] == 0
    assert report["counts"]["failed_verification_scopes"] == 0
    stats.update(api_metrics(batch, report))
    return stats, report


def qualify(label, master, output, tools):
    if not re.fullmatch(r"[a-zA-Z0-9_-]+", label):
        raise ValueError(f"Invalid corpus label {label!r}")
    case = output / label
    root = case / "master"
    hashes = archive(master, root)
    write(case / "input-hashes.json", hashes)
    (base, old), (candidate, new) = [run(tool, root / "manifest.json", case / name) for name, tool in tools]
    assert hashes == inventory(root), f"{label}: saved master changed"
    assert base["exit"] == candidate["exit"], (label, base, candidate)
    summary = {"master_sha256": hashes["manifest.json"], "input_inventory_sha256": digest((case / "input-hashes.json").read_bytes()),
               "baseline": base, "candidate": candidate}
    if old is None:
        assert base["diagnostic"] == candidate["diagnostic"], (label, base, candidate)
        print(f"{label} rejected by both revisions: {base['diagnostic']}", flush=True)
        return label, summary

    original = semantic_summary(old)
    assert original == semantic_summary(new), f"{label}: semantic or readiness difference"
    assert verified_scopes(old) == verified_scopes(new), f"{label}: executable scope difference"
    assert source_vectors(old) <= source_vectors(new), f"{label}: original-source vector lost"
    if "package" in candidate:
        summary["source_provenance_audit"] = audit_published_crate(
            case / "candidate" / candidate["package"], root / "manifest.json", new
        )
    summary.update(
        counts=new["counts"],
        semantic_projection_sha256=digest(json.dumps(original, sort_keys=True, separators=(",", ":")).encode()),
        verified=[{"entity": entity, "selector": new["messages"][entity]["wire_selector"] if entity else None, "scope": scope}
                  for entity, scope in sorted(verified_scopes(new), key=lambda pair: (pair[0] or "", pair[1]))],
    )
    print(f"{label} matched, {len(summary['verified'])} verified scopes", flush=True)
    return label, summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("masters", type=Path, help="JSON object mapping case labels to saved manifest paths")
    parser.add_argument("output", type=Path, help="new directory for inputs, logs and both revisions' generated files")
    parser.add_argument("--jobs", type=int, default=1)
    args = parser.parse_args()
    args.output.mkdir()
    tools = [(name, path.resolve()) for name, path in [("baseline", args.baseline), ("candidate", args.candidate)]]
    masters = json.loads(args.masters.read_bytes())
    with ThreadPoolExecutor(max_workers=args.jobs) as executor:
        futures = [executor.submit(qualify, label, Path(path), args.output.resolve(), tools)
                   for label, path in masters.items()]
        cases = dict(future.result() for future in futures)
    write(args.output / "summary.json", {"executables_sha256": {name: digest(path.read_bytes()) for name, path in tools},
                                        "cases": cases})


if __name__ == "__main__":
    main()
