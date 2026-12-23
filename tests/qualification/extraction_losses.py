#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Join isolated pilot proposals to existing validated records without granting them semantic authority."""
import argparse
from collections import defaultdict
import hashlib
import json
from pathlib import Path
import subprocess

from extraction_pilot import GOLD
from source_driven_contracts import linked_record


def read(path):
    return json.loads(path.read_bytes())


def at_path(fact, *keys):
    for key in keys:
        if not isinstance(fact, dict) or key not in fact:
            return False, None
        fact = fact[key]
    return True, fact


def projection(owner, key, subject, records):
    """Test-only mapping from the question to the directional binding and typed property."""
    def value(record):
        fact = record["finding"].get("fact", {})
        if fact.get("message") != subject:
            return False, None
        kind = fact["kind"]
        binding = fact.get("binding", {})
        position = binding.get("index") if binding.get("kind") == "position" else None
        if key == "min_count" and kind in ("cardinality", "open_cardinality"):
            return at_path(fact, "minimum")
        if key == "rolloff_default" and kind == "named_omission_default" and fact.get("key") == "rof":
            return at_path(fact, "spelling")
        if kind != "parameter":
            return False, None
        if position == 0:
            if key == "first_type":
                return True, {"logical_integer": "int", "logical_decimal": "float",
                              "logical_text": "string"}.get(fact["value"]["kind"])
            if key in ("first_unit", "interval_unit"):
                return at_path(fact, "unit")
            if key == "first_default":
                return True, fact.get("default", {}).get("value")
        if (owner, position) == ("c", 4):
            if key == "rate_unit":
                return at_path(fact, "unit")
            if key == "omission_default":
                return at_path(fact, "default", "value")
        if key in ("first_extra_rx", "max_rx") and binding.get("prefix") == "rx" and binding["kind"] == "indexed_key":
            return at_path(binding, "domain", "minimum" if key == "first_extra_rx" else "maximum")
        if key in ("serial_key", "epoch_key") and binding.get("name") == {"serial_key": "modemSerialNo", "epoch_key": "time"}[key]:
            return True, binding["name"]
        if key == "search_default" and position == 2:
            return at_path(fact, "default", "value")
        if key == "rolloff_default" and binding.get("name") == "rof":
            return at_path(fact, "default", "value")
        return False, None

    hits = [(k, v) for k, r in records.items() for found, v in [value(r)] if found]
    if len(hits) > 1:
        raise ValueError(f"Competing production bindings for {subject} {key}")
    return hits[0] if hits else (None, None)


def source_grade(row, content):
    expected, given, quote = row["expected"], row["proposed"], row["quote"]
    if row["status"] == "schema_failure":
        # Read the explicit raw key and value independently of the invalid JSON document.
        marker = '"property":' + json.dumps(row["property"]) + ',"value":' + json.dumps(expected)
        return ("correct" if marker in content else "unobservable"), "malformed_response", False
    if row["status"] == "missing_or_malformed_claim":
        return "unobservable", "missing_or_malformed_claim", False
    if expected is None:
        if given == "null":
            return "recognized_unknown", "literal_string_for_unknown", False
        if given is None:
            return "recognized_unknown", ("explicit_unknown" if not quote else "unknown_with_explanation"), True
        return "contradicts_source_boundary", "asserted_unsupported_value", False
    if given != expected:
        return "incorrect", "missed_or_wrong_value", False
    if row["property"] == "search_default" and len(row["witnesses"]) > 1:
        return "correct", "two_distinct_operands_share_quotation", False
    if row["property"] == "serial_key" and quote in ("modemSerialNo=", "modemSerialNo=14758"):
        # A printed assignment establishes a spelling. Its meaning needs the owned description.
        return "correct", "wire_spelling_without_serial_number_definition", False
    if row["status"] == "correct_witnessed" or (row["owner"], row["property"], quote) == (
            "r", "first_unit", "Frequency is in MHz.") and row["witnesses"]:
        return "correct", "grounded", True
    if not row["witnesses"]:
        return "correct", "no_verbatim_witness_in_owner_context", False
    return "correct", "quote_lacks_requested_value_or_binding", False


def measure(pilot, document, context, out):
    out.mkdir()
    gold = read(GOLD)
    master, = document.glob("*-json-ir")
    manifest = read(master / "manifest.json")
    ir = read(master / manifest["semantic_ir"])
    source = read(master / manifest["source"]).encode()
    assert hashlib.sha256(source).hexdigest() == read(pilot / "inputs.json")["source"] == gold["source_sha256"]
    # The ordinary generator validates the entire graph against the embedded bytes
    # and enforces the master's assurance policy before accepting a dependency closure.
    destination = out / "validated"
    with (out / "validation.log").open("wb") as stream:
        subprocess.run([context, "--generate-from-json", master / "manifest.json", "--output", destination],
                       stdout=stream, stderr=subprocess.STDOUT, check=True)
    report = read(destination / "manifest.json")
    rows, calls, components = [], [], {}
    for line in (pilot / "calls.jsonl").read_text().splitlines():
        c = json.loads(line)
        label = c["call"]
        request = pilot / (label + ".request.json")
        raw = pilot / (label + ".response.json")
        assert hashlib.sha256(raw.read_bytes()).hexdigest() == c["raw_response_sha256"]
        raw_content = read(raw)["choices"][0]["message"]["content"]
        prompt = read(request)
        calls.append(dict(call=label, mode=c["mode"], extra_claims=len(c["extra_claims"]),
                          elapsed_seconds=round(c["elapsed"], 3), usage=c["usage"], finish=c["finish"],
                          output_budget=prompt["max_tokens"], request_sha256=hashlib.sha256(request.read_bytes()).hexdigest()))
        for claim in c["claims"]:
            name, key = claim["owner"], claim["property"]
            target = gold["cases"][name]["targets"][key]
            assert target[1] == claim["expected"]
            owner, = [k for k, v in report["messages"].items() if v["names"] == [name] and v["operative"]["outgoing"]]
            if owner not in components:
                components[owner] = read(master / manifest["messages"][owner])
            subject = "message_semantic:" + owner
            record_id, projected = projection(name, key, subject, ir["message_semantics"])
            recognition, reason, grounded = source_grade(claim, raw_content)
            anchor = target[2]
            provided = (any(anchor.encode() in source[a:b] for a, b in c["evidence"]) if anchor else None)
            assert provided is not False
            refs = []
            if record_id:
                record = linked_record(ir, components[owner], record_id, source, [])
                refs = record["evidence"]
                projected = str(projected) if projected is not None else None
                assert projected == claim["expected"], (name, key, projected)
            evidence_match = any(int(a) <= x and y <= int(b) for ref in refs for _, a, b in [ref.split(":")]
                                 for x, y in claim["witnesses"])
            verified = report["messages"][owner]["scopes"]["text_frame_codec"].get("independent_verification") == "verified"
            conflict = key == "sync_spelling" and ir["message_semantics"].get(subject + ":source_payload_issue", {}).get(
                "finding", {}).get("status") == "conflicting"
            projection_status = ("printed_spelling_admitted_typed_default_unrepresentable" if record_id and key == "rolloff_default" else
                                 "admitted" if record_id else "conflict_preserved" if conflict else
                                 "illustrative_example" if key == "example" else
                                 "decimal_omission_literal_unrepresentable" if key == "rolloff_default" else "not_projected")
            rows.append(dict(call=label, mode=c["mode"], owner=name, entity=owner, property=key, expected=claim["expected"],
                             direction="outgoing", source_regions=gold["cases"][name]["regions"], supplied_anchor=provided,
                             raw_recognition=recognition, proposed=claim["proposed"], quote=claim["quote"],
                             witnesses=claim["witnesses"], grounded=grounded, grading=reason,
                             first_observed_loss=(reason if not grounded else projection_status if not record_id and key != "example" else None),
                             production_projection=projection_status, record=record_id, record_evidence=refs,
                             witness_contained_in_admitted_evidence=evidence_match, published=bool(record_id),
                             adapter_match=bool(grounded and record_id and
                                                (evidence_match or claim["expected"] is None)),
                             production_review_of_pilot="not_submitted", message_codec_verified=verified))
    def summarize(items):
        positive = [r for r in items if r["expected"] is not None]
        shared_calls = {r["call"] for r in items}
        measured = [c for c in calls if c["call"] in shared_calls]
        asserted = [r for r in items if r["proposed"] not in (None, "null")]
        return dict(calls_including_shared=len(measured),
                    elapsed_seconds_including_shared=round(sum(c["elapsed_seconds"] for c in measured), 3),
                    prompt_tokens_including_shared=sum(c["usage"]["prompt_tokens"] for c in measured),
                    completion_tokens_including_shared=sum(c["usage"]["completion_tokens"] for c in measured),
                    targets=len(items), supported=len(positive), unknown_or_conflict=len(items)-len(positive),
                    recognized_supported=sum(r["raw_recognition"] == "correct" for r in positive),
                    witnessed_supported=sum(r["grounded"] for r in positive),
                    parsed_non_null_assertions=len(asserted), precise_witnessed_assertions=sum(r["grounded"] for r in asserted),
                    malformed_targets=sum(r["grading"] == "malformed_response" for r in items),
                    contradictory_or_unsupported=sum(r["raw_recognition"] == "contradicts_source_boundary" for r in items),
                    matches_existing_admission=sum(r["adapter_match"] for r in positive),
                    production_supported_records=sum(r["published"] for r in positive))
    groups = defaultdict(list)
    for row in rows:
        mode = row["mode"] if row["mode"] in ("property", "message") else "section"
        split = "repeat" if row["call"].startswith("1-") else mode
        groups[(split, row["owner"])].append(row)
        groups[(split, "all")].append(row)
    result = dict(source_sha256=gold["source_sha256"], assisted=True, incremental_model_admissions=0,
                  source_scoring="unknowns scored separately; shared section requests count once per aggregate",
                  measured_provider_fees=0, cost_per_new_admission=None, false_rejections="unmeasured",
                  metrics={f"{kind}/{owner}":summarize(items) for (kind, owner), items in sorted(groups.items())},
                  calls=calls, losses=rows)
    (out / "losses.json").write_text(json.dumps(result, indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ["pilot", "document", "context", "output"]:
        parser.add_argument(key, type=Path)
    args = parser.parse_args()
    measure(*(p.resolve() for p in (args.pilot, args.document, args.context, args.output)))
