// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use aiagents::config::{AIProvider, Config};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    process::Command,
    thread,
    time::{Duration, Instant},
};

pub(super) fn read_request(stream: &mut TcpStream) -> String {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut reader = BufReader::new(stream);
    let mut length = None;
    loop {
        let mut line = String::new();
        assert_ne!(reader.read_line(&mut line).unwrap(), 0);
        if line == "\r\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("Content-Length")
        {
            length = Some(value.trim().parse().unwrap());
        }
    }
    let mut body = vec![0; length.unwrap()];
    reader.read_exact(&mut body).unwrap();
    String::from_utf8(body).unwrap()
}

#[test]
fn table_role_request_failure_preserves_diagnostics_and_stops_publication() {
    for (status, body, detail) in [
        ("500 Internal Server Error", "{}", "500"),
        ("200 OK", r#"{"choices":[]}"#, "missing nonempty choices"),
        (
            "200 OK",
            r#"{"choices":[{"message":{"content":"\n\t"}}]}"#,
            "blank text completion",
        ),
    ] {
        assert_table_role_failure(status, body, detail);
    }
}

fn assert_table_role_failure(failure_status: &str, failure_body: &str, error_detail: &str) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap();
    let dir = std::env::temp_dir().join(format!("aifix-table-role-failure-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let config = Config {
        provider: "fixture".into(),
        providerlist: vec![AIProvider {
            name: "fixture".into(),
            active: true,
            endpoint: format!("http://{address}/v1/chat/completions"),
            model: "fixture".into(),
            ..Default::default()
        }],
        taskproviderlist: vec![],
        ..Default::default()
    };
    fs::create_dir(dir.join("config")).unwrap();
    let config_path = dir.join("config/config.json");
    fs::write(&config_path, serde_json::to_vec(&config).unwrap()).unwrap();
    fs::write(
        dir.join("source.md"),
        "# Colors\n\n| Code | Color |\n| --- | --- |\n| R | Red |\n\n# Sizes\n\n| Label | Width |\n| --- | --- |\n| Small | 5 |\n",
    )
    .unwrap();
    let checkpoint = dir.join("source_messages.v10.checkpoint.json");
    let server_checkpoint = checkpoint.clone();
    let failure_status = failure_status.to_owned();
    let failure_body = failure_body.to_owned();
    let server = thread::spawn(move || {
        let mut checkpoint_bytes = None;
        let deadline = Instant::now() + Duration::from_secs(10);
        for (index, marker) in [
            "Extract the relevant atomic assertions",
            "Find relevant atomic assertions missing",
            "Interpret the supplied table",
            "Interpret the supplied table",
        ]
        .into_iter()
        .enumerate()
        {
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(Instant::now() < deadline, "Missing request {index}");
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(err) => panic!("Cannot accept request: {err}"),
                }
            };
            let request = read_request(&mut stream);
            assert!(
                request.contains(marker),
                "Unexpected request {index}: {request}"
            );
            if index == 3 {
                checkpoint_bytes = Some(fs::read(&server_checkpoint).unwrap());
            }
            let (status, body) = if index == 3 {
                (failure_status.as_str(), failure_body.clone())
            } else {
                let content = match index {
                    0 => {
                        r#"{"facts":[{"statement":"Colors","segment_id":"S1","scope":"document"}]}"#
                    }
                    1 => r#"{"facts":[]}"#,
                    _ => "{}",
                };
                (
                    "200 OK",
                    json!({"choices": [{"message": {"content": content}}]}).to_string(),
                )
            };
            write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
        checkpoint_bytes.unwrap()
    });

    let mut command = Command::new(env!("CARGO_BIN_EXE_aifix"));
    command
        .current_dir(&dir)
        .args([
            "-c",
            "config/config.json",
            "-f",
            ".",
            "-t",
            "extract_message_tables",
            "-a",
            "source.md",
        ])
        .env("AIFIX_COVERAGE_AUDIT_JSON", "audit.json")
        .env("AIFIX_LLM_TABLE_ROLES", "1")
        .env_remove("AIFIX_ASSERTION_CACHE_MODEL")
        .env("AIFIX_IDENTITY_REPLAY", "0")
        .env_remove("AIFIX_OFFLINE_REPLAY")
        .env("AIFIX_EXPORT_PARAMETER_INVENTORY", "0")
        .env("AIFIX_STRUCTURE_LLM_REPLAY", "0")
        .env("AIFIX_LLM_STRUCTURE", "0")
        .env("AIFIX_SEMANTIC_VERIFY", "0")
        .env("AIFIX_ASSERTION_VERIFY", "0")
        .env("AIFIX_RELATION_EXTRACT", "0");
    let output = command.output().unwrap();
    let checkpoint_before_failure = server.join().unwrap();
    let staged: Value = serde_json::from_slice(&checkpoint_before_failure).unwrap();
    assert_eq!(staged["candidates"][0]["facts"][0]["statement"], "Colors");
    assert_eq!(
        staged["candidates"][0]["facts"][0]["evidence_quote"],
        "# Colors\n"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains(error_detail), "{stderr}");
    assert_eq!(stderr.matches("FAIL:").count(), 1, "{stderr}");
    let report: Value =
        serde_json::from_slice(&fs::read(dir.join("audit.json.table-roles.json")).unwrap())
            .unwrap();
    assert_eq!(report["diagnostic_only"], true);
    assert_eq!(report["parameter_inventory_source"], "incomplete");
    assert_eq!(report["llm_calls"], 2);
    assert_eq!(report["failed_calls"], 1);
    assert_eq!(report["tables"][0]["status"], "call_failed");
    assert!(
        report["tables"][0]["call_error"]
            .as_str()
            .unwrap()
            .contains(error_detail)
    );
    assert_eq!(report["tables"][0]["rejected"].as_array().unwrap().len(), 1);
    assert_eq!(report["tables"][1]["status"], "skipped_after_call_failure");
    assert_eq!(fs::read(&checkpoint).unwrap(), checkpoint_before_failure);
    assert!(!dir.join("source_messages-json").exists());
    assert!(!dir.join("audit.json.enum-inventory.json").exists());
    // The server has stopped. Resume the same checkpoint with only the replay flag.
    let replay = command
        .env("AIFIX_IDENTITY_REPLAY", "1")
        .env("AIFIX_OFFLINE_REPLAY", "1")
        .env("AIFIX_COVERAGE_AUDIT_JSON", "replay.json")
        .env_remove("AIFIX_LLM_TABLE_ROLES")
        .env_remove("AIFIX_LLM_STRUCTURE")
        .env_remove("AIFIX_SEMANTIC_VERIFY")
        .env_remove("AIFIX_ASSERTION_VERIFY")
        .env_remove("AIFIX_RELATION_EXTRACT")
        .env_remove("AIFIX_STRUCTURE_LLM_REPLAY")
        .output()
        .unwrap();
    assert!(
        replay.status.success(),
        "{}",
        String::from_utf8_lossy(&replay.stderr)
    );
    assert!(dir.join("replay.json.protocol-model.json").is_file());
    assert!(!dir.join("replay.json.table-roles.json").exists());
    assert_eq!(fs::read(&checkpoint).unwrap(), checkpoint_before_failure);
    assert!(!dir.join("source_messages-json").exists());
    fs::remove_dir_all(dir).unwrap();
}
