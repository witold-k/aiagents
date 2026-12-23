#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0

import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from hybrid_payload_proposals import execute, plan, read, reasons, settled_direction_rejections, write


def owner(*, ready=False, operative=True, wire=False, gaps=None):
    return {
        "operative": {"outgoing": operative, "response": False},
        "scopes": {"payload": {"ready": ready}, "wire": {"ready": wire}},
        "source_payload_gaps": gaps or {},
    }


class SelectiveFollowUp(unittest.TestCase):
    def test_group_dispositions_preserve_other_owners_after_truncation_or_bad_citations(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            groups, originals, admitted = (root / name for name in ("groups", "originals", "admitted"))
            groups.mkdir()
            originals.mkdir()
            generated = admitted / "document/generated"
            generated.mkdir(parents=True)
            identities = ("read", "Read", "configure", "status", "unknown")
            owners = []
            for index, identity in enumerate(identities, 1):
                request = f"{index:05}.request.json"
                dossier = json.dumps({"selected_declaration": [f"{identity} sends a value."]})
                write(originals / request, {"messages": [{"content": "Proposal\n=== CONTEXT ===\n" + dossier}]})
                owners.append(dict(entity=identity, direction="outgoing", original_request=request))
            write(groups / "report.json", {"calls": [{
                "owners": owners,
                "finish_reason": "length",
                "issues": {"read": [], "Read": ["missing_owner"], "configure": ["invalid_claim_or_citation"],
                           "status": ["invalid_claim_or_citation"], "unknown": []},
                "projected": {
                    "read": {"fields": [{"id": "value", "at": 0}]},
                    "status": {"fields": [{"id": "flag", "at": 0}]},
                    "unknown": {"fields": [{"id": "number", "at": 0}]},
                },
            }]})
            write(generated / "manifest.json", {"messages": {
                "read": owner(ready=True), "Read": owner(), "configure": owner(), "status": owner(),
            }})
            outcomes = {row["entity"]: row for row in plan(groups, originals, admitted)}
            self.assertEqual({key: row["state"] for key, row in outcomes.items()}, {
                "read": "complete_supported",
                "Read": "ordinary_transport_fallback",
                "configure": "ordinary_transport_fallback",
                "status": "unresolved_no_distinct_follow_up",
                "unknown": "waiting_for_operative_owner",
            })
            self.assertEqual(outcomes["Read"]["group_finish_reason"], "length")
            self.assertEqual(outcomes["configure"]["group_issues"], ["invalid_claim_or_citation"])

    def test_scoped_gaps_and_collisions_target_only_affected_owners(self):
        affected = {"fields": [{"id": "mode", "at": 0}, {"id": "duration", "at": 0}]}
        self.assertEqual(reasons(affected, owner(gaps={"named": ["mode"]}), "outgoing", []),
                         ["unresolved_named_binding", "competing_positional_bindings"])
        qualified = {"fields": [{"id": "duration", "at": 0, "unit": "seconds"}]}
        self.assertEqual(reasons(qualified, owner(ready=True, wire=True), "outgoing", [1]), [])
        self.assertEqual(reasons(qualified, owner(operative=False), "outgoing", [1]),
                         ["waiting_for_operative_owner"])
        self.assertEqual(reasons(qualified, owner(), "outgoing", []), [])

    def test_number_only_cannot_bind_a_wrapped_unit(self):
        admission = owner(gaps={"fragmented_properties": ["fixed_outgoing_count", "position:0:unit"]})
        self.assertEqual(reasons({"fields": [{"id": "offset", "at": 24, "evidence": [24]}]},
                                 admission, "outgoing", []), [])
        self.assertEqual(reasons({"fields": [{"id": "distance", "at": 0, "evidence": [24]}]},
                                 admission, "outgoing", []), ["missing_continued_unit"])

    def test_direction_failure_requires_an_exact_unique_declaration(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root)
            query = 'Which exact text token distinguishes the selected declared message?\n=== CONTEXT ===\n'
            for i, text in enumerate(["Read.X sends a count.", "A common rule.", "read.X sends a state."], 1):
                write(path/f'{i:05}.request.json', {"messages": [{"content": query+f'{{"excerpts":[{{"text":"{text}"}}]}}\nFacts'}]})
                answer = '{"sender":"left","receiver":"left"}' if i != 3 else '{"sender":"left","receiver":"right"}'
                write(path/f'{i:05}.reply.json', {"choices": [{"message": {"content": answer}}]})
            declarations = {"Read.X sends a count.": {"upper"}, "read.X sends a state.": {"lower"},
                            "A common rule.": {"upper", "lower"}}
            self.assertEqual(settled_direction_rejections(path, declarations), {"upper": ["00001.request.json"]})

    def test_resumes_only_incomplete_individual_retries(self):
        with tempfile.TemporaryDirectory() as root:
            root = Path(root)
            original, output = root/"original", root/"output"
            original.mkdir()
            owners = []
            for i in range(1, 4):
                name = f'{i:05}.request.json'
                write(original/name, {"messages": [{"content": str(i)}]})
                write(original/f'{i:05}.reply.json', {"choices": [{"message": {"content": "{}"}}]})
                owners.append(dict(entity=f"entity:{i}", direction="outgoing", reasons=["missing_continued_unit"],
                                   original_request=name, state="complete_supported" if i == 2 else "individual_follow_up"))
            from hybrid_payload_proposals import atomic
            def interrupted(path, content):
                if path.name == "00003.reply.json":
                    raise RuntimeError("provider disconnected after the first completed owner")
                atomic(path, content)
            with patch("hybrid_payload_proposals.atomic", side_effect=interrupted):
                with self.assertRaises(RuntimeError):
                    execute(output, owners, original, reuse=original)
            execute(output, owners, original, reuse=original)
            self.assertEqual([(r["request"], r["origin"]) for r in read(output/"report.json")["calls"]],
                             [("00001.request.json", "retained_individual_retry"),
                              ("00003.request.json", "recorded_individual_retry")])
            self.assertFalse((output/"supplied-receipts/00002.request.json").exists())
            execute(output, owners, original, endpoint="unused")
            self.assertTrue(all(r["origin"] == "retained_individual_retry" for r in read(output/"report.json")["calls"]))

            changed = root / "changed"
            changed.mkdir()
            write(original / "00001.request.json", {"messages": [{"content": "revised scoped evidence"}]})
            execute(changed, owners, original, reuse=original, previous=output)
            self.assertEqual([(r["request"], r["origin"]) for r in read(changed / "report.json")["calls"]],
                             [("00001.request.json", "recorded_individual_retry"),
                              ("00003.request.json", "retained_dependency_retry")])


if __name__ == "__main__":
    unittest.main()
