#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Recover qualification inputs from a section-delimited text export without reserializing the checkpoint."""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
from tempfile import TemporaryDirectory

EXPECTED_SOURCE = "03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81"
MARKER = re.compile(rb"^===== \./([^\r\n]+) =====\r?\n", re.M)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def sections(data):
    markers = list(MARKER.finditer(data))
    if not markers:
        raise ValueError("No section markers found")
    result = {}
    for number, match in enumerate(markers):
        raw = match.group(1).decode()
        path = PurePosixPath(raw)
        if not path.parts or path.is_absolute() or path.as_posix() != raw or any(x in (".git", "..") for x in path.parts):
            raise ValueError(f"Unsafe section path {raw!r}")
        if path in result:
            raise ValueError(f"Repeated section {path}")
        result[path] = data[match.end():markers[number + 1].start() if number + 1 < len(markers) else len(data)]
    return result


def recover(bundle, output, checkpoint_hash=None):
    if output.exists():
        raise FileExistsError(output)
    raw = bundle.read_bytes()
    entries = sections(raw)
    candidates, sources = [], []
    for path, data in entries.items():
        if path.name.endswith("_messages.v10.checkpoint.json"):
            cp = json.loads(data)
            if (cp.get("version"), cp.get("next_chunk"), cp.get("coverage_next_chunk"),
                cp.get("source_fingerprint")) == (36, 23, 23, "caff48f3efbfad3b"):
                attempts = cp.get("message_completion_attempts", {})
                failed = attempts.get("indexed_value:entity:67679:rx", {}).get("outcome", {})
                if failed == {"status": "exhausted", "reason": "concrete_indexed_key_needs_reconciliation"} and (
                        not checkpoint_hash or digest(data) == checkpoint_hash):
                    candidates.append(path)
        if path.name == "manifest.json":
            manifest = json.loads(data)
            if manifest.get("kind") == "aiagents_message_ir_collection":
                component = path.parent / manifest["source"]
                if component in entries:
                    source = json.loads(entries[component]).encode()
                    if digest(source) == EXPECTED_SOURCE:
                        sources.append((component, source))
    if len(candidates) != 1 or not sources:
        raise ValueError(f"Found {len(candidates)} matching checkpoints and {len(sources)} verifiable original source components")
    cp = candidates[0]
    doc = cp.name.removesuffix("_messages.v10.checkpoint.json") + ".md"
    source = sources[0][1]
    if any(other != source for _, other in sources):
        raise ValueError("Source components disagree")
    report = {"bundle_sha256": digest(raw), "checkpoint_section": str(cp),
              "checkpoint_section_sha256": digest(entries[cp]),
              "checkpoint_digest_independently_matched": bool(checkpoint_hash),
              "source_sha256": digest(source), "source_components": [str(path) for path, _ in sources],
              "section_hashes": {str(path): digest(data) for path, data in entries.items()}}
    checkpoint = json.loads(entries[cp])
    attempts = checkpoint.get("message_completion_attempts", {})
    rejected = {key: value["outcome"] for key, value in attempts.items()
                if key.startswith(("indexed_binding:", "indexed_value:", "indexed_payload_review:"))
                and value.get("outcome", {}).get("status") == "exhausted"}
    report["indexed_negative_decisions"] = rejected
    expected_rejections = {"indexed_binding:entity:67679:tx", "indexed_binding:entity:80403:rx",
                           "indexed_binding:entity:80403:tx"}
    report["reported_binding_rejections_observed"] = all(
        rejected.get(key, {}).get("reason") == "independent_payload_review_rejected" for key in expected_rejections)
    document = cp.with_name(doc)
    if document in entries:
        report["markdown_section_same_bytes"] = entries[document] == source
    reports = []
    for path, data in entries.items():
        if path.name != "manifest.json" or not path.is_relative_to(cp.parent):
            continue
        batch = json.loads(data)
        counts = batch.get("counts", {})
        if "typed_semantic_records" not in counts or "independently_verified_scopes" not in counts:
            continue
        names = sorted(name for row in batch.get("messages", {}).values()
                       if row.get("scopes", {}).get("text_frame_codec", {}).get("independent_verification") == "verified"
                       for name in row.get("names", []))
        reports.append({"path": str(path), "verified_identities": counts["independently_verified_message_identities"],
                        "verified_names": names, "typed_records": counts["typed_semantic_records"],
                        "typed_parameters": counts.get("typed_parameter_records"),
                        "wire_discriminators": counts.get("typed_wire_discriminators"),
                        "directional_contracts": counts.get("complete_directional_payload_contracts"),
                        "indexed_families": counts["indexed_parameter_families"],
                        "failed_scopes": counts.get("failed_verification_scopes")})
    report["captured_generation_reports"] = reports
    report["reported_seven_identity_metrics_observed"] = any(
        r["verified_names"] == list("AEFGKMS")
        and (r["verified_identities"], r["typed_records"], r["typed_parameters"], r["wire_discriminators"],
             r["directional_contracts"], r["indexed_families"], r["failed_scopes"]) == (7, 213, 43, 28, 11, 0, 0)
        for r in reports)
    # Stage into a new sibling directory. A failed parse, collision or write
    # leaves a pre-existing user directory and all bytes of the bundle intact.
    with TemporaryDirectory(dir=output.parent) as temp:
        work = Path(temp) / "recovered"
        inputs = work / "input"
        inputs.mkdir(parents=True)
        for path, data in entries.items():
            dest = work / "sections" / path
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(data)
            if path.parent == cp.parent and path.name.startswith(doc[:-3] + "_messages.v10.checkpoint"):
                (inputs / path.name).write_bytes(data)
            receipts = cp.with_suffix(".diagnostic-receipts")
            if path.parent == receipts:
                (inputs / receipts.name).mkdir(exist_ok=True)
                (inputs / receipts.name / path.name).write_bytes(data)
        (inputs / doc).write_bytes(source)
        (work / "qualification-input.json").write_text(json.dumps(report, indent=2) + "\n")
        work.rename(output)
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bundle", type=Path)
    parser.add_argument("new_output", type=Path)
    parser.add_argument("--checkpoint-sha256", help="Require a byte-for-byte match to an independently known original checkpoint digest")
    args = parser.parse_args()
    result = recover(args.bundle, args.new_output, args.checkpoint_sha256)
    print(json.dumps({key: value for key, value in result.items() if key != "section_hashes"}, indent=2))
