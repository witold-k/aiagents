// SPDX-License-Identifier: Apache-2.0
use super::*;

#[test]
fn portable_role_replay_distinguishes_correct_answers_from_correct_owners() {
    let dir = std::env::temp_dir().join(format!("atomic-structural-roles-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let archive = fixture("atomic-captured/structural-binding-receipts.tar.xz");
    assert!(
        Command::new("tar")
            .arg("-xJf")
            .arg(archive)
            .arg("-C")
            .arg(&dir)
            .arg("--wildcards")
            .arg("telemetry/*")
            .status()
            .unwrap()
            .success()
    );
    let result = dir.join("result");
    run(&[
        "structural-binding",
        str_path(&fixture("atomic-synthetic.md")),
        str_path(&fixture("structural-binding-cases.json")),
        str_path(&result),
        "--replay",
        str_path(&dir.join("telemetry")),
        "Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        "1",
        "2048",
    ]);
    let grades = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("docs/reviews/research_guided_structural_binding_grades.json");
    let mut rubric = read(&grades);
    rubric["rows"]
        .as_array_mut()
        .unwrap()
        .retain(|r| r[0] == "blind-telemetry");
    let grade = dir.join("grades.json");
    fs::write(&grade, serde_json::to_vec(&rubric).unwrap()).unwrap();
    let scored = dir.join("scored");
    run(&[
        "structural-score",
        str_path(&grade),
        str_path(&scored),
        str_path(&result.join("result.json")),
    ]);
    let scores = read(&scored.join("scores.json"));
    assert_eq!(scores["totals"]["candidate"]["positive_retrieved"], 9);
    assert_eq!(scores["totals"]["candidate"]["positive_correct"], 9);
    assert_eq!(scores["totals"]["candidate"]["positive_grounded"], 2);
    assert_eq!(
        scores["properties"]["Reset.Remote/delay.receiver_tolerance"]["candidate"]["owner"],
        false
    );
    assert_eq!(
        scores["properties"]["@shared/extension.presence"]["candidate"]["grounded"],
        true
    );
    fs::remove_dir_all(dir).unwrap();
}
