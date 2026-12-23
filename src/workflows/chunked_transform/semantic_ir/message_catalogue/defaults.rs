// SPDX-License-Identifier: Apache-2.0
//! Preserve a printed omission value separately from its typed representation.

use super::*;

pub(super) struct PrintedDefault<'a> {
    pub(super) spelling: String,
    pub(super) typed: Option<Literal>,
    pub(super) evidence: Vec<&'a Range<usize>>,
}

impl<'a> Catalogue<'a> {
    pub(super) fn printed_defaults(
        &self,
        message: &MessageProjection,
    ) -> BTreeMap<&'a str, Vec<PrintedDefault<'a>>> {
        let mut defaults = BTreeMap::<_, Vec<_>>::new();
        for (key, values) in self.named_defaults(message) {
            for witness in values {
                let spelling = match &witness.value {
                    Literal::Integer(n) => n.to_string(),
                    Literal::Text(text) => text.clone(),
                    Literal::Boolean(b) => b.to_string(),
                };
                defaults.entry(key).or_default().push(PrintedDefault {
                    spelling,
                    typed: Some(witness.value),
                    evidence: witness.evidence,
                });
            }
        }
        // A decimal spelling alone cannot represent a typed omission default.
        // Require an explicit field title, exact wire key in a separate cell,
        // and a whole unconditional clause naming that same title.
        for row in self.payload_rows(message) {
            for description in &row.cells {
                let Some((title, rest)) = description.quote.trim().split_once(" (") else {
                    continue;
                };
                let Some((key, body)) = rest.split_once(')') else {
                    continue;
                };
                if title.is_empty()
                    || key.is_empty()
                    || !key.chars().all(|c| c.is_alphanumeric() || c == '_')
                {
                    continue;
                }
                let mut bindings = row.cells.iter().filter(|c| {
                    c.column != description.column
                        && !c.header
                        && c.colspan == 1
                        && c.quote.trim().strip_suffix('=') == Some(key)
                });
                let Some(binding) = bindings.next().filter(|_| bindings.next().is_none()) else {
                    continue;
                };
                for clause in body.split(". ") {
                    let Some(spelling) = decimal_omission(clause, title) else {
                        continue;
                    };
                    defaults.entry(key).or_default().push(PrintedDefault {
                        spelling: spelling.to_owned(),
                        typed: None,
                        evidence: vec![description.span, binding.span],
                    });
                }
            }
        }
        defaults
    }
}

fn decimal_omission<'a>(clause: &'a str, title: &str) -> Option<&'a str> {
    let clause = clause.trim().strip_suffix('.').unwrap_or(clause.trim());
    let predicate = if let Some(tail) = clause.strip_prefix("For any ") {
        let (participant, tail) = tail.split_once(", if the ")?;
        if participant.is_empty() || !participant.chars().all(char::is_alphabetic) {
            return None;
        }
        tail
    } else {
        clause.strip_prefix("If the ")?
    };
    let (label, spelling) = predicate.split_once(" is not provided, it will be assumed to be ")?;
    if !label.eq_ignore_ascii_case(title) {
        return None;
    }
    let digits = spelling.strip_prefix('-').unwrap_or(spelling);
    let (whole, fraction) = digits.split_once('.')?;
    [whole, fraction]
        .iter()
        .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .then_some(spelling)
}
