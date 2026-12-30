// SPDX-License-Identifier: Apache-2.0

//! A checked field facet is neither a complete parameter nor a payload grant.
//! Each proof starts from one operative declaration and is replayable on the
//! original bytes by the standalone IR and JSON readers.

use super::*;
use crate::workflows::message_semantics::{
    Binding, Fact, FieldProperty, Finding, IndexDomain, PrimitiveType, ValueType, VariantSelector,
};

pub(in super::super) const MARKER: &str = ":source_field_property:";

struct Witness {
    binding: Binding,
    property: FieldProperty,
    span: Range<usize>,
    corroboration: BTreeSet<String>,
    condition: Option<(usize, usize)>,
}

fn primitive(word: &str) -> Option<PrimitiveType> {
    match word {
        "int" | "integer" => Some(PrimitiveType::Integer),
        "float" | "decimal" => Some(PrimitiveType::Decimal),
        "text" | "string" => Some(PrimitiveType::Text),
        _ => None,
    }
}

fn optional_template(text: &str) -> &str {
    let text = text.trim();
    text.get(..10)
        .filter(|s| s.eq_ignore_ascii_case("(optional)"))
        .map_or(text, |_| text[10..].trim_start())
}

fn exact_key_template(cell: &str) -> Option<(Binding, Vec<FieldProperty>)> {
    let (decoded, _) = crate::utils::stringutils::decoded_entity_view(cell);
    let text = optional_template(&decoded);
    let (name, body) = text.split_once('=')?;
    if !name.as_bytes().first()?.is_ascii_alphabetic()
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
    {
        return None;
    }
    let binding = Binding::Key {
        name: name.into(),
        separator: "=".into(),
    };
    let mut properties = vec![FieldProperty::Binding {}];
    if body.is_empty() {
        return Some((binding, properties));
    }
    if let Some((head, list)) = body.trim().split_once('{')
        && let Some(literals) = list
            .strip_suffix('}')
            .and_then(message_formalization::braced_literals)
        && matches!(
            head.trim().to_ascii_lowercase().as_str(),
            "one of" | "must be one of" | "shall be one of"
        )
    {
        properties.push(FieldProperty::LiteralDomain {
            values: literals.into_iter().map(str::to_owned).collect(),
        });
        return Some((binding, properties));
    }
    let template = body.strip_prefix('<')?.strip_suffix('>')?;
    if template.contains(['<', '>'])
        || template.split_whitespace().any(|word| {
            ["or", "if", "when", "unless", "otherwise", "example"]
                .iter()
                .any(|q| word.eq_ignore_ascii_case(q))
        })
    {
        return None;
    }
    let value = primitive(template.split_whitespace().next()?)?;
    if primitive(template).as_ref() == Some(&value) {
        properties.push(FieldProperty::PrimitiveType { value });
    } else {
        let intervals = message_payload_quality::defined_integer_intervals(cell, name);
        if intervals.len() == 1 {
            let (minimum, maximum) = intervals.into_iter().next()?;
            properties.extend([
                FieldProperty::PrimitiveType { value },
                FieldProperty::IntegerInterval { minimum, maximum },
            ]);
        }
    }
    Some((binding, properties))
}

fn first_printed_index(quote: &str, prefix: &str) -> Option<u64> {
    let lower = quote.to_ascii_lowercase();
    let mut bounds = BTreeSet::new();
    for (offset, marker) in ["starting with index", "starting at index", "first index is"]
        .into_iter()
        .flat_map(|marker| lower.match_indices(marker))
    {
        let value = quote[offset + marker.len()..]
            .trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '\'' | '‘' | '’' | '"'));
        let digits = value
            .split(|c: char| !c.is_ascii_digit())
            .next()
            .unwrap_or_default();
        let Some(index) = digits
            .parse::<u64>()
            .ok()
            .filter(|n| n.to_string() == digits)
        else {
            continue;
        };
        let tail = value[digits.len()..]
            .trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '\'' | '‘' | '’' | '"'));
        let Some((examples, _)) = tail.strip_prefix('(').and_then(|p| p.split_once(')')) else {
            continue;
        };
        let labels = examples
            .trim_start_matches("that is,")
            .trim_start_matches("e.g.,");
        let found = labels
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .find(|token| {
                token
                    .strip_prefix(prefix)
                    .is_some_and(|tail| tail.starts_with(|c: char| c.is_ascii_digit()))
            });
        if found.is_some_and(|token| token.strip_prefix(prefix) == Some(digits)) {
            bounds.insert(index);
        }
    }
    (bounds.len() == 1)
        .then(|| bounds.first().copied())
        .flatten()
}

fn indexed_witnesses(span: &Range<usize>, text: &str) -> Vec<Witness> {
    let from_source = message_formalization::indexed::open_patterns(std::iter::once(text));
    message_formalization::indexed::explicit_open_prefixes(
        text,
        from_source.keys().map(String::as_str),
    )
    .into_iter()
    .filter_map(|prefix| {
        let minimum = first_printed_index(text, prefix)?;
        (from_source[prefix] == minimum).then(|| Witness {
            binding: Binding::IndexedKey {
                prefix: prefix.into(),
                separator: "=".into(),
                domain: IndexDomain {
                    minimum,
                    maximum: None,
                },
            },
            property: FieldProperty::Binding {},
            span: span.clone(),
            corroboration: BTreeSet::new(),
            condition: None,
        })
    })
    .collect()
}

fn keyed_witnesses(span: &Range<usize>, text: &str) -> impl Iterator<Item = Witness> {
    exact_key_template(text)
        .into_iter()
        .flat_map(move |(binding, properties)| {
            properties.into_iter().map(move |property| Witness {
                binding: binding.clone(),
                property,
                span: span.clone(),
                corroboration: BTreeSet::new(),
                condition: None,
            })
        })
}

/// Recover a column of empty assignments only when each printed name is
/// separately labelled in the same row. An equals sign inside a value or a
/// description alone cannot allocate a key.
fn labelled_placeholders(row: &Row<'_>, field: &Cell<'_>) -> Option<Vec<Witness>> {
    let text = optional_template(field.quote);
    let names = text
        .strip_suffix('=')?
        .split('=')
        .map(str::trim)
        .collect::<Vec<_>>();
    if names.len() < 2
        || names.iter().collect::<BTreeSet<_>>().len() != names.len()
        || names
            .iter()
            .any(|name| message_formalization::assigned_key(name, name.len()) != Some(name))
    {
        return None;
    }
    let mut descriptions = row.cells.iter().filter(|c| {
        if c.column == field.column || c.header || c.colspan != 1 || c.rowspan != 1 {
            return false;
        }
        let labels = message_formalization::parenthesized_keys(c.quote);
        names.iter().all(|name| labels.contains(name))
    });
    let description = descriptions
        .next()
        .filter(|_| descriptions.next().is_none())?;
    if row.cells.iter().any(|c| {
        c.quote.split(|ch: char| !ch.is_alphabetic()).any(|word| {
            [
                "if",
                "when",
                "unless",
                "except",
                "example",
                "historical",
                "formerly",
                "only",
            ]
            .iter()
            .any(|cue| word.eq_ignore_ascii_case(cue))
        })
    }) {
        return None;
    }
    Some(
        names
            .into_iter()
            .map(|name| {
                let at = field.span.start + (name.as_ptr().addr() - field.quote.as_ptr().addr());
                Witness {
                    binding: Binding::Key {
                        name: name.into(),
                        separator: "=".into(),
                    },
                    property: FieldProperty::Binding {},
                    // The complete column establishes the placeholder boundaries.
                    span: at..at + name.len(),
                    corroboration: [description.span, field.span]
                        .map(message_formalization::evidence_id)
                        .into(),
                    condition: None,
                }
            })
            .collect(),
    )
}

/// A conversion can join a type label directly to a selector assignment.
/// The assignment alone cannot tell us where the key starts. Require the
/// separately named key in this declaration and the independently checked
/// frame using that spelling. Neither agreement settles the complete domain.
fn selector_binding(
    subject: &str,
    row: &Row<'_>,
    field: &Cell<'_>,
    records: &BTreeMap<String, Record>,
) -> Option<Witness> {
    let (prefix, values) = super::selector_lists::listing(field.quote)?;
    if exact_key_template(field.quote).is_some() {
        return None;
    }
    let (printed, _) = prefix.split_once('=')?;
    let field_evidence = message_formalization::evidence_id(field.span);
    let mut keys = BTreeMap::<&str, BTreeSet<String>>::new();
    for record in records.values() {
        let Finding::Structural {
            fact:
                Fact::DocumentedFrameSelector {
                    message,
                    key,
                    value,
                },
        } = &record.finding
        else {
            continue;
        };
        if message != subject
            || !values.contains(value.as_str())
            || !record.evidence.contains(&field_evidence)
        {
            continue;
        }
        let Some(label) = printed.strip_suffix(key) else {
            continue;
        };
        if !label.is_empty() && primitive(&label.to_ascii_lowercase()).is_none() {
            continue;
        }
        let mut definitions = row.cells.iter().filter(|cell| {
            cell.column != field.column
                && !cell.header
                && cell.colspan == 1
                && cell.quote.match_indices(key).any(|(start, _)| {
                    let before = cell.quote[..start].trim_end();
                    (before.is_empty() || before.ends_with(['.', ';', ')']))
                        && [" is the ", " identifies ", " specifies "]
                            .iter()
                            .any(|cue| cell.quote[start + key.len()..].starts_with(cue))
                })
        });
        if let Some(definition) = definitions.next().filter(|_| definitions.next().is_none()) {
            let proof = keys.entry(key).or_default();
            proof.insert(message_formalization::evidence_id(definition.span));
            proof.extend(record.evidence.iter().cloned());
        }
    }
    if keys.len() != 1 {
        return None;
    }
    let (name, corroboration) = keys.pop_first()?;
    Some(Witness {
        binding: Binding::Key {
            name: name.into(),
            separator: "=".into(),
        },
        property: FieldProperty::Binding {},
        span: field.span.clone(),
        corroboration,
        condition: None,
    })
}

fn guarded_key_witnesses(span: &Range<usize>, text: &str) -> Vec<Witness> {
    let mut witnesses = Vec::new();
    let (rendered, locations) = crate::utils::stringutils::decoded_entity_view(text);
    let boundaries = rendered
        .chars()
        .zip(locations)
        .filter_map(|(c, (_, end))| matches!(c, ';' | '\n').then_some(end))
        .chain(std::iter::once(text.len()));
    let mut start = 0;
    for end in boundaries {
        let line = &text[start..end];
        let clause = line.trim().trim_end_matches(';');
        let at = span.start + start + line.len() - line.trim_start().len();
        start = end;
        let Some((condition, assignment)) = clause.split_once(',') else {
            continue;
        };
        let head = condition.to_ascii_lowercase();
        if !["if ", "when "]
            .iter()
            .any(|prefix| head.starts_with(prefix))
            || condition.split_whitespace().count() < 2
            || condition.len() > 256
            || head.contains("example")
            || head.contains("otherwise")
        {
            continue;
        }
        let Some(operand) = ["supply ", "provide ", "include "]
            .iter()
            .find_map(|verb| assignment.trim_start().strip_prefix(verb))
            .map(|s| s.trim_end_matches('.'))
        else {
            continue;
        };
        let Some((binding, properties)) = exact_key_template(operand) else {
            continue;
        };
        let offset = operand.as_ptr().addr() - text.as_ptr().addr();
        let operand = (span.start + offset)..(span.start + offset + operand.len());
        witnesses.extend(properties.into_iter().map(|property| Witness {
            binding: binding.clone(),
            property,
            span: operand.clone(),
            // The whole cell also shows the relation between the two excerpts.
            corroboration: [message_formalization::evidence_id(span)].into(),
            condition: Some((at, at + condition.len())),
        }));
    }
    witnesses
}

fn examples(row: &Row<'_>) -> bool {
    row.cells.iter().any(|cell| {
        let label = cell.quote.trim_start().to_ascii_lowercase();
        [
            "example",
            "for example",
            "worked example",
            "worked exchange",
        ]
        .iter()
        .any(|prefix| label.starts_with(prefix))
    })
}

fn field_headers<'a>(catalogue: &'a Catalogue<'_>, row: &'a Row<'_>) -> Option<[&'a Cell<'a>; 4]> {
    if let Some(fields) = catalogue.count_and_field_cells(row) {
        return Some(fields);
    }
    // Alternate descriptive headings are corroborated by the count value
    // and the independent field declaration. Columns may appear in any order.
    let headings: Vec<_> = catalogue
        .rows
        .iter()
        .filter(|header| header.table == row.table && header.grid_row == 0)
        .flat_map(|header| &header.cells)
        .collect();
    let headed = |names: &[&str]| {
        let mut fields = headings.iter().copied().filter(|cell| {
            names
                .iter()
                .any(|name| cell.quote.trim().eq_ignore_ascii_case(name))
        });
        fields.next().filter(|_| fields.next().is_none())
    };
    let field_header = headed(&[
        "payload",
        "parameters in wire order",
        "fields in wire order",
    ])?;
    let count_header = headed(&[
        "count",
        "field count",
        "parameter count",
        "fields",
        "number of parameters",
    ])?;
    let count = row
        .cells
        .iter()
        .find(|cell| cell.column == count_header.column)?;
    let cell = row
        .cells
        .iter()
        .find(|cell| cell.column == field_header.column)?;
    Some([count_header, count, field_header, cell])
}

fn positional_witnesses(
    span: &Range<usize>,
    text: &str,
    count: usize,
    exact: bool,
) -> Vec<Witness> {
    // A type word standing alone can establish a sole operand. It cannot
    // assign syntax or sending obligations by itself.
    if exact
        && count == 1
        && let Some(value) = primitive(text.trim())
    {
        return [
            FieldProperty::Binding {},
            FieldProperty::PrimitiveType { value },
        ]
        .into_iter()
        .map(|property| Witness {
            binding: Binding::Payload {},
            property,
            span: span.clone(),
            corroboration: BTreeSet::new(),
            condition: None,
        })
        .collect();
    }
    let measured: Vec<_> =
        message_formalization::position::measured_position_properties(text, count)
            .into_iter()
            .enumerate()
            .flat_map(|(index, (part, unit, value))| {
                let at = (span.start + part.start)..(span.start + part.end);
                [
                    FieldProperty::Binding {},
                    FieldProperty::PrimitiveType { value },
                    FieldProperty::Unit { unit: unit.into() },
                ]
                .into_iter()
                .map(move |property| Witness {
                    binding: Binding::Position { index },
                    property,
                    span: at.clone(),
                    corroboration: BTreeSet::new(),
                    condition: None,
                })
            })
            .collect();
    if !measured.is_empty() {
        return measured;
    }
    message_formalization::declared_numeric_types(text)
        .filter(|fields| exact && fields.len() == count)
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(index, value)| Some((index, PrimitiveType::from_value(&value)?)))
        .flat_map(|(index, value)| {
            [
                FieldProperty::Binding {},
                FieldProperty::PrimitiveType { value },
            ]
            .into_iter()
            .map(move |property| Witness {
                binding: Binding::Position { index },
                property,
                span: span.clone(),
                corroboration: BTreeSet::new(),
                condition: None,
            })
        })
        .collect()
}

fn covers(span: &Range<usize>, contained: &Range<usize>) -> bool {
    span.start <= contained.start && contained.end <= span.end
}

/// A comma-delimited list of single typed names in a counted field column.
/// Its first position also has to agree with a source-bound parameter record.
fn typed_position_list(span: &Range<usize>, text: &str, count: usize) -> Option<Vec<Witness>> {
    let mut names = BTreeSet::new();
    let mut witnesses = Vec::new();
    for (index, item) in text.split(',').enumerate() {
        let item = item.trim();
        let mut words = item.split_whitespace();
        let value = primitive(words.next()?)?;
        let name = words.next()?;
        if words.next().is_some()
            || !names.insert(name)
            || message_formalization::assigned_key(name, name.len()) != Some(name)
            || [
                "if", "when", "unless", "or", "optional", "required", "example", "only", "and",
            ]
            .iter()
            .any(|cue| name.eq_ignore_ascii_case(cue))
        {
            return None;
        }
        let start = span.start + (item.as_ptr().addr() - text.as_ptr().addr());
        for property in [
            FieldProperty::Binding {},
            FieldProperty::PrimitiveType { value },
        ] {
            witnesses.push(Witness {
                binding: Binding::Position { index },
                property,
                span: start..start + item.len(),
                corroboration: [message_formalization::evidence_id(span)].into(),
                condition: None,
            });
        }
    }
    (count >= 2 && names.len() == count).then_some(witnesses)
}

fn already_verified(
    catalogue: &Catalogue<'_>,
    records: &BTreeMap<String, Record>,
    subject: &str,
    witness: &Witness,
) -> bool {
    if witness.condition.is_some() {
        return false;
    }
    if let Binding::Key { name, .. } = &witness.binding
        && records
            .values()
            .any(|row| match (&witness.property, &row.finding) {
                (
                    FieldProperty::Unit { unit },
                    Finding::Structural {
                        fact:
                            Fact::DocumentedFieldUnit {
                                message,
                                label,
                                unit: recorded,
                            },
                    },
                ) => message == subject && label == name && unit == recorded,
                (
                    FieldProperty::LiteralDomain { values },
                    Finding::Structural {
                        fact:
                            Fact::NamedValueDomain {
                                message,
                                key,
                                values: recorded,
                            },
                    },
                ) => message == subject && key == name && values == recorded,
                _ => false,
            })
    {
        return true;
    }
    records.values().any(|record| {
        let Some(Fact::Parameter { message, binding, value, unit, .. }) = record.finding.supported_fact() else {
            return false;
        };
        if message != subject || binding != &witness.binding
            || !record.evidence.iter().any(|id| {
                matches!(catalogue.nodes.get(id.as_str()), Some(NodeData::Evidence { span, .. }) if covers(span, &witness.span))
            })
        {
            return false;
        }
        match &witness.property {
            FieldProperty::Binding {} => true,
            FieldProperty::PrimitiveType { value: documented } => PrimitiveType::from_value(value).as_ref() == Some(documented),
            FieldProperty::Unit { unit: documented } => unit.as_ref().is_some_and(|earlier|
                earlier == documented || message_payload_quality::same_epoch_measurement(earlier,documented)),
            FieldProperty::LiteralDomain { values: documented } => match value {
                ValueType::CanonicalEnumeration { values } | ValueType::Enumeration { values, case_sensitive:true } => values == documented,
                ValueType::IntegerEnumeration { values } => values.iter().map(i64::to_string).collect::<BTreeSet<_>>() == *documented,
                _ => false,
            },
            FieldProperty::IntegerInterval { minimum, maximum } => {
                let Binding::Key { name, .. } = binding else { return false; };
                records.get(&format!("{subject}:source_integer_interval:{name}")).is_some_and(|r|
                    matches!(&r.finding, Finding::Structural { fact: Fact::DocumentedIntegerInterval { minimum: low, maximum: high, .. } }
                        if low == minimum && high == maximum))
            }
        }
    })
}

fn competing_variant_is_foreign(
    catalogue: &Catalogue<'_>,
    projection: &MessageProjection,
    subject: &str,
    records: &BTreeMap<String, Record>,
) -> bool {
    let Some(alternatives) = records.get(&format!("{subject}:payload_alternatives")) else {
        return false;
    };
    let Some(Fact::PayloadAlternatives { variants, .. }) = alternatives.finding.supported_fact()
    else {
        return false;
    };
    let own_keys = catalogue.named_slots(projection);
    !variants.is_empty()
        && variants.iter().all(|variant| {
            let VariantSelector::Value { parameter, .. } = &variant.selector else {
                return false;
            };
            let Some(Fact::Parameter {
                binding: Binding::Key { name, .. },
                ..
            }) = records
                .get(parameter)
                .and_then(|r| r.finding.supported_fact())
            else {
                return false;
            };
            if own_keys.contains(name.as_str()) {
                return false;
            }
            catalogue
                .declaration_cells
                .iter()
                .filter(|(id, _)| {
                    !projection.declarations.contains(**id)
                        && catalogue.role(id) == DeclarationRole::Candidate
                })
                .flat_map(|(_, cells)| cells)
                .any(|&(r, _)| {
                    let Some([_, _, _, field]) = field_headers(catalogue, &catalogue.rows[r])
                    else {
                        return false;
                    };
                    field
                        .quote
                        .trim_start()
                        .split_once('=')
                        .is_some_and(|(key, _)| key == name)
                        && variant.evidence.iter().any(|id| {
                            matches!(catalogue.nodes.get(id.as_str()),
                        Some(NodeData::Evidence { span, .. }) if covers(span,field.span))
                        })
                })
        })
}

pub(in super::super) struct Admission {
    pub(in super::super) records: BTreeMap<String, Record>,
    pub(in super::super) evidence: BTreeSet<(usize, usize)>,
}

fn physical_alternative(node: &NodeData) -> Option<&DeclarationAlternative> {
    let NodeData::Declaration {
        alternatives,
        identity_conflict: false,
        category_disagreement,
    } = node
    else {
        return None;
    };
    if let [alternative] = alternatives.as_slice()
        && !category_disagreement
    {
        return Some(alternative);
    }
    // Two classifications can describe the same printed owner. Require the
    // independently reviewed occurrence and identical original citations.
    let reviewed = alternatives
        .iter()
        .find(|alternative| alternative.origin.is_reviewed_catalogue())?;
    alternatives
        .iter()
        .all(|alternative| {
            alternative.name == reviewed.name
                && alternative.name_evidence == reviewed.name_evidence
                && alternative.declaration_evidence == reviewed.declaration_evidence
        })
        .then_some(reviewed)
}

impl Catalogue<'_> {
    /// An owner and count may explicitly span several field rows. An
    /// additional inherited cell can qualify the fields on the current row.
    fn self_contained_field_row(
        &self,
        row: &Row<'_>,
        owner: &Cell<'_>,
        count: &Cell<'_>,
        field: &Cell<'_>,
    ) -> bool {
        field.rowspan == 1
            && !self
                .rows
                .iter()
                .filter(|earlier| earlier.table == row.table && earlier.grid_row < row.grid_row)
                .any(|earlier| {
                    earlier.cells.iter().any(|cell| {
                        cell.span != owner.span
                            && cell.span != count.span
                            && row.grid_row < earlier.grid_row.saturating_add(cell.rowspan)
                    })
                })
    }

    pub(in super::super) fn field_properties(
        &self,
        projection: &MessageProjection,
        subject: &str,
        records: &BTreeMap<String, Record>,
    ) -> Option<Admission> {
        let operative = format!("{subject}:operative");
        let authority = records.get(&operative)?;
        if !matches!(authority.finding.supported_fact(), Some(Fact::OperativeDefinition { message }) if message == subject)
        {
            return None;
        }
        // Authority must identify one physical owner occurrence. A model's
        // text match or a nearby corroborating amount is insufficient.
        let declarations = projection.resolved_declarations()?;
        if declarations.len() != 1 {
            return None;
        }
        let declaration = declarations.first()?;
        let alternative = physical_alternative(self.nodes.get(declaration.as_str())?)?;
        let locations = self.locations(declaration);
        let [(position, owner)] = locations.as_slice() else {
            return None;
        };
        if self.role(declaration) != DeclarationRole::Candidate
            || owner.quote != alternative.name
            || owner.colspan != 1
            || !authority
                .evidence
                .contains(&alternative.declaration_evidence)
        {
            return None;
        }
        let row = &self.rows[*position];
        let [count_header, count, field_header, column] = field_headers(self, row)?;
        if column.span == owner.span
            || count.span == owner.span
            || column.span == count.span
            || column.colspan != 1
            || count.colspan != 1
        {
            return None;
        }
        let (size, exact) = if let Ok(n) = count.quote.trim().parse::<usize>() {
            (n, true)
        } else {
            let n = match message_payload_cardinality::count_cell(count_header.quote, count.quote) {
                Some(message_payload_cardinality::Bound::Minimum(n)) => n,
                _ => count
                    .quote
                    .trim()
                    .strip_suffix(" minimum")?
                    .trim()
                    .parse()
                    .ok()?,
            };
            (n, false)
        };
        let mut proposals = positional_witnesses(column.span, column.quote, size, exact);
        if !examples(row) && self.self_contained_field_row(row, owner, count, column) {
            proposals.extend(selector_binding(subject, row, column, records));
            if proposals.is_empty()
                && let Some(ordered) = typed_position_list(column.span, column.quote, size)
                && ordered.iter().any(|w| {
                    matches!(w.binding, Binding::Position { index: 0 })
                        && matches!(w.property, FieldProperty::PrimitiveType { .. })
                        && already_verified(self, records, subject, w)
                })
            {
                proposals.extend(ordered);
            }
        }
        let field_cells = std::iter::once((row, column)).chain(
            self.rows
                .iter()
                .skip(position + 1)
                .take_while(|r| {
                    r.table == row.table
                        && r.grid_row < row.grid_row.saturating_add(owner.rowspan)
                        && !r.cells.iter().any(|cell| {
                            cell.column <= owner.column && owner.column < cell.column + cell.colspan
                        })
                })
                .filter_map(|r| {
                    Some((
                        r,
                        r.cells
                            .iter()
                            .find(|cell| cell.column == column.column && cell.colspan == 1)?,
                    ))
                }),
        );
        for (row, fields) in field_cells.filter(|(r, _)| !examples(r)) {
            proposals.extend(keyed_witnesses(fields.span, fields.quote));
            proposals.extend(guarded_key_witnesses(fields.span, fields.quote));
            if self.self_contained_field_row(row, owner, count, fields)
                && let Some(placeholders) = labelled_placeholders(row, fields)
            {
                proposals.extend(placeholders);
            }
            for cell in row.cells.iter().filter(|cell| cell.span != owner.span) {
                proposals.extend(indexed_witnesses(cell.span, cell.quote));
            }
        }
        for (key, declarations) in self.named_witnesses(projection) {
            let Some((unit, proof)) = self.named_epoch_unit(projection, key) else {
                continue;
            };
            let [definition] = declarations.as_slice() else {
                continue;
            };
            let binding = Binding::Key {
                name: key.into(),
                separator: "=".into(),
            };
            let mut append = |property| {
                if !proposals
                    .iter()
                    .any(|w| w.binding == binding && w.property == property)
                {
                    proposals.push(Witness {
                        binding: binding.clone(),
                        property,
                        span: (**definition).clone(),
                        corroboration: proof.clone(),
                        condition: None,
                    });
                }
            };
            append(FieldProperty::Binding {});
            append(FieldProperty::Unit { unit: unit.into() });
        }
        let mut proofs = BTreeMap::<_, Vec<_>>::new();
        let has_branches = records.contains_key(&format!("{subject}:payload_alternatives"))
            && !competing_variant_is_foreign(self, projection, subject, records);
        for witness in proposals {
            if has_branches && witness.condition.is_none() {
                continue;
            }
            let binding = serde_json::json!(&witness.binding).to_string();
            let facet = match &witness.property {
                FieldProperty::Binding {} => "binding",
                FieldProperty::PrimitiveType { .. } => "type",
                FieldProperty::Unit { .. } => "unit",
                FieldProperty::LiteralDomain { .. } => "choices",
                FieldProperty::IntegerInterval { .. } => "range",
            };
            proofs
                .entry((binding, witness.condition, facet))
                .or_default()
                .push(witness);
        }
        let mut admission = Admission {
            records: BTreeMap::new(),
            evidence: BTreeSet::new(),
        };
        for ((binding, condition, facet), witnesses) in &proofs {
            let [witness] = witnesses.as_slice() else {
                continue;
            };
            if already_verified(self, records, subject, witness) {
                continue;
            }
            let condition_range = condition.map(|(start, end)| start..end);
            let when = condition_range
                .as_ref()
                .map(message_formalization::evidence_id);
            let conditions = when.as_deref().into_iter().collect::<Vec<_>>();
            let key = super::super::super::extraction_fingerprint(binding, &conditions);
            let mut requires = BTreeSet::from([subject.to_owned(), operative.clone()]);
            if *facet != "binding" {
                let [binding_proof] = proofs[&(binding.clone(), *condition, "binding")].as_slice()
                else {
                    continue;
                };
                if !already_verified(self, records, subject, binding_proof) {
                    requires.insert(format!("{subject}{MARKER}{key}:binding"));
                }
            }
            let id = format!("{subject}{MARKER}{key}:{facet}");
            let original = [
                owner.span,
                count_header.span,
                count.span,
                field_header.span,
                &witness.span,
            ];
            admission.evidence.extend(
                original
                    .iter()
                    .copied()
                    .chain(condition_range.as_ref())
                    .map(|span| (span.start, span.end)),
            );
            admission.records.insert(
                id,
                Record {
                    evidence: original
                        .into_iter()
                        .chain(condition_range.as_ref())
                        .map(message_formalization::evidence_id)
                        .chain(witness.corroboration.iter().cloned())
                        .collect(),
                    requires,
                    finding: Finding::Structural {
                        fact: Fact::DocumentedFieldProperty {
                            message: subject.to_owned(),
                            binding: witness.binding.clone(),
                            property: witness.property.clone(),
                            when,
                        },
                    },
                },
            );
        }
        Some(admission)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/workflows/message_catalogue/field_properties_test.rs"]
mod tests;
