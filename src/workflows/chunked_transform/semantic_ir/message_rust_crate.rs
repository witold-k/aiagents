// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Assemble and qualify a dependency-free crate from independently verified scopes.

use super::{RustModule, message_wire_rust as text};
use crate::workflows::chunked_transform::extraction_fingerprint;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

use text::{CodecVerification, structured::typed::field_name};

fn package_name(document: &str) -> String {
    let stem = Path::new(document)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(document);
    let mut name = field_name(stem);
    // Cargo package identifiers and local filesystem components have finite lengths.
    if name.len() > 50 {
        let suffix = extraction_fingerprint(stem, &[]);
        name.truncate(40);
        write!(name, "_{}", &suffix[..8]).unwrap();
    }
    format!("{}_messages", name.trim_end_matches('_'))
}

pub(super) fn scope_module(label: Option<&str>, stable_id: &str) -> String {
    if let Some(label) = label {
        let mut stem = field_name(label);
        stem.truncate(60);
        format!("{stem}_{stable_id}")
    } else {
        stable_id.into()
    }
}

/// Reserve public names using the whole document, including unsupported and unselected
/// entities, so that a copied master yields the same import paths in selective output.
pub(super) fn public_names<'a>(
    labels: &BTreeMap<&'a str, &'a str>,
    mut reserved: BTreeSet<String>,
) -> BTreeMap<&'a str, String> {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for (&entity, &label) in labels {
        groups
            .entry(field_name(label))
            .or_default()
            .push((entity, label));
    }
    let mut names = BTreeMap::new();
    for (stem, entries) in groups {
        let ambiguous = entries.len() > 1;
        for (entity, label) in entries {
            let name = if !ambiguous {
                stem.clone()
            } else if label.len() == 1 && label.as_bytes()[0].is_ascii_alphabetic() {
                let case = if label.as_bytes()[0].is_ascii_uppercase() {
                    "upper"
                } else {
                    "lower"
                };
                format!("{stem}_{case}")
            } else {
                format!("{stem}_{}", field_name(entity))
            };
            names.insert(
                entity,
                text::structured::typed::unique_name(name, &mut reserved),
            );
        }
    }
    names
}

pub(super) struct Origin<'a> {
    pub document: &'a str,
    pub source: &'a str,
    pub snapshot: &'a str,
    pub policy: Value,
}

pub(super) struct Scope<'a> {
    pub public_name: Option<&'a str>,
    pub prepared: &'a Value,
    pub examples: &'a [std::ops::Range<usize>],
    pub module: &'a str,
    pub entity: &'a str,
    pub scope: &'a str,
    pub name: Option<&'a str>,
    pub selector: Option<&'a Value>,
    pub transport: bool,
    pub contract: &'a str,
    pub rejections: Vec<String>,
}

/// Independent executable expectations attached to one emitted scope.
#[derive(Clone, Default)]
pub(super) struct ContractTests {
    pub source_spans: Vec<std::ops::Range<usize>>,
    pub assertions: String,
    pub usage: Option<String>,
    pub packet: Option<Vec<u8>>,
    pub transport_frame: Option<Vec<u8>>,
}

impl From<&str> for ContractTests {
    fn from(assertions: &str) -> Self {
        Self {
            assertions: assertions.into(),
            ..Self::default()
        }
    }
}

#[derive(Clone)]
struct Module {
    artifact: String,
    public_name: Option<String>,
    rust: RustModule,
    cases: ContractTests,
    rejections: Vec<String>,
    contract: String,
    namespace: &'static str,
    provenance: Value,
}

/// Paths within the immutable, Cargo-qualified package.
#[derive(Clone, serde::Serialize)]
pub(super) struct QualifiedScope {
    pub module: String,
    pub source: String,
    pub test: String,
}

impl Module {
    fn location(&self, module: &str) -> QualifiedScope {
        QualifiedScope {
            module: format!("{}::{module}", self.namespace),
            source: format!("src/{}/{module}.rs", self.namespace),
            test: format!("tests/scopes/{module}.rs"),
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Crate {
    modules: BTreeMap<String, Module>,
}

pub(super) struct Qualification {
    pub report: Value,
    pub outcomes: BTreeMap<String, CodecVerification>,
    pub qualified_scopes: BTreeMap<String, QualifiedScope>,
}

struct Failure {
    status: CodecVerification,
    detail: String,
}

impl Failure {
    fn attributable(&self) -> bool {
        matches!(
            self.status,
            CodecVerification::CompilationFailed
                | CodecVerification::BehaviorFailed
                | CodecVerification::CasesUnavailable
        )
    }
}

impl From<std::io::Error> for Failure {
    fn from(error: std::io::Error) -> Self {
        Self {
            status: CodecVerification::ExecutionUnavailable,
            detail: error.to_string(),
        }
    }
}

impl Crate {
    pub(super) fn add(&mut self, scope: Scope<'_>, rust: &RustModule, cases: ContractTests) {
        let module = scope_module(scope.name, scope.module);
        let namespace = if scope.transport {
            "transport"
        } else {
            "messages"
        };
        self.modules.insert(
            module,
            Module {
                artifact: scope.module.into(),
                public_name: scope.public_name.map(str::to_owned),
                rejections: scope.rejections,
                rust: rust.clone(),
                cases,
                contract: scope.contract.into(),
                namespace,
                provenance: json!({
                    "name": scope.name,
                    "wire_selector": scope.selector,
                    "entity": if scope.transport { None } else { Some(scope.entity) },
                    "scope": scope.scope,
                    "contract_fingerprint": scope.contract,
                    "semantic_records": scope.prepared["records"].as_object().map(|records| records.keys().collect::<Vec<_>>()).unwrap_or_default(),
                    "source_evidence": scope.prepared["nodes"].as_array().into_iter().flatten()
                        .filter(|node| node["kind"] == "evidence")
                        .map(|node| (node["id"].as_str().expect("validated graph node identity"), &node["span"]))
                        .collect::<BTreeMap<_,_>>(),
                    "source_example_spans": scope.examples,
                    "source_example_coverage": if scope.examples.is_empty() { "no_independent_source_vector_executed" } else { "original_source_examples_executed" },
                }),
            },
        );
    }

    pub(super) fn publish(&self, destination: &Path, origin: &Origin<'_>) -> Qualification {
        let mut outcomes = BTreeMap::new();
        if self.modules.is_empty() {
            return Qualification {
                report: json!({"status": "no_verified_scopes"}),
                qualified_scopes: BTreeMap::new(),
                outcomes,
            };
        }
        let result = self.assemble(destination, origin, true);
        let mut count = self.modules.len();
        let mut diagnostics = BTreeMap::new();
        let result = match result {
            Err(error) if self.modules.len() > 1 && error.attributable() => {
                // Diagnose individual failures only when the shared build fails.
                let mut passing = Self::default();
                self.isolate(destination, origin, &mut passing, &mut diagnostics);
                for (module, failure) in &diagnostics {
                    outcomes.insert(module.clone(), failure.status);
                }
                count = passing.modules.len();
                if count == self.modules.len() {
                    for module in self.modules.values() {
                        outcomes.insert(
                            module.artifact.clone(),
                            CodecVerification::CollectionConflict,
                        );
                    }
                    Err(error)
                } else if count == 0 {
                    Err(error)
                } else {
                    let combined = passing.assemble(destination, origin, true);
                    if combined.as_ref().is_err_and(Failure::attributable) {
                        for module in passing.modules.values() {
                            outcomes.insert(
                                module.artifact.clone(),
                                CodecVerification::CollectionConflict,
                            );
                        }
                    }
                    combined
                }
            }
            result => result,
        };
        let mut report = match result {
            Ok(path) => {
                for module in self.modules.values() {
                    outcomes
                        .entry(module.artifact.clone())
                        .or_insert(CodecVerification::Verified);
                }
                json!({
                    "status": "integration_tests_passed", "path": path, "package": package_name(origin.document),
                    "manifest": "generation.json", "verified_modules": count,
                })
            }
            Err(error) => {
                for module in self.modules.values() {
                    outcomes
                        .entry(module.artifact.clone())
                        .or_insert(error.status);
                }
                json!({"status": "qualification_failed", "reason": error.status, "detail": error.detail})
            }
        };
        if !diagnostics.is_empty() {
            report["scope_diagnostics"] = json!(
                diagnostics
                    .iter()
                    .map(|(module, failure)| (
                        module,
                        json!({
                            "reason": failure.status, "detail": failure.detail
                        })
                    ))
                    .collect::<BTreeMap<_, _>>()
            );
        }
        let qualified_scopes = self
            .modules
            .iter()
            .filter(|(_, entry)| {
                outcomes.get(&entry.artifact) == Some(&CodecVerification::Verified)
            })
            .map(|(name, entry)| (entry.artifact.clone(), entry.location(name)))
            .collect();
        Qualification {
            report,
            outcomes,
            qualified_scopes,
        }
    }

    fn isolate(
        &self,
        destination: &Path,
        origin: &Origin<'_>,
        passing: &mut Self,
        diagnostics: &mut BTreeMap<String, Failure>,
    ) {
        let midpoint = self.modules.len().div_ceil(2);
        let mut left = self.clone();
        let split = self
            .modules
            .keys()
            .nth(midpoint)
            .expect("group of two or more");
        let right = Self {
            modules: left.modules.split_off(split),
        };
        for mut group in [left, right] {
            match group.assemble(destination, origin, false) {
                Ok(_) => passing.modules.append(&mut group.modules),
                Err(error) if group.modules.len() > 1 && error.attributable() => {
                    group.isolate(destination, origin, passing, diagnostics);
                }
                Err(error) => {
                    for module in group.modules.values() {
                        diagnostics.insert(
                            module.artifact.clone(),
                            Failure {
                                status: error.status,
                                detail: error.detail.clone(),
                            },
                        );
                    }
                }
            }
        }
    }

    fn assemble(
        &self,
        destination: &Path,
        origin: &Origin<'_>,
        activate: bool,
    ) -> Result<String, Failure> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let stage = destination.join(format!(
            ".rust-crate-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        ));
        fs::create_dir(&stage)?;
        let result = self.qualify(&stage, destination, origin, activate);
        let _ = fs::remove_dir_all(&stage);
        result
    }

    fn qualify(
        &self,
        stage: &Path,
        destination: &Path,
        origin: &Origin<'_>,
        activate: bool,
    ) -> Result<String, Failure> {
        let path = stage.join("crate");
        let package = package_name(origin.document);
        let files = self.render(origin, &package);
        for (file, content) in &files {
            let output = path.join(file);
            fs::create_dir_all(output.parent().expect("file within crate"))
                .and_then(|()| fs::write(output, content))?;
        }

        cargo(&path, "fmt", &["--all"])?;
        cargo(&path, "generate-lockfile", &["--offline"])?;
        let manifest_path = path.join("generation.json");
        let mut provenance: Value =
            serde_json::from_str(&files["generation.json"]).map_err(std::io::Error::other)?;
        let mut inventory = BTreeMap::new();
        for file in files.keys().map(String::as_str).chain(["Cargo.lock"]) {
            if file != "generation.json" {
                let formatted = fs::read_to_string(path.join(file))?;
                inventory.insert(file, extraction_fingerprint(&formatted, &[]));
            }
        }
        provenance["file_fingerprints"] = json!(inventory);
        provenance["fingerprint_algorithm"] = json!("aifix_length_prefixed_fnv1a64");
        let manifest = format!("{provenance:#}\n");
        fs::write(manifest_path, &manifest)?;
        let name = format!("crate_{}", extraction_fingerprint(&manifest, &[]));
        let target = fs::canonicalize(stage)?.join("target");
        let target = target
            .to_str()
            .ok_or_else(|| std::io::Error::other("Non-UTF-8 Cargo target path"))?;
        cargo(&path, "fmt", &["--all", "--", "--check"])?;
        let build = [
            "--offline",
            "--locked",
            "--all-targets",
            "--target-dir",
            target,
        ];
        cargo(&path, "check", &build)?;
        cargo(
            &path,
            "clippy",
            &[&build[..], &["--", "-D", "warnings"]].concat(),
        )?;
        let test_args = ["--", "--format", "pretty", "--color", "never"];
        for profile in [&[][..], &["--release"][..]] {
            let result = cargo(&path, "test", &[&build[..], profile, &test_args].concat())?;
            self.require_executed(&result.stdout)?;
        }

        cargo(
            &path,
            "test",
            &["--offline", "--locked", "--doc", "--target-dir", target],
        )?;
        // Use the published integration suite as an independent Cargo path consumer.
        let consumer = stage.join("consumer");
        fs::create_dir(&consumer)?;
        let manifest = format!(
            "[workspace]\n[package]\nname = \"path_consumer\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[dependencies]\n{package} = {{ path = \"../crate\" }}\n[[test]]\nname = \"public_api\"\npath = \"../crate/tests/contracts.rs\"\n"
        );
        fs::write(consumer.join("Cargo.toml"), manifest)?;
        cargo(&consumer, "generate-lockfile", &["--offline"])?;
        let external = cargo(&consumer, "test", &[&build[..], &test_args].concat())?;
        self.require_executed(&external.stdout)?;
        if !activate {
            return Ok(name);
        }
        let published = destination.join(&name);
        if published.try_exists()? {
            verify_existing(&path, &published)?;
        } else if let Err(error) = fs::rename(&path, &published) {
            if !published.is_dir() {
                return Err(error.into());
            }
            verify_existing(&path, &published)?;
        }
        Ok(name)
    }

    /// Confirm Cargo actually ran each published scope test. A successful exit
    /// with a missing registration or an ignored test cannot verify the contract.
    fn require_executed(&self, stdout: &[u8]) -> Result<(), Failure> {
        let listing = String::from_utf8_lossy(stdout);
        let passed: BTreeSet<_> = listing
            .lines()
            .filter_map(|line| {
                line.strip_prefix("test ")?
                    .strip_suffix(" ... ok")?
                    .strip_suffix("::contract")
            })
            .collect();
        if let Some(module) = self
            .modules
            .keys()
            .find(|module| !passed.contains(module.as_str()))
        {
            return Err(Failure {
                status: CodecVerification::CasesUnavailable,
                detail: format!("Cargo did not execute {module}::contract successfully"),
            });
        }
        Ok(())
    }

    fn render(&self, origin: &Origin<'_>, package: &str) -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        let mut registries = BTreeMap::<&str, String>::new();
        let mut tests = String::new();
        let mut scopes = BTreeMap::new();
        let mut facades = BTreeMap::<&str, BTreeMap<&str, &str>>::new();
        let mut pairs = BTreeMap::<&str, BTreeMap<&str, (&str, &[u8])>>::new();
        let mut first_example = None;
        let Origin {
            document,
            source,
            snapshot,
            ..
        } = origin;
        let mut readme = format!(
            "# {package}\n\nTyped wire protocols from `{document}`. Add this package to your application's Cargo.toml using the path to this directory.\n\n```toml\n[dependencies]\n{package} = {{ path = \"../protocol\" }}\n```\n\nRun `cargo test --all-targets` for the published contract tests and `cargo test --doc` for consumer examples. Source fingerprint `{source}`. Validated JSON master snapshot `{snapshot}`. The generation.json manifest lists exact wire identities, semantic evidence and verification coverage.\n\n## Available scopes\n\n"
        );
        let mut used = BTreeSet::new();
        let mut owners = BTreeMap::new();
        let mut components = super::message_rust_module::Components::default();
        let mut numeric_owners = BTreeMap::new();
        for (module, entry) in &self.modules {
            let owner = entry.rust.directional_api.as_ref().and_then(|api| {
                use std::collections::btree_map::Entry;
                match owners.entry((
                    entry.namespace,
                    api,
                    entry
                        .rust
                        .components
                        .iter()
                        .map(|usage| &usage.definition)
                        .collect::<Vec<_>>(),
                )) {
                    Entry::Vacant(slot) => {
                        slot.insert(module.as_str());
                        None
                    }
                    Entry::Occupied(slot) => Some(*slot.get()),
                }
            });
            let mut rust = entry.rust.library(owner, &mut used, &mut components);
            writeln!(rust, "\n/// Fingerprint of the validated generation contract.\npub const CONTRACT_FINGERPRINT: &str = {:?};", entry.contract).unwrap();
            let namespace = entry.namespace;
            let QualifiedScope {
                source: source_file,
                test: test_file,
                ..
            } = entry.location(module);
            let mut scope = entry.provenance.clone();
            let api_path = if let Some(alias) = entry.public_name.as_deref() {
                let scope_name = entry.provenance["scope"].as_str().expect("scope name");
                facades.entry(alias).or_default().insert(scope_name, module);
                let child = match scope_name {
                    "application_request" | "application_request_codec" => "::request",
                    "application_success_response" | "application_success_response_codec" => {
                        "::response"
                    }
                    "wire" => "::behavior",
                    _ => "",
                };
                format!("{namespace}::{alias}{child}")
            } else {
                format!("{namespace}::{module}")
            };
            scope["public_api"] = json!(api_path);
            if !entry.rust.parameter_types.is_empty() {
                scope["parameter_types"] = json!(entry.rust.parameter_types);
            }
            scope["source"] = json!(source_file);
            if let Some(owner) = owner {
                scope["shares_directional_type_with"] = json!(format!("{namespace}::{owner}"));
            }
            scope["test"] = json!(test_file);
            scope["executable_test"] = json!(format!("{module}::contract"));
            scope["verification"] = json!("cargo_contract_passed");
            if entry.cases.usage.is_some() || !entry.rejections.is_empty() {
                scope["api_tests"] = json!(format!("tests/api/{module}.md"));
                scope["compile_fail_cases"] = json!(entry.rejections.len());
            }
            scopes.insert(format!("{namespace}::{module}"), scope);
            files.insert(source_file, rust);
            let registry = registries.entry(namespace).or_default();
            if entry.cases.usage.is_some() || !entry.rejections.is_empty() {
                let mut doc = String::new();
                if let Some(usage) = &entry.cases.usage {
                    let example =
                        format!("```rust\nuse {package}::{api_path}::*;\n\n{usage}\n```\n");
                    doc.push_str(&example);
                    first_example.get_or_insert(example);
                }
                if !entry.rejections.is_empty() {
                    doc.push_str("\nThe type system rejects these uses of the generated API.\n");
                }
                for check in &entry.rejections {
                    writeln!(doc, "\n```compile_fail\n# use {package}::{namespace}::{module}::*;\n{check}\n```").unwrap();
                }
                files.insert(format!("tests/api/{module}.md"), doc);
                writeln!(
                    registry,
                    "#[doc = include_str!(\"../../tests/api/{module}.md\")]"
                )
                .unwrap();
            }
            writeln!(registry, "pub mod {module};").unwrap();
            if let Some(api) = &entry.rust.directional_api
                && let Some(owner) = owner
            {
                let ty = api.message_type;
                writeln!(tests, "#[test]\nfn {module}_type_identity() {{\n    let _: fn({package}::{namespace}::{owner}::{ty}) -> {package}::{namespace}::{module}::{ty} = std::convert::identity;\n}}").unwrap();
            }
            for part in entry.rust.runtime.iter().chain(
                entry
                    .rust
                    .directional_api
                    .iter()
                    .flat_map(|api| &api.runtime),
            ) {
                if matches!(
                    part,
                    super::RuntimePart::Integer
                        | super::RuntimePart::Decimal
                        | super::RuntimePart::UnsignedInteger
                ) {
                    let ty = part.exports().expect("public numeric type");
                    let path = format!("{package}::{namespace}::{module}::{ty}");
                    if let Some(first) = numeric_owners.get(ty) {
                        writeln!(tests, "#[test]\nfn {module}_{}_identity() {{ let value: {path} = {first}::from(1u8); assert_eq!(value.to_string(), \"1\"); }}", ty.to_ascii_lowercase()).unwrap();
                    } else {
                        numeric_owners.insert(ty, path);
                    }
                }
            }
            writeln!(tests, "#[path = \"scopes/{module}.rs\"]\nmod {module};").unwrap();
            files.insert(
                test_file,
                format!(
                    "use {package}::{namespace}::{module}::*;\n#[test]\nfn contract() {{\n{}\n}}\n",
                    entry.cases.assertions
                ),
            );
            if let Some(bytes) = &entry.cases.packet
                && let (Some(entity), Some(scope)) = (
                    entry.provenance["entity"].as_str(),
                    entry.provenance["scope"].as_str(),
                )
            {
                pairs
                    .entry(entity)
                    .or_default()
                    .insert(scope, (module, bytes));
            }
            writeln!(
                readme,
                "- `{api_path}` implements `{}` (contract `{}`).",
                entry.provenance["scope"].as_str().expect("scope name"),
                entry.contract
            )
            .unwrap();
        }
        for (alias, scopes) in facades {
            let registry = registries
                .get_mut("messages")
                .expect("application message namespace");
            writeln!(registry, "pub mod {alias} {{").unwrap();
            for (child, preferred) in [
                (
                    "frame",
                    &[
                        "text_frame_codec",
                        "text_frame_encoder",
                        "text_empty_frame_encoder",
                    ][..],
                ),
                (
                    "request",
                    &["application_request_codec", "application_request"][..],
                ),
                (
                    "response",
                    &[
                        "application_success_response_codec",
                        "application_success_response",
                    ][..],
                ),
                ("behavior", &["wire"][..]),
            ] {
                if let Some(module) = preferred.iter().find_map(|scope| scopes.get(scope)) {
                    writeln!(registry, "    pub use super::{module} as {child};").unwrap();
                    match child {
                        "frame" => registry.push_str("    pub use frame::*;\n"),
                        "request" => registry.push_str("    pub use request::Request;\n"),
                        "response" => registry.push_str("    pub use response::Response;\n"),
                        "behavior" if scopes.len() == 1 => {
                            registry.push_str("    pub use behavior::*;\n")
                        }
                        _ => {}
                    }
                }
            }
            registry.push_str("}\n");
        }
        let mut shared_tests = Vec::new();
        let mut numbers = String::new();
        if numeric_owners.contains_key("Integer") || numeric_owners.contains_key("Decimal") {
            writeln!(numbers, "use {package}::Integer;").unwrap();
            numbers.push_str(
                r#"
#[test]
fn integer_conversions_order_and_formatting_are_exact() {
    let high: Integer = "18446744073709551616".parse().unwrap();
    assert!(high > Integer::from(u64::MAX));
    assert!(u64::try_from(&high).is_err());
    assert_eq!("-000".parse::<Integer>().unwrap(), Integer::from(0));
    assert_eq!(high.to_string(), "18446744073709551616");
}
"#,
            );
        }
        if numeric_owners.contains_key("Decimal") {
            writeln!(numbers, "use {package}::Decimal;").unwrap();
            numbers.push_str(
                r#"
#[test]
fn decimal_coefficients_preserve_value_and_fractional_precision() {
    let value = Decimal::from_scaled(-12050, 4).unwrap();
    assert_eq!(value.to_string(), "-1.205");
    assert_eq!(value, "-01.20500".parse().unwrap());
    assert!(value < Decimal::from(-1));
    assert!(i64::try_from(&value).is_err());
    let (coefficient, scale) = value.into_scaled_parts();
    assert_eq!((coefficient, scale), (Integer::from(-1205), 3));
    let large: Integer = "184467440737095516160123".parse().unwrap();
    assert_eq!(Integer::try_from(Decimal::from(large.clone())).unwrap(), large);
    assert_eq!(Decimal::from_scaled(-3, 5).unwrap().into_scaled_parts(), (Integer::from(-3), 5));
    assert_eq!(i16::try_from(&Decimal::from(-12)).unwrap(), -12);
    let small = Decimal::from_scaled(1, 21).unwrap();
    assert_eq!(small.to_string(), "0.000000000000000000001");
}
"#,
            );
        }
        if numeric_owners.contains_key("UnsignedInteger") {
            writeln!(numbers, "use {package}::UnsignedInteger;").unwrap();
            numbers.push_str(
                r#"
#[test]
fn sparse_indices_have_an_unbounded_unsigned_domain() {
    let maximum = UnsignedInteger::from(u128::MAX);
    let next: UnsignedInteger = "340282366920938463463374607431768211456".parse().unwrap();
    assert!(next > maximum);
    assert!(u128::try_from(&next).is_err());
    assert!(UnsignedInteger::try_from(Integer::from(-1)).is_err());
    assert_eq!("00012".parse::<UnsignedInteger>().unwrap(), UnsignedInteger::from(12u8));
}
"#,
            );
        }
        if !numbers.is_empty() {
            shared_tests.push("tests/shared/numbers.rs");
            files.insert("tests/shared/numbers.rs".into(), numbers);
            tests.push_str("#[path = \"shared/numbers.rs\"]\nmod numbers;\n");
        }
        let mut relationships = String::new();
        for scopes in pairs.values() {
            if let (Some((request, outgoing)), Some((response, incoming))) = (
                scopes.get("application_request_codec"),
                scopes.get("application_success_response_codec"),
            ) {
                writeln!(relationships, "#[test]\nfn {request}_reply() {{\n    use {package}::messages::{{{request} as request, {response} as response}};\n    let outgoing = &{outgoing:?};\n    let incoming = &{incoming:?};\n    let sent = request::decode(outgoing).unwrap();\n    let reply = response::decode(incoming, sent.sequence()).unwrap();\n    assert_eq!(sent.sequence(), reply.sequence());\n    assert!(request::decode(incoming).is_err());\n    assert!(response::decode(outgoing, sent.sequence()).is_err());\n}}").unwrap();
            }
        }
        if let Some((transport, _)) = self
            .modules
            .iter()
            .find(|(_, item)| item.provenance["scope"] == "escaped_stream_frame_codec")
        {
            for (request, entry) in &self.modules {
                if entry.provenance["scope"] == "application_request_codec"
                    && let (Some(packet), Some(frame)) =
                        (&entry.cases.packet, &entry.cases.transport_frame)
                {
                    writeln!(relationships, "#[test]\nfn {request}_on_stream() {{\n    use {package}::{{messages::{request} as request, transport::{transport} as stream}};\n    let packet = &{packet:?};\n    let frame = &{frame:?};\n    let message = request::decode(packet).unwrap();\n    assert_eq!(stream::wrap(&message.encode().unwrap(), true).unwrap(), frame.as_slice());\n    let received = stream::decode_frame(frame, packet.len()).unwrap().unwrap();\n    assert_eq!(request::decode(&received).unwrap(), message);\n}}").unwrap();
                }
            }
        }
        if !relationships.is_empty() {
            tests.push_str("#[path = \"shared/relationships.rs\"]\nmod relationships;\n");
            shared_tests.push("tests/shared/relationships.rs");
            files.insert("tests/shared/relationships.rs".into(), relationships);
        }
        if let Some(example) = first_example {
            writeln!(readme, "\n## Example\n\n{example}").unwrap();
        }
        let mut lib = String::from("#![doc = include_str!(\"../README.md\")]\n");
        let configurations = components.render(&mut used, &mut files);
        if !used.is_empty() || !configurations.is_empty() {
            lib.push_str("/// Shared codec and numeric types.\npub mod runtime;\n");
            super::message_rust_module::write_runtime(&used, &mut files, &mut lib);
            files
                .get_mut("src/runtime/mod.rs")
                .expect("runtime registry")
                .push_str(&configurations);
        }
        for (namespace, registry) in registries {
            let documentation = if namespace == "transport" {
                "Stream framing operations backed by the validated transport contract."
            } else {
                "Application messages and their directional codecs."
            };
            writeln!(lib, "/// {documentation}\npub mod {namespace};").unwrap();
            files.insert(format!("src/{namespace}/mod.rs"), registry);
        }
        files.insert("Cargo.toml".into(), format!("[workspace]\n\n[package]\nname = {package:?}\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n"));
        let manifest = json!({
            "schema_version": 2,
            "runtime_api_version": 1,
            "master_snapshot": snapshot,
            "generation_policy": origin.policy,
            "shared_tests": shared_tests,
            "qualification": ["cargo fmt --all -- --check", "cargo check --all-targets", "cargo clippy --all-targets -- -D warnings", "cargo test --all-targets", "cargo test --release --all-targets", "cargo test --doc", "external path dependency integration tests"],
            "document": document,
            "source_fingerprint": source,
            "package": package,
            "scopes": scopes,
        });
        files.insert("generation.json".into(), format!("{manifest:#}\n"));
        files.insert("README.md".into(), readme);
        files.insert("src/lib.rs".into(), lib);
        files.insert("tests/contracts.rs".into(), tests);
        files
    }
}

// A caller may build in target/. Any other added file could alter Cargo discovery.
fn verify_existing(staged: &Path, published: &Path) -> std::io::Result<()> {
    fn compare(staged: &Path, published: &Path, root: bool) -> std::io::Result<()> {
        if !fs::symlink_metadata(published)?.is_dir() {
            return Err(std::io::Error::other("expected an ordinary directory"));
        }
        for item in fs::read_dir(published)? {
            let item = item?;
            if root && item.file_name() == "target" && item.file_type()?.is_dir() {
                continue;
            }
            if !staged.join(item.file_name()).exists() {
                return Err(std::io::Error::other(format!(
                    "unexpected file {:?}",
                    item.path()
                )));
            }
        }
        for item in fs::read_dir(staged)? {
            let item = item?;
            let other = published.join(item.file_name());
            if item.file_type()?.is_dir() {
                compare(&item.path(), &other, false)?;
            } else if !fs::symlink_metadata(&other)?.is_file()
                || fs::read(item.path())? != fs::read(&other)?
            {
                return Err(std::io::Error::other(format!("different file {other:?}")));
            }
        }
        Ok(())
    }
    compare(staged, published, true).map_err(|error| {
        std::io::Error::other(format!(
            "Crate destination differs from verified output: {error}"
        ))
    })
}

fn cargo(path: &Path, command: &str, args: &[&str]) -> Result<std::process::Output, Failure> {
    let output = Command::new("cargo")
        .arg(command)
        .args(args)
        .current_dir(path)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .map_err(|error| Failure {
            status: CodecVerification::CompilerUnavailable,
            detail: format!("cargo {command}: {error}"),
        })?;
    if output.status.success() {
        Ok(output)
    } else {
        let flags = args
            .iter()
            .take_while(|&&arg| arg != "--target-dir")
            .copied()
            .collect::<Vec<_>>()
            .join(" ");
        let stderr = String::from_utf8_lossy(&output.stderr);
        let diagnostic = stderr
            .lines()
            .find(|line| line.starts_with("error"))
            .unwrap_or("see Cargo output");
        let report = format!(
            "cargo {command} {flags} exited with {}: {diagnostic}",
            output.status
        );
        eprintln!(
            "## [CHUNKED] {report}\n{}{stderr}",
            String::from_utf8_lossy(&output.stdout)
        );
        let status = cargo_failure(command, &stderr);
        Err(Failure {
            status,
            detail: report,
        })
    }
}

fn cargo_failure(command: &str, stderr: &str) -> CodecVerification {
    if stderr.contains("no such command")
        || stderr.contains("is not installed")
        || stderr.contains("is not available for")
        || stderr.contains("could not execute process") && command != "test"
    {
        CodecVerification::CompilerUnavailable
    } else if stderr.contains("could not execute process") {
        CodecVerification::ExecutionUnavailable
    } else if command == "test" && !stderr.contains("could not compile") {
        CodecVerification::BehaviorFailed
    } else {
        CodecVerification::CompilationFailed
    }
}

#[cfg(test)]
#[path = "../../../../tests/workflows/message_rust_crate_test.rs"]
mod tests;
