#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Exercise offline modes with a counting provider and freshly copied production inputs."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess

from replay_completion_responses import counted_offline_provider, sha
from typed_rust_codegen import inventory, verified_scopes


def copy_input(source, dest):
    dest.mkdir()
    document, = source.glob("*.md")
    paths = [document, *source.glob(document.stem + "_messages.v10.checkpoint*")]
    for item in paths:
        (shutil.copytree if item.is_dir() else shutil.copyfile)(item, dest / item.name)
    return dest / document.name


def run(args):
    out = args.output.resolve()
    out.mkdir()
    with counted_offline_provider() as (endpoint, requests):
        config = json.loads(args.config.read_bytes())
        for provider in config["providerlist"]:
            provider.update(endpoint=endpoint,
                            llmbin="", llmmodeldir="", llmparam=[], api_key="")
        config_path = out / "config/aifix/config.json"
        config_path.parent.mkdir(parents=True)
        config_path.write_text(json.dumps(config))
        env = dict(os.environ, XDG_CONFIG_HOME=str(out / "config"), AIFIX_IDENTITY_REPLAY="1", AIFIX_OFFLINE_REPLAY="1",
                   AIFIX_LLM_STRUCTURE="1", AIFIX_LLM_TABLE_ROLES="1", AIFIX_SEMANTIC_VERIFY="1",
                   AIFIX_ASSERTION_VERIFY="1", AIFIX_RELATION_EXTRACT="1", AIFIX_STRUCTURE_LLM_REPLAY="1",
                   AIFIX_ASSERTION_CACHE_MODEL=args.cache_model)
        counter = {}

        def invoke(name, argv, cwd, ok=True):
            before = len(requests)
            with (out / (name + ".log")).open("wb") as stream:
                p = subprocess.run(argv, cwd=cwd, env=env, stdout=stream, stderr=subprocess.STDOUT)
            counter[name] = dict(exit=p.returncode, provider_requests=len(requests) - before)
            assert (p.returncode == 0) == ok and len(requests) == before, name

        try:
            document = copy_input(args.document, out / "document")
            work = document.parent
            original_inputs = inventory(work)
            checkpoint, = work.glob("*.checkpoint.json")
            env["AIFIX_COVERAGE_AUDIT_JSON"] = str(out / "audit.json")
            cli = [args.aifix.resolve(), "-c", config_path, "-f", ".", "-t", "extract_message_tables", "-a", document.name]
            master = work / (document.stem + "_messages-json-ir")
            invoke("graph", cli + ["--graph-only"], work)
            assert (out / "audit.json.semantic-ir.json").is_file() and not master.exists()
            invoke("no-codegen", cli + ["--document-wide", "generated", "--no-codegen"], work)
            assert (master / "manifest.json").is_file() and not (work / "generated").exists()
            before = inventory(master)
            for name in ("offline", "repeat"):
                invoke(name, cli + ["--document-wide", "generated"], work)
                assert inventory(master) == before and sha(checkpoint) == original_inputs[checkpoint.name]
                package = work / "generated"
                report = json.loads((package / "manifest.json").read_bytes())
                files = inventory(package / report["cargo_crate"]["path"])
                if name == "offline":
                    initial = files
                assert files == initial
            replay_inputs = {name: digest for name, digest in inventory(work).items()
                             if name == document.name or name.startswith(document.stem + "_messages.v10.checkpoint")}
            assert replay_inputs == original_inputs
            independent = out / "standalone"
            independent.mkdir()
            shutil.copytree(master, independent / "collection")
            def regenerate(name, options):
                invoke(name, [args.context.resolve(), "--generate-from-json", "collection/manifest.json",
                              "--output", name, *options], independent)
                return json.loads((independent / name / "manifest.json").read_bytes())

            full = regenerate("json-only", [])
            assert verified_scopes(full) == verified_scopes(report)
            assert inventory(independent / "json-only" / full["cargo_crate"]["path"]) == initial
            owners = {"r": "entity:114705", "w": "entity:120709", "y": "entity:123964",
                      "R": "entity:81733", "q": "entity:111839", "W": "entity:86518",
                      "C": "entity:69003", "c": "entity:91782"}
            for name, owner in owners.items():
                label = "select-" + ("uppercase-" if name.isupper() else "") + name
                named = regenerate(label, ["--message", name])
                by_id = regenerate(label + "-id", ["--message", owner])
                assert list(named["messages"]) == [owner] and named == by_id, (name, owner)
                assert verified_scopes(named) == {s for s in verified_scopes(full) if s[0] == owner}
            incompatible = copy_input(args.incompatible, out / "incompatible")
            prior = inventory(incompatible.parent)
            cli[-1] = incompatible.name
            invoke("incompatible", cli + ["--document-wide", "generated"], incompatible.parent, ok=False)
            assert inventory(incompatible.parent) == prior
            assert "has schema 35; expected 36" in (out / "incompatible.log").read_text()
        finally:
            (out / "results.json").write_text(json.dumps(counter, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ["aifix", "context", "config", "document", "incompatible", "output"]:
        parser.add_argument(key, type=Path)
    parser.add_argument("--cache-model", required=True)
    run(parser.parse_args())
