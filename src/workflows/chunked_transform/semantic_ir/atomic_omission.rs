// SPDX-License-Identifier: Apache-2.0

//! One diagnostic handoff into the ordinary named-omission validator.

use super::{NodeData, Record, SemanticIr};
use crate::workflows::{
    chunked_transform::{
        CURRENT_ENTITY_SCOPE_REVIEW, FactReviewResponse, OriginalSourceSpan,
        assertion_staging::{AssertionCandidate, AssertionScope},
        entity_registry::{
            EntityId, EntityLocator, EntityRegistry, RegistrySource, TableDeclaration,
        },
        scope_resolution::{AssertionTarget, resolve_assertion_targets},
        semantic_evidence::{self, QualificationKind, parse_review},
    },
    message_semantics::{Fact, Finding, PayloadDirection},
};
use serde_json::{Value, json};
use simplelexer::tablelexer::{DocumentAnalysis, normalize_table_text};
use std::{collections::BTreeMap, ops::Range};

pub struct OmissionReview<'a> {
    source: &'a str,
    ir: SemanticIr,
    candidate: AssertionCandidate,
    declaration: TableDeclaration,
    record_id: String,
    record: Record,
    fragments: Vec<Range<usize>>,
    proposed_qualifiers: BTreeMap<&'static str, String>,
}

pub struct OmissionAdmission {
    pub ir: Value,
    pub record_id: String,
    pub report: Value,
}

impl<'a> OmissionReview<'a> {
    /// Select an existing typed omission definition by the live value and
    /// exact clause. The independent catalogue reconstructs the field binding
    /// from original evidence. No evaluation reference enters this adapter.
    pub fn from_staged(source: &'a str, ir: Value, attempt: &Value) -> Result<Self, String> {
        if !matches!(
            attempt["status"].as_str(),
            Some("witnessed_with_entity_locator" | "witnessed_without_entity_locator")
        ) {
            return Err("The live proposal has no exact staged assertion".into());
        }
        if attempt["property"] != "field.default" {
            return Err("The live property does not claim a field default".into());
        }
        let value = attempt["value"]
            .as_str()
            .ok_or("The live default is not an explicit spelling")?;
        if attempt["direction"]
            .as_str()
            .is_some_and(|direction| !matches!(direction, "outgoing" | "sender"))
        {
            return Err("The live proposal does not claim an outgoing default".into());
        }
        let candidate: AssertionCandidate = serde_json::from_value(attempt["staged"][0].clone())
            .map_err(|error| error.to_string())?;
        let [fact] = candidate.facts.as_slice() else {
            return Err("Expected one staged property".into());
        };
        if fact.source_locator_ambiguous
            || fact.entity.invalid
            || fact.entity.invalid_reference
            || fact.entity.declaration.is_some()
        {
            return Err("Invalid or conflicting staged owner evidence".into());
        }
        let (primary_start, primary_quote) = fact
            .source_byte_offset
            .zip(fact.evidence_quote.as_deref())
            .ok_or("Missing staged primary source segment")?;
        let primary_end = primary_start
            .checked_add(primary_quote.len())
            .ok_or("Invalid staged primary source segment")?;
        if source.get(primary_start..primary_end) != Some(primary_quote) {
            return Err("The staged primary segment differs from the original source bytes".into());
        }
        let witnesses = attempt["witnesses"]
            .as_array()
            .ok_or("Missing original live witnesses")?;
        let mut spans = Vec::new();
        for witness in witnesses {
            let span: Range<usize> = serde_json::from_value(witness["span"].clone())
                .map_err(|error| error.to_string())?;
            let quote = witness["quote"]
                .as_str()
                .ok_or("Missing live witness quote")?;
            if quote.is_empty() || source.get(span.clone()) != Some(quote) {
                return Err("The live witness differs from the original source bytes".into());
            }
            if witness["role"] == "operative"
                && primary_start <= span.start
                && span.end <= primary_end
                && quote.contains(value)
                && attempt["condition"]
                    .as_str()
                    .is_none_or(|condition| quote.contains(condition))
            {
                spans.push(span);
            }
        }
        if spans.is_empty() {
            return Err(
                "The live value and proposed condition lack an exact operative witness".into(),
            );
        }

        let ir: SemanticIr = serde_json::from_value(ir).map_err(|error| error.to_string())?;
        ir.validate_graph(source, None)?;
        let index = super::message_projection::project(&ir.graph);
        let catalogue = super::message_catalogue::Catalogue::from_graph(&ir.graph);
        let evidence: BTreeMap<_, _> = ir
            .graph
            .nodes
            .iter()
            .filter_map(|node| match &node.data {
                NodeData::Evidence { span, .. } => Some((node.id.as_str(), span)),
                _ => None,
            })
            .collect();
        let mut matches = Vec::new();
        for (entity, projection) in &index {
            let Some(declarations) = projection.resolved_declarations() else {
                continue;
            };
            let subject = format!("message_semantic:{entity}");
            if !matches!(
                ir.message_semantics.get(&subject).map(|r| &r.finding),
                Some(Finding::Structural {
                    fact: Fact::Subject {
                        direction: PayloadDirection::Outgoing,
                        ..
                    }
                })
            ) {
                continue;
            }
            for (record_id, record) in
                catalogue.named_source_records(projection, &subject, &ir.message_semantics)
            {
                if !matches!(&record.finding, Finding::Structural { fact: Fact::NamedOmissionDefault { spelling, .. } } if spelling == value)
                {
                    continue;
                }
                let containing = record
                    .evidence
                    .iter()
                    .filter_map(|id| evidence.get(id.as_str()).copied())
                    .find_map(|cell| {
                        spans
                            .iter()
                            .find(|span| cell.start <= span.start && span.end <= cell.end)
                    });
                let Some(proof) = containing else { continue };
                for id in declarations {
                    let Some(NodeData::Declaration {
                        alternatives,
                        identity_conflict: false,
                        category_disagreement: false,
                    }) = ir
                        .graph
                        .nodes
                        .iter()
                        .find(|node| &node.id == id)
                        .map(|node| &node.data)
                    else {
                        continue;
                    };
                    let [alternative] = alternatives.as_slice() else {
                        continue;
                    };
                    if !alternative.origin.is_reviewed_catalogue() {
                        continue;
                    }
                    let name = *evidence
                        .get(alternative.name_evidence.as_str())
                        .ok_or("Missing owner name evidence")?;
                    let row = (*evidence
                        .get(alternative.declaration_evidence.as_str())
                        .ok_or("Missing owner row evidence")?)
                    .clone();
                    let declaration = TableDeclaration {
                        row,
                        name: EntityLocator {
                            name: alternative.name.clone(),
                            offset: name.start,
                        },
                        category: alternative.category.clone(),
                        operative_row_review: false,
                    };
                    let mut fragments = vec![proof.clone(), declaration.row.clone()];
                    for span in record
                        .evidence
                        .iter()
                        .filter_map(|id| evidence.get(id.as_str()).copied())
                    {
                        if !fragments.contains(span) {
                            fragments.push(span.clone());
                        }
                    }
                    matches.push((record_id.clone(), record.clone(), declaration, fragments));
                }
            }
        }
        let [(record_id, _, declaration, _)] = matches.as_slice() else {
            return Err("Expected one independently source-bound named omission matching the live value and quote".into());
        };
        if ir.message_semantics.contains_key(record_id) {
            return Err("The typed omission property is already present in the input IR".into());
        }
        if fact
            .entity
            .owners
            .iter()
            .any(|owner| owner != &declaration.name)
        {
            return Err("The live owner conflicts with the original declaration".into());
        }
        let (record_id, record, declaration, fragments) = matches.pop().unwrap();
        let proposed_qualifiers = ["condition", "direction", "modality"]
            .into_iter()
            .filter_map(|field| Some((field, attempt[field].as_str()?.to_owned())))
            .collect();
        Ok(Self {
            source,
            ir,
            candidate,
            declaration,
            record_id,
            record,
            fragments,
            proposed_qualifiers,
        })
    }

    pub fn request(&self, model: &str, seed: u64) -> Result<Value, String> {
        let prompt = format!(
            "{CURRENT_ENTITY_SCOPE_REVIEW} {} {} Verify the outgoing subject, exact named field and omission condition against the declaration, binding and operative clause. Reject a receiver tolerance, a default for another field, a wrong value or a conflicting condition.",
            semantic_evidence::FACT_REVIEW_CONTRACT,
            semantic_evidence::QUALIFICATION_REVIEW
        );
        let qualifiers = if self.proposed_qualifiers.is_empty() {
            String::new()
        } else {
            format!(
                "Proposed qualifier metadata\n{}\n\n",
                json!(self.proposed_qualifiers)
            )
        };
        let mut context = format!(
            "Live claim\n{}\n\n{qualifiers}Proposed typed outgoing omission\n{}\n\nProposed owner\n{}\n\nNumbered original evidence\n",
            self.candidate.facts[0].statement,
            json!(self.record.finding),
            self.declaration.name.name
        );
        semantic_evidence::append_fragments(&mut context, &self.fragments, self.source)
            .ok_or("Invalid original review fragment")?;
        Ok(
            json!({"model":model,"temperature":0,"seed":seed,"max_tokens":1024,
            "messages":[{"role":"system","content":prompt},{"role":"user","content":context}]}),
        )
    }

    pub fn admit(mut self, answer: &str) -> Result<OmissionAdmission, String> {
        let response: FactReviewResponse =
            parse_review(answer).map_err(|error| error.to_string())?;
        let owner = EntityId(self.declaration.name.offset);
        let target = AssertionTarget::Entity(vec![owner]);
        let proof = &self.fragments[0];
        let original = OriginalSourceSpan {
            start_byte: proof.start,
            end_byte: proof.end,
            line: 1 + self.source.as_bytes()[..proof.start]
                .iter()
                .filter(|&&byte| byte == b'\n')
                .count(),
        };
        let scope = response.scope(&target, original);
        if !scope.supports(&target)
            || response.evidence_quote.as_ref().is_some_and(|quote| {
                quote.trim().is_empty() || !self.source[proof.clone()].contains(quote)
            })
        {
            return Err(
                "Independent review did not support the original owner and operative evidence"
                    .into(),
            );
        }
        let assessment = response
            .assessment()
            .and_then(|assessment| assessment.bind(&self.fragments, self.source))
            .ok_or("Invalid independent review evidence")?;
        if !assessment.supports_claim()
            || !assessment.qualifications.iter().any(|qualifier| {
                matches!(
                    qualifier.kind,
                    QualificationKind::Condition | QualificationKind::Precondition
                ) && proof.start <= qualifier.evidence.span.start
                    && qualifier.evidence.span.end <= proof.end
            })
        {
            return Err("Independent review did not confirm the typed omission condition".into());
        }

        let analysis = DocumentAnalysis::parse(self.source);
        let normalized = normalize_table_text(self.source);
        let registry_source = RegistrySource {
            analysis: &analysis,
            normalized: &normalized,
            pre_normalized: self.source,
        };
        let mut registry = EntityRegistry::default();
        registry.register_original_table_messages(
            std::slice::from_ref(&self.declaration),
            &registry_source,
        )?;
        if !registry.entities.contains_key(&owner) {
            return Err("The reviewed original owner is unavailable".into());
        }
        // The extracted applicability remains part of the receipt. This separate
        // candidate is reconciled using the independently reviewed attachment.
        let extracted_scope = self.candidate.scope;
        self.candidate.scope = AssertionScope::Entity;
        self.candidate.id = "window-0-candidate-0".into();
        let reviews = BTreeMap::from([((self.candidate.id.as_str(), 0), vec![owner])]);
        let (groups, unresolved) = resolve_assertion_targets(
            std::slice::from_ref(&self.candidate),
            &[self.source],
            &[0],
            &registry,
            &reviews,
            |_, _| None,
        );
        if !unresolved.is_empty()
            || groups.len() != 1
            || groups.get(&target).map(Vec::len) != Some(1)
        {
            return Err("Ordinary scope resolution did not retain the reviewed entity".into());
        }

        let report = json!({"live_statement":self.candidate.facts[0].statement,
            "live_qualifiers":self.proposed_qualifiers,
            "extracted_scope":extracted_scope,"reviewed_scope":scope,
            "owner":self.declaration.name,"declaration":self.declaration.row,"live_witness":proof,
            "semantic_assessment":assessment,"typed_record":self.record});
        self.ir
            .message_semantics
            .insert(self.record_id.clone(), self.record);
        self.ir.validate_graph(self.source, None)?;
        let ir = serde_json::to_value(self.ir).map_err(|error| error.to_string())?;
        Ok(OmissionAdmission {
            ir,
            record_id: self.record_id,
            report,
        })
    }
}
