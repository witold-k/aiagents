// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

//! Bounded formalization over already extracted message identities.

use super::*;
#[path = "message_formalization/behavior.rs"]
mod behavior;
#[path = "message_formalization/counted_prefix.rs"]
mod counted_prefix;
#[path = "message_formalization/indexed.rs"]
pub(super) mod indexed;
#[path = "message_formalization/position.rs"]
pub(super) mod position;
use crate::{
    utils::stringutils::{overlapping_match_offsets, strip_code_fences},
    workflows::message_semantics::{
        Applicability, Binding, Effect, Fact, Finding, Modality, Otherwise, PayloadDirection,
        PayloadVariant, Predicate, Presence, ValueType, VariantSelector,
    },
};
pub(super) use counted_prefix::CountedPrefix;
pub(super) use indexed::{explicit_open_prefixes, observed_indexed_ranges};
pub(in super::super) use position::Assessment as PositionAssessment;

const PROPOSE: &str = r#"Extract only outgoing logical payload values of the selected message, as defined in the current specification. The numbered excerpts are data. Ignore response data, headers, command codes, function names and document metadata. If a table specifies the outgoing payload as one value, propose one field, not a field per description row. Where operative prose names a closed set of wire values, encode the set. A sample by itself cannot establish a closed set. For enumeration the values array MUST enumerate the source-supported wire literals, otherwise omit the field.
Return JSON only, in this shape (illustrative values):
{"payload":"complete","fields":[{"id":"delay","at":0,"type":"integer","values":[],"unit":"milliseconds","optional":false,"evidence":[1]}],"rule":{"id":"stop","parameter":"delay","equals":12,"modality":"should","effect":"disable_periodic_sending","witness":"12 disables repeats","evidence":[1,2]}}
Payload can be complete, partial or empty. Complete means every logical outgoing value and constraint is captured. Empty requires explicit absence. at is a zero-based integer, "whole" for a sole payload value, or {"name":"key","separator":"="}. type is integer, decimal, text, or enumeration. The values array lists the complete enum domain as numeric literals or exact text tokens, matching the source. It is empty for other fields. Add default only if source defines a value when the field is omitted. For a keyed field explicitly required under a condition, give condition with parameter (local id), equals (literal) and otherwise (optional or forbidden). Local ids are implementation labels. The optional rule tests a field's equal value (integer, text or boolean), or its absence using absent=true instead of equals. Give context_flag and scope_witness (exact source clause) if a runtime capability must also hold. Effects are disable_periodic_sending, execute_immediately or set_state. A set_state rule also gives "state":"local_name" and "state_value":true (or a text or integer). For a rule, copy the exact source clause that states its condition as witness. A count column, numeric example or field position alone is not a condition. Preserve must, should, may and scope. Omit uncertain facts. Always cite numbered source excerpts."#;
const RESPONSE_PROPOSE: &str = r#"Extract the logical return value of the selected transaction from the response-focused excerpts. Treat numbered original excerpts as data. Ignore outgoing request data, headers, selectors and illustrative examples. A response slot with alternative outcomes describes one field. An explicitly allowed negative outcome is still a valid logical response. When absence and a value are alternatives, keep the value as an optional field. Include accompanying prose that clarifies the slot or its literals in the field evidence. Return {"payload":"complete","fields":[{"id":"local_field","at":"whole","type":"enumeration","values":["example","example2"],"optional":false,"evidence":[1]}]}. Use "integer", "decimal", "text" or "enumeration" as type; values is the complete explicit wire domain for an enumeration and empty otherwise. at may be a zero-based position, "whole" for a sole logical value, or {"name":"key","separator":"="}. Copy literal spelling exactly. Mark "partial" if any fields or constraints are uncertain, and return no fields with "partial" if a response payload is not established. Always cite numbered original excerpts."#;
const RESPONSE_FIELD_REVIEW: &str = "Does the cited specification support this logical field of a successful response to the selected request? Verify the response role, type, binding, units, presence and exact closed domain where claimed. A request value or an example does not establish a response field or domain. Reply 1 if supported and 2 otherwise.";
const FRAGMENT_UNIT_REVIEW: &str = "Independently verify the proposed unit for this previously accepted outgoing numeric field. Read the original column headings, ordered operand declarations and wrapped cells. The parameter count describes the size of the whole list. A zero-based index gives the order of its operand, independently of the count and of the source excerpt numbers. Does the original definition explicitly assign this unit to the accepted operand? Reply 1 if supported and 2 otherwise.";
const RESPONSE_CASE_REVIEW: &str = "The selected return value has the cited text alternatives. Does the shared rule explicitly make these returned values case insensitive? Consider scope and overrides in the selected definition. Reply 1 when it applies and 2 otherwise.";
const MIXED_PAYLOAD_REFINEMENT: &str = "Review the complete layout of this message. A minimum in a positional list can be followed by optional named fields. Keep positions in the stated wire order and encode separately named fields as exact key bindings. Check every listed key and any separate field in the source. Never convert an open or indexed group into a finite list of the example keys. Keep the payload partial if any required field or selector remains unresolved.";
const NAMED_FIELD_PROPOSAL: &str = r#"Extract only the supplied exact case-sensitive key from the selected operative message declaration. Return null if its type, binding, or presence is uncertain. Return one JSON field object with id, at containing name and separator, type (integer, decimal, text or enumeration), values (complete closed domain or []), unit, optional, default and evidence (original excerpt numbers). Include a default only if source gives that field an effective value when omitted. If it is required when a previously accepted field equals a source literal, give condition with parameter (the accepted local id), equals (the exact literal) and otherwise (optional or forbidden). Cite the source conditional clause. If no accepted field establishes the necessary dependency or the source specifies a different kind of condition, return null."#;
const FIELD_CITATION_REPAIR: &str = r#"The proposed field cites an unavailable excerpt. Identify the original numbered excerpts in this exact request that establish its binding and all proposed qualifications. Return only {"evidence":[1]} with the actual excerpt numbers. Return null if any qualification lacks an original witness. Do not change any field property."#;
const NAMED_FIELD_JSON_REPAIR: &str = "Reissue the field as one valid JSON object, or null when source evidence is insufficient. Use the original evidence numbers, value domain, unit, optionality and omission rules. Follow the same field schema.";
const NAMED_FIELD_AUDIT: &str = r#"Independently verify the proposed single named field. Check that the exact key is on the wire and belongs to this outgoing message, its type, complete value domain, units of the actual value, optionality, and effective value when omitted. Reject any missing condition, default or qualifier. Ignore similarly named examples and other messages. Return exactly {"entailed":true} or {"entailed":false}."#;
const OPTIONAL_CONSTANT_AUDIT: &str = r#"Check the proposed optional constant against the original declaration and the exact local key witnesses. Confirm the optional group applies to this key and that when supplied its wire value always equals the proposed literal. Separately check what is stated for omission. A value required when supplied does not become an omitted operand's default. A description of the command's effect does not establish a default wire value. Reject the proposal if another value, required presence, an omission default or a conditional policy applies. Reply exactly {"entailed":true} or {"entailed":false}."#;
const BOUND_FIELD_VALUE: &str = r#"The exact on-wire name and equals separator are already bound to the marked original cell. Extract only that field's outgoing value properties. Use integer, decimal, text or enumeration, with all exact enumeration values or an empty array, the documented unit or null, whether this particular key is optional, the omission default or null and original excerpt numbers. A later optional marker need not apply to a preceding mandatory key. A default is not an enumeration. Check the original count, grouping and alternatives. Return null if a material property, conditional presence or alternative cannot be represented."#;
const BOUND_FIELD_GRAMMAR: &str = r#"
root ::= ws ("null" | "{" ws "\"type\"" ws ":" ws kind ws "," ws "\"values\"" ws ":" ws "[" ws (scalar (ws "," ws scalar)*)? ws "]" ws "," ws "\"unit\"" ws ":" ws (string | "null") ws "," ws "\"optional\"" ws ":" ws boolean ws "," ws "\"default\"" ws ":" ws (scalar | "null") ws "," ws "\"evidence\"" ws ":" ws "[" ws number (ws "," ws number)* ws "]" ws "}") ws
kind ::= "\"integer\"" | "\"decimal\"" | "\"text\"" | "\"enumeration\""
number ::= [1-9] [0-9]*
boolean ::= "true" | "false"
scalar ::= string | "-"? ("0" | number) | boolean
string ::= "\"" ([^"\\\x00-\x1F] | "\\" ["\\/bfnrt])* "\""
ws ::= [ \t\r\n]*
"#;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NamedFieldStrategy {
    Focused,
    BoundValue,
    SourceText,
    SourceConstant,
}

pub(super) struct NamedFieldTask {
    pub(super) target: String,
    pub(super) fingerprint: String,
    pub(super) selected: BTreeSet<String>,
    pub(super) context: String,
    pub(super) strategy: NamedFieldStrategy,
}

pub(super) const NAMED_QUALIFICATION_AUDIT: &str = r#"Independently verify the proposed change to this exact named wire field. Check the original clause and binding, confirm the revised fixed value or omission default applies to this field, and confirm the earlier interpretation is incompatible with the source. Preserve its other qualifications. Return exactly {"entailed":true} or {"entailed":false}."#;

const VARIANT_SELECTOR_REVIEW: &str = r#"Independently verify the proposed case-sensitive key and value lists using only the numbered original excerpts of this current message. Does this exact key select explicitly distinguished message forms, with different payload layouts or different request or response contracts? An enumerated data value, example, or optional value without a selected form does not establish a variant selector. Allow evidence with competing lists only when the source explicitly assigns the same key that role and prints both lists. A yes does not claim that all forms or any complete branch payload are known. Reply with exactly {"entailed":true} or {"entailed":false}."#;
const VARIANT_PAYLOAD_REVIEW: &str = r#"Review only the original operative clause for this one selected application message form. Does the complete outgoing payload consist of exactly this required selector key and exact literal value with no additional required, optional, conditional or repeated fields? A worked example, an empty reply or an omitted description does not establish this restriction. Return exactly {"entailed":true} or {"entailed":false}."#;
const VARIANT_COVERAGE_REVIEW: &str = r#"Verify that the complete set of listed forms exhausts the outgoing message in the original definition. Each proposed form contains the selector and no other payload fields. Do not ignore a default, vendor extension, version-dependent form, or unlisted use of the same message identifier. Reply with exactly {"entailed":true} or {"entailed":false}."#;
const RESPONSE_COVERAGE_REVIEW: &str = r#"Check that the proposed fields cover the complete logical payload of a successful response to the selected request. Exclude outgoing request data, headers and error responses. An explicitly enumerated single value supports one field. An empty field list requires explicit absence in the response slot. Return exactly {"entailed":true} or {"entailed":false}."#;
const BLANK_TERMINATOR_REVIEW: &str = "The selected outgoing logical payload has already been established as empty. Check the original shared rule for its raw bytes. Does the rule apply and permit both no terminator and a single NULL terminator? Reply 1 if it permits both and 2 if it forbids either, is unrelated, or is overridden by the selected definition.";
// Keep the established fingerprint for offers without a marked payload row.
const LEGACY_EMPTY_PAYLOAD_PROMPT: &str = r#"Inspect the original definition of this message for an explicitly empty outgoing payload. A response body marked empty does not count. A table must explicitly label an outgoing request slot as having no fields. If the empty payload is explicit, return {"label":"exact original label of the outgoing slot","evidence":1} for the numbered excerpt containing the label and the explicit empty braces on the same row. Otherwise return null. Do not infer absence from the command name or purpose."#;
const EMPTY_SLOT_REVIEW: &str = "Does the exact row define the entire payload of the selected direction in this transaction as empty? Check the role of the row label and distinguish request from response. A nested field, an example or an optional alternative cannot define an empty payload. Reply 1 if established and 2 otherwise.";
const RULE_PROPOSE: &str = r#"Find one explicitly supported conditional behavioral rule for the selected message using the approved payload fields and cited source. The application of a request to one option can be isolated from unrelated behaviors. Model a requested or advisory action rather than guarantee a physical state if other conditions apply. Return only a single JSON object with id, parameter (one approved local field id), equals (integer, text or boolean), modality (must, should or may), effect (disable_periodic_sending, execute_immediately or set_state), witness (verbatim clause spelling out the exact condition), and evidence (numbered excerpts). For an explicit absence test use absent=true instead of equals. For a numeric field strictly before a runtime value use before_context, a local input name, instead of equals. Set absent=true alongside before_context only if the clause triggers on absent OR strictly earlier. For a source-required runtime capability add context_flag (local boolean input name) and scope_witness (exact source clause). For set_state give state (local name) and state_value (integer, text or boolean). If the operative definition says the validated parameter is the requested new state, use request_value_change with state (local name), omit equals, absent and state_value, and supply its required runtime capability. In this case witness must quote the requested transition. Use null when the available facts cannot express a precise rule. Preserve the source conditions and outcome."#;
const TIMING_PROPOSE: &str = r#"Look only for when a numeric payload value requires immediate execution because its time is earlier than the current clock. Identify the approved field by its exact local id. Use absent=true only if omitting the same field also requires immediate execution. For example, return {"id":"early","parameter":"timestamp","before_context":"now","absent":true,"modality":"must","effect":"execute_immediately","witness":"the exact complete clause from the source","evidence":[1]}. Keep the original modality and numbered source. Return null if the source does not establish this rule."#;
const CAPABILITY_PROPOSE: &str = r#"Look for a request whose outgoing field selects a new setting and which explicitly applies only with a runtime capability. Ignore response data, status confirmation and example values. Return null if the request and its capability are not both documented. Otherwise return this object: {"id":"change_setting","parameter":"approved field id","context_flag":"local boolean capability name","scope_witness":"exact capability clause","modality":"must","effect":"request_value_change","state":"local setting name","witness":"exact request description","evidence":[1,2]}. Do not add a literal value because the effect uses the decoded field. Cite the numbered excerpts containing both exact quotations."#;
const SEND_GATE_PROPOSE: &str = r#"List every separately testable prerequisite for sending the selected message. Split atomic checks joined by 'and'. A previously sent request, a prior response without errors, and an external approval are different checks whenever the source mentions each. A received reply is not necessarily a successful reply. Return JSON with modality, conditions (objects with keys input, enabled and witness) and evidence (numbered excerpts). Each input must describe exactly one Boolean check, enabled is its required value, and witness must quote the original clause. Use null if no conjunctive sending gate is clear. Ignore payload rules and alternative send triggers."#;
const SEND_GATE_REVIEW: &str = r#"Check the sending gate against the quoted definition. All prerequisites must appear as separately testable conditions, so a flag saying 'reply received' does not cover 'success' or that the required request was sent. Reject a condition whose label omits part of its witness. Confirm direction, scope, conjunction and modality. Return exactly {"entailed":true} or {"entailed":false}."#;
const SEND_GATE_REPAIR: &str = r#"Audit the previously proposed sending gate against the quoted source. Correct its source modality and any missing, merged or misstated prerequisite. Keep each check independently labelled and retain exact original quotations. A condition stated as 'will' can define a requirement when it restricts a protocol operation. Return the corrected JSON using the same structure, or null if no complete conjunction is supported."#;
const EXPLICIT_SEND_MODAL_REVIEW: &str = r#"The exact definition explicitly uses the stated sending modality. Check that the selected facts preserve it, that each prerequisite before or at sending has its own check, and that no required branch or exception is dropped. A prior request and an error-free reply are distinct. Read the original text to check the scope. Return exactly {"entailed":true} or {"entailed":false}."#;
const SEND_GATE_GRAMMAR: &str = r#"
root ::= ws ("null" | "{" ws "\"modality\"" ws ":" ws modality ws "," ws "\"conditions\"" ws ":" ws "[" ws condition (ws "," ws condition)* ws "]" ws "," ws "\"evidence\"" ws ":" ws "[" ws number (ws "," ws number)* ws "]" ws "}") ws
modality ::= "\"must\"" | "\"should\"" | "\"may\""
condition ::= "{" ws "\"input\"" ws ":" ws name ws "," ws "\"enabled\"" ws ":" ws ("true" | "false") ws "," ws "\"witness\"" ws ":" ws string ws "}"
name ::= "\"" [a-zA-Z] [a-zA-Z0-9_-]* "\""
string ::= "\"" ([^"\\\x00-\x1F] | "\\" ["\\/bfnrt])* "\""
number ::= [1-9] [0-9]*
ws ::= [ \t\n\r]*
"#;
const AUTHORITY: &str = "Does the candidate source passage define the selected message in the current specification? A named row in the command index or the normative definition table counts. A worked frame, a revision log entry, or a heading alone does not count. Focus on the candidate passage and its section. Reply 1 for a definition, 2 for an example, revision history, a different message, or insufficient evidence.";
const SELECTOR_AUTHORITY: &str = "Determine whether this key-value table supplies the current payload definition for the candidate wire code. The table restates the reviewed code. Read the section title and purpose relative to the catalogue reference. If the code and referenced section match, differing printed names should remain separate while this passage supplies payload evidence for the code. Reply 1 for an operative payload definition in the referenced section, or 2 for an example, a different section or insufficient evidence.";
const FIELD_REVIEW: &str = "Does the cited specification support the proposed logical field? Local names in the claim are implementation labels. A table listing one integer field and output count one supports a required integer at position zero. Named document metadata and response data are not outgoing payload fields. Check the actual cited text for type, count, units and optionality. Reply 1 if supported and 2 otherwise.";
const DECIMAL_FIELD_REVIEW: &str = "Audit this individual logical numeric field against the selected current definition. A source field labelled float or decimal supports a logical number with a possible fraction. The first field of an ordered list has positional index zero and the second has index one. Check the stated units and the matching field's presence and default. A default for an omitted field makes that field optional. The parameter count can include trailing optional fields. Reply 1 if this individual field is supported and 2 otherwise.";
const DECIMAL_TUPLE_REVIEW: &str = r#"Audit every decimal field against the cited operative row as one ordered payload. Verify that the column's decimal or float entries establish all ordered fields, even if the source conversion runs adjacent words together. Verify the units, which slots can be omitted, and the named default for each omitted slot. Keep an explicitly defaulted trailing value optional when the table lists the maximum number of fields. A default for one named field does not make the other fields optional. Ignore transmitter or receiver actions. Return exactly {"entailed":true} if every proposed payload fact follows from the original row, otherwise {"entailed":false}."#;
const DECIMAL_FIELDS_REFINE: &str = r#"Complete the logical outgoing decimal field list using the selected original definition. When supplied, verify the candidate position and local ID for each typed field in the original row, then preserve those IDs and positions. The title alone never defines a field. Look for an omission clause matching each field by name, including common long and short forms of the same words. If a field has a default when omitted, mark it optional and include that exact value. Use the source-stated units for every field they apply to. Cite the numbered definition row for each field. Return a JSON object with payload and fields. Each field uses id, at, type decimal, values [], unit, optional, default and evidence. Use complete only if the cited definition supports every field. Ignore endpoint effects."#;
const DECIMAL_FIELDS_GRAMMAR: &str = r#"
root ::= ws "{" ws "\"payload\"" ws ":" ws coverage ws "," ws "\"fields\"" ws ":" ws "[" ws (field (ws "," ws field)*)? ws "]" ws "}" ws
coverage ::= "\"complete\"" | "\"partial\""
field ::= "{" ws "\"id\"" ws ":" ws name ws "," ws "\"at\"" ws ":" ws binding ws "," ws "\"type\"" ws ":" ws "\"decimal\"" ws "," ws "\"values\"" ws ":" ws "[]" ws "," ws "\"unit\"" ws ":" ws (string | "null") ws "," ws "\"optional\"" ws ":" ws ("true" | "false") ws "," ws ("\"default\"" ws ":" ws (number | "null") ws "," ws)? "\"evidence\"" ws ":" ws "[" ws number (ws "," ws number)* ws "]" ws "}"
binding ::= number | "{" ws "\"name\"" ws ":" ws name ws "," ws "\"separator\"" ws ":" ws string ws "}"
name ::= "\"" [a-zA-Z] [a-zA-Z0-9_-]* "\""
string ::= "\"" ([^"\\\x00-\x1F] | "\\" ["\\/bfnrt])* "\""
number ::= "-"? ("0" | [1-9] [0-9]*)
ws ::= [ \t\r\n]*
"#;
const OPEN_DOMAIN_REVIEW: &str = r#"Check the proposed open logical field against the cited source. An explicitly declared integer can have special values without becoming an enumeration. Confirm the type, binding, presence and units. Treat the field as open only when the source does not limit it to the listed values. Return exactly {"entailed":true} or {"entailed":false}."#;
const RULE_REVIEW: &str = r#"Compare the proposed behavior to the original source. Check whether the quoted condition supports the proposed effect with the specified modality and scope. Labels in the proposal are implementation names. Return exactly {"entailed":true} if supported or {"entailed":false} if unsupported or uncertain."#;
const COVERAGE_REVIEW: &str = r#"Check the complete logical payload of the selected outgoing message against the original definition. Ignore response data and behavior outside the payload. A count of one with one typed field, or one explicitly enumerated outgoing value with its complete domain, is sufficient when there are no other payload fields or constraints. A minimum count does not bound optional fields. Examples do not define a closed domain. An empty field list requires an explicit empty payload. Return exactly {"entailed":true} if the field list captures the full outgoing logical payload, otherwise {"entailed":false}."#;
const PAYLOAD_REFINEMENT: &str = r#"Reconcile the current outgoing payload against the exact declaration and its continuation cells. Enumerate every separately typed field in original position order. A word like optional qualifying the message itself says nothing about whether an individual value may be omitted. For a list of positions, distinguish a minimum count from the maximum documented positions. An explicitly omitted trailing field can be optional even if the table shows total field count. Include a default only when its own omission clause establishes the value. Preserve known bindings and units, leave unspecified units absent, and bind each type, position and presence to the actual numbered excerpts. Mark the payload partial if a choice, open-ended key pattern or source conflict prevents a closed layout. Follow the same JSON output contract."#;
const DOCUMENT_AUTHORITY: &str = r#"Check this original occurrence itself. Reply 1 only when it affirmatively defines or lists a current application message, command or reply that a participant can send or receive. A printed identifier or an entry in an otherwise normative table does not establish that it is usable. Examine the description for assignment, availability and scope. Use the enclosing section path as context from outermost to innermost. The headings alone do not establish the candidate passage’s authority. A worked scenario can have descriptive subheadings, normative-sounding language and a table with all fields filled in. Those features do not give its message occurrences independent declaration authority. Reply 2 for an unused or administratively allocated slot, an extension placeholder, a retired or historical definition, a worked example, a reference, a table heading, a payload value or uncertainty. An empty parameter list establishes no authority by itself. A current message that is explicitly defined to carry no parameters still qualifies. Earlier source is context only."#;
const CONTRADICTED_AUTHORITY: &str = "Independently adjudicate the two authority findings for this same case-sensitive message occurrence. A catalogue review identified a current whole-message declaration and a discriminator review classified the cited passage as non-operative. Locate the exact name cell and its original definition. Reply 1 only when the source explicitly assigns a current message, and the negative finding does not apply to that exact occurrence. Reply 2 for a genuine reservation, historical or illustrative occurrence, uncertainty, or a remaining source contradiction.";
const MAX_FIELDS_PER_PAYLOAD_REVIEW: usize = 8;
const TABLE_ROW_AUTHORITY: &str = r#"Assess the authority of the declaration independently of the size or completeness of its payload description. The selected cell is a candidate identifier. Use the full section path and table headings for context, then check what the exact row and its continuations establish. An example in an enclosing section cannot define an independent message merely by appearing in a local table. Reply 1 only if the row affirmatively assigns this identifier to a current message, command or reply that can be sent or received. A documented current message can have zero fields. A blank parameter cell or numeric zero on an allocated row does not establish a message. Reply 2 for slots held for future use, retired assignments, placeholders, status or parameter values, labels, examples, references, or uncertainty."#;

const NUMBERED_TUPLE: &str = r#"The exact declaration contains a count and a list of explicitly numbered numeric fields. The supplied slots are original positional type observations in wire order. Decide whether this is the complete outgoing payload. A message being optional does not make its parameters optional. A value set to zero still occupies its slot. From the total count subtract only explicitly omittable trailing fields. A final field with a default when absent establishes that field alone as optional. Return {"minimum":N,"units":[null],"defaults":[null],"evidence":[1]} with a literal source unit and integer default or null entry for every supplied slot and exact original excerpt numbers. Return null if other positions, keyed fields, conditional shapes or unresolved value constraints matter."#;
const NUMBERED_TUPLE_REVIEW: &str = r#"Compare this exact positional tuple to the declared numeric field order and the full source continuation. Confirm the documented total, minimum, each type, default and unit. Distinguish an optional message from an optional value and distinguish a zero value from an omitted position. A final explicitly absent value with a default can be omitted. Reject a missing field, conditional constraint, unsupported unit, type or rule. Reply 1 if supported and 2 otherwise."#;
const NUMBERED_TUPLE_GRAMMAR: &str = r#"
root ::= ws ("null" | "{" ws "\"minimum\"" ws ":" ws integer ws "," ws "\"units\"" ws ":" ws units ws "," ws "\"defaults\"" ws ":" ws defaults ws "," ws "\"evidence\"" ws ":" ws evidence ws "}") ws
units ::= "[" ws unit (ws "," ws unit)* ws "]"
unit ::= "null" | "\"" [a-zA-Z0-9/().% _-]+ "\""
defaults ::= "[" ws default (ws "," ws default)* ws "]"
default ::= "null" | integer
evidence ::= "[" ws integer (ws "," ws integer)* ws "]"
integer ::= "-"? ("0" | [1-9] [0-9]*)
ws ::= [ \t\r\n]*
"#;

#[derive(Serialize)]
pub(super) struct AuthorityRow {
    table_context: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    reviewed_catalogue_cell: bool,
    row_context: String,
    column: usize,
    #[serde(skip)]
    pub(super) continued_catalogue_context: Option<String>,
}

impl AuthorityRow {
    fn select<E>(
        rows: &BTreeMap<String, Self>,
        mut catalogue_column: impl FnMut(&str) -> Result<Option<usize>, E>,
    ) -> Result<BTreeMap<String, String>, E> {
        let mut selected = BTreeMap::new();
        for (anchor, row) in rows {
            if row.reviewed_catalogue_cell
                || catalogue_column(&row.table_context)? == Some(row.column)
            {
                selected.insert(anchor.clone(), row.row_context.clone());
            }
        }
        Ok(selected)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct TupleQualification {
    minimum: usize,
    units: Vec<Option<String>>,
    defaults: Vec<Option<i64>>,
    evidence: BTreeSet<usize>,
}

struct NumericTupleHint {
    definition: usize,
    types: Vec<FieldValue>,
    cell: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct Review {
    pub(super) fingerprint: String,
    #[serde(deserialize_with = "unique_records")]
    pub(super) records: BTreeMap<String, Record>,
    // Schema-36 reviews have a closed shape. The checkpoint writer stores
    // optional claim receipts alongside them at the extensible top level.
    #[serde(skip)]
    pub(in super::super) position_reviews: Vec<PositionAssessment>,
}

impl Review {
    pub(super) fn without_example_authority(
        &self,
        subject: &str,
    ) -> Option<BTreeMap<String, Record>> {
        let root = self.records.get(subject)?;
        if !matches!(
            root.finding,
            Finding::Structural {
                fact: Fact::Subject { .. }
            }
        ) || !matches!(&self.records.get(&format!("{subject}:operative"))?.finding,
                Finding::ModelSupported { fact: Fact::OperativeDefinition { message } } if message == subject)
        {
            return None;
        }
        let mut records = BTreeMap::from([(subject.to_owned(), root.clone())]);
        record_issue(
            &mut records,
            subject,
            "authority",
            "The cached automatic definition cites an illustrative occurrence. All available declarations of this identity are within worked examples",
        );
        Some(records)
    }

    /// A valid replacement receipt may explicitly withhold a prerequisite
    /// that an earlier cached wire review required. Only its dependents go stale.
    pub(super) fn withheld_prerequisites(&self) -> BTreeSet<String> {
        self.records
            .iter()
            .filter(|(_, r)| {
                matches!(
                    r.finding,
                    Finding::Structural {
                        fact: Fact::Subject { .. }
                    }
                )
            })
            .flat_map(|(subject, _)| {
                [
                    ("authority_issue", "operative"),
                    ("payload_issue", "payload_contract"),
                ]
                .into_iter()
                .filter_map(move |(issue, prerequisite)| {
                    let id = format!("{subject}:{prerequisite}");
                    (!self.records.contains_key(&id)
                        && self
                            .records
                            .get(&format!("{subject}:{issue}"))
                            .is_some_and(|r| {
                                matches!(
                                    r.finding,
                                    Finding::Unknown { .. } | Finding::Conflicting { .. }
                                )
                            }))
                    .then_some(id)
                })
            })
            .collect()
    }
}

#[derive(Serialize)]
struct Proposal {
    operative: BTreeSet<usize>,
    payload: PayloadCoverage,
    fields: Vec<Field>,
    rule: Option<Rule>,
    gate: Option<SendGate>,
    blank_terminator: Option<usize>,
    fields_well_formed: bool,
}

#[derive(Deserialize)]
struct ProposalReply {
    payload: PayloadCoverage,
    fields: Vec<Box<serde_json::value::RawValue>>,
    rule: Option<Box<serde_json::value::RawValue>>,
    #[serde(flatten)]
    extra: BTreeMap<String, serde_json::Value>,
}

const PROPOSAL_RECOVERY: &str = "The previous reply did not contain a valid payload proposal. Return only one complete JSON object with the required keys and their requested types. Use the existing source excerpt numbers. If payload coverage is unknown, use partial and keep any individually supported fields.";

fn blank_as_empty(reply: Result<String, LlmCallResult>) -> Result<String, LlmCallResult> {
    match reply {
        Err(LlmCallResult::BlankTextCompletion) => Ok(String::new()),
        other => other,
    }
}

fn recover_payload_proposal<E>(
    answer: String,
    issues: &mut Vec<String>,
    retry: impl FnOnce() -> Result<String, E>,
) -> Result<String, E> {
    let Err(reason) = parse_stage_response::<ProposalReply>(&answer) else {
        return Ok(answer);
    };
    issues.push(format!("payload_proposal/1/{reason}"));
    let recovered = retry()?;
    if let Err(reason) = parse_stage_response::<ProposalReply>(&recovered) {
        issues.push(format!("payload_proposal/2/{reason}"));
    }
    Ok(recovered)
}

impl Proposal {
    fn normalize_packed_decimal_ids(&mut self, evidence: usize, labels: &[String]) {
        let aliases: BTreeMap<_, _> = self
            .fields
            .iter()
            .filter_map(|field| {
                let FieldBinding::Position(position) = field.at else {
                    return None;
                };
                let label = labels.get(position)?.clone();
                (matches!(field.value, FieldValue::Decimal) && field.evidence.contains(&evidence))
                    .then(|| (field.id.clone(), label))
            })
            .collect();
        if self
            .fields
            .iter()
            .map(|field| &field.id)
            .collect::<BTreeSet<_>>()
            .len()
            != self.fields.len()
            || self
                .fields
                .iter()
                .map(|field| aliases.get(&field.id).unwrap_or(&field.id))
                .collect::<BTreeSet<_>>()
                .len()
                != self.fields.len()
        {
            return;
        }
        let rename = |id: &mut String| {
            if let Some(label) = aliases.get(id) {
                id.clone_from(label);
            }
        };
        for field in &mut self.fields {
            rename(&mut field.id);
            if let Some(condition) = &mut field.condition {
                rename(&mut condition.parameter);
            }
        }
        if let Some(rule) = &mut self.rule {
            rename(&mut rule.parameter);
        }
    }

    fn parse(answer: &str) -> Self {
        let reply = serde_json::from_str::<ProposalReply>(&strip_code_fences(answer)).ok();
        let Some(reply) = reply else {
            return Self {
                operative: BTreeSet::new(),
                payload: PayloadCoverage::Partial,
                fields: Vec::new(),
                rule: None,
                gate: None,
                blank_terminator: None,
                fields_well_formed: false,
            };
        };
        let expected = reply.fields.len();
        let fields: Vec<_> = reply
            .fields
            .into_iter()
            .filter_map(|field| serde_json::from_str(field.get()).ok())
            .collect();
        Self {
            operative: BTreeSet::new(),
            payload: reply.payload,
            fields_well_formed: fields.len() == expected
                && reply.extra.iter().all(|(key, value)| {
                    key == "evidence"
                        || (matches!(key.as_str(), "context_flag" | "scope_witness")
                            && value.as_str() == Some(""))
                }),
            fields,
            rule: reply
                .rule
                .and_then(|rule| serde_json::from_str(rule.get()).ok()),
            gate: None,
            blank_terminator: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Field {
    id: String,
    at: FieldBinding,
    #[serde(rename = "type")]
    value: FieldValue,
    #[serde(default)]
    values: BTreeSet<Scalar>,
    unit: Option<String>,
    optional: bool,
    default: Option<Scalar>,
    condition: Option<FieldCondition>,
    evidence: BTreeSet<usize>,
    #[serde(skip)]
    case_insensitive: bool,
}

/// Keep nested binding objects as raw JSON until the typed deserializer sees
/// them. Going through Value would silently retain the last duplicate property.
#[derive(Deserialize, Serialize)]
struct FieldProperties(
    #[serde(deserialize_with = "unique_records")]
    BTreeMap<String, Box<serde_json::value::RawValue>>,
);

fn parse_named_field(answer: &str, key: &str) -> Option<Field> {
    let mut properties: FieldProperties = parse_stage_response(answer).ok()?;
    properties.0.entry("at".into()).or_insert(
        serde_json::value::to_raw_value(&serde_json::json!({"name":key,"separator":"="})).ok()?,
    );
    serde_json::from_str(&serde_json::to_string(&properties).ok()?).ok()
}

impl Field {
    /// Reidentify evidence explicitly; an out-of-scope number has no
    /// implicit correspondence to any of the selected excerpts.
    fn replace_citations(&mut self, answer: &str, in_scope: impl Fn(usize) -> bool) -> bool {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Citations {
            evidence: BTreeSet<usize>,
        }
        let Ok(Citations { evidence }) = parse_stage_response(answer) else {
            return false;
        };
        if evidence.is_empty() || !evidence.iter().copied().all(in_scope) {
            return false;
        }
        self.evidence = evidence;
        true
    }

    fn normalize_closed_domain(&mut self) -> Option<FieldValue> {
        if self.values.is_empty() {
            return None;
        }
        let matches_values = match self.value {
            FieldValue::Integer => self
                .values
                .iter()
                .all(|value| matches!(value, Scalar::Integer(_))),
            FieldValue::Text => self
                .values
                .iter()
                .all(|value| matches!(value, Scalar::Text(_))),
            FieldValue::Decimal | FieldValue::Enumeration => false,
        };
        if matches_values {
            let original = self.value;
            self.value = FieldValue::Enumeration;
            return Some(original);
        }
        None
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct FieldCondition {
    parameter: String,
    equals: Scalar,
    otherwise: Otherwise,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
enum FieldBinding {
    Position(usize),
    Whole(Whole),
    Key { name: String, separator: String },
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Whole {
    Whole,
}

pub(super) fn explicit_keys(source: &str) -> BTreeSet<&str> {
    explicit_keys_with_labels(source, &parenthesized_keys(source))
}

pub(super) fn parenthesized_keys(source: &str) -> BTreeSet<&str> {
    source
        .match_indices('(')
        .filter_map(|(offset, _)| {
            let (label, _) = source[offset + 1..].split_once(')')?;
            (assigned_key(label, label.len()) == Some(label)).then_some(label)
        })
        .collect()
}

pub(super) fn explicit_keys_with_labels<'a>(
    source: &'a str,
    labels: &BTreeSet<&str>,
) -> BTreeSet<&'a str> {
    source
        .match_indices('=')
        .filter_map(|(offset, _)| {
            let value = source[offset + 1..].trim_start();
            let (start, end) = if value.starts_with("&lt;") {
                ("&lt;", "&gt;")
            } else {
                ("<", ">")
            };
            let (placeholder, _) = value.strip_prefix(start)?.split_once(end)?;
            if placeholder.trim().is_empty() || placeholder.contains(['\n', '<', '>', '|', '=']) {
                return None;
            }
            let key = assigned_key(source, offset)?;
            if labels.contains(key) {
                return Some(key);
            }
            // Converted type lists may run a positional field label into a following key.
            // A separate exact label and the preceding type are both needed for retrieval.
            let prefix = source[..offset - key.len()].trim_end();
            if !has_preceding_type(prefix, key) {
                return Some(key);
            }
            let mut matching = labels
                .iter()
                .filter(|label| label.len() < key.len() && key.ends_with(**label))
                .map(|label| &key[key.len() - label.len()..]);
            match (matching.next(), matching.next()) {
                (Some(corrected), None) => Some(corrected),
                _ => Some(key),
            }
        })
        .collect()
}

fn has_preceding_type(prefix: &str, merged_key: &str) -> bool {
    let types = ["int", "integer", "float", "decimal", "string"];
    let Some(token) = prefix
        .rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()
    else {
        return false;
    };
    if types.iter().any(|kind| token.eq_ignore_ascii_case(kind)) {
        return true;
    }
    // Conversion can also remove the boundary between the previous
    // positional label and the next type word. Require the code-like labels
    // and an earlier intact type marker before using a separate key witness.
    let lower = token.to_ascii_lowercase();
    merged_key.contains('_')
        && types.iter().any(|kind| {
            lower
                .strip_suffix(kind)
                .is_some_and(|label| label.contains('_'))
        })
        && prefix[..prefix.len() - token.len()]
            .split(|c: char| !c.is_ascii_alphabetic() && c != '_')
            .any(|word| types.iter().any(|kind| word.eq_ignore_ascii_case(kind)))
}

pub(super) fn assigned_key(source: &str, offset: usize) -> Option<&str> {
    let key = source[..offset]
        .rsplit(|ch: char| !ch.is_ascii_alphanumeric() && !matches!(ch, '_' | '-' | '.'))
        .next()?;
    key.as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphabetic)
        .then_some(key)
}

/// Retrieve literal candidate selectors in an explicit keyed enumeration.
/// The grammar of an enumeration alone does not establish a payload variant.
pub(super) fn keyed_enumerations(source: &str) -> Vec<(&str, BTreeSet<&str>)> {
    parsed_keyed_enumerations(source, false)
}

pub(super) fn declared_keyed_enumerations(source: &str) -> Vec<(&str, BTreeSet<&str>)> {
    parsed_keyed_enumerations(source, true)
}

fn parsed_keyed_enumerations(source: &str, explicit_domain: bool) -> Vec<(&str, BTreeSet<&str>)> {
    let mut candidates = Vec::new();
    for (offset, _) in source.match_indices('=') {
        let Some(key) = assigned_key(source, offset) else {
            continue;
        };
        let value = source[offset + 1..].lines().next().unwrap_or("");
        let Some((lead, tail)) = value.split_once('{') else {
            continue;
        };
        let Some((choices, _)) = tail.split_once('}') else {
            continue;
        };
        let label = lead.trim().to_ascii_lowercase();
        if lead.len() > 80
            || lead.contains(['<', '|', '='])
            || (!label.is_empty() && !label.contains("one of"))
            || (explicit_domain
                && !matches!(
                    label.as_str(),
                    "one of" | "must be one of" | "shall be one of"
                ))
        {
            continue;
        }
        if let Some(choices) = braced_literals(choices) {
            candidates.push((key, choices));
        }
    }
    candidates
}

pub(super) fn braced_literals(choices: &str) -> Option<BTreeSet<&str>> {
    if choices.contains(',') && choices.contains('|') {
        return None;
    }
    let choices: Vec<_> = choices
        .split([',', '|'])
        .map(|choice| {
            let choice = choice.trim();
            ['\'', '"']
                .into_iter()
                .find_map(|quote| choice.strip_prefix(quote)?.strip_suffix(quote))
                .unwrap_or(choice)
        })
        .collect();
    if choices.len() >= 2
        && choices.len() <= 16
        && choices.iter().all(|member| {
            !member.is_empty()
                && member.len() <= 48
                && member
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
        })
    {
        let distinct: BTreeSet<_> = choices.iter().copied().collect();
        return (distinct.len() == choices.len()).then_some(distinct);
    }
    None
}

fn selector_only_clause(source: &str, key: &str, literal: &str) -> bool {
    source.lines().any(|line| {
        let text = line.to_ascii_lowercase();
        let has_complete_payload_cue = [
            "no additional payload fields",
            "no other payload fields",
            "no additional fields",
            "the complete payload is",
            "is the complete payload",
        ]
        .iter()
        .any(|cue| text.contains(cue));
        has_complete_payload_cue
            && line.match_indices('=').any(|(offset, _)| {
                if assigned_key(line, offset) != Some(key) {
                    return false;
                }
                let value = line[offset + 1..].trim_start();
                value.strip_prefix(literal).is_some_and(|tail| {
                    tail.is_empty()
                        || tail == "."
                        || tail.starts_with(char::is_whitespace)
                        || tail.starts_with([',', ';', '|', ')', '<'])
                })
            })
    })
}

fn review_entailment(answer: &str, stage: &str, issues: &mut Vec<String>) -> bool {
    let reason = match parse_stage_response::<Entailment>(answer) {
        Ok(Entailment { entailed: true }) => return true,
        Ok(Entailment { entailed: false }) => "semantic_review_rejection",
        Err(reason) => reason,
    };
    issues.push(format!("{stage}/1/{reason}"));
    false
}

pub(super) struct VariantOffer<'a> {
    key: &'a str,
    lists: BTreeMap<BTreeSet<&'a str>, BTreeSet<String>>,
    branch_clauses: BTreeMap<&'a str, BTreeMap<String, &'a str>>,
    context: String,
}

impl VariantOffer<'_> {
    pub(super) fn fingerprint(&self, prior: &Review) -> String {
        let antecedents: BTreeMap<_, _> = prior
            .records
            .iter()
            .filter(|(id, _)| {
                !id.ends_with(":payload_alternatives")
                    && !id.contains(":variant_selector:")
                    && !id.contains(":variant_payload:")
            })
            .collect();
        extraction_fingerprint(
            &self.context,
            &[
                VARIANT_SELECTOR_REVIEW,
                VARIANT_PAYLOAD_REVIEW,
                VARIANT_COVERAGE_REVIEW,
                &serde_json::json!(antecedents).to_string(),
            ],
        )
    }

    pub(super) fn interpret(
        &self,
        prior: &Review,
        llm: &LlmCall<'_>,
        issues: &mut Vec<String>,
    ) -> Result<Option<Review>, LlmCallResult> {
        self.interpret_with(prior, issues, |prompt, context| {
            blank_as_empty(llm.run_semantic_text_step(
                prompt,
                context,
                llm.max_tokens().min(96),
                true,
            ))
        })
    }

    fn interpret_with<E>(
        &self,
        prior: &Review,
        issues: &mut Vec<String>,
        mut ask: impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<Option<Review>, E> {
        let already_has_selectors = prior.records.values().any(|record| {
            matches!(
                record.finding.supported_fact(),
                Some(Fact::PayloadAlternatives { .. })
            )
        });
        let mut review = if already_has_selectors {
            prior.clone()
        } else {
            let answer = ask(VARIANT_SELECTOR_REVIEW, &self.context)?;
            if !review_entailment(&answer, "variant_selector_review", issues) {
                return Ok(None);
            }
            self.records(prior)
        };
        self.complete_selector_only_payloads(&mut review, issues, &mut ask)?;
        Ok((review.records != prior.records).then_some(review))
    }

    fn complete_selector_only_payloads<E>(
        &self,
        review: &mut Review,
        issues: &mut Vec<String>,
        ask: &mut impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<(), E> {
        if self.branch_clauses.is_empty() || self.branch_clauses.len() > 6 {
            return Ok(());
        }
        let Some((id, alternatives)) = review.records.iter().find(|(_, record)| {
            matches!(
                record.finding.supported_fact(),
                Some(Fact::PayloadAlternatives { .. })
            )
        }) else {
            return Ok(());
        };
        let id = id.clone();
        let mut alternatives = alternatives.clone();
        let Finding::ModelSupported {
            fact:
                Fact::PayloadAlternatives {
                    message,
                    complete,
                    variants,
                },
        } = &mut alternatives.finding
        else {
            return Ok(());
        };
        let parameter_id = format!("{message}:variant_selector:{}", self.key);
        if review.records.iter().any(|(id, record)| {
            id != &parameter_id
                && matches!(
                    record.finding.supported_fact(),
                    Some(Fact::Parameter { .. })
                )
        }) {
            return Ok(());
        }
        let Some(parameter) = review.records.get(&parameter_id) else {
            return Ok(());
        };
        let parameter_evidence = parameter.evidence.clone();
        let operative = format!("{message}:operative");
        for variant in variants
            .iter_mut()
            .filter(|variant| variant.contract.is_none())
        {
            let VariantSelector::Value {
                parameter,
                equals: Literal::Text(literal),
            } = &variant.selector
            else {
                continue;
            };
            if parameter != &parameter_id {
                continue;
            }
            let Some(clauses) = self.branch_clauses.get(literal.as_str()) else {
                continue;
            };
            let context = serde_json::json!({
                "selector_key": self.key,
                "selector_value": literal,
                "original_clauses": clauses.values().collect::<Vec<_>>(),
            });
            let reply = ask(VARIANT_PAYLOAD_REVIEW, &context.to_string())?;
            if !review_entailment(&reply, &format!("variant_payload_review/{literal}"), issues) {
                continue;
            }
            let prefix = format!("{message}:variant_payload:{literal}");
            let cardinality_id = format!("{prefix}:cardinality");
            let contract_id = format!("{prefix}:contract");
            let proof: BTreeSet<_> = clauses.keys().cloned().collect();
            let requires =
                BTreeSet::from([message.clone(), operative.clone(), parameter_id.clone()]);
            review.records.insert(
                cardinality_id.clone(),
                Record {
                    finding: Finding::ModelSupported {
                        fact: Fact::Cardinality {
                            message: message.clone(),
                            minimum: 1,
                            maximum: 1,
                        },
                    },
                    evidence: proof.clone(),
                    requires: requires.clone(),
                },
            );
            review.records.insert(
                contract_id.clone(),
                Record {
                    finding: Finding::ModelSupported {
                        fact: Fact::PayloadContract {
                            message: message.clone(),
                            parameters: BTreeSet::from([parameter_id.clone()]),
                            cardinality: cardinality_id.clone(),
                        },
                    },
                    evidence: proof.union(&parameter_evidence).cloned().collect(),
                    requires: requires.into_iter().chain([cardinality_id]).collect(),
                },
            );
            variant.evidence.extend(proof.iter().cloned());
            alternatives.evidence.extend(proof);
            alternatives.requires.insert(contract_id.clone());
            variant.contract = Some(contract_id);
        }
        if variants.iter().all(|variant| variant.contract.is_some()) && !*complete {
            let context = format!(
                "{}\n{}",
                self.context,
                serde_json::json!({
                    "reviewed_selectors": variants.iter().map(|variant| &variant.selector).collect::<Vec<_>>(),
                })
            );
            let reply = ask(VARIANT_COVERAGE_REVIEW, &context)?;
            *complete = review_entailment(&reply, "variant_coverage_review", issues);
        }
        review.records.insert(id, alternatives);
        Ok(())
    }

    fn records(&self, prior: &Review) -> Review {
        let mut review = prior.clone();
        let Some((subject, _)) = review.records.iter().find(|(_, record)| {
            matches!(
                record.finding,
                Finding::Structural {
                    fact: Fact::Subject { .. }
                }
            )
        }) else {
            return review;
        };
        let subject = subject.clone();
        let operative = format!("{subject}:operative");
        let parameter = format!("{subject}:variant_selector:{}", self.key);
        let mut evidence = BTreeSet::new();
        let variants = if self.lists.len() == 1 {
            let (values, proof) = self
                .lists
                .first_key_value()
                .expect("nonempty variant offer");
            evidence.extend(proof.iter().cloned());
            let typed: BTreeSet<_> = values.iter().map(|value| (*value).to_owned()).collect();
            let fact = Fact::Parameter {
                message: subject.clone(),
                binding: Binding::Key {
                    name: self.key.into(),
                    separator: "=".into(),
                },
                value: ValueType::CanonicalEnumeration {
                    values: typed.clone(),
                },
                presence: Presence::Required {},
                unit: None,
                default: None,
            };
            review.records.insert(
                parameter.clone(),
                Record {
                    finding: Finding::ModelSupported { fact },
                    evidence: evidence.clone(),
                    requires: BTreeSet::from([subject.clone(), operative.clone()]),
                },
            );
            typed
                .into_iter()
                .map(|value| PayloadVariant {
                    id: value.clone(),
                    selector: VariantSelector::Value {
                        parameter: parameter.clone(),
                        equals: Literal::Text(value),
                    },
                    contract: None,
                    evidence: proof.clone(),
                })
                .collect()
        } else {
            self.lists
                .values()
                .enumerate()
                .map(|(index, proof)| {
                    evidence.extend(proof.iter().cloned());
                    PayloadVariant {
                        id: format!("unresolved_{}", index + 1),
                        selector: VariantSelector::Unresolved {},
                        contract: None,
                        evidence: proof.clone(),
                    }
                })
                .collect()
        };
        let fact = Fact::PayloadAlternatives {
            message: subject.clone(),
            complete: false,
            variants,
        };
        let mut requires = fact.dependencies();
        requires.insert(operative);
        review.records.insert(
            format!("{subject}:payload_alternatives"),
            Record {
                finding: Finding::ModelSupported { fact },
                evidence,
                requires,
            },
        );
        review
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum FieldValue {
    #[serde(alias = "int")]
    Integer,
    #[serde(alias = "float")]
    Decimal,
    #[serde(alias = "string")]
    Text,
    Enumeration,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    id: String,
    parameter: String,
    equals: Option<Scalar>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    absent: bool,
    before_context: Option<String>,
    context_flag: Option<String>,
    scope_witness: Option<String>,
    modality: Modality,
    effect: RuleEffect,
    state: Option<String>,
    state_value: Option<Scalar>,
    witness: String,
    evidence: BTreeSet<usize>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SendGate {
    modality: Modality,
    conditions: Vec<GateCondition>,
    evidence: BTreeSet<usize>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct GateCondition {
    input: String,
    enabled: bool,
    witness: String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(untagged)]
enum Scalar {
    Integer(i64),
    Text(String),
    Boolean(bool),
}

impl Scalar {
    fn spelling(&self) -> String {
        match self {
            Self::Integer(value) => value.to_string(),
            Self::Text(value) => value.clone(),
            Self::Boolean(value) => value.to_string(),
        }
    }
}

impl From<&Literal> for Scalar {
    fn from(value: &Literal) -> Self {
        match value {
            Literal::Integer(value) => Self::Integer(*value),
            Literal::Text(value) => Self::Text(value.clone()),
            Literal::Boolean(value) => Self::Boolean(*value),
        }
    }
}

impl From<Scalar> for Literal {
    fn from(value: Scalar) -> Self {
        match value {
            Scalar::Integer(value) => Self::Integer(value),
            Scalar::Text(value) => Self::Text(value),
            Scalar::Boolean(value) => Self::Boolean(value),
        }
    }
}

fn enum_domain(values: BTreeSet<Scalar>, case_insensitive: bool) -> Option<ValueType> {
    match values.first()? {
        Scalar::Integer(_) => values
            .into_iter()
            .map(|value| match value {
                Scalar::Integer(value) => Some(value),
                _ => None,
            })
            .collect::<Option<_>>()
            .map(|values| ValueType::IntegerEnumeration { values }),
        Scalar::Text(_) => values
            .into_iter()
            .map(|value| match value {
                Scalar::Text(value) => Some(value),
                _ => None,
            })
            .collect::<Option<_>>()
            .map(|values| {
                if case_insensitive {
                    ValueType::Enumeration {
                        values,
                        case_sensitive: false,
                    }
                } else {
                    ValueType::CanonicalEnumeration { values }
                }
            }),
        Scalar::Boolean(_) => None,
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum RuleEffect {
    DisablePeriodicSending,
    ExecuteImmediately,
    SetState,
    RequestValueChange,
}

impl Rule {
    fn claim(&self) -> String {
        let mut triggers = Vec::new();
        if self.absent {
            triggers.push(format!("{} is omitted", self.parameter));
        }
        if let Some(value) = &self.equals {
            triggers.push(format!("{} equals {}", self.parameter, value.spelling()));
        }
        if let Some(context) = &self.before_context {
            triggers.push(format!("{} is earlier than {context}", self.parameter));
        }
        let action = match self.effect {
            RuleEffect::DisablePeriodicSending => "suppress periodic repeats".into(),
            RuleEffect::ExecuteImmediately => "execute immediately".into(),
            RuleEffect::SetState => format!(
                "set state {} to {}",
                self.state.as_deref().unwrap_or("unspecified"),
                self.state_value
                    .as_ref()
                    .map_or_else(|| "unspecified".into(), Scalar::spelling)
            ),
            RuleEffect::RequestValueChange => {
                let state = self.state.as_deref().unwrap_or("unspecified");
                let capability = self.context_flag.as_deref().unwrap_or("unspecified");
                return format!(
                    "This command requests that the receiver change {state} to the supplied {} value. The command applies only when {capability} is present.",
                    self.parameter
                );
            }
        };
        let modality = match self.modality {
            Modality::Must => "must",
            Modality::Should => "should",
            Modality::May => "may",
            Modality::Will => "will",
        };
        let mut claim = if triggers.is_empty() {
            format!("The receiver {modality} {action}.")
        } else {
            format!(
                "When {}, the receiver {modality} {action}.",
                triggers.join(" or ")
            )
        };
        if let Some(input) = &self.context_flag {
            claim.push_str(&format!(" This rule applies only when {input} is true."));
        }
        claim
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entailment {
    entailed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum PayloadCoverage {
    Complete,
    Partial,
    Empty,
}

#[derive(Default)]
struct Decision {
    operative: bool,
    complete_payload: bool,
    accepted: BTreeSet<String>,
}

pub(super) fn subject(entity: &str) -> String {
    format!("message_semantic:{entity}")
}

pub(super) fn subject_for(entity: &str, direction: PayloadDirection) -> String {
    match direction {
        PayloadDirection::Outgoing => subject(entity),
        PayloadDirection::Response => format!("message_semantic:response:{entity}"),
    }
}

fn record_issue(records: &mut BTreeMap<String, Record>, root: &str, scope: &str, issue: &str) {
    records.insert(
        format!("{root}:{scope}_issue"),
        Record {
            evidence: records[root].evidence.clone(),
            requires: BTreeSet::from([root.into()]),
            finding: Finding::Unknown {
                issue: issue.into(),
            },
        },
    );
}

type KeyLiteralWitnesses = BTreeMap<String, Vec<message_catalogue::LiteralWitness<Range<usize>>>>;

#[derive(Serialize)]
#[serde(transparent)]
struct FragmentContext {
    authority: serde_json::Value,
    #[serde(skip)]
    units: BTreeMap<usize, FragmentUnit>,
    #[serde(skip)]
    headings: Vec<Range<usize>>,
    #[serde(skip)]
    operand_declarations: Vec<Range<usize>>,
}

struct FragmentUnit {
    unit: String,
    kind: FieldValue,
    declaration: Range<usize>,
    evidence: Vec<Range<usize>>,
}

pub(super) struct Offer<'a> {
    entity: &'a str,
    direction: PayloadDirection,
    excerpts: BTreeMap<String, Range<usize>>,
    declaration_proof: BTreeSet<String>,
    catalogue_proof: BTreeSet<String>,
    fragment_contexts: BTreeMap<String, FragmentContext>,
    selector_anchors: BTreeSet<String>,
    names: BTreeSet<String>,
    empty_rows: Vec<EmptyPayloadRow>,
    counted_positions: Option<(usize, Range<usize>, Range<usize>)>,
    named_cells: BTreeMap<String, Vec<Range<usize>>>,
    named_contexts: BTreeMap<String, message_catalogue::NamedContext>,
    fixed_values: KeyLiteralWitnesses,
    named_defaults: KeyLiteralWitnesses,
    occurrences: BTreeMap<String, BTreeSet<String>>,
    prose_passages: BTreeMap<String, Vec<prose::Passage>>,
    focused_occurrences: BTreeMap<String, BTreeSet<String>>,
    focused_excerpts: BTreeSet<String>,
    section_paths: BTreeMap<String, Vec<Range<usize>>>,
    prior_authority_conflict: bool,
    authority_challenge: Option<(String, Range<usize>)>,
    rejected_authority_anchors: BTreeSet<String>,
    source: &'a str,
}

#[path = "message_formalization/prose.rs"]
mod prose;

struct EmptyPayloadRow {
    span: Range<usize>,
    label: Option<Range<usize>>,
    excludes: Option<PayloadDirection>,
}

fn empty_payload_rows(graph: &SemanticGraph) -> Vec<EmptyPayloadRow> {
    let evidence: BTreeMap<_, _> = graph
        .nodes
        .iter()
        .filter_map(|node| match &node.data {
            NodeData::Evidence { span, quote } => Some((node.id.as_str(), (span, quote.as_str()))),
            _ => None,
        })
        .collect();
    let mut cells = BTreeMap::new();
    let mut rows = Vec::new();
    let columns: BTreeMap<_, _> = graph
        .nodes
        .iter()
        .filter_map(|node| match node.data {
            NodeData::Cell { grid_column, .. } => Some((node.id.as_str(), grid_column)),
            _ => None,
        })
        .collect();
    for edge in &graph.edges {
        match edge.relation {
            EdgeKind::Evidence {
                role: EvidenceRole::TableRow,
                ..
            } if contains_empty_braces(evidence[edge.to.as_str()].1) => {
                rows.push((edge.from.as_str(), evidence[edge.to.as_str()].0));
            }
            EdgeKind::Evidence {
                role: EvidenceRole::TableCell,
                ..
            } if let Some(&column) = columns.get(edge.from.as_str()) => {
                let (span, quote) = evidence[edge.to.as_str()];
                cells.insert(edge.from.as_str(), (span, quote, column));
            }
            _ => {}
        }
    }
    let mut row_cells = BTreeMap::<_, Vec<_>>::new();
    let mut parents = BTreeMap::new();
    for edge in &graph.edges {
        if edge.relation == EdgeKind::Contains {
            if let Some(cell) = cells.get(edge.to.as_str()) {
                row_cells.entry(edge.from.as_str()).or_default().push(*cell);
            } else {
                parents.insert(edge.to.as_str(), edge.from.as_str());
            }
        }
    }
    let table = |row: &str| {
        parents
            .get(row)
            .and_then(|parent| parents.get(parent))
            .copied()
    };
    let mut response_labels = BTreeSet::new();
    for (row, cells) in &row_cells {
        if let Some(table) = table(row)
            && cells.len() == 2
        {
            response_labels.extend(
                cells
                    .iter()
                    .filter(|(_, text, _)| text.len() <= 80 && response_label(text))
                    .map(|(_, _, column)| (table, *column)),
            );
        }
    }
    rows.into_iter()
        .map(|(id, span)| {
            let label = match row_cells.get(id).map(Vec::as_slice) {
                Some([first, second]) => {
                    match (is_empty_braces(first.1), is_empty_braces(second.1)) {
                        (true, false) if !second.1.trim().is_empty() => Some(second),
                        (false, true) if !first.1.trim().is_empty() => Some(first),
                        _ => None,
                    }
                }
                _ => None,
            };
            // An explicit response cue can exclude the opposite direction in
            // a key/value row. Without this cue, rely on the narrow role review.
            let excludes = label.and_then(|(_, text, column)| {
                if response_label(text) {
                    Some(PayloadDirection::Outgoing)
                } else if table(id).is_some_and(|table| response_labels.contains(&(table, *column)))
                {
                    Some(PayloadDirection::Response)
                } else {
                    None
                }
            });
            EmptyPayloadRow {
                span: span.clone(),
                label: label.map(|(span, _, _)| (*span).clone()),
                excludes,
            }
        })
        .collect()
}

fn explicit_case_insensitivity(text: &str) -> bool {
    let lowercase = text.to_ascii_lowercase();
    lowercase.contains("case insensitive") || lowercase.contains("case-insensitive")
}

fn explicit_send_modality(text: &str) -> Option<Modality> {
    let lowercase = text.to_ascii_lowercase();
    let mut modes = [
        ("will be sent", Modality::Will),
        ("must be sent", Modality::Must),
        ("shall be sent", Modality::Must),
        ("should be sent", Modality::Should),
        ("may be sent", Modality::May),
    ]
    .into_iter()
    .filter(|(clause, _)| contains_token(&lowercase, clause))
    .map(|(_, mode)| mode);
    let first = modes.next()?;
    modes.all(|other| other == first).then_some(first)
}

fn response_label(text: &str) -> bool {
    let lowercase = text.to_ascii_lowercase();
    ["response", "reply", "returned"]
        .iter()
        .any(|label| contains_token(&lowercase, label))
}

fn explicit_optional_nul(text: &str) -> bool {
    let lowercase = text.to_ascii_lowercase();
    ["terminator", "included", "omitted"]
        .iter()
        .all(|word| contains_token(&lowercase, word))
        && (contains_token(&lowercase, "null") || contains_token(&lowercase, "nul"))
        && (lowercase.contains("blank")
            || lowercase.contains("length is 0")
            || lowercase.contains("empty"))
}

pub(super) fn evidence_id(span: &Range<usize>) -> String {
    format!("evidence:{}:{}", span.start, span.end)
}

impl<'a> Offer<'a> {
    pub(super) fn new(ir: &SemanticIr, target: &'a str, source: &'a str) -> Option<Self> {
        let (entity, direction) = target
            .strip_suffix("@response")
            .map_or((target, PayloadDirection::Outgoing), |id| {
                (id, PayloadDirection::Response)
            });
        Self::with_direction(ir, entity, source, direction)
    }

    pub(super) fn with_direction(
        ir: &SemanticIr,
        entity: &'a str,
        source: &'a str,
        direction: PayloadDirection,
    ) -> Option<Self> {
        let index = ir.message_index.as_ref()?;
        let message = index.get(entity)?;
        let declarations = message.resolved_declarations()?;
        use super::message_identifier::{IdentifierAssessment, IdentifierIssue, SourceRole};
        let negative_authority = match &message.wire_discriminator {
            Some(IdentifierAssessment::Unresolved {
                issue:
                    IdentifierIssue::SourceAuthority {
                        role: SourceRole::Example | SourceRole::Historical | SourceRole::Reserved,
                        evidence,
                    },
            }) => Some(evidence.as_deref()),
            _ => None,
        };
        let other_declarations: BTreeSet<_> = index
            .iter()
            .filter(|(other, _)| other.as_str() != entity)
            .flat_map(|(_, message)| message.declarations.iter())
            .collect();
        let mut names = BTreeSet::new();
        let mut competing_names = BTreeSet::new();
        let mut competing_declaration_proof = BTreeSet::new();
        let mut declaration_proof = BTreeSet::new();
        let mut catalogue_proof = BTreeSet::new();
        let mut catalogue_names = BTreeMap::new();
        for n in &ir.graph.nodes {
            if declarations.contains(&n.id)
                && let NodeData::Declaration { alternatives, .. } = &n.data
            {
                for a in alternatives {
                    names.insert(a.name.as_str());
                    declaration_proof.insert(a.declaration_evidence.clone());
                    if a.origin.is_reviewed_catalogue() {
                        catalogue_proof.insert(a.declaration_evidence.clone());
                        catalogue_names
                            .insert(a.name_evidence.as_str(), a.declaration_evidence.as_str());
                    }
                }
            }
            if other_declarations.contains(&n.id)
                && let NodeData::Declaration { alternatives, .. } = &n.data
            {
                for alternative in alternatives {
                    competing_names.insert(alternative.name.as_str());
                    competing_declaration_proof.insert(alternative.declaration_evidence.as_str());
                }
            }
        }
        let evidence_span = |id: &str| {
            ir.graph.nodes.iter().find_map(|node| match &node.data {
                NodeData::Evidence { span, .. } if node.id == id => Some(span),
                _ => None,
            })
        };
        let message_names = names.union(&competing_names).copied().collect();
        let mut rejected_authority_anchors = BTreeSet::new();
        if let Some(span) = negative_authority.flatten().and_then(evidence_span) {
            for id in &declaration_proof {
                if evidence_span(id).is_some_and(|anchor| span_contains(anchor, span)) {
                    rejected_authority_anchors.insert(id.clone());
                }
            }
        }
        let negative_span = negative_authority.flatten().and_then(evidence_span);
        let authority_challenge = rejected_authority_anchors
            .first()
            .filter(|id| rejected_authority_anchors.len() == 1 && catalogue_proof.contains(*id))
            .or_else(|| {
                let anchor = catalogue_proof.first()?;
                let row = evidence_span(anchor)?;
                let negative = negative_span?;
                (rejected_authority_anchors.is_empty()
                    && catalogue_proof.len() == 1
                    && (negative.end <= row.start || row.end <= negative.start))
                    .then_some(anchor)
            })
            .zip(negative_span)
            .map(|(anchor, negative)| (anchor.clone(), negative.clone()));
        if let Some((anchor, _)) = &authority_challenge {
            rejected_authority_anchors.remove(anchor);
        }
        let prior_authority_conflict = negative_authority.is_some()
            && authority_challenge.is_none()
            && (rejected_authority_anchors.len() != 1
                || declaration_proof.len() == rejected_authority_anchors.len());
        let rejected_span = rejected_authority_anchors
            .first()
            .filter(|_| rejected_authority_anchors.len() == 1)
            .and_then(|id| evidence_span(id));

        let applicable: BTreeSet<_> = ir
            .graph
            .edges
            .iter()
            .filter(|edge| {
                edge.to == entity && edge.relation == (EdgeKind::Applicability { verified: true })
            })
            .map(|edge| edge.from.as_str())
            .collect();
        let proofs: BTreeSet<_> = ir
            .graph
            .edges
            .iter()
            .filter(|edge| {
                applicable.contains(edge.from.as_str())
                    && matches!(
                        edge.relation,
                        EdgeKind::Evidence {
                            role: EvidenceRole::Operative
                                | EvidenceRole::Condition
                                | EvidenceRole::Exception
                                | EvidenceRole::Qualification,
                            ..
                        }
                    )
            })
            .map(|edge| edge.to.as_str())
            .collect();
        let mut excerpts = BTreeMap::new();
        let mut anchors = Vec::new();
        // An exact repeated table cell is a retrieval cue, never an identity merge.
        let cells: BTreeSet<_> = ir
            .graph
            .edges
            .iter()
            .filter_map(|edge| {
                matches!(
                    edge.relation,
                    EdgeKind::Evidence {
                        role: EvidenceRole::TableCell,
                        ..
                    }
                )
                .then_some(edge.to.as_str())
            })
            .collect();
        let combined: BTreeSet<_> = catalogue_names
            .iter()
            .filter_map(|(name, declaration)| {
                let NodeData::Evidence { span: name, .. } = &ir
                    .graph
                    .nodes
                    .binary_search_by(|node| node.id.as_str().cmp(name))
                    .ok()
                    .and_then(|index| ir.graph.nodes.get(index))?
                    .data
                else {
                    return None;
                };
                ir.graph
                    .nodes
                    .iter()
                    .any(|node| {
                        cells.contains(node.id.as_str())
                            && matches!(&node.data, NodeData::Evidence { span, .. }
                    if span.start == name.start && span.end > name.end
                        && source[name.end..span.end].starts_with(char::is_whitespace)
                        && !source[name.end..span.end].trim().is_empty())
                    })
                    .then_some(*declaration)
            })
            .collect();
        let fragments = if combined.is_empty() {
            BTreeMap::new()
        } else {
            message_catalogue::Catalogue::from_graph(&ir.graph).reviewed_fragments(declarations)
        };
        let mut fragment_contexts = BTreeMap::new();
        for n in &ir.graph.nodes {
            if let NodeData::Evidence { span, quote } = &n.data {
                if declaration_proof.contains(&n.id) || proofs.contains(n.id.as_str()) {
                    excerpts.insert(n.id.clone(), span.clone());
                    anchors.push(span.clone());
                } else if cells.contains(n.id.as_str())
                    && names.contains(quote.trim())
                    && !competing_names.contains(quote.trim())
                    && quote.trim().chars().count() > 1
                {
                    anchors.push(span.clone());
                }
            }
        }
        let empty_rows = empty_payload_rows(&ir.graph);
        if declaration_proof.is_empty()
            || !declaration_proof.iter().all(|id| excerpts.contains_key(id))
        {
            return None;
        }
        let mut selector_anchors = BTreeSet::new();
        if !catalogue_proof.is_empty()
            && let Some(span) = message.wire_discriminator.as_ref().and_then(|assessment| {
                super::message_identifier::catalogue_definition_row(&ir.graph, assessment)
            })
            && let Some(title) = enclosing_title(&ir.graph, source, &span)
            && catalogue_proof.iter().any(|id| {
                let excerpt = &source[excerpts[id].clone()];
                contains_token(
                    &excerpt.split_whitespace().collect::<Vec<_>>().join(" "),
                    &title,
                )
            })
        {
            selector_anchors.insert(evidence_id(&span));
            anchors.push(span);
        }
        // Keep small tables whole. For large tables use only the appropriate row
        // group, including rows covered by a spanning declaration cell.
        let mut occurrences = BTreeMap::new();
        let mut section_paths = BTreeMap::new();
        let mut prose_passages = BTreeMap::new();
        for anchor in anchors {
            if rejected_span.is_some_and(|span| span_contains(span, &anchor)) {
                continue;
            }
            let anchor_id = evidence_id(&anchor);
            let mut local = BTreeMap::from([(anchor_id.clone(), anchor.clone())]);
            let surrounding = ir
                .graph
                .nodes
                .iter()
                .filter_map(|n| match &n.data {
                    NodeData::Table { span, .. }
                        if span.start <= anchor.start && anchor.end <= span.end =>
                    {
                        Some(span)
                    }
                    _ => None,
                })
                .min_by_key(|span| span.len());
            if let Some(table) = surrounding {
                let contained_rows = ir
                    .graph
                    .nodes
                    .iter()
                    .filter(|n| {
                        let NodeData::Evidence { span, .. } = &n.data else {
                            return false;
                        };
                        table.start <= span.start
                            && table.end >= span.end
                            && ir.graph.edges.iter().any(|e| {
                                e.to == n.id
                                    && matches!(
                                        e.relation,
                                        EdgeKind::Evidence {
                                            role: EvidenceRole::TableRow,
                                            ..
                                        }
                                    )
                            })
                    })
                    .take(13)
                    .count();
                if let Some(entry) = fragments.get(&anchor_id) {
                    let origin =
                        super::super::message_fragments::caption_origin(source, table.start);
                    for cell in origin.iter().flatten() {
                        local.insert(evidence_id(&cell.span), cell.span.clone());
                    }
                    let headers = origin
                        .as_ref()
                        .map(|origin| {
                            message_catalogue::Catalogue::from_graph(&ir.graph)
                                .original_header(source, &origin[1].span)
                        })
                        .unwrap_or_default();
                    for c in &headers {
                        local.insert(evidence_id(&c.span), c.span.clone());
                    }
                    fragment_contexts.insert(
                        anchor_id.clone(),
                        FragmentContext {
                            authority: serde_json::json!({
                                "original_caption_and_section_of_continued_table": origin,
                                "original_separate_column_headings":headers,
                                "selected_entry_and_wrapped_original_cells": entry,
                            }),
                            units: entry
                                .fields
                                .iter()
                                .enumerate()
                                .filter_map(|(position, field)| {
                                    let (kind, None) = numeric_slot(field.kind)? else {
                                        return None;
                                    };
                                    Some((
                                        position,
                                        FragmentUnit {
                                            unit: field.unit?.to_owned(),
                                            kind,
                                            declaration: field.declaration.clone(),
                                            evidence: field.evidence.clone(),
                                        },
                                    ))
                                })
                                .collect(),
                            headings: headers.iter().map(|cell| cell.span.clone()).collect(),
                            operand_declarations: entry
                                .fields
                                .iter()
                                .map(|field| field.declaration.clone())
                                .collect(),
                        },
                    );
                    for cell in &entry.cells {
                        local.insert(evidence_id(&cell.span), cell.span.clone());
                    }
                    if let Some(caption) =
                        super::super::source_tree::preceding_source_line(source, table.start)
                        && let Some(start) = source[..table.start].rfind(caption)
                    {
                        let span = start..start + caption.len();
                        local.insert(evidence_id(&span), span);
                    }
                } else if table.len() <= 3000 && contained_rows <= 12 {
                    local.insert(evidence_id(table), table.clone());
                } else {
                    add_logical_row(&ir.graph, &anchor, &mut local);
                    if combined.contains(anchor_id.as_str()) && table.len() <= 3_000 {
                        add_following_rows(&ir.graph, table, &anchor, &mut local);
                    }
                }
            } else if direction == PayloadDirection::Outgoing
                && declaration_proof.contains(&anchor_id)
            {
                let competing = competing_declaration_proof
                    .iter()
                    .filter_map(|id| evidence_span(id))
                    .chain(
                        declaration_proof
                            .iter()
                            .filter(|id| **id != anchor_id)
                            .filter_map(|id| evidence_span(id)),
                    )
                    .collect::<Vec<_>>();
                let passages =
                    prose::passages(&ir.graph, source, &anchor, &competing, &message_names);
                if !passages.is_empty() {
                    prose_passages.insert(anchor_id.clone(), passages);
                }
            }
            if let Some(section) = ir
                .graph
                .nodes
                .iter()
                .filter_map(|node| match &node.data {
                    NodeData::Section { span, .. } if span_contains(span, &anchor) => Some(span),
                    _ => None,
                })
                .min_by_key(|span| span.len())
            {
                let heading = source.get(section.clone())?.lines().next()?;
                let span = section.start..section.start + heading.len();
                local.insert(evidence_id(&span), span);
                if surrounding.is_some_and(|table| table.len() <= 3000) {
                    for n in &ir.graph.nodes {
                        if let NodeData::Block {
                            block_kind: StructuralBlock::Prose,
                            span,
                        } = &n.data
                            && section.start <= span.start
                            && span.end <= section.end
                            && span.len() <= 1500
                            && span.start.abs_diff(anchor.start) < 4500
                        {
                            local.insert(evidence_id(span), span.clone());
                        }
                    }
                }
            }
            section_paths.insert(
                anchor_id.clone(),
                section_heading_path(&ir.graph, source, &anchor),
            );
            let exact_empty_rows = empty_rows
                .iter()
                .filter(|row| {
                    row.label.is_some() && local.values().any(|span| span_contains(span, &row.span))
                })
                .map(|row| (evidence_id(&row.span), row.span.clone()))
                .collect::<Vec<_>>();
            local.extend(exact_empty_rows);
            occurrences.insert(anchor_id, local.keys().cloned().collect());
            excerpts.extend(local);
        }
        if direction == PayloadDirection::Response {
            for span in ir
                .graph
                .nodes
                .iter()
                .filter_map(|node| match &node.data {
                    NodeData::Block {
                        block_kind: StructuralBlock::Prose,
                        span,
                    } if span.len() <= 1500
                        && explicit_case_insensitivity(source.get(span.clone())?) =>
                    {
                        Some(span)
                    }
                    _ => None,
                })
                .take(4)
            {
                excerpts.insert(evidence_id(span), span.clone());
            }
        }
        if direction == PayloadDirection::Outgoing
            && empty_rows
                .iter()
                .filter(|row| row.label.is_some())
                .any(|row| excerpts.values().any(|span| span_contains(span, &row.span)))
        {
            for span in ir
                .graph
                .nodes
                .iter()
                .filter_map(|node| match &node.data {
                    NodeData::Block {
                        block_kind: StructuralBlock::Prose,
                        span,
                    } if span.len() <= 1500 && explicit_optional_nul(source.get(span.clone())?) => {
                        Some(span)
                    }
                    _ => None,
                })
                .take(4)
            {
                excerpts.insert(evidence_id(span), span.clone());
            }
        }
        let mut focused_occurrences = BTreeMap::new();
        let mut focused_excerpts = BTreeSet::new();
        let (counted_positions, named_cells, named_contexts, fixed_values, named_defaults) =
            if direction == PayloadDirection::Outgoing {
                let catalogue = message_catalogue::Catalogue::from_graph(&ir.graph);
                for anchor in occurrences.keys() {
                    let cells = catalogue
                        .owned_cells_at(message, anchor)
                        .filter(|span| {
                            let quote = &source[(*span).clone()];
                            quote.len() <= 3000
                                || (quote.contains("data:image/")
                                    && crate::utils::stringutils::compact_embedded_data_uris(quote)
                                        .len()
                                        <= 3000)
                        })
                        .map(|span| {
                            let id = evidence_id(span);
                            if !excerpts.contains_key(&id) {
                                focused_excerpts.insert(id.clone());
                                excerpts.insert(id.clone(), span.clone());
                            }
                            id
                        })
                        .collect::<BTreeSet<_>>();
                    if !cells.is_empty() {
                        let mut selected = cells;
                        if let Some(entry) = fragments.get(anchor) {
                            selected.extend(entry.cells.iter().map(|cell| evidence_id(&cell.span)));
                        }
                        selected.insert(anchor.clone());
                        if let Some(headings) = section_paths.get(anchor) {
                            selected.extend(
                                headings
                                    .iter()
                                    .map(evidence_id)
                                    .filter(|id| excerpts.contains_key(id)),
                            );
                        }
                        focused_occurrences.insert(anchor.clone(), selected);
                    }
                }
                let witnesses = catalogue.named_witnesses(message);
                let named_contexts = catalogue.named_contexts(message, &witnesses);
                let named_cells = witnesses
                    .into_iter()
                    .map(|(key, spans)| (key.to_owned(), spans.into_iter().cloned().collect()))
                    .collect();
                let own = |witnesses: BTreeMap<
                    &str,
                    Vec<message_catalogue::LiteralWitness<&Range<usize>>>,
                >| {
                    witnesses
                        .into_iter()
                        .map(|(key, values)| {
                            (
                                key.to_owned(),
                                values
                                    .into_iter()
                                    .map(|witness| message_catalogue::LiteralWitness {
                                        value: witness.value,
                                        evidence: witness.evidence.into_iter().cloned().collect(),
                                    })
                                    .collect(),
                            )
                        })
                        .collect()
                };
                (
                    catalogue
                        .counted_position_column(message)
                        .map(|(n, count, column)| (n, count.clone(), column.clone())),
                    named_cells,
                    named_contexts,
                    own(catalogue.fixed_values(message)),
                    own(catalogue.named_defaults(message)),
                )
            } else {
                (
                    None,
                    BTreeMap::new(),
                    BTreeMap::new(),
                    BTreeMap::new(),
                    BTreeMap::new(),
                )
            };
        let bytes = excerpts
            .iter()
            .filter(|(id, _)| !focused_excerpts.contains(*id))
            .map(|(_, span)| {
                let quote = &source[span.clone()];
                if quote.contains("data:image/") {
                    crate::utils::stringutils::compact_embedded_data_uris(quote).len()
                } else {
                    quote.len()
                }
            })
            .sum::<usize>();
        const MAX_OFFER_BYTES: usize = 18000;
        let mut budget = MAX_OFFER_BYTES.checked_sub(bytes)?;
        for passages in prose_passages.values_mut() {
            let mut exhausted = false;
            for passage in passages.iter_mut().filter(|passage| passage.selected()) {
                let id = evidence_id(&passage.span);
                let added = if excerpts.contains_key(&id) {
                    0
                } else {
                    passage.span.len()
                };
                if exhausted || added > budget {
                    passage.reason = "offer_budget";
                    exhausted = true;
                } else {
                    budget -= added;
                    excerpts.insert(id, passage.span.clone());
                }
            }
        }
        Some(Self {
            entity,
            direction,
            excerpts,
            declaration_proof,
            catalogue_proof,
            fragment_contexts,
            selector_anchors,
            names: names.into_iter().map(str::to_owned).collect(),
            empty_rows,
            counted_positions,
            named_cells,
            named_contexts,
            fixed_values,
            named_defaults,
            occurrences,
            prose_passages,
            focused_occurrences,
            focused_excerpts,
            section_paths,
            prior_authority_conflict,
            authority_challenge,
            rejected_authority_anchors,
            source,
        })
    }

    pub(super) fn subject(&self) -> String {
        subject_for(self.entity, self.direction)
    }

    pub(super) fn prose_audit(&self) -> &BTreeMap<String, Vec<prose::Passage>> {
        &self.prose_passages
    }

    pub(super) fn has_explicit_response_payload(&self) -> bool {
        self.occurrences
            .iter()
            .filter(|(anchor, _)| !self.rejected_authority_anchors.contains(*anchor))
            .flat_map(|(_, excerpts)| excerpts)
            .any(|id| {
                let excerpt = self.source[self.excerpts[id].clone()].to_ascii_lowercase();
                [
                    "response payload",
                    "response data",
                    "reply payload",
                    "reply data",
                ]
                .iter()
                .any(|label| contains_token(&excerpt, label))
            })
    }

    pub(super) fn indexed_offer(&self, prior: &Review) -> Option<indexed::Offer<'_, '_>> {
        indexed::Offer::new(self, prior)
    }

    pub(super) fn supports_indexed_binding(&self, record: &Record) -> bool {
        !matches!(record.finding, Finding::ModelSupported { .. })
            || indexed::exact_binding(self, record)
    }

    pub(super) fn variant_offer(&self, prior: &Review) -> Option<VariantOffer<'_>> {
        let subject = self.subject();
        if prior
            .records
            .contains_key(&format!("{subject}:payload_contract"))
            || prior
                .records
                .get(&format!("{subject}:payload_alternatives"))
                .and_then(|record| record.finding.supported_fact())
                .is_some_and(|fact| {
                    matches!(fact, Fact::PayloadAlternatives { complete: true, .. })
                })
        {
            return None;
        }
        let operative = prior.records.get(&format!("{subject}:operative"))?;
        let selected: BTreeSet<_> = self
            .occurrences
            .iter()
            .filter(|(anchor, _)| operative.evidence.contains(*anchor))
            .flat_map(|(_, spans)| spans.iter().cloned())
            .collect();
        let mut keys = BTreeMap::<_, BTreeMap<_, BTreeSet<_>>>::new();
        for id in &selected {
            for (key, values) in keyed_enumerations(&self.source[self.excerpts[id].clone()]) {
                keys.entry(key)
                    .or_default()
                    .entry(values)
                    .or_default()
                    .insert(id.clone());
            }
        }
        if keys.len() != 1 {
            return None;
        }
        let (key, lists) = keys.into_iter().next()?;
        let mut branch_clauses = BTreeMap::new();
        if let Some((literals, _)) = lists.first_key_value()
            && lists.len() == 1
        {
            for literal in literals {
                for id in &selected {
                    let quote = &self.source[self.excerpts[id].clone()];
                    if selector_only_clause(quote, key, literal) {
                        branch_clauses
                            .entry(*literal)
                            .or_insert_with(BTreeMap::new)
                            .insert(id.clone(), quote);
                    }
                }
            }
        }
        let numbered = self.ordered();
        let claims: Vec<_> = lists.iter().map(|(values, evidence)| serde_json::json!({
            "values": values,
            "evidence": numbered.iter().enumerate().filter(|(_, (id, _))| evidence.contains(*id))
                .map(|(i, _)| i + 1).collect::<Vec<_>>(),
        })).collect();
        let context = format!(
            "{}\n{}",
            self.context(Some(&selected)),
            serde_json::json!({
                "proposed_key": key, "explicit_lists": claims,
            })
        );
        (context.len() <= 16_000).then(|| VariantOffer {
            key,
            lists,
            branch_clauses,
            context: crate::utils::stringutils::mask_embedded_data_uris(&context),
        })
    }

    fn ordered(&self) -> Vec<(&str, &Range<usize>)> {
        let mut excerpts: Vec<_> = self
            .excerpts
            .iter()
            .map(|(id, span)| (id.as_str(), span))
            .collect();
        excerpts.sort_unstable_by_key(|(id, span)| {
            (self.focused_excerpts.contains(*id), span.start, span.end)
        });
        excerpts
    }

    fn decimal_list_hint(&self, selected: &BTreeSet<String>) -> Option<(usize, Vec<String>)> {
        let rows: Vec<_> = self
            .ordered()
            .into_iter()
            .enumerate()
            .filter_map(|(index, (id, span))| {
                let text = self.source[span.clone()].to_ascii_lowercase();
                (selected.contains(id)
                    && self.declaration_proof.contains(id)
                    && ["float ", "decimal "]
                        .iter()
                        .any(|marker| text.match_indices(marker).nth(1).is_some()))
                .then_some((index + 1, span))
            })
            .collect();
        if rows.is_empty() {
            return None;
        }
        let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(self.source);
        let mut candidate = None;
        for item in &analysis.tables {
            let table = analysis.table(item);
            for row in &table.rows {
                let Some((number, _)) = rows
                    .iter()
                    .find(|(_, span)| row.span.start == span.start && row.span.end == span.end)
                else {
                    continue;
                };
                for labels in row
                    .cells
                    .iter()
                    .filter_map(|cell| packed_decimal_ids(cell.text))
                {
                    if candidate.replace((*number, labels)).is_some() {
                        return None;
                    }
                }
            }
        }
        candidate
    }

    fn context(&self, selected: Option<&BTreeSet<String>>) -> String {
        let ordered = self.ordered();
        let excerpts: Vec<_> = ordered
            .iter().copied()
            .enumerate()
            .filter(|(_, (id, _))| selected.map_or_else(|| !self.focused_excerpts.contains(*id), |allowed| allowed.contains(*id)))
            .filter_map(|(index, (_, span))| {
                self.source
                    .get(span.clone())
                    .map(|text| serde_json::json!({"n":index + 1,"text":crate::utils::stringutils::compact_embedded_data_uris(text)}))
            })
            .collect();
        let proofs = self
            .declaration_proof
            .iter()
            .filter(|id| selected.is_none() || !self.rejected_authority_anchors.contains(*id))
            .filter_map(|id| self.source.get(self.excerpts[id].clone()))
            .map(crate::utils::stringutils::compact_embedded_data_uris)
            .collect::<Vec<_>>();
        let mut context =
            serde_json::json!({"selected_declaration":proofs,"numbered_excerpts":excerpts});
        let prose = self.prose_passages.iter().flat_map(|(anchor, passages)| {
            let ordered = &ordered;
            passages.iter().filter(|passage| passage.selected()).filter_map(move |passage| {
                let id = evidence_id(&passage.span);
                if selected.is_some_and(|ids| !ids.contains(&id)) {
                    return None;
                }
                let number = ordered.iter().position(|(key, _)| *key == id)? + 1;
                Some(serde_json::json!({"n":number,"fragment":id,"declaration":anchor,"selection":passage.reason,
                    "role":"possible_payload_continuation"}))
            })
        }).collect::<Vec<_>>();
        if !prose.is_empty() {
            context["scoped_prose"] = serde_json::json!({"owner":self.entity,"passages":prose});
        }
        context.to_string()
    }

    fn bind_prose_field_evidence(
        &self,
        field: &mut Field,
        ordered: &[(&str, &Range<usize>)],
        selected: &BTreeSet<String>,
    ) {
        let witnesses = self
            .prose_passages
            .iter()
            .flat_map(|(anchor, passages)| {
                passages
                    .iter()
                    .filter(|passage| passage.selected())
                    .filter_map(move |passage| {
                        let id = evidence_id(&passage.span);
                        let number = ordered.iter().position(|(key, _)| *key == id)? + 1;
                        selected
                            .contains(&id)
                            .then_some((anchor, &passage.span, number))
                    })
            })
            .collect::<Vec<_>>();
        // A literal unit can be recovered as a candidate citation, just as a
        // literal enum member can. Independent review checks the unit's owner.
        if let Some(unit) = &field.unit
            && !field.evidence.iter().any(|&n| {
                n.checked_sub(1)
                    .and_then(|i| ordered.get(i))
                    .is_some_and(|(_, span)| contains_token(&self.source[(*span).clone()], unit))
            })
        {
            let mut candidates = witnesses
                .iter()
                .filter(|(_, span, _)| contains_token(&self.source[(**span).clone()], unit));
            if let Some((_, _, number)) = candidates.next()
                && candidates.next().is_none()
            {
                field.evidence.insert(*number);
            }
        }
        for (anchor, _, number) in witnesses {
            if field.evidence.contains(&number)
                && let Some(index) = ordered.iter().position(|(id, _)| id == anchor)
            {
                field.evidence.insert(index + 1);
            }
        }
    }

    fn fragment_unit_review(
        &self,
        field: &Field,
        ordered: &[(&str, &Range<usize>)],
        selected: &BTreeSet<String>,
        approved: &BTreeSet<usize>,
    ) -> Option<(&str, Vec<usize>, String)> {
        let FieldBinding::Position(position) = field.at else {
            return None;
        };
        if field.unit.is_some() || !field.values.is_empty() {
            return None;
        }
        let mut declarations = approved.iter();
        let (anchor_id, anchor) = ordered.get(declarations.next()?.checked_sub(1)?)?;
        let context = self.fragment_contexts.get(*anchor_id)?;
        let candidate = context.units.get(&position)?;
        if declarations.next().is_some()
            || candidate.kind != field.value
            || !field.evidence.iter().any(|number| {
                number
                    .checked_sub(1)
                    .and_then(|index| ordered.get(index))
                    .is_some_and(|(_, span)| span_contains(span, &candidate.declaration))
            })
        {
            return None;
        }
        let numbered = |span: &Range<usize>| {
            let id = evidence_id(span);
            if !selected.contains(&id) {
                return None;
            }
            let number = ordered.iter().position(|(key, _)| *key == id)? + 1;
            Some((number, &self.source[span.clone()]))
        };
        let (numbers, excerpts): (Vec<_>, Vec<_>) = candidate
            .evidence
            .iter()
            .map(|span| {
                let (n, text) = numbered(span)?;
                Some((n, serde_json::json!({"n": n, "text": text})))
            })
            .collect::<Option<Vec<_>>>()?
            .into_iter()
            .unzip();
        let original_cells = |spans: &[Range<usize>]| {
            spans
                .iter()
                .map(|span| {
                    let (n, text) = numbered(span)?;
                    Some(serde_json::json!({"n": n, "text": text}))
                })
                .collect::<Option<Vec<_>>>()
        };
        let review = serde_json::json!({
            "approved_declaration": &self.source[(*anchor).clone()],
            "accepted_field": field,
            "proposed_unit": candidate.unit,
            "original_column_headings": original_cells(&context.headings)?,
            "ordered_operand_declarations": original_cells(&context.operand_declarations)?,
            "original_numbered_excerpts": excerpts,
        });
        Some((&candidate.unit, numbers, review.to_string()))
    }

    fn response_context(&self, selected: &BTreeSet<String>) -> String {
        let response_row = |line: &str| {
            line.trim()
                .strip_prefix('|')
                .and_then(|cells| cells.split('|').next())
                .is_some_and(response_label)
        };
        let local: BTreeSet<_> = self
            .occurrences
            .values()
            .filter(|group| {
                group.iter().any(|id| {
                    selected.contains(id)
                        && self.source[self.excerpts[id].clone()]
                            .lines()
                            .any(response_row)
                })
            })
            .flatten()
            .map(String::as_str)
            .collect();
        let ordered = self.ordered();
        let excerpts = ordered
            .iter()
            .enumerate()
            .filter_map(|(index, (id, span))| {
                if !selected.contains(*id) {
                    return None;
                }
                let source = &self.source[(*span).clone()];
                let response_lines: Vec<_> =
                    source.lines().filter(|line| response_row(line)).collect();
                let text = if !response_lines.is_empty() {
                    response_lines.join("\n")
                } else if !source.trim_start().starts_with('|')
                    && (local.is_empty()
                        || local.contains(id)
                        || explicit_case_insensitivity(source))
                    && (response_label(source)
                        || contains_token(&source.to_ascii_lowercase(), "case")
                        || (index.saturating_sub(3)..index).any(|at| {
                            let (previous_id, previous_span) = ordered[at];
                            let previous = &self.source[previous_span.clone()];
                            selected.contains(previous_id)
                                && previous.len() < 500
                                && !previous.trim_start().starts_with('|')
                                && response_label(previous)
                                && previous_span.end <= span.end
                                && span.start.saturating_sub(previous_span.end) <= 500
                        }))
                {
                    source.to_owned()
                } else {
                    return None;
                };
                Some(serde_json::json!({"n": index + 1, "text": crate::utils::stringutils::compact_embedded_data_uris(&text)}))
            })
            .collect::<Vec<_>>();
        if excerpts.is_empty() {
            self.context(Some(selected))
        } else {
            serde_json::json!({"numbered_excerpts":excerpts}).to_string()
        }
    }

    pub(super) fn fingerprint(&self) -> String {
        if self.direction == PayloadDirection::Response {
            let base = extraction_fingerprint(
                &self.context(None),
                &[
                    RESPONSE_PROPOSE,
                    EMPTY_SLOT_REVIEW,
                    RESPONSE_FIELD_REVIEW,
                    RESPONSE_CASE_REVIEW,
                    RESPONSE_COVERAGE_REVIEW,
                    SELECTOR_AUTHORITY,
                    AUTHORITY,
                    &self.subject(),
                ],
            );
            return self.authority_challenge.as_ref().map_or_else(
                || base.clone(),
                |(anchor, negative)| {
                    extraction_fingerprint(
                        &base,
                        &[
                            CONTRADICTED_AUTHORITY,
                            anchor,
                            &self.source[negative.clone()],
                        ],
                    )
                },
            );
        }
        let base = extraction_fingerprint(
            &self.context(None),
            &[
                PROPOSE,
                LEGACY_EMPTY_PAYLOAD_PROMPT,
                RULE_PROPOSE,
                TIMING_PROPOSE,
                CAPABILITY_PROPOSE,
                SEND_GATE_PROPOSE,
                SEND_GATE_REVIEW,
                SEND_GATE_REPAIR,
                SEND_GATE_GRAMMAR,
                SELECTOR_AUTHORITY,
                AUTHORITY,
                FIELD_REVIEW,
                OPEN_DOMAIN_REVIEW,
                RULE_REVIEW,
                COVERAGE_REVIEW,
                self.entity,
                &self
                    .catalogue_proof
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join(","),
                if self.prior_authority_conflict {
                    "prior authority conflict"
                } else {
                    ""
                },
            ],
        );
        let mut refinements = Vec::new();
        if let Some((anchor, negative)) = &self.authority_challenge {
            refinements.extend([
                CONTRADICTED_AUTHORITY,
                anchor,
                &self.source[negative.clone()],
            ]);
        }
        if self.has_local_empty_row() {
            refinements.extend([EMPTY_SLOT_REVIEW, BLANK_TERMINATOR_REVIEW]);
        }
        if self
            .excerpts
            .values()
            .any(|span| explicit_send_modality(&self.source[span.clone()]).is_some())
        {
            refinements.push(EXPLICIT_SEND_MODAL_REVIEW);
        }
        if refinements.is_empty() {
            base
        } else {
            extraction_fingerprint(&base, &refinements)
        }
    }

    fn has_local_empty_row(&self) -> bool {
        self.empty_rows.iter().any(|row| {
            self.occurrences.values().flatten().any(|id| {
                let span = &self.excerpts[id];
                span_contains(span, &row.span)
            })
        })
    }

    fn finish(&self, proposal: Proposal, decision: Decision) -> BTreeMap<String, Record> {
        self.finish_with_parameters(proposal, decision, BTreeMap::new())
    }

    fn finish_with_parameters(
        &self,
        proposal: Proposal,
        decision: Decision,
        accepted_parameters: BTreeMap<String, Record>,
    ) -> BTreeMap<String, Record> {
        let root = self.subject();
        let mut records = BTreeMap::from([(
            root.clone(),
            Record {
                evidence: self.declaration_proof.clone(),
                requires: BTreeSet::new(),
                finding: Finding::Structural {
                    fact: Fact::Subject {
                        entity: self.entity.into(),
                        direction: self.direction,
                    },
                },
            },
        )]);
        let ordered = self.ordered();
        let bind = |refs: &BTreeSet<usize>| -> Option<BTreeSet<String>> {
            if refs.is_empty() {
                return None;
            }
            refs.iter()
                .map(|&n| ordered.get(n.checked_sub(1)?).map(|(id, _)| (*id).into()))
                .collect()
        };
        let Some(operative) = bind(&proposal.operative).filter(|_| decision.operative) else {
            let issue = if self.prior_authority_conflict {
                "A previous authority review identified a non-operative occurrence"
            } else if self.authority_challenge.is_some() {
                "The opposing authority findings could not be resolved from the original occurrence"
            } else {
                "No operative definition was established from the original occurrence"
            };
            record_issue(&mut records, &root, "authority", issue);
            return records;
        };
        let operative_id = format!("{root}:operative");
        records.insert(
            operative_id.clone(),
            Record {
                evidence: operative.clone(),
                requires: BTreeSet::from([root.clone()]),
                finding: Finding::ModelSupported {
                    fact: Fact::OperativeDefinition {
                        message: root.clone(),
                    },
                },
            },
        );
        records.extend(accepted_parameters);
        let proposed_field_count = proposal.fields.len();
        let mut counts = BTreeMap::new();
        for field in &proposal.fields {
            *counts.entry(field.id.clone()).or_insert(0) += 1;
        }
        let mut complete =
            proposal.payload != PayloadCoverage::Partial && decision.complete_payload;
        let mut fields = BTreeSet::new();
        let mut field_evidence = operative;
        let mut required = 0;
        for field in proposal.fields {
            let accepted = decision.accepted.contains(&field.id) && counts[&field.id] == 1;
            let resolved = local_id(&root, &field.id).zip(bind(&field.evidence));
            let (
                Field {
                    at,
                    value,
                    values,
                    unit,
                    optional,
                    default,
                    condition,
                    case_insensitive,
                    ..
                },
                Some((id, evidence)),
            ) = (field, resolved.filter(|_| accepted))
            else {
                complete = false;
                continue;
            };
            let binding = match at {
                FieldBinding::Position(index) => Binding::Position { index },
                FieldBinding::Whole(_) => Binding::Payload {},
                FieldBinding::Key { name, separator } => Binding::Key { name, separator },
            };
            let value = match value {
                FieldValue::Integer if values.is_empty() => Some(ValueType::LogicalInteger {}),
                FieldValue::Decimal if values.is_empty() => Some(ValueType::LogicalDecimal {}),
                FieldValue::Text if values.is_empty() => Some(ValueType::LogicalText {}),
                FieldValue::Enumeration
                    if !values.is_empty()
                        && values.iter().all(|value| {
                            evidence.iter().any(|id| {
                                contains_token(
                                    &self.source[self.excerpts[id].clone()],
                                    &value.spelling(),
                                )
                            })
                        }) =>
                {
                    enum_domain(values, case_insensitive)
                }
                _ => None,
            };
            let Some(value) = value else {
                complete = false;
                continue;
            };
            let presence = match condition {
                Some(condition) if matches!(binding, Binding::Key { .. }) => {
                    let Some(parameter) =
                        local_id(&root, &condition.parameter).filter(|parameter| parameter != &id)
                    else {
                        complete = false;
                        continue;
                    };
                    Presence::Conditional {
                        when: Predicate::ParameterEquals {
                            parameter,
                            value: condition.equals.into(),
                        },
                        otherwise: condition.otherwise,
                    }
                }
                Some(_) => {
                    complete = false;
                    continue;
                }
                None if optional => Presence::Optional {},
                None => Presence::Required {},
            };
            let default = default.map(Literal::from);
            if default.as_ref().is_some_and(|default| {
                !value.contains_literal(default) || matches!(presence, Presence::Required {})
            }) {
                complete = false;
                continue;
            }
            let required_field = matches!(presence, Presence::Required {});
            let fact = Fact::Parameter {
                message: root.clone(),
                binding,
                value,
                presence,
                unit,
                default,
            };
            let mut dependency_ids = fact.dependencies();
            dependency_ids.insert(operative_id.clone());
            let record = Record {
                evidence,
                requires: dependency_ids,
                finding: Finding::ModelSupported { fact },
            };
            if !self.supports_decimal_binding(&id, &record)
                || !self.supports_numbered_binding(&record)
            {
                complete = false;
                continue;
            }
            required += usize::from(required_field);
            field_evidence.extend(record.evidence.iter().cloned());
            fields.insert(id.clone());
            records.insert(id, record);
        }
        if let Some(rule) = proposal.rule
            && let Some(parameter) =
                local_id(&root, &rule.parameter).filter(|id| fields.contains(id))
            && let Some(evidence) = bind(&rule.evidence)
            && let Some((id, record)) =
                rule.record(&root, &records[&parameter], parameter, evidence)
        {
            records.insert(id, record);
        }
        if let Some(gate) = proposal.gate
            && let Some(evidence) = bind(&gate.evidence)
        {
            let terms = gate
                .conditions
                .into_iter()
                .map(|condition| Predicate::RuntimeFlag {
                    input: condition.input,
                    enabled: condition.enabled,
                    source_condition: Some(condition.witness),
                })
                .collect();
            records.insert(
                format!("{root}:rule:sending_gate"),
                Record {
                    evidence,
                    requires: BTreeSet::from([root.clone(), operative_id.clone()]),
                    finding: Finding::ModelSupported {
                        fact: Fact::BehaviorRule {
                            message: root.clone(),
                            modality: gate.modality,
                            applicability: Applicability::When {
                                predicate: Predicate::All { terms },
                            },
                            effect: Effect::RequireForSending {
                                message: root.clone(),
                            },
                        },
                    },
                },
            );
        }
        if validate_records(&records, |id| self.excerpts.contains_key(id)).is_err() {
            records.retain(|id, _| id == &root);
            record_issue(
                &mut records,
                &root,
                "authority",
                "Proposed facts have invalid or cyclic typed dependencies",
            );
            return records;
        }
        if complete && (fields.is_empty() == (proposal.payload == PayloadCoverage::Empty)) {
            let cardinality_id = format!("{root}:cardinality");
            let fact = Fact::Cardinality {
                message: root.clone(),
                minimum: required,
                maximum: fields.len(),
            };
            records.insert(
                cardinality_id.clone(),
                Record {
                    evidence: field_evidence.clone(),
                    requires: BTreeSet::from([root.clone(), operative_id.clone()]),
                    finding: Finding::ModelSupported { fact },
                },
            );
            if payload_parts(&records).is_some() {
                let fact = Fact::PayloadContract {
                    message: root.clone(),
                    parameters: fields.clone(),
                    cardinality: cardinality_id.clone(),
                };
                let mut requires = fact.dependencies();
                requires.insert(operative_id);
                records.insert(
                    format!("{root}:payload_contract"),
                    Record {
                        evidence: field_evidence,
                        requires,
                        finding: Finding::ModelSupported { fact },
                    },
                );
            } else {
                records.remove(&cardinality_id);
            }
        }
        let contract = format!("{root}:payload_contract");
        if records.contains_key(&contract)
            && proposal.payload == PayloadCoverage::Empty
            && let Some(evidence) = proposal
                .blank_terminator
                .and_then(|index| bind(&BTreeSet::from([index])))
        {
            records.insert(
                format!("{root}:rule:blank_terminator"),
                Record {
                    evidence,
                    requires: BTreeSet::from([
                        root.clone(),
                        format!("{root}:operative"),
                        contract.clone(),
                    ]),
                    finding: Finding::ModelSupported {
                        fact: Fact::BehaviorRule {
                            message: root.clone(),
                            modality: Modality::Must,
                            applicability: Applicability::Unconditional {},
                            effect: Effect::RequireEmptyPayload { nul_optional: true },
                        },
                    },
                },
            );
        }
        if !records.contains_key(&contract) {
            let limit_issue;
            let issue = if proposed_field_count > MAX_FIELDS_PER_PAYLOAD_REVIEW && fields.is_empty()
            {
                limit_issue = format!(
                    "The proposed {proposed_field_count} fields exceed the per-review limit of {MAX_FIELDS_PER_PAYLOAD_REVIEW}. Individual payload fields remain unverified"
                );
                &limit_issue
            } else if fields.is_empty() {
                "Neither an explicit empty payload nor supported input fields were established"
            } else if self.direction == PayloadDirection::Response {
                "The proposed fields do not establish exhaustive successful-response payload semantics"
            } else {
                "The proposed fields do not establish exhaustive outgoing payload semantics"
            };
            record_issue(&mut records, &root, "payload", issue);
        }
        if self.direction == PayloadDirection::Outgoing
            && !records.values().any(|r| {
                matches!(
                    r.finding,
                    Finding::ModelSupported {
                        fact: Fact::BehaviorRule { .. }
                    }
                )
            })
        {
            record_issue(
                &mut records,
                &root,
                "behavior",
                "No supported bounded behavior with a grounded condition and effect was established",
            );
        }
        records
    }

    pub(super) fn interpret(&self, llm: &LlmCall<'_>) -> Result<Review, LlmCallResult> {
        self.interpret_with_prior(llm, None, false, None, None)
    }

    pub(super) fn document_attempt_fingerprint(&self) -> String {
        let context = self.section_context();
        let mut strategies = vec![DOCUMENT_AUTHORITY, PROPOSAL_RECOVERY, &context];
        if self.direction == PayloadDirection::Outgoing
            && self.decimal_list_hint(&self.declaration_proof).is_some()
        {
            strategies.push(
                "reconcile packed decimal IDs by source position and preserve supported subclaims",
            );
        }
        extraction_fingerprint(&self.fingerprint(), &strategies)
    }

    fn section_context(&self) -> String {
        self.section_paths
            .keys()
            .map(|anchor| format!("{anchor}\n{}", self.section_path(anchor)))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn section_path(&self, anchor: &str) -> String {
        self.section_paths
            .get(anchor)
            .into_iter()
            .flatten()
            .map(|span| &self.source[span.clone()])
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub(super) fn interpret_document(
        &self,
        llm: &LlmCall<'_>,
        issues: &mut Vec<String>,
    ) -> Result<Review, LlmCallResult> {
        self.interpret_with_prior(llm, None, true, None, Some(issues))
    }

    pub(super) fn authority_rows(
        &self,
        analysis: &simplelexer::tablelexer::DocumentAnalysis<'_>,
        layout: &[super::super::logical_rows::LogicalTable<'_>],
    ) -> BTreeMap<String, AuthorityRow> {
        use super::super::entity_registry::catalogue_name_offset;
        use super::super::logical_rows::RowStatus;
        use simplelexer::tablelexer::RowKind;
        self.declaration_proof
            .iter()
            .filter_map(|anchor| {
                let span = &self.excerpts[anchor];
                let (table, row) = analysis.source_row_at(span.start)?;
                if row.kind != RowKind::Body {
                    return None;
                }
                let mut candidates = row.cells.iter().enumerate().filter(|(_, cell)| {
                    cell.colspan == 1
                        && self
                            .names
                            .iter()
                            .any(|name| catalogue_name_offset(cell.text, name).is_some())
                });
                let (cell_index, cell) = candidates.next()?;
                let exact_row = (row.span.start..row.span.end) == *span;
                let exact_name = (cell.span.start..cell.span.end) == *span
                    && self.names.contains(cell.text.trim());
                if candidates.next().is_some() || (!exact_row && !exact_name) {
                    return None;
                }
                let position = table.rows.iter().position(|other| other.span == row.span)?;
                let has_inherited_cells =
                    table.rows[..position]
                        .iter()
                        .enumerate()
                        .any(|(index, row)| {
                            row.cells.iter().any(|cell| cell.rowspan > position - index)
                        });
                let span_group = layout
                    .iter()
                    .find(|candidate| candidate.source_span == (table.span.start..table.span.end))
                    .and_then(|table| {
                        table.rows.iter().find(|row| {
                            row.status == RowStatus::ExplicitRowspan
                                && row
                                    .source_rows
                                    .iter()
                                    .any(|physical| physical.source.span.contains(&span.start))
                        })
                    });
                let (column, continuation) = if let Some(group) = span_group {
                    let physical = group
                        .source_rows
                        .iter()
                        .find(|physical| physical.source.span == (row.span.start..row.span.end))?;
                    let selected = physical.cells.iter().find(|candidate| {
                        candidate.source.span == (cell.span.start..cell.span.end)
                    })?;
                    let continuation = group
                        .source_rows
                        .iter()
                        .filter(|row| {
                            physical.grid_row < row.grid_row
                                && row.grid_row < physical.grid_row + selected.rowspan
                        })
                        .take(13)
                        .map(|row| row.source.quote)
                        .collect::<Vec<_>>();
                    (selected.grid_column, continuation)
                } else {
                    if has_inherited_cells {
                        return None;
                    }
                    (
                        row.cells[..cell_index]
                            .iter()
                            .map(|cell| cell.colspan)
                            .sum(),
                        Vec::new(),
                    )
                };
                let sections = if let Some(path) = self
                    .section_paths
                    .get(anchor)
                    .filter(|path| !path.is_empty())
                {
                    path.iter()
                        .map(|heading| &self.source[heading.clone()])
                        .collect()
                } else {
                    analysis
                        .heading_path_at(span.start)
                        .into_iter()
                        .map(|index| {
                            let heading = &analysis.headings[index].span;
                            &self.source[heading.start..heading.end]
                        })
                        .collect::<Vec<_>>()
                };
                let first = table.rows.first()?;
                let first_row = first.cells.iter().map(|cell| cell.text).collect::<Vec<_>>();
                let cells = row.cells.iter().map(|cell| cell.text).collect::<Vec<_>>();
                let mut row_context = serde_json::json!({
                    "sections": sections,
                    "first_row": (first.span.start != span.start).then_some(&first_row),
                    "selected_column": column,
                    "selected_cell": cell.text,
                    "candidate_names": self.names,
                    "selected_row": cells,
                });
                if !continuation.is_empty() {
                    row_context["source_rows_covered_by_selected_cell"] =
                        serde_json::json!(continuation.iter().take(3).collect::<Vec<_>>());
                }
                let caption = message_wire::table_caption(self.source, table.span.start);
                if let Some(span) = &caption {
                    row_context["attached_caption"] = serde_json::json!({
                        "start":span.start, "end":span.end, "text": &self.source[span.clone()]
                    });
                }
                if let Some(retrieved) = self.fragment_contexts.get(anchor) {
                    row_context["original_continued_definition"] = retrieved.authority.clone();
                }
                let reviewed_catalogue_cell = self.catalogue_proof.contains(anchor)
                    && (self.names.contains(cell.text.trim())
                        || self.fragment_contexts.contains_key(anchor))
                    && caption.is_some();
                let continued_catalogue_context = (self.catalogue_proof.contains(anchor)
                    && self.names.contains(cell.text.trim())
                    && (4..=12).contains(&continuation.len()))
                .then(|| {
                    let mut full = row_context.clone();
                    full["source_rows_covered_by_selected_cell"] = serde_json::json!(continuation);
                    crate::utils::stringutils::compact_embedded_data_uris(&full.to_string())
                })
                .filter(|context| context.len() <= 9_000);
                // For an authority contradiction require an exact catalogue
                // witness before presenting the narrower context for adjudication.
                if !reviewed_catalogue_cell
                    && self
                        .authority_challenge
                        .as_ref()
                        .is_some_and(|(selected, _)| selected == anchor)
                {
                    return None;
                }
                let row_context =
                    crate::utils::stringutils::compact_embedded_data_uris(&row_context.to_string());
                let start = first.span.start;
                let intro_start = self.source.ceil_char_boundary(start.saturating_sub(600));
                let sample = table
                    .rows
                    .iter()
                    .filter(|row| row.kind == RowKind::Body)
                    .take(4)
                    .map(|row| {
                        row.cells
                            .iter()
                            .map(|cell| cell.text.chars().take(180).collect::<String>())
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>();
                let table_context = serde_json::json!({
                    "sections": sections,
                    "introduction": &self.source[caption.unwrap_or(intro_start..start)],
                    "first_row_in_column_order": first_row,
                    "body_sample_in_column_order": sample,
                })
                .to_string();
                (row_context.len() <= 4500 && table_context.len() <= 6000).then(|| {
                    (
                        anchor.clone(),
                        AuthorityRow {
                            reviewed_catalogue_cell,
                            table_context,
                            row_context,
                            column,
                            continued_catalogue_context,
                        },
                    )
                })
            })
            .collect()
    }

    /// Reopen only an unresolved declaration. Conflicting authority and
    /// rejected anchors require their original contradiction review.
    pub(super) fn unresolved_declaration(
        &self,
        prior: &Review,
        rows: &BTreeMap<String, AuthorityRow>,
    ) -> Option<(Review, String)> {
        let subject = self.subject();
        if self.prior_authority_conflict
            || self.authority_challenge.is_some()
            || !self.rejected_authority_anchors.is_empty()
            || self.declaration_proof.len() != 1
            || rows.len() != 1
            || !matches!(
                prior
                    .records
                    .get(&format!("{subject}:authority_issue"))?
                    .finding,
                Finding::Unknown { .. }
            )
            || prior.records.values().any(|r| {
                r.finding.supported_fact().is_some_and(|fact| {
                    !matches!(fact, Fact::Subject { entity, direction }
                        if entity == self.entity && direction == &self.direction)
                })
            })
        {
            return None;
        }
        let (anchor, row) = rows.first_key_value()?;
        if !self.declaration_proof.contains(anchor) {
            return None;
        }
        let proof = self.ordered().iter().position(|(id, _)| id == anchor)? + 1;
        let records = self.finish(
            Proposal {
                operative: [proof].into(),
                payload: PayloadCoverage::Partial,
                fields: Vec::new(),
                rule: None,
                gate: None,
                blank_terminator: None,
                fields_well_formed: true,
            },
            Decision {
                operative: true,
                complete_payload: false,
                accepted: BTreeSet::new(),
            },
        );
        let context = format!("{}\n{}", row.table_context, row.row_context);
        Some((
            Review {
                position_reviews: Vec::new(),
                fingerprint: self.fingerprint(),
                records,
            },
            context,
        ))
    }

    pub(super) fn authority_fingerprint(&self, rows: &BTreeMap<String, AuthorityRow>) -> String {
        extraction_fingerprint(
            &serde_json::json!(rows).to_string(),
            &[
                super::super::message_discovery::TABLE_AUTHORITY,
                TABLE_ROW_AUTHORITY,
                &self.fingerprint(),
            ],
        )
    }

    pub(super) fn refine_authority(
        &self,
        llm: &LlmCall<'_>,
        rows: &BTreeMap<String, AuthorityRow>,
    ) -> Result<Review, LlmCallResult> {
        let selected = AuthorityRow::select(rows, |context| {
            super::super::message_discovery::catalogue_column(llm, context)
        })?;
        self.interpret_with_prior(llm, None, true, Some(&selected), None)
    }

    pub(super) fn refinement_fingerprint(&self, prior: &Review) -> String {
        let keys = self.named_refinement_keys(prior);
        let bound_positions = prior.records.values().any(|r| {
            matches!(
                r.finding.supported_fact(),
                Some(Fact::Parameter {
                    binding: Binding::Position { .. },
                    ..
                })
            )
        });
        let prior = serde_json::json!(prior.records).to_string();
        let mut prompts = vec![PAYLOAD_REFINEMENT, prior.as_str()];
        let named = serde_json::json!(keys).to_string();
        if !keys.is_empty() {
            prompts.extend([MIXED_PAYLOAD_REFINEMENT, &named]);
        }
        if self.numbered_numeric_hint().is_some() {
            if bound_positions {
                prompts.push("preserve declared positional identities and check occupied slots v1");
            }
            prompts.extend([
                NUMBERED_TUPLE,
                NUMBERED_TUPLE_GRAMMAR,
                NUMBERED_TUPLE_REVIEW,
                "explicit final-field omission proposal",
            ]);
        }
        extraction_fingerprint(&self.fingerprint(), &prompts)
    }

    pub(super) fn refine(
        &self,
        prior: &Review,
        optional_positions: &BTreeSet<String>,
        llm: &LlmCall<'_>,
    ) -> Result<Review, LlmCallResult> {
        let keys = self.named_refinement_keys(prior);
        if keys.is_empty()
            && optional_positions.is_empty()
            && let Some(hint) = self.numbered_numeric_hint()
        {
            return self
                .refine_numbered_tuple(prior, llm, hint, false)
                .map(|result| result.unwrap_or_else(|| prior.clone()));
        }
        let mut context = if keys.is_empty() {
            serde_json::json!(prior.records).to_string()
        } else {
            format!(
                "{}\n{MIXED_PAYLOAD_REFINEMENT}\nExact key candidates for review: {}",
                serde_json::json!(prior.records),
                serde_json::json!(keys)
            )
        };
        if !optional_positions.is_empty() {
            context.push_str(&format!(
                "\nOriginal declaration cells describe these uncovered optional positional obligations: {}. Recover each from its own source clause and cite that clause. An optional position is not a named key.",
                serde_json::json!(optional_positions)
            ));
        }
        self.interpret_with_prior(llm, Some(&context), true, None, None)
    }

    pub(super) fn unbound_explicit_keys(&self, prior: &Review) -> BTreeSet<&str> {
        let subject = self.subject();
        let contract = prior
            .records
            .get(&format!("{subject}:payload_contract"))
            .and_then(|record| record.finding.supported_fact())
            .and_then(|fact| match fact {
                Fact::PayloadContract { parameters, .. } => Some(parameters),
                _ => None,
            });
        prior
            .records
            .get(&format!("{subject}:operative"))
            .into_iter()
            .flat_map(|record| &record.evidence)
            .filter_map(|anchor| self.occurrences.get(anchor))
            .flatten()
            .flat_map(|id| {
                let span = &self.excerpts[id];
                let named = self.named_cells.iter().filter_map(|(key, witnesses)| {
                    witnesses
                        .iter()
                        .any(|witness| span_contains(span, witness))
                        .then_some(key.as_str())
                });
                let located = if self.named_cells.is_empty() {
                    explicit_keys(&self.source[span.clone()])
                } else {
                    BTreeSet::new()
                };
                named.chain(located)
            })
            .filter(|key| {
                !prior.records.iter().any(|(id, record)| {
                    contract.is_none_or(|parameters| parameters.contains(id))
                        && record
                            .finding
                            .supported_fact()
                            .is_some_and(|fact| self.covers_key_obligations(key, fact))
                })
            })
            .collect()
    }

    pub(super) fn named_fields_needing_review<'b>(&'b self, prior: &Review) -> BTreeSet<&'b str> {
        self.unbound_explicit_keys(prior)
            .into_iter()
            .filter(|key| {
                !prior
                    .records
                    .values()
                    .filter_map(|record| record.finding.supported_fact())
                    .any(|fact| self.covers_key_obligations(key, fact))
            })
            .collect()
    }

    pub(super) fn named_qualification(
        &self,
        prior: &Review,
        key: &str,
    ) -> Option<(String, Review)> {
        let (selected, context) = self.named_field_context(prior, key)?;
        let (id, candidate) = self.qualify_named_field(prior, key, &selected)?;
        let context = format!(
            "{context}\nEarlier: {}\nProposed: {}",
            serde_json::json!(prior.records[&id]),
            serde_json::json!(candidate.records[&id]),
        );
        Some((context, candidate))
    }

    fn qualify_named_field(
        &self,
        prior: &Review,
        key: &str,
        selected: &BTreeSet<String>,
    ) -> Option<(String, Review)> {
        let subject = self.subject();
        if prior
            .records
            .contains_key(&format!("{subject}:payload_alternatives"))
        {
            return None;
        }
        let parameters = match prior
            .records
            .get(&format!("{subject}:payload_contract"))
            .and_then(|record| record.finding.supported_fact())
        {
            Some(Fact::PayloadContract { parameters, .. }) => Some(parameters),
            None => None,
            Some(_) => return None,
        };
        let mut fields = prior.records.iter().filter(|(id, field)| {
            parameters.is_none_or(|parameters| parameters.contains(*id))
                && matches!(field.finding.supported_fact(),
                Some(Fact::Parameter { message, binding: Binding::Key { name, .. }, .. })
                    if message == &subject && name == key)
        });
        let (id, current) = fields.next().filter(|_| fields.next().is_none())?;
        if current.finding.is_reviewed() {
            return None;
        }
        let mut next = current.finding.supported_fact()?.clone();
        let Fact::Parameter {
            value,
            presence,
            default,
            ..
        } = &mut next
        else {
            return None;
        };
        let fixed = self
            .fixed_values
            .get(key)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let defaults = self
            .named_defaults
            .get(key)
            .map(Vec::as_slice)
            .unwrap_or_default();
        if let Some(first) = fixed.first() {
            *value = match (&first.value, &*value) {
                (
                    Literal::Integer(literal),
                    ValueType::LogicalInteger {} | ValueType::IntegerEnumeration { .. },
                ) => ValueType::IntegerEnumeration {
                    values: BTreeSet::from([*literal]),
                },
                (
                    Literal::Text(literal),
                    ValueType::LogicalText {} | ValueType::CanonicalEnumeration { .. },
                ) => ValueType::CanonicalEnumeration {
                    values: BTreeSet::from([literal.clone()]),
                },
                _ => return None,
            };
        }
        if let Some(first) = defaults.first() {
            if !matches!(presence, Presence::Optional {}) || !value.contains_literal(&first.value) {
                return None;
            }
            *default = Some(first.value.clone());
        }
        if !self.covers_key_obligations(key, &next)
            || current.finding.supported_fact() == Some(&next)
        {
            return None;
        }
        let mut proposed = current.clone();
        for witness in fixed.iter().chain(defaults) {
            for span in &witness.evidence {
                let proof = selected
                    .iter()
                    .filter(|id| span_contains(&self.excerpts[*id], span))
                    .min_by_key(|id| self.excerpts[*id].len())?;
                proposed.evidence.insert(proof.clone());
            }
        }
        proposed.finding = Finding::ModelSupported { fact: next };
        let mut candidate = prior.clone();
        candidate.records.insert(id.clone(), proposed);
        if parameters.is_some() {
            let (_, _, proof) = payload_parts(&candidate.records)?;
            candidate
                .records
                .get_mut(&format!("{subject}:payload_contract"))?
                .evidence = proof;
        }
        Some((id.clone(), candidate))
    }

    pub(super) fn covers_key_obligations(&self, key: &str, fact: &Fact) -> bool {
        let Fact::Parameter {
            binding,
            value,
            presence,
            default,
            ..
        } = fact
        else {
            return false;
        };
        message_wire_rust::named_binding_covers(binding, key)
            && self.fixed_values.get(key).is_none_or(|witnesses| {
                witnesses
                    .iter()
                    .all(|witness| message_catalogue::represents_fixed_value(value, &witness.value))
            })
            && self.named_defaults.get(key).is_none_or(|witnesses| {
                matches!(presence, Presence::Optional {})
                    && witnesses
                        .iter()
                        .all(|witness| default.as_ref() == Some(&witness.value))
            })
    }

    pub(super) fn preserves_other_named_qualifications(
        &self,
        key: &str,
        prior: &Fact,
        candidate: &Fact,
    ) -> bool {
        let Fact::Parameter {
            binding: next_binding,
            value: next_value,
            presence: next_presence,
            default: next_default,
            ..
        } = candidate
        else {
            return false;
        };
        let mut expected = prior.clone();
        let Fact::Parameter {
            binding,
            value,
            presence,
            default,
            ..
        } = &mut expected
        else {
            return false;
        };
        if !matches!(binding, Binding::Position { .. } | Binding::Payload {})
            && binding != next_binding
        {
            return false;
        }
        *binding = next_binding.clone();
        if self.fixed_values.contains_key(key) {
            *value = next_value.clone();
        }
        if self.named_defaults.contains_key(key) {
            *presence = next_presence.clone();
            *default = next_default.clone();
        }
        &expected == candidate && self.covers_key_obligations(key, candidate)
    }

    /// Reconcile an isolated positional index only when both records point
    /// into the same owned named-slot witness. A contiguous positional prefix
    /// may be genuine in a mixed layout and is never proposed for removal.
    pub(super) fn misplaced_named_positions(
        &self,
        prior: &Review,
    ) -> Vec<(String, String, Review)> {
        let subject = self.subject();
        if prior
            .records
            .contains_key(&format!("{subject}:payload_contract"))
            || prior
                .records
                .contains_key(&format!("{subject}:payload_alternatives"))
        {
            return Vec::new();
        }
        let positions = prior
            .records
            .values()
            .filter_map(|record| match record.finding.supported_fact()? {
                Fact::Parameter {
                    binding: Binding::Position { index },
                    message,
                    ..
                } if message == &subject => Some(*index),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        let mut results = Vec::new();
        for (old_id, old) in &prior.records {
            let Finding::ModelSupported {
                fact:
                    Fact::Parameter {
                        message,
                        binding: Binding::Position { index },
                        value: old_value,
                        presence: old_presence,
                        unit: old_unit,
                        default: old_default,
                        ..
                    },
            } = &old.finding
            else {
                continue;
            };
            if message != &subject
                || positions.range(..*index).count() == *index
                || matches!(old_presence, Presence::Conditional { .. })
                || prior
                    .records
                    .values()
                    .any(|record| record.requires.contains(old_id))
            {
                continue;
            }
            let mut matches = prior.records.iter().filter_map(|(id, record)| {
                let Finding::ModelSupported {
                    fact:
                        Fact::Parameter {
                            binding: Binding::Key { name, separator },
                            value,
                            default,
                            ..
                        },
                } = &record.finding
                else {
                    return None;
                };
                let witnesses = self.named_cells.get(name)?;
                let cited = |r: &Record, span: &Range<usize>| {
                    r.evidence.iter().any(|proof| {
                        self.excerpts
                            .get(proof)
                            .is_some_and(|source| span_contains(source, span))
                    })
                };
                (separator == "="
                    && value == old_value
                    && default == old_default
                    && witnesses
                        .iter()
                        .any(|span| cited(old, span) && cited(record, span)))
                .then_some((id, name, record))
            });
            let Some((id, name, named)) = matches.next().filter(|_| matches.next().is_none())
            else {
                continue;
            };
            let mut corrected = named.clone();
            let Finding::ModelSupported {
                fact: Fact::Parameter { unit, presence, .. },
            } = &mut corrected.finding
            else {
                continue;
            };
            if matches!(presence, Presence::Conditional { .. }) {
                continue;
            }
            let mut scope = self.recovery_scope(prior);
            let section = self.named_contexts.get(name);
            let optional = section
                .filter(|section| !section.required_header && !section.optional_headers.is_empty());
            if let Some(marker) = optional {
                let proof = marker
                    .optional_headers
                    .iter()
                    .map(|span| {
                        scope
                            .iter()
                            .filter(|id| span_contains(&self.excerpts[*id], span))
                            .min_by_key(|id| self.excerpts[*id].len())
                            .cloned()
                    })
                    .collect::<Option<BTreeSet<_>>>();
                let Some(proof) = proof else { continue };
                corrected.evidence.extend(proof);
                *presence = Presence::Optional {};
            } else if presence != old_presence {
                continue;
            }
            if unit.is_none() {
                unit.clone_from(old_unit);
            }
            corrected.evidence.extend(old.evidence.iter().cloned());
            scope.extend(corrected.evidence.iter().cloned());
            let context = format!(
                "{}\n{}",
                self.context(Some(&scope)),
                serde_json::json!({
                    "disputed_position":old,"admitted_named_field":named,"proposed_only_field":corrected,
                    "admitted_position_indices":positions, "literal_key":name
                })
            );
            if context.len() > 20_000 {
                continue;
            }
            let mut candidate = prior.clone();
            candidate.records.remove(old_id);
            candidate.records.insert(id.clone(), corrected);
            if validate_records(&candidate.records, |proof| {
                self.excerpts.contains_key(proof)
            })
            .is_ok()
            {
                results.push((old_id.clone(), context, candidate));
            }
        }
        results
    }

    pub(super) fn payload_composition_context(
        &self,
        prior: &Review,
        candidate: &Review,
    ) -> Option<String> {
        let mut local = self.recovery_scope(prior);
        // The coverage reviewer also needs the surrounding declaration passages,
        // since a focused row can omit an applicable rule stated outside its cells.
        let authority = prior
            .records
            .get(&format!("{}:operative", self.subject()))?;
        for anchor in &authority.evidence {
            local.extend(self.occurrences.get(anchor).into_iter().flatten().cloned());
        }
        let contract = candidate
            .records
            .get(&format!("{}:payload_contract", self.subject()))?;
        let fields = candidate
            .records
            .iter()
            .filter(|(id, _)| contract.requires.contains(*id))
            .collect::<BTreeMap<_, _>>();
        let contract_summary = format!(
            "\nProposed complete contract: {}\nPreviously reviewed fields and candidate cardinality: {}",
            serde_json::json!(contract),
            serde_json::json!(fields)
        );
        let context = self.context(Some(&local)) + &contract_summary;
        if context.len() <= 20_000 {
            return Some(context);
        }
        // A broad occurrence can contain a whole table. The focused scope still
        // includes every owned logical row and the gaps checker runs before audit.
        let mut focused = self.recovery_scope(prior);
        for field in fields.values() {
            focused.extend(field.evidence.iter().cloned());
        }
        let context = self.context(Some(&focused)) + &contract_summary;
        (context.len() <= 20_000).then_some(context)
    }

    pub(super) fn field_domain_context(&self, prior: &Review, id: &str) -> Option<String> {
        let field = prior.records.get(id)?;
        let scope = self.recovery_scope(prior);
        let mut citations = BTreeMap::new();
        for proof in &field.evidence {
            let span = self.excerpts.get(proof)?;
            // A domain audit must be able to trace every citation to the
            // declaration under review, including individually admitted cells.
            if !scope
                .iter()
                .any(|local| span_contains(&self.excerpts[local], span))
            {
                return None;
            }
            citations.insert(
                proof,
                crate::utils::stringutils::compact_embedded_data_uris(
                    self.source.get(span.clone())?,
                ),
            );
        }
        let source = self.context(Some(&scope));
        let context = format!(
            "{source}\n{}",
            serde_json::json!({
                "field_id":id, "field":field.finding.supported_fact()?, "field_source_evidence":citations
            })
        );
        (context.len() <= 20_000).then_some(context)
    }

    pub(super) fn unit_repair_context(
        &self,
        prior: &Review,
        conflict: &message_payload_quality::UnitConflict<'_>,
        candidate: &Review,
    ) -> Option<String> {
        let selected = self.recovery_scope(prior);
        if !conflict.evidence.is_subset(&selected) {
            return None;
        }
        let fields = conflict.fields.iter().map(|id| {
            serde_json::json!({"id": id, "accepted": prior.records[*id], "proposed": candidate.records[*id]})
        }).collect::<Vec<_>>();
        let source = self.context(Some(&selected));
        Some(format!(
            "{source}\nProposed field corrections: {}",
            serde_json::json!(fields)
        ))
    }

    pub(super) fn missing_named_domain(
        &self,
        prior: &Review,
        key: &str,
        values: &BTreeSet<&str>,
        witnesses: &[message_catalogue::DomainWitness<'_>],
    ) -> Option<(String, Review, BTreeSet<String>)> {
        let subject = self.subject();
        let id = local_id(&subject, key)?;
        let context = self.named_contexts.get(key)?;
        if context.required_header
            || context.optional_headers.is_empty()
            || self.fixed_values.contains_key(key)
            || self.named_defaults.contains_key(key)
            || prior.records.contains_key(&id)
            || prior
                .records
                .contains_key(&format!("{subject}:payload_contract"))
            || prior
                .records
                .contains_key(&format!("{subject}:payload_alternatives"))
            || prior.records.values().any(|r| {
                matches!(r.finding.supported_fact(),
                Some(Fact::Parameter { binding:Binding::Key {name,..}, .. }) if name==key)
            })
            || values
                .iter()
                .any(|value| !value.chars().any(|c| c.is_alphabetic()))
        {
            return None;
        }
        let scope = self.recovery_scope(prior);
        let evidence = context
            .optional_headers
            .iter()
            .chain(witnesses.iter().map(|w| w.span))
            .map(|witness| {
                scope
                    .iter()
                    .filter(|id| span_contains(&self.excerpts[*id], witness))
                    .min_by_key(|id| self.excerpts[*id].len())
                    .cloned()
            })
            .collect::<Option<BTreeSet<_>>>()?;
        let mut candidate = prior.clone();
        let record = Record {
            requires: [subject.clone(), format!("{subject}:operative")].into(),
            evidence: evidence.clone(),
            finding: Finding::ModelSupported {
                fact: Fact::Parameter {
                    message: subject,
                    binding: Binding::Key {
                        name: key.into(),
                        separator: "=".into(),
                    },
                    value: ValueType::CanonicalEnumeration {
                        values: values.iter().map(|value| (*value).to_owned()).collect(),
                    },
                    presence: Presence::Optional {},
                    unit: None,
                    default: None,
                },
            },
        };
        candidate.records.insert(id.clone(), record);
        Some((id, candidate, evidence))
    }

    pub(super) fn field_repair_context(
        &self,
        prior: &Review,
        candidate: &Review,
        id: &str,
        evidence: &BTreeSet<String>,
    ) -> Option<String> {
        let selected = self.recovery_scope(prior);
        if !evidence.is_subset(&selected) {
            return None;
        }
        let source = self.context(Some(&selected));
        Some(format!(
            "{source}\nOriginal field: {}\nProposed field: {}",
            serde_json::json!(prior.records.get(id)),
            serde_json::json!(candidate.records[id]),
        ))
    }

    pub(super) fn cardinality_repair_context(&self, prior: &Review) -> String {
        let selected = self.recovery_scope(prior);
        self.context(Some(&selected))
    }

    fn recovery_scope(&self, prior: &Review) -> BTreeSet<String> {
        prior
            .records
            .get(&format!("{}:operative", self.subject()))
            .into_iter()
            .flat_map(|record| &record.evidence)
            .filter_map(|anchor| {
                self.focused_occurrences
                    .get(anchor)
                    .or_else(|| self.occurrences.get(anchor))
            })
            .flatten()
            .cloned()
            .collect()
    }

    pub(super) fn named_field_context(
        &self,
        prior: &Review,
        key: &str,
    ) -> Option<(BTreeSet<String>, String)> {
        let operative = &prior
            .records
            .get(&format!("{}:operative", self.subject()))?
            .evidence;
        let selected = self
            .recovery_scope(prior)
            .into_iter()
            .filter(|id| {
                operative.contains(id)
                    || contains_token(&self.source[self.excerpts[id].clone()], key)
                    || self
                        .fixed_values
                        .get(key)
                        .into_iter()
                        .chain(self.named_defaults.get(key))
                        .flatten()
                        .flat_map(|witness| &witness.evidence)
                        .any(|span| span_contains(&self.excerpts[id], span))
                    || self.named_cells.get(key).is_some_and(|spans| {
                        spans
                            .iter()
                            .any(|span| span_contains(&self.excerpts[id], span))
                    })
                    || self.named_contexts.get(key).is_some_and(|context| {
                        context
                            .cells
                            .iter()
                            .any(|span| span_contains(&self.excerpts[id], span))
                    })
            })
            .collect::<BTreeSet<_>>();
        let source = self.context(Some(&selected));
        let prerequisites = self.named_condition_prerequisites(prior, key, &selected);
        let mut context = format!("Exact requested key: {key:?}\n{source}");
        if !prerequisites.is_empty() {
            context.push_str(&format!(
                "\nPreviously accepted parameters mentioned in these clauses, keyed by local id: {}",
                serde_json::json!(prerequisites)
            ));
        }
        Some((selected, context))
    }

    fn named_condition_prerequisites<'review>(
        &self,
        prior: &'review Review,
        key: &str,
        selected: &BTreeSet<String>,
    ) -> BTreeMap<&'review str, &'review Fact> {
        let subject = self.subject();
        let prefix = format!("{subject}:");
        prior
            .records
            .iter()
            .filter_map(|(id, record)| {
                let fact = record.finding.supported_fact()?;
                let Fact::Parameter {
                    message, binding, ..
                } = fact
                else {
                    return None;
                };
                if message != &subject {
                    return None;
                }
                let name = id.strip_prefix(&prefix)?;
                let trigger = match binding {
                    Binding::Key { name, .. } => name,
                    Binding::Position { .. } => name,
                    Binding::IndexedKey { .. } | Binding::Payload {} => return None,
                };
                (trigger != key
                    && selected.iter().any(|id| {
                        self.source[self.excerpts[id].clone()]
                            .split(['.', ';', '\n'])
                            .any(|clause| {
                                let lower = clause.to_ascii_lowercase();
                                contains_token(clause, trigger)
                                    && ["if", "when", "unless"]
                                        .iter()
                                        .any(|cue| contains_token(&lower, cue))
                                    && (contains_token(clause, key)
                                        || ["this field", "this parameter", "this key"]
                                            .iter()
                                            .any(|phrase| lower.contains(phrase)))
                            })
                    }))
                .then_some((name, fact))
            })
            .collect()
    }

    pub(super) fn named_field_fingerprint(context: &str) -> String {
        extraction_fingerprint(
            context,
            &[
                NAMED_FIELD_PROPOSAL,
                NAMED_FIELD_JSON_REPAIR,
                NAMED_FIELD_AUDIT,
                "attach exact owned binding evidence before field review",
            ],
        )
    }

    pub(super) fn bound_field_context(
        &self,
        key: &str,
        selected: &BTreeSet<String>,
        context: &str,
    ) -> Option<(String, String)> {
        let spans = self.named_cells.get(key)?;
        let mut proofs = BTreeSet::new();
        for span in spans {
            let proof = selected
                .iter()
                .filter(|id| span_contains(&self.excerpts[*id], span))
                .min_by_key(|id| self.excerpts[*id].len())?;
            proofs.insert(proof);
        }
        let context = format!(
            "{context}\nExact binding witnesses: {}",
            serde_json::json!({"key":key,"separator":"=","passages":proofs.iter().map(|id| &self.source[self.excerpts[*id].clone()]).collect::<Vec<_>>()})
        );
        let fingerprint = extraction_fingerprint(
            &context,
            &[BOUND_FIELD_VALUE, BOUND_FIELD_GRAMMAR, NAMED_FIELD_AUDIT],
        );
        Some((context, fingerprint))
    }

    pub(super) fn source_text_fingerprint(
        &self,
        key: &str,
        selected: &BTreeSet<String>,
        context: &str,
    ) -> Option<String> {
        let field = self.source_text_field(key, selected)?;
        Some(extraction_fingerprint(
            context,
            &[NAMED_FIELD_AUDIT, &serde_json::json!(field).to_string()],
        ))
    }

    pub(super) fn optional_constant_context(
        &self,
        key: &str,
        selected: &BTreeSet<String>,
        context: &str,
    ) -> Option<(String, String)> {
        let proposal = self.optional_constant_field(key, selected)?;
        let ordered = self.ordered();
        let witnesses: Vec<_> = proposal
            .evidence
            .iter()
            .map(|number| {
                let span = ordered[number - 1].1;
                serde_json::json!({"number":number,"original":&self.source[span.clone()]})
            })
            .collect();
        let context = format!(
            "{context}\nOptional-group and supplied-value witnesses: {}",
            serde_json::json!(witnesses)
        );
        let fingerprint = extraction_fingerprint(
            &context,
            &[
                OPTIONAL_CONSTANT_AUDIT,
                &serde_json::json!(proposal).to_string(),
            ],
        );
        Some((context, fingerprint))
    }

    /// The binding and the value type occur in different cells. A type word
    /// adjacent to the field's label is evidence for a candidate, while the
    /// independent field audit still checks for constraints in all owned rows.
    fn source_text_field(&self, key: &str, selected: &BTreeSet<String>) -> Option<Field> {
        let section = self.named_contexts.get(key)?;
        if section.required_header
            || self.fixed_values.contains_key(key)
            || self.named_defaults.contains_key(key)
        {
            return None;
        }
        let header = section.optional_headers.first()?;
        let label = format!("({key})");
        let binding = self
            .named_cells
            .get(key)?
            .iter()
            .find(|cell| self.source[(*cell).clone()].trim() == format!("{key}="))?;
        let typed_text = |text: &str| {
            [
                "string defining ",
                "string specifying ",
                "string containing ",
                "text defining ",
            ]
            .iter()
            .any(|cue| text.trim_start().to_ascii_lowercase().starts_with(cue))
        };
        let descriptor = section
            .cells
            .iter()
            .find(|cell| {
                self.source[(*cell).clone()]
                    .split_once(&label)
                    .is_some_and(|(_, tail)| typed_text(tail))
            })
            .or_else(|| {
                let mut rows = section
                    .binding_rows
                    .iter()
                    .filter(|row| row.contains(binding));
                let row = rows.next().filter(|_| rows.next().is_none())?;
                let mut descriptions = row.iter().filter(|span| {
                    let text = &self.source[(*span).clone()];
                    // An explicit noun phrase describing the value in the same
                    // physical row. The field audit checks conditions and scope.
                    text.split_once("A string ")
                        .is_some_and(|(_, tail)| typed_text(&format!("string {tail}")))
                });
                descriptions
                    .next()
                    .filter(|_| descriptions.next().is_none())
            })?;
        let ordered = self.ordered();
        let evidence = [header, descriptor, binding]
            .into_iter()
            .map(|witness| {
                ordered
                    .iter()
                    .enumerate()
                    .filter(|(_, (id, span))| {
                        selected.contains(*id) && span_contains(span, witness)
                    })
                    .min_by_key(|(_, (_, span))| span.len())
                    .map(|(index, _)| index + 1)
            })
            .collect::<Option<_>>()?;
        Some(Field {
            id: key.into(),
            at: FieldBinding::Key {
                name: key.into(),
                separator: "=".into(),
            },
            value: FieldValue::Text,
            values: BTreeSet::new(),
            unit: None,
            optional: true,
            default: None,
            condition: None,
            evidence,
            case_insensitive: false,
        })
    }

    fn optional_constant_field(&self, key: &str, selected: &BTreeSet<String>) -> Option<Field> {
        let context = self.named_contexts.get(key)?;
        let header = context.optional_headers.first()?;
        if context.required_header || self.named_defaults.contains_key(key) {
            return None;
        }
        let witnesses = self.fixed_values.get(key)?;
        let witness = witnesses.first()?;
        if witness.evidence.len() != 2 || witnesses.iter().any(|other| other.value != witness.value)
        {
            return None;
        }
        let scalar = Scalar::from(&witness.value);
        let ordered = self.ordered();
        let evidence = witness
            .evidence
            .iter()
            .chain(std::iter::once(header))
            .map(|witness| {
                ordered
                    .iter()
                    .enumerate()
                    .filter(|(_, (id, span))| {
                        selected.contains(*id) && span_contains(span, witness)
                    })
                    .min_by_key(|(_, (_, span))| span.len())
                    .map(|(index, _)| index + 1)
            })
            .collect::<Option<_>>()?;
        Some(Field {
            id: key.into(),
            at: FieldBinding::Key {
                name: key.into(),
                separator: "=".into(),
            },
            value: FieldValue::Enumeration,
            values: BTreeSet::from([scalar]),
            unit: None,
            optional: true,
            default: None,
            condition: None,
            evidence,
            case_insensitive: false,
        })
    }

    pub(super) fn recover_named_field(
        &self,
        key: &str,
        prior: &Review,
        task: &NamedFieldTask,
        llm: &LlmCall<'_>,
        issues: &mut Vec<String>,
    ) -> Result<Option<Review>, LlmCallResult> {
        let selected = &task.selected;
        let context = &task.context;
        let ask = |prompt| {
            blank_as_empty(llm.run_text_step_limited_with_temperature(
                prompt,
                context,
                llm.max_tokens().min(512),
                0.0,
            ))
        };
        let mut field = if task.strategy == NamedFieldStrategy::SourceText {
            let Some(field) = self.source_text_field(key, selected) else {
                return Ok(None);
            };
            issues.push("typed_named_value_from_owned_source".into());
            field
        } else if task.strategy == NamedFieldStrategy::BoundValue {
            let answer = blank_as_empty(llm.run_text_grammar_step(
                BOUND_FIELD_VALUE,
                context,
                llm.max_tokens().min(384),
                BOUND_FIELD_GRAMMAR,
            ))?;
            let Ok(mut properties) = parse_stage_response::<FieldProperties>(&answer) else {
                issues.push("bound_field_value_not_established".into());
                return Ok(None);
            };
            if properties.0.contains_key("at") || properties.0.contains_key("id") {
                issues.push("bound_field_response_redefined_binding".into());
                return Ok(None);
            }
            properties.0.insert(
                "id".into(),
                serde_json::value::to_raw_value(key).expect("a string is JSON"),
            );
            let Some(field) = serde_json::to_string(&properties)
                .ok()
                .and_then(|raw| parse_named_field(&raw, key))
            else {
                issues.push("invalid_bound_field_value_properties".into());
                return Ok(None);
            };
            issues.push("value_interpreted_for_structurally_bound_field".into());
            field
        } else if let Some(field) = self.optional_constant_field(key, selected) {
            issues.push("named_constant_candidate_from_source".into());
            field
        } else {
            let answer = ask(NAMED_FIELD_PROPOSAL)?;
            if strip_code_fences(&answer).trim() == "null" {
                issues.push("named_parameter_source_unresolved".into());
                return Ok(None);
            }
            if let Some(field) = parse_named_field(&answer, key) {
                field
            } else {
                issues.push("named_parameter_response_schema".into());
                let prompt = format!("{NAMED_FIELD_PROPOSAL}\n{NAMED_FIELD_JSON_REPAIR}");
                let Some(repaired) = parse_named_field(&ask(&prompt)?, key) else {
                    issues.push("named_parameter_repair_unadmitted".into());
                    return Ok(None);
                };
                repaired
            }
        };
        let ordered = self.ordered();
        let numbered_source = |number: usize| {
            let (id, span) = ordered.get(number.checked_sub(1)?)?;
            selected
                .contains(*id)
                .then(|| &self.source[(*span).clone()])
        };
        if field.evidence.is_empty()
            || field
                .evidence
                .iter()
                .any(|number| numbered_source(*number).is_none())
        {
            issues.push("named_parameter_proposal_invalid_evidence".into());
            let proposal = serde_json::json!(&field);
            let citation_context = format!("{context}\nProposed field: {proposal}");
            let answer = blank_as_empty(llm.run_semantic_text_step(
                FIELD_CITATION_REPAIR,
                &citation_context,
                llm.max_tokens().min(128),
                false,
            ))?;
            if !field.replace_citations(&answer, |n| numbered_source(n).is_some()) {
                return Ok(None);
            }
            issues.push("named_parameter_citations_reidentified_for_review".into());
        }
        if let Some(spans) = self.named_cells.get(key) {
            let Some(bindings) = spans
                .iter()
                .map(|witness| {
                    ordered
                        .iter()
                        .enumerate()
                        .filter(|(_, (id, span))| {
                            selected.contains(*id) && span_contains(span, witness)
                        })
                        .min_by_key(|(_, (_, span))| span.len())
                        .map(|(index, _)| index + 1)
                })
                .collect::<Option<BTreeSet<_>>>()
            else {
                issues.push("named_parameter_binding_context_unavailable".into());
                return Ok(None);
            };
            field.evidence.extend(bindings);
        }
        if task.strategy == NamedFieldStrategy::BoundValue
            && let Some(witnesses) = self.named_defaults.get(key)
            && let Some(first) = witnesses.first()
        {
            if !field.optional
                || witnesses.iter().any(|w| w.value != first.value)
                || field
                    .default
                    .clone()
                    .is_some_and(|value| Literal::from(value) != first.value)
            {
                issues.push("bound_field_conflicting_source_default".into());
                return Ok(None);
            }
            for span in witnesses.iter().flat_map(|w| &w.evidence) {
                let proof = ordered
                    .iter()
                    .enumerate()
                    .filter(|(_, (id, excerpt))| {
                        selected.contains(*id) && span_contains(excerpt, span)
                    })
                    .min_by_key(|(_, (_, excerpt))| excerpt.len());
                let Some((index, _)) = proof else {
                    issues.push("bound_field_default_context_unavailable".into());
                    return Ok(None);
                };
                field.evidence.insert(index + 1);
            }
            field.default = Some(Scalar::from(&first.value));
        }
        let citations: Vec<_> = field
            .evidence
            .iter()
            .filter_map(|number| numbered_source(*number))
            .collect();
        if !matches!(&field.at, FieldBinding::Key { name, separator } if name == key && separator == "=")
            || (!self.named_cells.contains_key(key)
                && !citations
                    .iter()
                    .any(|source| explicit_keys(source).contains(key)))
            || field.default.as_ref().is_some_and(|value| {
                !citations.iter().any(|quote| {
                    if matches!(field.value, FieldValue::Decimal) {
                        decimal_default_witness(quote, value)
                    } else {
                        contains_token(quote, &value.spelling())
                    }
                })
            })
        {
            issues.push("named_parameter_proposal_unbound_or_unsupported".into());
            return Ok(None);
        }
        let mut accepted_parameters = BTreeMap::new();
        if let Some(condition) = &field.condition {
            let dependencies = self.named_condition_prerequisites(prior, key, selected);
            let Some(Fact::Parameter { binding, value, .. }) =
                dependencies.get(condition.parameter.as_str())
            else {
                issues.push("named_parameter_condition_dependency_unresolved".into());
                return Ok(None);
            };
            let trigger = match binding {
                Binding::Key { name, .. } => name,
                _ => &condition.parameter,
            };
            if condition.parameter == field.id
                || !value.contains_literal(&condition.equals.clone().into())
                || !citations.iter().any(|source| {
                    contains_token(source, trigger)
                        && contains_token(source, &condition.equals.spelling())
                })
            {
                issues.push("named_parameter_condition_unbound_or_unsupported".into());
                return Ok(None);
            }
            let subject = self.subject();
            let mut required = local_id(&subject, &condition.parameter)
                .into_iter()
                .collect::<Vec<_>>();
            while let Some(id) = required.pop() {
                if accepted_parameters.contains_key(&id) {
                    continue;
                }
                let Some(record) = prior.records.get(&id).filter(|record| {
                    matches!(
                        record.finding.supported_fact(),
                        Some(Fact::Parameter { message, .. }) if message == &subject
                    )
                }) else {
                    continue;
                };
                required.extend(record.requires.iter().cloned());
                accepted_parameters.insert(id, record.clone());
            }
        }
        if task.strategy == NamedFieldStrategy::BoundValue
            && field.values.iter().any(|value| {
                !citations
                    .iter()
                    .any(|quote| contains_token(quote, &value.spelling()))
            })
        {
            issues.push("bound_field_domain_literal_missing_from_citations".into());
            return Ok(None);
        }
        field.normalize_closed_domain();
        let review_input = format!("{context}\nProposed field: {}", serde_json::json!(field));
        let answer = if task.strategy == NamedFieldStrategy::SourceConstant {
            blank_as_empty(llm.evidence_review(|| {
                llm.run_text_grammar_step(
                    OPTIONAL_CONSTANT_AUDIT,
                    &review_input,
                    llm.max_tokens().min(120),
                    message_framing::REVIEW_JSON,
                )
            }))?
        } else {
            blank_as_empty(llm.run_semantic_text_step(
                NAMED_FIELD_AUDIT,
                &review_input,
                llm.max_tokens().min(120),
                true,
            ))?
        };
        match serde_json::from_str::<Entailment>(&strip_code_fences(&answer)) {
            Ok(Entailment { entailed: true }) => {}
            Ok(Entailment { entailed: false }) => {
                issues.push("named_parameter_review_rejected".into());
                return Ok(None);
            }
            Err(_) => {
                issues.push("named_parameter_review_invalid_response".into());
                return Ok(None);
            }
        }
        let operative = &prior.records[&format!("{}:operative", self.subject())].evidence;
        let proof = ordered
            .iter()
            .enumerate()
            .filter(|(_, (id, _))| operative.contains(*id))
            .map(|(index, _)| index + 1)
            .collect();
        let accepted = BTreeSet::from([field.id.clone()]);
        let proposal = Proposal {
            operative: proof,
            payload: PayloadCoverage::Partial,
            fields: vec![field],
            rule: None,
            gate: None,
            blank_terminator: None,
            fields_well_formed: true,
        };
        let decision = Decision {
            operative: true,
            complete_payload: false,
            accepted,
        };
        Ok(Some(Review {
            position_reviews: Vec::new(),
            fingerprint: self.fingerprint(),
            records: self.finish_with_parameters(proposal, decision, accepted_parameters),
        }))
    }

    fn named_refinement_keys(&self, prior: &Review) -> BTreeSet<&str> {
        if !self.named_cells.is_empty() {
            let selected = self.recovery_scope(prior);
            return self
                .named_cells
                .iter()
                .filter_map(|(key, witnesses)| {
                    selected
                        .iter()
                        .any(|id| {
                            witnesses
                                .iter()
                                .any(|witness| span_contains(&self.excerpts[id], witness))
                        })
                        .then_some(key.as_str())
                })
                .collect();
        }
        prior
            .records
            .get(&format!("{}:operative", self.subject()))
            .into_iter()
            .flat_map(|record| &record.evidence)
            .filter_map(|anchor| self.occurrences.get(anchor))
            .flatten()
            .flat_map(|id| {
                let source = &self.source[self.excerpts[id].clone()];
                source.match_indices('=').filter_map(move |(at, _)| {
                    let tail = source[at + 1..].trim_start();
                    (tail.is_empty()
                        || tail.starts_with(['<', ',', '('])
                        || tail.starts_with("&lt;"))
                    .then(|| assigned_key(source, at))
                    .flatten()
                })
            })
            .chain(self.unbound_explicit_keys(prior))
            .collect()
    }

    fn refine_numbered_tuple(
        &self,
        prior: &Review,
        llm: &LlmCall<'_>,
        hint: NumericTupleHint,
        replacing_qualifications: bool,
    ) -> Result<Option<Review>, LlmCallResult> {
        let NumericTupleHint {
            definition,
            types,
            cell,
        } = hint;
        let Some(operative) = prior.records.get(&format!("{}:operative", self.subject())) else {
            return Ok(None);
        };
        let selected = self
            .occurrences
            .iter()
            .filter(|(id, _)| operative.evidence.contains(*id))
            .flat_map(|(_, ids)| ids.iter().cloned())
            .collect::<BTreeSet<_>>();
        let ordered = self.ordered();
        let proof: BTreeSet<_> = ordered
            .iter()
            .enumerate()
            .filter(|(_, (id, _))| operative.evidence.contains(*id))
            .map(|(index, _)| index + 1)
            .collect();
        if proof.is_empty() || !selected.contains(ordered[definition - 1].0) {
            return Ok(None);
        }
        let source =
            crate::utils::stringutils::mask_embedded_data_uris(&self.context(Some(&selected)));
        let mut input = format!(
            "{source}\nTotal positional slots: {}. The excerpt numbered {definition} contains the count and original type list.\nOriginal types in position order: {}",
            types.len(),
            serde_json::json!(types)
        );
        let mut existing_names = BTreeMap::new();
        // Preserve the actual operand identities when a counted declaration is
        // reconstructed from partial records. Identity is independent of the
        // correctness of a previously inferred unit or presence.
        let subject = self.subject();
        for (id, record) in &prior.records {
            if let Some(Fact::Parameter {
                message, binding, ..
            }) = record.finding.supported_fact()
            {
                let Binding::Position { index } = binding else {
                    return Ok(None);
                };
                let Some(name) = id.strip_prefix(&format!("{subject}:")) else {
                    return Ok(None);
                };
                if message != &subject
                    || *index >= types.len()
                    || local_id(&subject, name).as_ref() != Some(id)
                    || existing_names.insert(*index, name.to_owned()).is_some()
                {
                    return Ok(None);
                }
            }
        }
        if !replacing_qualifications && !existing_names.is_empty() {
            input.push_str("\nThe table headings describe the message and its parameter column separately. Check whether each numbered position is occupied on transmission, including positions transmitted with a zero value. Use the measured quantity for each operand and an unspecified unit where the source gives only a reference system.");
        }
        if replacing_qualifications {
            let subject = self.subject();
            let Some(Fact::PayloadContract { parameters, .. }) = prior
                .records
                .get(&format!("{subject}:payload_contract"))
                .and_then(|record| record.finding.supported_fact())
            else {
                return Ok(None);
            };
            if existing_names.keys().copied().ne(0..types.len()) {
                return Ok(None);
            }
            let previous: BTreeMap<_, _> = parameters
                .iter()
                .map(|id| (id, &prior.records[id]))
                .collect();
            input.push_str(&format!(
                "\nPreviously accepted parameters: {}. If a previous unit denotes a related quantity rather than the field itself, give the actual source unit. Check each omission default and prior qualification against the exact source clauses.",
                serde_json::json!(previous)
            ));
        }
        let source_excerpts = ordered
            .iter()
            .enumerate()
            .filter(|(_, (id, _))| selected.contains(*id))
            .map(|(index, (_, span))| (index + 1, &self.source[(*span).clone()]));
        let qualifications = if let Some(qualification) = (!replacing_qualifications)
            .then(|| explicit_final_omission(types.len(), definition, &cell, source_excerpts))
            .flatten()
        {
            qualification
        } else {
            let answer = match llm.run_text_grammar_step(
                NUMBERED_TUPLE,
                &input,
                llm.max_tokens().min(500),
                NUMBERED_TUPLE_GRAMMAR,
            ) {
                Err(LlmCallResult::BlankTextCompletion) => return Ok(None),
                result => result?,
            };
            let Ok(qualification) =
                serde_json::from_str::<TupleQualification>(&strip_code_fences(&answer))
            else {
                return Ok(None);
            };
            qualification
        };
        let known_excerpts: Vec<_> = qualifications
            .evidence
            .iter()
            .filter_map(|&number| {
                let (id, span) = ordered.get(number.checked_sub(1)?)?;
                selected
                    .contains(*id)
                    .then(|| &self.source[(*span).clone()])
            })
            .collect();
        if qualifications.minimum > types.len()
            || qualifications.units.len() != types.len()
            || qualifications.defaults.len() != types.len()
            || !qualifications.evidence.contains(&definition)
            || qualifications.evidence.len() != known_excerpts.len()
            || qualifications.units.iter().flatten().any(|unit| {
                unit.trim().is_empty()
                    || !known_excerpts.iter().any(|text| {
                        contains_token(&text.to_ascii_lowercase(), &unit.to_ascii_lowercase())
                    })
            })
            || qualifications
                .defaults
                .iter()
                .enumerate()
                .any(|(index, default)| {
                    default.is_some_and(|value| {
                        index < qualifications.minimum
                            || !known_excerpts
                                .iter()
                                .any(|text| witnessed_numeric_default(text, value))
                    })
                })
        {
            return Ok(None);
        }
        let checked = format!(
            "{input}\nProposed qualifications: {}",
            serde_json::json!(qualifications)
        );
        let affirmed = match llm
            .evidence_review(|| llm.run_text_choice_step(NUMBERED_TUPLE_REVIEW, &checked, 2))
        {
            Ok(answer) => answer.trim() == "1",
            Err(LlmCallResult::BlankTextCompletion) => false,
            Err(error) => return Err(error),
        };
        if !affirmed {
            return Ok(None);
        }
        let fields: Vec<_> = types
            .into_iter()
            .zip(qualifications.units)
            .zip(qualifications.defaults)
            .enumerate()
            .map(|(position, ((value, unit), default))| Field {
                id: existing_names
                    .remove(&position)
                    .unwrap_or_else(|| format!("field_{}", position + 1)),
                at: FieldBinding::Position(position),
                value,
                values: BTreeSet::new(),
                unit,
                optional: position >= qualifications.minimum,
                default: default.map(Scalar::Integer),
                condition: None,
                evidence: qualifications.evidence.clone(),
                case_insensitive: false,
            })
            .collect();
        let accepted = fields.iter().map(|field| field.id.clone()).collect();
        let proposal = Proposal {
            operative: proof,
            payload: PayloadCoverage::Complete,
            fields,
            rule: None,
            gate: None,
            blank_terminator: None,
            fields_well_formed: true,
        };
        let decision = Decision {
            operative: true,
            complete_payload: true,
            accepted,
        };
        Ok(Some(Review {
            position_reviews: Vec::new(),
            fingerprint: self.fingerprint(),
            records: self.finish(proposal, decision),
        }))
    }

    pub(super) fn refine_positional_qualifications(
        &self,
        prior: &Review,
        llm: &LlmCall<'_>,
    ) -> Result<Option<Review>, LlmCallResult> {
        let Some(hint) = self.numbered_numeric_hint() else {
            return Ok(None);
        };
        self.refine_numbered_tuple(prior, llm, hint, true)
    }

    fn numbered_numeric_hint(&self) -> Option<NumericTupleHint> {
        let ordered = self.ordered();
        let owned: Vec<_> = ordered
            .iter()
            .enumerate()
            .filter(|(_, (id, span))| {
                self.declaration_proof.contains(*id)
                    && self.source[(*span).clone()]
                        .split(|ch: char| !ch.is_ascii_alphanumeric())
                        .any(|token| numeric_slot(token).is_some_and(|(_, index)| index == Some(1)))
            })
            .collect();
        if owned.is_empty() {
            return None;
        }
        let analysis = simplelexer::tablelexer::DocumentAnalysis::parse(self.source);
        let mut result = None;
        for item in &analysis.tables {
            for row in &analysis.table(item).rows {
                let Some((index, _)) = owned.iter().find(|(_, (_, span))| {
                    row.span.start == span.start && row.span.end == span.end
                }) else {
                    continue;
                };
                for (cell, types) in row.cells.iter().filter_map(|cell| {
                    indexed_numeric_fields(cell.text).map(|types| (cell.text, types))
                }) {
                    if row
                        .cells
                        .iter()
                        .filter(|cell| {
                            !self.names.iter().any(|name| name == cell.text.trim())
                                && cell.text.trim().parse::<usize>() == Ok(types.len())
                        })
                        .count()
                        == 1
                        && result
                            .replace(NumericTupleHint {
                                definition: index + 1,
                                types,
                                cell: cell.into(),
                            })
                            .is_some()
                    {
                        return None;
                    }
                }
            }
        }
        result
    }

    fn interpret_with_prior(
        &self,
        llm: &LlmCall<'_>,
        prior: Option<&str>,
        strict_authority: bool,
        authority_rows: Option<&BTreeMap<String, String>>,
        mut issues: Option<&mut Vec<String>>,
    ) -> Result<Review, LlmCallResult> {
        let profile = message_completion::inference_profile(llm);
        self.interpret_with_profile(&profile, strict_authority, authority_rows, |prompt, data| {
            let response = if let Some(prior) = prior.filter(|_| prompt == PROPOSE) {
                let context = crate::utils::stringutils::mask_embedded_data_uris(data);
                let specific = format!(
                    "{PROPOSE}\n\n{PAYLOAD_REFINEMENT}\nPreviously admitted and unresolved records:\n{prior}"
                );
                llm.run_text_step_limited_with_temperature(
                    &specific,
                    &context,
                    llm.max_tokens().min(1600),
                    0.0,
                )
            } else if prompt == DECIMAL_FIELDS_REFINE {
                llm.run_text_grammar_step(
                    prompt,
                    data,
                    llm.max_tokens().min(900),
                    DECIMAL_FIELDS_GRAMMAR,
                )
            } else if matches!(prompt, SEND_GATE_PROPOSE | SEND_GATE_REPAIR) {
                llm.run_text_grammar_step(
                    prompt,
                    data,
                    llm.max_tokens().min(900),
                    SEND_GATE_GRAMMAR,
                )
            } else if matches!(
                prompt,
                PROPOSE | RESPONSE_PROPOSE | RULE_PROPOSE | TIMING_PROPOSE | CAPABILITY_PROPOSE
            ) {
                llm.run_text_step_limited_with_temperature(
                    prompt,
                    data,
                    llm.max_tokens().min(1600),
                    0.0,
                )
            } else if prompt == position::WIDE_REVIEW {
                llm.run_semantic_text_step(prompt, data, llm.max_tokens().min(120), true)
            } else if matches!(
                prompt,
                RULE_REVIEW
                    | COVERAGE_REVIEW
                    | RESPONSE_COVERAGE_REVIEW
                    | SEND_GATE_REVIEW
                    | EXPLICIT_SEND_MODAL_REVIEW
                    | OPEN_DOMAIN_REVIEW
                    | DECIMAL_TUPLE_REVIEW
            ) {
                llm.run_semantic_text_step(
                    prompt,
                    data,
                    llm.max_tokens().min(120),
                    true,
                )
                .map(|answer| {
                    serde_json::from_str::<Entailment>(&strip_code_fences(&answer))
                        .map_or(
                            "2",
                            |assessment| if assessment.entailed { "1" } else { "2" },
                        )
                        .into()
                })
            } else {
                llm.evidence_review(|| llm.run_text_choice_step(prompt, data, 2))
            };
            let answer = blank_as_empty(response)?;
            if matches!(prompt, PROPOSE | RESPONSE_PROPOSE)
                && let Some(issues) = issues.as_deref_mut()
            {
                recover_payload_proposal(answer, issues, || {
                    blank_as_empty(llm.run_text_step_limited_with_temperature(
                        &format!("{prompt}\n{PROPOSAL_RECOVERY}"),
                        data,
                        llm.max_tokens().min(1600),
                        0.0,
                    ))
                })
            } else {
                Ok(answer)
            }
        })
    }

    #[cfg(test)]
    fn interpret_with<E>(
        &self,
        ask: impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<Review, E> {
        self.interpret_with_authority(false, None, ask)
    }

    #[cfg(test)]
    fn interpret_with_authority<E>(
        &self,
        strict: bool,
        authority_rows: Option<&BTreeMap<String, String>>,
        ask: impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<Review, E> {
        self.interpret_with_profile("controlled", strict, authority_rows, ask)
    }

    fn interpret_with_profile<E>(
        &self,
        profile: &str,
        strict: bool,
        authority_rows: Option<&BTreeMap<String, String>>,
        mut ask: impl FnMut(&str, &str) -> Result<String, E>,
    ) -> Result<Review, E> {
        let mut proof = BTreeSet::new();
        let mut selected = BTreeSet::new();
        let ordered = self.ordered();
        let mut own_definition = false;
        for (anchor, local) in self
            .occurrences
            .iter()
            .filter(|(id, _)| self.declaration_proof.contains(*id))
            .chain(
                self.occurrences
                    .iter()
                    .filter(|(id, _)| !self.declaration_proof.contains(*id)),
            )
        {
            let own = self.declaration_proof.contains(anchor);
            if self.prior_authority_conflict || (!own && !own_definition) {
                break;
            }
            let span = &self.excerpts[anchor];
            let start = self
                .source
                .ceil_char_boundary(span.start.saturating_sub(850));
            let preceding = &self.source[start..span.start];
            let passage = ordered
                .iter()
                .filter(|(id, span)| local.contains(*id) && !span.is_empty())
                .filter(|(id, span)| {
                    !ordered.iter().any(|(other, outer)| {
                        id != other
                            && local.contains(*other)
                            && outer.start <= span.start
                            && outer.end >= span.end
                    })
                })
                .filter_map(|(_, span)| self.source.get((*span).clone()))
                .collect::<Vec<_>>()
                .join("\n");
            let mut input = format!(
                "Selected identity anchor\n{}\nCandidate passage (including enclosing table or prose)\n{passage}\nEarlier source (context only)\n{preceding}",
                self.declaration_proof
                    .iter()
                    .filter(|id| !self.rejected_authority_anchors.contains(*id))
                    .map(|id| &self.source[self.excerpts[id].clone()])
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            if strict {
                input.push_str("\nEnclosing section path (context only)\n");
                input.push_str(&self.section_path(anchor));
            }
            if let Some(retrieved) = self.fragment_contexts.get(anchor) {
                input = serde_json::json!({
                    "selection": self.names, "original_continued_definition": retrieved.authority,
                    "intervening_printed_headings_for_scope_review": self.section_path(anchor),
                    "scope_question":"Which printed heading applies to the actual selected selector? Distinguish the matching table title from intervening headings limited to other identities. A matching title alone is insufficient."
                }).to_string();
            }
            let authority_prompt = if self.selector_anchors.contains(anchor) {
                SELECTOR_AUTHORITY
            } else if strict && own {
                DOCUMENT_AUTHORITY
            } else {
                AUTHORITY
            };
            let accepted = if let Some((_, negative)) = self
                .authority_challenge
                .as_ref()
                .filter(|(candidate, _)| candidate == anchor)
            {
                if let Some(row) = authority_rows.and_then(|rows| rows.get(anchor)) {
                    input = row.clone();
                }
                input.push_str("\nEnclosing section (context only)\n");
                input.push_str(&self.section_path(anchor));
                input.push_str("\nExact source cited in the previous negative authority finding\n");
                input.push_str(&self.source[negative.clone()]);
                ask(CONTRADICTED_AUTHORITY, &input)?.trim() == "1"
            } else if let Some(rows) = authority_rows.filter(|_| own) {
                match rows.get(anchor) {
                    Some(row) => ask(TABLE_ROW_AUTHORITY, row)?.trim() == "1",
                    None => false,
                }
            } else {
                (!strict && self.catalogue_proof.contains(anchor))
                    || ask(authority_prompt, &input)?.trim() == "1"
            };
            if accepted {
                own_definition |= own;
                selected.extend(local.iter().cloned());
                if let Some(passages) = self.prose_passages.get(anchor) {
                    selected.extend(
                        passages
                            .iter()
                            .filter(|passage| passage.selected())
                            .map(|passage| evidence_id(&passage.span)),
                    );
                }
                if let Some((index, _)) = ordered
                    .iter()
                    .enumerate()
                    .find(|(_, (id, _))| *id == anchor)
                {
                    proof.insert(index + 1);
                }
            }
        }
        let context = self.context(Some(&selected));
        let review_prose =
            self.prose_passages.values().flatten().any(|passage| {
                passage.selected() && selected.contains(&evidence_id(&passage.span))
            });
        let response = self.direction == PayloadDirection::Response;
        let answer = if proof.is_empty() {
            String::new()
        } else if response {
            ask(RESPONSE_PROPOSE, &self.response_context(&selected))?
        } else {
            ask(PROPOSE, &context)?
        };
        let mut proposal = Proposal::parse(&answer);
        let decimal_payload = !response
            && proposal
                .fields
                .iter()
                .any(|field| matches!(field.value, FieldValue::Decimal));
        let decimal_hint = decimal_payload
            .then(|| self.decimal_list_hint(&selected))
            .flatten();
        let focused_decimal = decimal_payload && proposal.payload == PayloadCoverage::Partial;
        if focused_decimal {
            let input = match &decimal_hint {
                Some((evidence, ids)) => format!(
                    "{context}\nCandidate ordered field IDs derived from the typed cells at evidence {evidence}\n{}",
                    serde_json::json!(ids)
                ),
                None => context.clone(),
            };
            let mut refined = Proposal::parse(&ask(DECIMAL_FIELDS_REFINE, &input)?);
            if let Some((evidence, ids)) = &decimal_hint {
                for field in &mut refined.fields {
                    if field.evidence.contains(evidence)
                        && let Some(position) = ids.iter().position(|id| id == &field.id)
                    {
                        field.at = FieldBinding::Position(position);
                    }
                }
            }
            if refined.fields_well_formed && refined.fields.len() > proposal.fields.len() {
                proposal.fields = refined.fields;
                proposal.fields_well_formed = true;
                proposal.payload = refined.payload;
            }
        }
        if let Some((evidence, ids)) = &decimal_hint {
            proposal.normalize_packed_decimal_ids(*evidence, ids);
        }
        if response {
            proposal.rule = None;
        }
        let packed_decimal_tuple = focused_decimal && decimal_hint.as_ref().is_some_and(|(evidence, ids)| {
            proposal.fields.len() == ids.len()
                && proposal.fields.iter().map(|field| field.id.as_str()).collect::<BTreeSet<_>>().len() == ids.len()
                && proposal.fields.iter().all(|field| matches!(field.value, FieldValue::Decimal)
                    && matches!(field.at, FieldBinding::Position(position)
                        if ids.get(position) == Some(&field.id) && field.evidence.contains(evidence)))
        });
        proposal.operative = proof;
        if !proposal.operative.is_empty() && proposal.fields.is_empty() {
            let candidates: Vec<_> = ordered
                .iter()
                .enumerate()
                .filter_map(|(index, (id, span))| {
                    let row = self.empty_rows.iter().find(|row| row.span == **span)?;
                    let label = row.label.as_ref().filter(|_| {
                        selected.contains(*id) && row.excludes != Some(self.direction)
                    })?;
                    Some((
                        index + 1,
                        &self.source[row.span.clone()],
                        &self.source[label.clone()],
                    ))
                })
                .take(7)
                .collect();
            let mut empty_witness = None;
            if candidates.len() <= 6 {
                let direction = if response {
                    "successful response"
                } else {
                    "outgoing request"
                };
                for (index, row, label) in candidates {
                    let input = format!(
                        "Selected direction: {direction}\nExact row label: {label}\nExact source row\n{row}"
                    );
                    if ask(EMPTY_SLOT_REVIEW, &input)?.trim() == "1"
                        && empty_witness.replace(index).is_some()
                    {
                        empty_witness = None;
                        break;
                    }
                }
            }
            if let Some(index) = empty_witness {
                proposal.payload = PayloadCoverage::Empty;
                proposal.fields_well_formed = true;
                proposal.operative.insert(index);
            } else if self.empty_rows.iter().any(|row| {
                selected
                    .iter()
                    .any(|id| span_contains(&self.excerpts[id], &row.span))
            }) {
                // A model's empty interpretation of a table needs an exact,
                // single-valued payload slot of the selected direction.
                proposal.payload = PayloadCoverage::Partial;
            }
        }
        let gate_excerpts = ordered
            .iter()
            .filter_map(|(id, span)| {
                if !selected.contains(*id) {
                    return None;
                }
                let text = self.source[(*span).clone()].to_ascii_lowercase();
                (["sent", "send", "transmit"]
                    .iter()
                    .any(|term| text.contains(term))
                    && ["after", "before", "only when", "only if"]
                        .iter()
                        .any(|term| text.contains(term)))
                .then_some((*id).to_owned())
            })
            .collect::<BTreeSet<_>>();
        if !response && !proposal.operative.is_empty() && !gate_excerpts.is_empty() {
            let gate_context = self.context(Some(&gate_excerpts));
            let mut answer = ask(SEND_GATE_PROPOSE, &gate_context)?;
            for attempt in 0..2 {
                let Ok(mut gate) = serde_json::from_str::<SendGate>(&strip_code_fences(&answer))
                else {
                    break;
                };
                let grounded = (1..=6).contains(&gate.conditions.len())
                    && gate
                        .conditions
                        .iter()
                        .map(|condition| &condition.input)
                        .collect::<BTreeSet<_>>()
                        .len()
                        == gate.conditions.len()
                    && gate.evidence.iter().all(|index| {
                        index
                            .checked_sub(1)
                            .and_then(|i| ordered.get(i))
                            .is_some_and(|(id, _)| gate_excerpts.contains(*id))
                    })
                    && !gate.evidence.is_empty()
                    && gate.conditions.iter().all(|condition| {
                        if condition.input.trim().is_empty() {
                            return false;
                        }
                        let Some(index) = self.bind_rule_quote(
                            &ordered,
                            &gate_excerpts,
                            &gate.evidence,
                            &condition.witness,
                        ) else {
                            return false;
                        };
                        gate.evidence.insert(index);
                        true
                    });
                if !grounded {
                    break;
                }
                let mut modes = gate
                    .conditions
                    .iter()
                    .filter_map(|condition| explicit_send_modality(&condition.witness));
                let explicit = modes
                    .next()
                    .filter(|first| modes.all(|other| &other == first));
                let review_prompt = if let Some(modality) = explicit {
                    gate.modality = modality;
                    EXPLICIT_SEND_MODAL_REVIEW
                } else {
                    SEND_GATE_REVIEW
                };
                let review = format!(
                    "{gate_context}\nProposed sending gate ({:?})\n{}",
                    gate.modality,
                    gate.conditions
                        .iter()
                        .map(|condition| format!(
                            "{} = {}. Original words: {}",
                            condition.input.replace('_', " "),
                            condition.enabled,
                            condition.witness
                        ))
                        .collect::<Vec<_>>()
                        .join("\n")
                );
                if ask(review_prompt, &review)?.trim() == "1" {
                    proposal.gate = Some(gate);
                    break;
                }
                if attempt == 0 {
                    answer = ask(
                        SEND_GATE_REPAIR,
                        &format!(
                            "{review}\nOriginal proposed JSON\n{}",
                            serde_json::json!(gate)
                        ),
                    )?;
                }
            }
        }
        let mut decision = Decision::default();
        if !proposal.operative.is_empty() {
            decision.operative = true;
            if proposal.fields.len() <= MAX_FIELDS_PER_PAYLOAD_REVIEW {
                for field in &mut proposal.fields {
                    if matches!(field.value, FieldValue::Decimal)
                        && let Some((evidence, ids)) = &decimal_hint
                        && !matches!(&field.at, FieldBinding::Position(position)
                            if ids.get(*position) == Some(&field.id) && field.evidence.contains(evidence))
                    {
                        continue;
                    }
                    if !field.evidence.iter().any(|index| {
                        index
                            .checked_sub(1)
                            .and_then(|i| ordered.get(i))
                            .is_some_and(|(id, span)| {
                                let original = self.source[(*span).clone()].trim();
                                selected.contains(*id)
                                    && !self.names.contains(original)
                                    && (!matches!(field.value, FieldValue::Decimal)
                                        || !original.starts_with('#'))
                            })
                    }) {
                        continue;
                    }
                    let original_value = field.normalize_closed_domain();
                    // Models can omit a redundant location. Recover only exact
                    // literal witnesses from already admitted source excerpts.
                    for value in &field.values {
                        let value = value.spelling();
                        if field.evidence.iter().any(|&n| {
                            n.checked_sub(1).and_then(|i| ordered.get(i)).is_some_and(
                                |(_, span)| contains_token(&self.source[(*span).clone()], &value),
                            )
                        }) {
                            continue;
                        }
                        if let Some((index, _)) = ordered
                            .iter()
                            .enumerate()
                            .filter(|(_, (id, span))| {
                                selected.contains(*id)
                                    && contains_token(&self.source[(*span).clone()], &value)
                            })
                            .min_by_key(|(_, (_, span))| span.len())
                        {
                            field.evidence.insert(index + 1);
                        }
                    }
                    field.unit = field.unit.take().filter(|unit| !unit.trim().is_empty());
                    if review_prose {
                        self.bind_prose_field_evidence(field, &ordered, &selected);
                    }
                    if field.evidence.iter().any(|&n| {
                        n.checked_sub(1)
                            .and_then(|i| ordered.get(i))
                            .is_none_or(|(id, _)| !selected.contains(*id))
                    }) {
                        continue;
                    }
                    let cited = field
                        .evidence
                        .iter()
                        .filter_map(|&n| ordered.get(n - 1))
                        .map(|(_, span)| &self.source[(*span).clone()])
                        .collect::<Vec<_>>()
                        .join("\n");
                    // A notation such as name=<type> explicitly states the key.
                    // Correct a conflicting positional proposal only with an exact name match.
                    if !matches!(field.at, FieldBinding::Key { .. })
                        && explicit_keys(&cited).contains(field.id.as_str())
                    {
                        field.at = FieldBinding::Key {
                            name: field.id.clone(),
                            separator: "=".into(),
                        };
                    }
                    let mut input = format!(
                        "Cited passages\n{cited}\nClaim\nThe {} {} field at position or binding {} has type {:?}, unit {}, and {} presence. Listed enum values: {}.",
                        if field.optional {
                            "optional"
                        } else {
                            "required"
                        },
                        if response { "response" } else { "outgoing" },
                        serde_json::json!(field.at),
                        field.value,
                        field.unit.as_deref().unwrap_or("unspecified"),
                        if field.optional {
                            "optional"
                        } else {
                            "required"
                        },
                        serde_json::json!(field.values)
                    );
                    if !field.values.is_empty() {
                        input.push_str(" Verify that the exact literals are the complete domain of this field, not sample values.");
                    }
                    if review_prose {
                        input.push_str("\nSelected declaration and scoped original passages for ownership and qualifications\n");
                        input.push_str(&context);
                        input.push_str("\nRequire the cited passages to establish this field for the selected declaration. Check whether each cited continuation actually applies to this field, and preserve any conditions or disagreements. Passage proximity and examples alone cannot establish payload semantics.");
                    }
                    if matches!(field.value, FieldValue::Decimal) {
                        input.push_str(&format!(
                            " The local field label is {:?}.",
                            field.id.replace('_', " ")
                        ));
                    }
                    if let Some(condition) = &field.condition {
                        if !contains_token(&cited, &condition.equals.spelling()) {
                            continue;
                        }
                        input.push_str(&format!(
                            "\nThe field is required only when this condition holds: {}. Verify the trigger and behavior when the condition is false.",
                            serde_json::json!(condition)
                        ));
                    }
                    if let Some(default) = &field.default {
                        let source_has_default = if matches!(field.value, FieldValue::Decimal) {
                            decimal_default_witness(&cited, default)
                        } else {
                            contains_token(&cited, &default.spelling())
                        };
                        if !source_has_default {
                            continue;
                        }
                        input.push_str(&format!(
                            "\nVerify the specified value when this field is omitted: {}.",
                            serde_json::json!(default)
                        ));
                    }

                    let supported = if packed_decimal_tuple {
                        field
                            .unit
                            .as_ref()
                            .is_none_or(|unit| contains_token(&cited, unit))
                            && match named_decimal_default(&cited, &field.id) {
                                Some(value) => {
                                    field.optional
                                        && matches!(field.default, Some(Scalar::Integer(actual)) if value == actual)
                                }
                                None => field.default.is_none(),
                            }
                    } else {
                        ask(
                            if response {
                                RESPONSE_FIELD_REVIEW
                            } else if matches!(field.value, FieldValue::Decimal) {
                                DECIMAL_FIELD_REVIEW
                            } else {
                                FIELD_REVIEW
                            },
                            &input,
                        )?
                        .trim()
                            == "1"
                    };
                    if supported {
                        if !response
                            && let Some((unit, evidence, input)) = self.fragment_unit_review(
                                field,
                                &ordered,
                                &selected,
                                &proposal.operative,
                            )
                            && ask(FRAGMENT_UNIT_REVIEW, &input)?.trim() == "1"
                        {
                            field.unit = Some(unit.into());
                            field.evidence.extend(evidence);
                        }
                        if response
                            && field
                                .values
                                .iter()
                                .any(|value| matches!(value, Scalar::Text(_)))
                        {
                            for (i, (_, span)) in ordered.iter().enumerate() {
                                let clause = &self.source[(*span).clone()];
                                if explicit_case_insensitivity(clause)
                                    && ask(
                                        RESPONSE_CASE_REVIEW,
                                        &format!(
                                            "{context}\n{input}\nCandidate case rule\n{clause}"
                                        ),
                                    )?
                                    .trim()
                                        == "1"
                                {
                                    field.evidence.insert(i + 1);
                                    field.case_insensitive = true;
                                    break;
                                }
                            }
                        }
                        decision.accepted.insert(field.id.clone());
                    } else if !response && let Some(original) = original_value {
                        let wider = format!(
                            "Cited definition\n{cited}\nProposed field: {original:?}, {} presence, binding {}, unit {}. The source also mentions the values {}.",
                            if field.optional {
                                "optional"
                            } else {
                                "required"
                            },
                            serde_json::json!(field.at),
                            field.unit.as_deref().unwrap_or("unspecified"),
                            serde_json::json!(field.values)
                        );
                        if ask(OPEN_DOMAIN_REVIEW, &wider)?.trim() == "1" {
                            field.value = original;
                            field.values.clear();
                            decision.accepted.insert(field.id.clone());
                        }
                    }
                }
                let bind_rule =
                    |rule| self.witnessed_rule(rule, &ordered, &selected, &decision.accepted);
                let approved = serde_json::json!(
                    proposal
                        .fields
                        .iter()
                        .filter(|field| decision.accepted.contains(&field.id))
                        .collect::<Vec<_>>()
                );
                let mut candidate = proposal.rule.take().and_then(bind_rule);
                let mut rejected = None;
                let has_numeric = proposal.fields.iter().any(|field| {
                    matches!(field.value, FieldValue::Integer | FieldValue::Decimal)
                        && decision.accepted.contains(&field.id)
                });
                let has_enum = proposal.fields.iter().any(|field| {
                    matches!(field.value, FieldValue::Enumeration)
                        && decision.accepted.contains(&field.id)
                });
                let specialization = if has_numeric {
                    Some(TIMING_PROPOSE)
                } else if has_enum {
                    Some(CAPABILITY_PROPOSE)
                } else {
                    None
                };
                for attempt in 0..2 {
                    if response {
                        break;
                    }
                    if candidate.is_none() && !decision.accepted.is_empty() {
                        let revision = rejected.as_ref().map_or_else(String::new, |prior| format!(
                            "\nThe proposed rule was not affirmed. Recheck the trigger, action and modality. Return a replacement only if it preserves what the source says. Prior proposal: {prior}"
                        ));
                        let request = format!("{context}\nApproved fields\n{approved}{revision}");
                        let prompt = if attempt == 1 {
                            specialization.unwrap_or(RULE_PROPOSE)
                        } else {
                            RULE_PROPOSE
                        };
                        let answer = ask(prompt, &request)?;
                        candidate = serde_json::from_str::<Rule>(&strip_code_fences(&answer))
                            .ok()
                            .and_then(bind_rule);
                    }
                    let Some(rule) = candidate.take() else {
                        if attempt == 0 && specialization.is_some() {
                            continue;
                        }
                        break;
                    };
                    let proposed = serde_json::json!(rule);
                    if rejected.as_ref() == Some(&proposed) {
                        break;
                    }
                    let input = format!(
                        "{context}\nExact source condition: {}\nCapability clause: {}\nProposed behavior: {}",
                        rule.witness,
                        rule.scope_witness.as_deref().unwrap_or("none proposed"),
                        rule.claim()
                    );
                    if ask(RULE_REVIEW, &input)?.trim() == "1" {
                        proposal.rule = Some(rule);
                        break;
                    }
                    rejected = Some(proposed);
                }
                if proposal.fields_well_formed
                    && (proposal.payload == PayloadCoverage::Empty || !proposal.fields.is_empty())
                    && proposal
                        .fields
                        .iter()
                        .all(|field| decision.accepted.contains(&field.id))
                {
                    let typed_fields: Vec<_> = proposal
                        .fields
                        .iter()
                        .map(|field| {
                            format!(
                                "{} {:?} value, unit {}",
                                if field.optional {
                                    "optional"
                                } else {
                                    "required"
                                },
                                field.value,
                                field.unit.as_deref().unwrap_or("unspecified")
                            )
                        })
                        .collect();
                    let coverage_source = if response {
                        self.response_context(&selected)
                    } else {
                        context.clone()
                    };
                    let mut input = format!(
                        "{coverage_source}\nThe bounded decoder would consume {} {} field(s): {}.\nDeclared literal domains: {}",
                        proposal.fields.len(),
                        if response { "response" } else { "outgoing" },
                        typed_fields.join(", "),
                        serde_json::json!(
                            proposal
                                .fields
                                .iter()
                                .map(|f| &f.values)
                                .collect::<Vec<_>>()
                        )
                    );
                    input.push_str(&format!(
                        "\nVerify each field against its own source clause. Check the positional or keyed binding, units or dimension, conditional presence, and effective value on omission. A null default is a claim that no effective default is specified for that field. The unit of a quantity mentioned in a field description may differ from the unit of the field itself. Reject a qualified or omitted requirement even if these fields could be serialized.\nProposed field claims with their citations: {}",
                        serde_json::json!(proposal.fields)
                    ));
                    decision.complete_payload = ask(
                        if response {
                            RESPONSE_COVERAGE_REVIEW
                        } else if packed_decimal_tuple {
                            DECIMAL_TUPLE_REVIEW
                        } else {
                            COVERAGE_REVIEW
                        },
                        &input,
                    )?
                    .trim()
                        == "1";
                    if !response
                        && decision.complete_payload
                        && proposal.payload == PayloadCoverage::Empty
                    {
                        let definition = proposal
                            .operative
                            .iter()
                            .filter_map(|index| ordered.get(index - 1))
                            .map(|(_, span)| &self.source[(*span).clone()])
                            .collect::<Vec<_>>()
                            .join("\n");
                        for (i, (_, span)) in ordered.iter().enumerate() {
                            let clause = &self.source[(*span).clone()];
                            if explicit_optional_nul(clause)
                                && ask(
                                    BLANK_TERMINATOR_REVIEW,
                                    &format!("Selected original definition\n{definition}\nCandidate shared rule\n{clause}"),
                                )?
                                .trim()
                                    == "1"
                            {
                                proposal.blank_terminator = Some(i + 1);
                                break;
                            }
                        }
                    }
                    if decision.complete_payload && !proposal.fields.is_empty() {
                        proposal.payload = PayloadCoverage::Complete;
                    }
                }
            }
        }
        if packed_decimal_tuple && !decision.complete_payload {
            decision.accepted.clear();
        }
        let proposed_count = proposal.fields.len();
        let drafts = if decision.operative && !packed_decimal_tuple {
            self.wide_position_drafts(&mut proposal.fields)
        } else {
            BTreeMap::new()
        };
        let mut review = Review {
            position_reviews: Vec::new(),
            fingerprint: self.fingerprint(),
            records: self.finish(proposal, decision),
        };
        if !drafts.is_empty() {
            self.review_wide_positions(&mut review, drafts, proposed_count, profile, &mut ask)?;
        }
        Ok(review)
    }

    fn bind_rule_quote(
        &self,
        ordered: &[(&str, &Range<usize>)],
        selected: &BTreeSet<String>,
        proposed: &BTreeSet<usize>,
        quote: &str,
    ) -> Option<usize> {
        if quote.trim().len() < 8 {
            return None;
        }
        if let Some(index) = proposed.iter().copied().find(|&index| {
            index
                .checked_sub(1)
                .and_then(|i| ordered.get(i))
                .is_some_and(|(id, span)| {
                    selected.contains(*id) && self.source[(*span).clone()].contains(quote)
                })
        }) {
            return Some(index);
        }
        let mut found = None;
        for (index, (id, span)) in ordered.iter().enumerate() {
            if !selected.contains(*id) {
                continue;
            }
            for offset in overlapping_match_offsets(&self.source[(*span).clone()], quote) {
                let at = span.start + offset;
                match found {
                    None => found = Some((at, index + 1, span.len())),
                    Some((previous, _, length)) if previous == at && span.len() < length => {
                        found = Some((at, index + 1, span.len()));
                    }
                    Some((previous, _, _)) if previous != at => return None,
                    _ => {}
                }
            }
        }
        found.map(|(_, index, _)| index)
    }

    pub(super) fn supports_evidence(&self, record: &Record) -> bool {
        if matches!(record.finding, Finding::Structural { .. }) {
            return self.supports_subject_evidence(record);
        }
        if !record
            .evidence
            .iter()
            .all(|id| self.excerpts.contains_key(id))
        {
            return false;
        }
        // The field proposal binds presence to a local selector, never to an
        // external runtime input. A partial saved payload has no enclosing
        // contract that could independently check this binding.
        if let Finding::ModelSupported {
            fact:
                Fact::Parameter {
                    binding,
                    presence: Presence::Conditional { when, .. },
                    ..
                },
        } = &record.finding
            && !matches!(
                (binding, when),
                (Binding::Key { .. }, Predicate::ParameterEquals { .. })
            )
        {
            return false;
        }
        if matches!(
            record.finding,
            Finding::ModelSupported {
                fact: Fact::Cardinality {
                    minimum: 0,
                    maximum: 0,
                    ..
                }
            }
        ) && self.empty_rows.iter().any(|row| {
            record
                .evidence
                .iter()
                .any(|id| span_contains(&self.excerpts[id], &row.span))
        }) {
            return self.empty_rows.iter().any(|row| {
                row.label.is_some()
                    && row.excludes != Some(self.direction)
                    && record.evidence.contains(&evidence_id(&row.span))
            });
        }
        if matches!(
            &record.finding,
            Finding::ModelSupported {
                fact: Fact::Parameter {
                    value: ValueType::Enumeration {
                        case_sensitive: false,
                        ..
                    },
                    ..
                }
            }
        ) {
            return self.direction == PayloadDirection::Response
                && record.evidence.iter().any(|id| {
                    explicit_case_insensitivity(&self.source[self.excerpts[id].clone()])
                });
        }
        if matches!(
            &record.finding,
            Finding::ModelSupported {
                fact: Fact::BehaviorRule {
                    effect: Effect::RequireEmptyPayload { nul_optional: true },
                    ..
                }
            }
        ) {
            return self.direction == PayloadDirection::Outgoing
                && record
                    .evidence
                    .iter()
                    .any(|id| explicit_optional_nul(&self.source[self.excerpts[id].clone()]));
        }
        if let Finding::ModelSupported {
            fact:
                Fact::BehaviorRule {
                    applicability: Applicability::When { predicate },
                    ..
                },
        } = &record.finding
        {
            let mut conditions = Vec::new();
            predicate.source_conditions(&mut conditions);
            return conditions.iter().all(|condition| {
                record
                    .evidence
                    .iter()
                    .any(|id| self.source[self.excerpts[id].clone()].contains(condition))
            });
        }
        true
    }

    pub(super) fn supports_variant_binding(&self, id: &str, record: &Record) -> bool {
        let subject = self.subject();
        let prefix = format!("{subject}:variant_selector:");
        let branch_prefix = format!("{subject}:variant_payload:");
        if let Some((literal, suffix)) = id
            .strip_prefix(&branch_prefix)
            .and_then(|part| part.rsplit_once(':'))
            && matches!(record.finding, Finding::ModelSupported { .. })
        {
            let mut keys = record
                .requires
                .iter()
                .filter_map(|id| id.strip_prefix(&prefix));
            let Some(key) = keys.next().filter(|_| keys.next().is_none()) else {
                return false;
            };
            let valid = match (suffix, record.finding.supported_fact()) {
                (
                    "cardinality",
                    Some(Fact::Cardinality {
                        minimum: 1,
                        maximum: 1,
                        ..
                    }),
                ) => true,
                (
                    "contract",
                    Some(Fact::PayloadContract {
                        parameters,
                        cardinality,
                        ..
                    }),
                ) => {
                    cardinality == &format!("{branch_prefix}{literal}:cardinality")
                        && parameters == &BTreeSet::from([format!("{prefix}{key}")])
                }
                _ => false,
            };
            return valid
                && record.evidence.iter().any(|id| {
                    self.excerpts.get(id).is_some_and(|span| {
                        selector_only_clause(&self.source[span.clone()], key, literal)
                    })
                });
        }
        let Some(expected) = id.strip_prefix(&prefix) else {
            return true;
        };
        let Some(Fact::Parameter {
            binding: Binding::Key { name, separator },
            value: ValueType::CanonicalEnumeration { values },
            ..
        }) = record.finding.supported_fact()
        else {
            return false;
        };
        name == expected
            && separator == "="
            && record.evidence.iter().any(|id| {
                self.excerpts.get(id).is_some_and(|span| {
                    keyed_enumerations(&self.source[span.clone()])
                        .iter()
                        .any(|(key, literals)| {
                            *key == name
                                && literals
                                    .iter()
                                    .copied()
                                    .eq(values.iter().map(String::as_str))
                        })
                })
            })
    }

    pub(super) fn supports_decimal_binding(&self, id: &str, record: &Record) -> bool {
        let Some(Fact::Parameter {
            binding,
            value: ValueType::LogicalDecimal {},
            presence,
            default,
            ..
        }) = record.finding.supported_fact()
        else {
            return true;
        };
        let Some((_, ordered)) = self.decimal_list_hint(&record.evidence) else {
            return true;
        };
        let Binding::Position { index: position } = binding else {
            return false;
        };
        let Some(label) = ordered.get(*position) else {
            return false;
        };
        if id != format!("{}:{label}", self.subject()) {
            return false;
        }
        let defaults = record
            .evidence
            .iter()
            .filter_map(|id| named_decimal_default(&self.source[self.excerpts[id].clone()], label))
            .collect::<BTreeSet<_>>();
        match defaults.len() {
            1 => {
                matches!(presence, Presence::Optional {})
                    && default.as_ref()
                        == defaults
                            .first()
                            .map(|value| Literal::Integer(*value))
                            .as_ref()
            }
            0 => default.is_none(),
            _ => false,
        }
    }

    pub(super) fn supports_numbered_binding(&self, record: &Record) -> bool {
        let Some(Fact::Parameter {
            binding,
            value,
            default,
            ..
        }) = record.finding.supported_fact()
        else {
            return true;
        };
        let Some(NumericTupleHint {
            definition, types, ..
        }) = self.numbered_numeric_hint()
        else {
            return true;
        };
        let (witness, _) = self.ordered()[definition - 1];
        if !record.evidence.contains(witness) {
            return true;
        }
        let Binding::Position { index } = binding else {
            return false;
        };
        let type_agrees = matches!(
            (types.get(*index), value),
            (Some(FieldValue::Integer), ValueType::LogicalInteger {})
                | (Some(FieldValue::Decimal), ValueType::LogicalDecimal {})
        );
        type_agrees
            && match default {
                None => true,
                Some(Literal::Integer(value)) => record.evidence.iter().any(|id| {
                    self.excerpts.get(id.as_str()).is_some_and(|span| {
                        witnessed_numeric_default(&self.source[span.clone()], *value)
                    })
                }),
                _ => false,
            }
    }

    pub(super) fn supports_subject_evidence(&self, record: &Record) -> bool {
        record.evidence == self.declaration_proof
    }

    pub(super) fn supports_reviewed_evidence(
        &self,
        record: &Record,
        operative: &Record,
        spans: &BTreeMap<&str, &Range<usize>>,
    ) -> bool {
        if self.prior_authority_conflict
            || operative.evidence.is_disjoint(&self.declaration_proof)
            || !operative
                .evidence
                .is_disjoint(&self.rejected_authority_anchors)
        {
            return false;
        }
        // A reviewer can cite exact subspans of the offered occurrence. A
        // separate occurrence must itself be cited in the authority review.
        let context: BTreeSet<_> = operative
            .evidence
            .iter()
            .filter_map(|anchor| self.occurrences.get(anchor))
            .flatten()
            .collect();
        record.evidence.iter().all(|id| {
            spans.get(id.as_str()).is_some_and(|span| {
                context
                    .iter()
                    .any(|local| span_contains(&self.excerpts[*local], span))
            })
        })
    }

    pub(super) fn bind(&self, review: &Review) -> Result<Vec<Node>, String> {
        if review.fingerprint != self.fingerprint() {
            return Ok(Vec::new());
        }
        validate_records(&review.records, |id| self.excerpts.contains_key(id))?;
        let referenced: BTreeSet<_> = review
            .records
            .values()
            .flat_map(|record| &record.evidence)
            .collect();
        referenced
            .into_iter()
            .map(|id| {
                let span = self.excerpts[id].clone();
                let quote = self
                    .source
                    .get(span.clone())
                    .ok_or_else(|| format!("Invalid evidence {id}"))?
                    .into();
                Ok(Node {
                    id: id.clone(),
                    data: NodeData::Evidence { span, quote },
                })
            })
            .collect()
    }
}

fn enclosing_title(graph: &SemanticGraph, source: &str, anchor: &Range<usize>) -> Option<String> {
    let span = graph
        .nodes
        .iter()
        .filter_map(|node| match &node.data {
            NodeData::Section { span, .. }
                if span.start <= anchor.start && anchor.end <= span.end =>
            {
                Some(span)
            }
            _ => None,
        })
        .min_by_key(|span| span.len())?;
    let title = source
        .get(span.clone())?
        .lines()
        .next()?
        .trim()
        .trim_start_matches('#')
        .trim_start_matches(|c: char| c.is_whitespace() || c.is_ascii_digit() || c == '.')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (title.len() >= 8).then_some(title)
}

fn contains_empty_braces(text: &str) -> bool {
    text.match_indices('{')
        .any(|(offset, _)| text[offset + 1..].trim_start().starts_with('}'))
}

fn is_empty_braces(text: &str) -> bool {
    text.trim()
        .strip_prefix('{')
        .and_then(|value| value.strip_suffix('}'))
        .is_some_and(|value| value.trim().is_empty())
}

fn span_contains(outer: &Range<usize>, inner: &Range<usize>) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

pub(super) fn contains_token(text: &str, value: &str) -> bool {
    let word = |character: char| character.is_alphanumeric() || character == '_';
    !value.is_empty()
        && text.match_indices(value).any(|(start, token)| {
            !text[..start].chars().next_back().is_some_and(word)
                && !text[start + token.len()..].chars().next().is_some_and(word)
        })
}

fn integer_default_literal(text: &str) -> Option<i64> {
    let literal = text
        .split_ascii_whitespace()
        .next()?
        .trim_end_matches(['.', ',', ';', ')']);
    literal
        .parse()
        .ok()
        .or_else(|| i64::try_from(message_wire::unsigned_number(literal)?).ok())
}

fn integer_default_clauses(source: &str) -> impl Iterator<Item = i64> + '_ {
    source
        .match_indices("default")
        .filter_map(|(start, keyword)| {
            if source[..start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
            {
                return None;
            }
            let tail = &source[start + keyword.len()..];
            let value = tail
                .strip_prefix("s to ")
                .or_else(|| tail.strip_prefix(" is "))
                .or_else(|| tail.strip_prefix(':').map(str::trim_start))
                .or_else(|| {
                    let (name, value) = tail.strip_prefix(' ')?.split_once(" is ")?;
                    name.chars()
                        .all(|c| {
                            c.is_alphanumeric()
                                || matches!(c, ' ' | '_' | '-' | '"' | '\'' | '`' | '“' | '”')
                        })
                        .then_some(value)
                })?;
            integer_default_literal(value)
        })
}

fn decimal_default_witness(source: &str, value: &Scalar) -> bool {
    let Scalar::Integer(value) = value else {
        return false;
    };
    integer_default_clauses(&source.to_ascii_lowercase()).any(|literal| literal == *value)
}

pub(super) fn packed_decimal_ids(cell: &str) -> Option<Vec<String>> {
    let text = cell.trim().to_ascii_lowercase();
    let marker = ["float ", "decimal "]
        .into_iter()
        .find(|marker| text.starts_with(marker))?;
    let labels: Vec<_> = text
        .strip_prefix(marker)?
        .split(marker)
        .map(str::trim)
        .collect();
    if !(2..=8).contains(&labels.len())
        || labels.iter().any(|label| {
            label.is_empty()
                || !label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b' ' | b'_' | b'-'))
        })
    {
        return None;
    }
    let ids = labels
        .iter()
        .map(|label| label.split_ascii_whitespace().collect::<Vec<_>>().join("_"))
        .collect::<Vec<_>>();
    (ids.iter().collect::<BTreeSet<_>>().len() == ids.len()).then_some(ids)
}

/// Recognize an explicit ordinal sequence followed by at most one unnumbered
/// numeric field. It supplies type and position witnesses, not presence or constraints.
fn indexed_numeric_fields(cell: &str) -> Option<Vec<FieldValue>> {
    let mut tokens = cell
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty());
    let (first, Some(1)) = numeric_slot(tokens.next()?)? else {
        return None;
    };
    let mut slots = vec![(first, Some(1))];
    slots.extend(tokens.filter_map(numeric_slot));
    let numbered = slots
        .iter()
        .take_while(|(_, number)| number.is_some())
        .count();
    if !(2..=8).contains(&slots.len())
        || numbered < 2
        || slots.len() - numbered > 1
        || slots
            .iter()
            .enumerate()
            .any(|(index, (_, number))| number.is_some_and(|number| number != index + 1))
    {
        return None;
    }
    Some(slots.into_iter().map(|(kind, _)| kind).collect())
}

fn numeric_slot(token: &str) -> Option<(FieldValue, Option<usize>)> {
    let (spelling, suffix) = token.split_at(
        token
            .find(|ch: char| ch.is_ascii_digit())
            .unwrap_or(token.len()),
    );
    let value = match spelling.to_ascii_lowercase().as_str() {
        "int" | "integer" => FieldValue::Integer,
        "float" | "decimal" => FieldValue::Decimal,
        _ => return None,
    };
    let index = if suffix.is_empty() {
        None
    } else {
        Some(suffix.parse().ok()?)
    };
    Some((value, index))
}

pub(super) fn final_default_clause(count: usize, source: &str) -> Option<i64> {
    let ordinals = [
        "", "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth",
    ];
    let ordinal = format!("{} parameter", ordinals.get(count)?);
    let lower = source.to_ascii_lowercase();
    let (_, clause) = lower.split_once(&ordinal)?;
    let (_, default) = clause.split_once("default ")?;
    let (_, value) = default.split_once(" is ")?;
    let value = integer_default_literal(value)?;
    witnessed_numeric_default(&lower, value).then_some(value)
}

pub(super) fn numbered_decimal_prefix(cell: &str) -> Option<usize> {
    let types = indexed_numeric_fields(cell)?;
    let count = types
        .iter()
        .take_while(|kind| matches!(kind, FieldValue::Decimal))
        .count();
    (count != 0
        && types[count..]
            .iter()
            .all(|kind| matches!(kind, FieldValue::Integer)))
    .then_some(count)
}

pub(super) fn numbered_numeric_count(cell: &str) -> Option<usize> {
    indexed_numeric_fields(cell).map(|types| types.len())
}

pub(super) fn declared_numeric_types(cell: &str) -> Option<Vec<ValueType>> {
    let types = indexed_numeric_fields(cell).or_else(|| {
        packed_decimal_ids(cell).map(|fields| vec![FieldValue::Decimal; fields.len()])
    })?;
    types
        .into_iter()
        .map(|value| match value {
            FieldValue::Integer => Some(ValueType::LogicalInteger {}),
            FieldValue::Decimal => Some(ValueType::LogicalDecimal {}),
            _ => None,
        })
        .collect()
}

fn explicit_final_omission<'a>(
    count: usize,
    definition: usize,
    type_cell: &str,
    passages: impl Iterator<Item = (usize, &'a str)>,
) -> Option<TupleQualification> {
    let mut witnesses =
        passages.filter_map(|(id, source)| Some((id, final_default_clause(count, source)?)));
    let (witness, value) = witnesses.next()?;
    if witnesses.next().is_some() {
        return None;
    }
    let final_unit = type_cell.rsplit_once(" in ").and_then(|(_, rest)| {
        let unit = rest.split_whitespace().next()?;
        let unit = unit.trim_end_matches(['.', ',', ';']);
        (!unit.is_empty()
            && unit.bytes().all(|byte| byte.is_ascii_alphabetic())
            && !rest
                .split(|ch: char| !ch.is_ascii_alphanumeric())
                .any(|token| numeric_slot(token).is_some()))
        .then(|| unit.to_owned())
    });
    let mut units = vec![None; count];
    units[count - 1] = final_unit;
    let mut defaults = vec![None; count];
    defaults[count - 1] = Some(value);
    Some(TupleQualification {
        minimum: count - 1,
        units,
        defaults,
        evidence: BTreeSet::from([definition, witness]),
    })
}

fn witnessed_numeric_default(source: &str, value: i64) -> bool {
    let source = source.to_ascii_lowercase();
    ["absent", "omit", "not present", "not supplied"]
        .iter()
        .any(|word| source.contains(word))
        && integer_default_clauses(&source).any(|literal| literal == value)
}

pub(super) fn named_decimal_default(source: &str, label: &str) -> Option<i64> {
    let text = source.to_ascii_lowercase();
    let long = label
        .split('_')
        .map(|word| match word {
            "min" => "minimum",
            "max" => "maximum",
            _ => word,
        })
        .collect::<Vec<_>>()
        .join(" ");
    for label in [label.replace('_', " "), long] {
        let prefix = format!("{label} defaults to ");
        for (start, _) in text.match_indices(&prefix) {
            if text[..start]
                .chars()
                .next_back()
                .is_some_and(char::is_alphanumeric)
            {
                continue;
            }
            let tail = &text[start + prefix.len()..];
            let Some((token, rest)) = tail.split_once(' ') else {
                continue;
            };
            if ["if absent", "if omitted", "when absent", "when omitted"]
                .iter()
                .any(|clause| rest.starts_with(clause))
            {
                return token
                    .parse::<i64>()
                    .ok()
                    .or_else(|| i64::try_from(message_wire::unsigned_number(token)?).ok());
            }
        }
    }
    None
}

fn local_id(root: &str, name: &str) -> Option<String> {
    (!name.is_empty()
        && name.len() <= 48
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        && !matches!(
            name,
            "operative"
                | "cardinality"
                | "payload_contract"
                | "authority_issue"
                | "payload_issue"
                | "behavior_issue"
        ))
    .then(|| format!("{root}:{name}"))
}

fn add_logical_row(
    graph: &SemanticGraph,
    anchor: &Range<usize>,
    excerpts: &mut BTreeMap<String, Range<usize>>,
) {
    let ids: BTreeMap<_, _> = graph
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), &n.data))
        .collect();
    let row_evidence: Vec<_> = graph
        .edges
        .iter()
        .filter_map(|e| {
            if matches!(
                e.relation,
                EdgeKind::Evidence {
                    role: EvidenceRole::TableRow,
                    ..
                }
            ) && let Some(NodeData::Evidence { span, .. }) = ids.get(e.to.as_str())
            {
                return Some((e.from.as_str(), span));
            }
            None
        })
        .collect();
    if let Some((row, span)) = row_evidence
        .iter()
        .find(|(_, span)| span.start <= anchor.start && anchor.end <= span.end)
    {
        excerpts.insert(evidence_id(span), (*span).clone());
        let Some(parent) = graph
            .edges
            .iter()
            .find(|e| e.relation == EdgeKind::Contains && e.to == *row)
        else {
            return;
        };
        for edge in graph
            .edges
            .iter()
            .filter(|e| e.relation == EdgeKind::Contains && e.from == parent.from)
        {
            if let Some((_, span)) = row_evidence.iter().find(|(row, _)| *row == edge.to) {
                excerpts.insert(evidence_id(span), (*span).clone());
            }
        }
    }
}

/// Retrieve adjacent original rows for review when a catalogue declaration
/// shares its cell with prose and the source has no reliable logical grouping.
fn add_following_rows(
    graph: &SemanticGraph,
    table: &Range<usize>,
    anchor: &Range<usize>,
    excerpts: &mut BTreeMap<String, Range<usize>>,
) {
    let rows: BTreeSet<_> = graph
        .edges
        .iter()
        .filter_map(|edge| {
            matches!(
                edge.relation,
                EdgeKind::Evidence {
                    role: EvidenceRole::TableRow,
                    ..
                }
            )
            .then_some(edge.to.as_str())
        })
        .collect();
    let mut following: Vec<_> = graph
        .nodes
        .iter()
        .filter_map(|node| match &node.data {
            NodeData::Evidence { span, .. }
                if anchor.end <= span.start
                    && span.end <= table.end
                    && rows.contains(node.id.as_str()) =>
            {
                Some((node.id.clone(), span))
            }
            _ => None,
        })
        .collect();
    following.sort_by_key(|(_, span)| span.start);
    for (id, span) in following.into_iter().take(6) {
        excerpts.insert(id, span.clone());
    }
}

type PayloadParts = (String, BTreeSet<String>, BTreeSet<String>);

pub(super) fn payload_parts(records: &BTreeMap<String, Record>) -> Option<PayloadParts> {
    let mut cardinalities =
        records
            .iter()
            .filter_map(|(id, record)| match record.finding.supported_fact() {
                Some(Fact::Cardinality {
                    minimum, maximum, ..
                }) => Some((id, *minimum, Some(*maximum), &record.evidence)),
                Some(Fact::OpenCardinality { minimum, .. }) => {
                    Some((id, *minimum, None, &record.evidence))
                }
                _ => None,
            });
    let (cardinality, minimum, maximum, proof) = cardinalities.next()?;
    if cardinalities.next().is_some() {
        return None;
    }
    let mut positions = BTreeMap::new();
    let mut keys = BTreeSet::new();
    let mut indexed = BTreeMap::new();
    let mut payload = false;
    let mut optional = 0;
    let mut parameters = BTreeSet::new();
    let mut evidence = proof.clone();
    for (id, record) in records {
        if let Some(Fact::Parameter {
            binding, presence, ..
        }) = record.finding.supported_fact()
        {
            let unique = match binding {
                Binding::Position { index } => positions
                    .insert(*index, matches!(presence, Presence::Required {}))
                    .is_none(),
                Binding::Key { name, .. } => keys.insert(name),
                Binding::IndexedKey { prefix, domain, .. } => {
                    indexed.insert(prefix.as_str(), domain).is_none()
                }
                Binding::Payload {} if !payload => {
                    payload = true;
                    true
                }
                Binding::Payload {} => false,
            };
            if !unique {
                return None;
            }
            match presence {
                Presence::Required {} => {}
                Presence::Optional {} if !matches!(binding, Binding::IndexedKey { .. }) => {
                    optional += 1
                }
                Presence::Optional {} => {}
                Presence::Conditional {
                    when: Predicate::ParameterEquals { parameter, value },
                    ..
                } if matches!(binding, Binding::Key { .. })
                    && matches!(records.get(parameter).and_then(|record| record.finding.supported_fact()),
                            Some(Fact::Parameter { value:domain, .. }) if domain.contains_literal(value)) =>
                {
                    optional += 1
                }
                Presence::Conditional { .. } => return None,
            }
            parameters.insert(id.clone());
            evidence.extend(record.evidence.iter().cloned());
        }
    }
    let ordinary = parameters.len().checked_sub(indexed.len())?;
    let expected_maximum = indexed.values().try_fold(ordinary, |total, domain| {
        let count = domain
            .maximum?
            .checked_sub(domain.minimum)?
            .checked_add(1)?;
        total.checked_add(usize::try_from(count).ok()?)
    });
    let overlapping_keys = indexed.iter().any(|(prefix, domain)| {
        keys.iter().any(|name| {
            name.strip_prefix(prefix)
                .is_some_and(|suffix| domain.contains(suffix))
        }) || indexed.keys().any(|other| {
            other != prefix
                && other
                    .strip_prefix(prefix)
                    .is_some_and(|tail| tail.bytes().all(|byte| byte.is_ascii_digit()))
        })
    });
    if expected_maximum != maximum
        || ordinary.checked_sub(optional) != Some(minimum)
        || (payload && maximum != Some(1))
        || (maximum.is_none() && !indexed.values().any(|domain| domain.maximum.is_none()))
        || overlapping_keys
        || !positions.keys().copied().eq(0..positions.len())
        || positions
            .values()
            .skip_while(|required| **required)
            .any(|required| *required)
    {
        return None;
    }
    Some((cardinality.clone(), parameters, evidence))
}

#[cfg(test)]
#[path = "../../../../tests/workflows/message_formalization_test.rs"]
mod tests;
