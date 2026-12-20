#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Run the historical Cargo and publication oracle, checking the original witnesses for additional source gaps."""
from obligation_snapshot_matrix import main, read


def check_interval(folder, before, after, source):
    added = 0
    counted = 0
    category = "source_integer_interval"
    status = "unsupported_representation"
    for entity, current in after["messages"].items():
        gaps = current["source_payload_gaps"]
        if "interval_conflicts" not in gaps:
            continue
        assert current["names"] == ["g"]
        assert "interval_conflicts" not in before["messages"][entity]["source_payload_gaps"]
        manifest = read(folder / "master/manifest.json")
        records = read(folder / "master" / manifest["semantic_ir"])["message_semantics"]
        field, = [r for r in records.values() if
                  (f := r["finding"].get("fact", {})).get("message") == "message_semantic:" + entity
                  and f.get("binding", {}).get("name") == "statusCode"]
        assert field["finding"]["fact"]["value"] == {"kind": "integer_enumeration", "values": [0, 65535]}
        ((domain, citations),) = gaps.pop("interval_conflicts").items()
        assert domain == "statusCode = 0..=65535"
        assert len(citations) == 1
        ref, = citations
        tag, start, end = ref.split(":")
        assert tag == "evidence" and 0 <= int(start) < int(end) <= len(source)
        assert b"statusCode=&lt;int 0 to 65535&gt;" in source[int(start):int(end)]
        blocker = {"requirement": category, "status": status,
                   "detail": f'{domain}; endpoint-only enumeration, source {{"{ref}"}}'}
        scopes_with_finding = 0
        for scope, row in current["scopes"].items():
            if blocker in row["blockers"]:
                assert blocker not in before["messages"][entity]["scopes"][scope]["blockers"]
                row["blockers"].remove(blocker)
                counted += row["status"] == "blocked"
                scopes_with_finding += 1
        assert scopes_with_finding > 0
        added += 1
    if counted:
        assert after["blockers_by_requirement_and_status"].pop(category + "/" + status) == counted
    return {"source_integer_interval": added} if added else {}


def check_additions(folder, before, after, source):
    from collections import Counter
    accepted = check_interval(folder, before, after, source)
    scope_counts = Counter()
    for entity, current in after["messages"].items():
        previous = before["messages"][entity]
        if current["names"] != ["L"] or current == previous:
            continue
        assert b"networkStatus={online, offline}faultStatus={fault, ready}" in source
        assert b"Network Status (networkStatus)" in source and b"Fault Status (faultStatus)" in source
        names = {"networkStatus", "faultStatus"}
        categories = [("named", "literal_named_payload_bindings", "unresolved_source_named_slots"),
                      ("named_enumerations", "source_named_enumerations", "unresolved_source_named_enumerations")]
        details = {}
        for gap, requirement, counter in categories:
            old = previous["source_payload_gaps"][gap]
            new = current["source_payload_gaps"][gap]
            assert set(old) <= set(new) and set(new) - set(old) <= names
            if new != old:
                details[requirement] = (", ".join(old), ", ".join(new))
                current["source_payload_gaps"][gap] = old
                after["counts"][counter] -= len(new) - len(old)
                accepted[gap + "_paired_braces"] = len(new) - len(old)
        for scope, row in current["scopes"].items():
            old = previous["scopes"][scope]
            assert row["status"] == old["status"] and row["artifact"] == old["artifact"]
            requirements = row["requirements"]
            if requirements and requirements.get("payload_contract") != old["requirements"].get("payload_contract"):
                assert requirements["payload_contract"] == "conflicting"
                assert old["requirements"]["payload_contract"] in ("missing", "unresolved", "resolved")
                requirements["payload_contract"] = old["requirements"]["payload_contract"]
            for blocker in list(row["blockers"]):
                if blocker in old["blockers"]:
                    continue
                req, state = blocker["requirement"], blocker["status"]
                if req in details:
                    old_detail, expected = details[req]
                    assert state == "unresolved" and blocker["detail"] == expected
                    replacement = dict(blocker, detail=old_detail) if old_detail else None
                else:
                    assert req == "payload_contract" and state == "conflicting" and blocker["detail"] is None
                    replacement = next((b for b in old["blockers"] if b["requirement"] == req), None)
                    assert replacement is None or replacement["status"] == "unresolved"
                if row["status"] == "blocked":
                    scope_counts[req + "/" + state] += 1
                if replacement:
                    assert replacement in old["blockers"]
                    if row["status"] == "blocked":
                        scope_counts[req + "/" + replacement["status"]] -= 1
                    row["blockers"][row["blockers"].index(blocker)] = replacement
                else:
                    row["blockers"].remove(blocker)
    totals = after["blockers_by_requirement_and_status"]
    for key, count in scope_counts.items():
        totals[key] = totals.get(key, 0) - count
        if not totals[key] and key not in before["blockers_by_requirement_and_status"]:
            del totals[key]
    return accepted


if __name__ == "__main__":
    main(check_additions)
