// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Compatibility entry points for an explicitly selected, source-validated scope.

use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

/// Both published forms of one explicitly selected and qualified scope.
pub struct ScopedRust {
    /// Self-contained module for callers of the legacy source API.
    pub source: String,
    /// Directory usable as an ordinary Cargo path dependency.
    pub crate_path: PathBuf,
}

/// Preserve the original explicit scope's preparation and assurance policy.
/// Publish its JSON master first, then execute the same Cargo closure and
/// independently grounded cases used in a document-wide collection.
pub fn generate_scoped_message_crate(
    json: &str,
    source: &str,
    entity: &str,
    scope: &str,
    allow_model_supported: bool,
    policy: Option<&RequestStatusPolicy>,
    destination: &Path,
) -> Result<ScopedRust, String> {
    if policy.is_some() && !matches!(scope, "application_request" | "application_request_codec") {
        return Err(format!("Request status policy is inapplicable to {scope}"));
    }
    let mut ir: SemanticIr = serde_json::from_str(json).map_err(|error| error.to_string())?;
    ir.validate_graph(source, None)?;
    ir.materialize_batch_facts(source)?;
    fs::create_dir_all(destination).map_err(|error| error.to_string())?;
    message_batch::validate_manifest_destination(&destination.join("manifest.json"))?;
    let manifest = ir.publish_message_json(
        source,
        &destination.join("master"),
        allow_model_supported,
        policy,
    )?;
    let master = message_json::load_collection(&manifest)?;
    // Preserve the detailed readiness diagnostic of the original scoped entry point.
    message_projection::task(
        &master.ir,
        scope,
        &[entity.into()],
        false,
        master.policy.allow_model_supported,
        master.policy.request_status.as_ref(),
    )?;
    let result =
        message_batch::publish_selection(&master, destination, None, Some(entity), Some(scope))?;
    let selection = if let Some(transport) = result["shared_transport_scopes"].get(scope) {
        transport
    } else {
        &result["messages"][entity]["scopes"][scope]
    };
    let artifact = &selection["artifact"];
    let file = artifact["file"].as_str().ok_or_else(|| {
        format!(
            "Scope {entity} {scope} is unavailable: {} (verification {})",
            selection["blockers"], selection["independent_verification"]
        )
    })?;
    let package = artifact["verified_crate"]
        .as_str()
        .ok_or("Missing verified Cargo crate")?;
    Ok(ScopedRust {
        source: fs::read_to_string(destination.join(file)).map_err(|error| error.to_string())?,
        crate_path: destination.join(package),
    })
}

/// The string-returning API retains its signature and qualifies in a private directory.
pub(super) fn standalone(
    json: &str,
    source: &str,
    entity: &str,
    scope: &str,
    allow: bool,
    policy: Option<&RequestStatusPolicy>,
) -> Result<String, String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let scratch = std::env::temp_dir().join(format!(
        "aiagents-selected-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&scratch).map_err(|error| error.to_string())?;
    let result =
        generate_scoped_message_crate(json, source, entity, scope, allow, policy, &scratch);
    let _ = fs::remove_dir_all(scratch);
    result.map(|output| output.source)
}
