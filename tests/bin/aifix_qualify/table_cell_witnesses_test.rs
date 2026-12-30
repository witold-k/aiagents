// SPDX-License-Identifier: Apache-2.0
use super::*;
use std::process::Command;

#[test]
fn same_spelling_in_another_row_or_a_wrong_extent_fails_the_source_join() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/qualification/fixtures/catalogue-authority");
    let source = std::fs::read_to_string(dir.join("field-directory.md")).unwrap();
    let bytes = Command::new("xz")
        .args(["-d", "-c"])
        .arg(dir.join("field-directory-control-ir.json.xz"))
        .output()
        .unwrap();
    assert!(bytes.status.success());
    let ir: Value = serde_json::from_slice(&bytes.stdout).unwrap();
    let atlas = inventory(&source, sha_bytes(source.as_bytes()).unwrap());
    let measured = verify(&source, &ir, &atlas).unwrap();
    assert_eq!(measured["tables"]["table:828"]["cells"], 9);

    let mut moved = ir.clone();
    let link = moved["graph"]["edges"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|e| e["role"] == "table_cell" && e["to"] == "evidence:965:970")
        .unwrap();
    link["to"] = json!("evidence:526:531");
    assert!(
        verify(&source, &moved, &atlas)
            .unwrap_err()
            .to_string()
            .contains("965..970")
    );

    let mut changed = ir.clone();
    let cell = changed["graph"]["nodes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|n| n["id"] == "cell:table:828:1:0")
        .unwrap();
    cell["rowspan"] = json!(2);
    assert!(
        verify(&source, &changed, &atlas)
            .unwrap_err()
            .to_string()
            .contains("extent")
    );

    let mut missing = ir;
    missing["graph"]["edges"]
        .as_array_mut()
        .unwrap()
        .retain(|e| e["kind"] != "contains" || e["to"] != "cell:table:828:1:0");
    assert!(
        verify(&source, &missing, &atlas)
            .unwrap_err()
            .to_string()
            .contains("Missing physical")
    );
}
