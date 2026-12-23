#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Withhold one archived shared wire audit in a controlled provider response history."""
import argparse
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from pathlib import Path
import tempfile
from threading import Thread

from replay_completion_responses import replay


def main(args):
    receipts = args.receipts.resolve()
    audited = json.loads((receipts / f"{args.audit:05}.request.json").read_bytes())
    original_reply = json.loads((receipts / f"{args.audit:05}.reply.json").read_bytes())
    assert json.loads(original_reply["choices"][0]["message"]["content"]) == {"entailed": True}
    criteria, source_context = audited["messages"][-1]["content"].strip().split("\n=== CONTEXT ===\n", 1)
    assert json.loads(source_context)["proposal"]["kind"] == "text_wire_syntax"
    counts = {"matched_review": 0, "declined_other_request": 0}

    class Fixture(BaseHTTPRequestHandler):
        def do_POST(self):
            request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            text = request["messages"][-1]["content"].strip()
            _, _, context = text.partition("\n=== CONTEXT ===\n")
            expected = "Review criteria\n" + criteria + "\n" + source_context
            same_audit = (request.get("model") == audited["model"] and request.get("grammar")
                          and context == expected and not args.decline_recovery)
            counts["matched_review" if same_audit else "declined_other_request"] += 1
            reply = {"choices": [{"index": 0, "finish_reason": "stop", "message": {
                "role": "assistant", "content": original_reply["choices"][0]["message"]["content"]
                if same_audit else "null"}}]}
            body = json.dumps(reply).encode()
            self.send_response(200)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *_):
            pass

    # Use the original response only for an exact match to the later bounded
    # audit of the same proposal, full cited excerpts and review criteria.
    output = args.output.resolve()
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        fixture = Path(tmp)
        for path in receipts.glob("*.json"):
            if path.name != f"{args.audit:05}.reply.json":
                (fixture / path.name).symlink_to(path)
        adverse = {"choices": [{"index": 0, "finish_reason": "stop", "message": {
            "role": "assistant", "content": "null"}}]}
        (fixture / f"{args.audit:05}.reply.json").write_text(json.dumps(adverse))
        with HTTPServer(("127.0.0.1", 0), Fixture) as server:
            Thread(target=server.serve_forever, daemon=True).start()
            try:
                ok = replay(args.tool.resolve(), args.source.resolve(), fixture, output, 1, args.last,
                            args.cache_model, fresh=not args.continue_checkpoint,
                            local_comparison_port=server.server_port, audit_cache_from=args.cache_from)
            finally:
                server.shutdown()
    # The comparison adapter labels unmatched responses as inference. All of
    # those responses came from this local fixture.
    result = json.loads((output / "result.json").read_bytes())
    result["controlled_responses"] = result.pop("inference_calls")
    result.update(mode="controlled_response_history", live_inference_calls=0,
                  substituted_archived_turn=args.audit, fallback=counts)
    (output / "result.json").write_text(json.dumps(result, indent=2) + "\n")
    return ok


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("tool", "source", "receipts", "output"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--audit", type=int, required=True)
    parser.add_argument("--last", type=int, required=True)
    parser.add_argument("--cache-model", required=True)
    parser.add_argument("--continue-checkpoint", action="store_true")
    parser.add_argument("--cache-from", type=Path)
    parser.add_argument("--decline-recovery", action="store_true")
    raise SystemExit(0 if main(parser.parse_args()) else 1)
