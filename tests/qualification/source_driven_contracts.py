#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Check Revision F source witnesses and exercise the published crate as a path dependency."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tomllib

from reliable_semantic_histories import recovery_fields


def read(path):
    return json.loads(path.read_bytes())


def linked_record(document_ir, message, record_id, source, spans):
    """Check links in both publications, including the bytes at every evidence address."""
    record = document_ir["message_semantics"][record_id]
    assert record == message["message_semantics"][record_id]
    refs = {f"evidence:{start}:{end}" for start, end in spans}
    assert refs <= set(record["evidence"]), (record_id, refs, record["evidence"])
    for graph in [document_ir["graph"], message["graph"]]:
        nodes = {n["id"]: n for n in graph["nodes"]}
        for ref in record["evidence"]:
            tag, a, b = ref.split(":")
            start, end = int(a), int(b)
            assert tag == "evidence" and 0 <= start < end <= len(source)
            node = nodes[ref]
            assert node["kind"] == "evidence" and node["span"] == dict(start=start, end=end)
            assert node["quote"].encode() == source[start:end]
    return record


def continued_unit_receipt(receipts, source):
    delimiter = "\n=== CONTEXT ===\n"
    declaration = source[114703:114777].decode()
    witnesses = {13: source[114755:114774].decode(), 14: source[114779:114799].decode(),
                 15: source[114802:114833].decode()}
    proposals, reviews = [], []
    for path in sorted(receipts.glob("*.request.json")):
        content = read(path)["messages"][0]["content"]
        instruction, boundary, body = content.partition(delimiter)
        if not boundary or declaration.rstrip() not in body.replace("\\n", "\n"):
            continue
        if instruction.startswith("Extract only outgoing logical payload values") and "Previously admitted" not in instruction:
            proposals.append((path, json.loads(body)))
        if instruction.startswith("Independently verify the proposed unit for this previously accepted"):
            reviews.append((path, json.loads(body)))
    (proposal_path, proposal), = proposals
    (review_path, review), = reviews
    def reply(path):
        saved = read(path.with_name(path.name.replace(".request.", ".reply.")))
        return saved["choices"][0]["message"]["content"]
    assert proposal_path < review_path
    assert declaration in proposal["selected_declaration"]
    offered = {x["n"]: x["text"] for x in proposal["numbered_excerpts"]}
    assert {n: offered[n] for n in witnesses} == witnesses
    field, = [f for f in json.loads(reply(proposal_path))["fields"] if f["at"] == 0]
    assert not field.get("unit")
    assert review["approved_declaration"] == declaration
    assert review["accepted_field"]["id"] == field["id"] and review["accepted_field"]["at"] == 0
    assert review["proposed_unit"] == "MHz" and reply(review_path).strip() == "1"
    assert {x["n"]: x["text"] for x in review["original_numbered_excerpts"]} == {
        n: witnesses[n] for n in (13, 14)}
    assert {x["n"]: x["text"] for x in review["ordered_operand_declarations"]} == {
        n: witnesses[n] for n in (13, 15)}
    assert {x["text"] for x in review["original_column_headings"]} >= {"No. of Parameter(s)", "Name of the Parameters"}


def supplemental_cases():
    cases = [
        ("w", "entity:120709", (148745, 148798), (121243, 121789), (148829, 148884), "Latitude"),
        ("w", "entity:120709", (148745, 148798), (121243, 121789), (148885, 148940), "Longitude"),
        ("y", "entity:123964", (149197, 149534), (123974, 124608), (149197, 149534), None),
    ]
    for name, owner, intro, primary, explanation, label in cases:
        subject = "message_semantic:" + owner
        record_id = f"{subject}:supplemental:{intro[0]}:{explanation[0]}"
        fact = (dict(kind="documented_field_unit", message=subject, label=label, unit="degrees")
                if label else dict(kind="asynchronous_send_permitted", message=subject))
        expected = dict(requires=[subject, subject + ":operative"],
                        evidence=sorted({f"evidence:{a}:{b}" for a, b in (intro, primary, explanation)}),
                        finding=dict(status="structural", fact=fact))
        yield record_id, expected, (name, owner, intro, primary, explanation, label)


def supplemental(master, manifest, ir, report, source):
    for record_id, expected, (name, owner, intro, primary, explanation, label) in supplemental_cases():
        active = [k for k, v in report["messages"].items()
                  if name in v["names"] and any(v["operative"].values())]
        assert active == [owner]
        component = read(master / manifest["messages"][owner])
        spans = {intro, primary, explanation}
        assert linked_record(ir, component, record_id, source, spans) == expected
        occurrence, = [r for r in report["catalogue"]["supplemental_source_occurrences"]
                       if r["introduction"] == dict(zip(("start", "end"), intro))]
        assert (occurrence["name"], occurrence["candidates"], occurrence["status"]) == (name, [owner], "associated")
        witness, = [w for w in occurrence["witnesses"] if w.get("label") == label]
        assert witness["explanation"] == dict(zip(("start", "end"), explanation))
        assert witness["primary"] == dict(zip(("start", "end"), primary))
        if label:
            assert witness["unit"] == "degrees"
            assert label.encode() + b" in floating point degrees" in source[slice(*explanation)]
            assert label.lower().encode() + b" (degrees)" in source[slice(*primary)].lower()
        else:
            assert all(b"asynchronously send" in source[slice(*span)] for span in spans)


def check(document, consumer, source_plan=None, reference_only=False, receipts=None):
    if not reference_only:
        recovery_fields(document, [f"field_{n}" for n in range(1, 5)])
    master, = document.glob("*-json-ir")
    manifest = read(master / "manifest.json")
    source = read(master / manifest["source"]).encode()
    if receipts is not None:
        continued_unit_receipt(receipts, source)
    ir = read(master / manifest["semantic_ir"])
    records = ir["message_semantics"]
    report = read(document / "generated/manifest.json")
    if not reference_only:
        verified = [(v["names"][0], kind) for v in report["messages"].values()
                    for kind, scope in v["scopes"].items() if scope.get("independent_verification") == "verified"]
        assert sorted(verified) == sorted([(name, "text_frame_codec") for name in "AaBcEFGKMPSr"] + [("a", "wire")])
        mute = records["message_semantic:entity:77189:txMuteState"]["finding"]["fact"]
        assert mute["binding"] == dict(kind="key", name="txMuteState", separator="=")
        assert mute["message"] == "message_semantic:entity:77189" and mute["presence"] == {"kind": "required"}
        contradictory = report["messages"]["entity:76106"]["scopes"]["text_frame_codec"]
        assert contradictory["requirements"]["payload_contract"] == "conflicting"
        assert contradictory["artifact"] is None
    row, = [v for v in report["messages"].values() if v["names"] == ["r"]]
    assert row["scopes"]["text_frame_codec"].get("independent_verification") == "verified"
    occurrence, = [x for x in report["catalogue"]["fragmented_source_occurrences"]
                   if x["occurrence"]["selector"] == "r"]
    assert occurrence["status"] == "represented"
    assert set(occurrence["properties"].values()) == {"represented"}
    owner, = occurrence["owners"]
    subject = "message_semantic:" + owner
    assert owner == "entity:114705" and row["operative"]["outgoing"]
    plan = read(source_plan or document.parent / "audit.json.source-plan.json")
    planned, = [v for v in plan["source_occurrences"] if v["source"]["role"] == "declaration_candidate"
                and v["source"]["token"] == "r" and v["matched_entities"] == [owner]]
    assert planned["source"]["span"] == dict(start=114705, end=114706)
    def excerpt(span):
        return source[span["start"]:span["end"]].strip()
    assert excerpt(planned["source"]["direction_context"]) == b"Table 2-2. Message Types, Sender (A) (continued)"
    assert excerpt(planned["source"]["corroboration"]) == b"r 10 B # reference frequency required for BUC and LNB."
    assert b"Reference frequency required" in excerpt(planned["source"]["region"])
    assert {excerpt(s) for s in planned["source"]["continuation"]} >= {
        b"Frequency is in MHz.", b"Reference required to be present on Rx (R), Tx (T) or", b"both (B)"}

    component = read(master / manifest["messages"][owner])
    fields = {f["binding"]["index"]: key for key, record in records.items()
              if (f := record["finding"].get("fact", {})).get("kind") == "parameter" and f["message"] == subject}
    assert sorted(fields) == [0, 1]
    first, second = [records[fields[i]]["finding"]["fact"] for i in [0, 1]]
    assert len(fields) == sum(r["finding"].get("fact", {}).get("kind") == "parameter" and
                              r["finding"]["fact"]["message"] == subject for r in records.values())
    assert first["value"] == {"kind": "logical_integer"} and first["unit"] == "MHz"
    assert second["value"] == {"kind": "canonical_enumeration", "values": ["B", "R", "T"]}
    assert first["presence"] == second["presence"] == {"kind": "required"}
    assert first.get("default") is None and second.get("default") is None
    assert b"Table 2-2. Message Types, Sender (A)" in source[91377:91413]
    assert b"2 int frequency MHz" == source[114755:114774]
    assert b"string Reference Used By: R, T," == source[114802:114833]
    assert b'or B (for example,"r 10 B")' == source[114894:114921]
    assert b"r 10 B # reference frequency required for BUC and LNB." in source
    assert b"Reference required to be present on Rx (R), Tx (T) or" == source[114838:114891]
    assert b"both (B)" == source[114926:114934]
    if reference_only:
        assert b"Frequency is in MHz." == source[114779:114799]
        numeric_spans = [(114703, 114777), (114755, 114774), (114779, 114799)]
    else:
        assert [fields[0], fields[1]] == [subject + ":r", subject + ":Reference_Used_By"]
        numeric_spans = [(114703, 114777)]
    for i, spans in enumerate([numeric_spans, [(114802, 114833), (114894, 114921)]]):
        record = linked_record(ir, component, fields[i], source, spans)
        assert record["requires"] == [subject, subject + ":operative"]
    parameter = fields[1]
    meanings = linked_record(ir, component, parameter + ":source_enumeration_meanings", source,
                             [(114838, 114891), (114926, 114934), (114802, 114833), (114894, 114921)])
    assert meanings["requires"] == [parameter]
    assert meanings["finding"] == dict(status="structural", fact=dict(kind="enumeration_meanings",
                                       parameter=parameter, labels={"R": "Rx", "T": "Tx", "B": "both"}))
    assert set(records[subject + ":payload_contract"]["finding"]["fact"]["parameters"]) == set(fields.values())
    if not reference_only:
        supplemental(master, manifest, ir, report, source)
        h = "entity:72362"
        rolloff = linked_record(ir, read(master / manifest["messages"][h]),
                                "message_semantic:" + h + ":source_named_default:rof", source,
                                [(72907, 73309), (73327, 73331)])
        assert rolloff["finding"] == dict(status="structural", fact=dict(kind="named_omission_default",
                                           message="message_semantic:" + h, key="rof", spelling="1.2"))
        assert rolloff["requires"] == ["message_semantic:" + h, "message_semantic:" + h + ":operative"]
        assert report["messages"][h]["scopes"]["text_frame_codec"].get("independent_verification") != "verified"

    crate, = (document / "generated").glob("crate_*/Cargo.toml")
    package = tomllib.loads(crate.read_text())["package"]["name"]
    assert list((crate.parent / "tests/scopes").glob("r_*_text_frame_codec.rs"))
    consumer.mkdir(parents=True)
    (consumer / "Cargo.toml").write_text(
        '[workspace]\n[package]\nname="source_wire_oracle"\nversion="0.1.0"\nedition="2024"\n'
        f'[dependencies.protocol]\npackage={json.dumps(package)}\npath={json.dumps(str(crate.parent.resolve()))}\n')
    (consumer / "src").mkdir()
    (consumer / "src/lib.rs").write_text('''#[cfg(test)]
mod tests {
    use protocol::messages::r_lower::{Integer, Message, ReferenceUsedBy};

    #[test]
    fn original_frame_and_the_three_documented_reference_targets() {
        for (target, expected) in [(ReferenceUsedBy::Rx, b"r 10 R\\n"), (ReferenceUsedBy::Tx, b"r 10 T\\n"), (ReferenceUsedBy::Both, b"r 10 B\\n")] {
            let tx = Message::new(Integer::from(10i128), target).unwrap();
            assert_eq!(tx.encode().as_bytes(), expected);
            assert_eq!(Message::try_from(Message::parse(expected).unwrap()).unwrap(), tx);
        }
        let example = b"r 10 B # reference frequency required for BUC and LNB.\\n";
        assert_eq!(Message::parse(example).unwrap().canonical_wire().unwrap(), "r 10 B\\n");
    }

    #[test]
    fn receive_tolerance_and_mandatory_transmit_operands() {
        assert!(Message::from_fields(["10"]).is_err());
        assert!(Message::from_fields(["10", "b"]).is_err());
        assert!(Message::from_fields(["10", "X"]).is_err());
        assert!(Message::from_fields(["10.2", "B"]).is_err());
        let short = Message::parse(b"r 10\\n").unwrap();
        assert!(Message::try_from(short).is_err());
        assert_eq!(Message::parse(b"r 10 B extra\\n").unwrap().canonical_wire().unwrap(), "r 10 B\\n");
        assert!(Message::parse(b"R 10 B\\n").is_err());
    }
}
''')
    env = dict(os.environ, CARGO_NET_OFFLINE="true")
    subprocess.run(["cargo", "test", "--offline", "--all-targets"], cwd=consumer, env=env, check=True)
    return dict(source_sha256=hashlib.sha256(source).hexdigest(),
                verified_scope=row["scopes"]["text_frame_codec"]["independent_verification"],
                compared_properties=occurrence["properties"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("document", type=Path)
    parser.add_argument("consumer", type=Path)
    parser.add_argument("--source-plan", type=Path, help="Original source-plan audit written by the clean regression target")
    parser.add_argument("--reference-only", action="store_true", help="Require the exact independently reviewed continued-unit witnesses")
    parser.add_argument("--receipts", type=Path, help="Check the original proposal and the independent continued-unit request")
    args = parser.parse_args()
    print(json.dumps(check(args.document.resolve(), args.consumer.resolve(), args.source_plan,
                           args.reference_only, args.receipts), indent=2))
