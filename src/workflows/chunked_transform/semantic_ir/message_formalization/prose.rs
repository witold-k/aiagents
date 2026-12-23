// SPDX-License-Identifier: Apache-2.0

use super::*;
use std::ops::Bound::{Excluded, Unbounded};

const MAX_CONTINUATION_BYTES: usize = 1200;
const MAX_PASSAGES: usize = 4;

#[derive(Debug, serde::Serialize)]
pub(in super::super) struct Passage {
    pub(super) span: Range<usize>,
    pub(super) reason: &'static str,
}

impl Passage {
    pub(super) fn selected(&self) -> bool {
        self.reason == "contiguous_staged_prose"
    }
}

/// Retrieve original text from the same structural paragraph. The staging
/// receipt locates the text; the declaration and field reviews establish its
/// authority and applicability independently.
pub(super) fn passages(
    graph: &SemanticGraph,
    source: &str,
    anchor: &Range<usize>,
    competing: &[&Range<usize>],
    message_names: &BTreeSet<&str>,
) -> Vec<Passage> {
    let Some(block) = graph.nodes.iter().find_map(|node| match &node.data {
        NodeData::Block {
            block_kind: StructuralBlock::Prose,
            span,
        } if span_contains(span, anchor) && source[span.start..anchor.start].trim().is_empty() => {
            Some(span)
        }
        _ => None,
    }) else {
        return Vec::new();
    };
    let ambiguous = competing
        .iter()
        .any(|span| span.start < block.end && block.start < span.end);
    let nodes: BTreeMap<_, _> = graph
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), &node.data))
        .collect();
    let disallowed: BTreeSet<_> = graph
        .edges
        .iter()
        .filter_map(|edge| {
            if !matches!(edge.relation, EdgeKind::Evidence { .. }) {
                return None;
            }
            matches!(
                nodes.get(edge.from.as_str()),
                Some(NodeData::Assertion {
                    content_role: Some(ContentRole::Illustrative | ContentRole::Historical),
                    ..
                })
            )
            .then_some(edge.to.as_str())
        })
        .collect();
    let candidates: BTreeMap<_, _> = graph
        .edges
        .iter()
        .filter_map(|edge| {
            if !matches!(
                edge.relation,
                EdgeKind::Evidence {
                    role: EvidenceRole::Occurrence,
                    ..
                }
            ) {
                return None;
            }
            let NodeData::StagedAssertion { statement, .. } = nodes.get(edge.from.as_str())? else {
                return None;
            };
            let NodeData::Evidence { span, quote } = nodes.get(edge.to.as_str())? else {
                return None;
            };
            (anchor.end <= span.start
                && span_contains(block, span)
                && source.get(span.clone()) == Some(quote)
                && statement.trim() == quote.trim())
            .then_some(((span.start, span.end), edge.to.as_str()))
        })
        .collect();
    let mut end = anchor.end;
    let mut accepted = 0;
    let mut blocked = false;
    candidates
        .iter()
        .map(|(&(start, stop), id)| {
            let reason = if ambiguous {
                "competing_declaration_in_paragraph"
            } else if blocked {
                "after_excluded_passage"
            } else if start < end
                || candidates
                    .range((Excluded((start, stop)), Unbounded))
                    .next()
                    .is_some_and(|((next_start, _), _)| *next_start < stop)
            {
                "overlapping_staged_passages"
            } else if !source[end..start].trim().is_empty() {
                "gap_without_contiguous_staged_prose"
            } else if disallowed.contains(id) {
                "illustrative_or_historical_assertion"
            } else if message_names
                .iter()
                .any(|name| contains_token(&source[start..stop], name))
            {
                "additional_message_mention"
            } else if stop - anchor.end > MAX_CONTINUATION_BYTES || accepted == MAX_PASSAGES {
                "continuation_budget"
            } else {
                end = stop;
                accepted += 1;
                "contiguous_staged_prose"
            };
            let passage = Passage {
                span: start..stop,
                reason,
            };
            blocked |= !passage.selected();
            passage
        })
        .collect()
}
