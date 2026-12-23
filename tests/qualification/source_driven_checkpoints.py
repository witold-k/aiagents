#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Compare compatible offline histories, checking each new property against original bytes."""
from obligation_checkpoint_matrix import main
from source_driven_contracts import supplemental_cases


def compare_records(old, new, batch, source):
    assert all(new[k] == v for k, v in old.items())
    supplemental = {key: record for key, record, _ in supplemental_cases()}
    additions = {}
    for key in new.keys() - old.keys():
        item = new[key]
        finding = item["finding"]
        assert finding["status"] == "structural"
        fact = finding["fact"]
        if fact["kind"] == "relationship":
            sender, receiver = "message_semantic:entity:81733", "message_semantic:entity:111839"
            assert key == sender + ":relationship:controls_period_of:entity:111839"
            assert fact == {"kind": "relationship", "from": sender, "to": receiver, "relation": "controls_period_of"}
            assert set(item["requires"]) == {sender, sender + ":operative", receiver, receiver + ":operative"}
            assert source[82826:82844] == b"reportingInterval="
            assert "evidence:82826:82844" in item["evidence"]
            clause = source[111895:112031].decode()
            assert clause == "The reporting interval of this message from the Antenna is configured with the ‘reportingInterval’ parameter of the ‘R’ message."
            assert any(int(a) <= 111895 < 112031 <= int(b) for _, a, b in (ref.split(":") for ref in item["evidence"]))
            additions[key] = fact["kind"]
            continue
        owner = fact["message"]
        name, = batch["messages"][owner.removeprefix("message_semantic:")]["names"]
        excerpts = []
        for ref in item["evidence"]:
            tag, start, end = ref.split(":")
            assert tag == "evidence" and 0 <= int(start) < int(end) <= len(source)
            excerpts.append(source[int(start):int(end)].decode())
        if fact["kind"] == "named_value_meanings":
            assert name == "w" and owner == "message_semantic:entity:120709"
            assert key == owner + ":source_named_meanings:leapNotify"
            domain = owner + ":source_named_domain:leapNotify"
            assert item["requires"] == [owner, domain]
            assert item["evidence"] == ["evidence:123275:123407", "evidence:123545:123637",
                                        "evidence:123655:123751", "evidence:123769:123880"]
            labels = {}
            for excerpt in excerpts:
                token, label = excerpt.split("=", 1)
                labels[token.rsplit(",", 1)[-1].strip()] = label.strip()
            assert fact == {"kind": "named_value_meanings", "message": owner, "key": "leapNotify",
                            "labels": labels}
            assert set(labels) == set(new[domain]["finding"]["fact"]["values"])
            additions[key] = fact["kind"]
            continue
        assert item["requires"] == [owner, owner + ":operative"]
        if key == owner + ":source_named_unit:time":
            assert name == "W" and owner == "message_semantic:entity:86518"
            assert fact == {"kind": "documented_field_unit", "message": owner, "label": "time",
                            "unit": "seconds since the GPS epoch"}
            assert item["evidence"] == ["evidence:87383:87434", "evidence:87452:87457"]
            assert excerpts == ["GPS Time (time)Time in seconds since the GPS epoch.", "time="]
        elif fact["kind"] == "documented_field_unit":
            assert item == supplemental[key]
            assert name == "w" and (fact["label"], fact["unit"]) in {
                ("Longitude", "degrees"), ("Latitude", "degrees")}
            assert any(fact["label"] + " in floating point degrees" in x for x in excerpts)
            assert any(fact["label"].lower() + " (degrees)" in x.lower() for x in excerpts)
            assert any('"w" message parameters' in x for x in excerpts)
        elif fact["kind"] == "named_omission_default":
            assert name == "H" and owner == "message_semantic:entity:72362"
            assert key == owner + ":source_named_default:rof" and fact["key"] == "rof" and fact["spelling"] == "1.2"
            assert item["evidence"] == ["evidence:72907:73309", "evidence:73327:73331"]
            assert source[73327:73331] == b"rof="
            assert b"if the roll-off factor is not provided, it will be assumed to be 1.2." in source[72907:73309]
        else:
            assert item == supplemental[key]
            assert name == "y" and fact["kind"] == "asynchronous_send_permitted"
            assert len(excerpts) == 2 and all("asynchronously send" in x for x in excerpts)
        additions[key] = fact["kind"]
    return additions


def compare_graph(old, new, source):
    prior, current = old["graph"], new["graph"]
    assert {k: v for k, v in prior.items() if k != "nodes"} == {
        k: v for k, v in current.items() if k != "nodes"}
    before = {n["id"]: n for n in prior["nodes"]}
    after = {n["id"]: n for n in current["nodes"]}
    assert len(before) == len(prior["nodes"]) and len(after) == len(current["nodes"]), "Duplicate graph identifier"
    assert all(after[k] == v for k, v in before.items())
    additions = new["message_semantics"].keys() - old["message_semantics"].keys()
    evidence = {ref for key in additions for ref in new["message_semantics"][key]["evidence"]}
    for key in after.keys() - before.keys():
        assert key in evidence
        node = after[key]
        start, end = node["span"]["start"], node["span"]["end"]
        assert node["kind"] == "evidence" and key == f"evidence:{start}:{end}"
        assert 0 <= start < end <= len(source) and node["quote"] == source[start:end].decode()


if __name__ == "__main__":
    main(compare_records, compare_graph)
