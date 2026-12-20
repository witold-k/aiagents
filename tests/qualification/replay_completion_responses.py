#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Continue a copied checkpoint with exact, ordered HTTP response receipts and no inference."""
import argparse
import hashlib
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import shutil
import subprocess
from threading import Thread


PATH_ARGUMENTS = ("tool", "source", "receipts", "output")


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def replay(tool, source, receipts, output, first, last, cache_model, fresh=False):
    output.mkdir(parents=True, exist_ok=False)
    document = output / "document"
    document.mkdir()
    inputs = [source]
    if not fresh:
        inputs.extend(sorted(source.parent.glob(source.stem + "_messages.v10.checkpoint*.json")))
    if not fresh and source.with_name(source.stem + "_messages.v10.checkpoint.json") not in inputs:
        raise ValueError("A compatible checkpoint is required")
    hashes = {path.name: sha(path) for path in inputs}
    for path in inputs:
        shutil.copyfile(path, document / path.name)
    next_index = first
    mismatches = []
    model = json.loads((receipts / f"{first:05}.request.json").read_bytes())["model"]

    class SavedResponses(BaseHTTPRequestHandler):
        def do_POST(self):
            nonlocal next_index
            request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            expected = receipts / f"{next_index:05}.request.json"
            if next_index > last or request != json.loads(expected.read_bytes()):
                mismatches.append(next_index)
                self.send_error(409, "Request differs from recorded input")
                return
            response = (receipts / f"{next_index:05}.reply.json").read_bytes()
            next_index += 1
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(response)))
            self.end_headers()
            self.wfile.write(response)

        def log_message(self, *_):
            pass

    with HTTPServer(("127.0.0.1", 0), SavedResponses) as server:
        Thread(target=server.serve_forever, daemon=True).start()
        provider = {
            "name": "recorded", "active": True, "comment": "", "source": "", "model": model,
            "api_key": "", "endpoint": f"http://127.0.0.1:{server.server_port}/v1/chat/completions",
            "insecure": False, "llmbin": "", "llmmodeldir": "", "llmparam": [],
        }
        config = output / "config.json"
        config.write_text(json.dumps({
            "provider": "recorded", "providerlist": [provider], "taskproviderlist": [],
            "max_try_count": {"max_workflow_fail": 1, "max_tool_call_fail": 0},
            "queue_length_max": 20, "queue_length_save": 10, "scanendfilter": [],
            "scanfullfilter": [], "writefilter": [], "readfilter": [],
        }))
        env = dict(
            os.environ, AIFIX_COVERAGE_AUDIT_JSON=str(output / "audit.json"),
            AIFIX_ASSERTION_CACHE_MODEL=cache_model, AIFIX_ANALYSIS_ONLY="0",
            AIFIX_IDENTITY_REPLAY="0", AIFIX_OFFLINE_REPLAY="0", AIFIX_EXPORT_PARAMETER_INVENTORY="0",
            AIFIX_STRUCTURE_LLM_REPLAY="0", AIFIX_LLM_TABLE_ROLES="1", AIFIX_LLM_STRUCTURE="1",
            AIFIX_SEMANTIC_VERIFY="1", AIFIX_ASSERTION_VERIFY="1", AIFIX_RELATION_EXTRACT="1",
        )
        try:
            with (output / "run.log").open("wb") as stream:
                status = subprocess.run(
                    [tool, "-c", config, "-f", ".", "-t", "extract_message_tables",
                     "-a", source.name, "--document-wide", "generated"],
                    cwd=document, env=env, stdout=stream, stderr=subprocess.STDOUT,
                ).returncode
        finally:
            server.shutdown()
    assert hashes == {path.name: sha(path) for path in inputs}
    result = dict(exit=status, starting_input="source_only" if fresh else "compatible_checkpoint", tool_sha256=sha(tool), input_hashes=hashes, first=first, last=last,
                  replayed=next_index - first, mismatches=mismatches, inference_calls=0)
    (output / "result.json").write_text(json.dumps(result, indent=2) + "\n")
    return status == 0 and not mismatches and next_index == last + 1


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in PATH_ARGUMENTS:
        parser.add_argument(name, type=Path)
    parser.add_argument("first", type=int)
    parser.add_argument("last", type=int)
    parser.add_argument("--cache-model", required=True)
    parser.add_argument("--fresh", action="store_true", help="Copy only the original document and replay every extraction request")
    args = parser.parse_args()
    paths = [getattr(args, name).resolve() for name in PATH_ARGUMENTS]
    raise SystemExit(0 if replay(*paths, args.first, args.last, args.cache_model, args.fresh) else 1)
