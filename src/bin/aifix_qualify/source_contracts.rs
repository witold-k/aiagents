// SPDX-License-Identifier: Apache-2.0

use super::{
    consumer,
    field_history::master_folder,
    fixtures::{Result, read, write},
    ledger::linked_record,
    metrics::{entries, load_master, sha_bytes, text, values},
    source_prose::fixture,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

const SOURCE: &str = "03391fd81c1ba2f8684a81b2279a639d3c451eabdfc178d43d0e65ea67f63c81";
const SUBJECT: &str = "message_semantic:";
type Span = (usize, usize);

pub(super) fn one<T>(mut items: impl Iterator<Item = T>, label: &str) -> Result<T> {
    let item = items.next().ok_or_else(|| format!("Missing {label}"))?;
    if items.next().is_some() {
        return Err(format!("Multiple matches for {label}").into());
    }
    Ok(item)
}

fn check(condition: bool, label: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(format!("Unexpected source contract: {label}").into())
    }
}

pub(super) fn facts<'a>(records: &'a Value, kind: &str) -> BTreeMap<&'a str, &'a Value> {
    entries(records)
        .filter_map(|(id, record)| {
            let fact = &record["finding"]["fact"];
            (fact["kind"] == kind).then_some((id.as_str(), fact))
        })
        .collect()
}

fn witnesses(records: &Value, id: &str, source: &str) -> Result<String> {
    let mut excerpts = Vec::new();
    for reference in values(&records[id]["evidence"]) {
        let tag = text(reference)?;
        let Some((a, b)) = tag
            .strip_prefix("evidence:")
            .and_then(|span| span.split_once(':'))
        else {
            return Err(format!("Invalid evidence locator {tag}").into());
        };
        let (a, b) = (a.parse::<usize>()?, b.parse::<usize>()?);
        excerpts.push(
            source
                .get(a..b)
                .filter(|text| !text.is_empty())
                .ok_or("Evidence outside original source")?,
        );
    }
    Ok(excerpts.join(" "))
}

pub(super) fn recovery_fields(
    source: &str,
    ir: &Value,
    report: &Value,
    event_ids: &[&str; 4],
) -> Result<BTreeSet<String>> {
    check(
        sha_bytes(source.as_bytes())? == SOURCE,
        "frozen source digest",
    )?;
    let records = &ir["message_semantics"];
    let mut subjects = BTreeMap::new();
    let mut verified = BTreeSet::new();
    for (id, row) in entries(&report["messages"]) {
        for name in values(&row["names"]) {
            let name = text(name)?;
            subjects.insert(name, format!("{SUBJECT}{id}"));
            if row["scopes"]["text_frame_codec"]["independent_verification"] == "verified" {
                verified.insert(name.to_owned());
            }
        }
    }
    check(
        ["A", "E", "F", "G", "K", "M", "S", "a", "B", "P", "c"]
            .iter()
            .all(|name| verified.contains(*name))
            && report["counts"]["failed_verification_scopes"] == 0,
        "recovery scopes",
    )?;
    let subject = |name| -> Result<&str> {
        subjects
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("Missing exact owner {name}").into())
    };
    let owned = |name, kind| -> Result<BTreeMap<_, _>> {
        let prefix = format!("{}:", subject(name)?);
        Ok(facts(records, kind)
            .into_iter()
            .filter(|(id, _)| id.starts_with(&prefix))
            .collect())
    };
    let (id, syntax) = one(
        facts(records, "text_wire_syntax").into_iter(),
        "text wire syntax",
    )?;
    let witness = witnesses(records, id, source)?;
    check(
        syntax["short"] == "continue_without_value"
            && syntax["tail"] == "ignore"
            && witness.contains("too few parameters")
            && witness.contains("required to ignore extra parameters"),
        "original receiver policies",
    )?;
    for name in ["B", "P"] {
        let fields = owned(name, "parameter")?;
        let mut positions = BTreeSet::new();
        let mut prefixes = BTreeSet::new();
        for (id, field) in &fields {
            let binding = &field["binding"];
            if binding["kind"] == "position" {
                positions.insert(
                    binding["index"]
                        .as_u64()
                        .ok_or("Invalid positional index")?,
                );
                check(
                    field["presence"]["kind"] == "required",
                    "required positional prefix",
                )?;
            } else {
                check(
                    binding["kind"] == "indexed_key"
                        && binding["separator"] == "="
                        && binding["domain"] == json!({"minimum":2,"maximum":null})
                        && field["presence"]["kind"] == "optional",
                    "optional, unbounded indexed key",
                )?;
                prefixes.insert(text(&binding["prefix"])?);
                let quote = witnesses(records, id, source)?;
                check(
                    if name == "B" {
                        quote.to_lowercase().contains("no maximum number")
                    } else {
                        quote.contains("No upper limit")
                    },
                    "original unbounded key witness",
                )?;
            }
            check(
                if name == "B" {
                    field["value"] == json!({"kind":"logical_decimal"}) && field["unit"] == "MHz"
                } else {
                    field["value"]
                        == json!({"kind":"canonical_enumeration","values":["H","L","R","V"]})
                },
                "original indexed value type",
            )?;
        }
        check(
            fields.len() == 4
                && positions == BTreeSet::from([0, 1])
                && prefixes == BTreeSet::from(["rx", "tx"]),
            "complete indexed prefix",
        )?;
        let cardinality = one(
            owned(name, "open_cardinality")?.into_values(),
            "open cardinality",
        )?;
        check(cardinality["minimum"] == 2, "open cardinality minimum")?;
    }
    check(
        owned("P", "relationship")?.values().any(|row| {
            row["relation"] == "uses_configuration_of" && row["to"] == subject("B").unwrap()
        }),
        "polarization uses modem configuration",
    )?;
    let fields = owned("c", "parameter")?;
    let time = owned("c", "time_quantity")?;
    check(fields.len() == 5 && time.len() == 4, "cut-over field count")?;
    for (index, suffix) in event_ids.iter().enumerate() {
        let key = format!("{}:{suffix}", subject("c")?);
        let field = fields.get(key.as_str()).ok_or("Missing cut-over operand")?;
        check(
            field["binding"] == json!({"kind":"position","index":index})
                && field["presence"]["kind"] == "required"
                && field["unit"].is_null()
                && field["value"] == json!({"kind":"logical_decimal"}),
            "cut-over operand type",
        )?;
        let (id, _) = one(
            time.iter().filter(|(_, row)| {
                row["parameter"] == key
                    && row["epoch_based"] == true
                    && row["source_reference"] == "UTC or GPS epochal"
            }),
            "cut-over epoch",
        )?;
        let quote = witnesses(records, id, source)?;
        check(
            quote.contains("UTC or GPS epochal")
                && quote.contains(["float1 -AZ", "float2 +EL", "float3 +AZ", "float4 -EL"][index]),
            "original epoch witness",
        )?;
    }
    let (id, rate) = one(
        fields
            .into_iter()
            .filter(|(_, row)| row["binding"]["index"] == 4),
        "report rate",
    )?;
    let quote = witnesses(records, id, source)?;
    check(
        rate["value"] == json!({"kind":"logical_integer"})
            && rate["unit"] == "Hertz"
            && rate["presence"] == json!({"kind":"optional"})
            && rate["default"] == json!({"kind":"integer","value":0})
            && quote.contains("int reporting rate in Hertz")
            && quote.contains("Default \"c\" message rate is zero"),
        "optional report rate",
    )?;
    let count = one(
        owned("c", "cardinality")?.into_values(),
        "cut-over cardinality",
    )?;
    check(
        count["minimum"] == 4 && count["maximum"] == 5,
        "cut-over cardinality",
    )?;
    let (id, interval) = one(owned("a", "parameter")?.into_iter(), "lowercase interval")?;
    check(
        interval["binding"] == json!({"kind":"position","index":0})
            && interval["value"] == json!({"kind":"logical_integer"})
            && interval["presence"] == json!({"kind":"required"})
            && interval["unit"] == "seconds"
            && witnesses(records, id, source)?.contains("int repeat interval, seconds"),
        "exact lowercase interval",
    )?;
    let (id, meaning) = one(
        owned("M", "enumeration_meanings")?.into_iter(),
        "mute meanings",
    )?;
    let quote = witnesses(records, id, source)?.to_lowercase();
    check(
        meaning["labels"] == json!({"0":"unmuted","1":"muted"})
            && quote.contains("unmuted")
            && quote.contains("muted"),
        "mute meanings",
    )?;
    Ok(verified)
}

fn excerpt(source: &str, span: Span) -> Result<&str> {
    source
        .get(span.0..span.1)
        .ok_or("Invalid source quote span".into())
}

fn original_span(span: &Value) -> Result<Span> {
    Ok((
        serde_json::from_value(span["start"].clone())?,
        serde_json::from_value(span["end"].clone())?,
    ))
}

fn numbered(value: &Value) -> Result<BTreeMap<u64, &str>> {
    values(value)
        .map(|row| {
            Ok((
                row["n"].as_u64().ok_or("Invalid fragment number")?,
                text(&row["text"])?,
            ))
        })
        .collect()
}

fn continued_unit_receipt(receipts: &Path, source: &str) -> Result<()> {
    let declaration = excerpt(source, (114703, 114777))?;
    let witnesses: BTreeMap<_, _> = [
        (13, (114755, 114774)),
        (14, (114779, 114799)),
        (15, (114802, 114833)),
    ]
    .into_iter()
    .map(|(number, span)| Ok((number, excerpt(source, span)?)))
    .collect::<Result<_>>()?;
    let mut proposals = Vec::new();
    let mut reviews = Vec::new();
    for entry in fs::read_dir(receipts)? {
        let path = entry?.path();
        if !path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".request.json"))
        {
            continue;
        }
        let request = read(&path)?;
        let Some((instruction, body)) =
            text(&request["messages"][0]["content"])?.split_once("\n=== CONTEXT ===\n")
        else {
            continue;
        };
        if !body.replace("\\n", "\n").contains(declaration.trim_end()) {
            continue;
        }
        if instruction.starts_with("Extract only outgoing logical payload values")
            && !instruction.contains("Previously admitted")
        {
            proposals.push((path, serde_json::from_str::<Value>(body)?));
        } else if instruction
            .starts_with("Independently verify the proposed unit for this previously accepted")
        {
            reviews.push((path, serde_json::from_str::<Value>(body)?));
        }
    }
    let (proposal_path, proposal) = one(proposals.into_iter(), "continued-unit proposal")?;
    let (review_path, review) = one(reviews.into_iter(), "continued-unit review")?;
    let reply = |path: &Path| -> Result<String> {
        let path = path.with_extension("unused");
        let name = path
            .file_stem()
            .and_then(|name| name.to_str())
            .ok_or("Missing receipt name")?;
        let path = path.with_file_name(format!(
            "{}.reply.json",
            name.strip_suffix(".request")
                .ok_or("Invalid receipt path")?
        ));
        Ok(text(&read(&path)?["choices"][0]["message"]["content"])?.into())
    };
    let offered = numbered(&proposal["numbered_excerpts"])?;
    check(
        proposal_path < review_path
            && values(&proposal["selected_declaration"]).any(|row| row == declaration)
            && witnesses
                .iter()
                .all(|(index, witness)| offered.get(index) == Some(witness)),
        "continued-unit proposal context",
    )?;
    let fields: Value = serde_json::from_str(&reply(&proposal_path)?)?;
    let field = one(
        values(&fields["fields"]).filter(|row| row["at"] == 0),
        "first proposed field",
    )?;
    let review_evidence = numbered(&review["original_numbered_excerpts"])?;
    let order = numbered(&review["ordered_operand_declarations"])?;
    let headers: BTreeSet<_> = values(&review["original_column_headings"])
        .filter_map(|row| row["text"].as_str())
        .collect();
    check(
        (field["unit"].is_null() || field["unit"] == "")
            && review["approved_declaration"] == declaration
            && review["accepted_field"]["id"] == field["id"]
            && review["accepted_field"]["at"] == 0
            && review["proposed_unit"] == "MHz"
            && reply(&review_path)?.trim() == "1"
            && review_evidence == BTreeMap::from([(13, witnesses[&13]), (14, witnesses[&14])])
            && order == BTreeMap::from([(13, witnesses[&13]), (15, witnesses[&15])])
            && ["No. of Parameter(s)", "Name of the Parameters"]
                .iter()
                .all(|item| headers.contains(item)),
        "continued-unit review context",
    )
}

fn evidence<'a>(
    ir: &'a Value,
    component: &Value,
    id: &str,
    source: &str,
    spans: &[Span],
) -> Result<&'a Value> {
    let record = linked_record(ir, component, id, source)?;
    for (a, b) in spans {
        check(
            values(&record["evidence"]).any(|item| item == &format!("evidence:{a}:{b}")),
            id,
        )?;
    }
    Ok(record)
}

pub(super) fn supplemental_cases() -> impl Iterator<
    Item = (
        &'static str,
        &'static str,
        Span,
        Span,
        Span,
        Option<&'static str>,
    ),
> {
    [
        (
            "w",
            "entity:120709",
            (148745, 148798),
            (121243, 121789),
            (148829, 148884),
            Some("Latitude"),
        ),
        (
            "w",
            "entity:120709",
            (148745, 148798),
            (121243, 121789),
            (148885, 148940),
            Some("Longitude"),
        ),
        (
            "y",
            "entity:123964",
            (149197, 149534),
            (123974, 124608),
            (149197, 149534),
            None,
        ),
    ]
    .into_iter()
}

fn supplemental(
    master: &Path,
    manifest: &Value,
    ir: &Value,
    report: &Value,
    source: &str,
) -> Result<()> {
    for (name, owner, intro, primary, explanation, label) in supplemental_cases() {
        let active: Vec<_> = entries(&report["messages"])
            .filter_map(|(id, row)| {
                (values(&row["names"]).any(|item| item == name)
                    && entries(&row["operative"]).any(|(_, flag)| flag == true))
                .then_some(id.as_str())
            })
            .collect();
        check(active == [owner], "supplemental operative owner")?;
        let component = read(&master.join(text(&manifest["messages"][owner])?))?;
        let subject = format!("{SUBJECT}{owner}");
        let record_id = format!("{subject}:supplemental:{}:{}", intro.0, explanation.0);
        let spans = [intro, primary, explanation];
        let fact = if let Some(label) = label {
            json!({"kind":"documented_field_unit","message":subject,"label":label,"unit":"degrees"})
        } else {
            json!({"kind":"asynchronous_send_permitted","message":subject})
        };
        let expected = json!({"requires":[subject,format!("{subject}:operative")],
            "evidence":spans.iter().map(|(a,b)|format!("evidence:{a}:{b}")).collect::<BTreeSet<_>>(),
            "finding":{"status":"structural","fact":fact}});
        check(
            *evidence(ir, &component, &record_id, source, &spans)? == expected,
            "supplemental record",
        )?;
        let occurrence = one(
            values(&report["catalogue"]["supplemental_source_occurrences"])
                .filter(|row| row["introduction"] == json!({"start":intro.0,"end":intro.1})),
            "supplemental occurrence",
        )?;
        check(
            occurrence["name"] == name
                && occurrence["candidates"] == json!([owner])
                && occurrence["status"] == "associated",
            "supplemental occurrence owner",
        )?;
        let witness = one(
            values(&occurrence["witnesses"]).filter(|row| row["label"].as_str() == label),
            "supplemental witness",
        )?;
        check(
            original_span(&witness["explanation"])? == explanation
                && original_span(&witness["primary"])? == primary,
            "supplemental witness locations",
        )?;
        if let Some(label) = label {
            check(
                witness["unit"] == "degrees"
                    && excerpt(source, explanation)?
                        .contains(&format!("{label} in floating point degrees"))
                    && excerpt(source, primary)?
                        .to_lowercase()
                        .contains(&format!("{} (degrees)", label.to_lowercase())),
                "supplemental coordinate units",
            )?;
        } else {
            for span in spans {
                check(
                    excerpt(source, span)?.contains("asynchronously send"),
                    "asynchronous source witnesses",
                )?;
            }
        }
    }
    Ok(())
}

pub(super) fn scope_names(report: &Value) -> Result<BTreeSet<(String, String)>> {
    let mut result = BTreeSet::new();
    for (_, row) in entries(&report["messages"]) {
        for (kind, _) in entries(&row["scopes"])
            .filter(|(_, scope)| scope["independent_verification"] == "verified")
        {
            result.insert((text(&row["names"][0])?.to_owned(), kind.clone()));
        }
    }
    Ok(result)
}

pub(super) fn expected_scopes(names: &str) -> BTreeSet<(String, String)> {
    names
        .chars()
        .map(|name| (name.to_string(), "text_frame_codec".into()))
        .chain([("a".into(), "wire".into())])
        .collect()
}

pub(super) fn contracts(
    document: &Path,
    output: &Path,
    plan: Option<&Path>,
    reference_only: bool,
    receipts: Option<&Path>,
) -> Result<Value> {
    let master = master_folder(document)?;
    let manifest = read(&master.join("manifest.json"))?;
    let collection = load_master(&master)?;
    let source = &collection.source;
    let ir = &collection.ir;
    let records = &ir["message_semantics"];
    let report = read(&document.join("generated/manifest.json"))?;
    if let Some(receipts) = receipts {
        continued_unit_receipt(receipts, source)?;
    }
    if !reference_only {
        recovery_fields(
            source,
            ir,
            &report,
            &["field_1", "field_2", "field_3", "field_4"],
        )?;
        check(
            scope_names(&report)? == expected_scopes("AaBcEFGKMPSr"),
            "ordinary exact verified scopes",
        )?;
        let mute = &records["message_semantic:entity:77189:txMuteState"]["finding"]["fact"];
        check(
            mute["binding"] == json!({"kind":"key","name":"txMuteState","separator":"="})
                && mute["message"] == "message_semantic:entity:77189"
                && mute["presence"] == json!({"kind":"required"}),
            "mute field binding",
        )?;
        let contradictory = &report["messages"]["entity:76106"]["scopes"]["text_frame_codec"];
        check(
            contradictory["requirements"]["payload_contract"] == "conflicting"
                && contradictory["artifact"].is_null(),
            "contradictory codec withheld",
        )?;
    }
    let row = one(
        entries(&report["messages"])
            .map(|(_, row)| row)
            .filter(|row| row["names"] == json!(["r"])),
        "lowercase r message",
    )?;
    let occurrence = one(
        values(&report["catalogue"]["fragmented_source_occurrences"])
            .filter(|row| row["occurrence"]["selector"] == "r"),
        "fragmented r occurrence",
    )?;
    let owner = "entity:114705";
    let subject = format!("{SUBJECT}{owner}");
    check(
        row["scopes"]["text_frame_codec"]["independent_verification"] == "verified"
            && row["operative"]["outgoing"] == true
            && occurrence["status"] == "represented"
            && occurrence["owners"] == json!([owner])
            && entries(&occurrence["properties"])
                .filter_map(|(_, item)| item.as_str())
                .collect::<BTreeSet<_>>()
                == BTreeSet::from(["represented"]),
        "operative fragmented r occurrence",
    )?;
    let default_plan = document
        .parent()
        .ok_or("No run directory")?
        .join("audit.json.source-plan.json");
    let plan = read(plan.unwrap_or(&default_plan))?;
    let planned = one(
        values(&plan["source_occurrences"]).filter(|row| {
            row["source"]["role"] == "declaration_candidate"
                && row["source"]["token"] == "r"
                && row["matched_entities"] == json!([owner])
        }),
        "planned declaration",
    )?;
    let planned = &planned["source"];
    let quote = |span| -> Result<&str> { Ok(excerpt(source, original_span(span)?)?.trim()) };
    let continuation: BTreeSet<_> = values(&planned["continuation"])
        .map(quote)
        .collect::<Result<_>>()?;
    check(
        original_span(&planned["span"])? == (114705, 114706)
            && quote(&planned["direction_context"])?
                == "Table 2-2. Message Types, Sender (A) (continued)"
            && quote(&planned["corroboration"])?
                == "r 10 B # reference frequency required for BUC and LNB."
            && quote(&planned["region"])?.contains("Reference frequency required")
            && [
                "Frequency is in MHz.",
                "Reference required to be present on Rx (R), Tx (T) or",
                "both (B)",
            ]
            .iter()
            .all(|item| continuation.contains(item)),
        "original fragmented declaration and corroboration",
    )?;
    let component = read(&master.join(text(&manifest["messages"][owner])?))?;
    let mut fields: Vec<_> = facts(records, "parameter")
        .into_iter()
        .filter(|(_, field)| field["message"] == subject)
        .collect();
    fields.sort_by_key(|(_, field)| field["binding"]["index"].as_u64());
    let [(first_id, first), (second_id, second)] = fields.as_slice() else {
        return Err("Expected two lowercase r parameters".into());
    };
    check(
        first["binding"]["index"] == 0
            && second["binding"]["index"] == 1
            && first["value"] == json!({"kind":"logical_integer"})
            && first["unit"] == "MHz"
            && second["value"] == json!({"kind":"canonical_enumeration","values":["B","R","T"]})
            && first["presence"] == json!({"kind":"required"})
            && first["presence"] == second["presence"]
            && first["default"].is_null()
            && second["default"].is_null(),
        "lowercase r field contracts",
    )?;
    for (span, expected) in [
        ((114755, 114774), "2 int frequency MHz"),
        ((114802, 114833), "string Reference Used By: R, T,"),
        ((114894, 114921), "or B (for example,\"r 10 B\")"),
        (
            (114838, 114891),
            "Reference required to be present on Rx (R), Tx (T) or",
        ),
        ((114926, 114934), "both (B)"),
    ] {
        check(
            excerpt(source, span)? == expected,
            "exact printed operand or label",
        )?;
    }
    check(
        excerpt(source, (91377, 91413))?.contains("Table 2-2. Message Types, Sender (A)")
            && source.contains("r 10 B # reference frequency required for BUC and LNB."),
        "exact table and wire example",
    )?;
    let numeric: &[Span] = if reference_only {
        check(
            excerpt(source, (114779, 114799))? == "Frequency is in MHz.",
            "continued-unit original evidence",
        )?;
        &[(114703, 114777), (114755, 114774), (114779, 114799)]
    } else {
        check(
            *first_id == format!("{subject}:r")
                && *second_id == format!("{subject}:Reference_Used_By"),
            "qualified binding identities",
        )?;
        &[(114703, 114777)]
    };
    let requires = json!([subject, format!("{subject}:operative")]);
    for (id, spans) in [
        (*first_id, numeric),
        (*second_id, &[(114802, 114833), (114894, 114921)]),
    ] {
        check(
            evidence(ir, &component, id, source, spans)?["requires"] == requires,
            "exact field prerequisites",
        )?;
    }
    let meanings = evidence(
        ir,
        &component,
        &format!("{second_id}:source_enumeration_meanings"),
        source,
        &[
            (114838, 114891),
            (114926, 114934),
            (114802, 114833),
            (114894, 114921),
        ],
    )?;
    check(
        meanings["requires"] == json!([second_id])
            && meanings["finding"]
                == json!({"status":"structural","fact":{"kind":"enumeration_meanings","parameter":second_id,
        "labels":{"R":"Rx","T":"Tx","B":"both"}}}),
        "enumeration meanings",
    )?;
    check(
        values(&records[format!("{subject}:payload_contract")]["finding"]["fact"]["parameters"])
            .filter_map(Value::as_str)
            .collect::<BTreeSet<_>>()
            == BTreeSet::from([*first_id, *second_id]),
        "exact payload composition",
    )?;
    if !reference_only {
        supplemental(&master, &manifest, ir, &report, source)?;
        let h = "entity:72362";
        let component = read(&master.join(text(&manifest["messages"][h])?))?;
        let subject = format!("{SUBJECT}{h}");
        let rolloff = evidence(
            ir,
            &component,
            &format!("{subject}:source_named_default:rof"),
            source,
            &[(72907, 73309), (73327, 73331)],
        )?;
        check(
            rolloff["finding"]
                == json!({"status":"structural","fact":{"kind":"named_omission_default","message":subject,"key":"rof","spelling":"1.2"}})
                && rolloff["requires"] == json!([subject, format!("{subject}:operative")])
                && report["messages"][h]["scopes"]["text_frame_codec"]["independent_verification"]
                    != "verified",
            "original roll-off finding remains unverified",
        )?;
    }
    let generated = document.join("generated");
    let candidates: Vec<_> = fs::read_dir(&generated)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<_>>()?;
    let path = one(
        candidates.iter().filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("crate_"))
                && path.join("Cargo.toml").is_file()
        }),
        "published crate",
    )?;
    let scopes: Vec<_> = fs::read_dir(path.join("tests/scopes"))?
        .map(|entry| entry.map(|entry| entry.file_name()))
        .collect::<std::io::Result<_>>()?;
    check(
        scopes.iter().any(|name| {
            name.to_str().is_some_and(|name| {
                name.starts_with("r_") && name.ends_with("_text_frame_codec.rs")
            })
        }),
        "persistent lowercase r tests",
    )?;
    consumer::execute(&[
        fixture("source-contract-consumer").display().to_string(),
        output.display().to_string(),
        "2".into(),
        format!("protocol={}", generated.display()),
    ])?;
    Ok(
        json!({"source_sha256":sha_bytes(source.as_bytes())?,"verified_scope":row["scopes"]["text_frame_codec"]["independent_verification"],
        "compared_properties":occurrence["properties"]}),
    )
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [document, output, options @ ..] = args else {
        return Err("Usage: source-contracts DOCUMENT OUTPUT [--source-plan PLAN] [--reference-only] [--receipts DIR]".into());
    };
    let mut reference_only = false;
    let mut plan = None;
    let mut receipts = None;
    let mut rest = options;
    while let Some((flag, tail)) = rest.split_first() {
        rest = match (flag.as_str(), tail) {
            ("--reference-only", tail) => {
                reference_only = true;
                tail
            }
            ("--source-plan", [path, tail @ ..]) => {
                plan = Some(Path::new(path));
                tail
            }
            ("--receipts", [path, tail @ ..]) => {
                receipts = Some(Path::new(path));
                tail
            }
            _ => return Err(format!("Invalid source contract option {flag}").into()),
        };
    }
    let output = PathBuf::from(output);
    let assessment = contracts(Path::new(document), &output, plan, reference_only, receipts)?;
    write(&output.join("source-contracts.json"), &assessment)?;
    println!("{}", serde_json::to_string_pretty(&assessment)?);
    Ok(())
}
