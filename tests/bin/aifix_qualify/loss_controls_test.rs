// SPDX-License-Identifier: Apache-2.0
use super::*;

#[test]
fn source_silence_and_an_absent_owner_have_different_observations() {
    let mut rows = json!({"field":{"finding":{"status":"model_supported","fact":{"kind":"parameter","message":"message_semantic:e","binding":{"kind":"key","name":"k"},"presence":{"kind":"optional"}}}}});
    assert_eq!(
        negative(&rows, &["e"], "k", "default")["result"],
        "default withheld on a retained field"
    );
    assert_eq!(dictionary(&rows, &[], "k")["status"], "owner unavailable");
    rows["field"]["finding"]["fact"]["default"] = json!({"kind":"integer","value":0});
    assert_eq!(
        negative(&rows, &["e"], "k", "default")["result"],
        "inspect added omission default"
    );
    assert_eq!(
        negative(&rows, &["e"], "#24", "positional binding")["result"],
        "no such positional field"
    );
}
