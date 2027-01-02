use aiagents::runtimetools::generic_work_step::run_validation;
use build_wrapper::{BuildCommands, CommandSpec, MesonTarget, Stage};
use std::fs;

#[test]
fn validation_respects_optional_meson_stages_and_propagates_failures() {
    let dir =
        std::env::temp_dir().join(format!("aiagents-validation-meson-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let targets = dir.join("intro-targets.json");
    let tests = dir.join("intro-tests.json");
    fs::write(&targets, "[]").unwrap();
    fs::write(&tests, "[]").unwrap();
    let commands = BuildCommands {
        build: Some(CommandSpec::new("true")),
        lint: Some(CommandSpec {
            when_meson_target: Some(MesonTarget {
                introspection: targets.clone(),
                name: "lint".to_owned(),
            }),
            ..CommandSpec::new("false")
        }),
        test: Some(CommandSpec {
            when_meson_tests: Some(tests),
            ..CommandSpec::new("false")
        }),
        ..Default::default()
    };
    let mut stages = Vec::new();
    let result = run_validation(&dir, commands.clone(), |stage| stages.push(stage));
    assert!(!result.has_error());
    assert_eq!(stages, [Stage::Build]);

    fs::write(&targets, r#"[{"name":"lint"}]"#).unwrap();
    let mut stages = Vec::new();
    let result = run_validation(&dir, commands, |stage| stages.push(stage));
    assert!(result.has_error());
    assert_eq!(stages, [Stage::Build, Stage::Lint]);
    fs::remove_dir_all(&dir).unwrap();
}
