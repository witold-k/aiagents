// SPDX-License-Identifier: Apache-2.0
use super::*;
use crate::provider::{Provider, Response};

#[test]
fn forced_row_review_changes_only_the_question_and_its_local_introduction() {
    let proposal =
        json!({"table_span":{"start":30,"end":100},"table_introduction":"prior table\nlocal"});
    let row = json!({"table_span":proposal["table_span"],"table_introduction":proposal["table_introduction"],"candidate_cell":"LIMIT","selected_row_span":{"start":44,"end":77}});
    let request = json!({"model":"fixture","temperature":0.0,"max_tokens":160,"messages":[{"role":"user","content":format!("Classify the candidate cell of this admitted catalogue{BOUNDARY}{row}\n")}]});
    let result = revised(&request, &proposal, "local").unwrap();
    assert_eq!(result["model"], request["model"]);
    assert_eq!(result["max_tokens"], request["max_tokens"]);
    assert_eq!(result["temperature"], request["temperature"]);
    let (question, mut recovered, tail) = parts(&result).unwrap();
    assert_eq!(question, questions::ROW_AUTHORITY);
    assert_eq!(tail, "\n");
    assert_eq!(recovered["table_introduction"], "local");
    recovered["table_introduction"] = proposal["table_introduction"].clone();
    assert_eq!(recovered, row);
    let wrong = json!({"table_span":{"start":31,"end":100},"table_introduction":proposal["table_introduction"]});
    assert!(revised(&request, &wrong, "local").is_err());
}

#[test]
fn rejected_table_can_be_probed_and_replayed_with_its_original_rows() {
    let root = std::env::temp_dir().join(format!("catalogue-role-receipts-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let source = "Other table\nLocal\n|Identifier|\n|---|\n|PAD|\n";
    let at = source.find('|').unwrap();
    let base = root.join("base");
    let candidate = root.join("candidate");
    let mut table = json!({"table_span":{"start":at,"end":source.len()},"table_introduction":&source[..at],"header_rows":["Identifier"],"body_sample":["PAD"]});
    let request = |prompt: &str, context: &Value| json!({"model":"fixture","max_tokens":160,"messages":[{"role":"user","content":format!("{prompt}{BOUNDARY}{context}\n")}]});
    for (run, count) in [(&base, 2), (&candidate, 1)] {
        fs::create_dir_all(run.join("receipts")).unwrap();
        fs::create_dir_all(run.join("document")).unwrap();
        fs::write(run.join("document/source.md"), source).unwrap();
        write(&run.join("results.json"), &json!({"requests":count})).unwrap();
    }
    let reply = json!({"choices":[{"message":{"content":"{\"role\":\"other\"}"}}],"usage":{"total_tokens":12}});
    write(
        &base.join("receipts/00001.request.json"),
        &request(questions::TABLE_AUTHORITY, &table),
    )
    .unwrap();
    write(
        &base.join("receipts/00002.request.json"),
        &request(
            "Verify the proposed current message catalogue classification",
            &json!({"table_span":table["table_span"],"source":table}),
        ),
    )
    .unwrap();
    for turn in 1..=2 {
        write(&base.join(format!("receipts/{turn:05}.reply.json")), &reply).unwrap();
    }
    table["table_introduction"] = json!("Local\n");
    write(
        &candidate.join("receipts/00001.request.json"),
        &request(questions::TABLE_AUTHORITY, &table),
    )
    .unwrap();
    let provider = Provider::start(move |_| Response {
        status: 200,
        body: serde_json::to_vec(&reply).unwrap(),
    })
    .unwrap();
    let endpoint = provider.endpoint();
    let port = endpoint
        .strip_prefix("http://127.0.0.1:")
        .unwrap()
        .split('/')
        .next()
        .unwrap();
    let run = |dir: &str, mode: &str, address: &str| {
        execute(&[
            base.display().to_string(),
            candidate.display().to_string(),
            "1".into(),
            "2".into(),
            root.join(dir).display().to_string(),
            mode.into(),
            address.into(),
        ])
    };
    run("live", "--port", port).unwrap();
    assert_eq!(provider.requests(), 4);
    drop(provider);
    run("replay", "--replay", root.join("live").to_str().unwrap()).unwrap();
    assert_eq!(
        read(&root.join("live/result.json")).unwrap(),
        read(&root.join("replay/result.json")).unwrap()
    );
    table["header_rows"] = json!(["Other"]);
    write(
        &candidate.join("receipts/00001.request.json"),
        &request(questions::TABLE_AUTHORITY, &table),
    )
    .unwrap();
    assert!(run("moved", "--replay", root.join("live").to_str().unwrap()).is_err());
    fs::remove_dir_all(root).unwrap();
}
