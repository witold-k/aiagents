#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Compare archived compatible checkpoints with inference disabled on both binaries."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import shutil

from replay_semantic_collection import digest, run
from replay_completion_responses import counted_offline_provider
from typed_rust_codegen import verified_scopes


def read(path):
    return json.loads(path.read_bytes())


def compare_records(old, new, batch, source):
    """The one revised finding in the revision F corpus gains a witnessed case conflict."""
    assert old.keys() <= new.keys(), "Prior semantic records disappeared"
    changes = {}
    for key, before in old.items():
        after = new[key]
        if before == after:
            continue
        prefix, _, subject = key.partition(":")
        entity, _, suffix = subject.rpartition(":")
        assert prefix == "message_semantic" and suffix == "source_payload_issue", key
        assert batch["messages"][entity]["names"] == ["W"], key
        assert before["requires"] == after["requires"] and set(before["evidence"]) < set(after["evidence"]), key
        left, right = before["finding"], after["finding"]
        assert (left["status"], right["status"]) == ("unknown", "conflicting"), key
        assert right["issue"].startswith(left["issue"]) and "leapNotify" in right["issue"], key
        witnesses = []
        for ref in after["evidence"]:
            tag, start, end = ref.split(":")
            assert tag == "evidence" and 0 <= int(start) < int(end) <= len(source), ref
            witnesses.append(source[int(start):int(end)].decode())
        assert any("lastMinOfDay59Sec,notInSync}" in quote for quote in witnesses), key
        assert any("notinSync = Not in sync" in quote for quote in witnesses), key
        changes[key] = (left["status"], right["status"])
    return changes


def identical_graph(old, new, source):
    assert old["graph"] == new["graph"]


def qualify(original, tools, root, config, model, compare=compare_records, compare_graph=identical_graph):
    doc, checkpoint = original, original.with_name(original.stem + "_messages.v10.checkpoint.json")
    inputs = [doc, *sorted(doc.parent.glob(doc.stem + "_messages.v10.checkpoint*.json"))]
    hashes = {p.name: digest(p) for p in inputs}
    case = root / hashes[checkpoint.name]
    data = {}
    measured_calls = {}
    for revision, binary in tools.items():
        dest = case / revision
        dest.mkdir(parents=True)
        for path in inputs:
            shutil.copyfile(path, dest / path.name)
        env = dict(os.environ, AIFIX_OFFLINE_REPLAY="1", AIFIX_IDENTITY_REPLAY="1",
                   AIFIX_ANALYSIS_ONLY="0", AIFIX_ASSERTION_CACHE_MODEL=model,
                   AIFIX_COVERAGE_AUDIT_JSON=str(dest / "audit.json"))
        with counted_offline_provider() as (endpoint, requests):
            cfg = read(config)
            cfg["providerlist"][0]["endpoint"] = endpoint
            provider_config = case / f"{revision}-provider.json"
            provider_config.write_text(json.dumps(cfg))
            try:
                run([binary, "-c", provider_config, "-f", ".", "-t", "extract_message_tables", "-a", doc.name,
                     "--document-wide", "generated"], dest / "run.log", env)
            finally:
                (dest / "provider-requests.json").write_text(json.dumps(requests) + "\n")
            measured_calls[revision] = len(requests)
            assert not requests, (case.name, revision, requests)
        assert hashes == {p.name: digest(dest / p.name) for p in inputs}
        report = read(dest / "generated/manifest.json")
        assert report["counts"]["failed_verification_scopes"] == report["counts"]["llm_code_generation_calls"] == 0
        master = dest / (doc.stem + "_messages-json-ir")
        manifest = read(master / "manifest.json")
        ir = read(master / manifest["semantic_ir"])
        data[revision] = report, ir
    assert hashes == {p.name: digest(p) for p in inputs}
    before, old = data["baseline"]
    after, new = data["candidate"]
    assert verified_scopes(before) == verified_scopes(after), case.name
    assert old["message_index"] == new["message_index"]
    compare_graph(old, new, doc.read_bytes())
    original_facts = old["message_semantics"]
    facts = new["message_semantics"]
    changes = compare(original_facts, facts, after, doc.read_bytes())
    return case.name, {"input_hashes": hashes, "verified_scopes": len(verified_scopes(after)),
                       "verified_codecs": sorted(name for row in after["messages"].values()
                                                 if row["scopes"]["text_frame_codec"].get("independent_verification") == "verified"
                                                 for name in row["names"]),
                       "previous_records": len(original_facts), "candidate_records": len(facts),
                       "added_records": sorted(facts.keys() - original_facts.keys()),
                       "revised_findings": changes, "withdrawn_records": [],
                       "provider_calls": sum(measured_calls.values()), "provider_calls_by_revision": measured_calls}


def main(compare=compare_records, compare_graph=identical_graph):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("sources", type=Path, help="JSON array of source paths next to their saved checkpoints")
    parser.add_argument("output", type=Path)
    parser.add_argument("--cache-model", required=True)
    parser.add_argument("--jobs", type=int, default=1)
    args = parser.parse_args()
    root = args.output.resolve()
    root.mkdir()
    config = root / "offline.json"
    provider = dict(name="offline", active=True, comment="", source="", model="offline",
                    endpoint="http://127.0.0.1:1/v1/chat/completions", api_key="", insecure=False,
                    llmbin="", llmmodeldir="", llmparam=[])
    config.write_text(json.dumps(dict(provider="offline", providerlist=[provider], taskproviderlist=[],
                                      max_try_count=dict(max_workflow_fail=1, max_tool_call_fail=0),
                                      queue_length_max=20, queue_length_save=10, scanendfilter=[],
                                      scanfullfilter=[], writefilter=[], readfilter=[])))
    tools = {"baseline": args.baseline.resolve(), "candidate": args.candidate.resolve()}
    sources = [Path(s).resolve() for s in read(args.sources)]
    with ThreadPoolExecutor(max_workers=args.jobs) as executor:
        results = dict(executor.map(lambda source: qualify(source, tools, root, config, args.cache_model, compare, compare_graph), sources))
    print(json.dumps(results, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
