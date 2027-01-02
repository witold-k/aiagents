use aiagents::runtimetools::buildsystem::Buildsystem;
use build_wrapper::BuildSystem;
use std::fs;

#[test]
fn expanded_upstream_profiles_preserve_aiagents_supported_detection() {
    let dir = std::env::temp_dir().join(format!(
        "aiagents-buildsystem-upstream-{}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("conanfile.py"), "").unwrap();
    assert_eq!(BuildSystem::detect(&dir), Some(BuildSystem::Conan));
    assert_eq!(Buildsystem::from_dir(&dir), Buildsystem::None);
    fs::write(dir.join("meson.build"), "").unwrap();
    assert_eq!(Buildsystem::from_dir(&dir), Buildsystem::Meson);
    fs::remove_file(dir.join("meson.build")).unwrap();
    fs::remove_file(dir.join("conanfile.py")).unwrap();
    fs::write(dir.join("configure.ac"), "").unwrap();
    fs::write(dir.join("Makefile"), "").unwrap();
    assert_eq!(BuildSystem::detect(&dir), Some(BuildSystem::Autotools));
    assert_eq!(Buildsystem::from_dir(&dir), Buildsystem::Make);
    fs::remove_dir_all(&dir).unwrap();

    for unsupported in [
        BuildSystem::Autotools,
        BuildSystem::Bitbake,
        BuildSystem::Conan,
    ] {
        assert_eq!(Buildsystem::from(unsupported), Buildsystem::None);
    }
}
