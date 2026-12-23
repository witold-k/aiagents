// SPDX-License-Identifier: Apache-2.0
//! Join the pre-extraction occurrence inventory to validated declarations. These
//! results are an audit sidecar, outside the JSON master's dependency closure.

use super::super::message_discovery::{
    DiscoveryProgress, DiscoveryStop,
    inventory::{Inventory, PrintedBound, Role},
};
use super::*;
use crate::workflows::message_semantics::Fact;
use serde_json::json;

fn compare_bound<'a>(
    claim: &PrintedBound,
    subject: &str,
    records: &'a BTreeMap<String, Record>,
    nodes: &BTreeMap<&str, &NodeData>,
) -> (&'static str, Vec<(&'a String, usize, bool)>) {
    use message_payload_cardinality::Bound;
    let mut matches = Vec::new();
    for (id, record) in records {
        let count = match (claim.bound, record.finding.supported_fact()) {
            (
                Bound::Minimum(_),
                Some(
                    Fact::Cardinality {
                        message, minimum, ..
                    }
                    | Fact::OpenCardinality { message, minimum },
                ),
            ) if message == subject => *minimum,
            (
                Bound::Maximum(_),
                Some(Fact::Cardinality {
                    message, maximum, ..
                }),
            ) if message == subject => *maximum,
            _ => continue,
        };
        let linked = record.evidence.iter().any(|key| matches!(nodes.get(key.as_str()),
            Some(NodeData::Evidence {span,..}) if span.start <= claim.cell.start && span.end >= claim.cell.end));
        matches.push((id, count, linked));
    }
    let (Bound::Minimum(expected) | Bound::Maximum(expected)) = claim.bound;
    let state = match matches.as_slice() {
        [] => "missing_admitted_bound",
        [(_, actual, true)] if *actual == expected => "represented",
        [(_, actual, false)] if *actual == expected => "matching_value_without_cell_witness",
        [(_, _, _)] => "different_bound_requires_review",
        _ => "competing_or_variant_cardinalities",
    };
    (state, matches)
}

impl SemanticIr {
    pub(in super::super) fn write_source_comparison(
        &self,
        audit: &str,
        source: &str,
        plan: &Inventory<'_>,
        progress: &DiscoveryProgress,
    ) -> Result<(), String> {
        let nodes: BTreeMap<_, _> = self
            .graph
            .nodes
            .iter()
            .map(|n| (n.id.as_str(), &n.data))
            .collect();
        let mut projected = BTreeMap::<usize, BTreeSet<(&str, &str)>>::new();
        for (entity, message) in self.message_index.iter().flatten() {
            for id in &message.declarations {
                if let Some(NodeData::Declaration { alternatives, .. }) = nodes.get(id.as_str()) {
                    for alt in alternatives {
                        if let Some(NodeData::Evidence { span, quote }) =
                            nodes.get(alt.name_evidence.as_str())
                            && quote == &alt.name
                        {
                            projected
                                .entry(span.start)
                                .or_default()
                                .insert((entity, alt.name.as_str()));
                        }
                    }
                }
            }
        }
        let catalogue = message_catalogue::Catalogue::from_graph(&self.graph);
        let mut names = BTreeMap::<_, Vec<_>>::new();
        for occurrence in plan
            .occurrences
            .iter()
            .filter(|o| o.role == Role::DeclarationCandidate)
        {
            names
                .entry(occurrence.token)
                .or_default()
                .push(&occurrence.span);
        }
        let mut matched = BTreeSet::new();
        let mut counts = BTreeMap::new();
        let mut rows = Vec::new();
        for item in &plan.occurrences {
            let at = projected.get(&item.span.start);
            let owners: Vec<_> = at
                .into_iter()
                .flatten()
                .filter(|(_, token)| *token == item.token)
                .map(|(id, _)| *id)
                .collect();
            let review = progress.planned_reviews(&item.region, item.token);
            let pending = progress.pending_row_review(item.table.as_ref(), &item.region);
            let role = item.role;
            let mut missing = BTreeSet::new();
            let mut field_gaps = BTreeMap::new();
            let mut count_assessments = Vec::new();
            for entity in &owners {
                let subject = message_formalization::subject(entity);
                let has = |suffix: &str| {
                    self.message_semantics
                        .get(&format!("{subject}:{suffix}"))
                        .and_then(|r| r.finding.supported_fact())
                        .is_some()
                };
                if role == Role::DeclarationCandidate {
                    matched.insert((*entity, item.span.start, item.token));
                    if let Some(message) = self
                        .message_index
                        .as_ref()
                        .and_then(|index| index.get(*entity))
                    {
                        let gaps = catalogue.payload_gaps(self, entity, message);
                        if !gaps.is_empty() {
                            missing.insert("source_payload_properties");
                            field_gaps.insert(*entity, gaps);
                        }
                        if catalogue
                            .cardinality_issue(message, &self.message_semantics, &subject)
                            .is_some()
                        {
                            missing.insert("consistent_source_cardinality");
                        }
                    }
                    for claim in &item.printed_bounds {
                        let (state, matches) =
                            compare_bound(claim, &subject, &self.message_semantics, &nodes);
                        if state != "represented" {
                            missing.insert("printed_parameter_bound");
                        }
                        count_assessments.push(json!({"expected":claim,"owner":entity,"observed_records":matches,"outcome":state}));
                    }
                    if !has("operative") {
                        missing.insert("operative_definition");
                    }
                    if !has("payload_contract") && self.payload_alternatives(&subject).is_none() {
                        missing.insert("directional_payload_contract");
                    }
                }
            }
            let status = match (role, owners.len(), at.is_some()) {
                (Role::DeclarationCandidate, 0, true) => "conflicting_token",
                (Role::DeclarationCandidate, 0, false) => "expected_but_missing",
                (Role::DeclarationCandidate, 1, _) if !missing.is_empty() => {
                    "partially_represented"
                }
                (Role::DeclarationCandidate, 1, _) => "represented",
                (Role::DeclarationCandidate, _, _) => "ambiguous_owner",
                (Role::Uncertain, _, _) => "unassociated_or_uncertain",
                _ => "excluded_from_expected",
            };
            let reason = match status {
                "expected_but_missing" if pending.is_some() => match progress.stop {
                    Some(DiscoveryStop::Interrupted) => "catalogue_row_review_interrupted",
                    Some(DiscoveryStop::InferenceBudget) => {
                        "catalogue_row_review_waiting_for_budget"
                    }
                    _ => "catalogue_row_review_pending",
                },
                "expected_but_missing" if !review.is_empty() => {
                    "focused_review_did_not_establish_a_projected_identity"
                }
                "expected_but_missing" if item.table.is_none() => {
                    "prose_definition_requires_review"
                }
                "expected_but_missing"
                    if !item.actionable() && !item.ambiguously_scoped_examples.is_empty() =>
                {
                    "example_scope_matches_multiple_candidate_occurrences"
                }
                "expected_but_missing" if !item.actionable() => {
                    "no_separate_corroborating_occurrence"
                }
                "expected_but_missing" if item.context(source).is_none() => {
                    "required_authority_context_exceeds_review_limit"
                }
                "expected_but_missing" => "no_completed_focused_review",
                "partially_represented" => "missing_supported_prerequisite",
                "represented" => "identity_and_payload_present",
                _ => status,
            };
            *counts.entry(status).or_insert(0usize) += 1;
            let mut row = json!({
                "source": item, "outcome": status, "reason": reason, "matched_entities": owners,
                "missing_properties": missing, "source_payload_gaps": field_gaps,
                "printed_bound_comparison": count_assessments,
                "same_spelling_declarations": names.get(item.token).filter(|v| v.len() > 1),
                "focused_reviews": review,
            });
            if let Some(fingerprint) = pending {
                row["pending_row_review"] = json!(fingerprint);
            }
            rows.push(row);
        }
        let unexpected = projected
            .iter()
            .flat_map(|(start, items)| {
                items
                    .iter()
                    .map(move |(entity, token)| (*entity, *start, *token))
            })
            .filter(|key| !matched.contains(key))
            .map(|(entity, start, token)| json!({"entity":entity,"token":token,"start":start}))
            .collect::<Vec<_>>();
        let supported_parameters = self
            .message_semantics
            .values()
            .filter(|r| matches!(r.finding.supported_fact(), Some(Fact::Parameter { .. })))
            .count();
        let prose_owners = self
            .graph
            .nodes
            .iter()
            .filter_map(|node| match &node.data {
                NodeData::Block {
                    block_kind: StructuralBlock::Prose,
                    span,
                } => Some(span),
                _ => None,
            })
            .flat_map(|span| {
                projected
                    .range(span.clone())
                    .flat_map(|(_, owners)| owners.iter().map(|(owner, _)| *owner))
            })
            .collect::<BTreeSet<_>>();
        let prose = prose_owners
            .into_iter()
            .filter_map(|owner| {
                let offer = message_formalization::Offer::new(self, owner, source)?;
                (!offer.prose_audit().is_empty()).then(|| (owner, json!(offer.prose_audit())))
            })
            .collect::<BTreeMap<_, _>>();
        let mut report = json!({"schema_version":1,"document":self.document,"coordinate_space":"original_source_utf8_bytes",
            "section_role_hypotheses":plan.sections,"source_occurrences":rows,"unclassified_tables":plan.unresolved_tables,"dispositions":counts,
            "projected_occurrences_outside_expected_inventory":unexpected,
            "expected_occurrences":plan.occurrences.iter().filter(|i|i.role==Role::DeclarationCandidate).count(),
            "supported_parameter_records":supported_parameters,"projected_identities":self.message_index.as_ref().map(BTreeMap::len)});
        if !prose.is_empty() {
            report["payload_prose_context_candidates"] = json!(prose);
        }
        message_batch::write_if_changed(
            Path::new(&format!("{audit}.source-plan.json")),
            &format!("{report:#}\n"),
            true,
        )
    }
}
