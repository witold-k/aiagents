// SPDX-License-Identifier: Apache-2.0

use super::{
    consumer,
    fixtures::{Result, output_directory, read, run, write},
    metrics::{entries, load_master, sha_bytes, text, values},
    source_contracts::one,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::Command,
};

pub(super) const SOURCE: &str = "03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81";
const FRAMES: &[(&str, &[&str], &[&str])] = &[
    ("A", &["A 0", "A 17"], &[]),
    ("a", &["a 0", "a 13"], &[]),
    ("E", &["E -12.5"], &[]),
    ("K", &["K 12", "K 12 -3.5"], &[]),
    ("F", &["F", "F time=12.5"], &[]),
    (
        "B",
        &[
            "B 18000.5 28000.5",
            "B 18000.5 28000.5 rx2=18200 tx307=28000.625",
            "B 18000.5 28000.5 tx9=28000.625",
        ],
        &["1", "1 2 rx1=3", "1 2 tx2=H", "18000.5 tx9=28000.625"],
    ),
    (
        "P",
        &["P L R", "P V H rx2=R tx307=L", "P L R tx9=V"],
        &["L", "L Z", "L R rx1=H", "L R tx2=Z", "L tx9=V"],
    ),
    (
        "G",
        &[
            "G",
            "G cacheStartBeam=1",
            "G time=12.5",
            "G cacheStartBeam=1 time=12.5",
        ],
        &["cacheStartBeam=0", "time=late"],
    ),
    (
        "M",
        &[
            "M txMuteState=0",
            "M txMuteState=1",
            "M muteTime=12.5 txMuteState=1",
        ],
        &[
            "",
            "muteTime=12.5",
            "txMuteState=2",
            "txMuteState=1 muteTime=later",
        ],
    ),
    (
        "S",
        &["S 12.5 1 -3", "S 12.5 1 -3 name=GEO7"],
        &["12 1", "12 1 name=GEO7"],
    ),
    (
        "r",
        &["r 0 B", "r 10 B", "r 10 T", "r 10 R"],
        &["0", "10 Z"],
    ),
    ("T", &["T 1400.5 32", "T 1400.5 32 txDevice=1"], &[]),
    ("c", &["c 1.5 2.5 3.5 4.5", "c 1.5 2.5 3.5 4.5 12"], &[]),
];

type Expected = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

fn expected(name: &str) -> Vec<Expected> {
    let (integer, decimal, logical_text, integer_enum) = (
        "logical_integer",
        "logical_decimal",
        "logical_text",
        "integer_enumeration",
    );
    let (required, optional) = ("required", "optional");
    match name {
        "A" | "a" => vec![("0", integer, required, "seconds", "interval")],
        "E" => vec![("0", decimal, required, "dBm", "max power")],
        "K" => vec![
            ("0", decimal, required, "degrees", "skew"),
            ("1", decimal, optional, "degrees", "skew"),
        ],
        "S" => vec![
            ("0", decimal, required, "degrees", "longitude"),
            ("1", decimal, required, "degrees", "latitude"),
            ("2", decimal, required, "degrees", "polarization"),
            ("name", logical_text, optional, "", "name"),
        ],
        "F" => vec![("time", decimal, optional, "GPS seconds", "time")],
        "G" => vec![
            ("time", decimal, optional, "GPS seconds", "time"),
            (
                "cacheStartBeam",
                integer_enum,
                optional,
                "",
                "cacheStartBeam",
            ),
        ],
        "M" => vec![
            ("txMuteState", integer_enum, required, "", "txMuteState"),
            ("muteTime", decimal, optional, "GPS seconds", "muteTime"),
        ],
        "r" => vec![
            ("0", integer, required, "MHz", "MHz"),
            ("1", "reference_target", required, "", "Reference Used By"),
        ],
        "B" | "P" => {
            let (unit, kind, witness) = if name == "B" {
                ("MHz", decimal, "MHz")
            } else {
                ("", "enum", "polarization")
            };
            vec![
                ("0", kind, required, unit, witness),
                ("1", kind, required, unit, witness),
                ("rx[]", kind, optional, unit, "rx"),
                ("tx[]", kind, optional, unit, "tx"),
            ]
        }
        "c" => vec![
            ("0", decimal, required, "", "epochal"),
            ("1", decimal, required, "", "epochal"),
            ("2", decimal, required, "", "epochal"),
            ("3", decimal, required, "", "epochal"),
            ("4", integer, optional, "Hertz", "reporting rate"),
        ],
        _ => Vec::new(),
    }
}

fn check(condition: bool, label: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(format!("Rev F source oracle failed: {label}").into())
    }
}

fn quotes<'a>(source: &'a str, record: &Value) -> Result<Vec<&'a str>> {
    values(&record["evidence"])
        .map(|item| {
            let address = text(item)?;
            let (a, b) = address
                .strip_prefix("evidence:")
                .and_then(|span| span.split_once(':'))
                .ok_or("Malformed evidence address")?;
            source
                .get(a.parse::<usize>()?..b.parse::<usize>()?)
                .filter(|quote| !quote.is_empty())
                .ok_or("Evidence outside original source".into())
        })
        .collect()
}

fn fields(name: &str, component: &Value, source: &str) -> Result<Vec<Value>> {
    let expected = expected(name);
    if expected.is_empty() {
        return Ok(Vec::new());
    }
    let subject = format!("message_semantic:{}", text(&component["id"])?);
    let records = &component["message_semantics"];
    let mut checked = BTreeSet::new();
    let mut examined = Vec::new();
    for (id, record) in entries(records).filter(|(_, r)| {
        r["finding"]["fact"]["kind"] == "parameter" && r["finding"]["fact"]["message"] == subject
    }) {
        let fact = &record["finding"]["fact"];
        let binding = &fact["binding"];
        let label = match binding["kind"].as_str() {
            Some("position") => binding["index"].to_string(),
            Some("indexed_key") => {
                check(binding["domain"] == json!({"minimum":2,"maximum":null}), id)?;
                format!("{}[]", text(&binding["prefix"])?)
            }
            _ => text(&binding["name"])?.into(),
        };
        if binding["kind"] != "position" {
            check(binding["separator"] == "=", id)?;
        }
        let &(_, kind, presence, unit, witness) = one(
            expected.iter().filter(|(key, _, _, _, _)| *key == label),
            "expected field binding",
        )?;
        check(checked.insert(label.clone()), id)?;
        examined.push(
            json!({"record":id,"binding":binding,"expected_value_kind":kind,
            "expected_presence":presence,"expected_unit":unit,"evidence":record["evidence"]}),
        );
        let actual = &fact["value"];
        if matches!(kind, "enum" | "reference_target") {
            let expected_values = if kind == "reference_target" {
                BTreeSet::from(["R", "T", "B"])
            } else {
                BTreeSet::from(["H", "L", "R", "V"])
            };
            check(
                matches!(
                    actual["kind"].as_str(),
                    Some("enumeration" | "canonical_enumeration")
                ) && values(&actual["values"])
                    .filter_map(Value::as_str)
                    .collect::<BTreeSet<_>>()
                    == expected_values,
                id,
            )?;
        } else {
            check(actual["kind"] == kind, id)?;
        }
        if kind == "integer_enumeration" {
            let allowed = if name == "G" {
                BTreeSet::from([1])
            } else {
                BTreeSet::from([0, 1])
            };
            check(
                values(&actual["values"])
                    .filter_map(Value::as_u64)
                    .collect::<BTreeSet<_>>()
                    == allowed,
                id,
            )?;
        }
        let actual_unit = fact["unit"].as_str().unwrap_or_default().to_lowercase();
        let same_unit = if unit == "GPS seconds" {
            actual_unit.contains("second") && actual_unit.contains("gps")
        } else {
            actual_unit == unit.to_lowercase()
        };
        let default = if matches!((name, label.as_str()), ("K", "1") | ("c", "4")) {
            json!({"kind":"integer","value":0})
        } else {
            Value::Null
        };
        check(
            same_unit
                && fact["presence"]["kind"] == presence
                && fact["default"] == default
                && quotes(source, record)?
                    .iter()
                    .any(|quote| quote.to_lowercase().contains(&witness.to_lowercase())),
            id,
        )?;
        if name == "c" && label != "4" {
            let quantity = &records[format!("{id}:source_time_quantity")];
            let fact = &quantity["finding"]["fact"];
            check(
                fact["parameter"] == id.as_str()
                    && fact["epoch_based"] == true
                    && fact["source_reference"] == "UTC or GPS epochal"
                    && quotes(source, quantity)?
                        .iter()
                        .any(|quote| quote.contains("times (UTC or GPS epochal)")),
                id,
            )?;
        }
    }
    check(
        checked
            == expected
                .iter()
                .map(|(key, _, _, _, _)| key.to_string())
                .collect(),
        name,
    )?;
    Ok(examined)
}

fn wire_checks(name: &str, frames: &[&str], invalid: &[&str]) -> Vec<String> {
    let mut checks: Vec<_> = frames.iter().map(|frame| {
        let literal = json!(format!("{frame}\n"));
        format!("assert_eq!(Message::parse(b{literal}).unwrap().canonical_wire().as_deref(), Some({literal}));")
    }).collect();
    if !matches!(name, "F" | "G") {
        checks.push(format!(
            "assert!(Message::parse(b\"{name}\\n\").unwrap().canonical_wire().is_none());"
        ));
    }
    if let Some(short) = match name {
        "B" => Some("B 18000.5\n"),
        "P" => Some("P L\n"),
        "r" => Some("r 0\n"),
        _ => None,
    } {
        let literal = json!(short);
        checks.push(format!("let partial = Message::parse(b{literal}).unwrap(); assert!(partial.canonical_wire().is_none());"));
        checks.push("assert!(Message::try_from(partial).is_err());".to_owned());
    }
    for invalid in invalid {
        let values = invalid
            .split_whitespace()
            .map(|word| json!(word).to_string())
            .collect::<Vec<_>>()
            .join(", ");
        checks.push(format!(
            "assert!(Message::from_fields([{values}]).is_err());"
        ));
    }
    checks
}

fn open_fields(master: &Path, index: &Value, report: &Value, source: &str) -> Result<Value> {
    let mut assessments = BTreeMap::new();
    for (id, row) in entries(&report["messages"])
        .filter(|(_, row)| row["names"] == json!(["M"]) || row["names"] == json!(["T"]))
    {
        let name = text(&row["names"][0])?;
        let entry = read(&master.join(text(&index["messages"][id])?))?;
        let records = &entry["message_semantics"];
        let subject = format!("message_semantic:{id}");
        let fields: Vec<_> = entries(records)
            .map(|(_, record)| &record["finding"]["fact"])
            .filter(|fact| fact["kind"] == "parameter" && fact["message"] == subject)
            .collect();
        let keyed: BTreeMap<_, _> = fields
            .iter()
            .filter(|fact| fact["binding"]["kind"] == "key")
            .map(|&fact| Ok((text(&fact["binding"]["name"])?, fact)))
            .collect::<Result<_>>()?;
        let mut assessment = json!({"has_admitted_contract":records.get(format!("{subject}:payload_contract")).is_some(),
            "keys_with_typed_domains":keyed.keys().collect::<Vec<_>>()});
        if name == "M" {
            assessment["source_minimum"] = json!(1);
            if fields.len() == 2
                && keyed.keys().copied().collect::<Vec<_>>() == ["muteTime", "txMuteState"]
                && fields.iter().all(|fact| {
                    matches!(
                        fact["presence"]["kind"].as_str(),
                        Some("optional" | "required")
                    )
                })
            {
                let minimum = fields
                    .iter()
                    .filter(|fact| fact["presence"]["kind"] == "required")
                    .count();
                let state = &keyed["txMuteState"]["presence"]["kind"];
                assessment["envelope_of_current_individual_fields"] = json!([minimum, 2]);
                assessment["state_presence"] = state.clone();
                if minimum != 1 || state != "required" {
                    check(
                        row["scopes"]["text_frame_codec"]["artifact"].is_null(),
                        "withheld inconsistent sender codec",
                    )?;
                }
            }
        } else if let Some(record) = records.get(format!("{subject}:source_named_default:txDevice"))
        {
            let fact = &record["finding"]["fact"];
            check(
                fact["spelling"] == "1"
                    && fact["key"] == "txDevice"
                    && fact["message"] == subject
                    && quotes(source, record)?.iter().any(|quote| {
                        quote.contains("If the device is not specified, it is assumed to be ‘1’")
                    }),
                "quoted transmit default",
            )?;
            assessment["source_checked_omission_default"] = fact["spelling"].clone();
        }
        assessments.insert(name, assessment);
    }
    Ok(serde_json::to_value(assessments)?)
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [master, generated, output, options @ ..] = args else {
        return Err(
            "Usage: revf-oracle MASTER GENERATED OUTPUT [--field-matrix] [--require NAME ...]"
                .into(),
        );
    };
    let matrix = options.first().is_some_and(|s| s == "--field-matrix");
    let required = match &options[usize::from(matrix)..] {
        [] => &[][..],
        [flag, required @ ..] if flag == "--require" && !required.is_empty() => required,
        _ => return Err("Expected optional --require NAME ...".into()),
    };
    let master = Path::new(master);
    let generated = Path::new(generated);
    let output = output_directory(Path::new(output))?;
    let index = read(&master.join("manifest.json"))?;
    let collection = load_master(master)?;
    let source = &collection.source;
    check(
        sha_bytes(source.as_bytes())? == SOURCE,
        "frozen source digest",
    )?;
    let report = read(&generated.join("manifest.json"))?;
    let crate_report = &report["cargo_crate"];
    let library = if crate_report["status"] == "integration_tests_passed" {
        let path = generated
            .join(text(&crate_report["path"])?)
            .join("generation.json");
        if path.is_file() {
            Some(read(&path)?)
        } else {
            None
        }
    } else {
        None
    };
    let mut cases = Vec::new();
    let mut results = BTreeMap::new();
    let mut field_matrix = BTreeMap::new();
    let mut failures = BTreeMap::<String, String>::new();
    for &(name, frames, invalid) in FRAMES {
        let artifacts: Vec<_> = entries(&report["messages"])
            .filter_map(|(id, row)| {
                let artifact = &row["scopes"]["text_frame_codec"]["artifact"];
                (row["names"] == json!([name]) && !artifact.is_null()).then_some((id, artifact))
            })
            .collect();
        if artifacts.is_empty() {
            results.insert(name, json!("unavailable"));
            continue;
        }
        let (id, artifact) = one(artifacts.into_iter(), "exact Rev F codec")?;
        let module = generated.join(text(&artifact["file"])?).canonicalize()?;
        let checks = wire_checks(name, frames, invalid);
        let source_fields = match fields(
            name,
            &read(&master.join(text(&index["messages"][id])?))?,
            source,
        ) {
            Ok(checked) => checked,
            Err(error) if matrix => {
                failures.insert(format!("{name}/component"), error.to_string());
                Vec::new()
            }
            Err(error) => return Err(error),
        };
        let owner = usize::from(name.as_bytes()[0]);
        let build = output.join(format!("wire-{owner}"));
        let oracle = output.join(format!("wire-{owner}.rs"));
        fs::write(
            &oracle,
            format!(
                "#[allow(dead_code)]\n#[path = {}]\nmod codec;\nuse codec::Message;\nfn main() {{\n{}\n}}\n",
                serde_json::to_string(&module)?,
                checks.join("\n")
            ),
        )?;
        let wire_failed = run(
            Command::new("rustc")
                .arg("--edition=2024")
                .arg("-o")
                .arg(&build)
                .arg(&oracle),
            &output.join(format!("wire-{owner}-build.log")),
        )? != 0
            || run(
                &mut Command::new(&build),
                &output.join(format!("wire-{owner}.log")),
            )? != 0;
        if wire_failed {
            let error = format!("Standalone wire oracle failed for {name}");
            if !matrix {
                return Err(error.into());
            }
            failures.insert(format!("{name}/wire"), error);
        }
        if let Some(metadata) = &library {
            let (path, _) = one(
                entries(&metadata["scopes"]).filter(|(_, scope)| {
                    scope["entity"] == id.as_str() && scope["scope"] == "text_frame_codec"
                }),
                "published Cargo module",
            )?;
            if !path.split("::").all(|part| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            }) {
                return Err("Invalid published Cargo module path".into());
            }
            cases.push(format!(
                "#[test]\nfn wire_{owner}() {{\nuse protocol::{path}::Message;\n{}\n}}",
                checks.join("\n")
            ));
        }
        let mut assessment = json!({"wire_assertions":checks.len(),"source_checked_parameter_records":source_fields.len(),
            "epoch_fields_checked":if name == "c" { 4 } else { 0 }});
        if matches!(name, "B" | "P") {
            for (role, clause) in [
                (
                    "sender",
                    "When transmitting a parameter list, no mandatory parameters may be omitted from the beginning or the middle of the list, although optional unnamed parameters or key-value parameters may be omitted.",
                ),
                (
                    "receiver",
                    "a compliant implementation must operate successfully if it receives a message with too few parameters.",
                ),
            ] {
                let (start, original) = one(
                    source.match_indices(clause),
                    "unique original shared omission clause",
                )?;
                assessment["shared_source_spans"][role] = json!([start, start + original.len()]);
            }
        }
        if matrix {
            field_matrix.insert(name,json!({"fields_checked_in_component":source_fields,
                "accepted_frame_cases":frames,"rejected_sender_fields":invalid,"wire_assertions":checks.len(),
                "standalone_passed":!wire_failed,"component_passed":!failures.contains_key(&format!("{name}/component")),
                "consumer_case":library.is_some(),"qualified_scope":artifact["qualified_scope"]}));
        }
        results.insert(name, assessment);
    }
    if !cases.is_empty() {
        let oracle_dir = output_directory(&output.join("oracles"))?;
        fs::write(oracle_dir.join("wire.rs"), cases.join("\n"))?;
        let validation = consumer::execute(&[
            oracle_dir.display().to_string(),
            output.join("consumer").display().to_string(),
            cases.len().to_string(),
            format!("protocol={}", generated.display()),
        ]);
        if let Err(error) = validation {
            if !matrix {
                return Err(error);
            }
            failures.insert("cargo_consumer".into(), error.to_string());
        }
    }
    results.insert(
        "partial_contract_assessment",
        open_fields(master, &index, &report, source)?,
    );
    write(&output.join("results.json"), &json!(results))?;
    if matrix {
        write(
            &output.join("field-matrix.json"),
            &json!({"source_sha256":SOURCE,
        "master_manifest_sha256":super::fixtures::sha(&master.join("manifest.json"))?,
        "generated_manifest_sha256":super::fixtures::sha(&generated.join("manifest.json"))?,"owners":field_matrix,"failures":failures}),
        )?;
    }
    if !failures.is_empty() {
        return Err(format!("Source or wire oracle failures: {:?}", failures.keys()).into());
    }
    let missing: Vec<_> = required
        .iter()
        .filter(|item| {
            results
                .get(item.as_str())
                .is_none_or(|value| value == "unavailable")
        })
        .cloned()
        .collect();
    if !missing.is_empty() {
        return Err(format!("Required codecs unavailable: {}", missing.join(", ")).into());
    }
    Ok(())
}
