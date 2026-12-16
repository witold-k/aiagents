// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

#[test]
fn malformed_cached_reply_does_not_consume_a_recovery_request() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let provider = AIProvider {
        model: "fixture".into(),
        endpoint: format!(
            "http://{}/v1/chat/completions",
            listener.local_addr().unwrap()
        ),
        ..Default::default()
    };
    let server = thread::spawn(move || {
        for reply in ["{", r#"{"evidence":[1]}"#] {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut content_length = 0;
            loop {
                let mut line = String::new();
                assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                if line.trim().is_empty() {
                    break;
                }
                if let Some((key, value)) = line.split_once(':')
                    && key.eq_ignore_ascii_case("content-length")
                {
                    content_length = value.trim().parse::<usize>().unwrap();
                }
            }
            let mut payload = vec![0; content_length];
            reader.read_exact(&mut payload).unwrap();
            assert_ne!(content_length, 0);
            let body = serde_json::json!({"choices":[{"message":{"content":reply}}]}).to_string();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });

    let config = Config::default();
    let directory = std::env::temp_dir().join(format!("aifix-text-budget-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let filter = Pathfilter::new(vec![directory.clone()]);
    let llm = LlmCall::new(
        &config,
        &provider,
        directory.clone(),
        None,
        Tasks::FixCode,
        String::new(),
        Vec::new(),
        &filter,
        &[],
        false,
        128,
    )
    .bounded_text(2, Duration::from_secs(3));
    let scoped_request = |scope| {
        llm.scoped_text_cache(scope)
            .run_semantic_text_step("Return JSON", "Original source", 128, false)
            .unwrap_or_else(|error| panic!("{error}"))
    };
    assert_eq!(scoped_request("original prerequisites"), "{");
    assert_eq!(scoped_request("original prerequisites"), "{");
    assert_eq!(
        scoped_request("changed prerequisites"),
        r#"{"evidence":[1]}"#
    );
    server.join().unwrap();
    let status = llm.text_budget_status().unwrap();
    assert_eq!((status.calls, status.cache_hits), (2, 1));
    assert!(matches!(
        llm.run_semantic_text_step("Try yet another request", "Original source", 128, false),
        Err(LlmCallResult::TextBudgetExhausted("inference_calls"))
    ));
    fs::remove_dir(directory).unwrap();
}
