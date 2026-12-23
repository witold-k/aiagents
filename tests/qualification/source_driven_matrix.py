#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Check all original Cargo files and established scope decisions on copied masters."""
from collections import Counter

from obligation_snapshot_matrix import main
from typed_rust_codegen import verified_scopes


def source_inventories(folder, before, after, source):
    def original(span):
        assert 0 <= span["start"] < span["end"] <= len(source), (folder, span)
        return source[span["start"]:span["end"]].decode()

    counts = Counter()
    catalogue = after["catalogue"]
    for row in catalogue.pop("fragmented_source_occurrences"):
        entry = row["occurrence"]
        quotes = [original(c["span"]) for c in entry["cells"]]
        assert quotes == [cell["quote"] for cell in entry["cells"]]
        assert entry["count"] == len(entry["fields"]) == len(entry["frame"].split()) - 1
        assert entry["frame"].split()[0] == entry["selector"]
        assert any('"' + entry["frame"] + '"' in quote for quote in quotes)
        counts["joined_" + row["status"]] += 1
    for row in catalogue.pop("supplemental_source_occurrences"):
        assert row["name"] in original(row["introduction"])
        for witness in row["witnesses"]:
            assert original(witness["primary"]) and original(witness["explanation"])
        if row["status"] == "associated":
            owner, = row["candidates"]
            assert row["name"] in after["messages"][owner]["names"] and row["witnesses"]
        counts["supplemental_" + row["status"]] += 1
    assert verified_scopes(before) == verified_scopes(after)
    return counts


if __name__ == "__main__":
    main(source_inventories)
