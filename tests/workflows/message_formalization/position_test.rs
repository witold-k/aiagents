// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use super::*;

#[test]
fn an_unclear_later_operand_does_not_hide_independently_reviewable_measurements() {
    let source = "float level in mV, measured at inlet float level in mV, measured at outlet int age in days. An alarm code follows. float temperature";
    let fields = measurement_prefix(source, 5);
    assert_eq!(fields.len(), 2);
    assert!(measurement_prefix(source, 2).is_empty());
    assert_eq!(fields[0].0, "float level in mV, measured at inlet");
    assert_eq!(fields[1].0, "float level in mV, measured at outlet");
    assert!(matches!(fields[0].2, FieldValue::Decimal));
    assert_eq!(fields[1].1, "mV");
    for ambiguous in [
        "Example: float level in mV, measured at inlet float level",
        "float level in mV, if configured float level",
        "integer mode in count, default zero float level",
        "float level in mV, measured at inlet; the next value is reserved float level",
        "float level in mV, OMITTED when idle float level",
        "float optional level in mV, measured at inlet float level",
        "float level in mV, measured at inlet when present float level",
        "float level in mV, measured at inlet or kV float level",
        "float level in mV",
    ] {
        assert!(measurement_prefix(ambiguous, 3).is_empty(), "{ambiguous}");
    }
}

#[test]
fn numbered_review_witnesses_have_one_unambiguous_original_address() {
    for invalid in [
        r#"{"2":"first","2":"second"}"#,
        r#"{"2":"first","02":"second"}"#,
        r#"{"0":"zero"}"#,
    ] {
        assert!(numbered_evidence(&mut serde_json::Deserializer::from_str(invalid)).is_err());
    }
    let valid = numbered_evidence(&mut serde_json::Deserializer::from_str(
        r#"{"10":"later","2":"earlier"}"#,
    ))
    .unwrap();
    assert_eq!(
        serde_json::to_string(&valid).unwrap(),
        r#"{"2":"earlier","10":"later"}"#
    );
}
