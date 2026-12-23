#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Replay ordinary extraction for two case-sensitive selectors and run their external consumer."""
import argparse
import json
from pathlib import Path
import subprocess
import tarfile

from replay_completion_responses import replay

FIXTURE = Path(__file__).with_name("fixtures") / "wire-applicability-gauge.tar.xz"
CONSUMER = r'''
use gauge_messages::messages::{
    read_v2_entity_648::Message as Measurement,
    read_v2_entity_726::Message as Archive,
};

fn main() {
    let measurement = Measurement::new().unwrap();
    let archive = Archive::new().unwrap();
    assert_eq!(measurement.encode().as_bytes(), b"ReadV2\n");
    assert_eq!(archive.encode().as_bytes(), b"readV2\n");
    assert_eq!(Measurement::parse(b"ReadV2\n").unwrap(), measurement);
    assert_eq!(Archive::parse(b"readV2\n").unwrap(), archive);
    assert!(Measurement::parse(b"readV2\n").is_err());
    assert!(Archive::parse(b"ReadV2\n").is_err());
    for bytes in [b"READV2\n".as_slice(), b"ReadV2 3\n", b"readV2 3\n", b"ReadV2", b""] {
        assert!(Measurement::parse(bytes).is_err());
        assert!(Archive::parse(bytes).is_err());
    }
}
'''


def check_reacquisition(run, recovered):
    checkpoint, = (run / "document").glob("*.checkpoint.json")
    state = json.loads(checkpoint.read_bytes())
    rejected = state["staging_rejections"]
    assert [r["reason"] for r in rejected] == ["malformed_entry"] * 3
    assert [r.get("proposed_segment") for r in rejected] == (["S16", None, "S99"] if recovered else [None] * 3)
    facts = [fact for candidate in state["candidates"] for fact in candidate["facts"]]
    assert all(fact["statement"] not in ("Reassign all wire selectors to archived samples.",
                                          "Reject everything.") for fact in facts)
    quote = "The receiver must reject unexpected trailing fields and messages with missing required fields."
    selected = [fact for fact in facts if fact["statement"] == quote]
    assert len(selected) == int(recovered)
    if recovered:
        fact, = selected
        assert fact["source_byte_offset"] == fact["statement_byte_offset"] == 534
        assert fact["segment_id"] == "S16" and fact["evidence_quote"] == quote + "\n"
    ir = json.loads((run / "audit.json.semantic-ir.json").read_bytes())
    staged = [node for node in ir["graph"]["nodes"] if node["kind"] == "staged_assertion"
              and node["statement"] == quote]
    assert len(staged) == int(recovered)
    if recovered:
        assert staged[0]["proposed_scope"] == "unspecified"


def verify(tool, output, scenario):
    receipts = output / "fixture" / scenario
    count = len(list(receipts.glob("*.reply.json")))
    run = output / scenario
    assert replay(tool, receipts.parent / "gauge.md", receipts, run, 1, count, "fixture", fresh=True)
    generated = run / "document/generated"
    manifest = json.loads((generated / "manifest.json").read_bytes())
    passed = scenario not in ("baseline", "declined")
    counts = manifest["counts"]
    assert counts["complete_directional_payload_contracts"] == 2
    assert counts["independently_verified_scopes"] == counts["generated_artifacts"] == (2 if passed else 0)
    assert counts["failed_verification_scopes"] == 0
    assert sorted(row["names"][0] for row in manifest["messages"].values()) == ["ReadV2", "readV2"]
    if scenario.startswith("locator-"):
        check_reacquisition(run, scenario == "locator-control-after")
    crates = list(generated.glob("crate_*"))
    if passed:
        crate, = crates
        consumer = run / "consumer"
        (consumer / "src").mkdir(parents=True)
        dependency = json.dumps(str(crate))
        (consumer / "Cargo.toml").write_text(
            '[workspace]\n[package]\nname="gauge_oracle"\nversion="0.1.0"\nedition="2024"\n'
            f'[dependencies]\ngauge_messages={{path={dependency}}}\n'
        )
        (consumer / "src/main.rs").write_text(CONSUMER)
        subprocess.run(["cargo", "run", "--offline", "--quiet"], cwd=consumer, check=True)
    else:
        assert not crates
    print(scenario, count, "recorded requests,", counts["independently_verified_scopes"], "verified scopes")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--baseline", type=Path)
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    with tarfile.open(FIXTURE) as archive:
        archive.extractall(output / "fixture", filter="data")
    if args.baseline:
        verify(args.baseline.resolve(), output, "baseline")
        verify(args.baseline.resolve(), output, "locator-control-before")
    for mode in ("candidate", "declined", "locator-control-after"):
        verify(args.candidate.resolve(), output, mode)
