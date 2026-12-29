// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn legacy_libraries_keep_selector_and_exact_alias_boundaries() {
    assert_eq!(
        success_pairs("extern crate request_encoder23;\nextern crate reply4;").unwrap(),
        [
            ("request_encoder23", "23", "application_request"),
            ("reply4", "4", "application_success_response_codec"),
        ]
    );
    assert!(success_pairs("extern crate unknown23;").is_err());
    assert!(refers_to("let _: request::Thing;", "request"));
    assert!(!refers_to("let _: longer_request::Thing;", "request"));
}
