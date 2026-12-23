#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Join scored pilot properties to the original owners and published Semantic IR."""

import argparse
from collections import defaultdict
from json import loads
from pathlib import Path

from extraction_losses import projection
from extraction_matrix import load_reference
from extraction_pilot import digest, write
from semantic_recovery_metrics import load_master, read
from source_driven_contracts import linked_record


PILOT_PROJECTIONS = {
    "first_type", "first_unit", "first_default", "rolloff_default", "min_count", "first_extra_rx",
    "max_rx", "interval_unit", "serial_key", "omission_default", "rate_unit", "epoch_key", "search_default",
    "count", "printed_count", "second_type", "second_values", "first_rx_extension", "first_tx_extension",
    "time_epoch", "minimum_omission", "unit", "latitude_unit", "mute_key", "unmute_value", "request_key", "response_key",
}
NAMED_PROJECTIONS = {"mute_key": "txMuteState", "request_key": "extCmd", "response_key": "replyTo"}


def owned_projection(owner, property_name, subject, records):
    if property_name in NAMED_PROJECTIONS:
        name = NAMED_PROJECTIONS[property_name]
        hits = [(key, fact["binding"]) for key, record in records.items()
                if (fact := record["finding"].get("fact", {})).get("message") == subject
                and fact["kind"] == "parameter" and
                (fact["binding"].get("name") == name or key == f"{subject}:{name}")]
        if not hits:
            return None, None
        if len(hits) > 1:
            raise ValueError(f"Competing named projections for {subject}/{name}")
        key, binding = hits[0]
        return key, binding.get("name", binding)

    special = {"count", "printed_count", "second_type", "second_values", "first_rx_extension", "first_tx_extension",
               "time_epoch", "minimum_omission", "unit", "latitude_unit", "unmute_value"}
    if property_name not in special:
        return projection(owner, property_name, subject, records)
    hits = []
    for key, record in records.items():
        fact = record["finding"].get("fact", {})
        if (property_name == "unmute_value" and fact.get("kind") == "enumeration_meanings"
                and fact["parameter"] == f"{subject}:txMuteState"):
            hits.extend((key, literal) for literal, meaning in fact["labels"].items() if meaning == "unmuted")
        if fact.get("message") != subject:
            continue
        if property_name in ("count", "printed_count") and fact["kind"] == "cardinality" and fact["minimum"] == fact["maximum"]:
            hits.append((key, fact["minimum"]))
        if property_name == "latitude_unit" and fact["kind"] == "documented_field_unit" and fact["label"] == "Latitude":
            hits.append((key, fact["unit"]))
        if fact["kind"] != "parameter":
            continue
        binding, value = fact["binding"], fact["value"]
        if property_name == "time_epoch" and binding.get("name") == "time":
            unit = fact.get("unit")
            hits.append((key, "GPS" if unit == "seconds since GPS epoch" else unit))
        if property_name == "unit" and binding == {"kind": "position", "index": 0}:
            hits.append((key, fact.get("unit")))
        if binding == {"kind": "position", "index": 1}:
            if property_name == "minimum_omission" and fact.get("default"):
                hits.append((key, fact["default"]["value"]))
            if property_name == "second_values" and value["kind"] == "canonical_enumeration":
                hits.append((key, value["values"]))
            if property_name == "second_type" and value["kind"] in ("canonical_enumeration", "logical_text"):
                hits.append((key, "string"))
        if binding["kind"] == "indexed_key" and property_name in ("first_rx_extension", "first_tx_extension"):
            prefix = "rx" if property_name == "first_rx_extension" else "tx"
            if binding["prefix"] == prefix and binding["domain"].get("minimum") is not None:
                hits.append((key, prefix + str(binding["domain"]["minimum"])))
    if len(hits) > 1:
        raise ValueError(f"Competing typed bindings for {subject}/{property_name}")
    return hits[0] if hits else (None, None)


def publication(document, source_hash, cases):
    manifest_path, = document.glob("*-json-ir/manifest.json")
    source, ir = load_master(manifest_path.parent)
    generation = read(document / "generated/manifest.json")
    if digest(source) != source_hash or generation["source_fingerprint"] != ir["document"]["source_fingerprint"]:
        raise ValueError(f"Unmatched source or generation manifest in {document}")
    manifest = read(manifest_path)
    nodes = {node["id"]: node for node in ir["graph"]["nodes"]}
    owners = defaultdict(set)
    for entity, item in generation["messages"].items():
        for declaration_id in item["declarations"]:
            declaration = nodes[declaration_id]
            for alternative in declaration["alternatives"]:
                name = alternative["name"]
                if name not in cases:
                    continue
                row_start, row_end = cases[name]["row"]
                evidence = nodes[alternative["name_evidence"]]["span"]
                if (row_start <= evidence["start"] < evidence["end"] <= row_end
                        and source[evidence["start"]:evidence["end"]].decode() == name):
                    owners[name].add(entity)
    by_case = {}
    for name, case in cases.items():
        entities = sorted(owners[name])
        if len(entities) != 1:
            by_case[name] = {"candidates": entities, "properties": {}}
            continue
        entity, = entities
        component = read(manifest_path.parent / manifest["messages"][entity])
        subject = "message_semantic:" + entity
        entry = generation["messages"][entity]
        properties = {}
        for key in sorted(case["targets"].keys() & PILOT_PROJECTIONS):
            record_id, value = owned_projection(name, key, subject, ir.get("message_semantics", {}))
            if record_id is None:
                properties[key] = {"status": "record_absent"}
                continue
            record = linked_record(ir, component, record_id, source, [])
            expected = case["targets"][key][1]
            representation = {"record_id": record_id, "value": value, "evidence": record["evidence"],
                              "finding_status": record["finding"]["status"]}
            if expected is None:
                status = "no_value_recorded" if value is None else "value_requires_source_review"
            elif isinstance(value, dict):
                status = "different_binding"
            else:
                equivalent = sorted(value) == sorted(expected.split(",")) if key == "second_values" else str(value) == expected
                status = "consistent" if equivalent else "different_value"
            properties[key] = {"status": status, **representation}
        by_case[name] = {"owner": entity, "operative_outgoing": entry["operative"]["outgoing"],
                         "outgoing_payload_ready": entry["scopes"]["payload"]["ready"],
                         "text_codec_verified": entry["scopes"]["text_frame_codec"].get("independent_verification") == "verified",
                         "properties": properties}
    return by_case


def source_inventory(source, plan, cases):
    def excerpt(span):
        return source[span["start"]:span["end"]].decode()

    if plan["coordinate_space"] != "original_source_utf8_bytes" or plan["document"]["source_bytes"] != len(source):
        raise ValueError("Source plan does not report the expected original byte spans")
    counts = []
    for owner, case in cases.items():
        start, end = case["row"]
        rows = [item["source"] for item in plan["source_occurrences"]
                if item["source"]["role"] == "declaration_candidate" and item["source"]["token"] == owner
                and start <= item["source"]["span"]["start"] < item["source"]["span"]["end"] <= end]
        for key in sorted({"count", "printed_count", "min_count"} & case["targets"].keys()):
            expected = case["targets"][key][1]
            candidates = []
            if len(rows) == 1:
                for bound in rows[0].get("printed_bounds", []):
                    minimum = bound["bound"].get("minimum")
                    if key == "min_count" or minimum == bound["bound"].get("maximum"):
                        candidates.append({"value": minimum, "cell": bound["cell"], "cell_text": excerpt(bound["cell"]),
                                           "heading": bound["heading"], "heading_text": excerpt(bound["heading"])})
            values = {row["value"] for row in candidates}
            status = ("source_candidate_absent" if len(rows) != 1 else "no_matching_printed_bound" if not values
                      else "consistent_candidate" if values == {int(expected)} else "different_or_conflicting_candidate")
            counts.append({"owner": owner, "property": key, "expected": expected, "candidates": candidates, "status": status})
    return counts


def trace(args):
    config = load_reference(args.reference)
    cases = config["cases"]
    inputs = read(args.pilot / "inputs.json")
    assert inputs["source_sha256"] == config["source_sha256"] and inputs["reference_sha256"] == digest(args.reference.read_bytes())
    snapshots = {label: publication(Path(path), config["source_sha256"], cases) for label, path in args.publication}
    result = []
    for line in (args.pilot / "calls.jsonl").read_text().splitlines():
        call = loads(line)
        for claim in call.get("claims", []):
            name, key = claim["owner"], claim["property"]
            stages = {label: snapshot[name]["properties"].get(key, {"status": "projection_not_mapped"})
                      for label, snapshot in snapshots.items()}
            result.append({"call": call["label"], "mode": call["mode"], "owner": name, "property": key,
                           "proposal": claim, "production_projection": stages,
                           "pilot_proposal_admission": "separate_validator_trial_required"})
    structural = None
    if args.source_plan:
        manifest_path, = Path(args.publication[0][1]).glob("*-json-ir/manifest.json")
        source, ir = load_master(manifest_path.parent)
        plan = read(args.source_plan)
        if plan["document"]["source_fingerprint"] != ir["document"]["source_fingerprint"]:
            raise ValueError("Source plan and publication identify different documents")
        structural = source_inventory(source, plan, cases)
    write(args.output, dict(source_sha256=config["source_sha256"], publications=snapshots, property_traces=result,
                            deterministic_printed_bound_candidates=structural))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("reference", "pilot", "output"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--publication", nargs=2, action="append", required=True, metavar=("LABEL", "DOCUMENT"))
    parser.add_argument("--source-plan", type=Path, help="Also assess original printed bounds in the independent source plan")
    trace(parser.parse_args())
