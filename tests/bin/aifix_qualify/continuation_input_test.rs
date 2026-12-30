// SPDX-License-Identifier: Apache-2.0
use super::*;

#[test]
fn original_receipt_members_and_cache_context_are_both_required_for_a_restored_input() {
    let root = std::env::temp_dir().join(format!("recorded-input-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let doc = root.join("base/document");
    let receipts = doc.join("checkpoint.diagnostic-receipts");
    fs::create_dir_all(&receipts).unwrap();
    let source = doc.join("section.md");
    fs::write(&source, "Example source.").unwrap();
    let question = |context: &str| json!({"request":{"instruction":"review","context":context,"max_tokens":160},"response":"accepted"});
    write(
        &receipts.join("assertion-first.json"),
        &question("original"),
    )
    .unwrap();
    let original = inventory(&doc).unwrap();
    write(&receipts.join("assertion-later.json"), &question("added")).unwrap();
    let pin = json!({"source_sha256":sha(&source).unwrap(),"model":"fixture","cache_identity":"fixture-profile","starting_input_hashes":original});
    fs::create_dir(root.join("freeze")).unwrap();
    for folder in ["base", "freeze"] {
        write(&root.join(folder).join("results.json"), &pin).unwrap();
    }
    let mut store = serde_json::Map::new();
    for ctx in ["original", "added"] {
        store.insert(
            json!([4, "fixture-profile", "review", 160, 0.0, ctx]).to_string(),
            json!(ctx),
        );
    }
    write(
        &root.join("base/audit.json.assertion-cache.json"),
        &json!(store),
    )
    .unwrap();
    let restore = |output: &str| {
        execute(&["base", "freeze", output].map(|s| root.join(s).display().to_string()))
    };
    restore("restored").unwrap();
    assert_eq!(
        inventory(&root.join("restored/document")).unwrap(),
        original
    );
    let cache = read(&root.join("restored/audit.json.assertion-cache.json")).unwrap();
    assert_eq!(
        entries(&cache).map(|(_, v)| v).collect::<Vec<_>>(),
        [&json!("original")]
    );
    fs::write(&source, "Changed source.").unwrap();
    assert!(restore("rejected").is_err());
    fs::remove_dir_all(root).unwrap();
}
