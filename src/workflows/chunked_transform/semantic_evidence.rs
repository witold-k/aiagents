// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Original evidence fragments and explicit natural-language qualifications.

use std::{fmt::Write, ops::Range};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::value::RawValue;

use super::entity_registry::DeclarationId;
use crate::utils::stringutils::{overlapping_match_offsets, strip_code_fences};

pub(super) const QUALIFICATION_PROMPT: &str = r#"Inspect the operative passages and table cells for restrictions before assigning the verdict. Include a "qualifications" array. Use [] only if there are no material restrictions. A descriptive field, parenthetical, or distinct cell can specify when an item exists, applies, or may be used, including when the fact is a definition or an attribute relationship. For every material restriction or change to meaning include {"kind":"condition","interpretation":"plain-language meaning as it applies to the claim","fragment":0,"quote":"exact original source substring"}. The allowed kinds are condition, precondition, exception, negation, modality, applicability, temporal, dependency, measurement_unit, and value_range. Use measurement_unit or value_range only for a unit or numerical bound that restricts the claim. Cite and interpret each restriction even when the claim already states it or quotes it as part of a description. A quotation by itself does not record the semantic qualification. Use null for interpretation if the qualifier is clear in the source but its meaning or attachment is uncertain. An omitted or unresolved material qualifier means the claim is not fully supported. Do not write executable rules."#;

/// Accept a single reply object or an unambiguous one-object array wrapper.
/// Parse the inner raw value directly so duplicate keys still fail validation.
pub(super) fn parse_review<T: DeserializeOwned>(answer: &str) -> serde_json::Result<T> {
    let raw = answer.trim();
    let parse = |json: &str| {
        serde_json::from_str(json).or_else(|original_error| {
            let [object] =
                serde_json::from_str::<[&RawValue; 1]>(json).map_err(|_| original_error)?;
            serde_json::from_str(object.get())
        })
    };
    parse(raw).or_else(|error| {
        let Some((language, body)) = raw
            .strip_prefix("```")
            .and_then(|rest| rest.split_once('\n'))
        else {
            return Err(error);
        };
        if !(language.trim().is_empty() || language.trim().eq_ignore_ascii_case("json"))
            || body.matches("```").count() > usize::from(body.ends_with("```"))
        {
            return Err(error);
        }
        parse(&strip_code_fences(raw))
    })
}

pub(super) const LEGACY_FACT_REVIEW_CONTRACT: &str = r#"First classify the source role. Use current_rule for operative behavior, definition for an explicit technical definition or specification, or component_contract for an operative component contract. Use historical for revision history, legal for licensing and liability, administrative for governance or intended audience, illustrative for worked examples or sample captions, informative for background explanation, fragment for incomplete text, and ambiguous if unclear. Rights to use reference source code are legal material. An example can show valid behavior without defining a technical requirement. Only operative roles can support technical publication.
Return a semantics object with verdict and qualifications. Use verdict fully_supported, partially_supported, unsupported, contradicted, ambiguous, or insufficient_evidence.
Inspect original clauses and table cells for each condition, precondition, exception, negation, modality, applicability, temporal restriction, dependency, measurement_unit, value_range or value_type. Check trigger, termination, restoration and availability clauses. For every material restriction give {"kind":"condition","fragment":0,"quote":"exact original substring","interpretation":"how the restriction qualifies the claim"}. Include restrictions even when the claim already spells them out. Use an empty qualifications array only after verifying that there are no material restrictions. Use qualifications:null if qualification analysis is unresolved. Use partially_supported if the claim omits a restriction or the required restrictions cannot all be recorded. Fully_supported requires a complete claim and complete typed qualifications.
If the primary proof, declarations and cited qualifications need extra original proof, include an evidence array of {"role":"operative","fragment":0,"quote":"exact original substring"}. Otherwise omit evidence. Other roles for extra proof are definition, section_context, relationship, condition, exception and qualification. Cite separate fragments separately."#;

pub(super) const QUALIFICATION_REVIEW: &str = r#"Read the entire operative excerpt, including all table cells. For conditions, exceptions, negation, modality, limits, units, types, or scope that change the claim's meaning, supply qualifications as an array of {"kind":"condition","fragment":0,"quote":"exact substring","interpretation":"plain-language restriction"}. Use kind condition, precondition, exception, negation, modality, applicability, temporal, dependency, measurement_unit, value_range or value_type. Include restrictions already stated in the claim. Check when the property exists or is available, and what starts or ends a rule. Use qualifications:"none" only after checking that no material restrictions apply. Use "source_only" if restrictions are retained in the statement but cannot be typed, or null if uncertain. Never use an empty array."#;

pub(super) const FACT_REVIEW_CONTRACT: &str = r#"Assess the claim at the level of detail it states. A label paired with a meaning can establish a complete definition without explaining the behavior behind it. Use the actual function of the excerpt to classify its role: current_rule, definition, component_contract, informative, illustrative, historical, administrative, legal, fragment, or ambiguous. Rights and permissions to use software, copyrights and disclaimers are legal material. An example illustrates; a revision entry documents history. A true statement from either may lack current technical authority.
Return semantics with verdict (fully_supported, partially_supported, unsupported, contradicted, ambiguous, or insufficient_evidence) and qualifications. Assess factual support independently of role and applicability. Use partially_supported if the claim omits a restriction or changes its meaning. The first numbered original fragment is already bound as primary evidence. Only if other fragments are needed, add semantics.evidence as an array of {"role":"definition","fragment":1,"quote":"exact substring"}. Other roles are operative, section_context, relationship, condition, exception and qualification. Cite separate fragments separately."#;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum QualificationCompleteness {
    VerifiedAbsence,
    VerifiedExplicit,
    Incomplete,
    SourceOnly,
    Unresolved,
    /// Schema 34 reviews may predate the explicit completeness assessment.
    #[default]
    Unassessed,
}

impl QualificationCompleteness {
    pub(super) fn is_unassessed(&self) -> bool {
        *self == Self::Unassessed
    }

    pub(super) fn complete(self, qualifications: &[SemanticQualification]) -> bool {
        match self {
            Self::VerifiedAbsence => qualifications.is_empty(),
            Self::VerifiedExplicit => {
                !qualifications.is_empty() && qualifications_supported(qualifications)
            }
            Self::Unassessed => qualifications_supported(qualifications),
            Self::Incomplete | Self::SourceOnly | Self::Unresolved => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum SemanticVerdict {
    FullySupported,
    PartiallySupported,
    Unsupported,
    Contradicted,
    Ambiguous,
    InsufficientEvidence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum EvidenceRole {
    Declaration,
    Operative,
    Condition,
    Exception,
    Qualification,
    SectionContext,
    Definition,
    Relationship,
    Occurrence,
    Mention,
    TableRow,
    TableCell,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct EvidenceSpan {
    pub span: Range<usize>,
    pub quote: String,
    pub role: EvidenceRole,
    pub declaration: Option<DeclarationId>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Citation {
    fragment: usize,
    quote: String,
    pub role: EvidenceRole,
}

impl Citation {
    pub(super) fn bind(self, fragments: &[Range<usize>], source: &str) -> Option<EvidenceSpan> {
        bind_quote(
            self.fragment,
            self.quote,
            self.role,
            fragments,
            source,
            false,
        )
    }
}

fn bind_quote(
    fragment: usize,
    quote: String,
    role: EvidenceRole,
    fragments: &[Range<usize>],
    source: &str,
    recover_fragment: bool,
) -> Option<EvidenceSpan> {
    if quote.trim().is_empty() {
        return None;
    }
    let quote_text = quote.as_str();
    let offsets = |fragment: &Range<usize>| {
        let start = fragment.start;
        source
            .get(fragment.clone())
            .into_iter()
            .flat_map(move |excerpt| {
                overlapping_match_offsets(excerpt, quote_text).map(move |offset| start + offset)
            })
    };
    let direct = fragments.get(fragment).and_then(|fragment| {
        let mut matches = offsets(fragment);
        let start = matches.next()?;
        matches.next().is_none().then_some(start)
    });
    let offset = direct.or_else(|| {
        if !recover_fragment {
            return None;
        }
        let mut matches = fragments.iter().flat_map(offsets);
        let first = matches.next()?;
        matches.all(|start| start == first).then_some(first)
    })?;
    let span = offset..offset + quote.len();
    Some(EvidenceSpan {
        span,
        quote,
        role,
        declaration: None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum QualificationKind {
    Condition,
    Precondition,
    Exception,
    Negation,
    Modality,
    Applicability,
    Temporal,
    Dependency,
    #[serde(alias = "unit")]
    MeasurementUnit,
    #[serde(alias = "range")]
    ValueRange,
    ValueType,
}

impl QualificationKind {
    fn evidence_role(self) -> EvidenceRole {
        match self {
            Self::Condition | Self::Precondition => EvidenceRole::Condition,
            Self::Exception => EvidenceRole::Exception,
            _ => EvidenceRole::Qualification,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum QualificationStatus {
    Supported,
    Unresolved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct SemanticQualification {
    pub kind: QualificationKind,
    pub interpretation: Option<String>,
    pub status: QualificationStatus,
    pub evidence: EvidenceSpan,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProposedQualification {
    kind: String,
    interpretation: Option<String>,
    fragment: usize,
    quote: String,
}

/// Preserve ungrounded interpretations only in the model answer. A bound
/// qualification always has one unique original quotation.
fn bind_qualifications_in_context(
    proposed: Vec<ProposedQualification>,
    fragments: &[Range<usize>],
    source: &str,
    verdict: SemanticVerdict,
    recover_fragment: bool,
) -> Option<Vec<SemanticQualification>> {
    if proposed.len() > 12 {
        return None;
    }
    let mut qualifications = Vec::new();
    for proposal in proposed {
        let kind = match (recover_fragment, proposal.kind.as_str()) {
            (true, "data_type") => QualificationKind::ValueType,
            (true, "unit_specification" | "unit_definition") => QualificationKind::MeasurementUnit,
            (false, "value_type") => return None,
            _ => serde_json::from_value(serde_json::Value::String(proposal.kind)).ok()?,
        };
        let interpretation = proposal.interpretation;
        if interpretation.as_ref().is_some_and(|text| {
            text.trim().is_empty() || text.len() > 1024 || text.chars().any(char::is_control)
        }) {
            return None;
        }
        let status = if verdict == SemanticVerdict::FullySupported && interpretation.is_some() {
            QualificationStatus::Supported
        } else {
            QualificationStatus::Unresolved
        };
        let qualification = SemanticQualification {
            kind,
            interpretation,
            status,
            evidence: bind_quote(
                proposal.fragment,
                proposal.quote,
                kind.evidence_role(),
                fragments,
                source,
                recover_fragment,
            )?,
        };
        if !qualifications.contains(&qualification) {
            qualifications.push(qualification);
        }
    }
    Some(qualifications)
}

pub(super) fn qualifications_supported(qualifications: &[SemanticQualification]) -> bool {
    qualifications.iter().all(|qualification| {
        qualification.status == QualificationStatus::Supported
            && qualification.interpretation.as_ref().is_some_and(|text| {
                !text.trim().is_empty() && text.len() <= 1024 && !text.chars().any(char::is_control)
            })
    })
}

pub(super) fn append_fragments(
    context: &mut String,
    fragments: &[Range<usize>],
    source: &str,
) -> Option<()> {
    for (index, span) in fragments.iter().enumerate() {
        writeln!(
            context,
            "Fragment {index}, original bytes {span:?}:\n{}",
            source.get(span.clone())?
        )
        .ok()?;
    }
    Some(())
}

pub(super) const ASSESSMENT_PROMPT: &str = r#"Include a "semantics" object with verdict, qualifications, and evidence. Use one verdict from fully_supported, partially_supported, unsupported, contradicted, ambiguous, insufficient_evidence. Apply the qualification instructions inside that object. The evidence array lists any additional fragments necessary for the decision with keys fragment, quote and role. Use role operative, definition, section_context or relationship. Use [] if the primary proof and declarations suffice. Keep disconnected quotations separate. Any required condition, exception, negation, modality or scope omitted from the claim precludes fully_supported."#;

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(super) enum ProposedQualifications {
    Entries(Vec<ProposedQualification>),
    Finding(QualificationFinding),
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum QualificationFinding {
    None,
    SourceOnly,
    Incomplete,
}

pub(super) fn qualification_completeness(
    finding: QualificationCompleteness,
    qualifications: &[SemanticQualification],
    evidence: &[EvidenceSpan],
) -> QualificationCompleteness {
    let untyped_restriction = evidence.iter().any(|proof| {
        matches!(
            proof.role,
            EvidenceRole::Condition | EvidenceRole::Exception | EvidenceRole::Qualification
        ) && !qualifications.iter().any(|qualification| {
            let qualified = &qualification.evidence;
            proof.role == qualified.role
                && qualified.span.start <= proof.span.start
                && proof.span.end <= qualified.span.end
        })
    });
    if untyped_restriction && finding != QualificationCompleteness::SourceOnly
        || (matches!(
            finding,
            QualificationCompleteness::VerifiedAbsence
                | QualificationCompleteness::VerifiedExplicit
        ) && !finding.complete(qualifications))
    {
        QualificationCompleteness::Incomplete
    } else {
        finding
    }
}

impl ProposedQualifications {
    pub(super) fn bind(
        self,
        fragments: &[Range<usize>],
        source: &str,
        verdict: SemanticVerdict,
        recover_fragment: bool,
    ) -> Option<(Vec<SemanticQualification>, QualificationCompleteness)> {
        use QualificationCompleteness as Completeness;
        let (qualifications, completeness) = match self {
            Self::Finding(QualificationFinding::None) => {
                (Vec::new(), Completeness::VerifiedAbsence)
            }
            Self::Finding(QualificationFinding::SourceOnly) => {
                (Vec::new(), Completeness::SourceOnly)
            }
            Self::Finding(QualificationFinding::Incomplete) => {
                (Vec::new(), Completeness::Incomplete)
            }
            Self::Entries(entries) => {
                let bound = bind_qualifications_in_context(
                    entries,
                    fragments,
                    source,
                    verdict,
                    recover_fragment,
                )?;
                let completeness = if !bound.is_empty() && qualifications_supported(&bound) {
                    Completeness::VerifiedExplicit
                } else {
                    Completeness::Unresolved
                };
                (bound, completeness)
            }
        };
        Some((qualifications, completeness))
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AssessmentResponse {
    verdict: SemanticVerdict,
    qualifications: Option<ProposedQualifications>,
    evidence: Option<Vec<Citation>>,
    #[serde(default)]
    qualification_completeness: QualificationCompleteness,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct SemanticAssessment {
    pub verdict: SemanticVerdict,
    pub qualifications: Vec<SemanticQualification>,
    pub evidence: Vec<EvidenceSpan>,
    #[serde(
        default,
        skip_serializing_if = "QualificationCompleteness::is_unassessed"
    )]
    pub qualification_completeness: QualificationCompleteness,
}

impl AssessmentResponse {
    pub(super) fn with_extra_evidence(mut self, evidence: Option<Vec<Citation>>) -> Option<Self> {
        if evidence.is_some() {
            if self.evidence.is_some() {
                return None;
            }
            self.evidence = evidence;
        }
        Some(self)
    }

    pub(super) fn bind(
        self,
        fragments: &[Range<usize>],
        source: &str,
    ) -> Option<SemanticAssessment> {
        if self
            .evidence
            .as_ref()
            .is_some_and(|evidence| evidence.len() > 12)
        {
            return None;
        }
        let verdict = self.verdict;
        let legacy_list = matches!(
            &self.qualifications,
            Some(ProposedQualifications::Entries(_))
        );
        let (qualifications, mut completeness) = match self.qualifications {
            Some(proposed) => proposed.bind(fragments, source, verdict, true)?,
            None => (Vec::new(), QualificationCompleteness::Unresolved),
        };
        if legacy_list && self.qualification_completeness != QualificationCompleteness::Unassessed {
            completeness = self.qualification_completeness;
        }
        let mut evidence = Vec::new();
        for citation in self.evidence.into_iter().flatten() {
            if !matches!(
                citation.role,
                EvidenceRole::Operative
                    | EvidenceRole::Definition
                    | EvidenceRole::SectionContext
                    | EvidenceRole::Relationship
                    | EvidenceRole::Condition
                    | EvidenceRole::Exception
                    | EvidenceRole::Qualification
            ) {
                return None;
            }
            evidence.push(bind_quote(
                citation.fragment,
                citation.quote,
                citation.role,
                fragments,
                source,
                true,
            )?);
        }
        completeness = qualification_completeness(completeness, &qualifications, &evidence);
        Some(SemanticAssessment {
            verdict,
            qualifications,
            evidence,
            qualification_completeness: completeness,
        })
    }
}

impl SemanticAssessment {
    pub(super) fn validates_source(&self, source: &str) -> bool {
        self.evidence
            .iter()
            .chain(
                self.qualifications
                    .iter()
                    .map(|qualification| &qualification.evidence),
            )
            .all(|proof| {
                !proof.quote.trim().is_empty()
                    && source.get(proof.span.clone()) == Some(proof.quote.as_str())
            })
            && qualification_completeness(
                self.qualification_completeness,
                &self.qualifications,
                &self.evidence,
            ) == self.qualification_completeness
    }

    pub(super) fn effective_verdict(&self) -> SemanticVerdict {
        if self.verdict == SemanticVerdict::FullySupported
            && !self
                .qualification_completeness
                .complete(&self.qualifications)
        {
            SemanticVerdict::PartiallySupported
        } else {
            self.verdict
        }
    }

    pub(super) fn supports_claim(&self) -> bool {
        self.effective_verdict() == SemanticVerdict::FullySupported
    }
}

#[cfg(test)]
#[path = "../../../tests/workflows/semantic_evidence_test.rs"]
mod tests;
