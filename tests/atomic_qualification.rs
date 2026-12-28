// SPDX-License-Identifier: Apache-2.0

#[path = "../src/bin/aifix_qualify/provider.rs"]
mod provider;
#[path = "bin/aifix_qualify/structural_binding_test.rs"]
mod structural_binding_test;
#[path = "workflows/chunked_transform/atomic_diagnostic/two_stage_test.rs"]
mod two_stage_test;

use aiagents::workflows::chunked_transform::atomic_diagnostic::{
    Layout, citation_bridges, explicit_owner_request, flat_request, owner_guidance_request, plan,
    request, stage, stage_adjacent_citations, stage_explicit_owner, stage_flat,
};
use provider::{Provider, Response};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SOURCE: &str = include_str!("qualification/fixtures/atomic-synthetic.md");
const IDENTITY: &str = "Sensor.Readout";
const CONDITION: &str = "If the sensor is uncalibrated, quality is mandatory.";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/qualification/fixtures")
        .join(name)
}

fn run(args: &[&str]) {
    let output = Command::new(env!("CARGO_BIN_EXE_aifix_qualify"))
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn str_path(path: &Path) -> &str {
    path.to_str().unwrap()
}

#[test]
fn incomplete_regions_remain_pending_on_exact_offline_replay() {
    let temp = std::env::temp_dir().join(format!("atomic-pending-{}", std::process::id()));
    fs::create_dir(&temp).unwrap();
    let source = temp.join("source.md");
    let first = "The relay opens when commanded.\n";
    let next = "The status clears when observed.\n";
    let tail = "The dial displays the results.\n";
    fs::write(&source, format!("{first}{next}{tail}")).unwrap();
    let archive = temp.join("archive");
    let replay = temp.join("replay");
    let interrupted = temp.join("interrupted");
    let model = "scripted-atomic";
    let serve = Provider::start(move |request| {
        let body: Value = serde_json::from_slice(&request.body).unwrap();
        let excerpt = body["messages"][1]["content"].as_str().unwrap();
        let (finish, content) = if excerpt.contains(first.trim_end()) {
            ("length", r#"{"facts":[{"segment_id":"S1""#)
        } else {
            assert!(excerpt.contains(next.trim_end()) || excerpt.contains(tail.trim_end()));
            ("stop", r#"{"facts":[]}"#)
        };
        Response {
            status: 200,
            body: json!({"choices":[{"finish_reason":finish,
                "message":{"content":content}}]})
            .to_string()
            .into_bytes(),
        }
    })
    .unwrap();
    let address = serve.endpoint();
    let port = address
        .strip_prefix("http://127.0.0.1:")
        .unwrap()
        .split('/')
        .next()
        .unwrap();
    let range = ((first.len() + next.len()) - 2).to_string();
    for (out, mode, argument) in [
        (&archive, "--port", port),
        (&replay, "--replay", str_path(&archive)),
    ] {
        if mode == "--replay" {
            assert_eq!(serve.requests(), 2);
        }
        run(&[
            "atomic-extract",
            str_path(&source),
            str_path(out),
            "lines",
            "35",
            mode,
            argument,
            model,
            "7",
            "1024",
            "--flat",
            "--range",
            "2",
            &range,
        ]);
    }
    assert_eq!(serve.requests(), 2);
    let archived = read(&archive.join("regions.json"));
    let progress = &archived["response_progress"];
    assert_eq!(progress["pending_requested_bytes"], first.len() - 2);
    assert_eq!(progress["bytes_in_complete_replies"], next.len() - 2);
    assert_eq!(
        progress["pending"][0]["source"],
        json!({"start":2,"end":first.len()})
    );
    assert!(archived["regions"][0].get("attempts").is_none());
    assert_eq!(
        read(&replay.join("regions.json"))["response_progress"],
        *progress
    );

    let failure = Command::new(env!("CARGO_BIN_EXE_aifix_qualify"))
        .args([
            "atomic-extract",
            str_path(&source),
            str_path(&interrupted),
            "lines",
            "35",
            "--replay",
            str_path(&archive),
            model,
            "7",
            "1024",
            "--flat",
        ])
        .output()
        .unwrap();
    assert!(!failure.status.success());
    let interrupted = read(&interrupted.join("regions.json"));
    let progress = &interrupted["response_progress"];
    assert_eq!(progress["bytes_in_complete_replies"], next.len());
    assert_eq!(
        progress["pending_requested_bytes"],
        first.len() + tail.len()
    );
    assert_eq!(progress["pending"][1]["region"], 2);
    assert!(interrupted["regions"][2].get("receipt").is_none());
    assert_eq!(serve.requests(), 2);

    let resumed = temp.join("resumed");
    run(&[
        "atomic-extract",
        str_path(&source),
        str_path(&resumed),
        "lines",
        "35",
        "--port",
        port,
        model,
        "7",
        "1024",
        "--flat",
        "--range",
        &(first.len() + next.len()).to_string(),
        &(first.len() + next.len() + tail.len()).to_string(),
    ]);
    assert_eq!(serve.requests(), 3);
    let progress = &read(&resumed.join("regions.json"))["response_progress"];
    assert_eq!(progress["bytes_in_complete_replies"], tail.len());
    assert_eq!(progress["pending_requested_bytes"], 0);
    fs::remove_dir_all(&temp).unwrap();
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn plans_keep_original_bytes_and_distinct_occurrences() {
    let input = format!("é\r\n{SOURCE}\n{text}{text}", text = "repeat 😀\r\n");
    for layout in [Layout::Lines, Layout::Rows, Layout::Blocks] {
        let partition = plan(&input, 201, layout).unwrap();
        let mut end = 0;
        for region in partition.regions {
            assert_eq!(region.source.start, end);
            assert!(region.source.len() <= 201);
            assert!(input.is_char_boundary(region.source.end));
            for span in region.context {
                assert!(span.end <= region.source.start);
                assert!(input.get(span).is_some());
            }
            end = region.source.end;
        }
        assert_eq!(end, input.len());
    }

    let rows = plan(SOURCE, 200, Layout::Rows).unwrap();
    let owner = SOURCE.find(IDENTITY).unwrap();
    let rule = SOURCE.find(CONDITION).unwrap();
    assert!(
        rows.regions
            .iter()
            .any(|region| { region.source.contains(&owner) && region.source.contains(&rule) })
    );
    assert!(!rows.cells.is_empty());
    assert!(plan("😀", 3, Layout::Rows).is_err());
    assert!(plan("", 200, Layout::Rows).unwrap().regions.is_empty());
}

#[test]
fn staging_retains_ambiguous_locators_and_rejects_bad_citations_separately() {
    let source = "First line.\nDevice.Read and Device.Read are printed together.\n";
    let plan = plan(source, 200, Layout::Rows).unwrap();
    let reply = json!({"facts":[
        {
            "assertion":{"statement":"A device is mentioned","segment_id":"S2",
                "owners":[{"name":"Device.Read","segment_id":"S2"}]},
            "evidence":[{"fragment":1,"quote":"printed together", "role":"operative"}]
        },
        {
            "assertion":{"statement":"A device is mentioned","segment_id":"S2"},
            "evidence":[{"fragment":1,"quote":"Device.Read", "role":"operative"}]
        },
        {
            "assertion":{"statement":"A device is mentioned","segment_id":"S2"},
            "evidence":[{"fragment":0,"quote":"printed together", "role":"operative"}]
        },
        {
            "assertion":{"statement":"A device is mentioned","segment_id":"S99"},
            "evidence":[{"fragment":1,"quote":"printed together", "role":"operative"}]
        }
    ]});
    let staged = stage(source, &plan.regions[0], &reply.to_string()).unwrap();
    assert_eq!(staged[0]["status"], "invalid_entity_binding");
    assert_eq!(staged[1]["status"], "missing_ambiguous_or_misplaced_quote");
    assert_eq!(staged[2]["status"], "missing_ambiguous_or_misplaced_quote");
    assert_eq!(staged[3]["status"], "ordinary_staging_rejected");
    assert!(stage(source, &plan.regions[0], "{").is_err());
}

#[test]
fn flat_contract_keeps_source_requests_and_uses_ordinary_staging() {
    let source = "Device.Read uses seconds.\nDevice.read uses milliseconds.\n";
    let plan = plan(source, 200, Layout::Blocks).unwrap();
    let region = &plan.regions[0];
    let archived = request(source, region, "test", 1, 2048);
    let flat = flat_request(source, region, "test", 1, 2048);
    assert_eq!(archived["messages"][1], flat["messages"][1]);
    for key in ["model", "seed", "temperature", "max_tokens"] {
        assert_eq!(archived[key], flat[key]);
    }
    assert_eq!(flat["response_format"]["type"], "json_schema");

    let nested = json!({"facts":[{"assertion":{"statement":"Device.Read uses seconds.",
        "property":"period.unit","value":"seconds"},
        "evidence":[{"fragment":0,"quote":"uses seconds","role":"operative"}]}]});
    assert_eq!(
        stage(source, region, &nested.to_string()).unwrap()[0]["status"],
        "ordinary_staging_rejected"
    );

    let valid = json!({"segment_id":"S1","quote":"uses seconds","statement":"Device.Read uses seconds.",
        "scope":"entity","owners":[{"name":"Device.Read","segment_id":"S1"}],"property":"period.unit","value":"seconds"});
    let mut missing = valid.clone();
    missing.as_object_mut().unwrap().remove("segment_id");
    let mut wrong_segment = valid.clone();
    wrong_segment["segment_id"] = json!("S3");
    let mut wrong_case = valid.clone();
    wrong_case["owners"][0]["name"] = json!("Device.read");
    let mut bad_quote = valid.clone();
    bad_quote["quote"] = json!("uses milliseconds");
    let mut invalid_support = valid.clone();
    invalid_support["support"] = json!([{"segment_id":"S99","quote":"Device.Read"}]);
    let mut abstention = valid.clone();
    abstention["value"] = Value::Null;
    let mut invalid_value = valid.clone();
    invalid_value["value"] = json!(2);
    let mut invalid_scope = valid.clone();
    invalid_scope["scope"] = json!("ambient");
    let reply = json!({"facts":[missing, wrong_segment, valid, wrong_case, bad_quote, invalid_support, abstention, invalid_value, invalid_scope]});
    let attempts = stage_flat(source, region, &reply.to_string()).unwrap();
    assert_eq!(attempts[0]["status"], "malformed_entry");
    assert_eq!(attempts[1]["status"], "ordinary_staging_rejected");
    assert_eq!(attempts[2]["status"], "witnessed_with_entity_locator");
    assert_eq!(attempts[2]["witnesses"][0]["quote"], "uses seconds");
    assert_eq!(attempts[3]["status"], "invalid_entity_binding");
    assert_eq!(
        attempts[4]["status"],
        "missing_ambiguous_or_misplaced_quote"
    );
    assert_eq!(
        attempts[5]["status"],
        "missing_ambiguous_or_misplaced_quote"
    );
    assert!(attempts[6]["value"].is_null());
    assert_eq!(attempts[7]["status"], "malformed_entry");
    assert_eq!(attempts[8]["status"], "malformed_entry");
    assert!(stage_flat(source, region, r#"{"facts":[{"segment_id":"S1""#).is_err());

    let explicit = explicit_owner_request(source, region, "test", 1, 2048);
    assert_eq!(explicit["messages"][1], flat["messages"][1]);
    let mut guided = owner_guidance_request(source, region, "test", 1, 2048);
    assert_ne!(
        guided["messages"][0]["content"],
        explicit["messages"][0]["content"]
    );
    guided["messages"][0]["content"] = explicit["messages"][0]["content"].clone();
    assert_eq!(guided, explicit);
    let mut owned = reply["facts"][2].clone();
    owned.as_object_mut().unwrap().remove("owners");
    let mut absent = owned.clone();
    owned["owner"] = json!({"name":"Device.Read","segment_id":"S1"});
    absent["owner"] = Value::Null;
    let explicit_reply = json!({"facts":[reply["facts"][2], owned, absent, owned]});
    let attempts = stage_explicit_owner(source, region, &explicit_reply.to_string()).unwrap();
    assert_eq!(attempts[0]["status"], "malformed_entry");
    assert_eq!(attempts[1]["status"], "witnessed_with_entity_locator");
    assert_eq!(attempts[2]["status"], "witnessed_without_entity_locator");
    assert_eq!(attempts[3]["status"], "witnessed_with_entity_locator");
    assert_eq!(attempts[1]["witnesses"], attempts[3]["witnesses"]);
    assert_ne!(
        attempts[1]["staged"][0]["id"],
        attempts[3]["staged"][0]["id"]
    );
}

#[test]
fn captured_maintenance_rule_moves_from_raw_prose_to_an_exact_staged_witness() {
    let legacy =
        include_str!("qualification/fixtures/atomic-captured/synthetic-legacy-line-5.json");
    let repaired =
        include_str!("qualification/fixtures/atomic-captured/synthetic-explicit-owner-line-5.json");
    let partition = plan(SOURCE, 200, Layout::Lines).unwrap();
    let region = &partition.regions[5];
    assert_eq!(region.source, 893..1041);
    let quote = "If operating in maintenance mode, omit the extension.";
    let legacy_content: Value = serde_json::from_str(legacy).unwrap();
    assert_eq!(legacy_content["facts"][0]["evidence"][0]["quote"], quote);
    assert!(
        legacy_content["facts"][0]["assertion"]
            .as_str()
            .unwrap()
            .contains("extension is omitted")
    );
    let legacy_attempts = stage(SOURCE, region, legacy).unwrap();
    assert!(
        legacy_attempts
            .iter()
            .all(|attempt| attempt["status"] == "malformed_entry")
    );
    let attempts = stage_explicit_owner(SOURCE, region, repaired).unwrap();
    assert_eq!(attempts[0]["status"], "witnessed_without_entity_locator");
    assert_eq!(attempts[0]["proposed_assertion"]["scope"], "document");
    assert_eq!(attempts[0]["proposed_assertion"]["segment_id"], "S1");
    let offset = SOURCE.find(quote).unwrap();
    assert_eq!(
        attempts[0]["witnesses"][0]["span"],
        json!({"start":offset,"end":offset+quote.len()})
    );
    assert_eq!(attempts[0]["condition"], "maintenance mode");
    assert_eq!(attempts[0]["value"], "omit");
    assert!(attempts[2]["value"].is_null());
}

#[test]
fn adjacent_citations_require_exact_contiguous_unique_bytes_inside_one_unit() {
    let rule = "minimum of 2 samples applies in cold mode";
    let source = format!(
        "<table>\n<tr><td>{}{rule}</td><td>Neighbor.</td></tr>\n</table>\n",
        "é".repeat(304)
    );
    let partition = plan(&source, 4096, Layout::Blocks).unwrap();
    let region = &partition.regions[0];
    let bridges = citation_bridges(&source, &partition, region);
    let start = source.find(rule).unwrap();
    assert_eq!(bridges.len(), 1);
    assert!(bridges[0].span.contains(&start));
    let correct = json!({"segment_id":"S2","end_segment_id":"S3","quote":rule,
        "statement":rule,"scope":"document","owner":null,"property":"sample.min_count","value":"2"});
    let mut skipped = correct.clone();
    skipped["end_segment_id"] = json!("S4");
    let mut into_neighbor = correct.clone();
    into_neighbor["quote"] = json!(format!("{rule}</td><td>Neighbor"));
    let mut does_not_cross = correct.clone();
    does_not_cross["quote"] = json!("cold mode");
    let reply = json!({"facts":[correct, skipped, into_neighbor, does_not_cross]}).to_string();
    let before = stage_explicit_owner(&source, region, &reply).unwrap();
    assert_eq!(before[0]["status"], "missing_ambiguous_or_misplaced_quote");
    let after = stage_adjacent_citations(&source, region, &reply, &bridges).unwrap();
    assert_eq!(after[0]["status"], "witnessed_without_entity_locator");
    assert_eq!(
        after[0]["witnesses"][0]["span"],
        json!({"start":start,"end":start+rule.len()})
    );
    for rejected in &after[1..] {
        assert_eq!(rejected["status"], "missing_ambiguous_or_misplaced_quote");
    }

    let repeated = format!(
        "<table>\n<tr><td>{rule}{}{rule}</td><td>Neighbor.</td></tr>\n</table>\n",
        "é".repeat(304 - rule.len())
    );
    let duplicate = plan(&repeated, 4096, Layout::Blocks).unwrap();
    let region = &duplicate.regions[0];
    let witnesses = citation_bridges(&repeated, &duplicate, region);
    let rejected = stage_adjacent_citations(&repeated, region, &reply, &witnesses).unwrap();
    assert_eq!(
        rejected[0]["status"],
        "missing_ambiguous_or_misplaced_quote"
    );

    let adjacent_cells = format!(
        "<table>\n<tr><td>{}</td><td>Unrelated cell.</td></tr>\n</table>\n",
        "é".repeat(307)
    );
    let separate = plan(&adjacent_cells, 4096, Layout::Blocks).unwrap();
    assert!(citation_bridges(&adjacent_cells, &separate, &separate.regions[0]).is_empty());
    let unrelated_lines = "first clause\nsecond clause\n";
    let lines = plan(unrelated_lines, 4096, Layout::Lines).unwrap();
    assert!(citation_bridges(unrelated_lines, &lines, &lines.regions[0]).is_empty());
}

fn controlled_reply(wire: &Value) -> Value {
    let source: Value =
        serde_json::from_str(wire["messages"][1]["content"].as_str().unwrap()).unwrap();
    assert_eq!(source.as_object().unwrap().len(), 2);
    let fragments = source["SOURCE"].as_array().unwrap();
    let find = |text| {
        fragments
            .iter()
            .find(|fragment| fragment["text"].as_str().unwrap().contains(text))
    };
    let citation = |fragment: &Value, quote| json!({"fragment":fragment["fragment"],"quote":quote,"role":"operative"});
    let mut facts = Vec::new();
    for (name, quote) in [
        (IDENTITY, IDENTITY),
        (
            "Reset.Remote",
            "Reset.Remote is a current command sent by the controller.",
        ),
        ("Unused.12", "Reserved. Do not send."),
        ("reset.remote", "A trace may display reset.remote"),
    ] {
        if let Some(fragment) = find(quote) {
            facts.push(json!({
                "assertion":{"segment_id":fragment["segment_id"],"statement":quote,
                    "declaration":{"name":name,"category":"record"}},
                "evidence":[citation(fragment,quote)],
            }));
        }
    }
    let proposals = [
        (
            IDENTITY,
            "temperature.presence",
            "temperature is required",
            "required",
            "sensor_to_controller",
            "required",
            None,
        ),
        (
            IDENTITY,
            "temperature.unit",
            "uses kelvin",
            "kelvin",
            "sensor_to_controller",
            "unit",
            None,
        ),
        (
            IDENTITY,
            "quality.presence",
            CONDITION,
            "required",
            "sensor_to_controller",
            "required",
            Some("sensor is uncalibrated"),
        ),
        (
            "Reset.Remote",
            "delay.presence",
            "an optional delay",
            "optional",
            "controller_to_sensor",
            "optional",
            None,
        ),
        (
            "Reset.Remote",
            "delay.unit",
            "delay in seconds",
            "seconds",
            "controller_to_sensor",
            "unit",
            None,
        ),
        (
            "Reset.Remote",
            "delay.sender_default",
            "When delay is omitted, the sender uses 2 seconds.",
            "2",
            "controller_to_sensor",
            "sender_requirement",
            Some("delay is omitted"),
        ),
        (
            "Reset.Remote",
            "delay.receiver_tolerance",
            "The receiver may also tolerate a missing delay.",
            "permitted",
            "controller_to_sensor",
            "receiver_permission",
            Some("delay is missing"),
        ),
        (
            "@shared",
            "record.terminator",
            "Each record ends with LF.",
            "LF",
            "",
            "required",
            None,
        ),
        (
            "@shared",
            "extension.presence",
            "If operating in maintenance mode, omit the extension.",
            "omit",
            "",
            "required",
            Some("maintenance mode"),
        ),
        (
            "@shared",
            "sample.maximum",
            "Its maximum size is unspecified.",
            "9",
            "",
            "required",
            None,
        ),
    ];
    for (owner, property, quote, value, direction, modality, condition) in proposals {
        let Some(fragment) = find(quote) else {
            continue;
        };
        let mut assertion = json!({"segment_id":fragment["segment_id"],"statement":quote});
        let mut evidence = vec![citation(fragment, quote)];
        if owner == "@shared" {
            assertion["scope"] = json!("document");
        } else if let Some(declaration) = find(owner) {
            assertion["owners"] = json!([{"name":owner,"segment_id":declaration["segment_id"]}]);
            // The test requires the separate occurrence to substantiate attachment.
            if property == "quality.presence" {
                evidence.push(citation(declaration, owner));
            }
        }
        facts.push(
            json!({"assertion":assertion,"evidence":evidence,"property":property,
            "value":value,"condition":condition,"direction":direction,"modality":modality}),
        );
    }
    json!({"facts":facts})
}

#[test]
fn controlled_loopback_preserves_the_conditional_owner_and_reports_false_claims() {
    let capture_dir = std::env::var_os("AIFIX_ATOMIC_CAPTURE_DIR").map(PathBuf::from);
    let root = capture_dir.clone().unwrap_or_else(|| {
        std::env::temp_dir().join(format!("atomic-qualification-{}", std::process::id()))
    });
    fs::create_dir(&root).unwrap();
    let reference = root.join("reference");
    let source = fixture("atomic-synthetic.md");
    let expected = fixture("atomic-synthetic-reference.json");
    run(&[
        "atomic-reference",
        str_path(&source),
        str_path(&reference),
        str_path(&expected),
    ]);

    let provider = Provider::start(|request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/v1/chat/completions");
        let body: Value = serde_json::from_slice(&request.body).unwrap();
        let facts = controlled_reply(&body);
        Response {
            status: 200,
            body: json!({"choices":[{"finish_reason":"stop",
            "message":{"content":facts.to_string()}}]})
            .to_string()
            .into_bytes(),
        }
    })
    .unwrap();
    let address = provider.endpoint();
    let port = address
        .strip_prefix("http://127.0.0.1:")
        .unwrap()
        .split('/')
        .next()
        .unwrap();
    let lines = root.join("lines");
    let rows = root.join("rows");
    let blocks = root.join("blocks");
    for (layout, path) in [("lines", &lines), ("rows", &rows), ("blocks", &blocks)] {
        run(&[
            "atomic-extract",
            str_path(&source),
            str_path(path),
            layout,
            "200",
            "--port",
            port,
            "scripted-atomic",
            "7",
            "1024",
        ]);
    }
    let provider_requests = provider.requests();
    drop(provider);

    let replay = root.join("rows-replayed");
    run(&[
        "atomic-extract",
        str_path(&source),
        str_path(&replay),
        "rows",
        "200",
        "--replay",
        str_path(&rows),
        "scripted-atomic",
        "7",
        "1024",
    ]);
    let compared = root.join("compared");
    let frozen = reference.join("reference.json");
    let controls = fixture("atomic-synthetic-controls.json");
    run(&[
        "atomic-compare",
        str_path(&frozen),
        str_path(&lines),
        str_path(&rows),
        str_path(&compared),
        "--controls",
        str_path(&controls),
    ]);
    let comparison = read(&compared.join("comparison.json"));
    let baseline = &comparison["baseline"];
    let candidate = &comparison["candidate"];
    let corrected_output = root.join("corrected");
    run(&[
        "atomic-compare",
        str_path(&frozen),
        str_path(&lines),
        str_path(&blocks),
        str_path(&corrected_output),
        "--controls",
        str_path(&controls),
    ]);
    let corrected_comparison = read(&corrected_output.join("comparison.json"));
    let corrected = &corrected_comparison["candidate"];
    assert_eq!(
        provider_requests as u64,
        baseline["requests_sent"].as_u64().unwrap()
            + candidate["requests_sent"].as_u64().unwrap()
            + corrected["requests_sent"].as_u64().unwrap()
    );
    assert_eq!(
        read(&replay.join("regions.json"))["regions"],
        read(&rows.join("regions.json"))["regions"]
    );
    for side in [baseline, candidate, corrected] {
        assert_eq!(side["scheduled_bytes"], SOURCE.len());
        assert_eq!(side["matched_reference_declarations"], 2);
        assert_eq!(side["catalogue_occurrences"].as_array().unwrap().len(), 2);
        assert_eq!(
            side["catalogue_occurrences"][0]["reviewed_owner_offset"],
            543
        );
        assert!(side["prompt_tokens"].is_null());
        assert!(side["cached_prompt_tokens"].is_null());
        assert_eq!(
            side["ledger"]["@shared/sample.maximum"]["first_observed_boundary"],
            "false_claim_on_abstention_probe"
        );
    }
    let field = "Sensor.Readout/quality.presence";
    assert_eq!(baseline["ledger"][field]["correct_value"], true);
    assert_eq!(baseline["ledger"][field]["correct_owner_locator"], false);
    assert_eq!(candidate["ledger"][field]["qualification_match"], true);
    assert_eq!(
        corrected["owner_samples"]["Sensor.Readout"]["all_sampled_properties_staged"],
        true
    );
    assert_eq!(candidate["exact_owner_locators"], 5);
    assert_eq!(corrected["exact_owner_locators"], 9);
    assert_eq!(corrected["correct_qualifications"], 9);
    assert!(candidate["ledger"][field]["admitted"].is_null());
    assert_eq!(
        candidate["excluded_declaration_probes_proposed"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    if capture_dir.is_none() {
        fs::remove_dir_all(root).unwrap();
    }
}
