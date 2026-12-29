// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn transport_scopes_cannot_collide_with_message_scopes() {
    let report = json!({
        "messages":{"wire":{"scopes":{"frame":{"artifact":{"file":"owner.rs"}}}}},
        "shared_transport_scopes":{"frame":{"artifact":{"file":"shared.rs"}}}
    });
    let selected = artifacts(&report).unwrap();
    assert_eq!(selected[&(Some("wire"), "frame")]["file"], "owner.rs");
    assert_eq!(selected[&(None, "frame")]["file"], "shared.rs");
    assert!(artifacts(&json!({"messages":{}})).is_err());
}
