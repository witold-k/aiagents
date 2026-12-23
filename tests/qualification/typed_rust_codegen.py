#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Qualify deterministic Cargo generation from an already published JSON master."""

import argparse
import hashlib
import json
import re
from pathlib import Path
import subprocess
import shutil


def inventory(directory):
    return {
        str(path.relative_to(directory)): hashlib.sha256(path.read_bytes()).hexdigest()
        for path in directory.rglob("*")
        if path.is_file()
    }


def manifest(directory):
    return json.loads((directory / "manifest.json").read_bytes())


def semantic_summary(report):
    # Keep every admission, policy, evidence, identity and obligation field. The
    # executable package paths and the independently exercised vectors may change.
    def scope_contract(scope):
        result = {key: value for key, value in scope.items()
                  if key not in {"artifact", "diagnostic_artifact", "source_example_spans", "independent_verification"}}
        result["contract_fingerprint"] = (scope.get("artifact") or scope.get("diagnostic_artifact") or {}).get("contract_fingerprint")
        return result

    result = {key: value for key, value in report.items()
              if key not in {"cargo_crate", "coverage_report", "rust_collection", "messages",
                             "shared_transport_scopes", "counts"}}
    result["counts"] = {key: value for key, value in report["counts"].items()
                        if "verification" not in key and not key.startswith("independently_verified")}
    result["messages"] = {
        identity: {**entry, "scopes": {name: scope_contract(scope) for name, scope in entry["scopes"].items()}}
        for identity, entry in report["messages"].items()
    }
    result["shared_transport_scopes"] = {
        name: scope_contract(scope) for name, scope in report["shared_transport_scopes"].items()
    }
    return result


def verified_scopes(report):
    return {
        (entity, name)
        for entity, scopes in [
            *((entity, message["scopes"]) for entity, message in report["messages"].items()),
            (None, report["shared_transport_scopes"]),
        ]
        for name, scope in scopes.items()
        if scope.get("independent_verification") == "verified"
    }


def source_vectors(report):
    return {
        (entity, name, span["start"], span["end"])
        for entity, scopes in [
            *((entity, message["scopes"]) for entity, message in report["messages"].items()),
            (None, report["shared_transport_scopes"]),
        ]
        for name, scope in scopes.items()
        for span in scope.get("source_example_spans", [])
    }


def check_fixed_message_storage(source, label):
    # Inspect the emitted application types even if a broken lowerer omits
    # their parameter inventory. Private fields inside a public struct still
    # determine the representation. Function bodies may use transient tokens.
    public_types = re.finditer(
        r"\bpub\s+(?:struct|enum)\s+\w+[^{};]*\{(.*?)^\}", source, re.MULTILINE | re.DOTALL
    )
    public_signatures = re.finditer(r"\bpub\s+(?:type|fn)\s+[^;{]+", source)
    dynamic = re.compile(
        r"\b(?:Vec\s*<\s*(?:\w+::)*Value\s*>|"
        r"(?:BTreeMap|HashMap)\s*<\s*(?:\w+::)*String\s*,\s*(?:\w+::)*Value\s*>)"
    )
    for declaration in (*public_types, *public_signatures):
        match = dynamic.search(declaration.group())
        assert not match, f"{label} exposes dynamic fixed-layout storage: {match.group()}"


def check_shared_types(sources, root):
    for ty in ["Integer", "UnsignedInteger", "Decimal", "ParseError", "EncodeError", "DecodeError"]:
        pattern = rf"\b(?:struct|enum)\s+{ty}\b"
        owners = [path for path, code in sources.items() for _ in re.finditer(pattern, code)]
        assert len(owners) <= 1 and all("runtime" in p.relative_to(root).parts for p in owners), (ty, owners)


def check_parameter_provenance(master, scopes):
    index = json.loads(master.read_bytes())
    ir = json.loads((master.parent / index["semantic_ir"]).read_bytes())
    source = json.loads((master.parent / index["source"]).read_bytes()).encode()
    records = ir["message_semantics"]
    evidence = {node["id"]: node for node in ir["graph"]["nodes"] if node["kind"] == "evidence"}
    counts = dict(scopes=0, cited_records=0, source_spans=0, parameter_contracts=0)
    for scope in scopes:
        counts["scopes"] += 1
        for key in scope["semantic_records"]:
            assert key in records, key
            counts["cited_records"] += 1
        for key, span in scope["source_evidence"].items():
            node = evidence[key]
            assert node["span"] == span and source[span["start"]:span["end"]].decode() == node["quote"], key
            counts["source_spans"] += 1
        for field in (scope.get("parameter_types") or {}).values():
            key = field["record"]
            fact = records[key]["finding"]["fact"]
            if fact["kind"] == "packet_header_roles":
                role = field["wire_binding"]
                assert role in fact["roles"] and field["header_record"] == fact["header"], key
                header = records[fact["header"]]["finding"]["fact"]
                widths = {segment["evidence"]: segment["width"] for segment in header["fields"]}
                assert field["width_bits"] == sum(widths[segment] for segment in role["segments"]), key
            elif "wire_literals" in field:
                assert field["wire_literals"] == fact["value"]["values"] and field["presence"] == fact["presence"], key
                assert field["case_sensitive"] == fact["value"].get("case_sensitive", True), key
                framing = [records[ref]["finding"].get("fact", {}) for ref in scope["semantic_records"]]
                assert any(f.get("kind") == "length_delimited_payload"
                           and f["terminator"] == field["terminator"]
                           and f["length_includes_terminator"] == field["length_includes_terminator"]
                           for f in framing), key
            else:
                assert fact["binding"] == field["wire_binding"] and fact["presence"] == field["presence"], key
                assert fact.get("unit") == field["unit"], key
                # Text metadata retains the default's wire spelling alongside
                # the Rust storage type. The master carries the logical literal.
                default = fact.get("default")
                spelling = None if default is None else str(default["value"])
                assert spelling == field["omission_default"], key
            counts["parameter_contracts"] += 1
    return counts


def generation_fingerprint(content):
    result = 0xcbf29ce484222325
    for byte in len(content).to_bytes(8, "little") + content:
        result = ((result ^ byte) * 0x100000001b3) & ((1 << 64) - 1)
    return f"{result:016x}"


def snapshot_independent_metadata(package, master):
    """Check the snapshot references and expose every other README byte and metadata field."""
    metadata = json.loads((package / "generation.json").read_bytes())
    snapshot = metadata.pop("master_snapshot")
    assert snapshot == Path(json.loads(master.read_bytes())["semantic_ir"]).parent.name
    readme = (package / "README.md").read_bytes()
    marker = f"Validated JSON master snapshot `{snapshot}`".encode()
    assert readme.count(marker) == 1
    assert metadata["file_fingerprints"].pop("README.md") == generation_fingerprint(readme)
    return readme.split(marker), metadata


def run(tool, master, output, message):
    subprocess.run(
        [tool, "--generate-from-json", master, "--output", output, *(["--message", message] if message else [])],
        check=True,
    )


def audit_published_crate(work, master, report):
    """Check the complete static package, evidence and independent per-scope publication record."""
    crate = report["cargo_crate"]
    metadata = json.loads((work / crate["manifest"]).read_bytes())
    assert metadata["runtime_api_version"] == 1
    assert metadata["fingerprint_algorithm"] == "aifix_length_prefixed_fnv1a64"
    assert metadata["file_fingerprints"] == {
        str(path.relative_to(work)): generation_fingerprint(path.read_bytes())
        for path in work.rglob("*") if path.is_file() and path != work / crate["manifest"]
    }
    assert crate["path"] == "crate_" + generation_fingerprint((work / crate["manifest"]).read_bytes())
    assert metadata["master_snapshot"] == Path(json.loads(master.read_bytes())["semantic_ir"]).parent.name
    assert {(scope["entity"], scope["scope"]) for scope in metadata["scopes"].values()} == verified_scopes(report)
    evidence = check_parameter_provenance(master, metadata["scopes"].values())
    for name, scope in metadata["scopes"].items():
        assert (work / scope["test"]).is_file() and (work / scope["source"]).is_file(), name
        assert scope["verification"] == "cargo_contract_passed"
        scopes = (report["messages"][scope["entity"]]["scopes"]
                  if scope["entity"] else report["shared_transport_scopes"])
        artifact = scopes[scope["scope"]]["artifact"]
        assert artifact["verified_crate"] == crate["path"]
        assert artifact["qualified_scope"] == {"module": name, "source": scope["source"], "test": scope["test"]}
        assert scope["executable_test"] == name.split("::")[-1] + "::contract"
        if scope.get("api_tests"):
            assert (work / scope["api_tests"]).read_text().count("```compile_fail") == scope["compile_fail_cases"]
    sources = {path: path.read_text() for path in (work / "src").rglob("*.rs")}
    check_shared_types(sources, work)
    for name, scope in metadata["scopes"].items():
        if scope["scope"] in {"text_frame_encoder", "text_frame_codec"}:
            check_fixed_message_storage(sources[work / scope["source"]], name)
    assert not (work / "target").exists()
    return evidence


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tool", type=Path)
    parser.add_argument("master", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--baseline", type=Path, help="Pre-change generation directory")
    parser.add_argument("--message", help="Generate only this case-sensitive identity")
    args = parser.parse_args()
    tool, master, output = (path.resolve() for path in (args.tool, args.master, args.output))
    output.mkdir()
    first, second = output / "first", output / "second"
    before = inventory(master.parent)
    for result in (first, second):
        run(tool, master, result, args.message)
    assert before == inventory(master.parent), "Master input changed"
    assert inventory(first) == inventory(second), "Regeneration changed output bytes"
    report = manifest(first)
    if args.baseline:
        original = manifest(args.baseline)
        assert semantic_summary(original) == semantic_summary(report), "Semantic or scope regression"
        assert source_vectors(original) <= source_vectors(report), "Source-example checks lost"
        assert verified_scopes(original) <= verified_scopes(report), "Verified message or transport scope lost"
    assert report["counts"]["failed_verification_scopes"] == 0
    crate = report["cargo_crate"]
    if crate["status"] == "no_verified_scopes":
        assert report["counts"]["independently_verified_scopes"] == 0
        print(json.dumps(crate, indent=2))
        return
    assert crate["status"] == "integration_tests_passed", crate
    assert crate["verified_modules"] == report["counts"]["independently_verified_scopes"]
    # Copy only the advertised package. Cargo must resolve paths and tests after relocation.
    work = output / "relocated"
    shutil.copytree(first / crate["path"], work)
    audit_published_crate(work, master, report)

    target = output / "cargo-target"
    for command in [
        ("fmt", "--all", "--", "--check"),
        ("check", "--all-targets"),
        ("clippy", "--all-targets", "--", "-D", "warnings"),
        ("test", "--all-targets"),
        ("test", "--release", "--all-targets"),
        ("test", "--doc"),
    ]:
        if command[0] != "fmt":
            command = (command[0], "--offline", "--locked", "--target-dir", target, *command[1:])
        subprocess.run(["cargo", *command], cwd=work, check=True)
    print(json.dumps(crate, indent=2))


if __name__ == "__main__":
    main()
