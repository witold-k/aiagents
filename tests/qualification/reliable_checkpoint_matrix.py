#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Require identical offline records except independently witnessed domain records and qualification findings."""
from obligation_checkpoint_matrix import main


def compare_records(old, new, batch, source):
    assert old.keys() <= new.keys(), "Offline recovery removed a previously admitted record"
    changes = {}
    local, = [id for id, row in batch["messages"].items() if row["names"] == ["L"]]
    owner = "message_semantic:" + local
    operands = {"faultStatus": ["fault", "ready"], "networkStatus": ["offline", "online"]}
    proofs = set()
    for key in new.keys() - old.keys():
        suffix = key.removeprefix(owner + ":")
        if suffix == "source_payload_issue":
            continue
        _, separator, name = suffix.partition("source_named_domain:")
        assert separator and name in operands and key == owner + ":source_named_domain:" + name
        record = new[key]
        assert record["finding"] == {"status": "structural", "fact": {
            "kind": "named_value_domain", "message": owner, "key": name, "values": operands[name]}}
        assert record["requires"] == [owner, owner + ":operative"]
        excerpts = []
        for ref in record["evidence"]:
            tag, start, end = ref.split(":")
            assert tag == "evidence" and 0 <= int(start) < int(end) <= len(source)
            excerpts.append(source[int(start):int(end)].decode())
        assert len(excerpts) == 2
        literal_list = "{fault, ready}" if name == "faultStatus" else "{online, offline}"
        assert any(name + "=" + literal_list in s for s in excerpts)
        assert any("(" + name + ")" in s and literal_list in s.split("(" + name + ")",1)[1] for s in excerpts)
        proofs.update(record["evidence"])
    issue = owner + ":source_payload_issue"
    if issue in new and issue not in old:
        item = new[issue]
        assert item["requires"] == [owner] and item["evidence"] == sorted(proofs)
        assert item["finding"] == {"status": "unknown", "issue":
            'Partial payload has unresolved source qualifications or missing fields (named: {"faultStatus", "networkStatus"}, indexed: {}, fixed value: {}, positional default: {}, named default: {}, optional position: {}). Missing or incompatible named enumerations: {"faultStatus", "networkStatus"}'}
    detail = '. Endpoint-only enumerations omit the interior of a declared integer interval: ["statusCode = 0..=65535"].'
    for key, record in old.items():
        updated = new[key]
        if updated == record:
            continue
        owner, suffix = key.rsplit(":", 1)
        assert suffix == "source_payload_issue"
        row = batch["messages"][owner.removeprefix("message_semantic:")]
        assert row["names"] == ["g"]
        gaps = row["source_payload_gaps"]["interval_conflicts"]
        assert set(gaps) == {"statusCode = 0..=65535"}
        citations = gaps["statusCode = 0..=65535"]
        assert len(citations) == 1
        tag, start, end = citations[0].split(":")
        assert tag == "evidence" and 0 <= int(start) < int(end) <= len(source)
        assert b"statusCode=&lt;int 0 to 65535&gt;" in source[int(start):int(end)]
        fields = [r["finding"]["fact"] for r in old.values() if
                  (f := r["finding"].get("fact", {})).get("message") == owner
                  and f.get("binding", {}).get("name") == "statusCode"]
        assert len(fields) == 1 and fields[0]["value"] == {"kind": "integer_enumeration", "values": [0, 65535]}
        expected = dict(record, evidence=sorted(set(record["evidence"]) | set(citations)),
                        finding=dict(record["finding"], issue=record["finding"]["issue"] + detail))
        assert expected == updated, key
        changes[key] = "witnessed endpoint-only enumeration"
    return changes


if __name__ == "__main__":
    main(compare_records)
