#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0

import hashlib
import json
import shutil
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from types import SimpleNamespace

from semantic_field_history import compare_completed_publications, verify_fixture
from semantic_loss_ledger import STAGES, align_reference_turns, checkpoint_review, compare_ledgers, disposition, observation, source_passages, summarize
from typed_rust_codegen import generation_fingerprint, snapshot_independent_metadata


class EvidenceArchive:
    def turn(self, number):
        passages = {1: ["exact key="], 2: ["unit declaration"], 3: ["exact key=", "unit declaration"]}
        return {"turn": number, "passages": passages[number], "reply": "{invalid schema"}


def trace(key, observations):
    stages = {name: {"state": observations.get(name, "unknown")} for name in STAGES}
    return {"key": key, "stages": stages, **disposition(stages)}


class LedgerTest(unittest.TestCase):
    def test_only_the_validated_snapshot_can_change_in_package_metadata(self):
        def publication(folder, snapshot, instructions, api_version):
            folder.mkdir(exist_ok=True)
            master = folder / "manifest.json"
            master.write_text(json.dumps({"semantic_ir": snapshot + "/semantic-ir.json"}))
            readme = f"{instructions}. Validated JSON master snapshot `{snapshot}`.".encode()
            (folder / "README.md").write_bytes(readme)
            (folder / "generation.json").write_text(json.dumps({
                "master_snapshot": snapshot, "runtime_api_version": api_version,
                "file_fingerprints": {"README.md": generation_fingerprint(readme)},
            }))
            return snapshot_independent_metadata(folder, master)

        with TemporaryDirectory(dir=Path.cwd()) as temp:
            path = Path(temp)
            baseline = publication(path / "old", "snapshot_a", "Use version one", 1)
            latest = path / "new"
            self.assertEqual(publication(latest, "snapshot_b", "Use version one", 1), baseline)
            self.assertNotEqual(publication(latest, "snapshot_b", "Changed instructions", 1), baseline)
            self.assertNotEqual(publication(latest, "snapshot_b", "Use version one", 2), baseline)
            (latest / "README.md").write_text("stale snapshot reference")
            with self.assertRaises(AssertionError):
                snapshot_independent_metadata(latest, latest / "manifest.json")

    def test_repeat_compares_source_and_package_bytes_and_skips_only_completion_metadata(self):
        with TemporaryDirectory(dir=Path.cwd()) as temp:
            before, after = (Path(temp) / name for name in ("fresh", "repeat"))
            master = before / "document/protocol-json-ir"
            generated = before / "document/generated"
            master.mkdir(parents=True)
            (master / "source.md").write_text("source")
            (generated / "crate").mkdir(parents=True)
            (generated / "crate/lib.rs").write_text("pub fn read() {}")
            manifest = {"completion": {}, "cargo_crate": {"path": "crate"},
                        "messages": {"x": {"scopes": {}}}, "shared_transport_scopes": {}}
            (generated / "manifest.json").write_text(json.dumps(manifest))
            shutil.copytree(before, after)
            manifest["completion"] = {"attempts": 2}
            other = after / "document/generated/manifest.json"
            other.write_text(json.dumps(manifest))
            self.assertEqual(compare_completed_publications(before, after)["crate"], 1)
            for path in (after / "document/protocol-json-ir/source.md", other.parent / "crate/lib.rs"):
                original = path.read_bytes()
                path.write_bytes(original + b"changed")
                with self.assertRaises(AssertionError):
                    compare_completed_publications(before, after)
                path.write_bytes(original)
            manifest["messages"]["x"]["scopes"]["wire"] = {"ready": True}
            other.write_text(json.dumps(manifest))
            with self.assertRaises(AssertionError):
                compare_completed_publications(before, after)

    def test_portable_streams_reject_changed_bytes_and_false_origins(self):
        with TemporaryDirectory(dir=Path.cwd()) as temp:
            root = Path(temp)
            manifest = {}
            for series, values in {"control": ["a"], "candidate": ["a", "b"],
                                   "repeat": ["c"], "resumed": ["b", "c"]}.items():
                directory = root / series
                directory.mkdir()
                hashes = {}
                for n, value in enumerate(values, 1):
                    for kind in ("request", "reply"):
                        name = f"{n:05}.{kind}.json"
                        data = json.dumps([value, kind]).encode()
                        (directory / name).write_bytes(data)
                        hashes[name] = hashlib.sha256(data).hexdigest()
                manifest[series] = {"requests": len(values), "receipt_bytes": hashes}
            (root / "histories.json").write_text(json.dumps(manifest))
            def origins(series, indices):
                (root / f"{series}-origins.jsonl").write_text("".join(
                    json.dumps({"turn": i, "recorded_turn": j, "status": 200}) + "\n"
                    for i, j in enumerate(indices, 1)))
            origins("candidate", [1, None])
            origins("resumed", [2, 3])
            self.assertEqual(verify_fixture(root)["resumed"], {"matched": 2, "new": 0})
            origins("resumed", [1, 3])
            with self.assertRaises(AssertionError):
                verify_fixture(root)
            origins("resumed", [2, 3])
            (root / "control/00001.reply.json").write_text("altered")
            with self.assertRaises(AssertionError):
                verify_fixture(root)

    def test_only_original_numbered_passages_qualify_when_the_prompt_appends_a_proposal(self):
        content = 'Review\n=== CONTEXT ===\n{"numbered_excerpts":[{"n":1,"text":"The \\"a\\" field."}]}'
        request = content + '\n{"position":0}\nProposed field: {"unit":"invented"}'
        self.assertEqual(source_passages(request), ['The "a" field.'])
        self.assertEqual(source_passages("Quoted source\nClaim\nOnly in the proposal"), ["Quoted source"])

    def test_shifted_reference_requires_identical_requests_and_answers_including_duplicate_counts(self):
        def archive(*pairs):
            def turn(n):
                body, answer = pairs[n - 1]
                return {"request_sha256": body, "reply": answer}
            return SimpleNamespace(numbers=range(1, len(pairs) + 1), turn=turn)
        a, b = ("body-a", "accepted"), ("body-b", "declined")
        original = archive(a, b, a)
        self.assertEqual(align_reference_turns(original, archive(b, a, ("new", "true"), a), {2, 3}),
                         {2: 1, 3: 4})
        for altered in [archive(a, a), archive(a, ("body-b", "accepted"), a),
                        archive(a, b), archive(a, b, a, a)]:
            with self.assertRaises(ValueError):
                align_reference_turns(original, altered, {2, 3})

    def test_only_first_loss_counts_and_recovery_has_a_separate_final_state(self):
        traces = [
            trace(("set", "outgoing", 1, "key", "always"), {
                "proposal_context": "lost", "raw_proposal": "lost", "json_master": "unresolved",
            }),
            trace(("Set", "outgoing", 1, "key", "always"), {
                "raw_proposal": "divergent", "independent_review": "correct_rejection", "json_master": "retained",
            }),
            trace(("set", "outgoing", 2, "key", "always"), {"json_master": "correct_rejection"}),
            trace(("set", "response", 1, "key", "always"), {"json_master": "alternate"}),
            trace(("set", "response", 1, "key", "when enabled"), {}),
            trace(("set", "outgoing", 3, "key", "always"), {"json_master": "lost"}),
        ]
        totals = summarize(traces)
        self.assertEqual(totals["properties"], 6)
        self.assertEqual(totals["first_losses"], {"proposal_context": 1, "raw_proposal": 1, "json_master": 1})
        self.assertEqual(totals["final"], {
            "unresolved": 1, "recovered": 1, "correct_rejection": 1, "alternate": 1, "unknown": 1, "lost": 1,
        })
        with self.assertRaises(ValueError):
            summarize([*traces, traces[0]])

    def test_context_coverage_requires_witnesses_in_the_same_request(self):
        archive = EvidenceArchive()
        witnesses = [{"quote": "exact key="}, {"quote": "unit declaration"}]
        calls = {}
        split = observation({"state": "lost", "turns": [1, 2, 1], "witnesses": [0, 1]}, archive, witnesses, calls)
        self.assertEqual(split["context_coverage"], {"1": [0], "2": [1]})
        self.assertEqual(len(calls), 2)
        with self.assertRaises(AssertionError):
            observation({"state": "retained", "turns": [1, 2], "witnesses": [0, 1]}, archive, witnesses, calls)
        valid = observation({"state": "alternate", "turns": [3], "witnesses": [0, 1]}, archive, witnesses, calls)
        self.assertEqual(valid["context_coverage"], {"3": [0, 1]})
        malformed = observation({"state": "lost", "turns": [3], "reply_contains": "{invalid"}, archive, witnesses, calls)
        self.assertEqual(malformed["state"], "lost")
        self.assertEqual(len(calls), 3)

    def test_comparison_preserves_case_and_rejects_mismatched_expectations(self):
        before = trace(("set", "outgoing", 1, "unit", "always"), {"json_master": "unresolved"})
        after = trace(("set", "outgoing", 1, "unit", "always"), {"json_master": "alternate"})
        before["expected"] = after["expected"] = "seconds"
        old = {"source_sha256": "identical", "properties": [before]}
        new = {"source_sha256": "identical", "properties": [after]}
        changes, = compare_ledgers(old, new)
        self.assertEqual(changes["stage_changes"], {"json_master": ["unresolved", "alternate"]})
        after["key"] = ("Set", *after["key"][1:])
        with self.assertRaises(ValueError):
            compare_ledgers(old, new)

    def test_comparison_reports_mutated_values_even_when_disposition_is_unchanged(self):
        key = ("set", "outgoing", 1, "unit", "always")
        before = trace(key, {"json_master": "divergent"})
        after = trace(key, {"json_master": "divergent"})
        before["expected"] = after["expected"] = "seconds"
        before["stages"]["json_master"].update(
            finding={"fact": {"unit": "hours"}}, evidence=["e:1:4", "e:7:8"])
        after["stages"]["json_master"].update(
            finding={"fact": {"unit": "minutes"}}, evidence=["e:7:8", "e:1:4", "e:1:4"])
        change, = compare_ledgers(
            {"source_sha256": "identical", "properties": [before]},
            {"source_sha256": "identical", "properties": [after]},
        )
        self.assertEqual(change["stage_changes"], {})
        self.assertEqual(change["record_changes"], {
            "json_master": {"finding": [{"fact": {"unit": "hours"}}, {"fact": {"unit": "minutes"}}]}
        })

    def test_scoped_review_requires_the_recorded_decision_and_checkpoint_outcome(self):
        class ReviewArchive:
            def turn(self, number):
                return {"reply": {1: '{"entailed":false}', 2: '{"entailed":true}'}[number]}

        rejected = {"status": "exhausted", "reason": "independent_payload_review_rejected"}
        cases = [(1, rejected, "lost"), (2, {"status": "admitted"}, "retained"),
                 (2, rejected, "unknown")]
        for turn, outcome, expected in cases:
            stage = {"completion_target": "target", "turns": [turn], "state": "unknown"}
            checkpoint_review(stage, ReviewArchive(), {"target": {"outcome": outcome}})
            self.assertEqual(stage["state"], expected)


if __name__ == "__main__":
    unittest.main()
