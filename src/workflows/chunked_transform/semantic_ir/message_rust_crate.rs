// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Assemble and qualify a dependency-free crate from independently verified scopes.

use super::{message_packet_rust as packet, message_wire_rust as text};
use crate::workflows::chunked_transform::extraction_fingerprint;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

const MANIFEST: &str = r#"[package]
name = "protocol_messages"
version = "0.1.0"
edition = "2024"
publish = false
"#;

struct Runtime {
    source: &'static str,
    exports: &'static str,
    imports: &'static str,
}

const RUNTIME: &[Runtime] = &[
    Runtime {
        source: text::PARSE_ERROR,
        exports: "ParseError",
        imports: "",
    },
    Runtime {
        source: text::INTEGER_CODE,
        exports: "Integer",
        imports: "",
    },
    Runtime {
        source: text::DECIMAL_CODE,
        exports: "Decimal",
        imports: "",
    },
    Runtime {
        source: text::TEXT_FRAMING,
        exports: "",
        imports: "TextFraming, text_tokens",
    },
    Runtime {
        source: text::TEXT_VALUES,
        exports: "",
        imports: "index_value, text_value",
    },
    Runtime {
        source: packet::ENCODE_ERROR,
        exports: "EncodeError",
        imports: "",
    },
    Runtime {
        source: packet::REQUEST_DECODE_TYPES,
        exports: "DecodeError",
        imports: "",
    },
    Runtime {
        source: packet::INSERT,
        exports: "",
        imports: "insert",
    },
    Runtime {
        source: packet::REQUEST_DECODE_FIELDS,
        exports: "",
        imports: "read",
    },
    Runtime {
        source: packet::REFLECTED_CHECKSUM,
        exports: "",
        imports: "reflected_checksum",
    },
];

struct Module {
    rust: String,
    cases: String,
    contract: String,
}

#[derive(Default)]
pub(super) struct Crate {
    modules: BTreeMap<String, Module>,
}

impl Crate {
    pub(super) fn add(&mut self, module: &str, contract: &str, rust: &str, cases: String) {
        self.modules.insert(
            module.into(),
            Module {
                rust: rust.into(),
                cases,
                contract: contract.into(),
            },
        );
    }

    pub(super) fn publish(&self, destination: &Path, source: &str) -> Value {
        if self.modules.is_empty() {
            return json!({"status": "no_verified_scopes"});
        }
        match self.assemble(destination, source) {
            Ok(path) => json!({
                "status": "integration_tests_passed",
                "path": path,
                "verified_modules": self.modules.len(),
            }),
            Err(detail) => json!({"status": "qualification_failed", "detail": detail}),
        }
    }

    fn assemble(&self, destination: &Path, source: &str) -> Result<String, String> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let stage = destination.join(format!(
            ".rust-crate-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        ));
        fs::create_dir(&stage).map_err(|error| error.to_string())?;
        let result = self.qualify(&stage, destination, source);
        let _ = fs::remove_dir_all(&stage);
        result
    }

    fn qualify(&self, stage: &Path, destination: &Path, source: &str) -> Result<String, String> {
        let path = stage.join("crate");
        let files = self.render(source);
        for (file, content) in &files {
            let output = path.join(file);
            fs::create_dir_all(output.parent().expect("file within crate"))
                .and_then(|()| fs::write(output, content))
                .map_err(|error| error.to_string())?;
        }

        cargo(&path, "fmt", &["--all"])?;
        let mut formatted = String::new();
        // Package identities cover the formatted public sources, provenance and test cases.
        for file in files.keys() {
            let content = fs::read_to_string(path.join(file)).map_err(|error| error.to_string())?;
            writeln!(formatted, "{file:?} {content:?}").unwrap();
        }
        let name = format!("crate_{}", extraction_fingerprint(&formatted, &[]));
        let target = fs::canonicalize(stage)
            .map_err(|error| error.to_string())?
            .join("target");
        let target = target.to_str().ok_or("Non-UTF-8 Cargo target path")?;
        cargo(
            &path,
            "test",
            &["--offline", "--all-targets", "--target-dir", target],
        )?;
        let published = destination.join(&name);
        match fs::rename(&path, &published) {
            Ok(()) => {}
            Err(error) if published.is_dir() => {
                for file in files.keys().map(String::as_str).chain(["Cargo.lock"]) {
                    let staged = fs::read(path.join(file)).map_err(|error| error.to_string())?;
                    if fs::read(published.join(file)).as_ref().ok() != Some(&staged) {
                        return Err(format!(
                            "Crate destination differs from verified output: {error}"
                        ));
                    }
                }
            }
            Err(error) => return Err(error.to_string()),
        }
        Ok(name)
    }

    fn render(&self, source: &str) -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        let mut registry = String::new();
        let mut tests = String::new();
        let mut readme = format!(
            "# Protocol messages\n\nSource fingerprint `{source}`. Each module records its scope and contract fingerprint. The adjacent generation manifest resolves those scopes to semantic records and source evidence.\n\nRun `cargo test --all-targets` to execute the generated contract checks.\n\n"
        );
        let mut used = BTreeSet::new();
        for (module, entry) in &self.modules {
            let mut rust = entry.rust.clone();
            for (index, fragment) in RUNTIME.iter().enumerate() {
                if rust.contains(fragment.source) {
                    used.insert(index);
                    let mut replacement = String::new();
                    if !fragment.exports.is_empty() {
                        writeln!(
                            replacement,
                            "pub use crate::runtime::{{{}}};",
                            fragment.exports
                        )
                        .unwrap();
                    }
                    if !fragment.imports.is_empty() {
                        // TEXT_VALUES contains helpers for two independently optional wire features.
                        writeln!(
                            replacement,
                            "#[allow(unused_imports)]\nuse crate::runtime::{{{}}};",
                            fragment.imports
                        )
                        .unwrap();
                    }
                    rust = rust.replace(fragment.source, &replacement);
                }
            }
            writeln!(rust, "\n/// Fingerprint of the validated generation contract.\npub const CONTRACT_FINGERPRINT: &str = {:?};", entry.contract).unwrap();
            files.insert(format!("src/messages/{module}.rs"), rust);
            writeln!(registry, "pub mod {module};").unwrap();
            writeln!(tests, "mod {module} {{\n    use protocol_messages::messages::{module}::*;\n    #[test]\n    fn contract() {{\n{}\n    }}\n}}", entry.cases).unwrap();
            writeln!(
                readme,
                "- `messages::{module}` uses contract `{}`.",
                entry.contract
            )
            .unwrap();
        }
        let mut lib = String::from("//! Independently verified message codecs and encoders.\n");
        if !used.is_empty() {
            lib.push_str("mod runtime;\n");
            let mut runtime = String::new();
            for index in used {
                let fragment = &RUNTIME[index];
                runtime.push_str(fragment.source);
                if !fragment.exports.is_empty() {
                    writeln!(lib, "pub use runtime::{{{}}};", fragment.exports).unwrap();
                }
            }
            files.insert("src/runtime.rs".into(), runtime);
        }
        lib.push_str("pub mod messages;\n");
        files.insert("Cargo.toml".into(), MANIFEST.into());
        files.insert("README.md".into(), readme);
        files.insert("src/lib.rs".into(), lib);
        files.insert("src/messages/mod.rs".into(), registry);
        files.insert("tests/contracts.rs".into(), tests);
        files
    }
}

fn cargo(path: &Path, command: &str, args: &[&str]) -> Result<(), String> {
    let output = Command::new("cargo")
        .arg(command)
        .args(args)
        .current_dir(path)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .map_err(|error| format!("cargo {command}: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let report = format!("cargo {command} exited with {}", output.status);
        eprintln!(
            "## [CHUNKED] {report}\n{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        Err(report)
    }
}

#[cfg(test)]
#[path = "../../../../tests/workflows/message_rust_crate_test.rs"]
mod tests;
