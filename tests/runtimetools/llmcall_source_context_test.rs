// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

#[test]
fn diagnostic_locations_use_exact_paths_and_never_follow_denied_links() {
    let directory =
        std::env::temp_dir().join(format!("aifix-diagnostic-paths-{}", std::process::id()));
    let project = directory.join("project");
    fs::create_dir_all(project.join("src/nested")).unwrap();
    fs::write(project.join("src/widget.cc"), "not the cited widget").unwrap();
    let cited = project.join("src/nested/widget.cc");
    fs::write(
        &cited,
        format!(
            "{}// cited widget\n{}",
            "// early\n".repeat(90),
            "// tail\n".repeat(100)
        ),
    )
    .unwrap();
    fs::write(project.join("src/Widget.java"), "class SelectedWidget {}\n").unwrap();
    fs::write(project.join("src/extra.rs"), "pub struct Excluded;\n").unwrap();
    let external = directory.join("external.rs");
    fs::write(&external, "outside file contents").unwrap();
    std::os::unix::fs::symlink(&external, project.join("src/link.rs")).unwrap();

    let config = Config::default();
    let provider = AIProvider::default();
    let filter = Pathfilter::new(vec![project.clone()]);
    let llm = LlmCall::new(
        &config,
        &provider,
        project,
        None,
        Tasks::FixCode,
        String::new(),
        Vec::new(),
        &filter,
        &[],
        false,
        128,
    );
    let diagnostic = format!(
        "  --> src/link.rs:1:5\n{}:1:5: denied\nsrc/nested/widget.cc:91:3: error: cited\n{}:91:3: note: repeated\n[ERROR] src/Widget.java:[1,5] error\n ::: src/extra.rs:1:1",
        external.display(),
        cited.display(),
    );
    let (excerpts, count) = llm.diagnostic_source_excerpts(&diagnostic, 2);
    assert_eq!(count, 2);
    assert_eq!(excerpts.matches("SOURCE EXCERPT:").count(), 2);
    assert!(excerpts.contains("src/nested/widget.cc"));
    assert!(excerpts.contains("    91: // cited widget"));
    assert!(excerpts.contains("class SelectedWidget"));
    assert!(excerpts.contains("Additional diagnostic source locations omitted"));
    for excluded in [
        "outside file contents",
        "not the cited widget",
        "struct Excluded",
        "src/link.rs",
    ] {
        assert!(!excerpts.contains(excluded), "{excerpts}");
    }
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn stale_original_requires_a_reload_unless_the_explicit_input_was_refreshed() {
    let directory =
        std::env::temp_dir().join(format!("aifix-diagnostic-stale-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let path = directory.join("source.txt");
    let config = Config::default();
    let provider = AIProvider::default();
    let filter = Pathfilter::new(vec![directory.clone()]);
    let inputs = [path.clone()];
    let stale = serde_json::json!({
        "action":"save_file_part", "file":"source.txt", "index":0,
        "original":"stale source", "content":"replacement",
    })
    .to_string();

    for selected in [&[][..], &inputs[..]] {
        fs::write(&path, "stale source").unwrap();
        let llm = LlmCall::new(
            &config,
            &provider,
            directory.clone(),
            None,
            Tasks::FixCode,
            String::new(),
            Vec::new(),
            &filter,
            selected,
            false,
            128,
        );
        fs::write(&path, "current source").unwrap();
        assert!(!llm.handle_text_action(&stale).is_valid());
        let request = llm.messages.borrow().to_json();
        let context = request[0]["content"].as_str().unwrap();
        assert!(!context.contains("stale source"));
        if selected.is_empty() {
            assert!(context.contains("Reload the target with load_file_part or load_file"));
            assert!(!context.contains("current source"));
        } else {
            assert!(context.contains("The attached file was refreshed"));
            assert!(context.contains("current source"));
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "current source");
    }
    fs::remove_dir_all(directory).unwrap();
}
