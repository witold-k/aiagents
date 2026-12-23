#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Suppress the original r discovery response, then replay each observed branch strictly in order."""
import argparse
import json
import lzma
from pathlib import Path
import shutil

from replay_completion_responses import replay
from source_driven_contracts import check, read
from source_driven_history import combined_receipts, unpack


def run(tool, output, stage):
    fixture, inputs, metadata, source = unpack(output)
    ordinary, _ = combined_receipts(fixture, inputs, output, metadata["last"])
    dataset = json.loads(lzma.decompress(fixture.with_name("source-driven-adverse.json.xz").read_bytes()))
    turns = dataset["histories"][stage]["turns"]
    assert turns[:25] == list(range(1, 26)) and turns[25] == "reject_original_26"
    branch = output / "adverse-receipts"
    branch.mkdir()
    for i, original in enumerate(turns, 1):
        for suffix in ["request", "reply"]:
            path = branch / f"{i:05}.{suffix}.json"
            if isinstance(original, int):
                shutil.copyfile(ordinary / f"{original:05}.{suffix}.json", path)
            elif original == "reject_original_26":
                if suffix == "request":
                    shutil.copyfile(ordinary / "00026.request.json", path)
                else:
                    path.write_text(dataset["extra"]["adverse_reply"])
            else:
                assert i == 27 and original == stage
                path.write_text(dataset["extra"][stage][suffix])
    outcome = output / "continuation"
    assert replay(tool, source, branch, outcome, 1, len(turns), metadata["cache_model"],
                  provider_name=metadata["provider"], audit_cache_from=inputs)
    if stage != "control":
        plan = read(outcome / "audit.json.source-plan.json")
        row, = [v for v in plan["source_occurrences"] if v["source"]["token"] == "r" and
                v["source"]["role"] == "declaration_candidate"]
        review, = row["focused_reviews"]
        assert row["source"]["span"] == dict(start=114705, end=114706)
        if stage == "caption-origin":
            assert row["outcome"] == "represented" and review["decision"] == dict(role="operative_row", name="r")
            assert row["source"]["caption_origin"] == [dict(start=91343, end=91375), dict(start=91377, end=91413),
                                                       dict(start=91422, end=91523)]
            check(outcome / "document", output / "consumer")
            return
        assert row["outcome"] == "expected_but_missing" and review["decision"] == dict(role="other")
    report = read(outcome / "document/generated/manifest.json")
    verified = sorted((v["names"][0], kind) for v in report["messages"].values()
                      for kind, scope in v["scopes"].items() if scope.get("independent_verification") == "verified")
    assert verified == sorted([(name, "text_frame_codec") for name in "AaBcEFGKMPS"] + [("a", "wire")])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tool", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--stage", choices=("control", "local-headings", "caption-origin"), default="caption-origin")
    args = parser.parse_args()
    run(args.tool.resolve(), args.output.resolve(), args.stage)
