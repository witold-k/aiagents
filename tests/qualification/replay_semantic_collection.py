#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Qualify a source and its saved checkpoint through the offline production entry points."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def inventory(directory, pattern="*"):
    return {str(p.relative_to(directory)): digest(p) for p in directory.rglob(pattern) if p.is_file()}


def run(argv, log, env, expect_failure=False):
    with log.open("wb") as stream:
        result = subprocess.run(argv, cwd=log.parent, env=env, stdout=stream, stderr=subprocess.STDOUT)
    output = log.read_text()
    if "LLM HTTP" in output:
        raise RuntimeError(f"Inference during offline qualification. See {log}")
    if expect_failure:
        if result.returncode == 0 or "FAIL: Checkpoint " not in output or "has schema" not in output:
            raise RuntimeError(f"Expected an incompatible checkpoint diagnostic. See {log}")
    elif result.returncode:
        raise RuntimeError(f"Command exited with {result.returncode}. See {log}")


def qualify(source, bins, work, cache_model, incompatible):
    prefix = source.stem + "_messages.v10.checkpoint"
    primary = source.with_name(prefix + ".json")
    if not primary.is_file():
        raise FileNotFoundError(primary)
    inputs = [source, *sorted(source.parent.glob(prefix + "*.json"))]
    hashes = {p.name: digest(p) for p in inputs}
    work.mkdir(parents=True, exist_ok=False)
    for path in inputs:
        shutil.copyfile(path, work / path.name)

    config = work / "config" / "config.json"
    config.parent.mkdir()
    provider = dict(name="offline", active=True, comment="", source="", model="offline",
                    endpoint="http://127.0.0.1:1/v1/chat/completions", api_key="", insecure=False,
                    llmbin="", llmmodeldir="", llmparam=[])
    config.write_text(json.dumps(dict(provider="offline", providerlist=[provider], taskproviderlist=[],
                                      max_try_count=dict(max_workflow_fail=1, max_tool_call_fail=0),
                                      queue_length_max=20, queue_length_save=10, scanendfilter=[],
                                      scanfullfilter=[], writefilter=[], readfilter=[])))
    env = os.environ.copy()
    env.update({k: "1" for k in ("AIFIX_OFFLINE_REPLAY", "AIFIX_IDENTITY_REPLAY", "AIFIX_LLM_STRUCTURE",
                                "AIFIX_LLM_TABLE_ROLES", "AIFIX_SEMANTIC_VERIFY", "AIFIX_ASSERTION_VERIFY",
                                "AIFIX_RELATION_EXTRACT")})
    env.update(AIFIX_ANALYSIS_ONLY="0", AIFIX_COVERAGE_AUDIT_JSON=str(work / "audit.json"))
    if cache_model:
        env["AIFIX_ASSERTION_CACHE_MODEL"] = cache_model
    command = [bins / "aifix", "-c", config, "-f", ".", "-t", "extract_message_tables", "-a", source.name,
               "--document-wide", "generated"]
    run(command, work / "checkpoint.log", env, incompatible)
    outcome = {"input_hashes": hashes, "incompatible_checkpoint_rejected": incompatible}
    if not incompatible:
        tool = bins / "aifix_message_context"
        master = work / (source.stem + "_messages-json-ir")
        generated = work / "generated"
        snapshot = work / "audit.json.semantic-ir.json"
        run([tool, "--batch-json", source.name, snapshot, "republished"], work / "publish.log", env)
        if inventory(master) != inventory(work / "republished"):
            raise ValueError("Saved IR produced different master bytes")
        run([tool, "--generate-from-json", master / "manifest.json", "--output", "regenerated"],
            work / "generate.log", env)
        rust = inventory(generated, "*.rs")
        if rust != inventory(work / "regenerated", "*.rs"):
            raise ValueError("Saved master produced different Rust bytes")
        before = (inventory(master), inventory(generated), digest(snapshot))
        run(command, work / "repeat.log", env)
        if before != (inventory(master), inventory(generated), digest(snapshot)):
            raise ValueError("Repeated publication changed the IR, master, or output collection")
        outcome.update(rust_source_files=len(rust), master_manifest_sha256=digest(master / "manifest.json"),
                       semantic_ir_sha256=digest(snapshot), repeated_publication_identical=True)
    if hashes != {p.name: digest(work / p.name) for p in inputs} or hashes != {p.name: digest(p) for p in inputs}:
        raise ValueError("An input changed during qualification")
    print(json.dumps(outcome, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="Original Markdown with its unchanged checkpoint and sidecars")
    parser.add_argument("output", type=Path, help="New directory for the qualified replay")
    parser.add_argument("--bin-dir", type=Path, default=Path("target/release"))
    parser.add_argument("--cache-model", help="Original checkpoint model identifier")
    parser.add_argument("--expect-incompatible", action="store_true")
    args = parser.parse_args()
    qualify(args.source.resolve(), args.bin_dir.resolve(), args.output.resolve(), args.cache_model, args.expect_incompatible)
