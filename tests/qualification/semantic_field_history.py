#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Trace the bounded Revision F field reference against actual request bodies and published records."""
import argparse
import hashlib
from collections import Counter
import json
from pathlib import Path

from semantic_loss_ledger import Archive, archive_cost
from semantic_recovery_metrics import load_master, read
from typed_rust_codegen import inventory, snapshot_independent_metadata, verified_scopes


# Qualification observations only. Each span is checked against the original UTF-8 bytes.
CLAUSES = {
    "W_interval_type": ('int repeat interval, seconds.Should be float, if the modem requests antenna to transmit "w" at rates higher than 1 Hz'),
    "W_named_epoch": "GPS Time (time)Time in seconds since the GPS epoch.",
    "shared_capability": "The modem shall not request non-integer time unless the antenna is known to support it.",
    "w_flag": "binary Location Valid:1 - valid0 - invalid",
    "w_positional_epoch": "float time (GPS seconds) time in seconds since the GPS epoch.",
    "w_doppler_presence": "The time parameter is mandatory if Doppler compensation is to be applied.",
    "w_trailing_omission": "If omitted, all following values must also be omitted, and Doppler compensation is not possible.",
    "R_interval_unit": "Interval (in seconds) at which the antenna should report various metrics related to maximum ESD.",
    "R_omission": "If this parameter is omitted, the antenna will respond only once.",
    "sender_rule": "When transmitting a parameter list, no mandatory parameters may be omitted from the beginning or the middle of the list, although optional unnamed parameters or key-value parameters may be omitted.",
    "receiver_short": "Furthermore, a compliant implementation must operate successfully if it receives a message with too few parameters.",
    "y_standard_branch": "For each band, the following parameters are provided:",
    "y_additional_keys": "It identifies the request being responded to, and subsequent expected key-value pairs.",
    "y_minimum_frame": "Response format with minimum set of parameters:y replyTo=getConfigB rx1Band1LO=rx1Band1Start=rx1Band1Stop=tx1Band1LO=tx1Band1Start=tx1Band1Stop=",
}


def occurrences(source, text):
    encoded = text.encode()
    spans = []
    offset = 0
    while (start := source.find(encoded, offset)) >= 0:
        spans.append([start, start + len(encoded)])
        offset = start + len(encoded)
    assert spans, text
    return spans


def verify_fixture(root):
    """Check all four streams and match each reused response to its original turn."""
    manifest = read(root / "histories.json")
    assert set(manifest) == {"control", "candidate", "repeat", "resumed"}
    for series, saved in manifest.items():
        folder = root / series
        count = saved["requests"]
        expected = {f"{i:05}.{kind}.json" for i in range(1, count + 1) for kind in ("request", "reply")}
        assert {p.name for p in folder.iterdir()} == expected == saved["receipt_bytes"].keys(), series
        for name, digest in saved["receipt_bytes"].items():
            assert hashlib.sha256((folder / name).read_bytes()).hexdigest() == digest, (series, name)
    matched = {}
    for series, sources in [("candidate", ["control"]), ("resumed", ["candidate", "repeat"])]:
        origins = [json.loads(line) for line in (root / f"{series}-origins.jsonl").read_text().splitlines()]
        prior = [(source, i) for source in sources for i in range(1, manifest[source]["requests"] + 1)]
        assert [row["turn"] for row in origins] == list(range(1, manifest[series]["requests"] + 1))
        used = set()
        for row in origins:
            i, j = row["turn"], row["recorded_turn"]
            assert row["status"] == 200
            if j is None:
                continue
            assert 1 <= j <= len(prior) and j not in used
            used.add(j)
            name, number = prior[j - 1]
            for kind in ("request", "reply"):
                assert (manifest[name]["receipt_bytes"][f"{number:05}.{kind}.json"]
                        == manifest[series]["receipt_bytes"][f"{i:05}.{kind}.json"]), (series, i, j, kind)
        matched[series] = {"matched": len(used), "new": len(origins) - len(used)}
    return matched


def field_trace(run, receipts):
    document = run / "document"
    master, = document.glob("*-json-ir")
    source, ir = load_master(master)
    archive = Archive(receipts)
    clauses = {k: {"text": v, "spans": occurrences(source, v), "turns": []} for k, v in CLAUSES.items()}
    turns = {}
    position_reviews = []
    for number in archive.numbers:
        row = archive.turn(number)
        observed = [k for k, clause in clauses.items() if any(clause["text"] in span for span in row["passages"])]
        for key in observed:
            clauses[key]["turns"].append(number)
        if observed:
            turns[number] = {k: row[k] for k in ("instruction", "request_sha256", "reply_sha256")}
        if row["instruction"].startswith("Independently verify one proposed outgoing positional field."):
            request = read(receipts / f"{number:05}.request.json")["messages"][-1]["content"]
            draft = json.loads(request.split("\nProposed field:")[-1])
            position_reviews.append(dict(turn=number, draft=draft, answer=json.loads(row["reply"]),
                                         original_clauses=observed))
    report = read(document / "generated/manifest.json")
    records = ir["message_semantics"]
    owners = {}
    for entity, item in report["messages"].items():
        if not set(item["names"]).intersection({"A", "F", "M", "W", "w", "C", "c", "R", "q", "Y", "y"}):
            continue
        owner = "message_semantic:" + entity
        facts = {k: v for k, v in records.items() if k.startswith(owner + ":")}
        owners[entity] = dict(names=item["names"], operative=item["operative"], records=facts,
                              source_gaps=item["source_payload_gaps"], verified_scopes=sorted(
                                  scope for identity, scope in verified_scopes(report) if identity == entity))
    return dict(clauses=clauses, cited_turns=turns, position_reviews=position_reviews, owners=owners,
                prompt_groups=archive_cost(archive), counts=report["counts"],
                termination=report["completion"]["termination"], formalization=report["completion"]["formalization"])


def compare_completed_publications(reference, comparison):
    """Compare every published source, fact and deliverable after a repeat or recovery."""
    def publication(run):
        document = run / "document"
        master, = document.glob("*-json-ir")
        generated = document / "generated"
        report = read(generated / "manifest.json")
        # Each invocation reports its own starting state, decisions and timings.
        # All other manifest fields describe the published semantics and artifacts.
        del report["completion"]
        files = inventory(generated)
        del files["manifest.json"]
        return inventory(master), files, report

    master, files, manifest = publication(reference)
    other_master, other_files, other_manifest = publication(comparison)
    for boundary, before, after in (("master", master, other_master), ("generated", files, other_files),
                                    ("manifest", manifest, other_manifest)):
        changed = sorted(k for k in before.keys() | after.keys() if k not in before or
                         k not in after or before[k] != after[k])
        assert before and not changed, (comparison, boundary, changed)
    package = manifest["cargo_crate"].get("path")
    return {"master": len(master), "generated_except_manifest": len(files),
            "crate": sum(key.startswith(package + "/") for key in files) if package else 0,
            "standalone_rust": sum("/" not in key and key.endswith(".rs") for key in files),
            "per_owner": len(manifest["messages"]), "scopes": len(verified_scopes(manifest))}


def checkpoint_package_comparison(case):
    """Check all owner decisions and package contents at the paired checkpoint boundary."""
    sides = [case / revision / "generated" for revision in ("baseline", "candidate")]
    before, after = [read(folder / "manifest.json") for folder in sides]
    scopes = verified_scopes(before)
    assert verified_scopes(after) == scopes
    # Compare every owner property after resolving its reference to its own
    # advertised package. Package names include source-publication identity.
    for report in (before, after):
        for row in report["messages"].values():
            for scope in row["scopes"].values():
                for label in ("artifact", "diagnostic_artifact"):
                    artifact = scope.get(label)
                    if artifact and "verified_crate" in artifact:
                        assert artifact["verified_crate"] == report["cargo_crate"]["path"]
                        del artifact["verified_crate"]
    assert before["messages"] == after["messages"]
    standalone = [{p.name: p.read_bytes() for p in directory.glob("*.rs")} for directory in sides]
    assert standalone[0] == standalone[1]
    result = {"verified_scopes": len(scopes), "owner_rows": len(before["messages"]),
              "identical_top_level_rust": len(standalone[0]), "package_files": 0,
              "identical_package_files": 0, "identical_src_and_test_files": 0, "changed_files": []}
    if not scopes:
        return result
    packages = [folder / info["cargo_crate"]["path"] for folder, info in zip(sides, (before, after))]
    provenance = []
    for package, generated in zip(packages, sides):
        master, = generated.parent.glob("*-json-ir/manifest.json")
        provenance.append(snapshot_independent_metadata(package, master))
    assert provenance[0] == provenance[1], case.name
    old, new = map(inventory, packages)
    assert old.keys() == new.keys()
    changed = sorted(name for name in old if old[name] != new[name])
    assert set(changed) <= {"README.md", "generation.json"}, (case.name, changed)
    return dict(result, package_files=len(old), identical_package_files=len(old) - len(changed),
                identical_src_and_test_files=sum(path.startswith(("src/", "tests/")) for path in old),
                changed_files=changed)


def finite_extension_inventory(matrix):
    rows = []
    named_positions = []
    for case in sorted(matrix.iterdir()):
        if not case.is_dir():
            continue
        doc = case / "candidate"
        master, = doc.glob("*-json-ir")
        source, ir = load_master(master)
        report = read(doc / "generated/manifest.json")
        for entity, row in report["messages"].items():
            extensions = row["source_payload_gaps"].get("open_key_extensions", [])
            subject = "message_semantic:" + entity
            for name in row["source_payload_gaps"].get("named", []):
                field = ir["message_semantics"].get(subject + ":" + name)
                if field and field["finding"].get("fact", {}).get("binding", {}).get("kind") == "position":
                    named_positions.append(dict(checkpoint=case.name, names=row["names"], field=name,
                                                record=field, payload_status=row["scopes"]["payload"]["status"]))
            key = subject + ":cardinality"
            count = ir["message_semantics"].get(key, {}).get("finding", {}).get("fact", {})
            if not extensions or count.get("kind") != "cardinality":
                continue
            witnesses = []
            for ref in extensions:
                _, a, b = ref.split(":")
                witnesses.append({"id": ref, "text": source[int(a):int(b)].decode()})
            rows.append(dict(checkpoint=case.name, names=row["names"], entity=entity, cardinality=count,
                             extension_witnesses=witnesses, ready=row["scopes"]["payload"]["ready"]))
    return {"by_name": dict(Counter(name for row in rows for name in row["names"])),
            "observations": rows, "positional_labels_also_required_as_keys": named_positions}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for argument in ("run", "receipts", "output"):
        parser.add_argument(argument, type=Path)
    parser.add_argument("--checkpoints", type=Path)
    parser.add_argument("--compare-publication", type=Path, action="append", default=[],
                        help="Compare a completed repeat or recovery with this run")
    parser.add_argument("--verify-fixture", action="store_true",
                        help="Verify every portable receipt hash and all original-to-current turn associations")
    args = parser.parse_args()
    matches = verify_fixture(args.receipts.parent) if args.verify_fixture else None
    data = field_trace(args.run, args.receipts)
    if matches is not None:
        data["verified_fixture_origins"] = matches
    if args.compare_publication:
        data["completed_publications"] = {str(run): compare_completed_publications(args.run, run)
                                          for run in args.compare_publication}
    if args.checkpoints:
        data["checkpoint_packages"] = {case.name: checkpoint_package_comparison(case)
                                       for case in sorted(args.checkpoints.iterdir()) if case.is_dir()}
        data["finite_counts_with_open_key_namespaces"] = finite_extension_inventory(args.checkpoints)
    args.output.write_text(json.dumps(data, sort_keys=True, indent=2, ensure_ascii=False) + "\n")
