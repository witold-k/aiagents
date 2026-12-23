#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Continue a copied checkpoint with exact, ordered HTTP response receipts and no inference."""
import argparse
from collections import defaultdict, deque
from contextlib import contextmanager
import hashlib
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import shutil
import subprocess
from threading import Thread
from time import monotonic


PATH_ARGUMENTS = ("tool", "source", "receipts", "output")


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


@contextmanager
def counted_offline_provider():
    """Reject and count HTTP requests without contacting a model."""
    requests = []

    class Counter(BaseHTTPRequestHandler):
        def parse_request(self):
            valid = super().parse_request()
            if valid:
                requests.append((self.command, self.path))
            return valid

        def do_POST(self):
            self.send_error(503, "Offline mode attempted an inference call")

        def log_message(self, *_):
            pass

    with HTTPServer(("127.0.0.1", 0), Counter) as server:
        thread = Thread(target=server.serve_forever, kwargs={"poll_interval": 0.1}, daemon=True)
        thread.start()
        try:
            yield f"http://127.0.0.1:{server.server_port}/v1/chat/completions", requests
        finally:
            server.shutdown()
            thread.join()


def replay(tool, source, receipts, output, first, last, cache_model, fresh=False, provider_name="recorded",
           interrupt_at_end=False, audit_cache_from=None, local_comparison_port=None):
    if local_comparison_port is not None and interrupt_at_end:
        raise ValueError("The local comparison cannot simulate an ordered replay interruption")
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
    if audit_cache_from is not None:
        receipts_dir = source.parent / (source.stem + "_messages.v10.checkpoint.diagnostic-receipts")
        if receipts_dir.is_dir():
            shutil.copytree(receipts_dir, document / receipts_dir.name)
        for name in ("assertion-cache", "assertion-verification", "relation-cache", "table-roles",
                     "candidate-equivalence", "semantic-verification", "semantic-review"):
            cache = audit_cache_from / f"audit.json.{name}.json"
            if cache.is_file():
                shutil.copyfile(cache, output / cache.name)
    disconnects = []
    next_index = first
    mismatches = []
    model = json.loads((receipts / f"{first:05}.request.json").read_bytes())["model"]
    comparison = None
    origins = []
    started = monotonic()
    if local_comparison_port is not None:
        comparison = output / "receipts"
        comparison.mkdir()
        matches = defaultdict(deque)
        for n in range(first, last + 1):
            request = json.loads((receipts / f"{n:05}.request.json").read_bytes())
            matches[json.dumps(request, sort_keys=True)].append(n)

    class SavedResponses(BaseHTTPRequestHandler):
        def do_POST(self):
            nonlocal next_index
            raw = self.rfile.read(int(self.headers["Content-Length"]))
            request = json.loads(raw)
            if comparison is not None:
                self.reply_for_comparison(raw, request)
                return
            expected = receipts / f"{next_index:05}.request.json"
            if (interrupt_at_end and next_index == last + 1 and expected.is_file()
                    and request == json.loads(expected.read_bytes())):
                disconnects.append(next_index)
                self.send_error(503, "Recorded qualification interruption")
                return
            if next_index > last or request != json.loads(expected.read_bytes()):
                mismatches.append(next_index)
                actual = output / f"mismatch-{len(mismatches):03}-{next_index:05}.request.json"
                actual.write_text(json.dumps(request, indent=2, ensure_ascii=False) + "\n")
                self.send_error(409, "Request differs from recorded input")
                return
            response = (receipts / f"{next_index:05}.reply.json").read_bytes()
            next_index += 1
            self.respond(200, response)

        def reply_for_comparison(self, raw, request):
            turn = len(origins) + 1
            (comparison / f"{turn:05}.request.json").write_bytes(raw)
            found = matches[json.dumps(request, sort_keys=True)]
            if found:
                original = found.popleft()
                status, response = 200, (receipts / f"{original:05}.reply.json").read_bytes()
            else:
                original = None
                connection = HTTPConnection("127.0.0.1", local_comparison_port, timeout=600)
                try:
                    connection.request("POST", self.path, raw, {"Content-Type": "application/json"})
                    result = connection.getresponse()
                    status, response = result.status, result.read()
                except OSError as error:
                    status, response = 503, json.dumps({"error": str(error)}).encode()
                finally:
                    connection.close()
            (comparison / f"{turn:05}.reply.json").write_bytes(response)
            origin = {"turn": turn, "recorded_turn": original, "status": status}
            origins.append(origin)
            with (output / "call-origins.jsonl").open("a") as stream:
                stream.write(json.dumps(origin) + "\n")
            self.respond(status, response)

        def respond(self, status, response):
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(response)))
            self.end_headers()
            self.wfile.write(response)

        def log_message(self, *_):
            pass

    with HTTPServer(("127.0.0.1", 0), SavedResponses) as server:
        Thread(target=server.serve_forever, daemon=True).start()
        provider = {
            "name": provider_name, "active": True, "comment": "", "source": "", "model": model,
            "api_key": "", "endpoint": f"http://127.0.0.1:{server.server_port}/v1/chat/completions",
            "insecure": False, "llmbin": "", "llmmodeldir": "", "llmparam": [],
        }
        config = output / "config" / "config.json"
        config.parent.mkdir()
        config.write_text(json.dumps({
            "provider": provider_name, "providerlist": [provider], "taskproviderlist": [],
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
    if comparison is not None:
        result.update(mode="exact_request_matches_and_local_inference", elapsed_seconds=monotonic() - started,
                      replayed=sum(row["recorded_turn"] is not None for row in origins),
                      inference_calls=sum(row["recorded_turn"] is None for row in origins),
                      provider_errors=sum(row["status"] != 200 for row in origins))
    if interrupt_at_end:
        result["simulated_disconnects"] = disconnects
    (output / "result.json").write_text(json.dumps(result, indent=2) + "\n")
    if comparison is not None:
        return status == 0 and result["provider_errors"] == 0
    if interrupt_at_end:
        manifest = document / "generated/manifest.json"
        if status == 0 or not disconnects or not manifest.is_file():
            return False
        state = json.loads(manifest.read_bytes())["completion"]["termination"]["classification"]
        return state == "provider_interruption" and not mismatches and next_index == last + 1
    return status == 0 and not mismatches and next_index == last + 1


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in PATH_ARGUMENTS:
        parser.add_argument(name, type=Path)
    parser.add_argument("first", type=int)
    parser.add_argument("last", type=int)
    parser.add_argument("--cache-model", required=True)
    parser.add_argument("--fresh", action="store_true", help="Copy only the original document and replay every extraction request")
    parser.add_argument("--provider-name", default="recorded", help="Identity recorded in the checkpoint inference profile")
    parser.add_argument("--audit-cache-from", type=Path, help="Copy retained audit caches and diagnostic receipts for matched continuation")
    parser.add_argument("--interrupt-at-end", action="store_true",
                        help="Return a controlled 503 for the first exact request after the recorded prefix")
    parser.add_argument("--local-comparison-port", type=int,
                        help="Use exact request matches once each, and record new calls to this loopback model port")
    args = parser.parse_args()
    paths = [getattr(args, name).resolve() for name in PATH_ARGUMENTS]
    raise SystemExit(0 if replay(*paths, args.first, args.last, args.cache_model, fresh=args.fresh,
                                 provider_name=args.provider_name, interrupt_at_end=args.interrupt_at_end,
                                 local_comparison_port=args.local_comparison_port,
                                 audit_cache_from=args.audit_cache_from) else 1)
