#[cfg(test)]
mod tests {
    use super::super::TempTree;
    use aiagents::agenttools::load_file_by_symbol::LoadFileBySymbol;
    use fsscanner::pathfilter::Pathfilter;
    use serde_json::json;

    fn rust_project(tree: &TempTree) {
        tree.write(
            "Cargo.toml",
            "[package]\nname = \"resolver-test\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
    }

    fn lookup(tree: &TempTree, symbol: &str) -> String {
        let filter = Pathfilter::new(vec![tree.root().to_path_buf()]);
        LoadFileBySymbol::from_json(tree.root(), &filter, &json!({"symbol": symbol}))
            .unwrap()
            .execute()
            .unwrap()
            .data
    }

    #[test]
    fn resolves_rust_symbol_to_source() {
        let tree = TempTree::new("symbol-rust");
        rust_project(&tree);
        tree.write("src/lib.rs", "pub struct ExampleSymbol;\n");
        let filter = Pathfilter::new(vec![tree.root().to_path_buf()]);
        let tool =
            LoadFileBySymbol::from_json(tree.root(), &filter, &json!({"symbol":"ExampleSymbol"}))
                .unwrap();
        let result = tool.execute().unwrap();
        assert!(result.data.contains("src/lib.rs"));
        assert!(result.data.contains("pub struct ExampleSymbol;"));
    }

    #[test]
    fn unreadable_candidates_are_not_disclosed() {
        let tree = TempTree::new("symbol-filter");
        rust_project(&tree);
        tree.write("src/lib.rs", "pub struct SecretSymbol;\n");
        let allowed = tree.root().join("other");
        std::fs::create_dir_all(&allowed).unwrap();
        let filter = Pathfilter::new(vec![allowed]);
        let tool =
            LoadFileBySymbol::from_json(tree.root(), &filter, &json!({"symbol":"SecretSymbol"}))
                .unwrap();
        let result = tool.execute().unwrap();
        assert!(!result.data.contains("pub struct SecretSymbol;"));
        assert!(!result.data.contains("src/lib.rs"));
    }

    #[test]
    fn missing_symbol_is_rejected() {
        let tree = TempTree::new("symbol-decode");
        let filter = Pathfilter::new(vec![tree.root().to_path_buf()]);
        assert!(LoadFileBySymbol::from_json(tree.root(), &filter, &json!({})).is_err());
    }

    #[test]
    fn rust_qualification_distinguishes_impls_aliases_and_case_sensitive_ambiguity() {
        let tree = TempTree::new("rust-symbol-roles");
        rust_project(&tree);
        tree.write(
            "src/lib.rs",
            "pub mod model;\npub mod other;\npub use model::Widget as PublicWidget;\n",
        );
        tree.write("src/model.rs", "pub struct Widget;\nmod methods;\n");
        tree.write(
            "src/model/methods.rs",
            "impl super::Widget { pub fn enabled(&self) {} }\n",
        );
        tree.write(
            "src/other.rs",
            "#[allow(non_camel_case_types)]\npub struct widget;\npub struct Widget;\n",
        );

        for symbol in ["model::Widget", "resolver_test::PublicWidget"] {
            let result = lookup(&tree, symbol);
            assert!(
                result.contains("2 candidate source file(s)"),
                "{symbol}: {result}"
            );
            assert!(result.contains("pub struct Widget;"));
            assert!(result.contains("pub fn enabled("));
            assert!(!result.contains("src/other.rs"));
        }
        let ambiguous = lookup(&tree, "Widget");
        assert!(ambiguous.contains("3 candidate source file(s)"));
        assert!(ambiguous.contains("src/other.rs"));
        assert!(ambiguous.contains("Refine with a qualified symbol"));
        assert!(!ambiguous.contains("pub struct Widget;"));
        assert!(lookup(&tree, "widget").contains("pub struct widget;"));
        assert!(lookup(&tree, "WIDGET").contains("No readable source files"));
    }

    #[test]
    fn repeated_lookup_observes_new_files_and_edits() {
        let tree = TempTree::new("symbol-fresh");
        rust_project(&tree);
        tree.write("src/lib.rs", "mod submodule;\n");
        let filter = Pathfilter::new(vec![tree.root().to_path_buf()]);
        let tool = LoadFileBySymbol::from_json(
            tree.root(),
            &filter,
            &json!({"symbol":"submodule::Signal"}),
        )
        .unwrap();
        assert!(
            tool.execute()
                .unwrap()
                .data
                .contains("No readable source files")
        );
        tree.write("src/submodule.rs", "pub struct Signal(pub u16);\n");
        assert!(
            tool.execute()
                .unwrap()
                .data
                .contains("pub struct Signal(pub u16);")
        );
        tree.write("src/submodule.rs", "pub struct Signal(pub u32);\n");
        let data = tool.execute().unwrap().data;
        assert!(data.contains("pub struct Signal(pub u32);"));
        assert!(!data.contains("u16"));
    }

    #[test]
    fn caps_large_excerpts_and_candidate_sets() {
        let tree = TempTree::new("symbol-bounds");
        rust_project(&tree);
        let mut modules = String::new();
        for index in 0..15 {
            modules.push_str(&format!("pub mod module{index};\n"));
            tree.write(
                &format!("src/module{index}.rs"),
                &format!(
                    "{}\npub struct Repeated;\n{}",
                    "// irrelevant\n".repeat(250),
                    "// å".repeat(4000)
                ),
            );
        }
        tree.write("src/lib.rs", &modules);
        let list = lookup(&tree, "Repeated");
        assert_eq!(
            list.lines().filter(|line| line.starts_with("src/")).count(),
            8
        );
        assert!(list.contains("15 candidate source file(s)"));
        assert!(list.contains("Candidate list truncated"));
        let excerpt = lookup(&tree, "module3::Repeated");
        assert!(excerpt.contains("pub struct Repeated;"));
        assert!(excerpt.contains("[line truncated]"));
        assert!(excerpt.contains("Excerpt truncated"));
        assert!(excerpt.len() < 8_000);
    }

    #[test]
    fn maven_java_queries_are_case_sensitive_and_scoped_to_sources() {
        let tree = TempTree::new("symbol-java");
        tree.write("pom.xml", "<project/>");
        tree.write(
            "service/src/main/java/org/demo/Widget.java",
            "package org.demo; public class Widget {}\n",
        );
        tree.write(
            "service/target/src/main/java/org/demo/Wrong.java",
            "package org.demo; public class Widget {}\n",
        );
        let result = lookup(&tree, "org.demo.Widget");
        assert!(result.contains("1 candidate source file(s)"), "{result}");
        assert!(result.contains("service/src/main/java/org/demo/Widget.java"));
        assert!(result.contains("public class Widget {}"));
        assert!(lookup(&tree, "org.demo.widget").contains("No readable source files"));
    }

    #[test]
    fn compile_commands_resolves_c_and_cpp_and_deduplicates_database_entries() {
        let tree = TempTree::new("symbol-compile-commands");
        tree.write("sample.c", "int read_sample(void) { return 7; }\n");
        tree.write("sample.cpp", "namespace demo { struct Widget {}; }\n");
        tree.write(
            "include/project.hpp",
            "namespace demo { struct HeaderOnly {}; }\n",
        );
        let database = json!([
            {"directory": tree.root(), "file":"sample.c", "command":"cc -c sample.c"},
            {"directory": tree.root(), "file":"./sample.c", "command":"cc -c sample.c"},
            {"directory": tree.root(), "file":"sample.cpp", "command":"c++ -c sample.cpp"},
        ]);
        let database_path = tree.write("compile_commands.json", &database.to_string());
        assert!(lookup(&tree, "demo::Widget").contains("sample.cpp"));
        assert!(lookup(&tree, "demo::HeaderOnly").contains("include/project.hpp"));
        assert!(lookup(&tree, "read_sample").contains("1 candidate source file(s)"));
        std::fs::rename(database_path, {
            let build = tree.root().join("build");
            std::fs::create_dir(&build).unwrap();
            build.join("compile_commands.json")
        })
        .unwrap();
        assert!(lookup(&tree, "demo::Widget").contains("sample.cpp"));
        assert!(lookup(&tree, "read_sample").contains("int read_sample("));
    }

    #[test]
    fn unsupported_backend_and_database_errors_are_distinct_from_no_match() {
        let tree = TempTree::new("symbol-backend");
        let filter = Pathfilter::new(vec![tree.root().to_path_buf()]);
        let tool =
            LoadFileBySymbol::from_json(tree.root(), &filter, &json!({"symbol":"Sample"})).unwrap();
        assert!(
            tool.execute()
                .unwrap_err()
                .to_string()
                .contains("no supported symbol resolver backend")
        );
        tree.write("compile_commands.json", "{}");
        assert!(
            tool.execute()
                .unwrap_err()
                .to_string()
                .contains("expected an array")
        );
        tree.write("compile_commands.json", "[]");
        assert!(
            tool.execute()
                .unwrap()
                .data
                .contains("No readable source files")
        );
    }

    #[cfg(unix)]
    #[test]
    fn compile_commands_candidate_cannot_escape_through_a_symlink() {
        let tree = TempTree::new("symbol-link-inside");
        let outside = TempTree::new("symbol-link-outside");
        let external = outside.write("external.c", "int external(void) { return 7; }\n");
        std::os::unix::fs::symlink(external, tree.root().join("linked.c")).unwrap();
        tree.write(
            "compile_commands.json",
            &json!([{"directory":tree.root(), "file":"linked.c"}]).to_string(),
        );
        let result = lookup(&tree, "external");
        assert!(result.contains("No readable source files"));
        assert!(!result.contains("external.c"));
    }
}
