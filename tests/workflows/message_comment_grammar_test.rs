// SPDX-License-Identifier: Apache-2.0

use super::*;

fn grammar(body: &str) -> String {
    format!(
        "<packet>::=<fields>'\\n'|<fields>'!'<tail>'\\n'\n<tail>::={body}\n<mark>::={{any printable character}}"
    )
}

#[test]
fn nullable_and_nonempty_bodies_follow_the_rules_of_the_bound_marker() {
    for (definition, n) in [
        ("<mark>|<mark><tail>", 1),
        ("<mark>|<tail><mark>", 1),
        ("''|<mark><tail>", 0),
        ("''|<mark>", 0),
        ("<optional><mark>", 1),
    ] {
        let rules = format!("{}\n<optional>::=''|'a'", grammar(definition));
        assert_eq!(witness(&rules, "!"), Witness::Minimum(n), "{definition}");
        assert_eq!(witness(&rules, "#"), Witness::Unrelated);
    }
    let archive = include_str!("fixtures/archived-framing/excerpt-2.md");
    assert_eq!(witness(archive, "#"), Witness::Minimum(1));
}

#[test]
fn ambiguous_partial_or_unproductive_rules_cannot_override_a_review() {
    for rules in [
        grammar("<mark><mark>"),
        grammar("'ab'"),
        grammar("<undefined>"),
        grammar("<tail>"),
        grammar("''|<undefined>"),
        grammar("<mark>|<mark><tail>") + "\n<tail>::=''",
        grammar("<mark>") + "\n<container>::=<packet>",
        grammar("<mark>") + "\n<other>::=<fields>|<fields>'!'<empty>\n<empty>::=''",
        "```bnf\n<packet>::=<fields>|<fields>'!'<tail>\n```\n```bnf\n<tail>::='x'\n```".to_owned(),
        "<packet>::=<fields>|<fields>'!'<tail>|<fields>'!'\n<tail>::='x'".to_owned(),
    ] {
        assert_eq!(witness(&rules, "!"), Witness::Ambiguous, "{rules}");
    }
    assert_eq!(
        witness("An example mentions '!' and <tail>.", "!"),
        Witness::Unrelated
    );
}

#[test]
fn the_generated_receive_policy_uses_only_the_structural_minimum() {
    let fact = Fact::TextCommentMinimum {
        syntax: message_wire::SYNTAX_RECORD.into(),
        minimum: 1,
    };
    let mut records = BTreeMap::new();
    let reviewed = Some(CommentBody::PrintableAscii);
    for (finding, expected) in [
        (
            Finding::Structural { fact: fact.clone() },
            Some(CommentBody::NonemptyPrintableAscii),
        ),
        (Finding::ModelSupported { fact }, reviewed),
    ] {
        records.insert(
            RECORD.into(),
            Record {
                evidence: BTreeSet::new(),
                requires: BTreeSet::new(),
                finding,
            },
        );
        assert_eq!(effective(&records, reviewed), expected);
    }
}

#[test]
fn an_explicit_character_class_is_distinct_from_repetition_prose() {
    for class in [
        "any printable ASCII character except 'X'",
        "any ASCII character except '\\r'",
    ] {
        assert!(single_character_class(class));
    }
    for class in [
        "any number of printable characters",
        "any ASCII character except the allowed set",
    ] {
        assert!(!single_character_class(class));
    }
}
