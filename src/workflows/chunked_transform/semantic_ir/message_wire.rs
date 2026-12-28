// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Source-bound interpretations for ordinary first-field-discriminated text messages.

use super::*;
use crate::{
    utils::stringutils::{split_period_clauses, strip_code_fences},
    workflows::message_semantics::{
        CommentBody, Fact, Finding, IntegerSyntax, MessageDirection, PositiveInterval,
        ShortMessage, TextBodyLayout, TextMessageBehavior, TrailingFields,
    },
};

pub(super) const SYNTAX_TARGET: &str = "wire:document";
pub(super) const SYNTAX_RECORD: &str = "message_semantic:document_text_wire";
pub(super) const CODEC_PREFIX: &str = "wire:codec:";
pub(super) const PERIODIC_RELATION_SUFFIX: &str = ":relationship:controls_period_of";
const REPORTING_INTERVAL_CLAUSE: &str = "The reporting interval of this message";

/// Recover bindings that need only the source and facts already admitted to the IR.
pub(super) fn source_codec_reviews(
    ir: &SemanticIr,
    source: &str,
) -> BTreeMap<String, FormalizationReview> {
    if !matches!(
        message_wire_rust::fact(ir, SYNTAX_RECORD),
        Some(Fact::TextWireSyntax {
            layout: Some(TextBodyLayout::SelectorThenDelimitedFields),
            ..
        })
    ) {
        return BTreeMap::new();
    }
    ir.message_index
        .iter()
        .flatten()
        .filter_map(|(entity, _)| {
            let target = format!("{CODEC_PREFIX}{entity}");
            let record = record_id(&target);
            if ir.message_semantics.contains_key(&record) {
                return None;
            }
            let subject = message_formalization::subject(entity);
            message_wire_rust::fact(ir, &format!("{subject}:operative"))?;
            let offer = Offer::new(ir, source, &target)?;
            let derived = offer.derived_codec_record()?;
            Some((
                target,
                FormalizationReview {
                    position_reviews: Vec::new(),
                    fingerprint: offer.fingerprint(),
                    records: BTreeMap::from([(record, derived)]),
                },
            ))
        })
        .collect()
}

pub(super) fn periodic_relationship(ir: &SemanticIr, wire: &str) -> Option<(String, Record)> {
    use crate::workflows::message_semantics::Relation;
    let rule = ir.message_semantics.get(wire)?;
    let Fact::TextWireMessage {
        message: from,
        behavior: TextMessageBehavior::PeriodicReport { report_entity, .. },
        ..
    } = rule.finding.supported_fact()?
    else {
        return None;
    };
    let to = message_formalization::subject(report_entity);
    if from == &to {
        return None;
    }
    let target = format!("{to}:operative");
    let target_definition = ir.message_semantics.get(&target)?;
    if !matches!(target_definition.finding.supported_fact(), Some(Fact::OperativeDefinition { message }) if message == &to)
    {
        return None;
    }
    let source = format!("{from}:operative");
    let evidence = rule
        .evidence
        .union(&target_definition.evidence)
        .cloned()
        .collect();
    Some((
        format!("{from}{PERIODIC_RELATION_SUFFIX}"),
        Record {
            evidence,
            requires: BTreeSet::from([wire.into(), from.clone(), to.clone(), source, target]),
            finding: Finding::Structural {
                fact: Fact::Relationship {
                    from: from.clone(),
                    to,
                    relation: Relation::ControlsPeriodOf,
                },
            },
        },
    ))
}

/// Recover explicit same-document references between unambiguous operative
/// occurrences, including relationships that impose no wire constraint.
pub(super) fn source_relationships(ir: &SemanticIr) -> BTreeMap<String, Record> {
    use crate::workflows::message_semantics::Relation;
    let Some(index) = ir.message_index.as_ref() else {
        return BTreeMap::new();
    };
    let catalogue = message_catalogue::Catalogue::from_graph(&ir.graph);
    let declarations: BTreeMap<_, _> = ir
        .graph
        .nodes
        .iter()
        .filter_map(|node| match &node.data {
            NodeData::Declaration { alternatives, .. } => Some((node.id.as_str(), alternatives)),
            _ => None,
        })
        .collect();
    let mut identities = BTreeMap::<_, BTreeSet<_>>::new();
    let mut eligible = BTreeMap::new();
    for (entity, entry) in index {
        let subject = message_formalization::subject(entity);
        let definition = format!("{subject}:operative");
        if catalogue.authority_gap(entry).is_some()
            || entry.resolved_declarations().is_none()
            || !matches!(message_wire_rust::fact(ir, &definition), Some(Fact::OperativeDefinition { message }) if message == &subject)
        {
            continue;
        }
        let names = entry
            .declarations
            .iter()
            .filter_map(|id| declarations.get(id.as_str()))
            .flat_map(|alternatives| alternatives.iter())
            .filter(|alternative| {
                ir.message_semantics[&definition]
                    .evidence
                    .contains(&alternative.declaration_evidence)
            })
            .map(|alternative| alternative.name.as_str())
            .collect::<BTreeSet<_>>();
        let mut names = names.into_iter();
        if let Some(name) = names.next().filter(|_| names.next().is_none()) {
            identities.entry(name).or_default().insert(entity);
            eligible.insert(entity, (definition, subject, name));
        }
    }
    let mut derived = BTreeMap::<_, Record>::new();
    for (entity, (definition, subject, name)) in &eligible {
        let entry = &index[*entity];
        for (span, quote) in catalogue.payload_quotes(entry) {
            let clauses =
                split_period_clauses(quote, REPORTING_INTERVAL_CLAUSE).take_while(|clause| {
                    let lower = clause.to_ascii_lowercase();
                    ![
                        "example:",
                        "for example,",
                        "worked example:",
                        "illustration:",
                    ]
                    .iter()
                    .any(|marker| lower.starts_with(marker))
                });
            let references = clauses.filter_map(|clause| {
                Some(match immediate_response_clause(clause) {
                    Some((request, response)) if request == *name => {
                        (response, Relation::RespondsImmediatelyTo, false, None)
                    }
                    _ => match configuration_match_clause(clause) {
                        Some(target) => (target, Relation::UsesConfigurationOf, true, None),
                        None => match reporting_period_controller(clause) {
                            Some((controller, field)) => {
                                (controller, Relation::ControlsPeriodOf, false, Some(field))
                            }
                            None => return None,
                        },
                    },
                })
            });
            let direct_period = local_report_period_controller(quote)
                .map(|peer| (peer, Relation::ControlsPeriodOf, false, None));
            for (peer, kind, outgoing, field) in references.chain(direct_period) {
                let Some(peer_entity) = identities
                    .get(peer)
                    .and_then(|entities| entities.first().filter(|_| entities.len() == 1))
                    .filter(|peer_entity| *peer_entity != entity)
                else {
                    continue;
                };
                let (peer_definition, peer_subject, _) = &eligible[peer_entity];
                let (from, to, target) = if outgoing {
                    (subject, peer_subject, peer_entity)
                } else {
                    (peer_subject, subject, entity)
                };
                let mut field_evidence = Vec::new();
                let suffix = match kind {
                    Relation::UsesConfigurationOf => "uses_configuration_of",
                    Relation::RespondsImmediatelyTo => "responds_immediately_to",
                    Relation::ControlsPeriodOf => {
                        if let Some(field) = field {
                            let mut slots = catalogue.named_witnesses(&index[*peer_entity]);
                            let Some(witnesses) = slots.remove(field) else {
                                continue;
                            };
                            field_evidence.extend(witnesses.into_iter().map(evidence_id));
                        }
                        if let Some((_, relationship)) =
                            periodic_relationship(ir, &format!("{from}:text_wire"))
                            && matches!(relationship.finding, Finding::Structural { fact: Fact::Relationship { to: existing, .. } } if &existing == to)
                        {
                            continue;
                        }
                        "controls_period_of"
                    }
                    _ => continue,
                };
                let key = format!("{from}:relationship:{suffix}:{target}");
                let evidence = ir.message_semantics[definition]
                    .evidence
                    .union(&ir.message_semantics[peer_definition].evidence)
                    .cloned()
                    .chain(std::iter::once(evidence_id(span)))
                    .chain(field_evidence)
                    .collect::<BTreeSet<_>>();
                let relation = derived.entry(key.clone()).or_insert_with(|| Record {
                    evidence: BTreeSet::new(),
                    requires: BTreeSet::from([
                        peer_definition.clone(),
                        peer_subject.clone(),
                        definition.clone(),
                        subject.clone(),
                    ]),
                    finding: Finding::Structural {
                        fact: Fact::Relationship {
                            from: from.clone(),
                            to: to.clone(),
                            relation: kind,
                        },
                    },
                });
                relation.evidence.extend(evidence);
                if let Some(field) = field
                    && identities.get(name).is_some_and(|ids| ids.len() == 1)
                    && let Some(witnesses) =
                        omission_witnesses(&catalogue, &index[*peer_entity], field, name)
                {
                    let mut record = relation.clone();
                    record.evidence.extend(witnesses);
                    record.requires.insert(key);
                    record.finding = Finding::Structural {
                        fact: Fact::SingleResponseOnOmission {
                            request: from.clone(),
                            key: field.into(),
                            response: to.clone(),
                        },
                    };
                    derived.insert(
                        format!("{from}:single_response_on_omission:{field}:{target}"),
                        record,
                    );
                }
            }
        }
    }
    let mut replies = BTreeMap::new();
    for record in derived.values() {
        if let Finding::Structural {
            fact:
                Fact::Relationship {
                    to,
                    relation: Relation::RespondsImmediatelyTo,
                    ..
                },
        } = &record.finding
        {
            *replies.entry(to.clone()).or_insert(0) += 1;
        }
    }
    derived.retain(|_, record| {
        !matches!(&record.finding,
            Finding::Structural { fact: Fact::Relationship { to, relation: Relation::RespondsImmediatelyTo, .. } } if replies[to] != 1
        )
    });
    derived
}

/// Require the named condition in the controller definition and an independent
/// description under that very key. A periodic report alone implies no reply count.
fn omission_witnesses(
    catalogue: &message_catalogue::Catalogue<'_>,
    controller: &MessageProjection,
    field: &str,
    report: &str,
) -> Option<[String; 2]> {
    let named = catalogue.named_witnesses(controller);
    let context = catalogue.named_contexts(controller, &named).remove(field)?;
    if context.binding_rows.len() != 1 {
        return None;
    }
    let mut definition = None;
    let mut continuation = None;
    for (span, text) in catalogue.payload_quotes(controller) {
        let local = context.cells.contains(span);
        let explicit = text.contains(&format!("({field}) is specified,"));
        let deictic = local && text.contains("If this parameter is omitted,");
        if !explicit && !deictic {
            continue;
        }
        let mut clauses = text.trim().trim_end_matches('.').rsplit(". ");
        let (condition, effect) = clauses.next()?.split_once(", ")?;
        if clauses.clone().any(|clause| {
            clause.split(|c: char| !c.is_alphabetic()).any(|word| {
                ["if", "when", "otherwise", "conditional"]
                    .iter()
                    .any(|qualifier| word.eq_ignore_ascii_case(qualifier))
            })
        }) {
            return None;
        }
        let actor = effect
            .strip_suffix(" will respond only once")
            .or_else(|| effect.strip_suffix(" will report back only once"))?;
        if !actor_label(actor)
            || text.split(|c: char| !c.is_alphabetic()).any(|w| {
                ["example", "illustration", "unless", "except", "previously"]
                    .iter()
                    .any(|v| w.eq_ignore_ascii_case(v))
            })
        {
            return None;
        }
        let previous = clauses.next()?;
        let (speaker, selector, slot) = if explicit {
            let label = condition
                .strip_prefix("If no ")?
                .strip_suffix(&format!(" ({field}) is specified"))?;
            if !actor_label(label) {
                return None;
            }
            let (speaker, selector) =
                previous.split_once(" will report back with information in the ")?;
            (speaker, selector, &mut definition)
        } else {
            if condition != "If this parameter is omitted" {
                return None;
            }
            let (described, rest) = previous.split_once(" are reported by ")?;
            if !actor_label(described.strip_prefix("These ")?) {
                return None;
            }
            let (speaker, selector) = rest.split_once(" with the ")?;
            (speaker, selector, &mut continuation)
        };
        if !speaker.eq_ignore_ascii_case(actor)
            || quoted_selector(selector.strip_suffix(" message")?)? != report
            || slot
                .replace((actor.to_ascii_lowercase(), evidence_id(span)))
                .is_some()
        {
            return None;
        }
    }
    let (a, first) = definition?;
    let (b, second) = continuation?;
    (a == b && first != second).then_some([first, second])
}

/// Bind "the period" only to an explicit periodic transmission of *this*
/// message in the immediately preceding sentence of the same owned cell.
fn local_report_period_controller(quote: &str) -> Option<&str> {
    let mut previous = "";
    for sentence in quote.split('.').map(str::trim) {
        let lower = sentence.to_ascii_lowercase();
        if lower.contains("example") || lower.contains("illustration") {
            break;
        }
        if let Some(rule) = sentence.strip_prefix("The period is set by the ")
            && let Some((peer, sender)) = rule.split_once(" command from the ")
            && actor_label(sender)
            && !peer.is_empty()
            && peer
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
            && let Some((actor, action)) = previous.split_once(" sends this ")
            && actor_label(actor)
            && (action == "periodically"
                || action
                    .strip_prefix("to ")
                    .and_then(|tail| tail.strip_suffix(" periodically"))
                    .is_some_and(actor_label)
                || action.ends_with(", or periodically"))
            && !action
                .split_whitespace()
                .any(|word| matches!(word, "not" | "never" | "unless" | "except" | "if" | "only"))
        {
            return Some(peer);
        }
        previous = sentence;
    }
    None
}

fn reporting_period_controller(clause: &str) -> Option<(&str, &str)> {
    let rule = clause
        .trim_end_matches('.')
        .strip_prefix(REPORTING_INTERVAL_CLAUSE)?;
    let (sender, binding) = rule.split_once(" is configured with the ")?;
    if !sender.is_empty() && !sender.strip_prefix(" from ").is_some_and(actor_label) {
        return None;
    }
    let (field, controller) = binding.split_once(" parameter of the ")?;
    let controller = controller
        .strip_suffix(" command")
        .or_else(|| controller.strip_suffix(" message"))?;
    Some((quoted_selector(controller)?, quoted_selector(field)?))
}

fn configuration_match_clause(clause: &str) -> Option<&str> {
    let (context, rule) = clause
        .trim_end_matches('.')
        .split_once(" must match the number of ")
        .or_else(|| {
            clause
                .trim_end_matches('.')
                .split_once(" should match the number of ")
        })?;
    if context.is_empty()
        || context
            .to_ascii_lowercase()
            .split(|ch: char| !ch.is_ascii_alphabetic())
            .any(|token| {
                matches!(
                    token,
                    "example" | "if" | "when" | "unless" | "not" | "never"
                )
            })
    {
        return None;
    }
    let (quantity, configuration) = rule.split_once(" configured in ")?;
    actor_label(quantity).then_some(())?;
    quoted_selector(configuration)
}

fn immediate_response_clause(clause: &str) -> Option<(&str, &str)> {
    if let Some((condition, result)) = clause
        .trim_end_matches('.')
        .strip_prefix("When ")
        .and_then(|clause| clause.split_once(", "))
        && let Some((sender, request)) = condition.split_once(" issues a ")
        && let Some((receiver, response)) = result.split_once(" immediately responds with a ")
        && actor_label(sender)
        && actor_label(receiver)
    {
        return Some((quoted_selector(request)?, quoted_selector(response)?));
    }
    let (sender, clauses) = clause
        .trim_end_matches('.')
        .split_once(" responds immediately to each ")?;
    if !actor_label(sender) {
        return None;
    }
    let (request, response) = clauses.split_once(" command with a single ")?;
    let response = response
        .strip_suffix(" response")
        .or_else(|| response.strip_suffix(" reply"))?;
    Some((quoted_selector(request)?, quoted_selector(response)?))
}

fn actor_label(label: &str) -> bool {
    !label.is_empty()
        && label.split_whitespace().all(|token| {
            token
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
                && ![
                    "if",
                    "when",
                    "unless",
                    "only",
                    "example",
                    "never",
                    "not",
                    "except",
                    "usually",
                    "sometimes",
                    "may",
                    "might",
                ]
                .iter()
                .any(|word| token.eq_ignore_ascii_case(word))
        })
}

fn quoted_selector(text: &str) -> Option<&str> {
    [('\'', '\''), ('"', '"'), ('‘', '’'), ('“', '”'), ('`', '`')]
        .into_iter()
        .find_map(|(open, close)| {
            let selector = text.strip_prefix(open)?.strip_suffix(close)?;
            (!selector.is_empty()
                && selector
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.')))
            .then_some(selector)
        })
}

const INTEGER: &str = r#"What is the lexical form of an integer field specified by these original grammar lines? If it permits a minus followed by digits or digits alone, and no plus, answer exactly signed_decimal. If it permits decimal digits alone and neither sign, answer unsigned_decimal. If neither is explicit, answer unknown. Output one word."#;

const GRAMMAR: &str = r#"Read the ordinary text message body and comment productions. Return one JSON object with exactly:
- "layout": "selector_then_delimited_fields" if the body starts directly with the discriminator, repeated field separators are permitted, and trailing separators are optional, otherwise null.
- "comment": "nonempty_printable_ascii" for a trailing comment whose production has a single printable character as its shortest alternative, "printable_ascii" only if its production has an explicit empty alternative, "no_comment" if comments are explicitly forbidden, otherwise null.
- "evidence": an array of the excerpt numbers as JSON integers.
Return JSON only."#;
const RECOVER_GRAMMAR: &str = r#"Read only the original rules for the layout of an ordinary text frame. Use both unambiguous grammar and operative prose. Return JSON with layout, comment, and evidence (an array of excerpt numbers). Use selector_then_delimited_fields only if the selector comes first, separators can repeat, and trailing separators are optional. Use nonempty_printable_ascii for a trailing comment that requires at least one printable ASCII character, printable_ascii if it can be empty, no_comment for explicit prohibition. Use null for any property the excerpts do not establish. Do not repair malformed productions."#;

const REPAIRED_GRAMMAR: &str = r#"Read the ordinary text message body and comment productions using the original excerpts and only the explicitly verified edits. Leave unresolved properties null, and cite the original numbered passages. Return JSON with layout (selector_then_delimited_fields only if the selector comes first, separators can repeat, and trailing separators are optional), comment (nonempty_printable_ascii, printable_ascii, or no_comment only when explicitly established), and evidence (excerpt numbers). Do not repair any other production or infer receive policies."#;
const AUDIT_REPAIRED_GRAMMAR: &str = r#"Independently verify every non-null layout or comment property against the cited original source and the supplied verified edits. Check for contradictory or incomplete alternatives. Do not repair any other production and do not infer receive behavior. Return exactly {"entailed":true} or {"entailed":false}."#;

const COMPATIBILITY: &str = r#"Read the original prose for what a recipient must do with extra trailing fields or with absent required fields. Only classify the receive policy. Return exactly JSON keys "tail" ("ignore", "reject" or null), "short" ("continue_without_value" if it must remain operable and the passage establishes no universal replacement value, "reject" if explicitly required, or null), and "evidence" (excerpt numbers as JSON integers). Do not convert a normative requirement for the sender into a receiver rule."#;
const RECEIVE_TAIL: &str = r#"Identify only the rule for an ordinary recipient that encounters unexpected fields appended at the end of a frame. Return {"tail":"ignore","evidence":[1]} or the value "reject" with actual cited excerpt numbers. Return null if no unconditional recipient action is established. Sender restrictions and treatment of unknown message types are separate rules."#;
const RECEIVE_SHORT: &str = r#"Identify only the rule for an ordinary recipient receiving a message with too few fields. Return {"short":"continue_without_value","evidence":[1]} if continued operation is required without one universal replacement value. Individual field defaults do not establish such a universal value. Use "reject" only for explicit rejection. Use actual excerpt numbers. Return null if the recipient rule is missing, conditional or contradictory."#;

const MESSAGE: &str = r#"Which exact text token distinguishes the selected declared message in the first field? Who sends it and who receives it? Read the original declaration, heading and framing rule. Return one JSON object with exactly selector, sender, receiver and evidence. Use the precise selector and endpoint names from the source. Evidence is an array of the excerpt NUMBERS as JSON integers, with both the first-field rule and the selected declaration. Return null if the ordinary first-field format or direction is uncertain or conditional. Do not analyze payload behavior in this step."#;

const ACTION: &str = r#"Read the selected normative message declaration for its message-specific effect. If a repeat interval requests a report, select its exact case-sensitive identifier from the referenced declarations. Set positive_interval to "maximum" when the report must happen at least this often (shorter intervals are permitted), or "exact" when the interval is explicitly exact. Set zero_disables to true when zero explicitly suppresses repeats. Return one JSON object with exactly kind ("periodic_report"), report, positive_interval and zero_disables. Return {"kind":"codec_only"} only if there is no normative effect beyond carrying data. Return null if a required effect or condition is unclear or unsupported. Reply with JSON only."#;

const AUDIT_SHARED: &str = r#"Audit every non-null proposed fact using the quoted original passages. Use the detailed grammar for lexical shape, message layout and comment length. Use only explicit recipient prose for unexpected or missing fields. A short-message rule can instruct continued operation even if the exact missing value is unspecified. Return exactly {"entailed":true} or {"entailed":false}."#;
const RECOVER_SYNTAX_AUDIT: &str = r#"Independently audit the proposed wire syntax using the supplied review criteria and original excerpts. Verify every non-null property. For receive behavior require explicit current recipient rules about ordinary messages with extra or missing fields. Do not infer defaults from the grammar or sender rules. Return exactly {"entailed":true} or {"entailed":false}."#;
const AUDIT_RECEIVE_PROPERTY: &str = r#"Independently verify the proposed grammar and the single non-null receive rule against the original passages. Use only explicit current recipient requirements for the proposed field-count condition. Sender restrictions and treatment of unknown message types are separate. Return exactly {"entailed":true} or {"entailed":false}."#;
const PROPOSE_RECEIVE_RULE: &str = r#"Read the original prose for the specified receive condition of an ordinary text message. Return JSON with keys tail, short, evidence, setting only the requested policy and leaving the other null. For trailing fields use ignore or reject. For short messages use continue_without_value when operation must continue and the receiver has no universal replacement for omitted fields, or reject for explicit rejection. Per-field defaults can coexist with continued operation. Cite only numbered passages that explicitly establish the result. Sender obligations, examples and rules for unknown message types do not establish this policy. Return null if absent, conflicting or limited to a condition that the policy cannot express."#;
const REVIEW_RECEIVE_RULE: &str = r#"Independently verify only the proposed recipient action for the specified field-count condition. Decide whether the cited passages explicitly require this action for ordinary messages and whether the other offered passages limit or contradict it. For continue_without_value verify continued operation without inventing a universal replacement. Preserve any individual field defaults. Sender cardinality and unknown message types are separate. Return exactly {"entailed":true} or {"entailed":false}."#;

#[derive(Clone, Copy)]
pub(super) enum ReceiveRule {
    Trailing,
    Short,
}

impl ReceiveRule {
    pub(super) const ALL: [Self; 2] = [Self::Trailing, Self::Short];

    pub(super) fn target(self) -> &'static str {
        match self {
            Self::Trailing => "receive_rule:trailing_fields",
            Self::Short => "receive_rule:short_message",
        }
    }

    pub(super) fn rejected_audit(self) -> &'static str {
        match self {
            Self::Trailing => "trailing_fields_review/1/semantic_review_rejection",
            Self::Short => "missing_fields_review/1/semantic_review_rejection",
        }
    }

    fn proposal_grammar(self) -> &'static str {
        match self {
            Self::Trailing => {
                r#"
root ::= "null" | "{" ws "\"tail\"" ws ":" ws ("\"ignore\"" | "\"reject\"") ws "," ws "\"short\"" ws ":" ws "null" ws "," ws citations ws "}"
citations ::= "\"evidence\"" ws ":" ws "[" ws number (ws "," ws number)* ws "]"
number ::= [1-9] [0-9]*
ws ::= [ \t\n\r]*
"#
            }
            Self::Short => {
                r#"
root ::= "null" | "{" ws "\"tail\"" ws ":" ws "null" ws "," ws "\"short\"" ws ":" ws ("\"continue_without_value\"" | "\"reject\"") ws "," ws citations ws "}"
citations ::= "\"evidence\"" ws ":" ws "[" ws number (ws "," ws number)* ws "]"
number ::= [1-9] [0-9]*
ws ::= [ \t\n\r]*
"#
            }
        }
    }
}

const AUDIT_MESSAGE: &str = r#"Audit the full proposed result against the cited source. The selector must be in the first field for this ordinary message. Verify the direction and the local behavior, including the report selector, maximum or exact positive interval, and zero rule when present. Reject an unmodeled message-specific payload framing rule, condition, or effect if apparent in the quoted source. Return exactly {"entailed":true} or {"entailed":false}."#;
const CODEC_USE: &str = r#"Resolve only the syntax of encoding and decoding one frame for the selected declaration. Does its field syntax use the shared ordinary text format with its exact declared selector as the first field, followed by its fields? Cite both the shared grammar and the original definition. Ignore sender and receiver identity, reactions to a decoded frame, scheduling and transactions. Return {"selector":"exact source token","evidence":[1,2]} with the actual excerpt numbers, or null if the message uses different or unresolved framing."#;
const CODEC_AUDIT: &str = r#"Check that the exact declared selector is carried in the first field of the ordinary shared text framing for this selected message. Verify that the operative declaration and grammar support this interpretation. Check syntax only. A complete message can have additional source-defined behavior outside the scope of the frame codec. Return exactly {"entailed":true} or {"entailed":false}."#;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GrammarProposal {
    layout: Option<TextBodyLayout>,
    comment: Option<CommentBody>,
    evidence: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CompatibilityProposal {
    tail: Option<TrailingFields>,
    short: Option<ShortMessage>,
    evidence: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MessageProposal {
    selector: String,
    sender: String,
    receiver: String,
    evidence: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CodecUseProposal {
    selector: String,
    evidence: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum ActionProposal {
    PeriodicReport {
        report: String,
        zero_disables: bool,
        positive_interval: PositiveInterval,
    },
    CodecOnly {},
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Audit {
    entailed: bool,
}

/// Older shared attempts did not request a structured verdict after a JSON null.
/// Other exhausted decisions still describe the same strategy on the same input.
pub(super) fn missed_shared_audit_retry(reason: &str) -> bool {
    reason.split(',').any(|issue| {
        matches!(
            issue,
            "semantic_review/1/incomplete_response"
                | "grammar_only_review/1/incomplete_response"
                | "trailing_fields_review/1/incomplete_response"
                | "missing_fields_review/1/incomplete_response"
        )
    })
}

pub(super) fn record_id(target: &str) -> String {
    if target == message_packet_header::TARGET {
        message_packet_header::RECORD.into()
    } else if target == message_packet_roles::TARGET {
        message_packet_roles::RECORD.into()
    } else if matches!(
        target,
        message_packet_rules::SHARED
            | message_packet_rules::STREAM_TARGET
            | message_packet_rules::TRANSACTION_TARGET
    ) || target.starts_with(message_packet_rules::TARGET_PREFIX)
        || target.starts_with(message_packet_rules::REQUEST_PREFIX)
        || target.starts_with(message_packet_rules::TRANSACTION_ENTITY_PREFIX)
    {
        message_packet_rules::record_id(target)
    } else if target.starts_with(message_packet_payload::PREFIX) {
        message_packet_payload::record_id(target)
    } else if target == SYNTAX_TARGET {
        SYNTAX_RECORD.into()
    } else if let Some(entity) = target.strip_prefix(CODEC_PREFIX) {
        format!("{}:text_wire_use", message_formalization::subject(entity))
    } else {
        format!(
            "{}:text_wire",
            message_formalization::subject(target.trim_start_matches("wire:"))
        )
    }
}

pub(super) enum WireOffer<'a> {
    Text(Offer<'a>),
    PacketPayload(message_packet_payload::Offer<'a>),
    PacketHeader(message_packet_header::Offer<'a>),
    PacketRoles(message_packet_roles::Offer<'a>),
    PacketRules(message_packet_rules::Offer<'a>),
}

impl<'a> WireOffer<'a> {
    pub(super) fn new(ir: &'a SemanticIr, source: &'a str, target: &str) -> Option<Self> {
        if target == message_packet_header::TARGET {
            message_packet_header::Offer::new(ir, source).map(Self::PacketHeader)
        } else if target == message_packet_roles::TARGET {
            message_packet_roles::Offer::new(ir, source).map(Self::PacketRoles)
        } else if matches!(
            target,
            message_packet_rules::SHARED
                | message_packet_rules::STREAM_TARGET
                | message_packet_rules::TRANSACTION_TARGET
        ) || target.starts_with(message_packet_rules::TARGET_PREFIX)
            || target.starts_with(message_packet_rules::REQUEST_PREFIX)
            || target.starts_with(message_packet_rules::TRANSACTION_ENTITY_PREFIX)
        {
            message_packet_rules::Offer::new(ir, source, target).map(Self::PacketRules)
        } else if target.starts_with(message_packet_payload::PREFIX) {
            message_packet_payload::Offer::new(ir, source, target).map(Self::PacketPayload)
        } else {
            Offer::new(ir, source, target).map(Self::Text)
        }
    }

    pub(super) fn has_dependencies(&self) -> bool {
        match self {
            Self::Text(offer) => offer.requirements().iter().all(|id| {
                offer.ir.message_semantics.get(id).is_some_and(|record| {
                    record.finding.supported_fact().is_some()
                        || matches!(
                            record.finding,
                            Finding::Structural {
                                fact: Fact::Subject { .. }
                            }
                        )
                })
            }),
            Self::PacketPayload(_)
            | Self::PacketHeader(_)
            | Self::PacketRoles(_)
            | Self::PacketRules(_) => true,
        }
    }

    pub(super) fn fingerprint(&self) -> String {
        match self {
            Self::Text(offer) => offer.fingerprint(),
            Self::PacketPayload(offer) => offer.fingerprint(),
            Self::PacketHeader(offer) => offer.fingerprint(),
            Self::PacketRoles(offer) => offer.fingerprint(),
            Self::PacketRules(offer) => offer.fingerprint(),
        }
    }

    pub(super) fn attempt_fingerprint(&self, ir: &SemanticIr) -> String {
        let prior = match self {
            Self::PacketPayload(offer) => offer.attempt_fingerprint(),
            Self::PacketHeader(offer) => offer.attempt_fingerprint(),
            Self::Text(offer) if offer.subject.is_none() => extraction_fingerprint(
                &self.previous_attempt_fingerprint(),
                &[
                    AUDIT_RECEIVE_PROPERTY,
                    RECOVER_SYNTAX_AUDIT,
                    message_framing::REVIEW_JSON,
                    message_framing::RECONSTRUCT_SEPARATOR_RULE,
                    message_framing::PROPOSE_BNF_IDENTIFIER,
                    REPAIRED_GRAMMAR,
                    AUDIT_REPAIRED_GRAMMAR,
                ],
            ),
            Self::Text(offer) if let Some(record) = offer.derived_codec_record() => {
                extraction_fingerprint(
                    &self.previous_attempt_fingerprint(),
                    &[
                        "selector propagated from original catalogue and grammar",
                        &serde_json::json!(record).to_string(),
                    ],
                )
            }
            Self::Text(offer) if let Some(candidate) = offer.verified_codec_candidate() => {
                extraction_fingerprint(
                    &self.previous_attempt_fingerprint(),
                    &[&serde_json::json!([candidate.selector, candidate.evidence]).to_string()],
                )
            }
            Self::Text(offer) if let Some(candidate) = offer.operative_selector_candidate() => {
                extraction_fingerprint(
                    &self.previous_attempt_fingerprint(),
                    &[
                        "operative selector fallback",
                        &serde_json::json!([candidate.selector, candidate.evidence]).to_string(),
                    ],
                )
            }
            _ => self.previous_attempt_fingerprint(),
        };
        self.bind_packet_prerequisites(ir, &prior)
    }

    pub(super) fn previous_attempt_fingerprint(&self) -> String {
        let fingerprint = self.fingerprint();
        let Self::Text(offer) = self else {
            return fingerprint;
        };
        extraction_fingerprint(
            &serde_json::json!(offer.prerequisites()).to_string(),
            &[&fingerprint, RECOVER_GRAMMAR, RECEIVE_TAIL, RECEIVE_SHORT],
        )
    }

    pub(super) fn admission_fingerprint(&self, ir: &SemanticIr) -> String {
        self.bind_packet_prerequisites(ir, &self.previous_admission_fingerprint())
    }

    pub(super) fn matches_legacy_codec_binding(
        &self,
        record: Option<&Record>,
        binding: &str,
        admission: bool,
    ) -> bool {
        let Self::Text(offer) = self else {
            return false;
        };
        let Some(requirements) = offer.legacy_codec_requirements() else {
            return false;
        };
        if !record.is_some_and(|record| record.requires == requirements) {
            return false;
        }
        let prerequisites = serde_json::json!(prerequisite_records(offer.ir, requirements));
        let fingerprint = offer.fingerprint();
        let prompts = if admission {
            vec![fingerprint.as_str()]
        } else {
            vec![
                fingerprint.as_str(),
                RECOVER_GRAMMAR,
                RECEIVE_TAIL,
                RECEIVE_SHORT,
            ]
        };
        binding == extraction_fingerprint(&prerequisites.to_string(), &prompts)
    }

    pub(super) fn previous_admission_fingerprint(&self) -> String {
        let fingerprint = self.fingerprint();
        if let Self::Text(offer) = self {
            extraction_fingerprint(
                &serde_json::json!(offer.prerequisites()).to_string(),
                &[&fingerprint],
            )
        } else {
            fingerprint
        }
    }

    fn bind_packet_prerequisites(&self, ir: &SemanticIr, fingerprint: &str) -> String {
        let requirements = match self {
            Self::Text(_) => return fingerprint.into(),
            Self::PacketPayload(offer) => offer.requirements(),
            Self::PacketHeader(_) => BTreeSet::from([message_packet_payload::RECORD.into()]),
            Self::PacketRoles(_) => BTreeSet::from([message_packet_header::RECORD.into()]),
            Self::PacketRules(offer) => offer.requirements(),
        };
        if requirements.is_empty() {
            return fingerprint.into();
        }
        extraction_fingerprint(
            &serde_json::json!(prerequisite_records(ir, requirements)).to_string(),
            &[fingerprint],
        )
    }

    pub(super) fn supports_record(&self, record: &Record) -> bool {
        match self {
            Self::Text(offer) => offer.supports_record(record),
            Self::PacketPayload(offer) => offer.supports_record(record),
            Self::PacketHeader(offer) => offer.supports_record(record),
            Self::PacketRoles(offer) => offer.supports_record(record),
            Self::PacketRules(offer) => offer.supports_record(record),
        }
    }

    pub(super) fn bind(
        &self,
        target: &str,
        review: &FormalizationReview,
    ) -> Result<Vec<Node>, String> {
        match self {
            Self::Text(offer) => offer.bind(target, review),
            Self::PacketPayload(offer) => offer.bind(target, review),
            Self::PacketHeader(offer) => offer.bind(review),
            Self::PacketRoles(offer) => offer.bind(review),
            Self::PacketRules(offer) => offer.bind(target, review),
        }
    }

    pub(super) fn interpret(
        &self,
        target: &str,
        llm: &LlmCall<'_>,
    ) -> Result<FormalizationReview, LlmCallResult> {
        self.interpret_with_issues(target, llm, &mut Vec::new())
    }

    pub(super) fn interpret_with_issues(
        &self,
        target: &str,
        llm: &LlmCall<'_>,
        issues: &mut Vec<String>,
    ) -> Result<FormalizationReview, LlmCallResult> {
        match self {
            Self::Text(offer) => offer.interpret(target, llm, issues),
            Self::PacketPayload(offer) => offer.interpret(target, llm, issues),
            Self::PacketHeader(offer) => offer.interpret(llm, issues),
            Self::PacketRoles(offer) => offer.interpret(llm, issues),
            Self::PacketRules(offer) => offer.interpret(target, llm, issues),
        }
    }
}

pub(super) struct Offer<'a> {
    ir: &'a SemanticIr,
    source: &'a str,
    subject: Option<String>,
    names: BTreeMap<String, Range<usize>>,
    excerpts: Vec<Range<usize>>,
    structural_excerpts: Vec<Range<usize>>,
    framing_excerpts: BTreeSet<RangeKey>,
    declarations: BTreeSet<RangeKey>,
    reports: BTreeMap<String, (String, Range<usize>)>,
    frame_only: bool,
}

type RangeKey = (usize, usize);

fn prerequisite_records(
    ir: &SemanticIr,
    mut pending: BTreeSet<String>,
) -> BTreeMap<String, Option<&Record>> {
    let mut inputs = BTreeMap::new();
    while let Some(id) = pending.pop_first() {
        if inputs.contains_key(&id) {
            continue;
        }
        let record = ir.message_semantics.get(&id);
        if let Some(record) = record {
            pending.extend(record.requires.iter().cloned());
        }
        inputs.insert(id, record);
    }
    inputs
}

fn key(span: &Range<usize>) -> RangeKey {
    (span.start, span.end)
}

fn evidence_id(span: &Range<usize>) -> String {
    format!("evidence:{}:{}", span.start, span.end)
}

pub(super) fn unsigned_number(token: &str) -> Option<u64> {
    if let Some(hex) = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))
    {
        return (!hex.is_empty() && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .then(|| u64::from_str_radix(hex, 16).ok())
            .flatten();
    }
    if !token.is_empty() && token.bytes().all(|byte| byte.is_ascii_digit()) {
        return token.parse().ok();
    }
    const WORDS: &[&str] = &[
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen",
    ];
    WORDS
        .iter()
        .position(|word| token.eq_ignore_ascii_case(word))
        .map(|n| n as u64)
}

pub(super) fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .filter(|token| !token.is_empty())
}

fn contains_source_token(text: &str, value: &str) -> bool {
    !value.is_empty()
        && text.match_indices(value).any(|(start, _)| {
            let end = start + value.len();
            let boundary = |c: char| !c.is_alphanumeric() && c != '_';
            text[..start].chars().next_back().is_none_or(boundary)
                && text[end..].chars().next().is_none_or(boundary)
        })
}

fn contains_endpoint(text: &str, endpoint: &str) -> bool {
    let value = endpoint.to_ascii_lowercase();
    let folded = text.to_ascii_lowercase();
    if contains_source_token(&folded, &value) {
        return true;
    }
    // Text extraction can concatenate adjacent styled fragments within a cell.
    // Admit the literal at a lowercase-to-uppercase boundary for review, while
    // retaining the untouched cell as evidence.
    !value.is_empty()
        && folded.match_indices(&value).any(|(start, _)| {
            let end = start + value.len();
            text[..start]
                .chars()
                .next_back()
                .is_some_and(char::is_lowercase)
                && text[start..].chars().next().is_some_and(char::is_uppercase)
                && text[end..]
                    .chars()
                    .next()
                    .is_none_or(|c| !c.is_alphanumeric() && c != '_')
        })
}

pub(super) use super::super::message_discovery::section_names_selector_role;

pub(super) fn table_caption(source: &str, table_start: usize) -> Option<Range<usize>> {
    let before = source.get(..table_start)?.trim_end();
    let caption = before.lines().next_back()?;
    let (label, _) = caption.strip_prefix("Table ")?.split_once(". ")?;
    if label.is_empty()
        || !label.chars().any(|ch| ch.is_ascii_digit())
        || !label
            .chars()
            .all(|ch| ch.is_ascii_digit() || matches!(ch, '-' | '.'))
    {
        return None;
    }
    Some(before.len() - caption.len()..before.len())
}

fn containing_section(ir: &SemanticIr, evidence: &Range<usize>) -> Option<Range<usize>> {
    ir.graph
        .nodes
        .iter()
        .filter_map(|node| match &node.data {
            NodeData::Section { span, .. }
                if span.start <= evidence.start && evidence.end <= span.end =>
            {
                Some(span)
            }
            _ => None,
        })
        .min_by_key(|span| span.len())
        .cloned()
}

pub(super) fn declaration_caption(
    ir: &SemanticIr,
    source: &str,
    declaration: &Range<usize>,
) -> Option<Range<usize>> {
    let table = ir.graph.nodes.iter().find_map(|node| match &node.data {
        NodeData::Table { span, .. }
            if span.start <= declaration.start && declaration.end <= span.end =>
        {
            Some(span)
        }
        _ => None,
    })?;
    table_caption(source, table.start)
}

impl<'a> Offer<'a> {
    pub(super) fn new(ir: &'a SemanticIr, source: &'a str, target: &str) -> Option<Self> {
        let frame_only = target.starts_with(CODEC_PREFIX);
        let framing = ir.message_semantics.get(message_framing::RECORD)?;
        let nodes: BTreeMap<_, _> = ir
            .graph
            .nodes
            .iter()
            .map(|n| (n.id.as_str(), &n.data))
            .collect();
        let mut framing_excerpts = BTreeSet::new();
        let mut structural_excerpts = BTreeSet::new();
        let mut declarations = BTreeSet::new();
        let mut names = BTreeMap::new();
        for evidence in &framing.evidence {
            let NodeData::Evidence { span, .. } = nodes.get(evidence.as_str())? else {
                return None;
            };
            framing_excerpts.insert(key(span));
        }
        let mut excerpts = framing_excerpts.clone();
        let subject = if target == SYNTAX_TARGET {
            // Lexical retrieval only. Admission still requires interpretation of the original prose.
            let mut candidates: Vec<_> = ir
                .graph
                .nodes
                .iter()
                .filter_map(|node| {
                    let NodeData::Block {
                        block_kind: StructuralBlock::Prose,
                        span,
                    } = &node.data
                    else {
                        return None;
                    };
                    if span.len() > 2_500 {
                        return None;
                    }
                    let text = source.get(span.clone())?.to_ascii_lowercase();
                    let score = [
                        "receiver",
                        "receiv",
                        "unexpected",
                        "extra",
                        "too few",
                        "insufficient",
                        "missing",
                        "trailing",
                        "compatib",
                        "unknown",
                        "omit",
                        "ignore",
                    ]
                    .iter()
                    .filter(|term| text.contains(**term))
                    .count();
                    (score >= 3 && (text.contains("parameter") || text.contains("field")))
                        .then_some((std::cmp::Reverse(score), key(span)))
                })
                .collect();
            candidates.sort_unstable();
            excerpts.extend(candidates.into_iter().take(6).map(|(_, span)| span));
            None
        } else {
            let entity = target
                .strip_prefix(CODEC_PREFIX)
                .or_else(|| target.strip_prefix("wire:"))?;
            let projection = ir.message_index.as_ref()?.get(entity)?;
            for declaration in projection.resolved_declarations()? {
                let NodeData::Declaration { alternatives, .. } = nodes.get(declaration.as_str())?
                else {
                    return None;
                };
                for alternative in alternatives.iter().filter(|alt| {
                    crate::workflows::message_semantics::message_category(&alt.category)
                }) {
                    let NodeData::Evidence { span, .. } =
                        nodes.get(alternative.declaration_evidence.as_str())?
                    else {
                        return None;
                    };
                    if span.len() > 2_500 {
                        continue;
                    }
                    declarations.insert(key(span));
                    excerpts.insert(key(span));
                    if frame_only && let Some(caption) = declaration_caption(ir, source, span) {
                        structural_excerpts.insert(key(&caption));
                    }
                    let NodeData::Evidence { span: name, .. } =
                        nodes.get(alternative.name_evidence.as_str())?
                    else {
                        return None;
                    };
                    names.insert(alternative.name.clone(), name.clone());
                    if let Some(heading) = containing_section(ir, span) {
                        let line = source.get(heading.clone())?.lines().next()?;
                        excerpts.insert((heading.start, heading.start + line.len()));
                    }
                }
            }
            if declarations.is_empty() {
                return None;
            }
            Some(message_formalization::subject(entity))
        };
        let mut reports = BTreeMap::new();
        let mut ambiguous_reports = BTreeSet::new();
        if !frame_only && let Some(subject) = &subject {
            for (entity, projection) in ir.message_index.as_ref()? {
                if message_formalization::subject(entity) == *subject {
                    continue;
                }
                for id in projection.resolved_declarations().into_iter().flatten() {
                    let Some(NodeData::Declaration { alternatives, .. }) = nodes.get(id.as_str())
                    else {
                        continue;
                    };
                    for alternative in alternatives.iter().filter(|alt| {
                        crate::workflows::message_semantics::message_category(&alt.category)
                            && declarations.iter().any(|&(start, end)| {
                                contains_source_token(&source[start..end], &alt.name)
                            })
                    }) {
                        let Some(NodeData::Evidence { span, .. }) =
                            nodes.get(alternative.name_evidence.as_str())
                        else {
                            continue;
                        };
                        let entry = reports
                            .entry(alternative.name.clone())
                            .or_insert_with(|| (entity.clone(), span.clone()));
                        if entry.0 != *entity {
                            ambiguous_reports.insert(alternative.name.clone());
                        }
                    }
                }
            }
        }
        reports.retain(|name, _| !ambiguous_reports.contains(name));
        if frame_only {
            // A framing review can cite only line delimiters and syntax can cite only
            // a grammar block. Reuse an explicit first-field sentence in their shared
            // section without changing the prompts or fingerprints of stored reviews.
            let syntax = ir.message_semantics.get(SYNTAX_RECORD)?;
            let framing_sections = framing_excerpts
                .iter()
                .filter_map(|&(start, end)| containing_section(ir, &(start..end)))
                .collect::<Vec<_>>();
            let mut possible = ir.graph.nodes.iter().filter_map(|node| match &node.data {
                NodeData::Block {
                    block_kind: StructuralBlock::Prose,
                    span,
                } if span.len() <= 2_500
                    && message_wire_rust::declares_single_letter_selector(
                        &source[span.clone()],
                    ) =>
                {
                    let section = containing_section(ir, span)?;
                    (framing_sections.contains(&section) && syntax.evidence.iter().any(|id| {
                        matches!(nodes.get(id.as_str()), Some(NodeData::Evidence { span, .. }) if
                                containing_section(ir, span).as_ref() == Some(&section))
                    }))
                    .then_some(key(span))
                }
                _ => None,
            });
            if let Some(span) = possible.next().filter(|_| possible.next().is_none()) {
                structural_excerpts.insert(span);
            }
        }
        let excerpts: Vec<_> = excerpts
            .into_iter()
            .map(|(start, end)| start..end)
            .collect();
        (excerpts.iter().map(Range::len).sum::<usize>() <= 15_000).then_some(Self {
            ir,
            source,
            subject,
            names,
            excerpts,
            structural_excerpts: structural_excerpts
                .into_iter()
                .map(|(start, end)| start..end)
                .collect(),
            framing_excerpts,
            declarations,
            reports,
            frame_only,
        })
    }

    fn verified_codec_candidate(&self) -> Option<CodecUseProposal> {
        if !self.frame_only {
            return None;
        }
        let entity = self.subject.as_deref()?.strip_prefix("message_semantic:")?;
        let discriminator = self
            .ir
            .message_index
            .as_ref()?
            .get(entity)?
            .wire_discriminator
            .as_ref()?;
        let message_identifier::IdentifierAssessment::ModelSupported {
            proposal,
            value: Literal::Text(selector),
            ..
        } = discriminator
        else {
            return None;
        };
        let name = self.names.get(selector)?;
        let witness = self
            .ir
            .graph
            .nodes
            .iter()
            .find_map(|node| match &node.data {
                NodeData::Evidence { span, .. } if node.id == proposal.evidence => Some(span),
                _ => None,
            })?;
        let evidence: Vec<_> = self
            .excerpts
            .iter()
            .enumerate()
            .filter(|(_, span)| {
                self.declarations.contains(&key(span))
                    && span.start <= name.start
                    && span.end >= name.end
                    && span.start <= witness.start
                    && span.end >= witness.end
            })
            .map(|(index, _)| index + 1)
            .collect();
        (!evidence.is_empty()).then(|| CodecUseProposal {
            selector: selector.clone(),
            evidence,
        })
    }

    fn operative_selector_candidate(&self) -> Option<CodecUseProposal> {
        if !self.frame_only || self.names.len() != 1 {
            return None;
        }
        let subject = self.subject.as_deref()?;
        let operative = self
            .ir
            .message_semantics
            .get(&format!("{subject}:operative"))?;
        if !matches!(operative.finding.supported_fact(), Some(Fact::OperativeDefinition { message }) if message == subject)
        {
            return None;
        }
        let (selector, name) = self.names.first_key_value()?;
        let entity = subject.strip_prefix("message_semantic:")?;
        if !message_wire_rust::selector_agrees(self.ir, entity, selector)
            || !message_wire_rust::standard_selector_allows(self.ir, selector)
        {
            return None;
        }
        let evidence = self.excerpts.iter().enumerate().find_map(|(index, span)| {
            (self.declarations.contains(&key(span))
                && span.start <= name.start
                && name.end <= span.end
                && operative.evidence.contains(&evidence_id(span)))
            .then_some(index + 1)
        })?;
        Some(CodecUseProposal {
            selector: selector.clone(),
            evidence: vec![evidence],
        })
    }

    fn enclosing_heading(&self, declaration: &Range<usize>) -> Option<Range<usize>> {
        let span = containing_section(self.ir, declaration)?;
        let heading = self.source[span.clone()].lines().next()?;
        let exact = span.start..span.start + heading.len();
        self.excerpts.contains(&exact).then_some(exact)
    }

    fn direction_of(&self, declaration: &Range<usize>) -> Option<(MessageDirection, String)> {
        let heading = self.enclosing_heading(declaration)?;
        let text = self.source[heading.clone()].trim_start_matches('#').trim();
        let endpoints = ["Messages from ", "Commands from ", "Responses from "]
            .into_iter()
            .find_map(|prefix| text.strip_prefix(prefix))?;
        let (sender, receiver) = endpoints.split_once(" to ")?;
        let literal_endpoint = |text: &str| {
            !text.is_empty()
                && text
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
        };
        (literal_endpoint(sender) && literal_endpoint(receiver) && sender != receiver).then(|| {
            (
                MessageDirection {
                    sender: sender.into(),
                    receiver: receiver.into(),
                },
                evidence_id(&heading),
            )
        })
    }

    fn derived_codec_record(&self) -> Option<Record> {
        use message_identifier::{IdentifierAssessment, IdentifierIssue, LiteralRole, SourceRole};
        let subject = self.subject.as_deref()?;
        let entity = subject.strip_prefix("message_semantic:")?;
        let entry = self.ir.message_index.as_ref()?.get(entity)?;
        let verified_column = match entry.wire_discriminator.as_ref() {
            Some(IdentifierAssessment::ModelSupported {
                proposal,
                header_evidence: Some(header),
                ..
            }) => Some((header, &proposal.evidence)),
            Some(IdentifierAssessment::ModelSupported {
                value: Literal::Text(_),
                header_evidence: None,
                ..
            }) => None,
            None
            | Some(IdentifierAssessment::Unresolved {
                issue:
                    IdentifierIssue::NoProposal
                    | IdentifierIssue::InvalidLiteralEvidence
                    | IdentifierIssue::InvalidVerification
                    | IdentifierIssue::InvalidHeaderEvidence
                    | IdentifierIssue::SourceAuthority {
                        role: SourceRole::Unclear,
                        ..
                    }
                    | IdentifierIssue::WireMeaning {
                        role:
                            LiteralRole::Count
                            | LiteralRole::PayloadValue
                            | LiteralRole::Label
                            | LiteralRole::Unclear,
                    },
            }) => None,
            Some(IdentifierAssessment::Unresolved {
                issue: IdentifierIssue::SourceAuthority { evidence: Some(id), .. },
            }) if self.ir.graph.nodes.iter().any(|node| {
                node.id == *id
                    && matches!(&node.data, NodeData::Evidence { span, .. } if !self.declarations.iter()
                        .any(|&(start,end)| span.start < end && start < span.end))
            }) => None,
            _ => return None,
        };
        let candidate = if verified_column.is_some() {
            self.verified_codec_candidate()?
        } else {
            self.operative_selector_candidate()?
        };
        let catalogue = message_catalogue::Catalogue::from_graph(&self.ir.graph);
        if catalogue.authority_gap(entry).is_some() {
            return None;
        }
        let local = self.cited(&candidate.evidence)?;
        let reviewed_rows = self
            .ir
            .graph
            .nodes
            .iter()
            .filter(|node| entry.declarations.contains(&node.id))
            .filter_map(|node| match &node.data {
                NodeData::Declaration { alternatives, .. } => Some(alternatives),
                _ => None,
            })
            .flatten()
            .filter(|alternative| {
                alternative.origin.is_reviewed_catalogue()
                    && local.contains(&alternative.declaration_evidence)
            })
            .map(|alternative| alternative.declaration_evidence.as_str())
            .collect::<BTreeSet<_>>();
        let operative = self
            .ir
            .message_semantics
            .get(&format!("{subject}:operative"))?;
        let peer = if reviewed_rows.is_empty() {
            let mut declarations = entry.declarations.iter();
            let id = declarations
                .next()
                .filter(|_| declarations.next().is_none())?;
            Some(catalogue.catalogue_peer(
                id,
                &candidate.selector,
                self.names.get(&candidate.selector)?,
            )?)
        } else {
            None
        };
        if local.is_disjoint(&operative.evidence)
            || !message_wire_rust::selector_agrees(self.ir, entity, &candidate.selector)
            || !message_wire_rust::standard_selector_allows(self.ir, &candidate.selector)
        {
            return None;
        }
        let syntax = self.ir.message_semantics.get(SYNTAX_RECORD)?;
        if !matches!(
            syntax.finding.supported_fact(),
            Some(Fact::TextWireSyntax {
                layout: Some(TextBodyLayout::SelectorThenDelimitedFields),
                ..
            })
        ) {
            return None;
        }
        let declaration = self.excerpts.get(candidate.evidence[0].checked_sub(1)?)?;
        let witnesses = self
            .excerpts
            .iter()
            .filter(|span| self.framing_excerpts.contains(&key(span)))
            .chain(self.structural_excerpts.iter().filter(|span| {
                message_wire_rust::declares_single_letter_selector(&self.source[(*span).clone()])
            }))
            .find_map(|span| {
                let quote = &self.source[span.clone()];
                let shared = evidence_id(span);
                if peer.is_none() && syntax.evidence.contains(&shared)
                    && message_framing::bnf_declares_first_literal(quote, &candidate.selector)
                {
                    return Some(BTreeSet::from([shared]));
                }
                let role = message_wire_rust::single_letter_selector_role(quote)?;
                if !matches!(candidate.selector.as_bytes(), [letter] if letter.is_ascii_alphabetic()) {
                    return None;
                }
                if verified_column.is_some() && peer.is_none() {
                    return Some(BTreeSet::from([shared]));
                }
                let section = self
                    .enclosing_heading(declaration)
                    .filter(|span| section_names_selector_role(&self.source[span.clone()], role))
                    .or_else(|| {
                        declaration_caption(self.ir, self.source, declaration).filter(|span| {
                            section_names_selector_role(&self.source[span.clone()], role)
                        })
                    });
                let (header, row) = message_identifier::catalogue_text_role_evidence(
                    &self.ir.graph,
                    &local.iter().map(String::as_str).collect(),
                    &candidate.selector,
                    role,
                    section.is_some(),
                )?;
                let mut evidence = BTreeSet::from([shared, header, row]);
                evidence.extend(peer.map(str::to_owned));
                evidence.extend(section.as_ref().map(evidence_id));
                Some(evidence)
            })?;
        let mut evidence = local;
        evidence.extend(witnesses);
        if let Some((header, selector)) = verified_column {
            evidence.extend([header.clone(), selector.clone()]);
        }
        let direction = self.direction_of(declaration).map(|(direction, heading)| {
            evidence.insert(heading);
            direction
        });
        Some(Record {
            evidence,
            requires: self.requirements(),
            finding: Finding::ModelSupported {
                fact: Fact::TextWireUse {
                    message: subject.into(),
                    syntax: SYNTAX_RECORD.into(),
                    selector: candidate.selector,
                    direction,
                },
            },
        })
    }

    fn numbered(&self, include: impl Fn(&Range<usize>) -> bool) -> String {
        self.numbered_excerpts(include).to_string()
    }

    fn numbered_excerpts(&self, include: impl Fn(&Range<usize>) -> bool) -> serde_json::Value {
        serde_json::json!({
            "declared_names": self.names.keys().collect::<Vec<_>>(),
            "excerpts": self.excerpts.iter().enumerate().filter(|(_, span)| include(span)).map(|(index, span)| {
                serde_json::json!({"n":index + 1, "text": &self.source[span.clone()]})
            }).collect::<Vec<_>>()
        })
    }

    fn fingerprint(&self) -> String {
        if self.frame_only {
            return extraction_fingerprint(&self.numbered(|_| true), &[CODEC_USE, CODEC_AUDIT]);
        }
        extraction_fingerprint(
            &self.numbered(|_| true),
            &[
                INTEGER,
                GRAMMAR,
                COMPATIBILITY,
                MESSAGE,
                ACTION,
                AUDIT_SHARED,
                AUDIT_MESSAGE,
                &serde_json::json!(self.reports).to_string(),
            ],
        )
    }

    fn selector_has_declaration<'b>(
        &self,
        selector: &str,
        witnesses: impl IntoIterator<Item = &'b Range<usize>>,
    ) -> bool {
        self.names.get(selector).is_some_and(|name| {
            witnesses.into_iter().any(|span| {
                self.declarations.contains(&key(span))
                    && span.start <= name.start
                    && name.end <= span.end
            })
        })
    }

    fn check_codec_proposal(
        &self,
        proposal: CodecUseProposal,
    ) -> Result<CodecUseProposal, &'static str> {
        self.cited(&proposal.evidence)
            .ok_or("invalid_evidence_reference")?;
        let witnesses = proposal
            .evidence
            .iter()
            .map(|number| &self.excerpts[number - 1]);
        if !self.selector_has_declaration(&proposal.selector, witnesses) {
            return Err("unbound_case_sensitive_selector");
        }
        Ok(proposal)
    }

    fn cited(&self, evidence: &[usize]) -> Option<BTreeSet<String>> {
        let ids = evidence
            .iter()
            .map(|n| {
                n.checked_sub(1)
                    .and_then(|i| self.excerpts.get(i))
                    .map(evidence_id)
            })
            .collect::<Option<BTreeSet<_>>>()?;
        (!ids.is_empty()).then_some(ids)
    }

    fn witness(&self, record: &Record) -> Vec<&Range<usize>> {
        let derived = self.derived_codec_record().as_ref() == Some(record);
        let mut spans = Vec::new();
        for span in self
            .excerpts
            .iter()
            .chain(self.reports.values().map(|(_, span)| span))
            .chain(self.structural_excerpts.iter().filter(|_| derived))
        {
            if record.evidence.contains(&evidence_id(span)) && !spans.contains(&span) {
                spans.push(span);
            }
        }
        spans
    }

    fn requirements(&self) -> BTreeSet<String> {
        match &self.subject {
            Some(subject) => BTreeSet::from([
                subject.clone(),
                if self.frame_only {
                    format!("{subject}:operative")
                } else {
                    format!("{subject}:payload_contract")
                },
                SYNTAX_RECORD.into(),
            ]),
            None => BTreeSet::from([message_framing::RECORD.into()]),
        }
    }

    fn legacy_codec_requirements(&self) -> Option<BTreeSet<String>> {
        let subject = self.subject.as_ref().filter(|_| self.frame_only)?;
        let payload = if self.ir.payload_alternatives(subject).is_some() {
            "payload_alternatives"
        } else {
            "payload_contract"
        };
        Some(BTreeSet::from([
            subject.clone(),
            format!("{subject}:{payload}"),
            SYNTAX_RECORD.into(),
        ]))
    }

    fn prerequisites(&self) -> BTreeMap<String, Option<&Record>> {
        prerequisite_records(self.ir, self.requirements())
    }

    fn context_with_requirements(&self, evidence: &str) -> String {
        // The audit still cites only original source excerpts. Previously admitted
        // facts define what must be checked and prevent stale request cache hits.
        format!(
            "{evidence}\nAdmitted prerequisite facts\n{}",
            serde_json::json!(
                self.prerequisites()
                    .into_values()
                    .flatten()
                    .map(|record| &record.finding)
                    .collect::<Vec<_>>()
            )
        )
    }

    fn supports(&self, record: &Record, reviewed: bool) -> bool {
        if self.derived_codec_record().as_ref() == Some(record) {
            return true;
        }
        let witnesses = self.witness(record);
        if witnesses.len() != record.evidence.len()
            || witnesses.is_empty()
            || (record.requires != self.requirements()
                && self.legacy_codec_requirements().as_ref() != Some(&record.requires))
            || (!reviewed && record.finding.is_reviewed())
        {
            return false;
        }
        let shared_framing = self.ir.message_semantics.get(message_framing::RECORD);
        let cites_grammar =
            shared_framing.is_some_and(|framing| !framing.evidence.is_disjoint(&record.evidence));
        let cites_selector =
            |selector: &str| self.selector_has_declaration(selector, witnesses.iter().copied());
        match (record.finding.supported_fact(), &self.subject) {
            (
                Some(Fact::TextWireSyntax {
                    framing,
                    integer,
                    tail,
                    short,
                    layout,
                    comment,
                }),
                None,
            ) => {
                framing == message_framing::RECORD
                    && (integer.is_none() && layout.is_none() && comment.is_none() || cites_grammar)
                    && (tail.is_none() && short.is_none()
                        || witnesses
                            .iter()
                            .any(|span| !self.framing_excerpts.contains(&key(span))))
            }
            (
                Some(Fact::TextWireUse {
                    message,
                    syntax,
                    selector,
                    direction,
                }),
                Some(subject),
            ) => {
                self.frame_only
                    && message == subject
                    && syntax == SYNTAX_RECORD
                    && cites_grammar
                    && cites_selector(selector)
                    && direction.as_ref().is_none_or(|direction| {
                        witnesses
                            .iter()
                            .filter(|span| self.declarations.contains(&key(span)))
                            .any(|span| {
                                self.direction_of(span).is_some_and(|(flow, heading)| {
                                    &flow == direction && record.evidence.contains(&heading)
                                })
                            })
                    })
            }
            (
                Some(Fact::TextWireMessage {
                    message,
                    syntax,
                    selector,
                    sender,
                    receiver,
                    behavior,
                }),
                Some(subject),
            ) => {
                let endpoint_witness = |endpoint: &str| {
                    witnesses
                        .iter()
                        .any(|span| contains_endpoint(&self.source[(*span).clone()], endpoint))
                };
                !self.frame_only
                    && message == subject
                    && syntax == SYNTAX_RECORD
                    && cites_grammar
                    && cites_selector(selector)
                    && endpoint_witness(sender)
                    && endpoint_witness(receiver)
                    && match behavior {
                        TextMessageBehavior::PeriodicReport {
                            report,
                            report_entity,
                            ..
                        } => {
                            self.reports.get(report).is_some_and(|(entity, span)| {
                                entity == report_entity
                                    && record.evidence.contains(&evidence_id(span))
                            }) && witnesses.iter().any(|span| {
                                self.declarations.contains(&key(span))
                                    && contains_source_token(&self.source[(*span).clone()], report)
                            })
                        }
                        TextMessageBehavior::CodecOnly {} => true,
                    }
            }
            _ => false,
        }
    }

    pub(super) fn supports_record(&self, record: &Record) -> bool {
        self.supports(record, true)
    }

    pub(super) fn receive_rule_context(
        &self,
        rule: ReceiveRule,
        current: &Record,
    ) -> Option<(serde_json::Value, String)> {
        let Finding::ModelSupported {
            fact:
                Fact::TextWireSyntax {
                    integer: Some(_),
                    layout: Some(TextBodyLayout::SelectorThenDelimitedFields),
                    comment: Some(_),
                    short,
                    tail,
                    ..
                },
        } = &current.finding
        else {
            return None;
        };
        let condition = match rule {
            ReceiveRule::Trailing if tail.is_none() => {
                "extra fields appended after the message fields"
            }
            ReceiveRule::Short if short.is_none() => {
                "a message ending before all required fields are present"
            }
            _ => return None,
        };
        let prose = |span: &Range<usize>| !self.framing_excerpts.contains(&key(span));
        if !self.excerpts.iter().any(prose) {
            return None;
        }
        let context = serde_json::json!({
            "receive_condition": condition,
            "original_prose": self.numbered_excerpts(prose),
        });
        let fingerprint = extraction_fingerprint(
            &context.to_string(),
            &[
                PROPOSE_RECEIVE_RULE,
                rule.proposal_grammar(),
                REVIEW_RECEIVE_RULE,
                &serde_json::json!(self.excerpts).to_string(),
                &serde_json::json!(self.prerequisites()).to_string(),
            ],
        );
        Some((context, fingerprint))
    }

    pub(super) fn review_receive_rule(
        &self,
        rule: ReceiveRule,
        current: &Record,
        context: &serde_json::Value,
        llm: &LlmCall<'_>,
    ) -> Result<Result<FormalizationReview, &'static str>, LlmCallResult> {
        self.review_receive_rule_with(rule, current, context, |prompt, context| {
            let tokens = llm.max_tokens().min(512);
            let answer = if prompt == REVIEW_RECEIVE_RULE {
                llm.evidence_review(|| {
                    llm.run_text_grammar_step(prompt, context, tokens, message_framing::REVIEW_JSON)
                })
            } else {
                llm.run_text_grammar_step(prompt, context, tokens, rule.proposal_grammar())
            };
            match answer {
                Err(LlmCallResult::BlankTextCompletion) => Ok(String::new()),
                result => result,
            }
        })
    }

    fn review_receive_rule_with<E>(
        &self,
        rule: ReceiveRule,
        current: &Record,
        context: &serde_json::Value,
        mut ask: impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<Result<FormalizationReview, &'static str>, E> {
        let response = ask(PROPOSE_RECEIVE_RULE, &context.to_string())?;
        let proposal = match parse_stage_response::<CompatibilityProposal>(&response) {
            Ok(proposal) => proposal,
            Err(reason) => return Ok(Err(reason)),
        };
        let mut candidate = current.clone();
        let Finding::ModelSupported {
            fact: Fact::TextWireSyntax { short, tail, .. },
        } = &mut candidate.finding
        else {
            return Ok(Err("no_refinable_syntax"));
        };
        match rule {
            ReceiveRule::Trailing
                if tail.is_none() && proposal.tail.is_some() && proposal.short.is_none() =>
            {
                *tail = proposal.tail;
            }
            ReceiveRule::Short
                if short.is_none() && proposal.short.is_some() && proposal.tail.is_none() =>
            {
                *short = proposal.short;
            }
            _ => return Ok(Err("missing_or_out_of_scope_receive_rule")),
        }
        let Some(evidence) = self
            .cited(&proposal.evidence)
            .filter(|_| self.valid_partition(&proposal.evidence, false))
        else {
            return Ok(Err("invalid_evidence_reference"));
        };
        let audit = serde_json::json!({
            "source_context": context,
            "proposal": {"short": proposal.short, "tail": proposal.tail},
            "cited_excerpts": proposal.evidence,
        })
        .to_string();
        let response = ask(REVIEW_RECEIVE_RULE, &audit)?;
        match parse_stage_response::<Audit>(&response) {
            Ok(Audit { entailed: true }) => {}
            Ok(Audit { entailed: false }) => return Ok(Err("semantic_review_rejection")),
            Err(reason) => return Ok(Err(reason)),
        }
        candidate.evidence.extend(evidence);
        Ok(Ok(FormalizationReview {
            position_reviews: Vec::new(),
            fingerprint: self.fingerprint(),
            records: BTreeMap::from([(SYNTAX_RECORD.into(), candidate)]),
        }))
    }

    pub(super) fn bind(
        &self,
        target: &str,
        review: &FormalizationReview,
    ) -> Result<Vec<Node>, String> {
        if review.fingerprint != self.fingerprint() {
            return Err(format!(
                "Saved wire interpretation has different original source for {target}"
            ));
        }
        if review.records.is_empty() {
            return Ok(Vec::new());
        }
        let record = review
            .records
            .get(&record_id(target))
            .filter(|record| review.records.len() == 1 && self.supports(record, false))
            .ok_or_else(|| format!("Invalid recorded wire interpretation for {target}"))?;
        Ok(self
            .witness(record)
            .into_iter()
            .map(|span| Node {
                id: evidence_id(span),
                data: NodeData::Evidence {
                    span: span.clone(),
                    quote: self.source[span.clone()].into(),
                },
            })
            .collect())
    }

    pub(super) fn interpret(
        &self,
        target: &str,
        llm: &LlmCall<'_>,
        issues: &mut Vec<String>,
    ) -> Result<FormalizationReview, LlmCallResult> {
        self.interpret_with(target, issues, |prompt, context| {
            let tokens = llm.max_tokens().min(512);
            let result = if matches!(prompt, RECOVER_SYNTAX_AUDIT | AUDIT_REPAIRED_GRAMMAR) {
                llm.evidence_review(|| {
                    llm.run_text_grammar_step(prompt, context, tokens, message_framing::REVIEW_JSON)
                })
            } else {
                llm.run_semantic_text_step(
                    prompt,
                    context,
                    tokens,
                    matches!(
                        prompt,
                        AUDIT_SHARED
                            | AUDIT_RECEIVE_PROPERTY
                            | AUDIT_MESSAGE
                            | CODEC_AUDIT
                            | message_framing::RECONSTRUCT_SEPARATOR_RULE
                    ),
                )
            };
            match result {
                Err(LlmCallResult::BlankTextCompletion) => Ok(String::new()),
                result => result,
            }
        })
    }

    fn interpret_with<E>(
        &self,
        target: &str,
        issues: &mut Vec<String>,
        mut ask: impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<FormalizationReview, E> {
        let mut review = FormalizationReview {
            position_reviews: Vec::new(),
            fingerprint: self.fingerprint(),
            records: BTreeMap::new(),
        };
        if let Some(record) = self.derived_codec_record() {
            issues.push("selector_propagated_from_catalogue_and_grammar".into());
            review.records.insert(record_id(target), record);
            return Ok(review);
        }
        let request = self.context_with_requirements(&self.numbered(|_| true));
        let result = if self.frame_only {
            let Some(subject) = &self.subject else {
                return Ok(review);
            };
            let proposal = if let Some(candidate) = self.verified_codec_candidate() {
                candidate
            } else {
                let response = ask(CODEC_USE, &request)?;
                match parse_stage_response::<CodecUseProposal>(&response)
                    .and_then(|proposal| self.check_codec_proposal(proposal))
                {
                    Ok(proposal) => proposal,
                    Err(reason) => {
                        issues.push(format!("selector/1/{reason}"));
                        let Some(candidate) = self.operative_selector_candidate() else {
                            return Ok(review);
                        };
                        candidate
                    }
                }
            };
            Some((
                Fact::TextWireUse {
                    message: subject.clone(),
                    syntax: SYNTAX_RECORD.into(),
                    selector: proposal.selector,
                    direction: None,
                },
                proposal.evidence,
                CODEC_AUDIT,
            ))
        } else if let Some(subject) = &self.subject {
            let response = ask(MESSAGE, &request)?;
            let proposal = match parse_stage_response::<MessageProposal>(&response) {
                Ok(proposal) => proposal,
                Err(reason) => {
                    issues.push(format!("selector_and_direction/1/{reason}"));
                    return Ok(review);
                }
            };
            let response = ask(ACTION, &serde_json::json!({
                "selected_declaration": self.declarations.iter().map(|&(start, end)| &self.source[start..end]).collect::<Vec<_>>(),
                "referenced_declarations": self.reports.keys().collect::<Vec<_>>(),
            }).to_string())?;
            let behavior = match parse_stage_response::<ActionProposal>(&response) {
                Ok(ActionProposal::PeriodicReport {
                    report,
                    zero_disables,
                    positive_interval,
                }) => {
                    let Some((entity, _)) = self.reports.get(&report) else {
                        issues.push("message_effect/1/invalid_evidence_reference".into());
                        return Ok(review);
                    };
                    TextMessageBehavior::PeriodicReport {
                        report,
                        report_entity: entity.clone(),
                        zero_disables,
                        positive_interval,
                    }
                }
                Ok(ActionProposal::CodecOnly {}) => TextMessageBehavior::CodecOnly {},
                Err(reason) => {
                    issues.push(format!("message_effect/1/{reason}"));
                    return Ok(review);
                }
            };
            Some((
                Fact::TextWireMessage {
                    message: subject.clone(),
                    syntax: SYNTAX_RECORD.into(),
                    selector: proposal.selector,
                    sender: proposal.sender,
                    receiver: proposal.receiver,
                    behavior,
                },
                proposal.evidence,
                AUDIT_MESSAGE,
            ))
        } else {
            let grammar_context = self.context_with_requirements(
                &self.numbered(|span| self.framing_excerpts.contains(&key(span))),
            );
            let grammar = self.grammar_proposal(&ask(GRAMMAR, &grammar_context)?);
            let grammar = match grammar {
                Ok(grammar) => grammar,
                Err(reason) => {
                    issues.push(format!("grammar/1/{reason}"));
                    match self.grammar_proposal(&ask(RECOVER_GRAMMAR, &grammar_context)?) {
                        Ok(grammar) => grammar,
                        Err(reason) => {
                            issues.push(format!("grammar/2/{reason}"));
                            if let Some(recovered) =
                                self.recover_repaired_grammar(issues, &mut ask)?
                            {
                                review.records.insert(record_id(target), recovered);
                            }
                            return Ok(review);
                        }
                    }
                }
            };
            let integer = self.integer_syntax(&mut ask)?;
            let mut evidence = grammar.evidence;
            evidence.extend(integer.iter().map(|(index, _)| *index));
            let compat = self.receive_compatibility(&mut ask, issues)?;
            evidence.extend(compat.evidence);
            Some((
                Fact::TextWireSyntax {
                    framing: message_framing::RECORD.into(),
                    integer: integer.map(|(_, syntax)| syntax),
                    layout: grammar.layout,
                    comment: grammar.comment,
                    tail: compat.tail,
                    short: compat.short,
                },
                evidence,
                AUDIT_SHARED,
            ))
        };
        let Some((fact, citations, audit)) = result else {
            return Ok(review);
        };
        let Some(mut evidence) = self.cited(&citations) else {
            issues.push("proposal/1/invalid_evidence_reference".into());
            return Ok(review);
        };
        if self.subject.is_some() {
            // The final review checks applicability against the original shared grammar
            // even if the message proposal cites only its local definition.
            evidence.extend(
                self.excerpts
                    .iter()
                    .filter(|span| self.framing_excerpts.contains(&key(span)))
                    .map(evidence_id),
            );
        }
        if let Fact::TextWireMessage {
            behavior: TextMessageBehavior::PeriodicReport { report, .. },
            ..
        } = &fact
        {
            evidence.insert(evidence_id(&self.reports[report].1));
        }
        let mut record = Record {
            evidence,
            requires: self.requirements(),
            finding: Finding::ModelSupported { fact },
        };
        if !self.supports(&record, false) {
            issues.push("proposal/1/unsupported_interpretation".into());
            return Ok(review);
        }
        if !self.audit_stage(&record, audit, "semantic_review", issues, &mut ask)? {
            if let Some(partial) = self.audit_receive_properties(&record, issues, &mut ask)? {
                review.records.insert(record_id(target), partial);
                return Ok(review);
            }
            if let Finding::ModelSupported {
                fact: Fact::TextWireSyntax { tail, short, .. },
            } = &mut record.finding
                && (tail.is_some() || short.is_some())
            {
                *tail = None;
                *short = None;
                record.evidence.retain(|id| {
                    self.framing_excerpts
                        .iter()
                        .any(|&(start, end)| *id == evidence_id(&(start..end)))
                });
                if self.supports(&record, false)
                    && self.audit_stage(&record, audit, "grammar_only_review", issues, &mut ask)?
                {
                    review.records.insert(record_id(target), record);
                    return Ok(review);
                }
            }
            if self.subject.is_none()
                && let Some(recovered) = self.recover_repaired_grammar(issues, &mut ask)?
            {
                review.records.insert(record_id(target), recovered);
            }
            return Ok(review);
        }
        review.records.insert(record_id(target), record);
        Ok(review)
    }

    fn recover_repaired_grammar<E>(
        &self,
        issues: &mut Vec<String>,
        ask: &mut impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<Option<Record>, E> {
        let spans = self
            .excerpts
            .iter()
            .filter(|span| self.framing_excerpts.contains(&key(span)))
            .cloned()
            .collect();
        let edits = message_framing::Offer::verify_wire_repairs(self.source, spans, ask)?;
        if edits.is_empty() {
            return Ok(None);
        }
        let context = self.numbered(|span| self.framing_excerpts.contains(&key(span)));
        let request = format!(
            "Original numbered source\n{context}\nVerified edits\n{}",
            serde_json::json!(edits)
        );
        let Ok(grammar) =
            parse_stage_response::<GrammarProposal>(&ask(REPAIRED_GRAMMAR, &request)?)
        else {
            return Ok(None);
        };
        if (grammar.layout.is_none() && grammar.comment.is_none())
            || !self.valid_partition(&grammar.evidence, true)
        {
            return Ok(None);
        }
        let Some(mut evidence) = self.cited(&grammar.evidence) else {
            return Ok(None);
        };
        for edit in &edits {
            let spans: Vec<Range<usize>> = serde_json::from_value(edit["source_spans"].clone())
                .expect("verified repair source spans");
            evidence.extend(spans.iter().map(evidence_id));
        }
        let record = Record {
            evidence,
            requires: self.requirements(),
            finding: Finding::ModelSupported {
                fact: Fact::TextWireSyntax {
                    framing: message_framing::RECORD.into(),
                    integer: None,
                    layout: grammar.layout,
                    comment: grammar.comment,
                    tail: None,
                    short: None,
                },
            },
        };
        let mut audit = |prompt: &str, data: &str| {
            ask(
                prompt,
                &format!("{data}\nVerified edits\n{}", serde_json::json!(edits)),
            )
        };
        if self.supports(&record, false)
            && self.audit_stage(
                &record,
                AUDIT_REPAIRED_GRAMMAR,
                "repaired_grammar_review",
                issues,
                &mut audit,
            )?
        {
            issues.push(format!(
                "verified_wire_grammar_repairs/{}",
                serde_json::json!(edits)
            ));
            Ok(Some(record))
        } else {
            Ok(None)
        }
    }

    fn audit_receive_properties<E>(
        &self,
        record: &Record,
        issues: &mut Vec<String>,
        ask: &mut impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<Option<Record>, E> {
        let Some(Fact::TextWireSyntax {
            tail: Some(_),
            short: Some(_),
            ..
        }) = record.finding.supported_fact()
        else {
            return Ok(None);
        };
        let mut supported = Vec::new();
        for (review_tail, stage) in [
            (true, "trailing_fields_review"),
            (false, "missing_fields_review"),
        ] {
            let mut candidate = record.clone();
            if let Finding::ModelSupported {
                fact: Fact::TextWireSyntax { tail, short, .. },
            } = &mut candidate.finding
            {
                if review_tail {
                    *short = None;
                } else {
                    *tail = None;
                }
            }
            if self.audit_stage(&candidate, AUDIT_RECEIVE_PROPERTY, stage, issues, ask)? {
                supported.push(candidate);
            }
        }
        if supported.len() > 1 {
            issues.push("receive_compatibility_review/1/contradictory_interpretation".into());
            return Ok(None);
        }
        Ok(supported.pop())
    }

    fn audit_stage<E>(
        &self,
        record: &Record,
        prompt: &str,
        stage: &str,
        issues: &mut Vec<String>,
        ask: &mut impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<bool, E> {
        let Err(reason) = self.audit(record, prompt, ask)? else {
            return Ok(true);
        };
        issues.push(format!("{stage}/1/{reason}"));
        if !matches!(prompt, AUDIT_SHARED | AUDIT_RECEIVE_PROPERTY)
            || !matches!(
                reason,
                "invalid_json"
                    | "invalid_response_schema"
                    | "empty_model_response"
                    | "incomplete_response"
            )
        {
            return Ok(false);
        }
        let mut retry = |_: &str, request: &str| {
            let context = format!("Review criteria\n{prompt}\n{request}");
            ask(RECOVER_SYNTAX_AUDIT, &context)
        };
        match self.audit(record, prompt, &mut retry)? {
            Ok(()) => Ok(true),
            Err(reason) => {
                issues.push(format!("{stage}/2/{reason}"));
                Ok(false)
            }
        }
    }

    fn audit<E>(
        &self,
        record: &Record,
        prompt: &str,
        ask: &mut impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<Result<(), &'static str>, E> {
        let request = serde_json::json!({
            "proposal": record.finding.supported_fact(),
            "original_excerpts": self.witness(record).into_iter()
                .map(|span| &self.source[span.clone()]).collect::<Vec<_>>(),
        })
        .to_string();
        Ok(
            match parse_stage_response::<Audit>(&ask(prompt, &request)?) {
                Ok(Audit { entailed: true }) => Ok(()),
                Ok(Audit { entailed: false }) => Err("semantic_review_rejection"),
                Err(reason) => Err(reason),
            },
        )
    }

    fn grammar_proposal(&self, response: &str) -> Result<GrammarProposal, &'static str> {
        let grammar = parse_stage_response::<GrammarProposal>(response)?;
        if grammar.layout.is_none() || grammar.comment.is_none() {
            return Err("incomplete_response");
        }
        if grammar.evidence.is_empty() || !self.valid_partition(&grammar.evidence, true) {
            return Err("invalid_evidence_reference");
        }
        Ok(grammar)
    }

    fn receive_compatibility<E>(
        &self,
        ask: &mut impl FnMut(&str, &str) -> Result<String, E>,
        issues: &mut Vec<String>,
    ) -> Result<CompatibilityProposal, E> {
        let empty = || CompatibilityProposal {
            tail: None,
            short: None,
            evidence: Vec::new(),
        };
        if self.excerpts.len() == self.framing_excerpts.len() {
            issues.push("receive_compatibility/0/missing_source_evidence".into());
            return Ok(empty());
        }
        let context = self.numbered(|span| !self.framing_excerpts.contains(&key(span)));
        let parse = |response: &str| {
            let compat = parse_stage_response::<CompatibilityProposal>(response)?;
            if compat.evidence.is_empty() || !self.valid_partition(&compat.evidence, false) {
                return Err("invalid_evidence_reference");
            }
            Ok(compat)
        };
        let mut compat = match parse(&ask(COMPATIBILITY, &context)?) {
            Ok(compat) => compat,
            Err(reason) => {
                issues.push(format!("receive_compatibility/1/{reason}"));
                empty()
            }
        };
        for (prompt, label) in [
            (RECEIVE_TAIL, "trailing_fields"),
            (RECEIVE_SHORT, "missing_fields"),
        ] {
            if (prompt == RECEIVE_TAIL && compat.tail.is_some())
                || (prompt == RECEIVE_SHORT && compat.short.is_some())
            {
                continue;
            }
            match parse(&ask(prompt, &context)?) {
                Ok(focused)
                    if prompt == RECEIVE_TAIL
                        && focused.tail.is_some()
                        && focused.short.is_none() =>
                {
                    compat.tail = focused.tail;
                    compat.evidence.extend(focused.evidence);
                }
                Ok(focused)
                    if prompt == RECEIVE_SHORT
                        && focused.short.is_some()
                        && focused.tail.is_none() =>
                {
                    compat.short = focused.short;
                    compat.evidence.extend(focused.evidence);
                }
                Ok(_) => issues.push(format!("{label}/1/incomplete_or_out_of_scope_response")),
                Err(reason) => issues.push(format!("{label}/1/{reason}")),
            }
        }
        Ok(compat)
    }

    fn valid_partition(&self, citations: &[usize], framing: bool) -> bool {
        citations.iter().all(|index| {
            index
                .checked_sub(1)
                .and_then(|i| self.excerpts.get(i))
                .is_some_and(|span| self.framing_excerpts.contains(&key(span)) == framing)
        })
    }

    fn integer_syntax<E>(
        &self,
        ask: &mut impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<Option<(usize, IntegerSyntax)>, E> {
        let candidates: Vec<_> = self
            .excerpts
            .iter()
            .enumerate()
            .filter_map(|(index, span)| {
                if !self.framing_excerpts.contains(&key(span)) {
                    return None;
                }
                let productions: Vec<_> = self.source[span.clone()]
                    .lines()
                    .filter(|line| {
                        line.split_once("::=").is_some_and(|(name, _)| {
                            ["int", "natural", "digit", "decimal", "sign"]
                                .iter()
                                .any(|token| {
                                    contains_source_token(&name.to_ascii_lowercase(), token)
                                })
                        })
                    })
                    .collect();
                (!productions.is_empty()).then_some((index + 1, productions.join("\n")))
            })
            .collect();
        let [(index, source)] = candidates.as_slice() else {
            return Ok(None);
        };
        let response = ask(INTEGER, source)?;
        let syntax = match strip_code_fences(&response).trim() {
            "signed_decimal" => Some(IntegerSyntax::SignedDecimal),
            "unsigned_decimal" => Some(IntegerSyntax::UnsignedDecimal),
            _ => None,
        };
        Ok(syntax.map(|syntax| (*index, syntax)))
    }
}

pub(super) const DECIMAL_RECORD: &str = "message_semantic:document_text_decimal_syntax";

fn grammar_line(line: &str) -> Option<(&str, &str)> {
    let (left, right) = line.split_once("::=")?;
    let left = left.trim().strip_prefix('<')?;
    // Some original text conversions omit the closing nonterminal marker.
    let name = left.strip_suffix('>').unwrap_or(left);
    (!name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphabetic()))
        .then_some((name, right))
}

fn compact_production(body: &str) -> String {
    let mut quoted = false;
    body.chars()
        .filter(|&character| {
            if character == '\'' {
                quoted = !quoted;
            }
            quoted || !character.is_ascii_whitespace()
        })
        .collect()
}

fn decimal_separator(grammar: &str, integer_syntax: IntegerSyntax) -> Option<u8> {
    let rules = grammar.lines().filter_map(grammar_line).collect::<Vec<_>>();
    let mut separators = BTreeSet::new();
    for (name, body) in &rules {
        if !matches!(*name, "decimal" | "float") {
            continue;
        }
        let body = compact_production(body);
        let (with_fraction, without_fraction) = body.split_once('|')?;
        let integer = without_fraction.strip_prefix('<')?.strip_suffix('>')?;
        let (mark, natural) = with_fraction
            .strip_prefix(without_fraction)?
            .split_once('\'')?;
        let (separator, digits) = natural.split_once('\'')?;
        let [separator] = separator.as_bytes() else {
            return None;
        };
        if !mark.is_empty()
            || !separator.is_ascii_punctuation()
            || *separator == b'-'
            || *separator == b'\''
        {
            return None;
        }
        let natural = digits.strip_prefix('<')?.strip_suffix('>')?;
        let integer_body = match integer_syntax {
            IntegerSyntax::SignedDecimal => format!("'-'<{natural}>|<{natural}>"),
            IntegerSyntax::UnsignedDecimal => format!("<{natural}>"),
        };
        let agrees_with = |name, expected: &str| {
            let mut candidates = rules.iter().filter(|(candidate, _)| *candidate == name);
            candidates
                .next()
                .is_some_and(|(_, body)| compact_production(body) == expected)
                && candidates.all(|(_, body)| compact_production(body) == expected)
        };
        if !agrees_with(integer, &integer_body) {
            return None;
        }
        let natural_digits = format!("<digit>|<digit><{natural}>");
        if !agrees_with(natural, &natural_digits) {
            return None;
        }
        separators.insert(*separator);
    }
    (separators.len() == 1)
        .then(|| separators.first().copied())
        .flatten()
}

pub(super) fn derive_decimal(ir: &SemanticIr) -> Option<Record> {
    let syntax = ir.message_semantics.get(SYNTAX_RECORD)?;
    let Fact::TextWireSyntax {
        integer: Some(integer),
        ..
    } = syntax.finding.supported_fact()?
    else {
        return None;
    };
    let mut separators = BTreeSet::new();
    let evidence = ir
        .graph
        .nodes
        .iter()
        .filter_map(|node| {
            if !syntax.evidence.contains(&node.id) {
                return None;
            }
            let NodeData::Evidence { quote, .. } = &node.data else {
                return None;
            };
            separators.insert(decimal_separator(quote, *integer)?);
            Some(node.id.clone())
        })
        .collect();
    if separators.len() != 1 {
        return None;
    }
    Some(Record {
        evidence,
        requires: BTreeSet::from([SYNTAX_RECORD.into()]),
        finding: Finding::Structural {
            fact: Fact::TextDecimalSyntax {
                syntax: SYNTAX_RECORD.into(),
                fraction_separator: *separators.first()?,
            },
        },
    })
}

#[cfg(test)]
#[path = "../../../../tests/workflows/message_wire_test.rs"]
mod tests;
