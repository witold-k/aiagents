// SPDX-License-Identifier: Apache-2.0

use super::{
    consumer,
    fixtures::{Result, output_directory, read, sha},
    metrics::{entries, text},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

type Scope = (Option<String>, String);
pub(super) type Scopes = BTreeMap<Scope, String>;

pub(super) const AMIP: &[(&str, &str, &str)] = &[
    ("F", "find", "amip-additions/find_acceptance.rs"),
    ("A", "a_interval", "amip-additions/a_interval_acceptance.rs"),
    (
        "a",
        "antenna_interval",
        "amip-additions/antenna_interval_acceptance.rs",
    ),
    ("c", "scan", "amip-additions/scan_acceptance.rs"),
    ("K", "amip_skew", "amip-original/amip-skew-acceptance.rs"),
    (
        "E",
        "amip_expected_power",
        "amip-original/amip-expected-power-acceptance.rs",
    ),
    ("B", "lo_codec", "amip-indexed/indexed-lo-acceptance.rs"),
    (
        "P",
        "lo_codec",
        "amip-polarization/indexed-polarization-acceptance.rs",
    ),
];
pub(super) const BMIP: &[&str] = &[
    "bmip-request-acceptance",
    "bmip-request-codec-acceptance",
    "bmip-empty-request-acceptance",
    "bmip-empty-request-codec-acceptance",
    "bmip-exhaustive-acceptance",
    "bmip-success-response-acceptance",
    "bmip-additional-requests",
    "bmip-stream-frame-acceptance",
    "bmip-stream-acceptance",
    "success-pairs",
];

fn selector(value: &Value) -> Result<Option<String>> {
    Ok(match &value["value"] {
        Value::Null => None,
        Value::String(name) => Some(name.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => return Err("Invalid historical codec selector".into()),
    })
}

fn scopes(directory: &Path) -> Result<Scopes> {
    let report = read(&directory.join("manifest.json"))?;
    let crate_report = &report["cargo_crate"];
    if crate_report["status"] != "integration_tests_passed" {
        return Err("Historical adapter requires a qualified library".into());
    }
    let package = directory.join(text(&crate_report["path"])?);
    let meta = read(&package.join("generation.json"))?;
    let mut result = BTreeMap::new();
    for (name, row) in entries(&meta["scopes"]) {
        if !name.split("::").all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        }) {
            return Err(format!("Invalid public Rust path {name}").into());
        }
        let key = (
            selector(&row["wire_selector"])?,
            text(&row["scope"])?.into(),
        );
        if result.insert(key, name.clone()).is_some() {
            return Err("Duplicate historical codec scope".into());
        }
    }
    Ok(result)
}

pub(super) fn saved_scope_files(directory: &Path) -> Result<Vec<(Scope, String)>> {
    let report = read(&directory.join("manifest.json"))?;
    let mut files = Vec::new();
    for (selector, scopes) in entries(&report["messages"])
        .map(|(_, row)| (&row["wire_selector"], &row["scopes"]))
        .chain([(&Value::Null, &report["shared_transport_scopes"])])
    {
        for (kind, item) in entries(scopes).filter(|(_, item)| !item["artifact"].is_null()) {
            files.push((
                (self::selector(selector)?, kind.clone()),
                text(&item["artifact"]["file"])?.to_owned(),
            ));
        }
    }
    Ok(files)
}

fn saved_scope_hashes(directory: &Path) -> Result<BTreeMap<String, Scope>> {
    saved_scope_files(directory)?
        .into_iter()
        .map(|(scope, file)| Ok((sha(&directory.join(file))?, scope)))
        .collect()
}

pub(super) fn module<'a>(
    scopes: &'a Scopes,
    selector: Option<&str>,
    kind: &str,
) -> Result<&'a str> {
    scopes
        .get(&(selector.map(str::to_owned), kind.into()))
        .map(String::as_str)
        .ok_or_else(|| format!("Missing historical scope {selector:?}/{kind}").into())
}

fn replace(mut rust: String, replacements: &[(&str, &str)]) -> String {
    for &(before, after) in replacements {
        rust = rust.replace(before, after);
    }
    rust
}

fn adapt_indexed(mut rust: String, suffix: &str) -> String {
    let start = ".payload().named()[\"";
    let mut offset = 0;
    while let Some(found) = rust[offset..].find(start) {
        let begin = offset + found;
        let key_start = begin + start.len();
        let Some((key, _)) = rust[key_start..].split_once("\"]") else {
            break;
        };
        let end = key_start + key.len() + 2;
        if let Some((prefix, number)) = key.split_at_checked(2)
            && matches!(prefix, "rx" | "tx")
            && !number.is_empty()
            && number.bytes().all(|byte| byte.is_ascii_digit())
        {
            let binding =
                format!(".{prefix}{suffix}()[&lo_codec::Integer::parse(\"{number}\").unwrap()]");
            rust.replace_range(begin..end, &binding);
            offset = begin + binding.len();
        } else {
            offset = end;
        }
    }
    rust
}

fn adapt_amip(name: &str, original: &str) -> Result<String> {
    let mut rust = replace(
        original.into(),
        &[
            (", Value}", "}"),
            ("Value, ", ""),
            ("Message::new(vec![])", "Message::from_fields([])"),
        ],
    );
    rust = match name {
        "F" => replace(
            rust,
            &[
                (".supplied()", ".time()"),
                (".effective_value()", ".time()"),
            ],
        ),
        "A" => replace(
            rust,
            &[
                (".supplied()[0]", ".interval().unwrap()"),
                (
                    "Message::new(vec![Value::Integer(Integer::parse(\"000\").unwrap())])",
                    "Message::new(Integer::parse(\"000\").unwrap())",
                ),
            ],
        ),
        "a" => replace(
            rust,
            &[
                (".effective_value(0)", ".alive_interval()"),
                (
                    "Some(Value::Integer(Integer::parse(\"5\").unwrap()))",
                    "Some(&Integer::parse(\"5\").unwrap())",
                ),
            ],
        ),
        "c" => {
            let old = r#"    let decimal = Decimal::parse("0").unwrap();
    let integer = Integer::parse("1").unwrap();
    assert_eq!(Message::new(vec![Value::Decimal(decimal.clone()); 3]), Err(ParseError::MissingValue));
    let mut supplied = vec![Value::Decimal(decimal); 4];
    supplied[2] = Value::Integer(integer);
    assert_eq!(Message::new(supplied), Err(ParseError::InvalidValue));"#;
            let new = r#"    assert_eq!(Message::from_fields(["0", "0", "0"]), Err(ParseError::MissingValue));
    assert_eq!(Message::from_fields(["0", "0", "invalid", "0"]), Err(ParseError::InvalidValue));"#;
            if !rust.contains(old) {
                return Err("Archived constructor rejection assertions differ".into());
            }
            replace(
                rust,
                &[
                    ("Decimal, ", ""),
                    (
                        "assert_eq!(from_source.supplied().len(), 4);",
                        "assert!([from_source.field_1(), from_source.field_2(), from_source.field_3(), from_source.field_4()].iter().all(Option::is_some));\n    assert!(from_source.field_5().is_none());",
                    ),
                    (".effective_value(4)", ".effective_field_5()"),
                    (
                        "Some(Value::Integer(Integer::parse(\"0\").unwrap()))",
                        "Integer::parse(\"0\").unwrap()",
                    ),
                    (
                        "requested.supplied()[4], Value::Integer(Integer::parse(\"2\").unwrap())",
                        "requested.field_5(), Some(&Integer::parse(\"2\").unwrap())",
                    ),
                    (old, new),
                ],
            )
        }
        "K" => replace(
            rust,
            &[
                (
                    "Message::new(values.to_vec())",
                    "Message::new(values[0].clone(), Some(values[1].clone()))",
                ),
                (".effective_value(0)", ".max_skew()"),
                (".effective_value(1).unwrap()", ".effective_min_skew()"),
                (
                    "assert_eq!(packet.supplied().len(), 1);",
                    "assert!(packet.min_skew().is_none());",
                ),
            ],
        ),
        "E" => replace(
            rust,
            &[
                ("Message::new(vec![value])", "Message::new(value)"),
                (".effective_value(0)", ".expected_power()"),
                (".supplied()[0]", ".expected_power().unwrap()"),
            ],
        ),
        "B" | "P" => {
            let suffix = if name == "B" { "_by_index" } else { "" };
            rust = rust.replace(
                "primary.payload().named().is_empty()",
                &format!("primary.rx{suffix}().is_empty() && primary.tx{suffix}().is_empty()"),
            );
            let rust = if name == "B" {
                replace(
                    rust,
                    &[
                        (
                            "let values: Vec<_> = primary.payload().positional().iter().map(|value| value.as_str()).collect();",
                            "let values = [primary.rx().unwrap().as_str(), primary.tx().unwrap().as_str()];",
                        ),
                        ("    let named = extended.payload().named();\n", ""),
                        (
                            "assert_eq!(named[name].as_str(), value);",
                            "let indexed = if &name[..2] == \"rx\" { extended.rx_by_index() } else { extended.tx_by_index() };\n        assert_eq!(indexed[&lo_codec::Integer::parse(&name[2..]).unwrap()].as_str(), value);",
                        ),
                        (
                            "frame.payload().named().contains_key(\"rx2\")",
                            "frame.rx_by_index().contains_key(&lo_codec::Integer::parse(\"2\").unwrap())",
                        ),
                    ],
                )
            } else {
                replace(
                    rust,
                    &[
                        (
                            "primary.payload().positional()[0]",
                            "primary.field_1().unwrap()",
                        ),
                        (
                            "primary.payload().positional()[1]",
                            "primary.tx_polarization().unwrap()",
                        ),
                    ],
                )
            };
            adapt_indexed(rust, suffix)
        }
        _ => return Err(format!("Unexpected archived AMIP selector {name}").into()),
    };
    Ok(rust)
}

fn adapt_bmip(
    name: &str,
    original: &str,
    aliases: &BTreeMap<String, Scope>,
    scopes: &Scopes,
) -> Result<String> {
    let mut rust = original.to_owned();
    for alias in original.lines().filter_map(|line| {
        line.strip_prefix("extern crate ")
            .and_then(|line| line.strip_suffix(';'))
    }) {
        let digits = alias.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let (prefix, selector) = alias.split_at(digits);
        if selector.is_empty() {
            continue;
        }
        let kind = match prefix {
            "reply" => "application_success_response_codec",
            "encode" => "application_success_response",
            "request" => "application_request_codec",
            "request_encoder" => "application_request",
            _ => continue,
        };
        let selector: u64 = selector.parse()?;
        let path = module(scopes, Some(&selector.to_string()), kind)?;
        rust = rust.replace(
            &format!("extern crate {alias};"),
            &format!("use bmip::{path} as {alias};"),
        );
    }
    if name == "bmip-request-acceptance" {
        let path = module(scopes, Some("23"), "application_request")?;
        rust = rust.replace(
            "#[path = \"bmip-request-generated.rs\"]\nmod generated;",
            &format!("use bmip::{path} as generated;"),
        );
        rust = replace(
            rust,
            &[
                (
                    "EncodeError, Payload, encode",
                    "EncodeError, Payload, Request, encode",
                ),
                (
                    "encode(sequence, Payload::try_from(value).unwrap()).unwrap()",
                    "Request::new(sequence, Payload::try_from(value).unwrap()).unwrap().encode().unwrap()",
                ),
            ],
        );
    }
    let identifiers: BTreeSet<_> = original
        .match_indices("::")
        .filter_map(|(offset, _)| {
            let prefix = &original[..offset];
            let name = prefix
                .rsplit(|c: char| !c.is_ascii_lowercase() && !c.is_ascii_digit() && c != '_')
                .next()?;
            aliases.contains_key(name).then_some(name)
        })
        .collect();
    for alias in identifiers {
        let (selector, kind) = &aliases[alias];
        let path = module(scopes, selector.as_deref(), kind)?;
        rust = format!("use bmip::{path} as {alias};\n{rust}");
    }
    rust = replace(
        rust,
        &[
            (
                "sequence: number, payload",
                "sequence: number.try_into().unwrap(), payload",
            ),
            (
                "encode(request.sequence,",
                "encode(request.sequence.into(),",
            ),
            (
                "Ok(Request { sequence })",
                "Ok(Request { sequence: sequence.try_into().unwrap() })",
            ),
            (".sequence, u64::from(sequence)", ".sequence, sequence"),
        ],
    );
    if name == "success-pairs" {
        rust = replace(
            rust,
            &[
                (
                    "encode(outgoing.sequence",
                    "encode(u64::from(outgoing.sequence)",
                ),
                (".sequence, u64::from(seq)", ".sequence, seq"),
                ("u64::from(seq.wrapping_add(1))", "seq.wrapping_add(1)"),
            ],
        );
        rust = rust
            .lines()
            .map(|line| {
                if let Some((_, tail)) = line.split_once("reply::decode(&")
                    && let Some((name, _)) = tail.split_once(", u64::from(seq)")
                    && name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                {
                    return line.replace(
                        &format!("reply::decode(&{name}, u64::from(seq)"),
                        &format!("reply::decode(&{name}, seq"),
                    );
                }
                line.into()
            })
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
    }
    Ok(rust)
}

fn emit(output: &Path, name: &str, original: &str, rust: &str) -> Result<usize> {
    let tests = original.matches("#[test]").count();
    if tests != rust.matches("#[test]").count() {
        return Err(format!("Historical test count changed in {name}").into());
    }
    fs::write(output.join(format!("{name}.rs")), rust)?;
    Ok(tests)
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [archive, reference, amip, bmip, output] = args else {
        return Err(
            "Usage: historical-consumer ORACLE_ARCHIVE BMIP_REFERENCE AMIP_BATCH BMIP_BATCH OUTPUT"
                .into(),
        );
    };
    let archive = Path::new(archive);
    let output = output_directory(Path::new(output))?;
    let adapted = output_directory(&output.join("adapted-tests"))?;
    let amip_scopes = scopes(Path::new(amip))?;
    let bmip_scopes = scopes(Path::new(bmip))?;
    let mut total = 0;
    for &(selector, alias, oracle) in AMIP {
        let original = fs::read_to_string(archive.join(oracle))?;
        let path = module(&amip_scopes, Some(selector), "text_frame_codec")?;
        let rust = format!(
            "use amip::{path} as {alias};\n{}",
            adapt_amip(selector, &original)?
        );
        total += emit(
            &adapted,
            &format!("amip_{}_{}", selector, selector.as_bytes()[0]),
            &original,
            &rust,
        )?;
    }
    let original = fs::read_to_string(archive.join("amip-original/amip-interval-acceptance.rs"))?;
    let path = module(&amip_scopes, Some("a"), "wire")?;
    let rust = original.replace(
        "#[path = \"amip-interval-generated.rs\"]\nmod generated;",
        &format!("use amip::{path} as generated;"),
    );
    let rust = replace(
        rust,
        &[
            (".value()", ".alive_interval()"),
            (
                "Message::new(Integer::parse(\"4\").unwrap());",
                "Message::new(Integer::from(4)).unwrap();",
            ),
            (
                "MaximumInterval(message.alive_interval().unwrap())",
                "MaximumInterval(message.alive_interval())",
            ),
        ],
    );
    total += emit(&adapted, "periodic_interval", &original, &rust)?;
    let reference = saved_scope_hashes(Path::new(reference))?;
    let metadata = read(&archive.join("bmip-original/verification.json"))?;
    let mut aliases = BTreeMap::new();
    for (alias, digest) in entries(&metadata["artifacts_sha256"]) {
        aliases.insert(
            alias.clone(),
            reference
                .get(text(digest)?)
                .ok_or_else(|| format!("Historical BMIP artifact digest differs for {alias}"))?
                .clone(),
        );
    }
    aliases.insert(
        "bmip_stream_frame".into(),
        (None, "escaped_stream_frame_codec".into()),
    );
    aliases.insert(
        "bmip_stream".into(),
        (None, "escaped_stream_envelope".into()),
    );
    for name in BMIP {
        let folder = if *name == "success-pairs" {
            "bmip-responses"
        } else {
            "bmip-original"
        };
        let original = fs::read_to_string(archive.join(folder).join(format!("{name}.rs")))?;
        let rust = adapt_bmip(name, &original, &aliases, &bmip_scopes)?;
        total += emit(&adapted, &name.replace('-', "_"), &original, &rust)?;
    }
    if total != 107 {
        return Err(format!("Expected 107 unchanged assertions, found {total}").into());
    }
    consumer::execute(&[
        adapted.display().to_string(),
        output.join("consumer").display().to_string(),
        total.to_string(),
        format!("amip={amip}"),
        format!("bmip={bmip}"),
    ])
}
