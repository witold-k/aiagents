// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Dependency closure for the standalone and Cargo renderings of a lowered module.

use super::{message_packet_rust as packet, message_wire_rust as text};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum RuntimePart {
    EscapedFraming,
    EnvelopeError,
    FrameDecoder,
    ParseError,
    Integer,
    UnsignedInteger,
    Decimal,
    TextFraming,
    TextValue,
    IndexValue,
    Dispatch,
    EncodeError,
    DecodeError,
    Insert,
    Read,
    ReflectedChecksum,
}

impl RuntimePart {
    fn module(self) -> &'static str {
        match self {
            Self::ParseError | Self::EncodeError | Self::DecodeError => "error",
            Self::Integer | Self::UnsignedInteger | Self::Decimal => "number",
            Self::TextFraming | Self::TextValue | Self::IndexValue | Self::Dispatch => "text",
            Self::Insert | Self::Read | Self::ReflectedChecksum => "packet",
            Self::EscapedFraming | Self::EnvelopeError | Self::FrameDecoder => "transport",
        }
    }

    fn dependencies(self) -> &'static [Self] {
        match self {
            Self::Integer | Self::TextFraming | Self::TextValue => &[Self::ParseError],
            Self::UnsignedInteger | Self::Decimal | Self::Dispatch => {
                &[Self::Integer, Self::ParseError]
            }
            Self::EscapedFraming => &[Self::EnvelopeError],
            Self::FrameDecoder => &[Self::EscapedFraming],
            _ => &[],
        }
    }

    fn include(self, parts: &mut BTreeSet<Self>) {
        if parts.insert(self) {
            for dep in self.dependencies() {
                dep.include(parts);
            }
        }
    }

    pub fn source(self) -> &'static str {
        match self {
            Self::EscapedFraming => packet::ESCAPED_FRAMING,
            Self::EnvelopeError => packet::ENVELOPE_ERROR,
            Self::FrameDecoder => packet::STREAM_FRAME_DECODER,
            Self::ParseError => text::PARSE_ERROR,
            Self::Integer => text::INTEGER_CODE,
            Self::UnsignedInteger => text::UNSIGNED_INTEGER_CODE,
            Self::Decimal => text::DECIMAL_CODE,
            Self::TextFraming => text::TEXT_FRAMING,
            Self::TextValue => text::structured::TEXT_VALUE,
            Self::IndexValue => text::structured::INDEX_VALUE,
            Self::Dispatch => text::structured::DISPATCH,
            Self::EncodeError => packet::ENCODE_ERROR,
            Self::DecodeError => packet::REQUEST_DECODE_TYPES,
            Self::Insert => packet::INSERT,
            Self::Read => packet::REQUEST_DECODE_FIELDS,
            Self::ReflectedChecksum => packet::REFLECTED_CHECKSUM,
        }
    }

    pub fn exports(self) -> Option<&'static str> {
        match self {
            Self::EnvelopeError => Some("EnvelopeError"),
            Self::FrameDecoder => Some("FrameError"),
            Self::ParseError => Some("ParseError"),
            Self::Integer => Some("Integer"),
            Self::UnsignedInteger => Some("UnsignedInteger"),
            Self::Decimal => Some("Decimal"),
            Self::EncodeError => Some("EncodeError"),
            Self::DecodeError => Some("DecodeError"),
            _ => None,
        }
    }

    fn import(self) -> &'static str {
        match self {
            Self::EscapedFraming => "EscapedFraming",
            Self::TextFraming => "text_tokens, TextFraming",
            Self::TextValue => "text_value, validate_text",
            Self::IndexValue => "index_digits",
            Self::Dispatch => "Dispatch",
            Self::Insert => "insert",
            Self::Read => "read",
            Self::ReflectedChecksum => "reflected_checksum",
            _ => self.exports().expect("public runtime type"),
        }
    }
}

/// Render each shared primitive once, with imports across the runtime submodules.
pub(super) fn write_runtime(
    parts: &BTreeSet<RuntimePart>,
    files: &mut BTreeMap<String, String>,
    lib: &mut String,
) {
    let mut groups = BTreeMap::<_, Vec<RuntimePart>>::new();
    for &part in parts {
        groups.entry(part.module()).or_default().push(part);
    }
    let mut registry = String::new();
    for (group, members) in groups {
        writeln!(registry, "mod {group};").unwrap();
        let mut rust = String::new();
        let mut imports = BTreeSet::new();
        for part in members {
            for &dep in part.dependencies() {
                if dep.module() != group {
                    imports.insert(dep);
                }
            }
            rust.push_str(part.source());
            let visibility = if let Some(name) = part.exports() {
                writeln!(lib, "pub use runtime::{name};").unwrap();
                "pub"
            } else {
                "pub(crate)"
            };
            writeln!(registry, "{visibility} use {group}::{{{}}};", part.import()).unwrap();
        }
        for dep in imports {
            writeln!(rust, "\nuse super::{{{}}};", dep.import()).unwrap();
        }
        files.insert(format!("src/runtime/{group}.rs"), rust);
    }
    files.insert("src/runtime/mod.rs".into(), registry);
}

/// A reusable directional API. Equality includes its semantic owner, implementation,
/// and dependency closure. Equal encodings on unrelated messages never establish identity.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct DirectionalApi {
    pub entity: String,
    pub message_type: &'static str,
    pub body: String,
    pub exports: Vec<String>,
    pub runtime: BTreeSet<RuntimePart>,
}

/// A configuration lowered from one validated record, with its directional dependencies.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Component {
    pub module: &'static str,
    pub record: String,
    pub common: Fragment,
    pub decode: Fragment,
}

#[derive(Clone, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Fragment {
    pub source: String,
    pub dependencies: Vec<RuntimePart>,
}

impl Component {
    fn render(&self, receive: bool, used: &mut BTreeSet<RuntimePart>) -> String {
        let mut rust = String::new();
        let mut imports = BTreeSet::new();
        for fragment in std::iter::once(&self.common).chain(receive.then_some(&self.decode)) {
            imports.extend(fragment.dependencies.iter().copied());
            rust.push_str(&fragment.source);
        }
        for part in imports {
            part.include(used);
            writeln!(rust, "\nuse super::{{{}}};", part.import()).unwrap();
        }
        rust
    }
}

#[derive(Clone)]
pub(super) struct ComponentUse {
    pub definition: Component,
    /// Optional local module alias. A configuration with no alias imports its constants.
    pub alias: Option<&'static str>,
    pub receive: bool,
    /// This module still needs the component if a sibling owns its directional type.
    pub used_outside_type: bool,
}

#[derive(Default)]
pub(super) struct Components<'a>(BTreeMap<&'a Component, (String, bool)>);

impl<'a> Components<'a> {
    fn register(&mut self, usage: &'a ComponentUse) -> &str {
        let stem = usage.definition.module;
        let next = self
            .0
            .keys()
            .filter(|component| component.module == stem)
            .count()
            + 1;
        let (name, receive) = self.0.entry(&usage.definition).or_insert_with(|| {
            (
                if next == 1 {
                    stem.into()
                } else {
                    format!("{stem}_{next}")
                },
                false,
            )
        });
        *receive |= usage.receive;
        name
    }

    pub fn render(
        self,
        used: &mut BTreeSet<RuntimePart>,
        files: &mut BTreeMap<String, String>,
    ) -> String {
        let mut modules = String::new();
        for (definition, (name, receive)) in self.0 {
            files.insert(
                format!("src/runtime/{name}.rs"),
                definition.render(receive, used),
            );
            writeln!(modules, "pub(crate) mod {name};").unwrap();
        }
        modules
    }
}

#[derive(Clone, Default)]
pub(super) struct RustModule {
    pub parameter_types: BTreeMap<String, serde_json::Value>,
    pub directional_api: Option<DirectionalApi>,
    pub components: Vec<ComponentUse>,
    pub body: String,
    pub runtime: BTreeSet<RuntimePart>,
}

impl RustModule {
    pub fn standalone(&self) -> String {
        let mut rust = self.body.clone();
        let mut runtime = self.runtime.clone();
        if let Some(api) = &self.directional_api {
            rust.push_str(&api.body);
            runtime.extend(&api.runtime);
        }
        for usage in &self.components {
            let code = usage.definition.render(usage.receive, &mut runtime);
            let name = usage.alias.unwrap_or(usage.definition.module);
            writeln!(rust, "\nmod {name} {{\n{code}\n}}").unwrap();
            if usage.alias.is_none() {
                writeln!(rust, "use self::{name}::*;").unwrap();
            }
        }
        let mut closure = BTreeSet::new();
        for part in runtime {
            part.include(&mut closure);
        }
        for part in closure {
            rust.push('\n');
            rust.push_str(part.source());
        }
        rust
    }

    pub fn library<'a>(
        &'a self,
        owner: Option<&str>,
        used: &mut BTreeSet<RuntimePart>,
        components: &mut Components<'a>,
    ) -> String {
        let mut rust = self.body.clone();
        let mut runtime = self.runtime.clone();
        if let Some(api) = &self.directional_api {
            if let Some(owner) = owner {
                writeln!(
                    rust,
                    "\npub use super::{owner}::{{{}}};",
                    api.exports.join(", ")
                )
                .unwrap();
            } else {
                rust.push_str(&api.body);
                runtime.extend(&api.runtime);
            }
        }
        for usage in &self.components {
            if owner.is_none() || usage.used_outside_type {
                let name = components.register(usage);
                if let Some(alias) = usage.alias {
                    writeln!(rust, "\nuse crate::runtime::{name} as {alias};").unwrap();
                } else {
                    writeln!(rust, "\nuse crate::runtime::{name}::*;").unwrap();
                }
            }
        }
        for part in runtime {
            part.include(used);
            let visibility = if part.exports().is_some() { "pub " } else { "" };
            writeln!(
                rust,
                "\n{visibility}use crate::runtime::{{{}}};",
                part.import()
            )
            .unwrap();
        }
        rust
    }
}
