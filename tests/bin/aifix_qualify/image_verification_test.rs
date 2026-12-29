// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn embedded_data_retains_byte_offsets_and_rejects_bad_padding() {
    let found = images("é data:image/png;base64,QQ==) data:image/png;broken");
    assert_eq!(found, [([3, 29], [25, 29], "QQ==")]);
    assert_eq!(decode(found[0].2).unwrap(), b"A");
    assert!(decode("Q=").is_err());
}
