#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Replay three independent wire generation boundaries and preserve owner-level evidence."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
from time import monotonic

from replay_completion_responses import counted_offline_provider, sha
from source_driven_modes import copy_input
from typed_rust_codegen import inventory


def read(path):
    return json.loads(path.read_bytes())


def assess(report):
    owners = {}
    for owner, row in report["messages"].items():
        scopes = row["scopes"]
        owners[owner] = {
            "names": row["names"],
            "operative": row["operative"],
            "identity": row["canonical_wire_identity"],
            "selector_namespace": row["wire_selector_namespace"],
            "declarations": row["declarations"],
            "roles": row["declaration_roles"],
            "discriminator": row["discriminator_assessment"],
            "scopes": {name: {key: scope.get(key) for key in
                              ("status", "primary_blocker", "requirements", "independent_verification")}
                       for name, scope in scopes.items() if name in
                       ("payload", "response_payload", "text_frame_codec", "text_frame_encoder", "wire")},
        }
    return {"counts": report["counts"], "owners": owners}


def run(args):
    output = args.output.resolve()
    output.mkdir()
    original = args.run.resolve()
    doc = copy_input(original / "document", output / "document")
    master = doc.stem + "_messages-json-ir"
    shutil.copytree(original / "document" / master, output / "saved-master")
    ir = output / "saved-ir.json"
    shutil.copyfile(original / "audit.json.semantic-ir.json", ir)
    inputs = inventory(doc.parent)
    config_path = output / "offline.json"
    aifix = args.bin.resolve() / "aifix"
    context = args.bin.resolve() / "aifix_message_context"
    audit = output / "audit.json"
    env = dict(os.environ, AIFIX_COVERAGE_AUDIT_JSON=str(audit), AIFIX_OFFLINE_REPLAY="1",
               AIFIX_IDENTITY_REPLAY="1", AIFIX_ASSERTION_CACHE_MODEL=args.cache_model)
    metrics = dict(binaries={p.name: sha(p) for p in (aifix, context)}, cache_model=args.cache_model,
                   input_run=str(original), files=inputs, ir_sha256=sha(ir),
                   master_files=inventory(output / "saved-master"), stages={})
    with counted_offline_provider() as (endpoint, requests):
        config = read(args.config)
        for provider in config["providerlist"]:
            provider.update(endpoint=endpoint, llmbin="", llmparam=[], llmmodeldir="", api_key="")
        config_path.write_text(json.dumps(config))

        def invoke(stage, cmd):
            before = len(requests)
            started = monotonic()
            with (output / (stage + ".log")).open("wb") as stream:
                proc = subprocess.run(cmd, cwd=doc.parent, env=env, stdout=stream, stderr=subprocess.STDOUT)
            record = dict(exit=proc.returncode, provider_requests=len(requests) - before,
                          elapsed_seconds=monotonic() - started)
            metrics["stages"][stage] = record
            return proc.returncode == 0

        def generate(stage, directory):
            if invoke(stage, [context, "--generate-from-json", directory / "manifest.json",
                              "--output", output / stage]):
                metrics["stages"][stage].update(assess(read(output / stage / "manifest.json")))

        generate("from-master", output / "saved-master")
        if invoke("publish-ir", [context, "--batch-json", doc, ir, output / "ir-master"]):
            generate("from-ir", output / "ir-master")
        if invoke("from-checkpoint", [aifix, "-c", config_path, "-f", ".", "-t",
                                      "extract_message_tables", "-a", doc.name]):
            metrics["stages"]["from-checkpoint"].update(assess(read(doc.parent / "generated/manifest.json")))
    metrics["inputs_preserved"] = all(sha(doc.parent / path) == digest for path, digest in inputs.items())
    (output / "results.json").write_text(json.dumps(metrics, indent=2, sort_keys=True) + "\n")
    for stage, record in metrics["stages"].items():
        print(stage, record["exit"], record["provider_requests"], record.get("counts", {}).get("independently_verified_scopes"))
    if any(s["exit"] for s in metrics["stages"].values()):
        raise RuntimeError("an input boundary failed; see stage logs")
    if not metrics["inputs_preserved"] or any(s["provider_requests"] for s in metrics["stages"].values()):
        raise RuntimeError("offline replay changed its inputs or contacted the provider")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("bin", "run", "config", "output"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--cache-model", required=True)
    run(parser.parse_args())
