// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Readiness and deterministic generation for a validated document snapshot.

use super::*;
use crate::workflows::message_semantics::{Fact, Finding, PayloadDirection, Relation};
use message_wire_rust::{CodecVerification, FrameExample, codec_cases, frame_examples};
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};

const SCOPES: &[(&str, &str, bool)] = &[
    ("payload", "outgoing", false),
    ("wire", "outgoing", true),
    ("text_frame_codec", "outgoing", true),
    ("text_frame_encoder", "outgoing", true),
    ("text_empty_frame_encoder", "outgoing", true),
    ("response_payload", "response", false),
    ("application_request", "request", true),
    ("application_request_codec", "request", true),
    ("application_success_response", "response", true),
    ("application_success_response_codec", "response", true),
    ("application_request_parse", "request", false),
    ("application_response", "response", false),
    ("transport_envelope", "transport", false),
    ("behavior", "outgoing", false),
    ("transaction", "transaction", false),
];

const TRANSPORT_SCOPES: &[&str] = &["escaped_stream_envelope", "escaped_stream_frame_codec"];
const MANIFEST_KIND: &str = "aiagents_document_message_batch";

#[cfg(test)]
#[path = "../../../../tests/workflows/message_batch_test.rs"]
mod tests;

#[derive(Serialize)]
struct Blocker {
    requirement: String,
    status: String,
    detail: Option<String>,
}

impl Blocker {
    fn is_implementation_policy(&self) -> bool {
        self.requirement == "request_status_policy"
    }
}

#[derive(Serialize)]
struct Artifact {
    module: String,
    file: String,
    fingerprint: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    verified_crate: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    qualified_scope: Option<message_rust_crate::QualifiedScope>,
    contract_fingerprint: String,
}

struct PendingArtifact {
    entity: String,
    prepared: String,
    rust: String,
    module: String,
}

fn module_name(entity: &str, scope: &str) -> String {
    if TRANSPORT_SCOPES.contains(&scope) {
        format!("document_{scope}")
    } else {
        format!("{}_{scope}", entity.replace(':', "_"))
    }
}

#[derive(Serialize)]
struct ScopeReport {
    #[serde(skip)]
    pending: Option<PendingArtifact>,
    scope: &'static str,
    direction: &'static str,
    status: ScopeStatus,
    ready: bool,
    contract_ready: bool,
    source_requirements_ready: bool,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    applicability_evidence: BTreeSet<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    source_example_spans: Vec<Range<usize>>,
    quality_level: Option<u8>,
    requirements: Value,
    implementation_policy: Value,
    generator_capability: Value,
    primary_blocker: Option<String>,
    blockers: Vec<Blocker>,
    artifact: Option<Artifact>,
    #[serde(skip_serializing_if = "Option::is_none")]
    diagnostic_artifact: Option<Artifact>,
    #[serde(skip_serializing_if = "Option::is_none")]
    independent_verification: Option<CodecVerification>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
enum ScopeStatus {
    Ready,
    Blocked,
    ApplicabilityUnknown,
    NotApplicable,
}

fn applicability_requirements(scope: &str) -> &'static [&'static str] {
    match scope {
        "wire" | "text_frame_codec" | "text_frame_encoder" | "text_empty_frame_encoder" => {
            &["wire_applicability"]
        }
        "application_request" | "application_request_codec" | "application_request_parse" => {
            &["payload_encoding", "request_payload_structure"]
        }
        "application_success_response"
        | "application_success_response_codec"
        | "application_response" => &["payload_encoding", "response_payload_structure"],
        "transaction" => &["request_response_applicability"],
        "transport_envelope" => &["transport_applicability"],
        "escaped_stream_envelope" | "escaped_stream_frame_codec" => &["escape_substitutions"],
        _ => &[],
    }
}

fn scope_status(scope: &str, requirements: &Value, ready: bool) -> ScopeStatus {
    let applicable = applicability_requirements(scope);
    if requirements["scope_applicability"] == "not_applicable"
        || (!applicable.is_empty()
            && applicable
                .iter()
                .all(|key| requirements[key] == "not_applicable"))
    {
        ScopeStatus::NotApplicable
    } else if matches!(
        requirements["scope_applicability"].as_str(),
        Some("conflicting" | "assurance_required")
    ) {
        ScopeStatus::Blocked
    } else if ready {
        ScopeStatus::Ready
    } else if applicable.is_empty()
        || applicable.iter().any(|key| {
            matches!(
                requirements[key].as_str(),
                Some("resolved" | "assurance_required" | "conflicting")
            )
        })
    {
        ScopeStatus::Blocked
    } else {
        ScopeStatus::ApplicabilityUnknown
    }
}

#[derive(Default)]
struct SourceBlockers<'a> {
    packet_examples: &'a [super::message_packet_verification::SourcePacket],
    public_name: Option<&'a str>,
    name: Option<&'a str>,
    selector: Option<&'a Value>,
    selector_peers: &'a [&'a str],
    authority: Option<message_catalogue::DeclarationRole>,
    payload_gaps: Option<&'a message_catalogue::PayloadGaps<'a>>,
    unit_conflict: Option<&'a message_payload_quality::UnitConflict<'a>>,
    cardinality_conflict: Option<&'a Record>,
    examples: &'a [FrameExample<'a>],
    format_exclusions: Option<&'a FormatExclusions<'a>>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum ApplicationWireFormat {
    Text,
    Binary,
}

pub(super) type FormatExclusions<'a> =
    BTreeMap<(Option<&'a str>, ApplicationWireFormat), BTreeSet<&'a str>>;

fn explicit_format_exclusion(clause: &str) -> Option<ApplicationWireFormat> {
    use ApplicationWireFormat::{Binary, Text};
    let clause = clause.trim();
    let clause = clause
        .strip_suffix('.')
        .unwrap_or(clause)
        .to_ascii_lowercase();
    let words: Vec<_> = clause.split_whitespace().collect();
    let (format, noun, verb, exclusive) = match words.as_slice() {
        ["no", format, "application", noun, "are" | "is", verb]
        | [format, "application", noun, "are" | "is", "not", verb] => {
            (*format, *noun, *verb, false)
        }
        ["only", format, "application", noun, "are" | "is", verb] => (*format, *noun, *verb, true),
        _ => return None,
    };
    if !matches!(noun, "frames" | "packets" | "messages" | "framing")
        || !matches!(verb, "supported" | "permitted" | "used")
    {
        return None;
    }
    match (format, exclusive) {
        ("text", false) | ("binary", true) => Some(Text),
        ("binary", false) | ("text", true) => Some(Binary),
        _ => None,
    }
}

pub(super) fn format_exclusions(graph: &SemanticGraph) -> FormatExclusions<'_> {
    let mut scoped_assertions = BTreeMap::new();
    let mut nodes = BTreeMap::new();
    for node in &graph.nodes {
        nodes.insert(node.id.as_str(), &node.data);
        if let NodeData::Assertion {
            statement,
            status: Verification::Supported,
            assessed_verdict: Some(SemanticVerdict::FullySupported),
            qualification_completeness: QualificationCompleteness::VerifiedAbsence,
            content_role: Some(ContentRole::CurrentRule | ContentRole::Definition),
            reviewed_scope: Some(scope),
            ..
        } = &node.data
            && let Some(format) = explicit_format_exclusion(statement)
        {
            scoped_assertions.insert(node.id.as_str(), (*scope, format));
        }
    }
    let mut evidence = BTreeMap::<_, BTreeSet<_>>::new();
    let mut owners = BTreeMap::<_, BTreeSet<_>>::new();
    for edge in &graph.edges {
        let Some(&(scope, format)) = scoped_assertions.get(edge.from.as_str()) else {
            continue;
        };
        let target = edge.to.as_str();
        match edge.relation {
            EdgeKind::Applicability { verified: true }
                if (scope == SharedApplicability::Entity
                    && matches!(nodes.get(target), Some(NodeData::Entity)))
                    || scope == SharedApplicability::Document && target == DOCUMENT =>
            {
                owners
                    .entry(edge.from.as_str())
                    .or_default()
                    .insert((target != DOCUMENT).then_some(target));
            }
            EdgeKind::Evidence {
                role: EvidenceRole::Operative | EvidenceRole::Definition,
                ..
            } if matches!(
                nodes.get(target),
                Some(NodeData::Evidence { quote, .. })
                    if explicit_format_exclusion(quote) == Some(format)
            ) =>
            {
                evidence
                    .entry(edge.from.as_str())
                    .or_default()
                    .insert(target);
            }
            _ => {}
        }
    }
    let mut exclusions = FormatExclusions::new();
    for (assertion, witnesses) in evidence {
        let (_, format) = scoped_assertions[assertion];
        for &owner in owners.get(assertion).into_iter().flatten() {
            exclusions
                .entry((owner, format))
                .or_default()
                .extend(&witnesses);
        }
    }
    exclusions
}

fn application_wire_format(scope: &str) -> Option<ApplicationWireFormat> {
    use ApplicationWireFormat::{Binary, Text};
    match scope {
        "wire" | "text_frame_codec" | "text_frame_encoder" | "text_empty_frame_encoder" => {
            Some(Text)
        }
        "application_request"
        | "application_request_codec"
        | "application_request_parse"
        | "application_success_response"
        | "application_success_response_codec"
        | "application_response" => Some(Binary),
        _ => None,
    }
}

/// Generate every ready scope in an exported document using the selected assurance and request policy.
pub fn generate_message_batch(
    json: &str,
    source: &str,
    destination: &Path,
    allow_model_supported: bool,
    request_status_policy: Option<&RequestStatusPolicy>,
) -> Result<(), String> {
    let mut ir: SemanticIr = serde_json::from_str(json).map_err(|error| error.to_string())?;
    ir.validate_graph(source, None)?;
    ir.materialize_batch_facts(source)?;
    fs::create_dir_all(destination).map_err(|error| error.to_string())?;
    validate_manifest_destination(&destination.join("manifest.json"))?;
    let master = ir.publish_message_json(
        source,
        &destination.join("master"),
        allow_model_supported,
        request_status_policy,
    )?;
    message_json::generate_from_json(&master, destination, None)
}

pub(super) fn publish_validated_batch(
    master: &message_json::ValidatedMaster,
    destination: &Path,
    completion: Option<Value>,
    selected: Option<&str>,
) -> Result<(), String> {
    publish_selection(master, destination, completion, selected, None).map(|_| ())
}

pub(super) fn publish_selection(
    master: &message_json::ValidatedMaster,
    destination: &Path,
    completion: Option<Value>,
    selected: Option<&str>,
    requested_scope: Option<&str>,
) -> Result<Value, String> {
    fs::create_dir_all(destination).map_err(|error| error.to_string())?;
    let manifest_path = destination.join("manifest.json");
    validate_manifest_destination(&manifest_path)?;
    let mut batch = Batch {
        ir: &master.ir,
        master_snapshot: &master.snapshot,
        requested_scope,
        destination,
        allow: master.policy.allow_model_supported,
        status_policy: master.policy.request_status.as_ref(),
        modules: String::new(),
        krate: message_rust_crate::Crate::default(),
        total_artifacts: 0,
        verification_counts: BTreeMap::new(),
        ready_message_scopes: 0,
        blockers: BTreeMap::new(),
        scope_statuses: BTreeMap::new(),
        shared_contract_consumers: BTreeMap::new(),
    };
    let mut report = batch.report(&master.source, completion, selected)?;
    if let Some(requested) = requested_scope {
        report["explicit_selection"] = json!({"entity": selected, "scope": requested});
    }
    let coverage = render_report(&report);
    let coverage_path = format!("coverage_{}.md", extraction_fingerprint(&coverage, &[]));
    write_if_changed(&destination.join(&coverage_path), &coverage, false)?;
    report["coverage_report"] = json!(coverage_path);
    let mut manifest = serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?;
    manifest.push('\n');
    write_if_changed(&manifest_path, &manifest, true)?;
    eprintln!(
        "## [CHUNKED] MESSAGE BATCH: {} artifacts, manifest {}",
        batch.total_artifacts,
        destination.join("manifest.json").display()
    );
    Ok(report)
}

pub(super) fn lower_scope(
    ir: &SemanticIr,
    allow: bool,
    scope: &str,
    entity: &str,
    policy: Option<&RequestStatusPolicy>,
) -> Result<RustModule, String> {
    match scope {
        "wire" => message_wire_rust::generate(ir, entity),
        "text_empty_frame_encoder" => message_wire_rust::generate_text_outbound_empty(ir, entity),
        "text_frame_encoder" => message_wire_rust::generate_text(ir, entity, allow, false),
        "text_frame_codec" => message_wire_rust::generate_text(ir, entity, allow, true),
        "application_request"
        | "application_request_codec"
        | "application_success_response"
        | "application_success_response_codec" => {
            lower_application_packet(ir, entity, scope, allow, policy)
        }
        "escaped_stream_envelope" | "escaped_stream_frame_codec" => {
            message_packet_rust::generate_envelope(ir, allow, scope == "escaped_stream_frame_codec")
        }
        _ => Err(format!("Unsupported generation scope {scope}")),
    }
}

pub(super) fn contract_cases(
    ir: &SemanticIr,
    entity: &str,
    scope: &str,
    policy: Option<&RequestStatusPolicy>,
    text: &[FrameExample<'_>],
    packets: &[super::message_packet_verification::SourcePacket],
) -> (
    Option<message_rust_crate::ContractTests>,
    Vec<Range<usize>>,
    bool,
) {
    let (mut cases, mut spans, supported) = match scope {
        "application_request"
        | "application_request_codec"
        | "application_success_response"
        | "application_success_response_codec" => (
            super::message_packet_verification::assertions(ir, entity, scope, policy, packets),
            Vec::new(),
            true,
        ),
        _ => codec_cases(ir, entity, scope, text),
    };
    if let Some(suite) = &mut cases {
        if TRANSPORT_SCOPES.contains(&scope) {
            super::message_packet_verification::source_transport_tests(
                ir,
                packets,
                scope == "escaped_stream_frame_codec",
                suite,
            );
        }
        spans.extend(suite.source_spans.iter().cloned());
    }
    (cases, spans, supported)
}

struct Batch<'a> {
    requested_scope: Option<&'a str>,
    master_snapshot: &'a str,
    ir: &'a SemanticIr,
    destination: &'a Path,
    allow: bool,
    status_policy: Option<&'a RequestStatusPolicy>,
    modules: String,
    krate: message_rust_crate::Crate,
    total_artifacts: usize,
    verification_counts: BTreeMap<CodecVerification, usize>,
    ready_message_scopes: usize,
    blockers: BTreeMap<String, usize>,
    scope_statuses: BTreeMap<ScopeStatus, usize>,
    shared_contract_consumers: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
struct TextDirection<'a> {
    sender: &'a str,
    receiver: &'a str,
}

impl<'a> TextDirection<'a> {
    fn identified(ir: &'a SemanticIr, entity: &str) -> Option<Self> {
        let mut directions = message_wire_rust::text_wire_bindings(ir, entity).filter_map(|fact| {
            let (sender, receiver) = match fact {
                Fact::TextWireMessage {
                    sender, receiver, ..
                } => (sender, receiver),
                Fact::TextWireUse {
                    direction: Some(direction),
                    ..
                } => (&direction.sender, &direction.receiver),
                _ => return None,
            };
            (sender != receiver).then_some(Self { sender, receiver })
        });
        let result = directions.next()?;
        directions.all(|flow| flow == result).then_some(result)
    }

    fn reversed(self) -> Self {
        Self {
            sender: self.receiver,
            receiver: self.sender,
        }
    }
}

/// Split a collision only when every occurrence in the same framing family
/// identifies a direction on the same pair of endpoints. An unknown direction
/// can still refer to either side and keeps the family unresolved.
fn directional_selector_family<'a>(
    ir: &'a SemanticIr,
    entity: &str,
    members: impl Iterator<Item = &'a str>,
) -> Option<TextDirection<'a>> {
    let own = TextDirection::identified(ir, entity)?;
    let opposite = own.reversed();
    members
        .map(|member| TextDirection::identified(ir, member))
        .all(|direction| matches!(direction, Some(direction) if direction == own || direction == opposite))
        .then_some(own)
}

/// Explain a document-wide lack of wire output using the already assessed scopes.
/// A complete payload or a document framing rule alone cannot establish membership.
fn withheld_text_scopes(
    ir: &SemanticIr,
    messages: &BTreeMap<&String, Value>,
    completion: Option<&Value>,
) -> Option<Value> {
    let frame = ir.message_semantics.get(message_framing::RECORD)?;
    if !matches!(frame.finding.supported_fact(), Some(Fact::Framing { .. })) {
        return None;
    }
    let mut owners = Vec::new();
    for (&id, row) in messages {
        let scopes = &row["scopes"];
        if row["operative"]["outgoing"] != true
            || scopes["payload"]["ready"] != true
            || scopes["text_frame_codec"]["status"] == "not_applicable"
        {
            continue;
        }
        // A scope which already has a binding, or a conflicting applicability
        // assessment, has a different obstacle.
        if scopes["text_frame_codec"]["status"] != "applicability_unknown"
            || scopes["text_frame_encoder"]["status"] != "applicability_unknown"
        {
            return None;
        }
        owners.push(id);
    }
    if owners.len() < 2 {
        return None;
    }
    let syntax = ir.message_semantics.get(message_wire::SYNTAX_RECORD);
    let admitted_syntax = syntax.is_some_and(|record| {
        matches!(
            record.finding.supported_fact(),
            Some(Fact::TextWireSyntax { .. })
        )
    });
    let shared_attempt =
        completion.and_then(|report| report["attempts"].get(message_wire::SYNTAX_TARGET));
    Some(json!({
        "reason": if admitted_syntax { "missing_message_text_bindings" } else { "missing_shared_text_wire_syntax" },
        "affected_outgoing_payload_owners": owners,
        "framing_record": message_framing::RECORD,
        "framing_evidence": frame.evidence,
        "syntax_record": message_wire::SYNTAX_RECORD,
        "syntax_finding": syntax.map(|record| &record.finding),
        "shared_review_target": message_wire::SYNTAX_TARGET,
        "shared_review_outcome": shared_attempt.and_then(|attempt| attempt.get("outcome")),
        "next_review_targets": if admitted_syntax {
            owners.iter().map(|id| format!("{}{id}", message_wire::CODEC_PREFIX)).collect::<Vec<_>>()
        } else {
            vec![message_wire::SYNTAX_TARGET.to_owned()]
        },
    }))
}

impl Batch<'_> {
    fn report(
        &mut self,
        source: &str,
        completion: Option<Value>,
        selected: Option<&str>,
    ) -> Result<Value, String> {
        let ir = self.ir;
        let nodes: BTreeMap<_, _> = ir.graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let catalogue = message_catalogue::Catalogue::from_graph(&ir.graph);
        let format_exclusions = format_exclusions(&ir.graph);
        let source_examples = frame_examples(&ir.graph, source);
        let packet_examples = super::message_packet_verification::source_packets(ir, source);
        let mut messages = BTreeMap::new();
        let mut message_scopes = BTreeMap::new();
        let mut discriminators: BTreeMap<_, Vec<_>> = BTreeMap::new();
        let mut namespaces = BTreeMap::new();
        let mut families =
            BTreeMap::<(String, Option<TextDirection<'_>>, String), Vec<&str>>::new();
        let mut names: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
        for (entity, entry) in ir.message_index.iter().flatten() {
            if catalogue.authority_gap(entry).is_none()
                && let Some(selector) = selector(ir, entity, entry)
            {
                let key = serde_json::to_string(&selector).map_err(|e| e.to_string())?;
                discriminators.entry(key).or_default().push(entity.as_str());
                if let Some(namespace) = selector_namespace(ir, entity, &selector) {
                    namespaces.insert(entity.as_str(), namespace);
                }
            }
            for name in declaration_names(entry, &nodes) {
                names.entry(name).or_default().insert(entity.as_str());
            }
        }

        let labels: BTreeMap<_, _> = ir
            .message_index
            .iter()
            .flatten()
            .filter_map(|(entity, entry)| {
                Some((entity.as_str(), *declaration_names(entry, &nodes).first()?))
            })
            .collect();
        let reserved = labels
            .iter()
            .flat_map(|(&entity, &label)| {
                SCOPES.iter().map(move |&(scope, _, _)| {
                    message_rust_crate::scope_module(Some(label), &module_name(entity, scope))
                })
            })
            .collect();
        let public_names = message_rust_crate::public_names(&labels, reserved);

        let mut occurrences = 0;
        let mut locally_resolved = 0;
        let mut operative = 0;
        let mut canonical_wire_identities = 0;
        let mut complete_payloads = 0;
        let mut generated_identities = 0;
        let mut independently_verified_identities = 0;
        let mut source_ready_scopes = 0;
        let mut prepared_scopes = 0;
        let mut generation_ready_scopes = 0;
        let mut typed_selectors = 0;
        let mut identity_ambiguities = 0;
        let mut repeated_spellings = 0;
        let mut illustrative_occurrences = 0;
        let mut unresolved_named_slots = 0;
        let mut unresolved_indexed_families = 0;
        let mut unresolved_fixed_values = 0;
        let mut unresolved_positional_defaults = 0;
        let mut unresolved_named_defaults = 0;
        let mut unresolved_optional_positions = 0;
        let mut source_cardinality_conflicts = 0;
        let mut unresolved_open_key_extensions = 0;
        let mut unresolved_numeric_positions = 0;
        let mut unresolved_named_enumerations = 0;
        let mut unresolved_named_presence = 0;
        let mut unresolved_source_units = 0;
        let mut authority_blocked = 0;
        let mut resolved_variants = 0;
        let mut unresolved_variants = 0;
        let mut generated_by_scope = BTreeMap::new();
        let mut successful_wire_pairs = 0;
        for (entity, entry) in ir.message_index.iter().flatten() {
            if selected.is_some_and(|identity| identity != entity) {
                continue;
            }
            let declared_names = declaration_names(entry, &nodes);
            let peers: BTreeSet<_> = declared_names
                .iter()
                .flat_map(|name| names[name].iter().copied())
                .filter(|&id| id != entity)
                .collect();
            let wire_selector = selector(ir, entity, entry);
            let namespace = namespaces.get(entity.as_str());
            let peers_with_same_selector: Vec<_> =
                wire_selector.as_ref().map_or_else(Vec::new, |value| {
                    discriminators
                        .get(&value.to_string())
                        .into_iter()
                        .flatten()
                        .copied()
                        .filter(|&id| id != entity)
                        .filter(|id| {
                            namespace
                                .zip(namespaces.get(id))
                                .is_none_or(|(left, right)| left == right)
                        })
                        .collect()
                });
            let direction = namespace
                .filter(|syntax| syntax.as_str() == message_wire::SYNTAX_RECORD)
                .and_then(|_| {
                    directional_selector_family(
                        ir,
                        entity,
                        peers_with_same_selector.iter().copied(),
                    )
                });
            let selector_peers: Vec<_> = peers_with_same_selector
                .into_iter()
                .filter(|id| {
                    direction.is_none_or(|direction| {
                        TextDirection::identified(ir, id) == Some(direction)
                    })
                })
                .collect();
            let has_selector = wire_selector.is_some();
            let authority_gap = catalogue.authority_gap(entry);
            let declaration_roles: BTreeMap<_, _> = entry
                .declarations
                .iter()
                .map(|declaration| (declaration, catalogue.role(declaration)))
                .collect();
            let subject = message_formalization::subject(entity);
            let response = message_formalization::subject_for(entity, PayloadDirection::Response);
            let alternatives = [("outgoing", &subject), ("response", &response)]
                .into_iter()
                .filter_map(|(direction, subject)| {
                    use crate::workflows::message_semantics::VariantResolution;
                    let (_, variants, resolution) = ir.payload_alternatives(subject)?;
                    let state = match resolution {
                        VariantResolution::Disjoint => {
                            resolved_variants += variants.len();
                            "resolved"
                        }
                        VariantResolution::Incomplete => {
                            unresolved_variants += variants.len();
                            "incomplete"
                        }
                        VariantResolution::Ambiguous => {
                            unresolved_variants += variants.len();
                            "ambiguous"
                        }
                    };
                    Some((direction, json!({"status": state, "variants": variants})))
                })
                .collect::<BTreeMap<_, _>>();
            let is_operative = |subject| {
                message_wire_rust::fact(ir, &format!("{subject}:operative"))
                    .is_some_and(|fact| matches!(fact, Fact::OperativeDefinition { .. }))
            };
            let outgoing_operative = authority_gap.is_none() && is_operative(&subject);
            let response_operative = authority_gap.is_none() && is_operative(&response);
            if (outgoing_operative || response_operative)
                && let Some(literal) = wire_selector.as_ref()
                && let Some(namespace) = namespace
            {
                families
                    .entry((namespace.clone(), direction, literal.to_string()))
                    .or_default()
                    .push(entity);
            }
            let local = entry.resolved_declarations().is_some();
            let canonical_wire_identity = local
                && (outgoing_operative || response_operative)
                && namespace.is_some()
                && selector_peers.is_empty();
            canonical_wire_identities += usize::from(canonical_wire_identity);
            occurrences += entry.declarations.len();
            locally_resolved += usize::from(local);
            operative += usize::from(outgoing_operative || response_operative);
            typed_selectors += usize::from(has_selector);
            identity_ambiguities += usize::from(!local || !selector_peers.is_empty());
            repeated_spellings += usize::from(!peers.is_empty());
            authority_blocked += usize::from(authority_gap.is_some());

            let mut scopes = BTreeMap::new();
            let source_gaps = catalogue.payload_gaps(ir, entity, entry);
            illustrative_occurrences += declaration_roles
                .values()
                .filter(|role| **role == message_catalogue::DeclarationRole::Illustrative)
                .count();
            unresolved_named_slots += source_gaps.named.len();
            unresolved_indexed_families += source_gaps.indexed.len();
            unresolved_fixed_values += source_gaps.fixed.len();
            unresolved_positional_defaults += source_gaps.positional_defaults.len();
            unresolved_named_defaults += source_gaps.named_defaults.len();
            unresolved_optional_positions += source_gaps.optional_positions.len();
            unresolved_open_key_extensions +=
                usize::from(!source_gaps.open_key_extensions.is_empty());
            unresolved_numeric_positions += source_gaps.numeric_positions.len();
            unresolved_named_enumerations += source_gaps.named_enumerations.len();
            unresolved_named_presence += source_gaps.named_presence.len();
            let unique_example_owner = wire_selector.as_ref().is_some_and(|value| {
                value["kind"] == "text"
                    && discriminators
                        .get(&value.to_string())
                        .is_some_and(|ids| ids.len() == 1)
            });
            let unit_conflict = catalogue.unit_conflict(entry, &ir.message_semantics, &subject);
            let cardinality_conflict = catalogue
                .cardinality_issue(entry, &ir.message_semantics, &subject)
                .map(|issue| issue.record(&subject))
                .or_else(|| {
                    ir.message_semantics
                        .get(&format!(
                            "{subject}{}",
                            message_catalogue::minimum_frames::ISSUE
                        ))
                        .cloned()
                });
            source_cardinality_conflicts += usize::from(cardinality_conflict.is_some());
            unresolved_source_units += unit_conflict
                .as_ref()
                .map_or(0, |conflict| conflict.fields.len());
            let source_blockers = SourceBlockers {
                packet_examples: &packet_examples,
                public_name: public_names.get(entity.as_str()).map(String::as_str),
                name: declared_names.first().copied(),
                selector: wire_selector.as_ref(),
                selector_peers: &selector_peers,
                authority: authority_gap,
                payload_gaps: Some(&source_gaps),
                unit_conflict: unit_conflict.as_ref(),
                cardinality_conflict: cardinality_conflict.as_ref(),
                examples: if unique_example_owner {
                    &source_examples
                } else {
                    &[]
                },
                format_exclusions: Some(&format_exclusions),
            };
            for &(scope, direction, generates) in SCOPES {
                let report = self.scope(entity, scope, direction, generates, &source_blockers)?;
                scopes.insert(scope, report);
            }
            message_scopes.insert(entity, scopes);
            messages.insert(entity, json!({
                "locally_resolved": local,
                "canonical_wire_identity": canonical_wire_identity,
                "operative": { "outgoing": outgoing_operative, "response": response_operative },
                "identity_quality_level": (outgoing_operative || response_operative).then_some(0),
                "names": declared_names,
                "declarations": entry.declarations,
                "declaration_roles": declaration_roles,
                "source_payload_gaps": source_gaps,
                "source_cardinality_conflict": cardinality_conflict,
                "discriminator_assessment": entry.wire_discriminator,
                "same_spelling_peers": peers,
                "wire_selector": wire_selector,
                "wire_selector_namespace": namespace,
                "shared_selector_peers": selector_peers,
                "variant_selection": if selector_peers.is_empty() { "unassessed" } else { "ambiguous" },
                "directional_variants": alternatives,
            }));
        }

        let mut transport = BTreeMap::new();
        if let Some((entity, _)) = ir
            .message_index
            .iter()
            .flatten()
            .find(|(_, entry)| entry.resolved_declarations().is_some())
        {
            for &scope in TRANSPORT_SCOPES {
                transport.insert(
                    scope,
                    self.scope(
                        entity,
                        scope,
                        "transport",
                        true,
                        &SourceBlockers {
                            packet_examples: &packet_examples,
                            ..Default::default()
                        },
                    )?,
                );
            }
        }

        let qualification = self.krate.publish(
            self.destination,
            &message_rust_crate::Origin {
                document: &ir.document.name,
                source: &ir.document.source_fingerprint,
                snapshot: self.master_snapshot,
                policy: json!({"allow_model_supported": self.allow, "request_status": self.status_policy}),
            },
        );
        for scope in transport.values_mut() {
            self.finalize(scope, &qualification)?;
        }
        for (entity, mut scopes) in message_scopes {
            for &(name, _, generates) in SCOPES {
                let report = scopes.get_mut(name).expect("all assessed scopes");
                self.finalize(report, &qualification)?;
                complete_payloads +=
                    usize::from(matches!(name, "payload" | "response_payload") && report.ready);
                if report.artifact.is_some() {
                    self.ready_message_scopes += 1;
                    *generated_by_scope.entry(name).or_insert(0usize) += 1;
                }
                source_ready_scopes += usize::from(generates && report.source_requirements_ready);
                prepared_scopes += usize::from(generates && report.contract_ready);
                generation_ready_scopes += usize::from(generates && report.ready);
            }
            independently_verified_identities +=
                usize::from(scopes.values().any(|scope| {
                    scope.independent_verification == Some(CodecVerification::Verified)
                }));
            generated_identities +=
                usize::from(scopes.values().any(|scope| scope.artifact.is_some()));
            successful_wire_pairs += usize::from(
                scopes["application_request_codec"].artifact.is_some()
                    && scopes["application_success_response_codec"]
                        .artifact
                        .is_some(),
            );
            messages.get_mut(entity).expect("message metadata")["scopes"] = json!(scopes);
        }

        let collection = format!(
            "//! Generated document message modules.\n\n{}",
            self.modules
        );
        let collection_path = format!("messages_{}.rs", extraction_fingerprint(&collection, &[]));
        write_if_changed(&self.destination.join(&collection_path), &collection, false)?;
        let counts = |predicate: fn(&Finding) -> bool| {
            ir.message_semantics
                .values()
                .filter(|record| predicate(&record.finding))
                .count()
        };
        let source_coverage = catalogue.source_coverage(
            source,
            ir.message_index
                .iter()
                .flat_map(|messages| messages.values())
                .flat_map(|message| message.declarations.iter().map(String::as_str)),
        );
        let conditional_parameters: BTreeSet<_> = ir
            .message_semantics
            .iter()
            .filter_map(|(id, record)| {
                matches!(
                    record.finding.supported_fact(),
                    Some(Fact::Parameter {
                        presence: crate::workflows::message_semantics::Presence::Conditional { .. },
                        ..
                    })
                )
                .then_some(id)
            })
            .collect();
        let verified = |status| {
            self.verification_counts
                .get(&status)
                .copied()
                .unwrap_or_default()
        };
        let counts_of_omission_defaults = counts(|finding| {
            matches!(
                finding,
                Finding::Structural {
                    fact: Fact::NamedOmissionDefault { .. }
                }
            )
        });
        let source_time_quantities = counts(|finding| {
            matches!(
                finding,
                Finding::Structural {
                    fact: Fact::TimeQuantity { .. }
                }
            )
        });
        let mut counts = json!({
            "typed_wire_discriminators": typed_selectors,
            "typed_semantic_records": ir.message_semantics.len(),
            "typed_parameter_records": counts(|finding| matches!(finding.supported_fact(), Some(Fact::Parameter { .. }))),
            "indexed_parameter_families": counts(|finding| matches!(
                finding.supported_fact(),
                Some(Fact::Parameter { binding: crate::workflows::message_semantics::Binding::IndexedKey { .. }, .. })
            )),
            "conditional_payload_contracts": ir.message_semantics.values().filter(|record| matches!(
                record.finding.supported_fact(),
                Some(Fact::PayloadContract { parameters, .. })
                    if parameters.iter().any(|id| conditional_parameters.contains(id))
            )).count(),
            "unresolved_findings": counts(|finding| matches!(finding, Finding::Unknown { .. } | Finding::Missing { .. })),
            "conflicting_findings": counts(|finding| matches!(finding, Finding::Conflicting { .. })),
            "model_supported_facts": counts(|finding| matches!(finding, Finding::ModelSupported { .. })),
            "independently_reviewed_facts": counts(Finding::is_reviewed),
            "structural_facts": counts(|finding| matches!(finding, Finding::Structural { .. })),
            "unresolved_source_named_slots": unresolved_named_slots,
            "unresolved_source_indexed_families": unresolved_indexed_families,
            "unresolved_source_fixed_values": unresolved_fixed_values,
            "unresolved_source_positional_defaults": unresolved_positional_defaults,
            "unresolved_source_named_defaults": unresolved_named_defaults,
            "unresolved_source_optional_positions": unresolved_optional_positions,
            "unresolved_source_numeric_positions": unresolved_numeric_positions,
            "unresolved_source_named_enumerations": unresolved_named_enumerations,
            "unresolved_source_units": unresolved_source_units,
            "source_cardinality_conflicts": source_cardinality_conflicts,
            "complete_directional_payload_contracts": complete_payloads,
            "confirmed_relationships": ir.graph.nodes.iter().filter(|node| matches!(
                node.data, NodeData::Relationship { status: RelationshipStatus::Supported, .. }
            )).count(),
            "derived_periodic_report_relationships": counts(|finding| matches!(
                finding, Finding::Structural { fact: Fact::Relationship { relation: Relation::ControlsPeriodOf, .. } }
            )),
            "derived_immediate_response_relationships": counts(|finding| matches!(
                finding, Finding::Structural { fact: Fact::Relationship { relation: Relation::RespondsImmediatelyTo, .. } }
            )),
            "derived_configuration_relationships": counts(|finding| matches!(
                finding, Finding::Structural { fact: Fact::Relationship { relation: Relation::UsesConfigurationOf, .. } }
            )),
            "ready_generated_message_scopes": self.ready_message_scopes,
            "source_ready_message_scopes": source_ready_scopes,
            "prepared_message_scopes": prepared_scopes,
            "generation_ready_message_scopes": generation_ready_scopes,
            "generated_message_identities": generated_identities,
            "generated_message_artifacts_by_scope": generated_by_scope,
            "generated_successful_wire_pairs": successful_wire_pairs,
            "generated_artifacts": self.total_artifacts,
            "independently_verified_scopes": verified(CodecVerification::Verified),
            "independently_verified_message_identities": independently_verified_identities,
            "failed_verification_scopes": verified(CodecVerification::CompilationFailed) + verified(CodecVerification::BehaviorFailed),
            "verification_unavailable_scopes": verified(CodecVerification::CompilerUnavailable)
                + verified(CodecVerification::ExecutionUnavailable) + verified(CodecVerification::ScopeUnsupported),
            "verification_incomplete_scopes": verified(CodecVerification::CasesUnavailable) + verified(CodecVerification::CollectionConflict),
            "verification_by_status": self.verification_counts,
            "llm_code_generation_calls": 0,
        });
        counts["unsupported_open_key_extension_contracts"] = json!(unresolved_open_key_extensions);
        counts["unresolved_source_named_presence"] = json!(unresolved_named_presence);
        counts["source_named_omission_defaults"] = json!(counts_of_omission_defaults);
        counts["source_time_quantities"] = json!(source_time_quantities);
        let unqualified_epoch_parameters = ir
            .message_semantics
            .values()
            .filter_map(|record| {
                let Finding::Structural {
                    fact:
                        Fact::TimeQuantity {
                            parameter,
                            epoch_based: true,
                            ..
                        },
                } = &record.finding
                else {
                    return None;
                };
                matches!(
                    ir.message_semantics
                        .get(parameter)?
                        .finding
                        .supported_fact(),
                    Some(Fact::Parameter { unit: None, .. })
                )
                .then_some(parameter)
            })
            .collect::<BTreeSet<_>>();
        counts["epoch_time_parameters_without_unit"] = json!(unqualified_epoch_parameters.len());
        let withheld = (selected.is_none() && generation_ready_scopes == 0)
            .then(|| withheld_text_scopes(ir, &messages, completion.as_ref()))
            .flatten();
        let mut report = json!({
            "cargo_crate": qualification.report,
            "schema_version": 1,
            "kind": MANIFEST_KIND,
            "source_fingerprint": ir.document.source_fingerprint,
            "fingerprint_algorithm": "aifix_length_prefixed_fnv1a64",
            "epoch_time_parameters_without_unit": unqualified_epoch_parameters,
            "assurance_policy": if self.allow { "model_supported" } else { "reviewed" },
            "operator_policy": {
                "application_request_status": self.status_policy,
                "profiles": ["application_request", "application_request_codec"],
            },
            "rust_collection": collection_path,
            "catalogue": {
                "reference_catalogue_size": Value::Null,
                "missing_reference_entries": Value::Null,
                "declaration_occurrences": occurrences,
                "projected_entries": messages.len(),
                "locally_resolved_entries": locally_resolved,
                "operative_entries": operative,
                "canonical_wire_identities": canonical_wire_identities,
                "identity_ambiguities": identity_ambiguities,
                "entries_with_repeated_spellings": repeated_spellings,
                "illustrative_occurrences": illustrative_occurrences,
                "entries_blocked_by_declaration_authority": authority_blocked,
                "distinct_typed_selectors": discriminators.len(),
                "canonical_single_entity_families": families.values().filter(|members| members.len() == 1).count(),
                "ambiguous_shared_selector_families": families.values().filter(|members| members.len() > 1).count(),
                "resolved_variants": resolved_variants,
                "unresolved_variants": unresolved_variants,
                "source_coverage": source_coverage,
                "fragmented_source_occurrences": catalogue.fragment_inventory(ir),
                "supplemental_source_occurrences": catalogue.supplemental(ir, source),
            },
            "counts": counts,
            "blockers_by_requirement_and_status": self.blockers,
            "scope_status_counts": self.scope_statuses,
            "completion": completion,
            "messages": messages,
            "wire_families": families.iter().map(|((namespace, direction, selector), members)| {
                json!({
                    "shared_contract": namespace,
                    "direction": direction,
                    "selector": serde_json::from_str::<Value>(selector).expect("serialized selector"),
                    "members": members,
                    "variant_selection": if members.len() > 1 { "unresolved" } else { "unassessed" },
                })
            }).collect::<Vec<_>>(),
            "shared_contract_consumers": self.shared_contract_consumers,
            "shared_transport_scopes": transport,
        });
        if let Some(withheld) = withheld {
            report["withheld_text_scopes"] = withheld;
        }
        Ok(report)
    }

    fn scope(
        &mut self,
        entity: &str,
        scope: &'static str,
        direction: &'static str,
        emits: bool,
        source_blockers: &SourceBlockers<'_>,
    ) -> Result<ScopeReport, String> {
        let policy = if matches!(scope, "application_request" | "application_request_codec") {
            self.status_policy
        } else {
            None
        };
        let roots = [entity.into()];
        let assessment: Value = serde_json::from_str(
            &self
                .ir
                .projected_task(scope, &roots, true, self.allow, policy)?,
        )
        .map_err(|e| e.to_string())?;
        let mut requirements = assessment["requirements"][entity].clone();
        let applicability_evidence = self.assess_format_exclusion(
            entity,
            scope,
            direction,
            source_blockers.format_exclusions,
            &mut requirements,
        );
        let declared_non_operative = matches!(
            source_blockers.authority,
            Some(
                message_catalogue::DeclarationRole::Illustrative
                    | message_catalogue::DeclarationRole::Reserved
            )
        );
        if declared_non_operative {
            requirements["scope_applicability"] = json!("not_applicable");
        }
        let applicability = scope_status(scope, &requirements, false);
        let mut blockers: Vec<_> = requirements
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(name, status)| {
                let status = status.as_str()?;
                (!matches!(status, "resolved" | "not_applicable")).then(|| Blocker {
                    requirement: name.clone(),
                    status: status.into(),
                    detail: None,
                })
            })
            .collect();
        if let Some(issue) = assessment["issue"].as_str() {
            blockers.push(Blocker {
                requirement: "typed_semantic_contract".into(),
                status: "unresolved".into(),
                detail: Some(issue.into()),
            });
        }
        if let Some(authority) = source_blockers
            .authority
            .filter(|_| !declared_non_operative)
        {
            blockers.push(Blocker {
                requirement: "operative_declaration_authority".into(),
                status:
                    if authority == message_catalogue::DeclarationRole::ConflictingDeclaration {
                        "conflicting"
                    } else {
                        "unresolved"
                    }
                    .into(),
                detail: Some(format!("{authority:?}")),
            });
        }
        if direction == "outgoing"
            && scope != "behavior"
            && let Some(conflict) = source_blockers.cardinality_conflict
            && let Finding::Conflicting { issue } = &conflict.finding
        {
            blockers.push(Blocker {
                requirement: "source_payload_cardinality".into(),
                status: "conflicting".into(),
                detail: Some(issue.clone()),
            });
        }
        if direction == "outgoing"
            && scope != "behavior"
            && let Some(conflict) = source_blockers.unit_conflict
        {
            blockers.push(Blocker {
                requirement: "source_payload_units".into(),
                status: "unresolved".into(),
                detail: Some(
                    conflict
                        .fields
                        .iter()
                        .copied()
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
            });
        }
        if direction == "outgoing"
            && scope != "behavior"
            && let Some(gaps) = source_blockers.payload_gaps
        {
            if !gaps.named_presence_groups.is_empty() {
                blockers.push(Blocker {
                    requirement: "source_named_presence_group".into(),
                    status: "unsupported_representation".into(),
                    detail: Some(
                        gaps.named_presence_groups
                            .iter()
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", "),
                    ),
                });
            }
            for (field, evidence) in &gaps.interval_conflicts {
                blockers.push(Blocker {
                    requirement: "source_integer_interval".into(),
                    status: "unsupported_representation".into(),
                    detail: Some(format!(
                        "{field}; endpoint-only enumeration, source {evidence:?}"
                    )),
                });
            }
            if !gaps.fragmented_properties.is_empty() {
                blockers.push(Blocker {
                    requirement: "fragmented_source_properties".into(),
                    status: "unresolved".into(),
                    detail: Some(
                        gaps.fragmented_properties
                            .iter()
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", "),
                    ),
                });
            }
            if !gaps.open_key_extensions.is_empty() {
                blockers.push(Blocker {
                    requirement: "open_key_extension_namespace".into(),
                    status: "unsupported_representation".into(),
                    detail: Some(
                        gaps.open_key_extensions
                            .iter()
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", "),
                    ),
                });
            }
            for (requirement, detail) in [
                (
                    "literal_named_payload_bindings",
                    gaps.named.iter().copied().collect::<Vec<_>>().join(", "),
                ),
                (
                    "source_indexed_domains",
                    gaps.indexed
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
                (
                    "source_fixed_payload_values",
                    gaps.fixed.iter().copied().collect::<Vec<_>>().join(", "),
                ),
                (
                    "source_positional_defaults",
                    gaps.positional_defaults
                        .iter()
                        .map(usize::to_string)
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
                (
                    "source_optional_positions",
                    gaps.optional_positions
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
                (
                    "source_numeric_positions",
                    gaps.numeric_positions
                        .iter()
                        .map(|index| (index + 1).to_string())
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
                (
                    "source_named_enumerations",
                    gaps.named_enumerations
                        .iter()
                        .copied()
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
                (
                    "source_named_presence",
                    gaps.named_presence
                        .iter()
                        .copied()
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
                (
                    "source_named_defaults",
                    gaps.named_defaults
                        .iter()
                        .copied()
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
            ] {
                if !detail.is_empty() {
                    blockers.push(Blocker {
                        requirement: requirement.into(),
                        status: "unresolved".into(),
                        detail: Some(detail),
                    });
                }
            }
        }
        if emits && direction != "transport" && !source_blockers.selector_peers.is_empty() {
            blockers.push(Blocker {
                requirement: "wire_identity_or_variant_selection".into(),
                status: "conflicting".into(),
                detail: Some(format!(
                    "Other projected entities share this selector: {}",
                    source_blockers.selector_peers.join(", ")
                )),
            });
        }
        let assessed_ready = assessment["ready"].as_bool() == Some(true);
        let source_requirements_ready = applicability != ScopeStatus::NotApplicable
            && (assessed_ready || blockers.iter().any(Blocker::is_implementation_policy))
            && blockers.iter().all(Blocker::is_implementation_policy);
        let contract_ready = source_requirements_ready && assessed_ready && blockers.is_empty();
        let mut ready = contract_ready;
        let mut pending = None;
        let mut independent_verification = None;
        let mut source_example_spans = Vec::new();
        if emits
            && ready
            && self
                .requested_scope
                .is_none_or(|requested| requested == scope)
        {
            let generated = self
                .ir
                .projected_task(scope, &roots, false, self.allow, policy)
                .map_err(|detail| ("contract_preparation", detail))
                .and_then(|prepared| {
                    lower_scope(self.ir, self.allow, scope, entity, policy)
                        .map(|rust| (prepared, rust))
                        .map_err(|detail| ("deterministic_lowering", detail))
                });
            match generated {
                Ok((prepared, rust)) => {
                    let (cases, examples, supported) = contract_cases(
                        self.ir,
                        entity,
                        scope,
                        policy,
                        source_blockers.examples,
                        source_blockers.packet_examples,
                    );
                    source_example_spans = examples;
                    let module = module_name(entity, scope);
                    if !supported {
                        independent_verification = Some(CodecVerification::ScopeUnsupported);
                    } else if let Some(cases) = cases {
                        self.krate.add(
                            message_rust_crate::Scope {
                                module: &module,
                                prepared: &serde_json::from_str(&prepared)
                                    .map_err(|error| format!("Invalid prepared scope: {error}"))?,
                                examples: &source_example_spans,
                                rejections: message_wire_rust::type_rejections(
                                    self.ir, entity, scope,
                                ),
                                entity,
                                scope,
                                name: source_blockers.name,
                                public_name: source_blockers.public_name,
                                selector: source_blockers.selector,
                                transport: TRANSPORT_SCOPES.contains(&scope),
                                contract: &extraction_fingerprint(&prepared, &[]),
                            },
                            &rust,
                            cases,
                        );
                    } else {
                        independent_verification = Some(CodecVerification::CasesUnavailable);
                    }
                    pending = Some(PendingArtifact {
                        entity: entity.into(),
                        prepared,
                        rust: rust.standalone(),
                        module,
                    });
                }
                Err((requirement, detail)) => {
                    ready = false;
                    blockers.push(Blocker {
                        requirement: requirement.into(),
                        status: "unsupported".into(),
                        detail: Some(detail),
                    });
                }
            }
        }
        let status = scope_status(scope, &requirements, ready);
        if status == ScopeStatus::NotApplicable {
            blockers.clear();
        } else if !ready && blockers.is_empty() {
            blockers.push(Blocker {
                requirement: "scope_readiness".into(),
                status: "unresolved".into(),
                detail: None,
            });
        }
        let primary_blocker = if status == ScopeStatus::ApplicabilityUnknown {
            Some("scope_applicability".into())
        } else {
            blockers
                .iter()
                .min_by_key(|issue| blocker_priority(&issue.requirement))
                .map(|issue| issue.requirement.clone())
        };
        let quality_level = match (ready, pending.is_some(), scope, direction) {
            (true, _, "payload" | "response_payload", _) => Some(1),
            (true, true, _, "request" | "response" | "outgoing") => Some(3),
            _ => None,
        };
        Ok(ScopeReport {
            scope,
            direction,
            status,
            ready,
            contract_ready,
            source_requirements_ready,
            applicability_evidence,
            source_example_spans,
            quality_level,
            requirements,
            implementation_policy: assessment["implementation_policy"].clone(),
            generator_capability: assessment["generator_capability"][entity].clone(),
            primary_blocker,
            blockers,
            artifact: None,
            diagnostic_artifact: None,
            pending,
            independent_verification,
        })
    }

    fn finalize(
        &mut self,
        report: &mut ScopeReport,
        qualification: &message_rust_crate::Qualification,
    ) -> Result<(), String> {
        if let Some(pending) = report.pending.take() {
            let outcome = report
                .independent_verification
                .or_else(|| qualification.outcomes.get(&pending.module).copied())
                .ok_or_else(|| {
                    format!("Missing Cargo qualification outcome for {}", pending.module)
                })?;
            report.independent_verification = Some(outcome);
            *self.verification_counts.entry(outcome).or_default() += 1;
            let passed = outcome == CodecVerification::Verified;
            let mut artifact = self.artifact(
                report.scope,
                &pending.entity,
                &pending.prepared,
                &pending.rust,
                !passed,
            )?;
            if passed {
                artifact.verified_crate = Some(
                    qualification.report["path"]
                        .as_str()
                        .ok_or("Verified scope requires a qualified crate")?
                        .to_owned(),
                );
                artifact.qualified_scope = Some(
                    qualification
                        .qualified_scopes
                        .get(&pending.module)
                        .ok_or("Verified scope requires published Cargo sources and tests")?
                        .clone(),
                );
                report.artifact = Some(artifact);
            } else {
                report.diagnostic_artifact = Some(artifact);
                report.ready = false;
                report.status = ScopeStatus::Blocked;
                report.quality_level = None;
                report.primary_blocker = Some("executable_verification".into());
                let status =
                    match outcome {
                        CodecVerification::CompilationFailed
                        | CodecVerification::BehaviorFailed => "failed",
                        CodecVerification::CasesUnavailable
                        | CodecVerification::CollectionConflict => "incomplete",
                        _ => "unavailable",
                    };
                report.blockers.push(Blocker {
                    requirement: "executable_verification".into(),
                    status: status.into(),
                    detail: Some(
                        qualification.report["scope_diagnostics"][&pending.module]["detail"]
                            .as_str()
                            .or_else(|| qualification.report["detail"].as_str())
                            .map_or_else(
                                || format!("{outcome:?}"),
                                |detail| format!("{outcome:?}: {detail}"),
                            ),
                    ),
                });
            }
        }
        if report.status == ScopeStatus::Blocked {
            for issue in &report.blockers {
                *self
                    .blockers
                    .entry(format!("{}/{}", issue.requirement, issue.status))
                    .or_default() += 1;
            }
        }
        *self.scope_statuses.entry(report.status).or_default() += 1;
        Ok(())
    }

    fn assess_format_exclusion(
        &self,
        entity: &str,
        scope: &str,
        direction: &str,
        exclusions: Option<&FormatExclusions<'_>>,
        requirements: &mut Value,
    ) -> BTreeSet<String> {
        let Some((exclusions, format)) = exclusions.zip(application_wire_format(scope)) else {
            return BTreeSet::new();
        };
        let document = exclusions.get(&(None, format));
        let local = exclusions.get(&(Some(entity), format));
        let evidence: BTreeSet<_> = document
            .into_iter()
            .chain(local)
            .flatten()
            .map(|witness| (*witness).to_owned())
            .collect();
        if evidence.is_empty() {
            return evidence;
        }
        let conflicts = match format {
            ApplicationWireFormat::Text => {
                (document.is_some()
                    && message_wire_rust::fact(self.ir, message_wire::SYNTAX_RECORD).is_some())
                    || message_wire_rust::text_wire_bindings(self.ir, entity)
                        .next()
                        .is_some()
            }
            ApplicationWireFormat::Binary => {
                let prefix = if direction == "response" {
                    message_packet_payload::RESPONSE_PREFIX
                } else {
                    message_packet_payload::PREFIX
                };
                let packet = message_wire::record_id(&format!("{prefix}{entity}"));
                (document.is_some()
                    && message_wire_rust::fact(self.ir, message_packet_header::RECORD).is_some())
                    || message_wire_rust::fact(self.ir, &packet).is_some()
            }
        };
        requirements["scope_applicability"] = json!(if !self.allow {
            "assurance_required"
        } else if conflicts {
            "conflicting"
        } else {
            "not_applicable"
        });
        evidence
    }

    fn artifact(
        &mut self,
        scope: &str,
        entity: &str,
        prepared: &str,
        rust: &str,
        diagnostic: bool,
    ) -> Result<Artifact, String> {
        let module = module_name(entity, scope);
        if !TRANSPORT_SCOPES.contains(&scope) {
            let context: Value =
                serde_json::from_str(prepared).map_err(|error| error.to_string())?;
            for record in context["records"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(id, _)| id)
            {
                if record.starts_with("message_semantic:document_") {
                    self.shared_contract_consumers
                        .entry(record.clone())
                        .or_default()
                        .insert(entity.into());
                }
            }
        }
        let rust = format!("{rust}\n");
        let fingerprint = extraction_fingerprint(&rust, &[]);
        let prefix = if diagnostic { "diagnostic_" } else { "" };
        let file = format!("{prefix}{module}_{fingerprint}.rs");
        write_if_changed(&self.destination.join(&file), &rust, false)?;
        if !diagnostic {
            writeln!(self.modules, "#[path = {file:?}]\npub mod {module};").unwrap();
            self.total_artifacts += 1;
        }
        Ok(Artifact {
            verified_crate: None,
            qualified_scope: None,
            module,
            file,
            fingerprint,
            contract_fingerprint: extraction_fingerprint(prepared, &[]),
        })
    }
}

fn blocker_priority(requirement: &str) -> u8 {
    match requirement {
        "canonical_identity"
        | "operative_declaration_authority"
        | "wire_identity_or_variant_selection" => 0,
        "scope_applicability" | "wire_applicability" | "framing" | "direction_and_command_code" => {
            1
        }
        "payload_contract" | "typed_semantic_contract" | "parameter_ownership_and_binding" => 2,
        "dependency_closure" => 4,
        _ => 3,
    }
}

fn selector_namespace(ir: &SemanticIr, id: &str, literal: &Value) -> Option<String> {
    if literal["kind"] == "integer"
        && matches!(
            message_wire_rust::fact(ir, message_packet_roles::RECORD),
            Some(Fact::PacketHeaderRoles { .. })
        )
    {
        return Some(message_packet_roles::RECORD.into());
    }
    let text = literal["value"].as_str()?;
    if !message_wire_rust::standard_selector_allows(ir, text)
        || !message_wire_rust::selector_agrees(ir, id, text)
    {
        return None;
    }
    message_wire_rust::text_wire_bindings(ir, id).find_map(|fact| match fact {
        Fact::TextWireMessage {
            selector, syntax, ..
        }
        | Fact::TextWireUse {
            selector, syntax, ..
        } if text == selector => Some(syntax.clone()),
        _ => None,
    })
}

fn selector(ir: &SemanticIr, id: &str, entry: &MessageProjection) -> Option<Value> {
    if let Some(message_identifier::IdentifierAssessment::ModelSupported { value, .. }) =
        &entry.wire_discriminator
    {
        return serde_json::to_value(value).ok();
    }
    message_wire_rust::text_wire_bindings(ir, id).find_map(|fact| {
        let (Fact::TextWireMessage { selector, .. } | Fact::TextWireUse { selector, .. }) = fact
        else {
            return None;
        };
        serde_json::to_value(Literal::Text(selector.clone())).ok()
    })
}

fn declaration_names<'a>(
    entry: &MessageProjection,
    nodes: &BTreeMap<&str, &'a Node>,
) -> BTreeSet<&'a str> {
    entry
        .declarations
        .iter()
        .flat_map(|id| {
            let NodeData::Declaration { alternatives, .. } = &nodes[id.as_str()].data else {
                unreachable!("validated declaration index")
            };
            alternatives.iter().map(|alt| alt.name.as_str())
        })
        .collect()
}

pub(super) fn validate_manifest_destination(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => {
            let previous = fs::read_to_string(path).map_err(|e| e.to_string())?;
            let previous: Value = serde_json::from_str(&previous).map_err(|e| e.to_string())?;
            if previous["kind"] == MANIFEST_KIND {
                Ok(())
            } else {
                Err(format!(
                    "{} belongs to a different workflow",
                    path.display()
                ))
            }
        }
        Ok(_) => Err(format!("{} must be a regular file", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

pub(super) fn write_if_changed(path: &Path, content: &str, replace: bool) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => {
            let existing = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            if existing == content.as_bytes() {
                return Ok(());
            }
            if !replace {
                return Err(format!(
                    "{} conflicts with existing artifact bytes",
                    path.display()
                ));
            }
        }
        Ok(_) => return Err(format!("{} must be a regular file", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let name = path
        .file_name()
        .and_then(|part| part.to_str())
        .ok_or("Invalid output name")?;
    let nonce = COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp = path.with_file_name(format!(".{name}.tmp-{}-{nonce}", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|e| format!("{}: {e}", temp.display()))?;
    let result = file.write_all(content.as_bytes()).and_then(|()| {
        if replace {
            fs::rename(&temp, path)
        } else {
            match fs::hard_link(&temp, path) {
                Err(error)
                    if error.kind() == std::io::ErrorKind::AlreadyExists
                        && fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
                        && fs::read(path).is_ok_and(|bytes| bytes == content.as_bytes()) =>
                {
                    Ok(())
                }
                result => result,
            }
        }
    });
    let _ = fs::remove_file(&temp);
    result.map_err(|e| format!("{}: {e}", path.display()))
}

fn render_report(report: &Value) -> String {
    let mut output = String::from("# Document message coverage\n\n");
    let catalogue = &report["catalogue"];
    writeln!(
        output,
        "{} projected entries, {} locally resolved, {} with operative evidence, {} generated message identities.\n",
        catalogue["projected_entries"], catalogue["locally_resolved_entries"],
        catalogue["operative_entries"], report["counts"]["generated_message_identities"],
    ).unwrap();
    writeln!(
        output,
        "{} independently verified scopes. Reference catalogue completeness requires external evaluation.",
        report["counts"]["independently_verified_scopes"],
    ).unwrap();
    if let Some(owners) =
        report["withheld_text_scopes"]["affected_outgoing_payload_owners"].as_array()
    {
        let detail = &report["withheld_text_scopes"];
        writeln!(
            output,
            "\n{} complete outgoing payloads have unresolved text applicability. Review targets: {}. See `withheld_text_scopes` in the manifest for the affected owners and framing evidence.",
            owners.len(), detail["next_review_targets"],
        ).unwrap();
    }
    let completion = &report["completion"];
    if let Some(stop) = completion["stop"].as_str() {
        writeln!(
            output,
            "\n## Semantic completion\n\nStopped because `{stop}`."
        )
        .unwrap();
        let attempts = &completion["checkpointed_attempts_by_status"];
        if attempts.is_object() {
            writeln!(output,
                "{} admitted, {} exhausted, {} interrupted and {} invalidated checkpointed reviews.",
                attempts["admitted"], attempts["exhausted"], attempts["interrupted"], attempts["invalidated"],
            ).unwrap();
        }
    }
    let source = &catalogue["source_coverage"];
    if let Some(regions) = source["suspicious_regions"].as_array() {
        writeln!(output, "\n## Catalogue source coverage\n\n{} tables examined, {} with exact message anchors, {} regions with unanchored rows and structural signals. The signals identify locations for inspection.\n",
            source["tables_examined"], source["tables_with_message_anchors"], regions.len()).unwrap();
        for region in regions {
            writeln!(
                output,
                "- Bytes {}–{}, rows {} of {} anchored, signals {}",
                region["table_span"]["start"],
                region["table_span"]["end"],
                region["anchored_body_rows"],
                region["body_rows"],
                region["signals"]
            )
            .unwrap();
        }
    }
    let Some(messages) = report["messages"].as_object() else {
        return output;
    };
    for (id, message) in messages {
        writeln!(output, "\n## `{id}` {}\n", message["names"]).unwrap();
        let outcome = &completion["message_outcomes"][id];
        if let Some(blocker) = outcome["primary_blocker"].as_str() {
            writeln!(output, "Primary semantic blocker `{blocker}`.\n").unwrap();
        }
        if let Some(work) = outcome["focused_property_work"].as_object() {
            let reasons = work
                .values()
                .filter_map(|v| {
                    let properties = v["properties"]
                        .as_array()?
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", ");
                    let reason = v["remaining_review_reasons"]
                        .as_array()?
                        .first()
                        .and_then(Value::as_str)
                        .or_else(|| v["scan_outcome"].as_str())?;
                    Some(format!("{properties} ({reason})"))
                })
                .take(3)
                .collect::<Vec<_>>();
            if !reasons.is_empty() {
                writeln!(
                    output,
                    "Outstanding properties include {}.\n",
                    reasons.join(", ")
                )
                .unwrap();
            }
        }
        render_scopes(&mut output, &message["scopes"]);
    }
    writeln!(output, "\n## Shared transport\n").unwrap();
    render_scopes(&mut output, &report["shared_transport_scopes"]);
    output
}

fn render_scopes(output: &mut String, scopes: &Value) {
    let mut inactive = BTreeMap::<_, Vec<_>>::new();
    for (scope, data) in scopes.as_object().into_iter().flatten() {
        let verification = data["independent_verification"]
            .as_str()
            .unwrap_or("not_checked");
        let status = data["status"].as_str().unwrap_or("applicability_unknown");
        if let Some(file) = data["diagnostic_artifact"]["file"].as_str() {
            writeln!(
                output,
                "- `{scope}` {status}; verification {verification}; diagnostic `{file}`"
            )
            .unwrap();
        } else if let Some(file) = data["artifact"]["file"].as_str() {
            writeln!(
                output,
                "- `{scope}` {status}; generated `{file}`; verification {verification}"
            )
            .unwrap();
        } else if status == "blocked" {
            let blocker = data["primary_blocker"].as_str().unwrap_or("unresolved");
            writeln!(output, "- `{scope}` blocked by {blocker}").unwrap();
        } else {
            inactive.entry(status).or_default().push(scope.as_str());
        }
    }
    for (status, scopes) in inactive {
        let label = status.replace('_', " ");
        writeln!(output, "- {label} — {}", scopes.join(", ")).unwrap();
    }
}
