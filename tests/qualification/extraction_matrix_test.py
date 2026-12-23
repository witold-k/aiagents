#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Exercise matched plans, case-sensitive source grading, and strict receipt replay."""

import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from extraction_dossier_ablation import CONTEXT_MARKER, augment
from extraction_matrix import (Receipts, fragment_index, grade, load_reference, parse_claims,
                               payload_reference_results, plans, supplied_fragments)
from extraction_pilot import digest, write


class ExtractionMatrixTest(unittest.TestCase):
    def setUp(self):
        fixtures = Path(__file__).with_name("fixtures")
        self.source = (fixtures / "extraction-matrix-synthetic.md").read_bytes()
        self.config = load_reference(fixtures / "extraction-matrix-synthetic.json")
        self.comparisons = list(plans(self.config, self.source, {}))
        self.fragments = fragment_index(self.source, self.comparisons)

    def grade(self, owner, prop, value, references, citations="ids", layout="envelope"):
        data = [dict(owner=owner, property=prop, value=value, evidence=references)]
        content = json.dumps(data if layout == "array" else {"claims": data})
        claims, conforming = parse_claims(content, "envelope")
        ranges = [(0, len(self.source))]
        rows, _ = grade(self.config, self.source, [(owner, prop)], ranges,
                        supplied_fragments(self.fragments, ranges), citations, claims, conforming)
        return rows[0]

    def test_primary_granularity_plans_hold_original_evidence_constant(self):
        comparable = [(mode, ranges) for mode, _, ranges in self.comparisons if mode.endswith("-common")]
        self.assertEqual(len({tuple(ranges) for _, ranges in comparable}), 1)
        self.assertEqual({mode for mode, _ in comparable}, {"property-common", "message-common", "section-common"})
        dossier = next(ranges for mode, targets, ranges in self.comparisons
                       if mode == "message-dossier" and targets[0][0] == "Sample.X")
        for mode in ("message-quote", "message-two-stage"):
            paired = next(ranges for kind, targets, ranges in self.comparisons
                          if kind == mode and targets[0][0] == "Sample.X")
            self.assertEqual(paired, dossier)

    def test_rejects_adjacent_owner_missing_fragment_and_invented_slot_value(self):
        valid = self.grade("Sample.X", "type", "signed integer", ["S000043"])
        self.assertEqual(valid["status"], "correct_witnessed")
        for refs, status in [(["S000231"], "reference_belongs_to_adjacent_owner"),
                             (["S000043", "S000231"], "reference_belongs_to_adjacent_owner"),
                             (["S999999"], "missing_or_invalid_reference")]:
            with self.subTest(refs=refs):
                self.assertEqual(self.grade("Sample.X", "type", "signed integer", refs)["status"], status)
        self.assertEqual(self.grade("Sample.X", "fixed_reading", "100", ["S000404"])["status"], "unsupported_value")
        self.assertEqual(self.grade("sample.X", "enum", "low,high,medium", ["S000231"])["status"], "incorrect_value")

    def test_exact_quote_and_schema_are_independent(self):
        quote = "signed integer argument named `reading`"
        row = self.grade("Sample.X", "type", "signed integer", [quote], "quotes")
        self.assertEqual(row["status"], "correct_witnessed")
        begin, end = row["resolved_spans"][0]
        self.assertEqual(self.source[begin:end].decode(), quote)
        array = self.grade("Sample.X", "type", "signed integer", [quote], "quotes", "array")
        self.assertEqual(array["status"], "malformed_response")
        self.assertEqual(array["parsed_claim_status"], "correct_witnessed")
        self.assertEqual(parse_claims("{bad json", "envelope"), (None, False))
        duplicate = '[{"owner":"Sample.X","owner":"sample.X","property":"type","value":"signed integer","evidence":[]}]'
        self.assertEqual(parse_claims(duplicate, "array"), (None, False))

    def test_replay_checks_exact_request_and_response_bytes(self):
        with TemporaryDirectory(dir=Path.cwd()) as temp:
            root = Path(temp)
            for name in ("archive", "out"):
                (root / name).mkdir()
            body = {"seed": 1}
            raw = b'{"choices": []}'
            path = root / "archive" / "trial"
            write(path.with_suffix(".request.json"), {"body": body, "endpoint": "/v1/chat/completions"})
            path.with_suffix(".response.json").write_bytes(raw)
            write(path.with_suffix(".receipt.json"), {"http_status": 200, "response_sha256": digest(raw)})
            service = Receipts(root / "out", None, root / "archive")
            self.assertEqual(service.request("trial", "/v1/chat/completions", body)[0], {"choices": []})
            with self.assertRaises(AssertionError):
                service.request("trial", "/v1/chat/completions", {"seed": 2})
            path.with_suffix(".response.json").write_bytes(b'{"choices": [1]}')
            with self.assertRaises(AssertionError):
                service.request("trial", "/v1/chat/completions", body)

    def test_payload_reference_requires_all_owned_properties_and_correct_abstention(self):
        self.config["complete_payload_references"] = ["Sample.X"]
        claims = [self.grade("Sample.X", "type", "signed integer", ["S000043"]),
                  self.grade("Sample.X", "unit", "millikelvin", ["S000128"]),
                  self.grade("Sample.X", "presence", "required", ["S000128"]),
                  self.grade("Sample.X", "fixed_reading", None, [])]
        by_mode = [{"mode": "message-dossier", "claims": claims, "extra_claims": []}]
        self.assertTrue(payload_reference_results(by_mode, self.config)["message-dossier"]["Sample.X"]["reference_satisfied"])
        by_mode[0]["claims"].pop()
        result = payload_reference_results(by_mode, self.config)["message-dossier"]["Sample.X"]
        self.assertFalse(result["reference_satisfied"])
        self.assertEqual(result["status_by_property"]["fixed_reading"], "missing_or_duplicate")

    def test_dossier_ablation_changes_only_the_original_excerpts(self):
        declaration = self.source[43:128].decode()
        context = {"numbered_excerpts": [{"n": 2, "text": declaration}], "selected_declaration": [declaration]}
        prefix = "Return the declared outgoing fields."
        body = {"temperature": 0, "messages": [{"role": "user", "content": prefix + CONTEXT_MARKER + json.dumps(context)}]}
        updated, fragment = augment(body, self.source, "Sample.X", 128, 203)
        before, _, after = updated["messages"][0]["content"].partition(CONTEXT_MARKER)
        self.assertEqual(before, prefix)
        self.assertEqual(updated["temperature"], body["temperature"])
        self.assertEqual(json.loads(after)["selected_declaration"], context["selected_declaration"])
        self.assertEqual(json.loads(after)["numbered_excerpts"][-1], {"n": fragment, "text": self.source[128:203].decode()})
        self.assertEqual(len(json.loads(body["messages"][0]["content"].split(CONTEXT_MARKER)[1])["numbered_excerpts"]), 1)
        with self.assertRaises(ValueError):
            augment(body, self.source, "sample.X", 128, 203)


if __name__ == "__main__":
    unittest.main()
