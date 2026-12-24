// SPDX-License-Identifier: Apache-2.0

use super::{
    consumer,
    fixtures::*,
    metrics::{text, values},
    replay,
};
use serde_json::json;
use std::{collections::BTreeMap, fs, path::Path, process::Command};

const CONSUMER: &str = r#"
use gauge_messages::messages::{
    read_v2_entity_648::Message as Measurement,
    read_v2_entity_726::Message as Archive,
};

#[test]
fn sender_and_receiver_preserve_case() {
    let measurement = Measurement::new().unwrap();
    let archive = Archive::new().unwrap();
    assert_eq!(measurement.encode().as_bytes(), b"ReadV2\n");
    assert_eq!(archive.encode().as_bytes(), b"readV2\n");
    assert_eq!(Measurement::parse(b"ReadV2\n").unwrap(), measurement);
    assert_eq!(Archive::parse(b"readV2\n").unwrap(), archive);
    assert!(Measurement::parse(b"readV2\n").is_err());
    assert!(Archive::parse(b"ReadV2\n").is_err());
    for bytes in [b"READV2\n".as_slice(), b"ReadV2 3\n", b"readV2 3\n", b"ReadV2", b""] {
        assert!(Measurement::parse(bytes).is_err());
        assert!(Archive::parse(bytes).is_err());
    }
}
"#;

fn reacquisition(run: &Path, recovered: bool) -> Result<()> {
    let doc = document(&run.join("document"))?;
    let checkpoint = read(&doc.with_file_name(format!("{}.json", checkpoint_prefix(&doc)?)))?;
    let rejected: Vec<_> = values(&checkpoint["staging_rejections"]).collect();
    if rejected.len() != 3
        || rejected
            .iter()
            .any(|entry| entry["reason"] != "malformed_entry")
    {
        return Err("Malformed locator controls did not remain rejected".into());
    }
    let segments: Vec<_> = rejected
        .iter()
        .map(|value| &value["proposed_segment"])
        .collect();
    let expected = if recovered {
        json!(["S16", null, "S99"])
    } else {
        json!([null, null, null])
    };
    if json!(segments) != expected {
        return Err("Malformed locator rejection provenance differs".into());
    }
    let quote = "The receiver must reject unexpected trailing fields and messages with missing required fields.";
    let mut selected = Vec::new();
    for fact in values(&checkpoint["candidates"]).flat_map(|candidate| values(&candidate["facts"]))
    {
        let statement = text(&fact["statement"])?;
        if matches!(
            statement,
            "Reassign all wire selectors to archived samples." | "Reject everything."
        ) {
            return Err("Malformed response supplied an executable assertion".into());
        }
        if statement == quote {
            selected.push(fact);
        }
    }
    if selected.len() != usize::from(recovered) {
        return Err("Unexpected staged receive sentence count".into());
    }
    if let Some(record) = selected.first()
        && (record["source_byte_offset"] != 534
            || record["statement_byte_offset"] != 534
            || record["segment_id"] != "S16"
            || record["evidence_quote"] != format!("{quote}\n"))
    {
        return Err("Recovered locator does not identify the exact original bytes".into());
    }
    let ir = read(&run.join("audit.json.semantic-ir.json"))?;
    let staged: Vec<_> = values(&ir["graph"]["nodes"])
        .filter(|node| node["kind"] == "staged_assertion" && node["statement"] == quote)
        .collect();
    if staged.len() != usize::from(recovered)
        || staged
            .first()
            .is_some_and(|node| node["proposed_scope"] != "unspecified")
    {
        return Err("Recovered locator gained unintended assertion scope".into());
    }
    Ok(())
}

pub fn execute(args: &[String]) -> Result<()> {
    let (candidate, output, baseline) = match args {
        [candidate, output] => (candidate, output, None),
        [candidate, output, flag, baseline] if flag == "--baseline" => {
            (candidate, output, Some(baseline))
        }
        _ => return Err("Usage: gauge AIFIX OUTPUT [--baseline AIFIX]".into()),
    };
    let output = output_directory(Path::new(output))?;
    let fixture = output.join("fixture");
    fs::create_dir(&fixture)?;
    let archive = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/qualification/fixtures/wire-applicability-gauge.tar.xz");
    if run(
        Command::new("tar")
            .arg("-xJf")
            .arg(archive)
            .arg("-C")
            .arg(&fixture),
        &output.join("extract.log"),
    )? != 0
    {
        return Err("Cannot unpack the gauge archive".into());
    }
    let tests = output.join("consumer-tests");
    fs::create_dir(&tests)?;
    fs::write(tests.join("gauge.rs"), CONSUMER)?;
    let mut cases = Vec::new();
    if let Some(baseline) = baseline {
        cases.extend([("baseline", baseline), ("locator-control-before", baseline)]);
    }
    cases.extend([
        ("candidate", candidate),
        ("declined", candidate),
        ("locator-control-after", candidate),
    ]);
    let gauge_source = fixture.join("gauge.md");
    let mut reports = BTreeMap::new();
    for (name, tool) in cases {
        let receipts = fixture.join(name);
        let mut count = 0;
        for entry in fs::read_dir(&receipts)? {
            if entry?
                .file_name()
                .to_str()
                .is_some_and(|name| name.ends_with(".reply.json"))
            {
                count += 1;
            }
        }
        let run = output.join(name);
        replay::execute(&[
            tool.clone(),
            gauge_source.to_string_lossy().into(),
            receipts.to_string_lossy().into(),
            run.to_string_lossy().into(),
            "1".into(),
            count.to_string(),
            "--cache-model".into(),
            "fixture".into(),
            "--fresh".into(),
        ])?;
        let generated = run.join("document/generated");
        let report = read(&generated.join("manifest.json"))?;
        let passed = !matches!(name, "baseline" | "declined");
        let expected = if passed { 2 } else { 0 };
        let counts = &report["counts"];
        let mut names = report["messages"]
            .as_object()
            .ok_or("Missing gauge identities")?
            .values()
            .map(|row| text(&row["names"][0]))
            .collect::<Result<Vec<_>>>()?;
        names.sort_unstable();
        if counts["complete_directional_payload_contracts"] != 2
            || counts["independently_verified_scopes"] != expected
            || counts["generated_artifacts"] != expected
            || counts["failed_verification_scopes"] != 0
            || names != ["ReadV2", "readV2"]
        {
            return Err(
                format!("Gauge {name} has unexpected verified scopes or identities").into(),
            );
        }
        if name.starts_with("locator-") {
            reacquisition(&run, name == "locator-control-after")?;
        }
        if passed {
            consumer::execute(&[
                tests.to_string_lossy().into(),
                run.join("consumer").to_string_lossy().into(),
                "1".into(),
                format!("gauge_messages={}", generated.display()),
            ])?;
        } else {
            for entry in fs::read_dir(&generated)? {
                if entry?
                    .file_name()
                    .to_str()
                    .is_some_and(|name| name.starts_with("crate_"))
                {
                    return Err("Declined output exposed a Cargo package".into());
                }
            }
        }
        reports.insert(
            name,
            json!({"recorded_requests":count,"verified_scopes":expected}),
        );
    }
    write(&output.join("results.json"), &json!(reports))
}
