// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;
use crate::workflows::message_semantics::{IndexDomain, PayloadVariant, VariantSelector};

fn reviewed(fact: Fact) -> Record {
    Record {
        evidence: BTreeSet::new(),
        requires: BTreeSet::new(),
        finding: Finding::ModelSupported { fact },
    }
}

fn key(name: &str, value: ValueType, presence: Presence) -> Record {
    reviewed(Fact::Parameter {
        message: "subject".into(),
        binding: Binding::Key {
            name: name.into(),
            separator: "=".into(),
        },
        value,
        presence,
        default: None,
        unit: None,
    })
}

fn counts(minimum: usize, maximum: Option<usize>) -> Fact {
    match maximum {
        Some(maximum) => Fact::Cardinality {
            message: "subject".into(),
            minimum,
            maximum,
        },
        None => Fact::OpenCardinality {
            message: "subject".into(),
            minimum,
        },
    }
}

fn contract<const N: usize>(cardinality: &str, parameters: [&str; N]) -> Record {
    reviewed(Fact::PayloadContract {
        message: "subject".into(),
        parameters: parameters.into_iter().map(str::to_owned).collect(),
        cardinality: cardinality.into(),
    })
}

fn evidence(bounds: &[Bound]) -> BTreeMap<Bound, BTreeSet<String>> {
    bounds
        .iter()
        .copied()
        .map(|limit| (limit, BTreeSet::from(["header".into(), "cell".into()])))
        .collect()
}

#[test]
fn count_retrieval_requires_an_explicit_bound_in_a_count_column() {
    assert_eq!(
        count_cell("Parameter Count", "1(minimum)"),
        Some(Bound::Minimum(1))
    );
    assert_eq!(
        count_cell("Maximum number of parameters", "3"),
        Some(Bound::Maximum(3))
    );
    assert_eq!(
        count_cell("Field Count", "4 (maximum)"),
        Some(Bound::Maximum(4))
    );
    assert!(count_cell("Type", "1(minimum)").is_none());
    assert!(count_cell("Count", "3").is_none());
}

#[test]
fn alternative_layouts_are_compared_as_an_envelope() {
    let records = BTreeMap::from([
        ("short-count".into(), reviewed(counts(1, Some(1)))),
        ("long-count".into(), reviewed(counts(2, Some(3)))),
        ("short".into(), contract("short-count", ["a"])),
        ("long".into(), contract("long-count", ["a", "b", "c"])),
        (
            "subject:payload_alternatives".into(),
            reviewed(Fact::PayloadAlternatives {
                message: "subject".into(),
                complete: true,
                variants: ["short", "long"]
                    .into_iter()
                    .map(|id| PayloadVariant {
                        id: id.into(),
                        contract: Some(id.into()),
                        evidence: BTreeSet::new(),
                        selector: VariantSelector::Unresolved {},
                    })
                    .collect(),
            }),
        ),
    ]);
    assert!(
        check(
            &records,
            "subject",
            evidence(&[Bound::Minimum(1), Bound::Maximum(3)])
        )
        .is_none()
    );
    assert!(check(&records, "subject", evidence(&[Bound::Minimum(2)])).is_some());
}

#[test]
fn complementary_guards_enforce_an_exact_count_without_unconditional_promotion() {
    let trigger = key(
        "mode",
        ValueType::CanonicalEnumeration {
            values: BTreeSet::from(["read".into(), "write".into()]),
        },
        Presence::Required {},
    );
    let field = |name, spelling: &str| {
        key(
            name,
            ValueType::LogicalInteger {},
            Presence::Conditional {
                when: Predicate::ParameterEquals {
                    parameter: "mode".into(),
                    value: Literal::Text(spelling.into()),
                },
                otherwise: Otherwise::Forbidden,
            },
        )
    };
    let records = BTreeMap::from([
        ("mode".into(), trigger),
        ("offset".into(), field("offset", "read")),
        ("value".into(), field("value", "write")),
        ("count".into(), reviewed(counts(1, Some(3)))),
        (
            "subject:payload_contract".into(),
            contract("count", ["mode", "offset", "value"]),
        ),
    ]);
    assert!(
        check(
            &records,
            "subject",
            evidence(&[Bound::Minimum(2), Bound::Maximum(2)])
        )
        .is_none()
    );
    assert!(check(&records, "subject", evidence(&[Bound::Minimum(1)])).is_some());
}

#[test]
fn a_finite_declared_maximum_blocks_an_open_indexed_layout() {
    let records = BTreeMap::from([
        (
            "base".into(),
            key("base", ValueType::LogicalInteger {}, Presence::Required {}),
        ),
        (
            "extra".into(),
            reviewed(Fact::Parameter {
                message: "subject".into(),
                binding: Binding::IndexedKey {
                    prefix: "input".into(),
                    separator: "=".into(),
                    domain: IndexDomain {
                        minimum: 2,
                        maximum: None,
                    },
                },
                value: ValueType::LogicalInteger {},
                presence: Presence::Optional {},
                default: None,
                unit: None,
            }),
        ),
        ("count".into(), reviewed(counts(1, None))),
        (
            "subject:payload_contract".into(),
            contract("count", ["base", "extra"]),
        ),
    ]);
    assert!(check(&records, "subject", evidence(&[Bound::Minimum(1)])).is_none());
    assert!(check(&records, "subject", evidence(&[Bound::Maximum(5)])).is_some());
}
