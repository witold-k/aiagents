#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Run the historical 107 external checks against the public Cargo path dependencies.

Input oracle files and saved manifests are read-only. Only the API binding layer
changes. The packet expectations, including the independent FCS, come from the
archived Rust harnesses.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess


def read(path):
    return json.loads(path.read_bytes())


def package(directory):
    report = read(directory / "manifest.json")["cargo_crate"]
    assert report["status"] == "integration_tests_passed", report
    path = (directory / report["path"]).resolve()
    scopes = {
        ((scope["wire_selector"] or {}).get("value"), scope["scope"]): name
        for name, scope in read(path / "generation.json")["scopes"].items()
    }
    return path, report["package"], scopes


def saved_scope_hashes(directory):
    report = read(directory / "manifest.json")
    files = {}
    for entry in report["messages"].values():
        for scope, item in entry["scopes"].items():
            if item["artifact"]:
                files[entry["wire_selector"]["value"], scope] = item["artifact"]["file"]
    for scope, item in report["shared_transport_scopes"].items():
        if item["artifact"]:
            files[None, scope] = item["artifact"]["file"]
    return {hashlib.sha256((directory / file).read_bytes()).hexdigest(): key
            for key, file in files.items()}


def emit(name, original, adapted):
    assert original.count("#[test]") == adapted.count("#[test]"), name
    (project / "tests" / f"{name}.rs").write_text(adapted)


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("archive", type=Path, help="continuation-saved-qualification oracle directory")
parser.add_argument("reference", type=Path, help="historical BMIP generation with the pinned artifact hashes")
parser.add_argument("amip", type=Path, help="candidate OpenAMIP batch directory")
parser.add_argument("bmip", type=Path, help="candidate OpenBMIP batch directory")
parser.add_argument("output", type=Path, help="new directory for the external Cargo consumer")
args = parser.parse_args()
old = args.archive
project = args.output.resolve()
project.mkdir()
(project / "tests").mkdir()
amip_dir, amip_name, amip_scopes = package(args.amip)
bmip_dir, bmip_name, bmip_scopes = package(args.bmip)
(project / "Cargo.toml").write_text(
    '[workspace]\n[package]\nname = "historical_oracles"\nversion = "0.0.0"\nedition = "2024"\n[dependencies]\n'
    f'amip = {{ package = {json.dumps(amip_name)}, path = {json.dumps(str(amip_dir))} }}\n'
    f'bmip = {{ package = {json.dumps(bmip_name)}, path = {json.dumps(str(bmip_dir))} }}\n'
)
items = {
    "F": ("find", "amip-additions/find_acceptance.rs"),
    "A": ("a_interval", "amip-additions/a_interval_acceptance.rs"),
    "a": ("antenna_interval", "amip-additions/antenna_interval_acceptance.rs"),
    "c": ("scan", "amip-additions/scan_acceptance.rs"),
    "K": ("amip_skew", "amip-original/amip-skew-acceptance.rs"),
    "E": ("amip_expected_power", "amip-original/amip-expected-power-acceptance.rs"),
    "B": ("lo_codec", "amip-indexed/indexed-lo-acceptance.rs"),
    "P": ("lo_codec", "amip-polarization/indexed-polarization-acceptance.rs"),
}
for selector, (library, oracle) in items.items():
    module = amip_scopes[selector, "text_frame_codec"]
    rust = (old / oracle).read_text().replace(", Value}", "}").replace("Value, ", "")
    rust = rust.replace("Message::new(vec![])", "Message::from_fields([])")
    if selector == "F":
        rust = rust.replace(".supplied()", ".time()").replace(".effective_value()", ".time()")
    elif selector == "A":
        rust = rust.replace(".supplied()[0]", ".interval().unwrap()")
        rust = rust.replace('Message::new(vec![Value::Integer(Integer::parse("000").unwrap())])',
                            'Message::new(Integer::parse("000").unwrap())')
    elif selector == "a":
        rust = rust.replace(".effective_value(0)", ".alive_interval()")
        rust = rust.replace('Some(Value::Integer(Integer::parse("5").unwrap()))',
                            'Some(&Integer::parse("5").unwrap())')
    elif selector == "c":
        rust = rust.replace("Decimal, ", "").replace("assert_eq!(from_source.supplied().len(), 4);",
               """assert!([from_source.field_1(), from_source.field_2(), from_source.field_3(), from_source.field_4()].iter().all(Option::is_some));
               assert!(from_source.field_5().is_none());""")
        rust = rust.replace(".effective_value(4)", ".effective_field_5()")
        rust = rust.replace('Some(Value::Integer(Integer::parse("0").unwrap()))', 'Integer::parse("0").unwrap()')
        rust = rust.replace('requested.supplied()[4], Value::Integer(Integer::parse("2").unwrap())',
                            'requested.field_5(), Some(&Integer::parse("2").unwrap())')
        # These two malformed dynamic constructors are now compile-time errors.
        # Keep their executable wire rejection checks here as well.
        old_calls = """    let decimal = Decimal::parse("0").unwrap();
    let integer = Integer::parse("1").unwrap();
    assert_eq!(Message::new(vec![Value::Decimal(decimal.clone()); 3]), Err(ParseError::MissingValue));
    let mut supplied = vec![Value::Decimal(decimal); 4];
    supplied[2] = Value::Integer(integer);
    assert_eq!(Message::new(supplied), Err(ParseError::InvalidValue));"""
        assert old_calls in rust
        rust = rust.replace(old_calls, """    assert_eq!(Message::from_fields(["0", "0", "0"]), Err(ParseError::MissingValue));
    assert_eq!(Message::from_fields(["0", "0", "invalid", "0"]), Err(ParseError::InvalidValue));""")
    elif selector == "K":
        rust = rust.replace("Message::new(values.to_vec())", "Message::new(values[0].clone(), Some(values[1].clone()))")
        rust = rust.replace(".effective_value(0)", ".max_skew()").replace(".effective_value(1).unwrap()", ".effective_min_skew()")
        rust = rust.replace('assert_eq!(packet.supplied().len(), 1);', 'assert!(packet.min_skew().is_none());')
    elif selector == "E":
        rust = rust.replace("Message::new(vec![value])", "Message::new(value)")
        rust = rust.replace(".effective_value(0)", ".expected_power()").replace(".supplied()[0]", ".expected_power().unwrap()")
    else:
        suffix = "_by_index" if selector == "B" else ""
        rust = rust.replace("primary.payload().named().is_empty()", f"primary.rx{suffix}().is_empty() && primary.tx{suffix}().is_empty()")
        if selector == "B":
            rust = rust.replace('let values: Vec<_> = primary.payload().positional().iter().map(|value| value.as_str()).collect();',
                                'let values = [primary.rx().unwrap().as_str(), primary.tx().unwrap().as_str()];')
            rust = rust.replace('    let named = extended.payload().named();\n', '')
            rust = rust.replace('assert_eq!(named[name].as_str(), value);',
                'let indexed = if &name[..2] == "rx" { extended.rx_by_index() } else { extended.tx_by_index() };\n'
                '        assert_eq!(indexed[&lo_codec::Integer::parse(&name[2..]).unwrap()].as_str(), value);')
            rust = rust.replace('frame.payload().named().contains_key("rx2")',
                                'frame.rx_by_index().contains_key(&lo_codec::Integer::parse("2").unwrap())')
        else:
            rust = rust.replace("primary.payload().positional()[0]", "primary.field_1().unwrap()")
            rust = rust.replace("primary.payload().positional()[1]", "primary.tx_polarization().unwrap()")
        rust = re.sub(r'\.payload\(\)\.named\(\)\["([rt]x)(\d+)"\]',
                      rf'.\1{suffix}()[&lo_codec::Integer::parse("\2").unwrap()]', rust)
    emit(f"amip_{selector}_{ord(selector)}", (old / oracle).read_text(),
         f"use amip::{module} as {library};\n" + rust)

original = (old / "amip-original/amip-interval-acceptance.rs").read_text()
rust = original.replace('#[path = "amip-interval-generated.rs"]\nmod generated;',
                        f'use amip::{amip_scopes["a", "wire"]} as generated;')
rust = rust.replace(".value()", ".alive_interval()")
rust = rust.replace('Message::new(Integer::parse("4").unwrap());', 'Message::new(Integer::from(4)).unwrap();')
rust = rust.replace("MaximumInterval(message.alive_interval().unwrap())", "MaximumInterval(message.alive_interval())")
emit("periodic_interval", original, rust)

reference = saved_scope_hashes(args.reference)
aliases = {alias: reference[digest] for alias, digest in
           read(old / "bmip-original/verification.json")["artifacts_sha256"].items()}
aliases.update({"bmip_stream_frame": (None, "escaped_stream_frame_codec"),
                "bmip_stream": (None, "escaped_stream_envelope")})
modes = {"reply": "application_success_response_codec", "encode": "application_success_response",
         "request": "application_request_codec", "request_encoder": "application_request"}
for name in ["bmip-request-acceptance", "bmip-request-codec-acceptance", "bmip-empty-request-acceptance",
             "bmip-empty-request-codec-acceptance", "bmip-exhaustive-acceptance", "bmip-success-response-acceptance",
             "bmip-additional-requests", "bmip-stream-frame-acceptance", "bmip-stream-acceptance", "success-pairs"]:
    original = (old / ("bmip-responses" if name == "success-pairs" else "bmip-original") / f"{name}.rs").read_text()
    rust = original
    for prefix, selector in re.findall(r"^extern crate ([a-z_]+)(\d+);$", rust, re.M):
        alias = prefix + selector
        rust = rust.replace(f"extern crate {alias};", f"use bmip::{bmip_scopes[int(selector), modes[prefix]]} as {alias};")
    if name == "bmip-request-acceptance":
        rust = rust.replace('#[path = "bmip-request-generated.rs"]\nmod generated;',
                            f'use bmip::{bmip_scopes[23, "application_request"]} as generated;')
        rust = rust.replace("EncodeError, Payload, encode", "EncodeError, Payload, Request, encode")
        rust = rust.replace("encode(sequence, Payload::try_from(value).unwrap()).unwrap()",
                            "Request::new(sequence, Payload::try_from(value).unwrap()).unwrap().encode().unwrap()")
    for alias in sorted(set(re.findall(r"\b([a-z_][a-z_0-9]*)::", original)) & aliases.keys()):
        rust = f"use bmip::{bmip_scopes[aliases[alias]]} as {alias};\n" + rust
    # The validated sequence is a native u16 in these packets.
    rust = rust.replace("sequence: number, payload", "sequence: number.try_into().unwrap(), payload")
    rust = rust.replace("encode(request.sequence,", "encode(request.sequence.into(),")
    rust = rust.replace("Ok(Request { sequence })", "Ok(Request { sequence: sequence.try_into().unwrap() })")
    rust = rust.replace(".sequence, u64::from(sequence)", ".sequence, sequence")
    if name == "success-pairs":
        rust = rust.replace("encode(outgoing.sequence", "encode(u64::from(outgoing.sequence)")
        rust = rust.replace(".sequence, u64::from(seq)", ".sequence, seq")
        rust = rust.replace("u64::from(seq.wrapping_add(1))", "seq.wrapping_add(1)")
        rust = re.sub(r"(reply::decode\(&\w+, )u64::from\(seq\)", r"\g<1>seq", rust)
    emit(name.replace("-", "_"), original, rust)
assert sum(path.read_text().count("#[test]") for path in (project / "tests").glob("*.rs")) == 107
subprocess.run(["cargo", "test", "--offline", "--release", "--all-targets"], cwd=project, check=True)
